//! PvP Ranked tier ladder (5 Poké Ball tiers), Elo/RP settlement with win-streak bonus
//! and Poké Ball floor protection, first-reach promotion rewards, live lobby presence,
//! and unified 3-tab Hall of Fame Leaderboard (PvP Rank · Battle Tower · League & Pokédex).

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::CardDatabase;
use crate::db::{DbQuery, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::anticheat::{is_shadow_or_worse, RankedIntegrityVerdict};
use crate::auth::{authenticate_bearer, AuthError};
use crate::db::{Db, DbError};
use crate::tower::today_daily_key;
use crate::AppState;

/// Floor RP protected against losses inside Poké Ball tier.
pub const POKE_BALL_RP_FLOOR: i64 = 900;

/// Returns the active monthly Ranked Season identifier (`"YYYY-MM"`).
pub fn current_season_id() -> String {
    let today = today_daily_key();
    today.chars().take(7).collect()
}

/// Season-end reward `(gold, dust)` based on final archived tier.
pub const fn season_reward_for_tier(tier_id: &str) -> (i64, i64) {
    match tier_id.as_bytes() {
        b"master_ball" => (700, 500),
        b"premier_ball" => (450, 300),
        b"ultra_ball" => (300, 200),
        b"great_ball" => (150, 100),
        _ => (50, 30),
    }
}

/// Ensures `account_id` is synced to `current_season_id()`. If their stored season is from
/// an earlier month, archives their final stats into `ranked_season_history` and applies a
/// soft RP reset (`1000 + (old_rp - 1000) / 2`, minimum 950).
pub fn ensure_account_ranked_season<C: DbQuery>(
    tx: &C,
    account_id: i64,
    now: i64,
) -> Result<String, DbError> {
    let active_season = current_season_id();
    let (stored_season, rp, peak_rp, wins, losses): (String, i64, i64, i64, i64) = tx.query_row(
        "SELECT ranked_season_id, ranked_rp, ranked_peak_rp, ranked_wins, ranked_losses
         FROM accounts WHERE id = ?1;",
        db_params![account_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;

    if stored_season == active_season {
        return Ok(active_season);
    }

    if stored_season.is_empty() {
        tx.execute(
            "UPDATE accounts SET ranked_season_id = ?1 WHERE id = ?2;",
            db_params![active_season, account_id],
        )?;
        return Ok(active_season);
    }

    // Archive completed season ONLY if the trainer played at least one ranked game in it,
    // then soft-reset RP for the new month!
    if wins + losses > 0 {
        let final_tier = tier_for_rp(rp);
        tx.execute(
            "INSERT INTO ranked_season_history (
                account_id, season_id, final_rp, peak_rp, final_tier_id,
                wins, losses, reward_claimed, archived_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)
             ON CONFLICT DO NOTHING;",
            db_params![
                account_id,
                stored_season,
                rp,
                peak_rp,
                final_tier.id,
                wins,
                losses,
                now
            ],
        )?;
    }

    let reset_rp = (1000 + (rp - 1000) / 2).max(950);
    tx.execute(
        "UPDATE accounts
         SET ranked_season_id = ?1,
             ranked_rp = ?2,
             ranked_peak_rp = ?2,
             ranked_wins = 0,
             ranked_losses = 0,
             ranked_win_streak = 0
         WHERE id = ?3;",
        db_params![active_season, reset_rp, account_id],
    )?;

    Ok(active_season)
}

/// Poké Ball tier definition mapped to `manifest.json` ball icons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankTierInfo {
    pub id: String,
    pub name: String,
    pub item_key: String,
    pub min_rp: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_tier_rp: Option<i64>,
    pub first_reach_gold: i64,
    pub first_reach_dust: i64,
}

const RANK_TIERS: &[(&str, &str, &str, i64, Option<i64>, i64, i64)] = &[
    ("poke_ball", "Poké Ball", "poke_ball", 0, Some(1100), 0, 0),
    ("great_ball", "Great Ball", "great_ball", 1100, Some(1300), 150, 80),
    ("ultra_ball", "Ultra Ball", "ultra_ball", 1300, Some(1550), 250, 150),
    ("premier_ball", "Premier Ball", "premier_ball", 1550, Some(1800), 400, 250),
    ("master_ball", "Master Ball", "master_ball", 1800, None, 600, 500),
];

/// Returns the ordered list of all 5 Poké Ball rank tiers.
pub fn all_rank_tiers() -> Vec<RankTierInfo> {
    RANK_TIERS
        .iter()
        .map(|&(id, name, item_key, min_rp, next_tier_rp, fg, fd)| RankTierInfo {
            id: id.to_string(),
            name: name.to_string(),
            item_key: item_key.to_string(),
            min_rp,
            next_tier_rp,
            first_reach_gold: fg,
            first_reach_dust: fd,
        })
        .collect()
}

/// Resolves the tier for a given `rp`.
pub fn tier_for_rp(rp: i64) -> RankTierInfo {
    let chosen = RANK_TIERS
        .iter()
        .rev()
        .find(|&&(_, _, _, min_rp, _, _, _)| rp >= min_rp)
        .unwrap_or(&RANK_TIERS[0]);
    RankTierInfo {
        id: chosen.0.to_string(),
        name: chosen.1.to_string(),
        item_key: chosen.2.to_string(),
        min_rp: chosen.3,
        next_tier_rp: chosen.4,
        first_reach_gold: chosen.5,
        first_reach_dust: chosen.6,
    }
}

/// Computes Elo delta for winner and loser, with win-streak bonus (+5 at streak >= 2)
/// and Poké Ball floor protection.
pub fn compute_elo_deltas(
    winner_rp: i64,
    loser_rp: i64,
    winner_next_streak: i64,
) -> (i64, i64) {
    let expected_win =
        1.0 / (1.0 + 10.0_f64.powf((loser_rp - winner_rp) as f64 / 400.0));
    let k = 32.0;
    let base_gain = ((k * (1.0 - expected_win)).round() as i64).clamp(16, 40);
    let streak_bonus = if winner_next_streak >= 2 { 5 } else { 0 };
    let winner_delta = base_gain + streak_bonus;

    let base_loss = ((k * (1.0 - expected_win)).round() as i64).clamp(12, 32);
    let loser_new_rp = if loser_rp < 1100 {
        let reduced_loss = base_loss.min(12);
        if loser_rp >= POKE_BALL_RP_FLOOR {
            (loser_rp - reduced_loss).max(POKE_BALL_RP_FLOOR)
        } else {
            (loser_rp - reduced_loss).max(0)
        }
    } else {
        (loser_rp - base_loss).max(0)
    };
    let loser_delta = loser_new_rp - loser_rp;
    (winner_delta, loser_delta)
}

/// Per-player Ranked PvP post-match rating update attached to `MatchEnded`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedPostMatchOutcome {
    pub old_rp: i64,
    pub new_rp: i64,
    pub rp_delta: i64,
    pub tier: RankTierInfo,
    pub promoted_tier: Option<RankTierInfo>,
    pub win_streak: i64,
    pub promotion_gold: i64,
    pub promotion_dust: i64,
}

