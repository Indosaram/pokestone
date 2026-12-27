//! Gameplay-currency economy, match reward settlement, daily repeatable quests,
//! and anti-farm enforcement for `pokestone-server`.
//!
//! Strict policy invariants:
//! - 100% gameplay-earned currency (zero IAP, zero monetization, zero direct card buying).
//! - Concede-farming floor: matches must reach `turns_played >= 4` OR `duration_secs >= 60`
//!   to award match coins or advance quests.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::db::{Db, DbError};
use crate::gacha::{LEGENDARY_PITY_THRESHOLD, PACK_COST_GOLD};
use crate::AppState;

/// Gold awarded for winning an AI match.
pub const AI_WIN_GOLD: i64 = 30;
/// Gold awarded for losing a legitimate AI match.
pub const AI_LOSS_GOLD: i64 = 10;
/// Gold awarded for winning an online PvP match.
pub const PVP_WIN_GOLD: i64 = 50;
/// Gold awarded for losing a legitimate online PvP match.
pub const PVP_LOSS_GOLD: i64 = 15;
/// Gold awarded for completing a daily repeatable quest.
pub const DAILY_QUEST_REWARD_GOLD: i64 = 100;

/// Minimum turns played required to pass the anti-farm floor (unless duration floor is met).
pub const MIN_REWARD_TURNS: u32 = 4;
/// Minimum match duration in seconds required to pass the anti-farm floor (unless turn floor is met).
pub const MIN_REWARD_DURATION_SECS: u64 = 60;

/// Match queue mode for reward calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchMode {
    Ai,
    Pvp,
}

/// Active or completed daily repeatable quest summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestSummary {
    pub id: i64,
    pub quest_type: String,
    pub description: String,
    pub target_count: i64,
    pub progress: i64,
    pub reward_gold: i64,
    pub completed: bool,
    pub claimed: bool,
}

/// Result of settling rewards for a finished match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchRewardSettlement {
    pub eligible: bool,
    pub anti_farm_blocked: bool,
    pub mode: MatchMode,
    pub won: bool,
    pub turns_played: u32,
    pub duration_secs: u64,
    pub match_gold: i64,
    pub quest_gold: i64,
    pub total_gold_awarded: i64,
    pub new_gold_balance: i64,
    pub completed_quests: Vec<QuestSummary>,
    #[serde(default)]
    pub quest_updates: Vec<QuestSummary>,
}

/// Response payload for `GET /api/economy/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EconomyStatusResponse {
    pub gold: i64,
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
    pub pity_threshold: i64,
    pub pack_cost_gold: i64,
    pub quests: Vec<QuestSummary>,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

/// HTTP error type for economy endpoints.
pub enum EconomyError {
    Auth(AuthError),
    Internal,
}

impl From<AuthError> for EconomyError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for EconomyError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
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

/// Returns `true` if a completed match satisfies the anti-farm floor
/// (`turns_played >= 4 || duration_secs >= 60`).
pub const fn is_reward_eligible(turns_played: u32, duration_secs: u64) -> bool {
    turns_played >= MIN_REWARD_TURNS || duration_secs >= MIN_REWARD_DURATION_SECS
}

/// Returns the base coin reward for a legitimate completed match.
pub const fn base_match_reward(mode: MatchMode, won: bool) -> i64 {
    match (mode, won) {
        (MatchMode::Ai, true) => AI_WIN_GOLD,
        (MatchMode::Ai, false) => AI_LOSS_GOLD,
        (MatchMode::Pvp, true) => PVP_WIN_GOLD,
        (MatchMode::Pvp, false) => PVP_LOSS_GOLD,
    }
}

fn quest_description(quest_type: &str, target_count: i64) -> String {
    match quest_type {
        "play_matches" => format!("Play {target_count} legitimate matches"),
        "win_matches" => format!("Win {target_count} legitimate matches"),
        other => format!("Complete quest: {other} ({target_count})"),
    }
}

/// Ensures an account has active unclaimed daily repeatable quests seeded.
pub fn ensure_daily_quests(
    conn: &Connection,
    account_id: i64,
    now: i64,
) -> Result<(), rusqlite::Error> {
    let default_quests = [("play_matches", 3_i64), ("win_matches", 2_i64)];

    for (quest_type, target_count) in default_quests {
        let active_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM quests
             WHERE account_id = ?1 AND quest_type = ?2 AND claimed = 0;",
            params![account_id, quest_type],
            |row| row.get(0),
        )?;
        if active_count == 0 {
            conn.execute(
                "INSERT INTO quests (
                    account_id, quest_type, target_count, progress, reward_gold,
                    completed, claimed, created_at, updated_at
                ) VALUES (?1, ?2, ?3, 0, ?4, 0, 0, ?5, ?5);",
                params![
                    account_id,
                    quest_type,
                    target_count,
                    DAILY_QUEST_REWARD_GOLD,
                    now
                ],
            )?;
        }
    }
    Ok(())
}

