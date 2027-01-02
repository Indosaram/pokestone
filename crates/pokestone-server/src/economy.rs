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
use pokestone_core::{HeroClass, MatchBattleStats};
use rand::{rngs::OsRng, Rng};
use crate::db::{DbQuery, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::anticheat::{add_daily_usage, load_daily_usage, AntiCheatConfig};
use crate::auth::{authenticate_bearer, AuthError};
use crate::db::{Db, DbError};
use crate::gacha::{
    hero_class_to_starter_slug, list_class_pack_tickets, CLASS_PACK_COST_GOLD,
    LEGENDARY_PITY_THRESHOLD, PACK_COST_GOLD,
};
use crate::quests::{
    challenge_quest_delta, challenge_quest_description, generate_challenge_params,
    record_match_career_and_quests_in_tx, AchievementSummary, ChallengeQuestDef, StoryStepSummary,
    WeeklyQuestItem, ACTIVE_CHALLENGE_QUEST_SLOTS, CHALLENGE_QUEST_POOL,
};
use crate::tower::today_daily_key;
use crate::AppState;

/// Gold awarded for winning an AI match.
pub const AI_WIN_GOLD: i64 = 30;
/// Gold awarded for losing a legitimate AI match.
pub const AI_LOSS_GOLD: i64 = 10;
/// Gold awarded for winning an online PvP match.
pub const PVP_WIN_GOLD: i64 = 50;
/// Gold awarded for losing a legitimate online PvP match.
pub const PVP_LOSS_GOLD: i64 = 15;
/// Gold awarded for winning a Ranked PvP match.
pub const RANKED_WIN_GOLD: i64 = 60;
/// Gold awarded for losing a legitimate Ranked PvP match.
pub const RANKED_LOSS_GOLD: i64 = 20;
/// Gold awarded for winning a Pokemon League boss match.
pub const LEAGUE_WIN_GOLD: i64 = 45;
/// Gold awarded for losing a legitimate Pokemon League boss match.
pub const LEAGUE_LOSS_GOLD: i64 = 15;
/// Gold awarded for winning a Battle Tower floor battle.
pub const TOWER_WIN_GOLD: i64 = 35;
/// Gold awarded for losing a legitimate Battle Tower floor battle.
pub const TOWER_LOSS_GOLD: i64 = 10;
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
    Custom,
    League,
    Tower,
    Ranked,
    Arena,
}

/// Active or completed repeatable quest summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestSummary {
    pub id: i64,
    pub quest_type: String,
    pub description: String,
    pub target_count: i64,
    pub progress: i64,
    pub reward_gold: i64,
    #[serde(default)]
    pub reward_dust: i64,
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
    #[serde(default)]
    pub match_dust: i64,
    #[serde(default)]
    pub quest_dust: i64,
    #[serde(default)]
    pub total_dust_awarded: i64,
    #[serde(default)]
    pub new_dust_balance: i64,
    pub completed_quests: Vec<QuestSummary>,
    #[serde(default)]
    pub quest_updates: Vec<QuestSummary>,
    #[serde(default)]
    pub newly_completed_weekly: Vec<WeeklyQuestItem>,
    #[serde(default)]
    pub newly_completed_story: Vec<StoryStepSummary>,
    #[serde(default)]
    pub newly_unlocked_achievements: Vec<AchievementSummary>,
    #[serde(default)]
    pub claimable_quests_count: i64,
}

/// Response payload for `GET /api/economy/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EconomyStatusResponse {
    pub gold: i64,
    #[serde(default)]
    pub dust: i64,
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
    pub pity_threshold: i64,
    pub pack_cost_gold: i64,
    #[serde(default)]
    pub class_pack_cost_gold: i64,
    #[serde(default)]
    pub class_pack_tickets: HashMap<String, i64>,
    pub quests: Vec<QuestSummary>,
    #[serde(default)]
    pub challenge_quests: Vec<QuestSummary>,
}

