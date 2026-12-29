//! Equal-footing 30-Card Draft Arena (10 rounds × 3-card bundles = 30-card deck, 0 owned cards needed).
//!
//! - Free unlimited entry: pick any of the 9 classes, complete 10 quick 3-choice bundle picks
//!   (Round 10 guarantees a Legendary Trio), then duel up to **7 wins or 3 losses** against
//!   either online Arena PvP challengers or Arena AI opponents!
//! - Rewards scale with wins: Gold + Pocket Dust + Free Class Pack tickets at 5+ wins.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{CardDatabase, CardKind, HeroClass, Rarity};
use rand::{rngs::StdRng, Rng, SeedableRng};
use crate::db::{Db, DbError, DbQuery, DbRow, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::anticheat::{add_daily_usage, load_daily_usage};
use crate::auth::{authenticate_bearer, AuthError};
use crate::decks::parse_hero_class;
use crate::gacha::{grant_class_pack_ticket, hero_class_to_starter_slug};
use crate::tower::today_daily_key;
use crate::AppState;

pub const ARENA_DRAFT_ROUNDS: i64 = 10;
pub const ARENA_MAX_WINS: i64 = 7;
pub const ARENA_MAX_LOSSES: i64 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaDraftOption {
    pub title: String,
    pub cards: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaRunSummary {
    pub id: i64,
    pub hero_class: String,
    pub status: String,
    pub draft_step: i64,
    pub total_draft_steps: i64,
    pub choices: Vec<ArenaDraftOption>,
    pub deck: Vec<String>,
    pub wins: i64,
    pub losses: i64,
    pub max_wins: i64,
    pub max_losses: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub reward_class_packs: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaStatusResponse {
    pub active_run: Option<ArenaRunSummary>,
    pub best_wins: i64,
    pub seven_win_runs: i64,
    pub recent_runs: Vec<ArenaRunSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaPostMatchOutcome {
    pub run_id: i64,
    pub won: bool,
    pub wins: i64,
    pub losses: i64,
    pub run_finished: bool,
    pub bonus_gold: i64,
    pub bonus_dust: i64,
    pub class_packs_awarded: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartArenaRequest {
    pub hero_class: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PickArenaDraftRequest {
    pub run_id: i64,
    pub option_index: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AbandonArenaRequest {
    pub run_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishArenaResponse {
    pub run: ArenaRunSummary,
    pub bonus_gold: i64,
    pub bonus_dust: i64,
    pub class_packs_awarded: i64,
    pub gold_balance: i64,
    pub dust_balance: i64,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

pub enum ArenaError {
    Auth(AuthError),
    InvalidHeroClass,
    ActiveRunExists,
    RunNotFound,
    InvalidState(String),
    InvalidOption,
    Internal,
}

impl From<AuthError> for ArenaError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for ArenaError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::InvalidHeroClass => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_hero_class",
                    message: "Hero class must be one of the 9 playable Pokemon classes."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::ActiveRunExists => (
                StatusCode::CONFLICT,
                Json(ErrorBody {
                    error: "active_arena_exists",
                    message: "You already have an active Draft Arena run.".to_string(),
                }),
            )
                .into_response(),
            Self::RunNotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "arena_run_not_found",
                    message: "Draft Arena run not found.".to_string(),
                }),
            )
                .into_response(),
            Self::InvalidState(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_arena_state",
                    message: msg,
                }),
            )
                .into_response(),
            Self::InvalidOption => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_draft_option",
                    message: "Selected Arena draft option is out of bounds.".to_string(),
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

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Computes Arena completion rewards `(gold, dust, class_packs)` for `wins` (`0..=7`).
pub const fn arena_payout(wins: i64) -> (i64, i64, i64) {
    let gold = 40 + wins * 35;
    let dust = 25 + wins * 25;
    let packs = if wins >= 7 {
        2
    } else if wins >= 5 {
        1
    } else {
        0
    };
    (gold, dust, packs)
}

/// Generates 3 thematic 3-card bundles for Arena draft step `step` (`0..10`).
pub fn generate_arena_round(seed: u64, hero_class: HeroClass, step: i64) -> Vec<ArenaDraftOption> {
    let mut rng = StdRng::seed_from_u64(
        seed.wrapping_mul(0xA5A5_5A5A)
            .wrapping_add((step as u64 + 1).wrapping_mul(131)),
    );
    let db = CardDatabase::standard_core();
    let class_all: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .map(|c| c.def.id.clone())
        .collect();
    let class_low: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.cost <= 3)
        .map(|c| c.def.id.clone())
        .collect();
    let class_low_minions: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.cost <= 3 && c.def.kind == CardKind::Minion)
        .map(|c| c.def.id.clone())
        .collect();
    let class_high: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.cost >= 4)
        .map(|c| c.def.id.clone())
        .collect();
    let neutral_all: Vec<String> = db
        .neutral_cards()
        .into_iter()
        .map(|c| c.def.id.clone())
        .collect();
    let legendaries: Vec<String> = db
        .collectible_cards()
        .filter(|c| {
            c.def.rarity == Rarity::Legendary
                && (c.def.class == Some(hero_class) || c.def.class.is_none())
        })
        .map(|c| c.def.id.clone())
        .collect();

    let pick = |rng: &mut StdRng, pool: &[String], fallback: &[String]| -> String {
        let src = if pool.is_empty() { fallback } else { pool };
        src[rng.gen_range(0..src.len())].clone()
    };

    // Final Round (step 9 -> Round 10): Guaranteed Legendary Trio!
    if step >= ARENA_DRAFT_ROUNDS - 1 {
        return (0..3)
            .map(|idx| {
                let title = match idx {
                    0 => "Legendary Vanguard",
                    1 => "Legendary Tactician",
                    _ => "Legendary Finisher",
                };
                ArenaDraftOption {
                    title: title.to_string(),
                    cards: vec![
                        pick(&mut rng, &legendaries, &class_all),
                        pick(&mut rng, &class_all, &neutral_all),
                        pick(&mut rng, &class_high, &class_all),
                    ],
                }
            })
            .collect();
    }

    vec![
        ArenaDraftOption {
            title: "Early Curve Pack".to_string(),
            cards: vec![
                pick(&mut rng, &class_low_minions, &class_low),
                pick(&mut rng, &class_low, &class_all),
                pick(&mut rng, &neutral_all, &class_all),
            ],
        },
        ArenaDraftOption {
            title: "Class Power Pack".to_string(),
            cards: vec![
                pick(&mut rng, &class_high, &class_all),
                pick(&mut rng, &class_all, &neutral_all),
                pick(&mut rng, &class_all, &neutral_all),
            ],
        },
        ArenaDraftOption {
            title: "Balanced Wild Pack".to_string(),
            cards: vec![
                pick(&mut rng, &class_all, &neutral_all),
                pick(&mut rng, &neutral_all, &class_all),
                pick(&mut rng, &neutral_all, &class_all),
            ],
        },
    ]
}

fn row_to_arena_summary(row: &DbRow<'_>) -> Result<ArenaRunSummary, DbError> {
    let choices_json: String = row.get(4)?;
    let deck_json: String = row.get(5)?;
    Ok(ArenaRunSummary {
        id: row.get(0)?,
        hero_class: row.get(1)?,
        status: row.get(2)?,
        draft_step: row.get(3)?,
        total_draft_steps: ARENA_DRAFT_ROUNDS,
        choices: serde_json::from_str(&choices_json).unwrap_or_default(),
        deck: serde_json::from_str(&deck_json).unwrap_or_default(),
        wins: row.get(6)?,
        losses: row.get(7)?,
        max_wins: ARENA_MAX_WINS,
        max_losses: ARENA_MAX_LOSSES,
        reward_gold: row.get(8)?,
        reward_dust: row.get(9)?,
        reward_class_packs: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

const ARENA_COLS: &str = "id, hero_class, status, draft_step, choices_json, deck_json,
    wins, losses, reward_gold, reward_dust, reward_class_packs, created_at, updated_at";

/// Loads an Arena run whose 30-card draft is complete (`status == "ready"`).
pub async fn load_arena_run_for_match(
    db: &Db,
    account_id: i64,
    run_id: i64,
) -> Result<Result<ArenaRunSummary, ArenaError>, DbError> {
    db.call(move |conn| {
        let sql = format!("SELECT {ARENA_COLS} FROM arena_runs WHERE id = ?1 AND account_id = ?2;");
        let run = conn
            .query_row(&sql, db_params![run_id, account_id], row_to_arena_summary)
            .optional()?;
        let Some(run) = run else {
            return Ok(Err(ArenaError::RunNotFound));
        };
        if run.status != "ready" {
            return Ok(Err(ArenaError::InvalidState(
                "Complete all 10 Arena draft rounds before entering battle.".to_string(),
            )));
        }
        Ok(Ok(run))
    })
    .await
}

/// Records an Arena win or loss; finishes and awards rewards at 7 wins or 3 losses.
pub async fn settle_arena_battle(
    db: &Db,
    account_id: i64,
    run_id: i64,
    won: bool,
) -> Result<ArenaPostMatchOutcome, DbError> {
    settle_arena_battle_with_cap(db, account_id, run_id, won, 5).await
}

/// Like [`settle_arena_battle`], enforcing `daily_arena_reward_cap` on rewarded completed runs.
pub async fn settle_arena_battle_with_cap(
    db: &Db,
    account_id: i64,
    run_id: i64,
    won: bool,
    daily_arena_reward_cap: i64,
) -> Result<ArenaPostMatchOutcome, DbError> {
    let now = unix_now_secs();
    let day_key = today_daily_key();
    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_account(account_id)?;
        let row: Option<(String, String, i64, i64)> = tx
            .query_row(
                "SELECT hero_class, status, wins, losses
                 FROM arena_runs WHERE id = ?1 AND account_id = ?2;",
                db_params![run_id, account_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((hero_class, status, wins, losses)) = row else {
            return Ok(ArenaPostMatchOutcome {
                run_id,
                won,
                wins: 0,
                losses: 0,
                run_finished: true,
                bonus_gold: 0,
                bonus_dust: 0,
                class_packs_awarded: 0,
            });
        };
        if status != "ready" {
            return Ok(ArenaPostMatchOutcome {
                run_id,
                won,
                wins,
                losses,
                run_finished: true,
                bonus_gold: 0,
                bonus_dust: 0,
                class_packs_awarded: 0,
            });
        }

        let new_wins = if won { wins + 1 } else { wins };
        let new_losses = if won { losses } else { losses + 1 };
        let finished = new_wins >= ARENA_MAX_WINS || new_losses >= ARENA_MAX_LOSSES;

        if finished {
            let usage = load_daily_usage(&tx, account_id, &day_key)?;
            let under_cap =
                daily_arena_reward_cap <= 0 || usage.arena_runs_rewarded < daily_arena_reward_cap;
            let (bonus_gold, bonus_dust, packs) = if under_cap {
                arena_payout(new_wins)
            } else {
                (0, 0, 0)
            };
            let updated = tx.execute(
                "UPDATE arena_runs
                 SET status = 'completed', wins = ?1, losses = ?2,
                     reward_gold = ?3, reward_dust = ?4, reward_class_packs = ?5,
                     updated_at = ?6, finished_at = ?6
                 WHERE id = ?7 AND account_id = ?8 AND status = 'ready';",
                db_params![
                    new_wins,
                    new_losses,
                    bonus_gold,
                    bonus_dust,
                    packs,
                    now,
                    run_id,
                    account_id
                ],
            )?;
            if updated != 1 {
                return Ok(ArenaPostMatchOutcome {
                    run_id,
                    won,
                    wins,
                    losses,
                    run_finished: true,
                    bonus_gold: 0,
                    bonus_dust: 0,
                    class_packs_awarded: 0,
                });
            }
            if bonus_gold > 0 || bonus_dust > 0 {
                tx.execute(
                    "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                    db_params![bonus_gold, bonus_dust, account_id],
                )?;
            }
            if packs > 0 {
                grant_class_pack_ticket(&tx, account_id, &hero_class, packs, now)?;
            }
            if under_cap && (bonus_gold > 0 || bonus_dust > 0 || packs > 0) {
                add_daily_usage(&tx, account_id, &day_key, 0, 0, 0, 1, 0, now)?;
            }
            tx.commit()?;
            Ok(ArenaPostMatchOutcome {
                run_id,
                won,
                wins: new_wins,
                losses: new_losses,
                run_finished: true,
                bonus_gold,
                bonus_dust,
                class_packs_awarded: packs,
            })
        } else {
            let updated = tx.execute(
                "UPDATE arena_runs SET wins = ?1, losses = ?2, updated_at = ?3
                 WHERE id = ?4 AND account_id = ?5 AND status = 'ready';",
                db_params![new_wins, new_losses, now, run_id, account_id],
            )?;
            if updated != 1 {
                return Ok(ArenaPostMatchOutcome {
                    run_id,
                    won,
                    wins,
                    losses,
                    run_finished: true,
                    bonus_gold: 0,
                    bonus_dust: 0,
                    class_packs_awarded: 0,
                });
            }
            tx.commit()?;
            Ok(ArenaPostMatchOutcome {
                run_id,
                won,
                wins: new_wins,
                losses: new_losses,
                run_finished: false,
                bonus_gold: 0,
                bonus_dust: 0,
                class_packs_awarded: 0,
            })
        }
    })
    .await
}

/// `GET /api/arena/status` (authenticated)
pub async fn arena_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ArenaStatusResponse>, ArenaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let resp = state
        .db
        .call(move |conn| {
            let active_sql = format!(
                "SELECT {ARENA_COLS} FROM arena_runs
                 WHERE account_id = ?1 AND status IN ('drafting', 'ready')
                 ORDER BY updated_at DESC, id DESC LIMIT 1;"
            );
            let active_run = conn
                .query_row(&active_sql, db_params![account_id], row_to_arena_summary)
                .optional()?;
            let (best_wins, seven_win_runs): (i64, i64) = conn.query_row(
                "SELECT COALESCE(MAX(wins), 0),
                        COALESCE(SUM(CASE WHEN wins >= 7 THEN 1 ELSE 0 END), 0)
                 FROM arena_runs WHERE account_id = ?1;",
                db_params![account_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let recent_sql = format!(
                "SELECT {ARENA_COLS} FROM arena_runs
                 WHERE account_id = ?1 AND status = 'completed'
                 ORDER BY updated_at DESC, id DESC LIMIT 8;"
            );
            let recent_runs = conn.query_map(&recent_sql, db_params![account_id], row_to_arena_summary)?;
            Ok(ArenaStatusResponse {
                active_run,
                best_wins,
                seven_win_runs,
                recent_runs,
            })
        })
        .await
        .map_err(|_| ArenaError::Internal)?;

    Ok(Json(resp))
}

/// `POST /api/arena/start` (authenticated): starts a free 10-round 30-card Arena draft.
pub async fn start_arena_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<StartArenaRequest>,
) -> Result<(StatusCode, Json<ArenaRunSummary>), ArenaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let hero_class = parse_hero_class(&payload.hero_class).ok_or(ArenaError::InvalidHeroClass)?;
    let hero_slug = hero_class_to_starter_slug(hero_class).to_string();
    let seed = (rand::rngs::OsRng.gen::<u64>() & 0x7FFF_FFFF_FFFF_FFFF) as i64;
    let first_choices = generate_arena_round(seed as u64, hero_class, 0);
    let choices_json = serde_json::to_string(&first_choices).map_err(|_| ArenaError::Internal)?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<ArenaRunSummary, ArenaError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let existing: bool = tx
                .query_row(
                    "SELECT 1 FROM arena_runs
                     WHERE account_id = ?1 AND status IN ('drafting', 'ready') LIMIT 1;",
                    db_params![account_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if existing {
                return Ok(Err(ArenaError::ActiveRunExists));
            }
            let run_id: i64 = tx.query_row(
                "INSERT INTO arena_runs (
                    account_id, hero_class, status, draft_step, choices_json, deck_json,
                    wins, losses, seed, reward_gold, reward_dust, reward_class_packs,
                    created_at, updated_at
                 ) VALUES (?1, ?2, 'drafting', 0, ?3, '[]', 0, 0, ?4, 0, 0, 0, ?5, ?5)
                 RETURNING id;",
                db_params![account_id, hero_slug, choices_json, seed, now],
                |r| r.get(0),
            )?;
            let sql = format!("SELECT {ARENA_COLS} FROM arena_runs WHERE id = ?1;");
            let summary = tx.query_row(&sql, db_params![run_id], row_to_arena_summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok((StatusCode::CREATED, Json(summary))),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(ArenaError::Internal),
    }
}

/// `POST /api/arena/pick` (authenticated): picks 1 of 3 bundles for the current draft round.
pub async fn pick_arena_draft_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<PickArenaDraftRequest>,
) -> Result<Json<ArenaRunSummary>, ArenaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<ArenaRunSummary, ArenaError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let row: Option<(String, String, i64, String, String, i64)> = tx
                .query_row(
                    "SELECT hero_class, status, draft_step, choices_json, deck_json, seed
                     FROM arena_runs WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                )
                .optional()?;
            let Some((hero_slug, status, draft_step, choices_json, deck_json, seed)) = row else {
                return Ok(Err(ArenaError::RunNotFound));
            };
            if status != "drafting" {
                return Ok(Err(ArenaError::InvalidState(
                    "Draft is already complete.".to_string(),
                )));
            }
            let choices: Vec<ArenaDraftOption> =
                serde_json::from_str(&choices_json).unwrap_or_default();
            let Some(chosen) = choices.get(payload.option_index) else {
                return Ok(Err(ArenaError::InvalidOption));
            };
            let mut deck: Vec<String> = serde_json::from_str(&deck_json).unwrap_or_default();
            deck.extend(chosen.cards.iter().cloned());

            let next_step = draft_step + 1;
            let (next_status, next_choices) = if next_step >= ARENA_DRAFT_ROUNDS {
                ("ready", Vec::new())
            } else {
                let hc = parse_hero_class(&hero_slug).unwrap_or(HeroClass::Fire);
                ("drafting", generate_arena_round(seed as u64, hc, next_step))
            };

            let next_choices_json =
                serde_json::to_string(&next_choices).unwrap_or_else(|_| "[]".to_string());
            let next_deck_json = serde_json::to_string(&deck).unwrap_or_else(|_| "[]".to_string());

            let updated = tx.execute(
                "UPDATE arena_runs
                 SET status = ?1, draft_step = ?2, choices_json = ?3, deck_json = ?4, updated_at = ?5
                 WHERE id = ?6 AND account_id = ?7 AND status = 'drafting' AND draft_step = ?8;",
                db_params![
                    next_status,
                    next_step,
                    next_choices_json,
                    next_deck_json,
                    now,
                    payload.run_id,
                    account_id,
                    draft_step
                ],
            )?;
            if updated != 1 {
                return Ok(Err(ArenaError::InvalidState(
                    "Draft round was already submitted.".to_string(),
                )));
            }
            let sql = format!("SELECT {ARENA_COLS} FROM arena_runs WHERE id = ?1;");
            let summary = tx.query_row(&sql, db_params![payload.run_id], row_to_arena_summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok(Json(summary)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(ArenaError::Internal),
    }
}

/// `POST /api/arena/abandon` (authenticated): retires current Arena run and pays out earned rewards.
pub async fn abandon_arena_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<AbandonArenaRequest>,
) -> Result<Json<FinishArenaResponse>, ArenaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();
    let day_key = today_daily_key();
    let daily_cap = state.config.anticheat.daily_arena_reward_cap;

    let res: Result<Result<FinishArenaResponse, ArenaError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let row: Option<(String, String, i64, i64)> = tx
                .query_row(
                    "SELECT hero_class, status, wins, losses
                     FROM arena_runs WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((hero_class, status, wins, losses)) = row else {
                return Ok(Err(ArenaError::RunNotFound));
            };
            if status == "completed" {
                return Ok(Err(ArenaError::InvalidState(
                    "Arena run is already completed.".to_string(),
                )));
            }
            // Anti-farm rule: zero-match abandons (0W-0L) and mid-draft abandons yield 0 rewards.
            let usage = load_daily_usage(&tx, account_id, &day_key)?;
            let under_cap = daily_cap <= 0 || usage.arena_runs_rewarded < daily_cap;
            let (bonus_gold, bonus_dust, packs) =
                if status == "drafting" || (wins == 0 && losses == 0) || !under_cap {
                    (0, 0, 0)
                } else {
                    arena_payout(wins)
                };
            let updated = tx.execute(
                "UPDATE arena_runs
                 SET status = 'completed', choices_json = '[]',
                     reward_gold = ?1, reward_dust = ?2, reward_class_packs = ?3,
                     updated_at = ?4, finished_at = ?4
                 WHERE id = ?5 AND account_id = ?6 AND status IN ('drafting', 'ready');",
                db_params![
                    bonus_gold,
                    bonus_dust,
                    packs,
                    now,
                    payload.run_id,
                    account_id
                ],
            )?;
            if updated != 1 {
                return Ok(Err(ArenaError::InvalidState(
                    "Arena run is already completed.".to_string(),
                )));
            }
            if bonus_gold > 0 || bonus_dust > 0 {
                tx.execute(
                    "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                    db_params![bonus_gold, bonus_dust, account_id],
                )?;
            }
            if packs > 0 {
                grant_class_pack_ticket(&tx, account_id, &hero_class, packs, now)?;
            }
            if under_cap && (bonus_gold > 0 || bonus_dust > 0 || packs > 0) {
                add_daily_usage(&tx, account_id, &day_key, 0, 0, 0, 1, 0, now)?;
            }
            let (gold_balance, dust_balance): (i64, i64) = tx.query_row(
                "SELECT gold, dust FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let sql = format!("SELECT {ARENA_COLS} FROM arena_runs WHERE id = ?1;");
            let run = tx.query_row(&sql, db_params![payload.run_id], row_to_arena_summary)?;
            tx.commit()?;
            Ok(Ok(FinishArenaResponse {
                run,
                bonus_gold,
                bonus_dust,
                class_packs_awarded: packs,
                gold_balance,
                dust_balance,
            }))
        })
        .await;

    match res {
        Ok(Ok(resp)) => {
            state
                .lobby
                .abandon_active_match_for_arena_run(account_id, payload.run_id);
            Ok(Json(resp))
        }
        Ok(Err(err)) => Err(err),
        Err(_) => Err(ArenaError::Internal),
    }
}