/// Archived monthly Ranked Season record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedSeasonHistoryEntry {
    pub season_id: String,
    pub final_rp: i64,
    pub peak_rp: i64,
    pub final_tier_id: String,
    pub final_tier_name: String,
    pub wins: i64,
    pub losses: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub reward_claimed: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClaimSeasonRewardRequest {
    pub season_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimSeasonRewardResponse {
    pub season_id: String,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub gold_balance: i64,
    pub dust_balance: i64,
}

/// Response payload for `GET /api/ranked/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedStatusResponse {
    #[serde(default)]
    pub season_id: String,
    pub rp: i64,
    pub peak_rp: i64,
    pub wins: i64,
    pub losses: i64,
    pub win_streak: i64,
    pub tier: RankTierInfo,
    pub tiers: Vec<RankTierInfo>,
    pub claimed_tiers: Vec<String>,
    #[serde(default)]
    pub season_history: Vec<RankedSeasonHistoryEntry>,
}

/// Live lobby presence returned by `GET /api/lobby/presence`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyPresenceResponse {
    pub online_trainers: usize,
    pub ranked_queue_size: usize,
    pub quick_queue_size: usize,
    #[serde(default)]
    pub arena_queue_size: usize,
    pub active_matches: usize,
    #[serde(default)]
    pub ranked_queue_activity: String,
    #[serde(default)]
    pub quick_queue_activity: String,
    #[serde(default)]
    pub arena_queue_activity: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedLeaderboardRow {
    pub rank: usize,
    pub nickname: String,
    #[serde(default)]
    pub equipped_title: String,
    pub starter_class: String,
    pub rp: i64,
    pub peak_rp: i64,
    pub tier_id: String,
    pub tier_name: String,
    pub wins: i64,
    pub losses: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerLeaderboardRow {
    pub rank: usize,
    pub nickname: String,
    pub hero_class: String,
    pub highest_floor: i64,
    pub total_clears: i64,
    pub endless_mode: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeagueLeaderboardRow {
    pub rank: usize,
    pub nickname: String,
    #[serde(default)]
    pub equipped_title: String,
    pub starter_class: String,
    pub badges_count: i64,
    pub hof_count: i64,
    pub elite_hof_count: i64,
    pub pokedex_unique: i64,
}

/// Unified 3-tab leaderboard response for `GET /api/leaderboard`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderboardResponse {
    #[serde(default)]
    pub season_id: String,
    #[serde(default)]
    pub total_collectible: usize,
    pub pvp_ranked: Vec<RankedLeaderboardRow>,
    pub battle_tower: Vec<TowerLeaderboardRow>,
    pub league_masters: Vec<LeagueLeaderboardRow>,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

pub enum RankedError {
    Auth(AuthError),
    SeasonRewardUnavailable(String),
    Internal,
}

impl From<AuthError> for RankedError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for RankedError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::SeasonRewardUnavailable(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "season_reward_unavailable",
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

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Atomically updates RP, win streaks, and first-reach tier rewards for a Ranked PvP match.
/// Returns a map from `account_id` -> `RankedPostMatchOutcome`.
pub async fn settle_ranked_match(
    db: &Db,
    p1_account_id: i64,
    p2_account_id: i64,
    winner_account_id: Option<i64>,
) -> Result<std::collections::HashMap<i64, RankedPostMatchOutcome>, DbError> {
    settle_ranked_match_with_verdict(
        db,
        p1_account_id,
        p2_account_id,
        winner_account_id,
        RankedIntegrityVerdict {
            rp_allowed: true,
            promotion_allowed: true,
            suspected_wintrade: false,
        },
    )
    .await
}

/// Like [`settle_ranked_match`], applying anti-wintrading verdict and deadlock-free account locks.
pub async fn settle_ranked_match_with_verdict(
    db: &Db,
    p1_account_id: i64,
    p2_account_id: i64,
    winner_account_id: Option<i64>,
    verdict: RankedIntegrityVerdict,
) -> Result<std::collections::HashMap<i64, RankedPostMatchOutcome>, DbError> {
    let now = unix_now_secs();
    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_accounts_ordered(p1_account_id, p2_account_id)?;
        let _ = ensure_account_ranked_season(&tx, p1_account_id, now)?;
        let _ = ensure_account_ranked_season(&tx, p2_account_id, now)?;
        let load = |id: i64| -> Result<(i64, i64, i64), DbError> {
            tx.query_row(
                "SELECT ranked_rp, ranked_peak_rp, ranked_win_streak
                 FROM accounts WHERE id = ?1;",
                db_params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        };
        let (p1_rp, p1_peak, p1_streak) = load(p1_account_id)?;
        let (p2_rp, p2_peak, p2_streak) = load(p2_account_id)?;

        let mut out = std::collections::HashMap::with_capacity(2);

        // Draw or blocked anti-wintrade match -> 0 RP change.
        let effective_winner = if verdict.rp_allowed {
            winner_account_id
        } else {
            None
        };
        let Some(winner_id) = effective_winner else {
            for (aid, rp, streak) in [(p1_account_id, p1_rp, p1_streak), (p2_account_id, p2_rp, p2_streak)] {
                out.insert(
                    aid,
                    RankedPostMatchOutcome {
                        old_rp: rp,
                        new_rp: rp,
                        rp_delta: 0,
                        tier: tier_for_rp(rp),
                        promoted_tier: None,
                        win_streak: streak,
                        promotion_gold: 0,
                        promotion_dust: 0,
                    },
                );
            }
            tx.commit()?;
            return Ok(out);
        };

        let (loser_id, win_old_rp, win_peak, win_streak_prev, lose_old_rp, lose_peak) =
            if winner_id == p1_account_id {
                (p2_account_id, p1_rp, p1_peak, p1_streak, p2_rp, p2_peak)
            } else {
                (p1_account_id, p2_rp, p2_peak, p2_streak, p1_rp, p1_peak)
            };

        let next_streak = win_streak_prev + 1;
        let (win_delta, lose_delta) = compute_elo_deltas(win_old_rp, lose_old_rp, next_streak);
        let win_new_rp = win_old_rp + win_delta;
        let lose_new_rp = (lose_old_rp + lose_delta).max(0);

        tx.execute(
            "UPDATE accounts
             SET ranked_rp = ?1,
                 ranked_peak_rp = ?2,
                 ranked_wins = ranked_wins + 1,
                 ranked_win_streak = ?3
             WHERE id = ?4;",
            db_params![win_new_rp, win_peak.max(win_new_rp), next_streak, winner_id],
        )?;
        tx.execute(
            "UPDATE accounts
             SET ranked_rp = ?1,
                 ranked_peak_rp = ?2,
                 ranked_losses = ranked_losses + 1,
                 ranked_win_streak = 0
             WHERE id = ?3;",
            db_params![lose_new_rp, lose_peak.max(lose_new_rp), loser_id],
        )?;

        // Check first-reach promotion rewards for every newly crossed tier!
        let mut claimed_tiers: HashSet<String> = tx
            .query_map(
                "SELECT tier_id FROM ranked_tier_claims WHERE account_id = ?1;",
                db_params![winner_id],
                |r| r.get::<String>(0),
            )?
            .into_iter()
            .collect();

        let old_tier = tier_for_rp(win_old_rp);
        let new_tier = tier_for_rp(win_new_rp);
        let mut promotion_gold = 0_i64;
        let mut promotion_dust = 0_i64;
        if verdict.promotion_allowed {
            for t in all_rank_tiers() {
                if t.min_rp > 0 && win_new_rp >= t.min_rp && !claimed_tiers.contains(&t.id) {
                    tx.execute(
                        "INSERT INTO ranked_tier_claims (account_id, tier_id, claimed_at)
                         VALUES (?1, ?2, ?3);",
                        db_params![winner_id, t.id, now],
                    )?;
                    promotion_gold += t.first_reach_gold;
                    promotion_dust += t.first_reach_dust;
                    claimed_tiers.insert(t.id);
                }
            }
            if promotion_gold > 0 || promotion_dust > 0 {
                tx.execute(
                    "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                    db_params![promotion_gold, promotion_dust, winner_id],
                )?;
            }
        }

        let promoted_tier = if new_tier.min_rp > old_tier.min_rp {
            Some(new_tier.clone())
        } else {
            None
        };

        out.insert(
            winner_id,
            RankedPostMatchOutcome {
                old_rp: win_old_rp,
                new_rp: win_new_rp,
                rp_delta: win_delta,
                tier: new_tier,
                promoted_tier,
                win_streak: next_streak,
                promotion_gold,
                promotion_dust,
            },
        );
        out.insert(
            loser_id,
            RankedPostMatchOutcome {
                old_rp: lose_old_rp,
                new_rp: lose_new_rp,
                rp_delta: lose_new_rp - lose_old_rp,
                tier: tier_for_rp(lose_new_rp),
                promoted_tier: None,
                win_streak: 0,
                promotion_gold: 0,
                promotion_dust: 0,
            },
        );

        tx.commit()?;
        Ok(out)
    })
    .await
}

/// `GET /api/ranked/status` (authenticated)
pub async fn ranked_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RankedStatusResponse>, RankedError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let status = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let season_id = ensure_account_ranked_season(&tx, account_id, now)?;
            let (rp, peak_rp, wins, losses, win_streak): (i64, i64, i64, i64, i64) = tx
                .query_row(
                    "SELECT ranked_rp, ranked_peak_rp, ranked_wins, ranked_losses, ranked_win_streak
                     FROM accounts WHERE id = ?1;",
                    db_params![account_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )?;
            let claimed_tiers = tx.query_map(
                "SELECT tier_id FROM ranked_tier_claims WHERE account_id = ?1;",
                db_params![account_id],
                |r| r.get::<String>(0),
            )?;
            let season_history = tx.query_map(
                "SELECT season_id, final_rp, peak_rp, final_tier_id, wins, losses, reward_claimed
                 FROM ranked_season_history
                 WHERE account_id = ?1
                 ORDER BY season_id DESC LIMIT 12;",
                db_params![account_id],
                |r| {
                    let final_tier_id: String = r.get(3)?;
                    let (rg, rd) = season_reward_for_tier(&final_tier_id);
                    let tier_name = all_rank_tiers()
                        .into_iter()
                        .find(|t| t.id == final_tier_id)
                        .map(|t| t.name)
                        .unwrap_or_else(|| "Poké Ball".to_string());
                    Ok(RankedSeasonHistoryEntry {
                        season_id: r.get(0)?,
                        final_rp: r.get(1)?,
                        peak_rp: r.get(2)?,
                        final_tier_id,
                        final_tier_name: tier_name,
                        wins: r.get(4)?,
                        losses: r.get(5)?,
                        reward_gold: rg,
                        reward_dust: rd,
                        reward_claimed: r.get::<i64>(6)? != 0,
                    })
                },
            )?;
            tx.commit()?;
            Ok(RankedStatusResponse {
                season_id,
                rp,
                peak_rp,
                wins,
                losses,
                win_streak,
                tier: tier_for_rp(rp),
                tiers: all_rank_tiers(),
                claimed_tiers,
                season_history,
            })
        })
        .await
        .map_err(|_| RankedError::Internal)?;

    Ok(Json(status))
}