/// Request payload for `POST /api/economy/quests/reroll`.
#[derive(Debug, Clone, Deserialize)]
pub struct RerollQuestRequest {
    pub quest_id: i64,
}

/// Response payload for `POST /api/economy/quests/reroll`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RerollQuestResponse {
    pub challenge_quests: Vec<QuestSummary>,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

/// HTTP error type for economy endpoints.
pub enum EconomyError {
    Auth(AuthError),
    QuestNotFound,
    QuestRerollLimited(String),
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
            Self::QuestNotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "quest_not_found",
                    message: "Challenge quest not found.".to_string(),
                }),
            )
                .into_response(),
            Self::QuestRerollLimited(msg) => (
                StatusCode::TOO_MANY_REQUESTS,
                Json(ErrorBody {
                    error: "quest_reroll_limit",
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
        (MatchMode::Custom, _) => 0,
        (MatchMode::Ranked, true) => RANKED_WIN_GOLD,
        (MatchMode::Ranked, false) => RANKED_LOSS_GOLD,
        (MatchMode::League, true) => LEAGUE_WIN_GOLD,
        (MatchMode::League, false) => LEAGUE_LOSS_GOLD,
        (MatchMode::Tower, true) => TOWER_WIN_GOLD,
        (MatchMode::Tower, false) => TOWER_LOSS_GOLD,
        (MatchMode::Arena, true) => 40,
        (MatchMode::Arena, false) => 15,
    }
}

/// Returns the base Pocket Dust reward for a legitimate completed match.
pub const fn base_match_dust(mode: MatchMode, won: bool) -> i64 {
    match (mode, won) {
        (MatchMode::Ai, true) => 15,
        (MatchMode::Ai, false) => 5,
        (MatchMode::Pvp, true) => 25,
        (MatchMode::Pvp, false) => 10,
        (MatchMode::Custom, _) => 0,
        (MatchMode::Ranked, true) => 30,
        (MatchMode::Ranked, false) => 12,
        (MatchMode::League, true) => 25,
        (MatchMode::League, false) => 10,
        (MatchMode::Tower, true) => 20,
        (MatchMode::Tower, false) => 8,
        (MatchMode::Arena, true) => 25,
        (MatchMode::Arena, false) => 10,
    }
}

/// Ensures an account has `ACTIVE_CHALLENGE_QUEST_SLOTS` active unclaimed rotating challenge quests.
pub fn ensure_challenge_quests<C: DbQuery>(
    conn: &C,
    account_id: i64,
    now: i64,
) -> Result<(), DbError> {
    let existing = list_active_challenge_quests(conn, account_id)?;
    let mut active_types: Vec<String> = existing.iter().map(|q| q.quest_type.clone()).collect();
    if active_types.len() >= ACTIVE_CHALLENGE_QUEST_SLOTS {
        return Ok(());
    }
    let mut rng = OsRng;
    while active_types.len() < ACTIVE_CHALLENGE_QUEST_SLOTS {
        let candidates: Vec<&ChallengeQuestDef> = CHALLENGE_QUEST_POOL
            .iter()
            .filter(|def| !active_types.iter().any(|a| a == def.quest_type))
            .collect();
        let chosen = if !candidates.is_empty() {
            candidates[rng.gen_range(0..candidates.len())]
        } else {
            &CHALLENGE_QUEST_POOL[0]
        };
        let params_json = generate_challenge_params(chosen.quest_type);
        conn.execute(
            "INSERT INTO challenge_quests (
                account_id, quest_type, params_json, target_count, progress, reward_gold, reward_dust,
                completed, claimed, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, 0, 0, ?7, ?7);",
            db_params![
                account_id,
                chosen.quest_type,
                params_json,
                chosen.target_count,
                chosen.reward_gold,
                chosen.reward_dust,
                now
            ],
        )?;
        active_types.push(chosen.quest_type.to_string());
    }
    Ok(())
}