/// Lists active (unclaimed) quests for an account.
pub fn list_active_quests(
    conn: &Connection,
    account_id: i64,
) -> Result<Vec<QuestSummary>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, quest_type, target_count, progress, reward_gold, completed, claimed
         FROM quests
         WHERE account_id = ?1 AND claimed = 0
         ORDER BY id ASC;",
    )?;
    let rows = stmt.query_map(params![account_id], |row| {
        let quest_type: String = row.get(1)?;
        let target_count: i64 = row.get(2)?;
        Ok(QuestSummary {
            id: row.get(0)?,
            description: quest_description(&quest_type, target_count),
            quest_type,
            target_count,
            progress: row.get(3)?,
            reward_gold: row.get(4)?,
            completed: row.get::<_, i64>(5)? != 0,
            claimed: row.get::<_, i64>(6)? != 0,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn match_mode_str(mode: MatchMode) -> &'static str {
    match mode {
        MatchMode::Ai => "ai",
        MatchMode::Pvp => "pvp",
    }
}

fn settle_account_in_tx(
    tx: &Connection,
    account_id: i64,
    mode: MatchMode,
    won: bool,
    turns_played: u32,
    duration_secs: u64,
    now: i64,
) -> Result<MatchRewardSettlement, rusqlite::Error> {
    let eligible = is_reward_eligible(turns_played, duration_secs);
    ensure_daily_quests(tx, account_id, now)?;

    if !eligible {
        let balance: i64 = tx.query_row(
            "SELECT gold FROM accounts WHERE id = ?1;",
            params![account_id],
            |row| row.get(0),
        )?;
        return Ok(MatchRewardSettlement {
            eligible: false,
            anti_farm_blocked: true,
            mode,
            won,
            turns_played,
            duration_secs,
            match_gold: 0,
            quest_gold: 0,
            total_gold_awarded: 0,
            new_gold_balance: balance,
            completed_quests: Vec::new(),
            quest_updates: Vec::new(),
        });
    }

    let match_gold = base_match_reward(mode, won);
    let active_quests = list_active_quests(tx, account_id)?;

    let mut quest_gold = 0_i64;
    let mut completed_quests = Vec::new();
    let mut quest_updates = Vec::new();

    for mut q in active_quests {
        let delta = match q.quest_type.as_str() {
            "play_matches" => 1_i64,
            "win_matches" => {
                if won {
                    1_i64
                } else {
                    0_i64
                }
            }
            _ => 0_i64,
        };
        if delta == 0 {
            continue;
        }
        let new_progress = (q.progress + delta).min(q.target_count);
        let now_completed = new_progress >= q.target_count;
        let now_claimed = now_completed;

        tx.execute(
            "UPDATE quests
             SET progress = ?1, completed = ?2, claimed = ?3, updated_at = ?4
             WHERE id = ?5;",
            params![
                new_progress,
                if now_completed { 1_i64 } else { 0_i64 },
                if now_claimed { 1_i64 } else { 0_i64 },
                now,
                q.id
            ],
        )?;

        q.progress = new_progress;
        q.completed = now_completed;
        q.claimed = now_claimed;

        if now_completed {
            quest_gold += q.reward_gold;
            completed_quests.push(q.clone());
        }
        quest_updates.push(q);
    }

    // Re-seed repeatable daily quests if any were completed & claimed.
    if !completed_quests.is_empty() {
        ensure_daily_quests(tx, account_id, now)?;
    }

    let total_gold_awarded = match_gold + quest_gold;
    tx.execute(
        "UPDATE accounts SET gold = gold + ?1 WHERE id = ?2;",
        params![total_gold_awarded, account_id],
    )?;

    let new_gold_balance: i64 = tx.query_row(
        "SELECT gold FROM accounts WHERE id = ?1;",
        params![account_id],
        |row| row.get(0),
    )?;

    Ok(MatchRewardSettlement {
        eligible: true,
        anti_farm_blocked: false,
        mode,
        won,
        turns_played,
        duration_secs,
        match_gold,
        quest_gold,
        total_gold_awarded,
        new_gold_balance,
        completed_quests,
        quest_updates,
    })
}

/// Atomically settles match rewards and daily repeatable quest progression for `account_id`.
///
/// Enforces the anti-farm floor (`turns_played >= 4 || duration_secs >= 60`):
/// instant concedes (e.g. turn 1, 5s) award 0 coins and do not advance quests.
pub async fn settle_match_reward(
    db: &Db,
    account_id: i64,
    mode: MatchMode,
    won: bool,
    turns_played: u32,
    duration_secs: u64,
) -> Result<MatchRewardSettlement, DbError> {
    let now = unix_now_secs();

    db.call(move |conn| {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let settlement = settle_account_in_tx(
            &tx,
            account_id,
            mode,
            won,
            turns_played,
            duration_secs,
            now,
        )?;
        tx.commit()?;
        Ok(settlement)
    })
    .await
}

/// Atomically and idempotently settles match rewards for all human participants of `match_id`
/// in a single SQLite `IMMEDIATE` transaction.
///
/// - For PvP matches: settles BOTH `p1_account_id` and `p2_account_id` (winner + loser) once.
/// - For AI matches: settles `p1_account_id` once (`p2_account_id` is `None`).
/// - Keyed by `(match_id, account_id)` in `match_reward_settlements`, so repeated invocations
///   with the same `match_id` return the cached settlement and NEVER double-credit gold or quests.
#[allow(clippy::too_many_arguments)]
pub async fn settle_match_rewards_idempotent(
    db: &Db,
    match_id: &str,
    mode: MatchMode,
    battlefield: &str,
    p1_account_id: i64,
    p2_account_id: Option<i64>,
    winner_account_id: Option<i64>,
    turns_played: u32,
    duration_secs: u64,
) -> Result<HashMap<i64, MatchRewardSettlement>, DbError> {
    let now = unix_now_secs();
    let match_id = match_id.to_string();
    let battlefield = battlefield.to_string();
    let mode_str = match_mode_str(mode).to_string();

    let mut participants = vec![(p1_account_id, winner_account_id == Some(p1_account_id))];
    if let Some(p2_id) = p2_account_id {
        if p2_id != p1_account_id {
            participants.push((p2_id, winner_account_id == Some(p2_id)));
        }
    }

    db.call(move |conn| {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

        tx.execute(
            "INSERT INTO matches (
                id, mode, player1_id, player2_id, winner_id,
                turns, duration_secs, battlefield, status, created_at, finished_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'finished', ?9, ?9)
             ON CONFLICT(id) DO UPDATE SET
                winner_id = excluded.winner_id,
                turns = excluded.turns,
                duration_secs = excluded.duration_secs,
                status = 'finished',
                finished_at = excluded.finished_at;",
            params![
                match_id,
                mode_str,
                p1_account_id,
                p2_account_id,
                winner_account_id,
                turns_played as i64,
                duration_secs as i64,
                battlefield,
                now
            ],
        )?;

        let mut results = HashMap::with_capacity(participants.len());

        for (account_id, won) in participants {
            let existing_json: Option<String> = tx
                .query_row(
                    "SELECT settlement_json
                     FROM match_reward_settlements
                     WHERE match_id = ?1 AND account_id = ?2;",
                    params![match_id, account_id],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(raw) = existing_json {
                let cached: MatchRewardSettlement =
                    serde_json::from_str(&raw).map_err(|err| {
                        rusqlite::Error::FromSqlConversionFailure(
                            0,
                            rusqlite::types::Type::Text,
                            Box::new(err),
                        )
                    })?;
                results.insert(account_id, cached);
                continue;
            }

            let settlement = settle_account_in_tx(
                &tx,
                account_id,
                mode,
                won,
                turns_played,
                duration_secs,
                now,
            )?;

            let settlement_json = serde_json::to_string(&settlement).map_err(|err| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(err))
            })?;

            tx.execute(
                "INSERT INTO match_reward_settlements (
                    match_id, account_id, mode, won, turns_played, duration_secs,
                    eligible, match_gold, quest_gold, total_gold_awarded,
                    new_gold_balance, settlement_json, settled_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13);",
                params![
                    match_id,
                    account_id,
                    mode_str,
                    if won { 1_i64 } else { 0_i64 },
                    turns_played as i64,
                    duration_secs as i64,
                    if settlement.eligible { 1_i64 } else { 0_i64 },
                    settlement.match_gold,
                    settlement.quest_gold,
                    settlement.total_gold_awarded,
                    settlement.new_gold_balance,
                    settlement_json,
                    now
                ],
            )?;

            results.insert(account_id, settlement);
        }

        tx.commit()?;
        Ok(results)
    })
    .await
}

/// `GET /api/economy/status` (authenticated)
pub async fn economy_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EconomyStatusResponse>, EconomyError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let status = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            ensure_daily_quests(&tx, account_id, now)?;

            let (gold, welcome_packs_remaining, pity_counter): (i64, i64, i64) = tx.query_row(
                "SELECT gold, welcome_packs_remaining, pity_counter
                 FROM accounts
                 WHERE id = ?1;",
                params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let quests = list_active_quests(&tx, account_id)?;
            tx.commit()?;

            Ok(EconomyStatusResponse {
                gold,
                welcome_packs_remaining,
                pity_counter,
                pity_threshold: LEGENDARY_PITY_THRESHOLD,
                pack_cost_gold: PACK_COST_GOLD,
                quests,
            })
        })
        .await
        .map_err(|_| EconomyError::Internal)?;

    Ok(Json(status))
}
