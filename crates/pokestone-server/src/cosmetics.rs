//! Gameplay-unlocked Trainer Titles and Card Backs (zero monetization).
//!
//! Unlocks are derived dynamically & persisted into `account_cosmetics` whenever an
//! account inspects or equips cosmetics, based on live League, Battle Tower, Ranked,
//! Pokédex, and Draft Arena milestones.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use crate::db::{DbError, DbQuery};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::AppState;

/// Single unlockable cosmetic item (title or card back).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmeticItemStatus {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub requirement: String,
    pub unlocked: bool,
    pub equipped: bool,
}

/// Response payload for `GET /api/cosmetics` and `POST /api/cosmetics/equip`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmeticsResponse {
    pub equipped_title: String,
    pub equipped_card_back: String,
    pub titles: Vec<CosmeticItemStatus>,
    pub card_backs: Vec<CosmeticItemStatus>,
}

/// Request payload for `POST /api/cosmetics/equip`.
#[derive(Debug, Clone, Deserialize)]
pub struct EquipCosmeticRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub card_back: Option<String>,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

pub enum CosmeticsError {
    Auth(AuthError),
    NotUnlocked(String),
    Internal,
}

impl From<AuthError> for CosmeticsError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for CosmeticsError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::NotUnlocked(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "cosmetic_locked",
                    message: msg,
                }),
            )
                .into_response(),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorBody {
                    error: "internal_error",
                    message: "Internal server error.".to_string(),
                }),
            )
                .into_response(),
        }
    }
}

const TITLES: &[(&str, &str, &str)] = &[
    ("rookie_trainer", "Rookie Trainer", "Unlocked from the start."),
    ("kanto_badge_master", "Kanto Badge Master", "Collect all 8 Kanto Gym Badges."),
    ("indigo_champion", "Indigo Champion", "Defeat Champion Red and enter the Hall of Fame."),
    ("elite_conqueror", "Elite Conqueror", "Clear Champion Red or Elite Four on Elite difficulty."),
    ("tower_tycoon", "Tower Tycoon", "Conquer Floor 7 of the Battle Tower."),
    ("endless_legend", "Endless Legend", "Reach Floor 10+ in Battle Tower Endless Mode."),
    ("master_ball_ace", "Master Ball Ace", "Reach Master Ball tier (1800+ RP) in Ranked PvP."),
    ("pokedex_professor", "Pokédex Professor", "Collect 120 unique species in your Pokédex."),
    ("arena_architect", "Arena Architect", "Win 5+ matches in a single Draft Arena run."),
];