fn list_active_challenge_quests_with_params<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<Vec<(QuestSummary, String)>, DbError> {
    conn.query_map(
        "SELECT id, quest_type, params_json, target_count, progress, reward_gold, reward_dust, completed, claimed
         FROM challenge_quests
         WHERE account_id = ?1 AND claimed = 0
         ORDER BY id ASC;",
        db_params![account_id],
        |row| {
            let quest_type: String = row.get(1)?;
            let params_json: String = row.get(2)?;
            let target_count: i64 = row.get(3)?;
            Ok((
                QuestSummary {
                    id: row.get(0)?,
                    description: challenge_quest_description(&quest_type, target_count, &params_json),
                    quest_type,
                    target_count,
                    progress: row.get(4)?,
                    reward_gold: row.get(5)?,
                    reward_dust: row.get(6)?,
                    completed: row.get::<i64>(7)? != 0,
                    claimed: row.get::<i64>(8)? != 0,
                },
                params_json,
            ))
        },
    )
}

/// Lists active (unclaimed) gameplay challenge quests for `account_id`.
pub fn list_active_challenge_quests<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<Vec<QuestSummary>, DbError> {
    Ok(list_active_challenge_quests_with_params(conn, account_id)?
        .into_iter()
        .map(|(q, _)| q)
        .collect())
}