/// `POST /api/ranked/claim-season` (authenticated): claims archived season-end gold & dust.
pub async fn claim_season_reward_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ClaimSeasonRewardRequest>,
) -> Result<Json<ClaimSeasonRewardResponse>, RankedError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let season_id = payload.season_id.trim().to_string();

    let res: Result<Result<ClaimSeasonRewardResponse, RankedError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let trust_state: String = tx
                .query_row(
                    "SELECT trust_state FROM account_trust WHERE account_id = ?1;",
                    db_params![account_id],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or_else(|| "clean".to_string());
            if is_shadow_or_worse(&trust_state) {
                return Ok(Err(RankedError::SeasonRewardUnavailable(
                    "Season reward is temporarily held pending fair-play review.".to_string(),
                )));
            }
            let row: Option<(String, i64)> = tx
                .query_row(
                    "SELECT final_tier_id, reward_claimed
                     FROM ranked_season_history
                     WHERE account_id = ?1 AND season_id = ?2;",
                    db_params![account_id, season_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((tier_id, claimed)) = row else {
                return Ok(Err(RankedError::SeasonRewardUnavailable(
                    "No archived record found for that season.".to_string(),
                )));
            };
            if claimed != 0 {
                return Ok(Err(RankedError::SeasonRewardUnavailable(
                    "Season reward already claimed.".to_string(),
                )));
            }
            let (reward_gold, reward_dust) = season_reward_for_tier(&tier_id);
            let updated = tx.execute(
                "UPDATE ranked_season_history SET reward_claimed = 1
                 WHERE account_id = ?1 AND season_id = ?2 AND reward_claimed = 0;",
                db_params![account_id, season_id],
            )?;
            if updated != 1 {
                return Ok(Err(RankedError::SeasonRewardUnavailable(
                    "Season reward already claimed.".to_string(),
                )));
            }
            tx.execute(
                "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                db_params![reward_gold, reward_dust, account_id],
            )?;
            let (gold_balance, dust_balance): (i64, i64) = tx.query_row(
                "SELECT gold, dust FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            tx.commit()?;
            Ok(Ok(ClaimSeasonRewardResponse {
                season_id,
                reward_gold,
                reward_dust,
                gold_balance,
                dust_balance,
            }))
        })
        .await;

    match res {
        Ok(Ok(resp)) => Ok(Json(resp)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(RankedError::Internal),
    }
}

/// `GET /api/lobby/presence` (authenticated)
pub async fn lobby_presence_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<LobbyPresenceResponse>, RankedError> {
    let _account = authenticate_bearer(&state, &headers).await?;
    Ok(Json(state.lobby.presence()))
}

/// `GET /api/leaderboard` (authenticated): returns PvP Ranked, Battle Tower, and League/Pokédex boards.
pub async fn leaderboard_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<LeaderboardResponse>, RankedError> {
    let _account = authenticate_bearer(&state, &headers).await?;
    let ttl_secs = state.config.anticheat.leaderboard_cache_ttl_secs;
    if ttl_secs > 0 {
        let guard = state
            .leaderboard_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some((cached_at, ref resp)) = *guard {
            if cached_at.elapsed() < std::time::Duration::from_secs(ttl_secs) {
                return Ok(Json(resp.clone()));
            }
        }
    }

    let resp = state
        .db
        .call(move |conn| {
            // 1. PvP Ranked board (excluding shadow-restricted / banned accounts and stale prior seasons)
            let active_season = current_season_id();
            let mut pvp_ranked = Vec::new();
            let pvp_rows = conn.query_map(
                "SELECT a.nickname, a.equipped_title, a.starter_class,
                        a.ranked_rp, a.ranked_peak_rp, a.ranked_wins, a.ranked_losses
                 FROM accounts a
                 LEFT JOIN account_trust tr ON tr.account_id = a.id
                 WHERE COALESCE(tr.trust_state, 'clean') NOT IN ('shadow_restricted', 'pending_wave_ban', 'banned')
                   AND (a.ranked_season_id = '' OR a.ranked_season_id = ?1)
                 ORDER BY a.ranked_rp DESC, a.ranked_wins DESC, a.id ASC
                 LIMIT 50;",
                db_params![active_season],
                |r| {
                    Ok((
                        r.get::<String>(0)?,
                        r.get::<String>(1)?,
                        r.get::<String>(2)?,
                        r.get::<i64>(3)?,
                        r.get::<i64>(4)?,
                        r.get::<i64>(5)?,
                        r.get::<i64>(6)?,
                    ))
                },
            )?;
            for (i, (nickname, equipped_title, starter_class, rp, peak_rp, wins, losses)) in
                pvp_rows.into_iter().enumerate()
            {
                let tier = tier_for_rp(rp);
                pvp_ranked.push(RankedLeaderboardRow {
                    rank: i + 1,
                    nickname,
                    equipped_title,
                    starter_class,
                    rp,
                    peak_rp,
                    tier_id: tier.id,
                    tier_name: tier.name,
                    wins,
                    losses,
                });
            }

            // 2. Battle Tower Top Climbers
            let mut battle_tower = Vec::new();
            let tower_rows = conn.query_map(
                "SELECT a.nickname,
                        (SELECT tr2.hero_class FROM tower_runs tr2
                         WHERE tr2.account_id = a.id
                         ORDER BY tr2.highest_floor_cleared DESC, tr2.wins DESC, tr2.id DESC
                         LIMIT 1) AS best_class,
                        MAX(tr.highest_floor_cleared) AS best_floor,
                        SUM(CASE WHEN tr.highest_floor_cleared >= 7 THEN 1 ELSE 0 END) AS clears,
                        MAX(tr.endless_mode) AS endless
                 FROM tower_runs tr
                 INNER JOIN accounts a ON a.id = tr.account_id
                 LEFT JOIN account_trust at ON at.account_id = a.id
                 WHERE tr.highest_floor_cleared > 0
                   AND COALESCE(at.trust_state, 'clean') NOT IN ('shadow_restricted', 'pending_wave_ban', 'banned')
                 GROUP BY a.id, a.nickname
                 ORDER BY best_floor DESC, clears DESC, a.id ASC
                 LIMIT 50;",
                db_params![],
                |r| {
                    Ok((
                        r.get::<String>(0)?,
                        r.get::<Option<String>>(1)?,
                        r.get::<i64>(2)?,
                        r.get::<i64>(3)?,
                        r.get::<i64>(4)?,
                    ))
                },
            )?;
            for (i, (nickname, hero_class, highest_floor, total_clears, endless)) in
                tower_rows.into_iter().enumerate()
            {
                battle_tower.push(TowerLeaderboardRow {
                    rank: i + 1,
                    nickname,
                    hero_class: hero_class.unwrap_or_else(|| "fire".to_string()),
                    highest_floor,
                    total_clears,
                    endless_mode: endless != 0,
                });
            }

            // 3. Pokemon League Masters & Pokédex Collectors
            let mut league_masters = Vec::new();
            let league_rows = conn.query_map(
                "SELECT a.nickname,
                        a.equipped_title,
                        a.starter_class,
                        (SELECT COUNT(*) FROM league_progress lp
                         WHERE lp.account_id = a.id AND lp.difficulty = 'normal' AND lp.boss_id LIKE 'gym_%') AS badges,
                        (SELECT COUNT(*) FROM league_hall_of_fame h
                         WHERE h.account_id = a.id) AS hof_count,
                        (SELECT COUNT(*) FROM league_hall_of_fame h
                         WHERE h.account_id = a.id AND h.difficulty = 'elite') AS elite_hof_count,
                        (SELECT COUNT(*) FROM collection c
                         WHERE c.account_id = a.id AND (c.normal_count + c.golden_count) > 0) AS dex_unique
                 FROM accounts a
                 LEFT JOIN account_trust at ON at.account_id = a.id
                 WHERE COALESCE(at.trust_state, 'clean') NOT IN ('shadow_restricted', 'pending_wave_ban', 'banned')
                 ORDER BY elite_hof_count DESC, hof_count DESC, badges DESC, dex_unique DESC, a.id ASC
                 LIMIT 50;",
                db_params![],
                |r| {
                    Ok((
                        r.get::<String>(0)?,
                        r.get::<String>(1)?,
                        r.get::<String>(2)?,
                        r.get::<i64>(3)?,
                        r.get::<i64>(4)?,
                        r.get::<i64>(5)?,
                        r.get::<i64>(6)?,
                    ))
                },
            )?;
            for (
                i,
                (
                    nickname,
                    equipped_title,
                    starter_class,
                    badges_count,
                    hof_count,
                    elite_hof_count,
                    pokedex_unique,
                ),
            ) in league_rows.into_iter().enumerate()
            {
                league_masters.push(LeagueLeaderboardRow {
                    rank: i + 1,
                    nickname,
                    equipped_title,
                    starter_class,
                    badges_count,
                    hof_count,
                    elite_hof_count,
                    pokedex_unique,
                });
            }

            let total_collectible = CardDatabase::standard_core().collectible_cards().count();

            Ok(LeaderboardResponse {
                season_id: current_season_id(),
                total_collectible,
                pvp_ranked,
                battle_tower,
                league_masters,
            })
        })
        .await
        .map_err(|_| RankedError::Internal)?;

    if ttl_secs > 0 {
        let mut guard = state
            .leaderboard_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *guard = Some((std::time::Instant::now(), resp.clone()));
    }

    Ok(Json(resp))
}