const CARD_BACKS: &[(&str, &str, &str)] = &[
    ("classic", "League Classic", "Standard Indigo League card back."),
    ("indigo_gold", "Indigo Gold", "Enter the Pokemon League Hall of Fame."),
    ("tower_prism", "Tower Prism", "Conquer Battle Tower Floor 7."),
    ("master_ball", "Master Ball Crest", "Reach Ultra Ball or Master Ball in Ranked PvP."),
    ("shiny_dex", "Shiny Hunter", "Collect 10 unique Golden (Shiny) cards."),
];

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Evaluates all live achievements for `account_id`, persists any newly earned unlocks,
/// and returns full cosmetic status.
pub fn sync_and_load_cosmetics<C: DbQuery>(
    conn: &C,
    account_id: i64,
    now: i64,
) -> Result<CosmeticsResponse, DbError> {
    let (equipped_title, equipped_card_back, peak_rp): (String, String, i64) = conn.query_row(
        "SELECT equipped_title, equipped_card_back, ranked_peak_rp FROM accounts WHERE id = ?1;",
        db_params![account_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let kanto_badges: i64 = conn.query_row(
        "SELECT COUNT(*) FROM league_progress
         WHERE account_id = ?1 AND difficulty = 'normal' AND boss_id LIKE 'gym_%';",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let hof_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM league_hall_of_fame WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let elite_clears: i64 = conn.query_row(
        "SELECT COUNT(*) FROM league_progress
         WHERE account_id = ?1 AND difficulty = 'elite'
           AND (boss_id = 'champion_red' OR boss_id LIKE 'e4_%');",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let best_tower_floor: i64 = conn.query_row(
        "SELECT COALESCE(MAX(highest_floor_cleared), 0) FROM tower_runs WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let (dex_unique, shiny_unique): (i64, i64) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN (normal_count + golden_count) > 0 THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN golden_count > 0 THEN 1 ELSE 0 END), 0)
         FROM collection WHERE account_id = ?1;",
        db_params![account_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let best_arena_wins: i64 = conn.query_row(
        "SELECT COALESCE(MAX(wins), 0) FROM arena_runs WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;

    let mut earned_titles = vec!["rookie_trainer"];
    if kanto_badges >= 8 {
        earned_titles.push("kanto_badge_master");
    }
    if hof_count >= 1 {
        earned_titles.push("indigo_champion");
    }
    if elite_clears >= 1 {
        earned_titles.push("elite_conqueror");
    }
    if best_tower_floor >= 7 {
        earned_titles.push("tower_tycoon");
    }
    if best_tower_floor >= 10 {
        earned_titles.push("endless_legend");
    }
    if peak_rp >= 1800 {
        earned_titles.push("master_ball_ace");
    }
    if dex_unique >= 120 {
        earned_titles.push("pokedex_professor");
    }
    if best_arena_wins >= 5 {
        earned_titles.push("arena_architect");
    }

    let mut earned_backs = vec!["classic"];
    if hof_count >= 1 {
        earned_backs.push("indigo_gold");
    }
    if best_tower_floor >= 7 {
        earned_backs.push("tower_prism");
    }
    if peak_rp >= 1300 {
        earned_backs.push("master_ball");
    }
    if shiny_unique >= 10 {
        earned_backs.push("shiny_dex");
    }

    for tid in &earned_titles {
        conn.execute(
            "INSERT INTO account_cosmetics (account_id, kind, item_id, unlocked_at)
             VALUES (?1, 'title', ?2, ?3)
             ON CONFLICT DO NOTHING;",
            db_params![account_id, tid, now],
        )?;
    }
    for bid in &earned_backs {
        conn.execute(
            "INSERT INTO account_cosmetics (account_id, kind, item_id, unlocked_at)
             VALUES (?1, 'card_back', ?2, ?3)
             ON CONFLICT DO NOTHING;",
            db_params![account_id, bid, now],
        )?;
    }

    let mut unlocked_titles: HashSet<String> = HashSet::new();
    let mut unlocked_backs: HashSet<String> = HashSet::new();
    let rows = conn.query_map(
        "SELECT kind, item_id FROM account_cosmetics WHERE account_id = ?1;",
        db_params![account_id],
        |r| Ok((r.get::<String>(0)?, r.get::<String>(1)?)),
    )?;
    for (kind, item_id) in rows {
        if kind == "title" {
            unlocked_titles.insert(item_id);
        } else if kind == "card_back" {
            unlocked_backs.insert(item_id);
        }
    }

    let titles = TITLES
        .iter()
        .map(|&(id, name, req)| CosmeticItemStatus {
            id: id.to_string(),
            kind: "title".to_string(),
            name: name.to_string(),
            requirement: req.to_string(),
            unlocked: unlocked_titles.contains(id),
            equipped: equipped_title == id || (equipped_title.is_empty() && id == "rookie_trainer"),
        })
        .collect();

    let card_backs = CARD_BACKS
        .iter()
        .map(|&(id, name, req)| CosmeticItemStatus {
            id: id.to_string(),
            kind: "card_back".to_string(),
            name: name.to_string(),
            requirement: req.to_string(),
            unlocked: unlocked_backs.contains(id),
            equipped: equipped_card_back == id
                || (equipped_card_back.is_empty() && id == "classic"),
        })
        .collect();

    Ok(CosmeticsResponse {
        equipped_title: if equipped_title.is_empty() {
            "rookie_trainer".to_string()
        } else {
            equipped_title
        },
        equipped_card_back: if equipped_card_back.is_empty() {
            "classic".to_string()
        } else {
            equipped_card_back
        },
        titles,
        card_backs,
    })
}

/// `GET /api/cosmetics` (authenticated)
pub async fn cosmetics_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CosmeticsResponse>, CosmeticsError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let resp = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            let out = sync_and_load_cosmetics(&tx, account_id, now)?;
            tx.commit()?;
            Ok(out)
        })
        .await
        .map_err(|_| CosmeticsError::Internal)?;

    Ok(Json(resp))
}

/// `POST /api/cosmetics/equip` (authenticated)
pub async fn equip_cosmetic_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<EquipCosmeticRequest>,
) -> Result<Json<CosmeticsResponse>, CosmeticsError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<CosmeticsResponse, CosmeticsError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            let current = sync_and_load_cosmetics(&tx, account_id, now)?;

            if let Some(ref title_id) = payload.title {
                let trimmed = title_id.trim();
                let valid = current
                    .titles
                    .iter()
                    .any(|t| t.id == trimmed && t.unlocked);
                if !valid {
                    return Ok(Err(CosmeticsError::NotUnlocked(
                        "This Trainer Title is not unlocked yet.".to_string(),
                    )));
                }
                tx.execute(
                    "UPDATE accounts SET equipped_title = ?1 WHERE id = ?2;",
                    db_params![trimmed, account_id],
                )?;
            }

            if let Some(ref back_id) = payload.card_back {
                let trimmed = back_id.trim();
                let valid = current
                    .card_backs
                    .iter()
                    .any(|b| b.id == trimmed && b.unlocked);
                if !valid {
                    return Ok(Err(CosmeticsError::NotUnlocked(
                        "This Card Back is not unlocked yet.".to_string(),
                    )));
                }
                tx.execute(
                    "UPDATE accounts SET equipped_card_back = ?1 WHERE id = ?2;",
                    db_params![trimmed, account_id],
                )?;
            }

            let updated = sync_and_load_cosmetics(&tx, account_id, now)?;
            tx.commit()?;
            Ok(Ok(updated))
        })
        .await;

    match res {
        Ok(Ok(resp)) => Ok(Json(resp)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(CosmeticsError::Internal),
    }
}