/// Ensures an account has active unclaimed daily repeatable quests seeded.
pub fn ensure_daily_quests<C: DbQuery>(
    conn: &C,
    account_id: i64,
    now: i64,
) -> Result<(), DbError> {
    let default_quests = [("play_matches", 3_i64), ("win_matches", 2_i64)];

    for (quest_type, target_count) in default_quests {
        let active_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM quests
             WHERE account_id = ?1 AND quest_type = ?2 AND claimed = 0;",
            db_params![account_id, quest_type],
            |row| row.get(0),
        )?;
        if active_count == 0 {
            conn.execute(
                "INSERT INTO quests (
                    account_id, quest_type, target_count, progress, reward_gold,
                    completed, claimed, created_at, updated_at
                ) VALUES (?1, ?2, ?3, 0, ?4, 0, 0, ?5, ?5);",
                db_params![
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
pub fn list_active_quests<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<Vec<QuestSummary>, DbError> {
    conn.query_map(
        "SELECT id, quest_type, target_count, progress, reward_gold, completed, claimed
         FROM quests
         WHERE account_id = ?1 AND claimed = 0
         ORDER BY id ASC;",
        db_params![account_id],
        |row| {
            let quest_type: String = row.get(1)?;
            let target_count: i64 = row.get(2)?;
            Ok(QuestSummary {
                id: row.get(0)?,
                description: challenge_quest_description(&quest_type, target_count, "{}"),
                quest_type,
                target_count,
                progress: row.get(3)?,
                reward_gold: row.get(4)?,
                reward_dust: 0,
                completed: row.get::<i64>(5)? != 0,
                claimed: row.get::<i64>(6)? != 0,
            })
        },
    )
}

fn match_mode_str(mode: MatchMode) -> &'static str {
    match mode {
        MatchMode::Ai => "ai",
        MatchMode::Pvp => "pvp",
        MatchMode::Custom => "custom",
        MatchMode::League => "league",
        MatchMode::Tower => "tower",
        MatchMode::Ranked => "ranked",
        MatchMode::Arena => "arena",
    }
}

#[allow(clippy::too_many_arguments)]
fn settle_account_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    mode: MatchMode,
    won: bool,
    turns_played: u32,
    duration_secs: u64,
    battle_stats: MatchBattleStats,
    player_class: Option<HeroClass>,
    meaningful_actions: u32,
    ac: &AntiCheatConfig,
    day_key: &str,
    now: i64,
) -> Result<MatchRewardSettlement, DbError> {
    let base_eligible = mode != MatchMode::Custom && is_reward_eligible(turns_played, duration_secs);
    let actions_ok = ac.min_meaningful_actions_for_reward == 0
        || meaningful_actions >= ac.min_meaningful_actions_for_reward;
    let eligible = base_eligible && actions_ok;
    ensure_daily_quests(tx, account_id, now)?;
    ensure_challenge_quests(tx, account_id, now)?;

    if !eligible {
        let (balance, dust_balance): (i64, i64) = tx.query_row(
            "SELECT gold, dust FROM accounts WHERE id = ?1;",
            db_params![account_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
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
            match_dust: 0,
            quest_dust: 0,
            total_dust_awarded: 0,
            new_dust_balance: dust_balance,
            completed_quests: Vec::new(),
            quest_updates: Vec::new(),
            newly_completed_weekly: Vec::new(),
            newly_completed_story: Vec::new(),
            newly_unlocked_achievements: Vec::new(),
            claimable_quests_count: 0,
        });
    }

    let daily_usage = load_daily_usage(tx, account_id, day_key)?;
    let raw_match_gold = base_match_reward(mode, won);
    let raw_match_dust = base_match_dust(mode, won);
    let match_gold = if ac.daily_match_gold_cap > 0 {
        let remaining = (ac.daily_match_gold_cap - daily_usage.match_gold_earned).max(0);
        raw_match_gold.min(remaining)
    } else {
        raw_match_gold
    };
    let match_dust = if ac.daily_match_gold_cap > 0 && raw_match_gold > 0 && match_gold == 0 {
        0
    } else {
        raw_match_dust
    };

    let active_quests = list_active_quests(tx, account_id)?;
    let active_challenges = list_active_challenge_quests_with_params(tx, account_id)?;
    let player_class_slug = player_class.map(hero_class_to_starter_slug);

    let mut quest_gold = 0_i64;
    let mut quest_dust = 0_i64;
    let mut completed_quests = Vec::new();
    let mut quest_updates = Vec::new();
    let mut completed_core_daily = 0_i64;
    let mut completed_challenge_daily = 0_i64;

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
        let under_daily_quest_cap = ac.daily_quest_completions_cap <= 0
            || (daily_usage.daily_quests_completed + completed_core_daily + completed_challenge_daily)
                < ac.daily_quest_completions_cap;
        if !under_daily_quest_cap {
            continue;
        }
        let new_progress = (q.progress + delta).min(q.target_count);
        let now_completed = new_progress >= q.target_count;
        let now_claimed = now_completed;

        tx.execute(
            "UPDATE quests
             SET progress = ?1, completed = ?2, claimed = ?3, updated_at = ?4
             WHERE id = ?5;",
            db_params![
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
            completed_core_daily += 1;
            completed_quests.push(q.clone());
        }
        quest_updates.push(q);
    }

    for (mut q, params_json) in active_challenges {
        let delta = challenge_quest_delta(
            &q.quest_type,
            &params_json,
            mode,
            won,
            battle_stats,
            player_class_slug,
        );
        if delta == 0 {
            continue;
        }
        let under_daily_quest_cap = ac.daily_quest_completions_cap <= 0
            || (daily_usage.daily_quests_completed + completed_core_daily + completed_challenge_daily)
                < ac.daily_quest_completions_cap;
        if !under_daily_quest_cap {
            continue;
        }
        let new_progress = (q.progress + delta).min(q.target_count);
        let now_completed = new_progress >= q.target_count;
        let now_claimed = now_completed;

        tx.execute(
            "UPDATE challenge_quests
             SET progress = ?1, completed = ?2, claimed = ?3, updated_at = ?4
             WHERE id = ?5;",
            db_params![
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
            quest_dust += q.reward_dust;
            completed_challenge_daily += 1;
            completed_quests.push(q.clone());
        }
        quest_updates.push(q);
    }

    let completed_daily_count = completed_core_daily + completed_challenge_daily;

    // Re-seed repeatable daily quests and rotate fresh challenge quests immediately.
    if completed_core_daily > 0 {
        ensure_daily_quests(tx, account_id, now)?;
    }
    if completed_challenge_daily > 0 {
        ensure_challenge_quests(tx, account_id, now)?;
    }

    // Record persistent career stats & advance weekly quests (manual claim).
    let newly_completed_weekly = record_match_career_and_quests_in_tx(
        tx,
        account_id,
        mode,
        won,
        battle_stats,
        player_class,
        now,
    )?;

    if match_gold > 0 || match_dust > 0 || completed_daily_count > 0 {
        add_daily_usage(
            tx,
            account_id,
            day_key,
            match_gold,
            match_dust,
            completed_daily_count,
            0,
            0,
            now,
        )?;
    }

    let total_gold_awarded = match_gold + quest_gold;
    let total_dust_awarded = match_dust + quest_dust;
    tx.execute(
        "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
        db_params![total_gold_awarded, total_dust_awarded, account_id],
    )?;

    let (new_gold_balance, new_dust_balance): (i64, i64) = tx.query_row(
        "SELECT gold, dust FROM accounts WHERE id = ?1;",
        db_params![account_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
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
        match_dust,
        quest_dust,
        total_dust_awarded,
        new_dust_balance,
        completed_quests,
        quest_updates,
        newly_completed_weekly,
        newly_completed_story: Vec::new(),
        newly_unlocked_achievements: Vec::new(),
        claimable_quests_count: 0,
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
    settle_match_reward_with_stats(
        db,
        account_id,
        mode,
        won,
        turns_played,
        duration_secs,
        MatchBattleStats::default(),
    )
    .await
}

/// Like [`settle_match_reward`], additionally crediting rotating gameplay challenge quests
/// from `battle_stats`.
pub async fn settle_match_reward_with_stats(
    db: &Db,
    account_id: i64,
    mode: MatchMode,
    won: bool,
    turns_played: u32,
    duration_secs: u64,
    battle_stats: MatchBattleStats,
) -> Result<MatchRewardSettlement, DbError> {
    let now = unix_now_secs();
    let day_key = today_daily_key();
    let ac = AntiCheatConfig::default();

    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_account(account_id)?;
        let settlement = settle_account_in_tx(
            &tx,
            account_id,
            mode,
            won,
            turns_played,
            duration_secs,
            battle_stats,
            None,
            u32::MAX,
            &ac,
            &day_key,
            now,
        )?;
        tx.commit()?;
        Ok(settlement)
    })
    .await
}

/// Atomically and idempotently settles match rewards for all human participants of `match_id`
/// in a single SQLite `IMMEDIATE` transaction.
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
    settle_match_rewards_idempotent_with_stats(
        db,
        match_id,
        mode,
        battlefield,
        p1_account_id,
        p2_account_id,
        winner_account_id,
        turns_played,
        duration_secs,
        MatchBattleStats::default(),
        MatchBattleStats::default(),
    )
    .await
}

/// Like [`settle_match_rewards_idempotent`], additionally passing per-seat `MatchBattleStats`.
#[allow(clippy::too_many_arguments)]
pub async fn settle_match_rewards_idempotent_with_stats(
    db: &Db,
    match_id: &str,
    mode: MatchMode,
    battlefield: &str,
    p1_account_id: i64,
    p2_account_id: Option<i64>,
    winner_account_id: Option<i64>,
    turns_played: u32,
    duration_secs: u64,
    p1_stats: MatchBattleStats,
    p2_stats: MatchBattleStats,
) -> Result<HashMap<i64, MatchRewardSettlement>, DbError> {
    settle_match_rewards_idempotent_with_policy(
        db,
        match_id,
        mode,
        battlefield,
        p1_account_id,
        p2_account_id,
        winner_account_id,
        turns_played,
        duration_secs,
        p1_stats,
        p2_stats,
        u32::MAX,
        u32::MAX,
        &AntiCheatConfig::default(),
    )
    .await
}

/// Authoritative idempotent settlement enforcing daily caps and per-seat meaningful action counts.
#[allow(clippy::too_many_arguments)]
pub async fn settle_match_rewards_idempotent_with_policy(
    db: &Db,
    match_id: &str,
    mode: MatchMode,
    battlefield: &str,
    p1_account_id: i64,
    p2_account_id: Option<i64>,
    winner_account_id: Option<i64>,
    turns_played: u32,
    duration_secs: u64,
    p1_stats: MatchBattleStats,
    p2_stats: MatchBattleStats,
    p1_actions: u32,
    p2_actions: u32,
    ac: &AntiCheatConfig,
) -> Result<HashMap<i64, MatchRewardSettlement>, DbError> {
    settle_match_rewards_idempotent_with_context(
        db,
        match_id,
        mode,
        battlefield,
        p1_account_id,
        p2_account_id,
        winner_account_id,
        turns_played,
        duration_secs,
        p1_stats,
        p2_stats,
        None,
        None,
        p1_actions,
        p2_actions,
        ac,
    )
    .await
}

/// Like [`settle_match_rewards_idempotent_with_policy`], additionally passing each player's
/// played [`HeroClass`] so class mastery achievements and class-pair quests advance accurately.
#[allow(clippy::too_many_arguments)]
pub async fn settle_match_rewards_idempotent_with_context(
    db: &Db,
    match_id: &str,
    mode: MatchMode,
    battlefield: &str,
    p1_account_id: i64,
    p2_account_id: Option<i64>,
    winner_account_id: Option<i64>,
    turns_played: u32,
    duration_secs: u64,
    p1_stats: MatchBattleStats,
    p2_stats: MatchBattleStats,
    p1_class: Option<HeroClass>,
    p2_class: Option<HeroClass>,
    p1_actions: u32,
    p2_actions: u32,
    ac: &AntiCheatConfig,
) -> Result<HashMap<i64, MatchRewardSettlement>, DbError> {
    let now = unix_now_secs();
    let day_key = today_daily_key();
    let ac = ac.clone();
    let match_id = match_id.to_string();
    let battlefield = battlefield.to_string();
    let mode_str = match_mode_str(mode).to_string();

    let mut participants = vec![(
        p1_account_id,
        winner_account_id == Some(p1_account_id),
        p1_stats,
        p1_class,
        p1_actions,
    )];
    if let Some(p2_id) = p2_account_id {
        if p2_id != p1_account_id {
            participants.push((
                p2_id,
                winner_account_id == Some(p2_id),
                p2_stats,
                p2_class,
                p2_actions,
            ));
        }
    }

    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        if let Some(p2_id) = p2_account_id {
            tx.lock_accounts_ordered(p1_account_id, p2_id)?;
        } else {
            tx.lock_account(p1_account_id)?;
        }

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
            db_params![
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

        for (account_id, won, stats, player_class, meaningful_actions) in participants {
            let existing_json: Option<String> = tx
                .query_row(
                    "SELECT settlement_json
                     FROM match_reward_settlements
                     WHERE match_id = ?1 AND account_id = ?2;",
                    db_params![match_id, account_id],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(raw) = existing_json {
                let cached: MatchRewardSettlement = serde_json::from_str(&raw)
                    .map_err(|err| DbError::Serialization(err.to_string()))?;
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
                stats,
                player_class,
                meaningful_actions,
                &ac,
                &day_key,
                now,
            )?;

            let settlement_json = serde_json::to_string(&settlement)
                .map_err(|err| DbError::Serialization(err.to_string()))?;

            tx.execute(
                "INSERT INTO match_reward_settlements (
                    match_id, account_id, mode, won, turns_played, duration_secs,
                    eligible, match_gold, quest_gold, total_gold_awarded,
                    new_gold_balance, settlement_json, settled_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13);",
                db_params![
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
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            ensure_daily_quests(&tx, account_id, now)?;
            ensure_challenge_quests(&tx, account_id, now)?;

            let (gold, dust, welcome_packs_remaining, pity_counter): (i64, i64, i64, i64) = tx
                .query_row(
                    "SELECT gold, dust, welcome_packs_remaining, pity_counter
                     FROM accounts
                     WHERE id = ?1;",
                    db_params![account_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )?;
            let quests = list_active_quests(&tx, account_id)?;
            let challenge_quests = list_active_challenge_quests(&tx, account_id)?;
            let class_pack_tickets = list_class_pack_tickets(&tx, account_id)?;
            tx.commit()?;

            Ok(EconomyStatusResponse {
                gold,
                dust,
                welcome_packs_remaining,
                pity_counter,
                pity_threshold: LEGENDARY_PITY_THRESHOLD,
                pack_cost_gold: PACK_COST_GOLD,
                class_pack_cost_gold: CLASS_PACK_COST_GOLD,
                class_pack_tickets,
                quests,
                challenge_quests,
            })
        })
        .await
        .map_err(|_| EconomyError::Internal)?;

    Ok(Json(status))
}

/// `POST /api/economy/quests/reroll` (authenticated): swaps an unclaimed challenge quest
/// for a different quest from the rotating pool so gameplay stays fresh.
pub async fn reroll_quest_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<RerollQuestRequest>,
) -> Result<Json<RerollQuestResponse>, EconomyError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let quest_id = payload.quest_id;
    let now = unix_now_secs();
    let day_key = today_daily_key();
    let reroll_cap = state.config.anticheat.daily_quest_reroll_cap;
    let reroll_cooldown = state.config.anticheat.quest_reroll_cooldown_secs as i64;

    let res: Result<Result<Vec<QuestSummary>, EconomyError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;

            let last_reroll: i64 = tx
                .query_row(
                    "SELECT last_quest_reroll_at FROM accounts WHERE id = ?1;",
                    db_params![account_id],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            if reroll_cooldown > 0 && last_reroll > 0 && now.saturating_sub(last_reroll) < reroll_cooldown {
                return Ok(Err(EconomyError::QuestRerollLimited(
                    "Please wait a moment before rerolling another quest.".to_string(),
                )));
            }

            let usage = load_daily_usage(&tx, account_id, &day_key)?;
            if reroll_cap > 0 && usage.quest_rerolls_used >= reroll_cap {
                return Ok(Err(EconomyError::QuestRerollLimited(format!(
                    "Daily quest reroll limit reached ({reroll_cap}/day)."
                ))));
            }

            let active = list_active_challenge_quests(&tx, account_id)?;
            let Some(target) = active.iter().find(|q| q.id == quest_id) else {
                return Ok(Err(EconomyError::QuestNotFound));
            };
            let excluded: Vec<String> = active.iter().map(|q| q.quest_type.clone()).collect();
            let candidates: Vec<&ChallengeQuestDef> = CHALLENGE_QUEST_POOL
                .iter()
                .filter(|def| !excluded.iter().any(|e| e == def.quest_type))
                .collect();
            let mut rng = OsRng;
            let replacement = if !candidates.is_empty() {
                candidates[rng.gen_range(0..candidates.len())]
            } else {
                CHALLENGE_QUEST_POOL
                    .iter()
                    .find(|def| def.quest_type != target.quest_type)
                    .unwrap_or(&CHALLENGE_QUEST_POOL[0])
            };
            let params_json = generate_challenge_params(replacement.quest_type);

            tx.execute(
                "UPDATE challenge_quests
                 SET quest_type = ?1, params_json = ?2, target_count = ?3, progress = 0,
                     reward_gold = ?4, reward_dust = ?5, completed = 0, claimed = 0, updated_at = ?6
                 WHERE id = ?7 AND account_id = ?8;",
                db_params![
                    replacement.quest_type,
                    params_json,
                    replacement.target_count,
                    replacement.reward_gold,
                    replacement.reward_dust,
                    now,
                    quest_id,
                    account_id
                ],
            )?;
            tx.execute(
                "UPDATE accounts SET last_quest_reroll_at = ?1 WHERE id = ?2;",
                db_params![now, account_id],
            )?;
            add_daily_usage(&tx, account_id, &day_key, 0, 0, 0, 0, 1, now)?;
            let updated = list_active_challenge_quests(&tx, account_id)?;
            tx.commit()?;
            Ok(Ok(updated))
        })
        .await;

    match res {
        Ok(Ok(challenge_quests)) => Ok(Json(RerollQuestResponse { challenge_quests })),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(EconomyError::Internal),
    }
}
