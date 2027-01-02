//! Unified meta quest system for `pokestone-server`:
//! - Daily Core & expanded 18-quest rotating Challenge pool (3 slots, auto-settled)
//! - ISO-weekly 3-slot Weekly Quests + Weekly Bonus Chest + weekly rerolls (manual claim)
//! - 4-Chapter / 12-Step Trainer Journey story chain with automatic legacy backfill (manual claim)
//! - 4-Category tiered Permanent Achievements with Achievement Points & Cosmetics (manual claim)
//! - Persistent `account_career_stats` updated atomically from matches, packs, crafting, and decks
//!
//! Strict policy invariants:
//! - 100% gameplay-earned rewards (Gold, Pocket Dust, Class Pack Tickets, Cosmetics; zero IAP).
//! - Custom matches and anti-farm-blocked matches never advance career stats or any quests.
//! - All manual claims execute inside `BEGIN IMMEDIATE` + `tx.lock_account` transactions so
//!   concurrent requests cannot double-award currency or cosmetics.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{HeroClass, MatchBattleStats};
use rand::{rngs::OsRng, Rng};
use serde::{Deserialize, Serialize};

use crate::anticheat::{add_daily_usage, is_shadow_or_worse, load_daily_usage};
use crate::auth::{authenticate_bearer, AuthError};
use crate::db::{Db, DbError, DbQuery, OptionalExt};
use crate::db_params;
use crate::decks::{
    compute_pokedex_summary, load_collection_items, PokedexSummary, POKEDEX_MILESTONES,
};
use crate::economy::{
    ensure_challenge_quests, ensure_daily_quests, list_active_challenge_quests, list_active_quests,
    MatchMode, QuestSummary,
};
use crate::gacha::{grant_class_pack_ticket, hero_class_to_starter_slug, list_class_pack_tickets};
use crate::tower::today_daily_key;
use crate::AppState;

/// Number of simultaneously active rotating daily challenge quest slots.
pub const ACTIVE_CHALLENGE_QUEST_SLOTS: usize = 3;

/// Weekly bonus chest rewards granted when all 3 weekly quests for the week are completed.
pub const WEEKLY_CHEST_REWARD_GOLD: i64 = 150;
pub const WEEKLY_CHEST_REWARD_DUST: i64 = 100;

/// Single static definition in the 18-quest rotating daily challenge pool.
#[derive(Debug, Clone, Copy)]
pub struct ChallengeQuestDef {
    pub quest_type: &'static str,
    pub target_count: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
}

/// Expanded 18-quest rotating daily challenge pool.
/// Note: `win_pvp_match` requires 2 wins (not 1) so a single PvP test match without battle stats
/// cannot accidentally complete an unseeded random challenge quest.
pub const CHALLENGE_QUEST_POOL: &[ChallengeQuestDef] = &[
    ChallengeQuestDef { quest_type: "evolve_pokemon", target_count: 2, reward_gold: 80, reward_dust: 40 },
    ChallengeQuestDef { quest_type: "use_type_burst", target_count: 3, reward_gold: 80, reward_dust: 40 },
    ChallengeQuestDef { quest_type: "cast_spells", target_count: 5, reward_gold: 75, reward_dust: 35 },
    ChallengeQuestDef { quest_type: "play_minions", target_count: 12, reward_gold: 75, reward_dust: 35 },
    ChallengeQuestDef { quest_type: "deal_hero_damage", target_count: 50, reward_gold: 90, reward_dust: 45 },
    ChallengeQuestDef { quest_type: "clear_league_boss", target_count: 1, reward_gold: 100, reward_dust: 50 },
    ChallengeQuestDef { quest_type: "tower_win", target_count: 2, reward_gold: 100, reward_dust: 50 },
    ChallengeQuestDef { quest_type: "play_ranked", target_count: 1, reward_gold: 100, reward_dust: 50 },
    ChallengeQuestDef { quest_type: "super_effective_hits", target_count: 3, reward_gold: 85, reward_dust: 40 },
    ChallengeQuestDef { quest_type: "use_type_guard", target_count: 2, reward_gold: 80, reward_dust: 40 },
    ChallengeQuestDef { quest_type: "trigger_secrets", target_count: 2, reward_gold: 90, reward_dust: 45 },
    ChallengeQuestDef { quest_type: "use_hero_power", target_count: 6, reward_gold: 75, reward_dust: 35 },
    ChallengeQuestDef { quest_type: "destroy_minions", target_count: 10, reward_gold: 80, reward_dust: 40 },
    ChallengeQuestDef { quest_type: "restore_or_armor", target_count: 20, reward_gold: 80, reward_dust: 40 },
    ChallengeQuestDef { quest_type: "equip_weapons", target_count: 2, reward_gold: 80, reward_dust: 40 },
    ChallengeQuestDef { quest_type: "play_class_pair", target_count: 2, reward_gold: 90, reward_dust: 45 },
    ChallengeQuestDef { quest_type: "arena_battle", target_count: 2, reward_gold: 95, reward_dust: 45 },
    ChallengeQuestDef { quest_type: "win_pvp_match", target_count: 2, reward_gold: 100, reward_dust: 50 },
];

/// Weekly quest template assigned per slot (`0` volume, `1` combat mechanics, `2` modes/variety).
#[derive(Debug, Clone, Copy)]
struct WeeklyQuestDef {
    slot_index: i64,
    quest_type: &'static str,
    target_count: i64,
    reward_gold: i64,
    reward_dust: i64,
    grants_starter_class_pack: bool,
}

const WEEKLY_QUEST_POOL: &[WeeklyQuestDef] = &[
    // Slot 0: Match volume
    WeeklyQuestDef { slot_index: 0, quest_type: "weekly_win_matches", target_count: 8, reward_gold: 220, reward_dust: 100, grants_starter_class_pack: false },
    WeeklyQuestDef { slot_index: 0, quest_type: "weekly_play_matches", target_count: 15, reward_gold: 200, reward_dust: 100, grants_starter_class_pack: false },
    WeeklyQuestDef { slot_index: 0, quest_type: "weekly_hero_damage", target_count: 250, reward_gold: 200, reward_dust: 100, grants_starter_class_pack: false },
    // Slot 1: Combat mechanics
    WeeklyQuestDef { slot_index: 1, quest_type: "weekly_evolve", target_count: 10, reward_gold: 200, reward_dust: 100, grants_starter_class_pack: false },
    WeeklyQuestDef { slot_index: 1, quest_type: "weekly_super_effective", target_count: 10, reward_gold: 220, reward_dust: 100, grants_starter_class_pack: false },
    WeeklyQuestDef { slot_index: 1, quest_type: "weekly_type_burst_or_guard", target_count: 12, reward_gold: 200, reward_dust: 100, grants_starter_class_pack: false },
    WeeklyQuestDef { slot_index: 1, quest_type: "weekly_cast_spells", target_count: 25, reward_gold: 200, reward_dust: 100, grants_starter_class_pack: false },
    // Slot 2: Modes & class diversity
    WeeklyQuestDef { slot_index: 2, quest_type: "weekly_league_or_tower", target_count: 5, reward_gold: 220, reward_dust: 110, grants_starter_class_pack: true },
    WeeklyQuestDef { slot_index: 2, quest_type: "weekly_pvp_or_ranked", target_count: 5, reward_gold: 240, reward_dust: 110, grants_starter_class_pack: false },
    WeeklyQuestDef { slot_index: 2, quest_type: "weekly_multi_class", target_count: 3, reward_gold: 220, reward_dust: 120, grants_starter_class_pack: true },
];

/// Trainer Journey chapter metadata.
struct StoryChapterMeta {
    chapter: u8,
    title: &'static str,
}

const STORY_CHAPTERS: &[StoryChapterMeta] = &[
    StoryChapterMeta { chapter: 1, title: "Rookie Orientation" },
    StoryChapterMeta { chapter: 2, title: "Battle Mechanics" },
    StoryChapterMeta { chapter: 3, title: "Kanto Tour" },
    StoryChapterMeta { chapter: 4, title: "Road to Champion" },
];

/// Single step in the 4-chapter / 12-step Trainer Journey story chain.
#[derive(Debug, Clone, Copy)]
struct StoryStepDef {
    id: &'static str,
    chapter: u8,
    step_order: u8,
    title: &'static str,
    description: &'static str,
    target_count: i64,
    reward_gold: i64,
    reward_dust: i64,
    reward_starter_class_packs: i64,
    reward_cosmetic_id: Option<&'static str>,
    action_route: &'static str,
}

const STORY_STEPS: &[StoryStepDef] = &[
    // Chapter 1: Rookie Orientation
    StoryStepDef {
        id: "journey_open_welcome",
        chapter: 1,
        step_order: 1,
        title: "Open a Welcome Pack",
        description: "Open at least 1 starter Welcome Pack in the Shop.",
        target_count: 1,
        reward_gold: 50,
        reward_dust: 30,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "shop",
    },
    StoryStepDef {
        id: "journey_build_deck",
        chapter: 1,
        step_order: 2,
        title: "Assemble Your Deck",
        description: "Save or auto-build a legal 30-card deck.",
        target_count: 1,
        reward_gold: 50,
        reward_dust: 40,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "decks",
    },
    StoryStepDef {
        id: "journey_first_match",
        chapter: 1,
        step_order: 3,
        title: "First Real Battle",
        description: "Complete 1 legitimate match in any standard mode.",
        target_count: 1,
        reward_gold: 100,
        reward_dust: 50,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "hall:ai",
    },
    // Chapter 2: Battle Mechanics
    StoryStepDef {
        id: "journey_first_evolve",
        chapter: 2,
        step_order: 4,
        title: "Evolution Breakthrough",
        description: "Evolve 1 Pokemon during a legitimate match.",
        target_count: 1,
        reward_gold: 80,
        reward_dust: 50,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "hall:ai",
    },
    StoryStepDef {
        id: "journey_first_super_eff",
        chapter: 2,
        step_order: 5,
        title: "Super Effective Strike",
        description: "Land 1 Super Effective (x2) Type Burst hit.",
        target_count: 1,
        reward_gold: 80,
        reward_dust: 50,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "hall:ai",
    },
    StoryStepDef {
        id: "journey_first_type_guard",
        chapter: 2,
        step_order: 6,
        title: "Defensive Mastery",
        description: "Activate Type Guard 1 time on a friendly Pokemon.",
        target_count: 1,
        reward_gold: 80,
        reward_dust: 50,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "hall:ai",
    },
    // Chapter 3: Kanto Tour
    StoryStepDef {
        id: "journey_first_gym",
        chapter: 3,
        step_order: 7,
        title: "First Gym Badge",
        description: "Defeat your first Kanto Gym Leader in Pokemon League.",
        target_count: 1,
        reward_gold: 120,
        reward_dust: 80,
        reward_starter_class_packs: 1,
        reward_cosmetic_id: None,
        action_route: "hall:league",
    },
    StoryStepDef {
        id: "journey_tower_floor3",
        chapter: 3,
        step_order: 8,
        title: "Battle Tower Climber",
        description: "Clear Floor 3 in a Battle Tower run.",
        target_count: 3,
        reward_gold: 120,
        reward_dust: 80,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "hall:tower",
    },
    StoryStepDef {
        id: "journey_arena_debut",
        chapter: 3,
        step_order: 9,
        title: "Arena Challenger",
        description: "Play 1 Draft Arena match.",
        target_count: 1,
        reward_gold: 120,
        reward_dust: 80,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "hall:arena",
    },
    // Chapter 4: Road to Champion
    StoryStepDef {
        id: "journey_craft_card",
        chapter: 4,
        step_order: 10,
        title: "Pocket Dust Artisan",
        description: "Craft 1 card using Pocket Dust in your Collection.",
        target_count: 1,
        reward_gold: 100,
        reward_dust: 60,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "decks",
    },
    StoryStepDef {
        id: "journey_ranked_debut",
        chapter: 4,
        step_order: 11,
        title: "Ranked Competitor",
        description: "Complete 3 Ranked PvP matches.",
        target_count: 3,
        reward_gold: 150,
        reward_dust: 100,
        reward_starter_class_packs: 0,
        reward_cosmetic_id: None,
        action_route: "hall:ranked",
    },
    StoryStepDef {
        id: "journey_champion_clear",
        chapter: 4,
        step_order: 12,
        title: "Indigo Hall of Fame",
        description: "Defeat Champion Red and enter the League Hall of Fame.",
        target_count: 1,
        reward_gold: 300,
        reward_dust: 200,
        reward_starter_class_packs: 2,
        reward_cosmetic_id: Some("title:journey_master"),
        action_route: "hall:league",
    },
];

/// Permanent tiered achievement definition.
#[derive(Debug, Clone)]
struct AchievementDef {
    id: String,
    category: &'static str,
    group_id: String,
    tier: u8,
    points: i64,
    title: String,
    description: String,
    target_count: i64,
    reward_gold: i64,
    reward_dust: i64,
    reward_class_pack_class: Option<String>,
    reward_cosmetic_id: Option<String>,
    pvp_gated: bool,
}

/// Career stats snapshot loaded from `account_career_stats`.
#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
struct CareerStatsRow {
    matches_played: i64,
    matches_won: i64,
    pvp_matches_played: i64,
    pvp_matches_won: i64,
    ranked_matches_played: i64,
    ranked_matches_won: i64,
    arena_matches_played: i64,
    evolutions_total: i64,
    type_bursts_total: i64,
    super_effective_total: i64,
    type_guards_total: i64,
    spells_cast_total: i64,
    minions_played_total: i64,
    secrets_triggered_total: i64,
    weapons_equipped_total: i64,
    hero_damage_total: i64,
    healing_done_total: i64,
    armor_gained_total: i64,
    hero_powers_used_total: i64,
    minions_destroyed_total: i64,
    packs_opened_total: i64,
    cards_crafted_total: i64,
    decks_created_total: i64,
    class_wins: HashMap<String, i64>,
    class_played: HashMap<String, i64>,
    backfilled: bool,
}

/// Live snapshot across meta tables used to derive story backfill & achievement progress.
#[derive(Debug, Clone, Default)]
struct AccountMetaSnapshot {
    starter_class: String,
    welcome_packs_remaining: i64,
    ranked_peak_rp: i64,
    ranked_matches_legacy: i64,
    decks_count: i64,
    kanto_badges: i64,
    hof_count: i64,
    elite_clears: i64,
    best_tower_floor: i64,
    best_daily_tower_floor: i64,
    best_arena_wins: i64,
    shiny_unique: i64,
    trust_state: String,
}

// ============================================================================
// Public DTOs (REST + WebSocket)
// ============================================================================

/// Weekly quest item returned by `/api/quests` and post-match settlement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyQuestItem {
    pub id: i64,
    pub week_key: String,
    pub slot_index: i64,
    pub quest_type: String,
    pub description: String,
    pub target_count: i64,
    pub progress: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reward_class_pack_class: Option<String>,
    pub completed: bool,
    pub claimed: bool,
}

/// Weekly bonus chest status for the current ISO week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyChestStatus {
    pub week_key: String,
    pub completed_weekly_count: i64,
    pub required_weekly_count: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub reward_class_pack_class: String,
    pub claimable: bool,
    pub claimed: bool,
}

/// Single step in a Trainer Journey chapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryStepSummary {
    pub id: String,
    pub chapter: u8,
    pub step_order: u8,
    pub title: String,
    pub description: String,
    pub target_count: i64,
    pub progress: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub reward_class_packs: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reward_cosmetic_id: Option<String>,
    pub action_route: String,
    pub unlocked: bool,
    pub completed: bool,
    pub claimed: bool,
    pub claimable: bool,
}

/// Trainer Journey chapter grouping 3 story steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryChapterSummary {
    pub chapter: u8,
    pub title: String,
    pub unlocked: bool,
    pub completed: bool,
    pub steps: Vec<StoryStepSummary>,
}

/// Permanent achievement tier status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementSummary {
    pub id: String,
    pub category: String,
    pub group_id: String,
    pub tier: u8,
    pub points: i64,
    pub title: String,
    pub description: String,
    pub target_count: i64,
    pub progress: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reward_class_pack_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reward_cosmetic_id: Option<String>,
    pub completed: bool,
    pub claimed: bool,
    pub claimable: bool,
}

/// Unclaimed reward counts per quest hub section (drives bottom-bar badge & tab dots).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimableCounts {
    pub weekly: i64,
    pub story: i64,
    pub achievements: i64,
    pub pokedex: i64,
    pub total: i64,
}

/// Response payload for `GET /api/quests`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestHubResponse {
    pub gold: i64,
    pub dust: i64,
    pub starter_class: String,
    pub class_pack_tickets: HashMap<String, i64>,
    pub daily_core: Vec<QuestSummary>,
    pub daily_challenges: Vec<QuestSummary>,
    pub daily_rerolls_remaining: i64,
    pub daily_rerolls_max: i64,
    pub next_daily_reset_at: i64,
    pub week_key: String,
    pub weekly_quests: Vec<WeeklyQuestItem>,
    pub weekly_chest: WeeklyChestStatus,
    pub weekly_rerolls_remaining: i64,
    pub weekly_rerolls_max: i64,
    pub next_weekly_reset_at: i64,
    pub story_chapters: Vec<StoryChapterSummary>,
    pub achievements: Vec<AchievementSummary>,
    pub achievement_points: i64,
    pub achievement_points_total: i64,
    pub pokedex: PokedexSummary,
    pub claimable_counts: ClaimableCounts,
}

/// Request payload for `POST /api/quests/claim`.
#[derive(Debug, Clone, Deserialize)]
pub struct ClaimQuestRequest {
    pub category: String,
    pub id: String,
}

/// Granted rewards breakdown for a single or batch claim.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimedRewardBundle {
    pub gold: i64,
    pub dust: i64,
    #[serde(default)]
    pub class_packs: HashMap<String, i64>,
    #[serde(default)]
    pub cosmetics: Vec<String>,
}

/// Response payload for `POST /api/quests/claim`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimQuestResponse {
    pub category: String,
    pub id: String,
    pub rewards: ClaimedRewardBundle,
    pub gold_balance: i64,
    pub dust_balance: i64,
    pub class_pack_tickets: HashMap<String, i64>,
    pub hub: QuestHubResponse,
}

/// Optional request payload for `POST /api/quests/claim-all`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ClaimAllQuestsRequest {
    #[serde(default)]
    pub category: Option<String>,
}

/// Response payload for `POST /api/quests/claim-all`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimAllQuestsResponse {
    pub claimed_count: i64,
    pub rewards: ClaimedRewardBundle,
    pub gold_balance: i64,
    pub dust_balance: i64,
    pub class_pack_tickets: HashMap<String, i64>,
    pub hub: QuestHubResponse,
}

/// Request payload for `POST /api/quests/reroll`.
#[derive(Debug, Clone, Deserialize)]
pub struct RerollQuestV2Request {
    pub category: String,
    pub quest_id: i64,
}

/// Response payload for `POST /api/quests/reroll`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RerollQuestV2Response {
    pub hub: QuestHubResponse,
}

/// Post-match milestone summary merged into `MatchRewardSettlement` & `MatchEndReward`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostMatchQuestMilestones {
    #[serde(default)]
    pub newly_completed_weekly: Vec<WeeklyQuestItem>,
    #[serde(default)]
    pub newly_completed_story: Vec<StoryStepSummary>,
    #[serde(default)]
    pub newly_unlocked_achievements: Vec<AchievementSummary>,
    #[serde(default)]
    pub claimable_quests_count: i64,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

/// HTTP error type for `/api/quests/*` endpoints.
pub enum QuestError {
    Auth(AuthError),
    InvalidCategory,
    NotFound(String),
    NotClaimable(String),
    AlreadyClaimed(String),
    RerollLimited(String),
    HeldForReview(String),
    Internal,
}

impl From<AuthError> for QuestError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for QuestError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::InvalidCategory => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_quest_category",
                    message: "Unsupported quest category.".to_string(),
                }),
            )
                .into_response(),
            Self::NotFound(msg) => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "quest_not_found",
                    message: msg,
                }),
            )
                .into_response(),
            Self::NotClaimable(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "quest_not_claimable",
                    message: msg,
                }),
            )
                .into_response(),
            Self::AlreadyClaimed(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "quest_already_claimed",
                    message: msg,
                }),
            )
                .into_response(),
            Self::RerollLimited(msg) => (
                StatusCode::TOO_MANY_REQUESTS,
                Json(ErrorBody {
                    error: "quest_reroll_limit",
                    message: msg,
                }),
            )
                .into_response(),
            Self::HeldForReview(msg) => (
                StatusCode::FORBIDDEN,
                Json(ErrorBody {
                    error: "quest_reward_held",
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

// ============================================================================
// Pure-Rust UTC Date & ISO-8601 Week Helpers (zero external date crates)
// ============================================================================

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Returns the UTC Unix timestamp of the next daily reset (00:00:00 UTC).
pub fn next_daily_reset_unix(now: i64) -> i64 {
    let days = now.div_euclid(86_400);
    (days + 1) * 86_400
}

/// Converts days since 1970-01-01 to civil `(year, month, day)` (Howard Hinnant algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

/// Converts civil `(year, month, day)` to days since 1970-01-01 (Howard Hinnant algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Computes canonical ISO-8601 week key (`YYYY-Www`) for a Unix timestamp in UTC.
pub fn iso_week_key_for_unix(now: i64) -> String {
    let days = now.div_euclid(86_400);
    // 1970-01-01 was Thursday (dow = 3, where Monday = 0 .. Sunday = 6).
    let dow = (days + 3).rem_euclid(7);
    let monday_days = days - dow;
    let thursday_days = monday_days + 3;
    let (iso_year, _, _) = civil_from_days(thursday_days);
    let jan4_days = days_from_civil(iso_year, 1, 4);
    let jan4_dow = (jan4_days + 3).rem_euclid(7);
    let week1_monday = jan4_days - jan4_dow;
    let iso_week = (monday_days - week1_monday) / 7 + 1;
    format!("{iso_year:04}-W{iso_week:02}")
}

/// Returns the current ISO-8601 week key (`YYYY-Www`) in UTC.
pub fn current_iso_week_key() -> String {
    iso_week_key_for_unix(unix_now_secs())
}

/// Returns the UTC Unix timestamp of the next Monday 00:00:00 UTC reset.
pub fn next_weekly_reset_unix(now: i64) -> i64 {
    let days = now.div_euclid(86_400);
    let dow = (days + 3).rem_euclid(7);
    let next_monday_days = days - dow + 7;
    next_monday_days * 86_400
}

// ============================================================================
// Class Display Labels & Challenge / Weekly Description + Delta Evaluators
// ============================================================================

const ALL_CLASS_SLUGS: [&str; 9] = [
    "esper",
    "steel_rock",
    "fire",
    "electric",
    "fairy",
    "dark_poison",
    "water",
    "ghost",
    "grass",
];

fn class_display_name(slug: &str) -> &'static str {
    match slug {
        "esper" => "Esper",
        "steel_rock" => "Steel-Rock",
        "fire" => "Fire",
        "electric" => "Electric",
        "fairy" => "Fairy",
        "dark_poison" => "Dark-Poison",
        "water" => "Water",
        "ghost" => "Ghost",
        "grass" => "Grass",
        _ => "Pokemon",
    }
}

/// Generates dynamic `params_json` when seeding or rerolling a challenge quest.
pub fn generate_challenge_params(quest_type: &str) -> String {
    if quest_type == "play_class_pair" {
        let mut rng = OsRng;
        let first = rng.gen_range(0..ALL_CLASS_SLUGS.len());
        let mut second = rng.gen_range(0..ALL_CLASS_SLUGS.len() - 1);
        if second >= first {
            second += 1;
        }
        serde_json::json!({
            "classes": [ALL_CLASS_SLUGS[first], ALL_CLASS_SLUGS[second]]
        })
        .to_string()
    } else {
        "{}".to_string()
    }
}

fn parse_param_classes(params_json: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(params_json)
        .ok()
        .and_then(|v| v.get("classes").cloned())
        .and_then(|c| serde_json::from_value::<Vec<String>>(c).ok())
        .unwrap_or_default()
}

/// Formats human-readable English description (keyed in `koServer.json`) for daily/challenge quests.
pub fn challenge_quest_description(
    quest_type: &str,
    target_count: i64,
    params_json: &str,
) -> String {
    match quest_type {
        "play_matches" => format!("Play {target_count} legitimate matches"),
        "win_matches" => format!("Win {target_count} legitimate matches"),
        "evolve_pokemon" => format!("Evolve {target_count} Pokemon in matches"),
        "use_type_burst" => format!("Trigger Type Burst {target_count} times"),
        "cast_spells" => format!("Cast {target_count} spells in matches"),
        "play_minions" => format!("Play {target_count} Pokemon minions"),
        "deal_hero_damage" => format!("Deal {target_count} damage to enemy heroes"),
        "clear_league_boss" => format!("Defeat {target_count} Pokemon League boss"),
        "tower_win" => format!("Win {target_count} Battle Tower battles"),
        "play_ranked" => format!("Complete {target_count} Ranked PvP match"),
        "super_effective_hits" => format!("Land {target_count} Super Effective (x2) hits"),
        "use_type_guard" => format!("Activate Type Guard {target_count} times"),
        "trigger_secrets" => format!("Trigger {target_count} Secrets in matches"),
        "use_hero_power" => format!("Use your Hero Power {target_count} times"),
        "destroy_minions" => format!("Defeat {target_count} enemy Pokemon minions"),
        "restore_or_armor" => format!("Restore Health or gain Armor totaling {target_count}"),
        "equip_weapons" => format!("Equip {target_count} weapons in matches"),
        "play_class_pair" => {
            let classes = parse_param_classes(params_json);
            if classes.len() >= 2 {
                format!(
                    "Play {target_count} matches as {} or {}",
                    class_display_name(&classes[0]),
                    class_display_name(&classes[1])
                )
            } else {
                format!("Play {target_count} matches with featured classes")
            }
        }
        "arena_battle" => format!("Complete {target_count} Draft Arena battles"),
        "win_pvp_match" => format!("Win {target_count} PvP or Ranked matches"),
        other => format!("Complete quest: {other} ({target_count})"),
    }
}

/// Computes match progress delta for any of the 18 daily challenge quests.
pub fn challenge_quest_delta(
    quest_type: &str,
    params_json: &str,
    mode: MatchMode,
    won: bool,
    stats: MatchBattleStats,
    player_class_slug: Option<&str>,
) -> i64 {
    match quest_type {
        "evolve_pokemon" => i64::from(stats.evolutions_performed),
        "use_type_burst" => i64::from(stats.type_bursts_used),
        "cast_spells" => i64::from(stats.spells_cast),
        "play_minions" => i64::from(stats.minions_played),
        "deal_hero_damage" => i64::from(stats.damage_dealt_to_hero.max(0)),
        "clear_league_boss" => i64::from(mode == MatchMode::League && won),
        "tower_win" => i64::from(mode == MatchMode::Tower && won),
        "play_ranked" => i64::from(mode == MatchMode::Ranked),
        "super_effective_hits" => i64::from(stats.super_effective_hits),
        "use_type_guard" => i64::from(stats.type_guards_used),
        "trigger_secrets" => i64::from(stats.secrets_triggered),
        "use_hero_power" => i64::from(stats.hero_powers_used),
        "destroy_minions" => i64::from(stats.minions_destroyed),
        "restore_or_armor" => {
            i64::from(stats.healing_done.max(0)) + i64::from(stats.armor_gained)
        }
        "equip_weapons" => i64::from(stats.weapons_equipped),
        "play_class_pair" => match player_class_slug {
            Some(slug) => {
                let classes = parse_param_classes(params_json);
                i64::from(classes.iter().any(|c| c == slug))
            }
            None => 0,
        },
        "arena_battle" => i64::from(mode == MatchMode::Arena),
        "win_pvp_match" => i64::from(matches!(mode, MatchMode::Pvp | MatchMode::Ranked) && won),
        _ => 0,
    }
}

fn weekly_quest_description(quest_type: &str, target_count: i64) -> String {
    match quest_type {
        "weekly_win_matches" => format!("Win {target_count} legitimate matches"),
        "weekly_play_matches" => format!("Play {target_count} legitimate matches"),
        "weekly_hero_damage" => format!("Deal {target_count} total damage to enemy heroes"),
        "weekly_evolve" => format!("Evolve {target_count} Pokemon in matches"),
        "weekly_super_effective" => format!("Land {target_count} Super Effective (x2) hits"),
        "weekly_type_burst_or_guard" => {
            format!("Trigger Type Burst or Type Guard {target_count} times")
        }
        "weekly_cast_spells" => format!("Cast {target_count} spells or secrets"),
        "weekly_league_or_tower" => {
            format!("Win {target_count} Pokemon League or Battle Tower battles")
        }
        "weekly_pvp_or_ranked" => format!("Complete {target_count} Quick PvP or Ranked matches"),
        "weekly_multi_class" => {
            format!("Win matches with {target_count} different Pokemon classes")
        }
        other => format!("Complete weekly quest: {other} ({target_count})"),
    }
}

// ============================================================================
// Permanent Achievement Catalog (Combat · Class Mastery · Modes · Collection)
// ============================================================================

fn build_achievement_catalog() -> Vec<AchievementDef> {
    let mut defs = vec![
        // --- Combat ---
        AchievementDef {
            id: "combat_wins_t1".into(),
            category: "combat",
            group_id: "combat_wins".into(),
            tier: 1,
            points: 10,
            title: "Rising Trainer I".into(),
            description: "Win 10 legitimate matches.".into(),
            target_count: 10,
            reward_gold: 100,
            reward_dust: 50,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_wins_t2".into(),
            category: "combat",
            group_id: "combat_wins".into(),
            tier: 2,
            points: 25,
            title: "Rising Trainer II".into(),
            description: "Win 50 legitimate matches.".into(),
            target_count: 50,
            reward_gold: 250,
            reward_dust: 150,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_wins_t3".into(),
            category: "combat",
            group_id: "combat_wins".into(),
            tier: 3,
            points: 50,
            title: "Battle Veteran".into(),
            description: "Win 200 legitimate matches.".into(),
            target_count: 200,
            reward_gold: 500,
            reward_dust: 400,
            reward_class_pack_class: None,
            reward_cosmetic_id: Some("title:battle_veteran".into()),
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_evolve_t1".into(),
            category: "combat",
            group_id: "combat_evolve".into(),
            tier: 1,
            points: 10,
            title: "Evolution Researcher I".into(),
            description: "Evolve 10 Pokemon in matches.".into(),
            target_count: 10,
            reward_gold: 80,
            reward_dust: 50,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_evolve_t2".into(),
            category: "combat",
            group_id: "combat_evolve".into(),
            tier: 2,
            points: 25,
            title: "Evolution Researcher II".into(),
            description: "Evolve 50 Pokemon in matches.".into(),
            target_count: 50,
            reward_gold: 200,
            reward_dust: 120,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_evolve_t3".into(),
            category: "combat",
            group_id: "combat_evolve".into(),
            tier: 3,
            points: 50,
            title: "Evolution Master".into(),
            description: "Evolve 150 Pokemon in matches.".into(),
            target_count: 150,
            reward_gold: 400,
            reward_dust: 300,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_super_eff_t1".into(),
            category: "combat",
            group_id: "combat_super_eff".into(),
            tier: 1,
            points: 10,
            title: "Type Tactician I".into(),
            description: "Land 15 Super Effective (x2) hits.".into(),
            target_count: 15,
            reward_gold: 80,
            reward_dust: 50,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_super_eff_t2".into(),
            category: "combat",
            group_id: "combat_super_eff".into(),
            tier: 2,
            points: 25,
            title: "Type Tactician II".into(),
            description: "Land 75 Super Effective (x2) hits.".into(),
            target_count: 75,
            reward_gold: 200,
            reward_dust: 120,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_super_eff_t3".into(),
            category: "combat",
            group_id: "combat_super_eff".into(),
            tier: 3,
            points: 50,
            title: "Type Prism Master".into(),
            description: "Land 250 Super Effective (x2) hits.".into(),
            target_count: 250,
            reward_gold: 400,
            reward_dust: 300,
            reward_class_pack_class: None,
            reward_cosmetic_id: Some("card_back:type_prism".into()),
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_secrets_t1".into(),
            category: "combat",
            group_id: "combat_secrets".into(),
            tier: 1,
            points: 10,
            title: "Hidden Trap I".into(),
            description: "Trigger 5 Secrets in matches.".into(),
            target_count: 5,
            reward_gold: 80,
            reward_dust: 50,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_secrets_t2".into(),
            category: "combat",
            group_id: "combat_secrets".into(),
            tier: 2,
            points: 25,
            title: "Hidden Trap II".into(),
            description: "Trigger 25 Secrets in matches.".into(),
            target_count: 25,
            reward_gold: 200,
            reward_dust: 120,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_secrets_t3".into(),
            category: "combat",
            group_id: "combat_secrets".into(),
            tier: 3,
            points: 50,
            title: "Master Trickster".into(),
            description: "Trigger 100 Secrets in matches.".into(),
            target_count: 100,
            reward_gold: 350,
            reward_dust: 250,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_destroy_t1".into(),
            category: "combat",
            group_id: "combat_destroy".into(),
            tier: 1,
            points: 10,
            title: "Board Breaker I".into(),
            description: "Defeat 50 enemy Pokemon minions.".into(),
            target_count: 50,
            reward_gold: 80,
            reward_dust: 50,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_destroy_t2".into(),
            category: "combat",
            group_id: "combat_destroy".into(),
            tier: 2,
            points: 25,
            title: "Board Breaker II".into(),
            description: "Defeat 250 enemy Pokemon minions.".into(),
            target_count: 250,
            reward_gold: 200,
            reward_dust: 120,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "combat_destroy_t3".into(),
            category: "combat",
            group_id: "combat_destroy".into(),
            tier: 3,
            points: 50,
            title: "Board Crusher".into(),
            description: "Defeat 1000 enemy Pokemon minions.".into(),
            target_count: 1000,
            reward_gold: 400,
            reward_dust: 300,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        // --- Modes ---
        AchievementDef {
            id: "mode_kanto_badges".into(),
            category: "modes",
            group_id: "mode_league".into(),
            tier: 1,
            points: 15,
            title: "Kanto Badge Collector".into(),
            description: "Collect all 8 Kanto Gym Badges in Pokemon League.".into(),
            target_count: 8,
            reward_gold: 150,
            reward_dust: 100,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "mode_indigo_champion".into(),
            category: "modes",
            group_id: "mode_league".into(),
            tier: 2,
            points: 30,
            title: "Hall of Fame Entrant".into(),
            description: "Defeat Champion Red and enter the Hall of Fame.".into(),
            target_count: 1,
            reward_gold: 250,
            reward_dust: 150,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "mode_elite_conqueror".into(),
            category: "modes",
            group_id: "mode_league".into(),
            tier: 3,
            points: 50,
            title: "Elite Conqueror".into(),
            description: "Defeat Champion Red or an Elite Four boss on Elite difficulty.".into(),
            target_count: 1,
            reward_gold: 400,
            reward_dust: 300,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "mode_tower_clear".into(),
            category: "modes",
            group_id: "mode_tower".into(),
            tier: 1,
            points: 20,
            title: "Tower Conqueror".into(),
            description: "Clear Floor 7 of the Battle Tower.".into(),
            target_count: 7,
            reward_gold: 150,
            reward_dust: 100,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "mode_tower_endless".into(),
            category: "modes",
            group_id: "mode_tower".into(),
            tier: 2,
            points: 40,
            title: "Endless Climber".into(),
            description: "Reach Floor 10 in Battle Tower Endless Mode.".into(),
            target_count: 10,
            reward_gold: 250,
            reward_dust: 150,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "mode_daily_tower_clear".into(),
            category: "modes",
            group_id: "mode_tower".into(),
            tier: 3,
            points: 40,
            title: "Daily Seed Victor".into(),
            description: "Clear Floor 7 in a Daily Seed Battle Tower run.".into(),
            target_count: 7,
            reward_gold: 300,
            reward_dust: 200,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "mode_arena_5w".into(),
            category: "modes",
            group_id: "mode_arena".into(),
            tier: 1,
            points: 20,
            title: "Arena Architect".into(),
            description: "Win 5 matches in a single Draft Arena run.".into(),
            target_count: 5,
            reward_gold: 200,
            reward_dust: 120,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: true,
        },
        AchievementDef {
            id: "mode_arena_7w".into(),
            category: "modes",
            group_id: "mode_arena".into(),
            tier: 2,
            points: 50,
            title: "Flawless Drafter".into(),
            description: "Reach 7 wins in a single Draft Arena run.".into(),
            target_count: 7,
            reward_gold: 350,
            reward_dust: 250,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: true,
        },
        AchievementDef {
            id: "mode_ranked_ultra".into(),
            category: "modes",
            group_id: "mode_ranked".into(),
            tier: 1,
            points: 25,
            title: "Ultra Ball Challenger".into(),
            description: "Reach 1300+ RP (Ultra Ball) in Ranked PvP.".into(),
            target_count: 1300,
            reward_gold: 200,
            reward_dust: 150,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: true,
        },
        AchievementDef {
            id: "mode_ranked_master".into(),
            category: "modes",
            group_id: "mode_ranked".into(),
            tier: 2,
            points: 50,
            title: "Master Ball Ace".into(),
            description: "Reach 1800+ RP (Master Ball) in Ranked PvP.".into(),
            target_count: 1800,
            reward_gold: 400,
            reward_dust: 300,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: true,
        },
        // --- Collection ---
        AchievementDef {
            id: "col_shiny_t1".into(),
            category: "collection",
            group_id: "col_shiny".into(),
            tier: 1,
            points: 10,
            title: "Shiny Spotter I".into(),
            description: "Collect 5 unique Golden (Shiny) cards.".into(),
            target_count: 5,
            reward_gold: 100,
            reward_dust: 80,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "col_shiny_t2".into(),
            category: "collection",
            group_id: "col_shiny".into(),
            tier: 2,
            points: 25,
            title: "Shiny Hunter II".into(),
            description: "Collect 15 unique Golden (Shiny) cards.".into(),
            target_count: 15,
            reward_gold: 250,
            reward_dust: 200,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "col_shiny_t3".into(),
            category: "collection",
            group_id: "col_shiny".into(),
            tier: 3,
            points: 50,
            title: "Shiny Connoisseur".into(),
            description: "Collect 40 unique Golden (Shiny) cards.".into(),
            target_count: 40,
            reward_gold: 500,
            reward_dust: 400,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "col_craft_t1".into(),
            category: "collection",
            group_id: "col_craft".into(),
            tier: 1,
            points: 10,
            title: "Card Crafter I".into(),
            description: "Craft 1 card with Pocket Dust.".into(),
            target_count: 1,
            reward_gold: 80,
            reward_dust: 50,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "col_craft_t2".into(),
            category: "collection",
            group_id: "col_craft".into(),
            tier: 2,
            points: 25,
            title: "Card Crafter II".into(),
            description: "Craft 10 cards with Pocket Dust.".into(),
            target_count: 10,
            reward_gold: 200,
            reward_dust: 150,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
        AchievementDef {
            id: "col_craft_t3".into(),
            category: "collection",
            group_id: "col_craft".into(),
            tier: 3,
            points: 50,
            title: "Grand Artisan".into(),
            description: "Craft 30 cards with Pocket Dust.".into(),
            target_count: 30,
            reward_gold: 400,
            reward_dust: 300,
            reward_class_pack_class: None,
            reward_cosmetic_id: None,
            pvp_gated: false,
        },
    ];

    // --- Class Mastery (9 playable classes x 3 tiers) ---
    for slug in ALL_CLASS_SLUGS {
        let label = class_display_name(slug);
        defs.push(AchievementDef {
            id: format!("mastery_{slug}_t1"),
            category: "class_mastery",
            group_id: format!("mastery_{slug}"),
            tier: 1,
            points: 10,
            title: format!("{label} Apprentice"),
            description: format!("Win 5 legitimate matches as {label}."),
            target_count: 5,
            reward_gold: 0,
            reward_dust: 50,
            reward_class_pack_class: Some(slug.to_string()),
            reward_cosmetic_id: None,
            pvp_gated: false,
        });
        defs.push(AchievementDef {
            id: format!("mastery_{slug}_t2"),
            category: "class_mastery",
            group_id: format!("mastery_{slug}"),
            tier: 2,
            points: 25,
            title: format!("{label} Ace"),
            description: format!("Win 20 legitimate matches as {label}."),
            target_count: 20,
            reward_gold: 100,
            reward_dust: 150,
            reward_class_pack_class: Some(slug.to_string()),
            reward_cosmetic_id: None,
            pvp_gated: false,
        });
        defs.push(AchievementDef {
            id: format!("mastery_{slug}_t3"),
            category: "class_mastery",
            group_id: format!("mastery_{slug}"),
            tier: 3,
            points: 50,
            title: format!("{label} Master"),
            description: format!("Win 50 legitimate matches as {label}."),
            target_count: 50,
            reward_gold: 200,
            reward_dust: 300,
            reward_class_pack_class: Some(slug.to_string()),
            reward_cosmetic_id: Some(format!("title:master_{slug}")),
            pvp_gated: false,
        });
    }

    defs
}

fn evaluate_achievement_progress(
    def: &AchievementDef,
    career: &CareerStatsRow,
    snap: &AccountMetaSnapshot,
) -> i64 {
    if let Some(rest) = def.group_id.strip_prefix("mastery_") {
        return career.class_wins.get(rest).copied().unwrap_or(0);
    }
    match def.id.as_str() {
        "combat_wins_t1" | "combat_wins_t2" | "combat_wins_t3" => career.matches_won,
        "combat_evolve_t1" | "combat_evolve_t2" | "combat_evolve_t3" => career.evolutions_total,
        "combat_super_eff_t1" | "combat_super_eff_t2" | "combat_super_eff_t3" => {
            career.super_effective_total
        }
        "combat_secrets_t1" | "combat_secrets_t2" | "combat_secrets_t3" => {
            career.secrets_triggered_total
        }
        "combat_destroy_t1" | "combat_destroy_t2" | "combat_destroy_t3" => {
            career.minions_destroyed_total
        }
        "mode_kanto_badges" => snap.kanto_badges,
        "mode_indigo_champion" => snap.hof_count,
        "mode_elite_conqueror" => snap.elite_clears,
        "mode_tower_clear" | "mode_tower_endless" => snap.best_tower_floor,
        "mode_daily_tower_clear" => snap.best_daily_tower_floor,
        "mode_arena_5w" | "mode_arena_7w" => snap.best_arena_wins,
        "mode_ranked_ultra" | "mode_ranked_master" => snap.ranked_peak_rp,
        "col_shiny_t1" | "col_shiny_t2" | "col_shiny_t3" => snap.shiny_unique,
        "col_craft_t1" | "col_craft_t2" | "col_craft_t3" => career.cards_crafted_total,
        _ => 0,
    }
}

// ============================================================================
// DB Loading & Career Stats / Backfill Helpers
// ============================================================================

fn load_account_meta_snapshot<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<AccountMetaSnapshot, DbError> {
    let (starter_class, welcome_packs_remaining, current_ranked_peak_rp, ranked_wins, ranked_losses): (
        String,
        i64,
        i64,
        i64,
        i64,
    ) = conn.query_row(
        "SELECT starter_class, welcome_packs_remaining, ranked_peak_rp, ranked_wins, ranked_losses
         FROM accounts WHERE id = ?1;",
        db_params![account_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let historical_peak_rp: i64 = conn.query_row(
        "SELECT COALESCE(MAX(peak_rp), 0) FROM ranked_season_history WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let ranked_peak_rp = current_ranked_peak_rp.max(historical_peak_rp);

    let decks_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM decks WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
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
    let best_daily_tower_floor: i64 = conn.query_row(
        "SELECT COALESCE(MAX(highest_floor_cleared), 0) FROM tower_runs
         WHERE account_id = ?1 AND run_kind = 'daily';",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let best_arena_wins: i64 = conn.query_row(
        "SELECT COALESCE(MAX(wins), 0) FROM arena_runs WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let shiny_unique: i64 = conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN golden_count > 0 THEN 1 ELSE 0 END), 0)
         FROM collection WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let trust_state: String = conn
        .query_row(
            "SELECT trust_state FROM account_trust WHERE account_id = ?1;",
            db_params![account_id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_else(|| "clean".to_string());

    Ok(AccountMetaSnapshot {
        starter_class,
        welcome_packs_remaining,
        ranked_peak_rp,
        ranked_matches_legacy: ranked_wins + ranked_losses,
        decks_count,
        kanto_badges,
        hof_count,
        elite_clears,
        best_tower_floor,
        best_daily_tower_floor,
        best_arena_wins,
        shiny_unique,
        trust_state,
    })
}

fn load_career_stats<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<Option<CareerStatsRow>, DbError> {
    conn.query_row(
        "SELECT matches_played, matches_won, pvp_matches_played, pvp_matches_won,
                ranked_matches_played, ranked_matches_won, arena_matches_played,
                evolutions_total, type_bursts_total, super_effective_total, type_guards_total,
                spells_cast_total, minions_played_total, secrets_triggered_total,
                weapons_equipped_total, hero_damage_total, healing_done_total, armor_gained_total,
                hero_powers_used_total, minions_destroyed_total, packs_opened_total,
                cards_crafted_total, decks_created_total, class_wins_json, class_played_json,
                backfilled
         FROM account_career_stats
         WHERE account_id = ?1;",
        db_params![account_id],
        |r| {
            let class_wins_json: String = r.get(23)?;
            let class_played_json: String = r.get(24)?;
            Ok(CareerStatsRow {
                matches_played: r.get(0)?,
                matches_won: r.get(1)?,
                pvp_matches_played: r.get(2)?,
                pvp_matches_won: r.get(3)?,
                ranked_matches_played: r.get(4)?,
                ranked_matches_won: r.get(5)?,
                arena_matches_played: r.get(6)?,
                evolutions_total: r.get(7)?,
                type_bursts_total: r.get(8)?,
                super_effective_total: r.get(9)?,
                type_guards_total: r.get(10)?,
                spells_cast_total: r.get(11)?,
                minions_played_total: r.get(12)?,
                secrets_triggered_total: r.get(13)?,
                weapons_equipped_total: r.get(14)?,
                hero_damage_total: r.get(15)?,
                healing_done_total: r.get(16)?,
                armor_gained_total: r.get(17)?,
                hero_powers_used_total: r.get(18)?,
                minions_destroyed_total: r.get(19)?,
                packs_opened_total: r.get(20)?,
                cards_crafted_total: r.get(21)?,
                decks_created_total: r.get(22)?,
                class_wins: serde_json::from_str(&class_wins_json).unwrap_or_default(),
                class_played: serde_json::from_str(&class_played_json).unwrap_or_default(),
                backfilled: r.get::<i64>(25)? != 0,
            })
        },
    )
    .optional()
}

/// Ensures `account_career_stats` exists and performs a one-time backfill from legacy
/// `match_reward_settlements`, `pack_openings`, and `decks` so existing trainers receive credit.
fn ensure_career_stats_and_backfill<C: DbQuery>(
    conn: &C,
    account_id: i64,
    now: i64,
) -> Result<CareerStatsRow, DbError> {
    if let Some(existing) = load_career_stats(conn, account_id)? {
        if existing.backfilled {
            return Ok(existing);
        }
    }

    let (leg_played, leg_won, leg_pvp_played, leg_pvp_won, leg_ranked_played, leg_ranked_won, leg_arena_played): (
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN eligible = 1 THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN eligible = 1 AND won = 1 THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN eligible = 1 AND mode IN ('pvp', 'ranked') THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN eligible = 1 AND mode IN ('pvp', 'ranked') AND won = 1 THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN eligible = 1 AND mode = 'ranked' THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN eligible = 1 AND mode = 'ranked' AND won = 1 THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN eligible = 1 AND mode = 'arena' THEN 1 ELSE 0 END), 0)
         FROM match_reward_settlements
         WHERE account_id = ?1;",
        db_params![account_id],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        },
    )?;

    let leg_packs: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pack_openings WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let leg_decks: i64 = conn.query_row(
        "SELECT COUNT(*) FROM decks WHERE account_id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;

    conn.execute(
        "INSERT INTO account_career_stats (
            account_id, matches_played, matches_won, pvp_matches_played, pvp_matches_won,
            ranked_matches_played, ranked_matches_won, arena_matches_played,
            packs_opened_total, decks_created_total, backfilled, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11)
         ON CONFLICT(account_id) DO UPDATE SET
            matches_played = CASE WHEN account_career_stats.matches_played < excluded.matches_played THEN excluded.matches_played ELSE account_career_stats.matches_played END,
            matches_won = CASE WHEN account_career_stats.matches_won < excluded.matches_won THEN excluded.matches_won ELSE account_career_stats.matches_won END,
            pvp_matches_played = CASE WHEN account_career_stats.pvp_matches_played < excluded.pvp_matches_played THEN excluded.pvp_matches_played ELSE account_career_stats.pvp_matches_played END,
            pvp_matches_won = CASE WHEN account_career_stats.pvp_matches_won < excluded.pvp_matches_won THEN excluded.pvp_matches_won ELSE account_career_stats.pvp_matches_won END,
            ranked_matches_played = CASE WHEN account_career_stats.ranked_matches_played < excluded.ranked_matches_played THEN excluded.ranked_matches_played ELSE account_career_stats.ranked_matches_played END,
            ranked_matches_won = CASE WHEN account_career_stats.ranked_matches_won < excluded.ranked_matches_won THEN excluded.ranked_matches_won ELSE account_career_stats.ranked_matches_won END,
            arena_matches_played = CASE WHEN account_career_stats.arena_matches_played < excluded.arena_matches_played THEN excluded.arena_matches_played ELSE account_career_stats.arena_matches_played END,
            packs_opened_total = CASE WHEN account_career_stats.packs_opened_total < excluded.packs_opened_total THEN excluded.packs_opened_total ELSE account_career_stats.packs_opened_total END,
            decks_created_total = CASE WHEN account_career_stats.decks_created_total < excluded.decks_created_total THEN excluded.decks_created_total ELSE account_career_stats.decks_created_total END,
            backfilled = 1,
            updated_at = excluded.updated_at;",
        db_params![
            account_id,
            leg_played,
            leg_won,
            leg_pvp_played,
            leg_pvp_won,
            leg_ranked_played,
            leg_ranked_won,
            leg_arena_played,
            leg_packs,
            leg_decks,
            now
        ],
    )?;

    Ok(load_career_stats(conn, account_id)?.unwrap_or_default())
}

// ============================================================================
// Weekly Quests Seeding, Listing & Progression
// ============================================================================

/// Ensures 3 weekly quests (slots 0, 1, 2) exist for `account_id` in `week_key`.
pub fn ensure_weekly_quests<C: DbQuery>(
    conn: &C,
    account_id: i64,
    week_key: &str,
    starter_class: &str,
    now: i64,
) -> Result<(), DbError> {
    let existing_slots: HashSet<i64> = conn
        .query_map(
            "SELECT slot_index FROM weekly_quests
             WHERE account_id = ?1 AND week_key = ?2;",
            db_params![account_id, week_key],
            |r| r.get::<i64>(0),
        )?
        .into_iter()
        .collect();

    if existing_slots.len() >= 3 {
        return Ok(());
    }

    let mut rng = OsRng;
    for slot in 0..3_i64 {
        if existing_slots.contains(&slot) {
            continue;
        }
        let pool: Vec<&WeeklyQuestDef> = WEEKLY_QUEST_POOL
            .iter()
            .filter(|q| q.slot_index == slot)
            .collect();
        let chosen = pool[rng.gen_range(0..pool.len())];
        let reward_pack: Option<&str> = if chosen.grants_starter_class_pack {
            Some(starter_class)
        } else {
            None
        };
        conn.execute(
            "INSERT INTO weekly_quests (
                account_id, week_key, slot_index, quest_type, params_json,
                target_count, progress, reward_gold, reward_dust, reward_class_pack_class,
                completed, claimed, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, '{}', ?5, 0, ?6, ?7, ?8, 0, 0, ?9, ?9)
             ON CONFLICT(account_id, week_key, slot_index) DO NOTHING;",
            db_params![
                account_id,
                week_key,
                slot,
                chosen.quest_type,
                chosen.target_count,
                chosen.reward_gold,
                chosen.reward_dust,
                reward_pack,
                now
            ],
        )?;
    }

    Ok(())
}

fn list_weekly_quests_with_params<C: DbQuery>(
    conn: &C,
    account_id: i64,
    week_key: &str,
) -> Result<Vec<(WeeklyQuestItem, String)>, DbError> {
    conn.query_map(
        "SELECT id, week_key, slot_index, quest_type, params_json, target_count, progress,
                reward_gold, reward_dust, reward_class_pack_class, completed, claimed
         FROM weekly_quests
         WHERE account_id = ?1 AND week_key = ?2
         ORDER BY slot_index ASC;",
        db_params![account_id, week_key],
        |r| {
            let quest_type: String = r.get(3)?;
            let params_json: String = r.get(4)?;
            let target_count: i64 = r.get(5)?;
            Ok((
                WeeklyQuestItem {
                    id: r.get(0)?,
                    week_key: r.get(1)?,
                    slot_index: r.get(2)?,
                    description: weekly_quest_description(&quest_type, target_count),
                    quest_type,
                    target_count,
                    progress: r.get(6)?,
                    reward_gold: r.get(7)?,
                    reward_dust: r.get(8)?,
                    reward_class_pack_class: r.get(9)?,
                    completed: r.get::<i64>(10)? != 0,
                    claimed: r.get::<i64>(11)? != 0,
                },
                params_json,
            ))
        },
    )
}

pub fn list_weekly_quests<C: DbQuery>(
    conn: &C,
    account_id: i64,
    week_key: &str,
) -> Result<Vec<WeeklyQuestItem>, DbError> {
    Ok(list_weekly_quests_with_params(conn, account_id, week_key)?
        .into_iter()
        .map(|(item, _)| item)
        .collect())
}

fn load_weekly_chest_status<C: DbQuery>(
    conn: &C,
    account_id: i64,
    week_key: &str,
    starter_class: &str,
    weekly_items: &[WeeklyQuestItem],
) -> Result<WeeklyChestStatus, DbError> {
    let completed_count = weekly_items.iter().filter(|q| q.completed).count() as i64;
    let claimed: bool = conn
        .query_row(
            "SELECT 1 FROM weekly_chest_claims WHERE account_id = ?1 AND week_key = ?2;",
            db_params![account_id, week_key],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);

    Ok(WeeklyChestStatus {
        week_key: week_key.to_string(),
        completed_weekly_count: completed_count,
        required_weekly_count: 3,
        reward_gold: WEEKLY_CHEST_REWARD_GOLD,
        reward_dust: WEEKLY_CHEST_REWARD_DUST,
        reward_class_pack_class: starter_class.to_string(),
        claimable: !claimed && completed_count >= 3,
        claimed,
    })
}

fn load_weekly_rerolls_used<C: DbQuery>(
    conn: &C,
    account_id: i64,
    week_key: &str,
) -> Result<i64, DbError> {
    Ok(conn
        .query_row(
            "SELECT weekly_rerolls_used FROM weekly_economy_usage
             WHERE account_id = ?1 AND week_key = ?2;",
            db_params![account_id, week_key],
            |r| r.get::<i64>(0),
        )
        .optional()?
        .unwrap_or(0))
}

fn add_weekly_reroll_usage<C: DbQuery>(
    conn: &C,
    account_id: i64,
    week_key: &str,
    now: i64,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO weekly_economy_usage (account_id, week_key, weekly_rerolls_used, updated_at)
         VALUES (?1, ?2, 1, ?3)
         ON CONFLICT(account_id, week_key) DO UPDATE SET
            weekly_rerolls_used = weekly_economy_usage.weekly_rerolls_used + 1,
            updated_at = excluded.updated_at;",
        db_params![account_id, week_key, now],
    )?;
    Ok(())
}

// ============================================================================
// Story Chain (Trainer Journey) Evaluation & Persistence
// ============================================================================

fn evaluate_story_step_raw_progress(
    step_id: &str,
    career: &CareerStatsRow,
    snap: &AccountMetaSnapshot,
) -> i64 {
    match step_id {
        "journey_open_welcome" => {
            let opened_welcome = (8 - snap.welcome_packs_remaining).max(0);
            opened_welcome.max(career.packs_opened_total)
        }
        "journey_build_deck" => snap.decks_count.max(career.decks_created_total),
        "journey_first_match" => career.matches_played,
        "journey_first_evolve" => career.evolutions_total,
        "journey_first_super_eff" => career.super_effective_total,
        "journey_first_type_guard" => career.type_guards_total,
        "journey_first_gym" => snap.kanto_badges,
        "journey_tower_floor3" => snap.best_tower_floor,
        "journey_arena_debut" => career.arena_matches_played.max(snap.best_arena_wins),
        "journey_craft_card" => career.cards_crafted_total,
        "journey_ranked_debut" => career.ranked_matches_played.max(snap.ranked_matches_legacy),
        "journey_champion_clear" => snap.hof_count,
        _ => 0,
    }
}

/// Synchronizes all 12 Trainer Journey steps into `story_quest_progress` (including backfill)
/// and returns both the structured chapters and any steps that newly transitioned to completed.
fn sync_and_load_story_chapters<C: DbQuery>(
    conn: &C,
    account_id: i64,
    career: &CareerStatsRow,
    snap: &AccountMetaSnapshot,
    now: i64,
) -> Result<(Vec<StoryChapterSummary>, Vec<StoryStepSummary>), DbError> {
    let existing_rows = conn.query_map(
        "SELECT quest_id, progress, completed, claimed
         FROM story_quest_progress
         WHERE account_id = ?1;",
        db_params![account_id],
        |r| {
            Ok((
                r.get::<String>(0)?,
                r.get::<i64>(1)?,
                r.get::<i64>(2)? != 0,
                r.get::<i64>(3)? != 0,
            ))
        },
    )?;
    let mut existing: HashMap<String, (i64, bool, bool)> = HashMap::new();
    for (qid, prog, comp, clm) in existing_rows {
        existing.insert(qid, (prog, comp, clm));
    }

    let mut newly_completed = Vec::new();
    let mut step_items: HashMap<&'static str, StoryStepSummary> = HashMap::new();

    // First pass: evaluate and upsert every step's monotonic progress.
    for def in STORY_STEPS {
        let (prev_prog, prev_comp, prev_claimed) = existing
            .get(def.id)
            .copied()
            .unwrap_or((0, false, false));
        let raw_prog = evaluate_story_step_raw_progress(def.id, career, snap);
        let progress = prev_prog.max(raw_prog).min(def.target_count);
        let completed = prev_comp || progress >= def.target_count;

        if !existing.contains_key(def.id) || progress != prev_prog || completed != prev_comp {
            conn.execute(
                "INSERT INTO story_quest_progress (
                    account_id, quest_id, progress, target_count, completed, claimed, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(account_id, quest_id) DO UPDATE SET
                    progress = CASE WHEN story_quest_progress.progress < excluded.progress THEN excluded.progress ELSE story_quest_progress.progress END,
                    completed = CASE WHEN story_quest_progress.completed = 1 OR excluded.completed = 1 THEN 1 ELSE 0 END,
                    updated_at = excluded.updated_at;",
                db_params![
                    account_id,
                    def.id,
                    progress,
                    def.target_count,
                    if completed { 1_i64 } else { 0_i64 },
                    if prev_claimed { 1_i64 } else { 0_i64 },
                    now
                ],
            )?;
        }

        let summary = StoryStepSummary {
            id: def.id.to_string(),
            chapter: def.chapter,
            step_order: def.step_order,
            title: def.title.to_string(),
            description: def.description.to_string(),
            target_count: def.target_count,
            progress,
            reward_gold: def.reward_gold,
            reward_dust: def.reward_dust,
            reward_class_packs: def.reward_starter_class_packs,
            reward_cosmetic_id: def.reward_cosmetic_id.map(str::to_string),
            action_route: def.action_route.to_string(),
            unlocked: false, // filled in chapter pass below
            completed,
            claimed: prev_claimed,
            claimable: false, // filled in chapter pass below
        };

        if !prev_comp && completed && !prev_claimed {
            newly_completed.push(summary.clone());
        }
        step_items.insert(def.id, summary);
    }

    // Second pass: compute chapter-level unlocks (Chapter 1 always unlocked; Chapter N unlocks
    // once all steps in Chapter N-1 are completed).
    let mut chapters = Vec::with_capacity(STORY_CHAPTERS.len());
    let mut prev_chapter_completed = true;

    for ch in STORY_CHAPTERS {
        let ch_unlocked = ch.chapter == 1 || prev_chapter_completed;
        let mut steps = Vec::new();
        for def in STORY_STEPS.iter().filter(|s| s.chapter == ch.chapter) {
            if let Some(mut item) = step_items.remove(def.id) {
                item.unlocked = ch_unlocked;
                item.claimable = ch_unlocked && item.completed && !item.claimed;
                steps.push(item);
            }
        }
        let ch_completed = steps.iter().all(|s| s.completed);
        prev_chapter_completed = ch_unlocked && ch_completed;
        chapters.push(StoryChapterSummary {
            chapter: ch.chapter,
            title: ch.title.to_string(),
            unlocked: ch_unlocked,
            completed: ch_completed,
            steps,
        });
    }

    // Keep newly_completed strictly to currently unlocked chapters so notifications match UI.
    let unlocked_ids: HashSet<String> = chapters
        .iter()
        .filter(|c| c.unlocked)
        .flat_map(|c| c.steps.iter().map(|s| s.id.clone()))
        .collect();
    newly_completed.retain(|s| unlocked_ids.contains(&s.id));
    for s in &mut newly_completed {
        s.unlocked = true;
        s.claimable = !s.claimed;
    }

    Ok((chapters, newly_completed))
}

// ============================================================================
// Permanent Achievements Loader
// ============================================================================

fn load_achievements<C: DbQuery>(
    conn: &C,
    account_id: i64,
    career: &CareerStatsRow,
    snap: &AccountMetaSnapshot,
) -> Result<(Vec<AchievementSummary>, i64, i64), DbError> {
    let claimed_ids: HashSet<String> = conn
        .query_map(
            "SELECT achievement_id FROM achievement_claims WHERE account_id = ?1;",
            db_params![account_id],
            |r| r.get::<String>(0),
        )?
        .into_iter()
        .collect();

    let catalog = build_achievement_catalog();
    let mut earned_points = 0_i64;
    let mut total_points = 0_i64;
    let mut items = Vec::with_capacity(catalog.len());

    for def in catalog {
        total_points += def.points;
        let claimed = claimed_ids.contains(&def.id);
        let raw_prog = evaluate_achievement_progress(&def, career, snap);
        let progress = if claimed {
            def.target_count
        } else {
            raw_prog.min(def.target_count).max(0)
        };
        let completed = claimed || progress >= def.target_count;
        let held_by_review = def.pvp_gated && is_shadow_or_worse(&snap.trust_state);
        if completed {
            earned_points += def.points;
        }
        items.push(AchievementSummary {
            id: def.id,
            category: def.category.to_string(),
            group_id: def.group_id,
            tier: def.tier,
            points: def.points,
            title: def.title,
            description: def.description,
            target_count: def.target_count,
            progress,
            reward_gold: def.reward_gold,
            reward_dust: def.reward_dust,
            reward_class_pack_class: def.reward_class_pack_class,
            reward_cosmetic_id: def.reward_cosmetic_id,
            completed,
            claimed,
            claimable: completed && !claimed && !held_by_review,
        });
    }

    Ok((items, earned_points, total_points))
}

// ============================================================================
// Event Hooks (Match Settlement, Mode Settlement, Packs, Crafting, Decks)
// ============================================================================

/// Updates `account_career_stats` and advances active Weekly Quests inside an existing
/// settlement transaction (called ONLY when a match passed eligibility & anti-farm checks).
#[allow(clippy::too_many_arguments)]
pub fn record_match_career_and_quests_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    mode: MatchMode,
    won: bool,
    stats: MatchBattleStats,
    player_class: Option<HeroClass>,
    now: i64,
) -> Result<Vec<WeeklyQuestItem>, DbError> {
    let mut career = ensure_career_stats_and_backfill(tx, account_id, now)?;
    let starter_class: String = tx.query_row(
        "SELECT starter_class FROM accounts WHERE id = ?1;",
        db_params![account_id],
        |r| r.get(0),
    )?;
    let class_slug = player_class.map(hero_class_to_starter_slug);

    if let Some(slug) = class_slug {
        *career.class_played.entry(slug.to_string()).or_insert(0) += 1;
        if won {
            *career.class_wins.entry(slug.to_string()).or_insert(0) += 1;
        }
    }
    let class_wins_json =
        serde_json::to_string(&career.class_wins).unwrap_or_else(|_| "{}".to_string());
    let class_played_json =
        serde_json::to_string(&career.class_played).unwrap_or_else(|_| "{}".to_string());

    let won_i = i64::from(won);
    let is_pvp_i = i64::from(matches!(mode, MatchMode::Pvp | MatchMode::Ranked));
    let pvp_won_i = i64::from(matches!(mode, MatchMode::Pvp | MatchMode::Ranked) && won);
    let is_ranked_i = i64::from(mode == MatchMode::Ranked);
    let ranked_won_i = i64::from(mode == MatchMode::Ranked && won);
    let is_arena_i = i64::from(mode == MatchMode::Arena);

    tx.execute(
        "UPDATE account_career_stats
         SET matches_played = matches_played + 1,
             matches_won = matches_won + ?1,
             pvp_matches_played = pvp_matches_played + ?2,
             pvp_matches_won = pvp_matches_won + ?3,
             ranked_matches_played = ranked_matches_played + ?4,
             ranked_matches_won = ranked_matches_won + ?5,
             arena_matches_played = arena_matches_played + ?6,
             evolutions_total = evolutions_total + ?7,
             type_bursts_total = type_bursts_total + ?8,
             super_effective_total = super_effective_total + ?9,
             type_guards_total = type_guards_total + ?10,
             spells_cast_total = spells_cast_total + ?11,
             minions_played_total = minions_played_total + ?12,
             secrets_triggered_total = secrets_triggered_total + ?13,
             weapons_equipped_total = weapons_equipped_total + ?14,
             hero_damage_total = hero_damage_total + ?15,
             healing_done_total = healing_done_total + ?16,
             armor_gained_total = armor_gained_total + ?17,
             hero_powers_used_total = hero_powers_used_total + ?18,
             minions_destroyed_total = minions_destroyed_total + ?19,
             class_wins_json = ?20,
             class_played_json = ?21,
             updated_at = ?22
         WHERE account_id = ?23;",
        db_params![
            won_i,
            is_pvp_i,
            pvp_won_i,
            is_ranked_i,
            ranked_won_i,
            is_arena_i,
            i64::from(stats.evolutions_performed),
            i64::from(stats.type_bursts_used),
            i64::from(stats.super_effective_hits),
            i64::from(stats.type_guards_used),
            i64::from(stats.spells_cast),
            i64::from(stats.minions_played),
            i64::from(stats.secrets_triggered),
            i64::from(stats.weapons_equipped),
            i64::from(stats.damage_dealt_to_hero.max(0)),
            i64::from(stats.healing_done.max(0)),
            i64::from(stats.armor_gained),
            i64::from(stats.hero_powers_used),
            i64::from(stats.minions_destroyed),
            class_wins_json,
            class_played_json,
            now,
            account_id
        ],
    )?;

    // Advance active Weekly Quests for current ISO week (manual claim — never auto-claimed).
    let week_key = iso_week_key_for_unix(now);
    ensure_weekly_quests(tx, account_id, &week_key, &starter_class, now)?;
    let active_weekly = list_weekly_quests_with_params(tx, account_id, &week_key)?;

    let mut newly_completed_weekly = Vec::new();
    for (mut q, params_json) in active_weekly {
        if q.completed || q.claimed {
            continue;
        }
        let mut next_params = params_json.clone();
        let delta: i64 = match q.quest_type.as_str() {
            "weekly_win_matches" => won_i,
            "weekly_play_matches" => 1,
            "weekly_hero_damage" => i64::from(stats.damage_dealt_to_hero.max(0)),
            "weekly_evolve" => i64::from(stats.evolutions_performed),
            "weekly_super_effective" => i64::from(stats.super_effective_hits),
            "weekly_type_burst_or_guard" => {
                i64::from(stats.type_bursts_used) + i64::from(stats.type_guards_used)
            }
            "weekly_cast_spells" => i64::from(stats.spells_cast),
            "weekly_league_or_tower" => {
                i64::from(matches!(mode, MatchMode::League | MatchMode::Tower) && won)
            }
            "weekly_pvp_or_ranked" => is_pvp_i,
            "weekly_multi_class" => {
                if won {
                    if let Some(slug) = class_slug {
                        let mut seen = parse_param_classes(&params_json);
                        if !seen.iter().any(|c| c == slug) {
                            seen.push(slug.to_string());
                            next_params = serde_json::json!({ "classes": seen }).to_string();
                            1
                        } else {
                            0
                        }
                    } else {
                        0
                    }
                } else {
                    0
                }
            }
            _ => 0,
        };

        if delta <= 0 {
            continue;
        }

        let new_progress = (q.progress + delta).min(q.target_count);
        let now_completed = new_progress >= q.target_count;
        tx.execute(
            "UPDATE weekly_quests
             SET progress = ?1, completed = ?2, params_json = ?3, updated_at = ?4
             WHERE id = ?5;",
            db_params![
                new_progress,
                if now_completed { 1_i64 } else { 0_i64 },
                next_params,
                now,
                q.id
            ],
        )?;
        q.progress = new_progress;
        q.completed = now_completed;
        if now_completed {
            newly_completed_weekly.push(q);
        }
    }

    Ok(newly_completed_weekly)
}

/// Non-combat hook: records pack opening(s) inside an active DB transaction.
pub fn record_pack_opened_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    packs_count: i64,
    now: i64,
) -> Result<(), DbError> {
    if packs_count <= 0 {
        return Ok(());
    }
    ensure_career_stats_and_backfill(tx, account_id, now)?;
    tx.execute(
        "UPDATE account_career_stats
         SET packs_opened_total = packs_opened_total + ?1, updated_at = ?2
         WHERE account_id = ?3;",
        db_params![packs_count, now, account_id],
    )?;
    Ok(())
}

/// Non-combat hook: records a Pocket Dust card craft inside an active DB transaction.
pub fn record_card_crafted_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    now: i64,
) -> Result<(), DbError> {
    ensure_career_stats_and_backfill(tx, account_id, now)?;
    tx.execute(
        "UPDATE account_career_stats
         SET cards_crafted_total = cards_crafted_total + 1, updated_at = ?1
         WHERE account_id = ?2;",
        db_params![now, account_id],
    )?;
    Ok(())
}

/// Non-combat hook: records deck creation (manual or auto-starter) inside an active DB transaction.
pub fn record_deck_created_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    now: i64,
) -> Result<(), DbError> {
    ensure_career_stats_and_backfill(tx, account_id, now)?;
    tx.execute(
        "UPDATE account_career_stats
         SET decks_created_total = decks_created_total + 1, updated_at = ?1
         WHERE account_id = ?2;",
        db_params![now, account_id],
    )?;
    Ok(())
}

/// Captures the set of achievement IDs already completed for `account_id` before a match settles,
/// so post-match milestone notifications emit only newly unlocked achievements.
pub async fn snapshot_completed_achievement_ids(
    db: &Db,
    account_id: i64,
) -> Result<HashSet<String>, DbError> {
    let now = unix_now_secs();
    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_account(account_id)?;
        let career = ensure_career_stats_and_backfill(&tx, account_id, now)?;
        let snap = load_account_meta_snapshot(&tx, account_id)?;
        let (achievements, _, _) = load_achievements(&tx, account_id, &career, &snap)?;
        tx.commit()?;
        Ok(achievements
            .into_iter()
            .filter(|a| a.completed)
            .map(|a| a.id)
            .collect())
    })
    .await
}

/// Called AFTER mode-specific settlements (League, Tower, Ranked, Arena) complete so
/// newly completed story steps, unlocked achievements, and live claimable counts reflect
/// the final post-match state.
pub async fn sync_post_match_milestones(
    db: &Db,
    account_id: i64,
    newly_completed_weekly: Vec<WeeklyQuestItem>,
    previously_completed_achievements: &HashSet<String>,
) -> Result<PostMatchQuestMilestones, DbError> {
    let now = unix_now_secs();
    let prev_completed = previously_completed_achievements.clone();
    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_account(account_id)?;
        let career = ensure_career_stats_and_backfill(&tx, account_id, now)?;
        let snap = load_account_meta_snapshot(&tx, account_id)?;
        let week_key = iso_week_key_for_unix(now);
        ensure_weekly_quests(&tx, account_id, &week_key, &snap.starter_class, now)?;
        let weekly_items = list_weekly_quests(&tx, account_id, &week_key)?;
        let weekly_chest = load_weekly_chest_status(
            &tx,
            account_id,
            &week_key,
            &snap.starter_class,
            &weekly_items,
        )?;
        let (story_chapters, newly_completed_story) =
            sync_and_load_story_chapters(&tx, account_id, &career, &snap, now)?;
        let (achievements, _, _) = load_achievements(&tx, account_id, &career, &snap)?;
        let cards = load_collection_items(&tx, account_id)?;
        let pokedex = compute_pokedex_summary(&tx, account_id, &cards)?;

        let newly_unlocked_achievements: Vec<AchievementSummary> = achievements
            .iter()
            .filter(|a| a.claimable && !prev_completed.contains(&a.id))
            .take(5)
            .cloned()
            .collect();

        let counts = compute_claimable_counts(
            &weekly_items,
            &weekly_chest,
            &story_chapters,
            &achievements,
            &pokedex,
        );
        tx.commit()?;

        Ok(PostMatchQuestMilestones {
            newly_completed_weekly,
            newly_completed_story,
            newly_unlocked_achievements,
            claimable_quests_count: counts.total,
        })
    })
    .await
}

fn compute_claimable_counts(
    weekly_items: &[WeeklyQuestItem],
    weekly_chest: &WeeklyChestStatus,
    story_chapters: &[StoryChapterSummary],
    achievements: &[AchievementSummary],
    pokedex: &PokedexSummary,
) -> ClaimableCounts {
    let weekly = weekly_items
        .iter()
        .filter(|q| q.completed && !q.claimed)
        .count() as i64
        + i64::from(weekly_chest.claimable);
    let story = story_chapters
        .iter()
        .flat_map(|c| c.steps.iter())
        .filter(|s| s.claimable)
        .count() as i64;
    let ach_count = achievements.iter().filter(|a| a.claimable).count() as i64;
    let pokedex_count = pokedex.milestones.iter().filter(|m| m.claimable).count() as i64;
    ClaimableCounts {
        weekly,
        story,
        achievements: ach_count,
        pokedex: pokedex_count,
        total: weekly + story + ach_count + pokedex_count,
    }
}

/// Computes the live total number of unclaimed manual rewards for `account_id` (used by `/api/auth/me` & login).
pub fn count_claimable_quests_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    now: i64,
) -> Result<i64, DbError> {
    let career = ensure_career_stats_and_backfill(tx, account_id, now)?;
    let snap = load_account_meta_snapshot(tx, account_id)?;
    let week_key = iso_week_key_for_unix(now);
    ensure_weekly_quests(tx, account_id, &week_key, &snap.starter_class, now)?;
    let weekly_items = list_weekly_quests(tx, account_id, &week_key)?;
    let weekly_chest =
        load_weekly_chest_status(tx, account_id, &week_key, &snap.starter_class, &weekly_items)?;
    let (story_chapters, _) = sync_and_load_story_chapters(tx, account_id, &career, &snap, now)?;
    let (achievements, _, _) = load_achievements(tx, account_id, &career, &snap)?;
    let cards = load_collection_items(tx, account_id)?;
    let pokedex = compute_pokedex_summary(tx, account_id, &cards)?;
    let counts = compute_claimable_counts(
        &weekly_items,
        &weekly_chest,
        &story_chapters,
        &achievements,
        &pokedex,
    );
    Ok(counts.total)
}

/// Loads full Quest Hub state inside an active DB transaction.
fn load_quest_hub_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    daily_reroll_cap: i64,
    weekly_reroll_cap: i64,
    now: i64,
) -> Result<QuestHubResponse, DbError> {
    ensure_daily_quests(tx, account_id, now)?;
    ensure_challenge_quests(tx, account_id, now)?;
    let career = ensure_career_stats_and_backfill(tx, account_id, now)?;
    let snap = load_account_meta_snapshot(tx, account_id)?;

    let day_key = today_daily_key();
    let week_key = iso_week_key_for_unix(now);
    ensure_weekly_quests(tx, account_id, &week_key, &snap.starter_class, now)?;

    let (gold, dust): (i64, i64) = tx.query_row(
        "SELECT gold, dust FROM accounts WHERE id = ?1;",
        db_params![account_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let class_pack_tickets = list_class_pack_tickets(tx, account_id)?;
    let daily_core = list_active_quests(tx, account_id)?;
    let daily_challenges = list_active_challenge_quests(tx, account_id)?;
    let daily_usage = load_daily_usage(tx, account_id, &day_key)?;
    let daily_rerolls_remaining = if daily_reroll_cap > 0 {
        (daily_reroll_cap - daily_usage.quest_rerolls_used).max(0)
    } else {
        99
    };

    let weekly_quests = list_weekly_quests(tx, account_id, &week_key)?;
    let weekly_chest =
        load_weekly_chest_status(tx, account_id, &week_key, &snap.starter_class, &weekly_quests)?;
    let weekly_used = load_weekly_rerolls_used(tx, account_id, &week_key)?;
    let weekly_rerolls_remaining = if weekly_reroll_cap > 0 {
        (weekly_reroll_cap - weekly_used).max(0)
    } else {
        99
    };

    let (story_chapters, _) = sync_and_load_story_chapters(tx, account_id, &career, &snap, now)?;
    let (achievements, achievement_points, achievement_points_total) =
        load_achievements(tx, account_id, &career, &snap)?;
    let cards = load_collection_items(tx, account_id)?;
    let pokedex = compute_pokedex_summary(tx, account_id, &cards)?;
    let claimable_counts = compute_claimable_counts(
        &weekly_quests,
        &weekly_chest,
        &story_chapters,
        &achievements,
        &pokedex,
    );

    Ok(QuestHubResponse {
        gold,
        dust,
        starter_class: snap.starter_class,
        class_pack_tickets,
        daily_core,
        daily_challenges,
        daily_rerolls_remaining,
        daily_rerolls_max: daily_reroll_cap.max(0),
        next_daily_reset_at: next_daily_reset_unix(now),
        week_key,
        weekly_quests,
        weekly_chest,
        weekly_rerolls_remaining,
        weekly_rerolls_max: weekly_reroll_cap.max(0),
        next_weekly_reset_at: next_weekly_reset_unix(now),
        story_chapters,
        achievements,
        achievement_points,
        achievement_points_total,
        pokedex,
        claimable_counts,
    })
}

fn grant_cosmetic_id_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    cosmetic_spec: &str,
    now: i64,
) -> Result<(), DbError> {
    let Some((kind, item_id)) = cosmetic_spec.split_once(':') else {
        return Ok(());
    };
    tx.execute(
        "INSERT INTO account_cosmetics (account_id, kind, item_id, unlocked_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO NOTHING;",
        db_params![account_id, kind, item_id, now],
    )?;
    Ok(())
}

fn apply_reward_bundle_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    bundle: &ClaimedRewardBundle,
    now: i64,
) -> Result<(), DbError> {
    if bundle.gold > 0 || bundle.dust > 0 {
        tx.execute(
            "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
            db_params![bundle.gold, bundle.dust, account_id],
        )?;
    }
    for (slug, count) in &bundle.class_packs {
        if *count > 0 {
            grant_class_pack_ticket(tx, account_id, slug, *count, now)?;
        }
    }
    for cos in &bundle.cosmetics {
        grant_cosmetic_id_in_tx(tx, account_id, cos, now)?;
    }
    Ok(())
}

fn claim_single_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    category: &str,
    id: &str,
    now: i64,
) -> Result<Result<ClaimedRewardBundle, QuestError>, DbError> {
    let career = ensure_career_stats_and_backfill(tx, account_id, now)?;
    let snap = load_account_meta_snapshot(tx, account_id)?;
    let week_key = iso_week_key_for_unix(now);
    let mut bundle = ClaimedRewardBundle::default();

    match category {
        "weekly" => {
            let quest_id: i64 = match id.parse() {
                Ok(v) => v,
                Err(_) => {
                    return Ok(Err(QuestError::NotFound(
                        "Weekly quest not found.".to_string(),
                    )))
                }
            };
            let row: Option<(i64, i64, Option<String>, i64, i64)> = tx
                .query_row(
                    "SELECT reward_gold, reward_dust, reward_class_pack_class, completed, claimed
                     FROM weekly_quests
                     WHERE id = ?1 AND account_id = ?2 AND week_key = ?3;",
                    db_params![quest_id, account_id, week_key.as_str()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            let Some((gold, dust, pack_cls, completed, claimed)) = row else {
                return Ok(Err(QuestError::NotFound(
                    "Weekly quest not found.".to_string(),
                )));
            };
            if claimed != 0 {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "Weekly quest reward has already been claimed.".to_string(),
                )));
            }
            if completed == 0 {
                return Ok(Err(QuestError::NotClaimable(
                    "Complete this weekly quest before claiming its reward.".to_string(),
                )));
            }
            let updated = tx.execute(
                "UPDATE weekly_quests
                 SET claimed = 1, claimed_at = ?1, updated_at = ?1
                 WHERE id = ?2 AND account_id = ?3 AND week_key = ?4
                   AND completed = 1 AND claimed = 0;",
                db_params![now, quest_id, account_id, week_key.as_str()],
            )?;
            if updated != 1 {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "Weekly quest reward has already been claimed.".to_string(),
                )));
            }
            bundle.gold = gold;
            bundle.dust = dust;
            if let Some(cls) = pack_cls {
                *bundle.class_packs.entry(cls).or_insert(0) += 1;
            }
        }
        "weekly_chest" => {
            let target_week = if id.is_empty() || id == "current" {
                week_key.as_str()
            } else {
                id
            };
            if target_week != week_key {
                return Ok(Err(QuestError::NotFound(
                    "Weekly bonus chest is only claimable for the active week.".to_string(),
                )));
            }
            ensure_weekly_quests(tx, account_id, &week_key, &snap.starter_class, now)?;
            let items = list_weekly_quests(tx, account_id, &week_key)?;
            let chest =
                load_weekly_chest_status(tx, account_id, &week_key, &snap.starter_class, &items)?;
            if chest.claimed {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "This week's bonus chest has already been claimed.".to_string(),
                )));
            }
            if !chest.claimable {
                return Ok(Err(QuestError::NotClaimable(
                    "Complete all 3 weekly quests to unlock the weekly bonus chest.".to_string(),
                )));
            }
            let inserted = tx.execute(
                "INSERT INTO weekly_chest_claims (
                    account_id, week_key, reward_gold, reward_dust, reward_class_pack_class, claimed_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(account_id, week_key) DO NOTHING;",
                db_params![
                    account_id,
                    week_key,
                    WEEKLY_CHEST_REWARD_GOLD,
                    WEEKLY_CHEST_REWARD_DUST,
                    snap.starter_class,
                    now
                ],
            )?;
            if inserted != 1 {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "This week's bonus chest has already been claimed.".to_string(),
                )));
            }
            bundle.gold = WEEKLY_CHEST_REWARD_GOLD;
            bundle.dust = WEEKLY_CHEST_REWARD_DUST;
            *bundle
                .class_packs
                .entry(snap.starter_class.clone())
                .or_insert(0) += 1;
        }
        "story" => {
            let (chapters, _) = sync_and_load_story_chapters(tx, account_id, &career, &snap, now)?;
            let step = chapters
                .iter()
                .flat_map(|c| c.steps.iter())
                .find(|s| s.id == id)
                .cloned();
            let Some(step) = step else {
                return Ok(Err(QuestError::NotFound(
                    "Trainer Journey step not found.".to_string(),
                )));
            };
            if step.claimed {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "This Trainer Journey reward has already been claimed.".to_string(),
                )));
            }
            if !step.unlocked || !step.completed {
                return Ok(Err(QuestError::NotClaimable(
                    "This Trainer Journey step is not completed yet.".to_string(),
                )));
            }
            let updated = tx.execute(
                "UPDATE story_quest_progress
                 SET claimed = 1, claimed_at = ?1, updated_at = ?1
                 WHERE account_id = ?2 AND quest_id = ?3 AND completed = 1 AND claimed = 0;",
                db_params![now, account_id, id],
            )?;
            if updated != 1 {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "This Trainer Journey reward has already been claimed.".to_string(),
                )));
            }
            bundle.gold = step.reward_gold;
            bundle.dust = step.reward_dust;
            if step.reward_class_packs > 0 {
                *bundle
                    .class_packs
                    .entry(snap.starter_class.clone())
                    .or_insert(0) += step.reward_class_packs;
            }
            if let Some(cos) = step.reward_cosmetic_id {
                bundle.cosmetics.push(cos);
            }
        }
        "achievement" => {
            let (achievements, _, _) = load_achievements(tx, account_id, &career, &snap)?;
            let Some(ach) = achievements.into_iter().find(|a| a.id == id) else {
                return Ok(Err(QuestError::NotFound(
                    "Achievement not found.".to_string(),
                )));
            };
            if ach.claimed {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "This achievement reward has already been claimed.".to_string(),
                )));
            }
            if !ach.completed {
                return Ok(Err(QuestError::NotClaimable(
                    "This achievement is not completed yet.".to_string(),
                )));
            }
            if !ach.claimable {
                return Ok(Err(QuestError::HeldForReview(
                    "Achievement reward is temporarily held pending fair-play review.".to_string(),
                )));
            }
            let inserted = tx.execute(
                "INSERT INTO achievement_claims (
                    account_id, achievement_id, reward_gold, reward_dust,
                    reward_class_pack_class, reward_cosmetic_id, claimed_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(account_id, achievement_id) DO NOTHING;",
                db_params![
                    account_id,
                    ach.id,
                    ach.reward_gold,
                    ach.reward_dust,
                    ach.reward_class_pack_class,
                    ach.reward_cosmetic_id,
                    now
                ],
            )?;
            if inserted != 1 {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "This achievement reward has already been claimed.".to_string(),
                )));
            }
            bundle.gold = ach.reward_gold;
            bundle.dust = ach.reward_dust;
            if let Some(cls) = ach.reward_class_pack_class {
                *bundle.class_packs.entry(cls).or_insert(0) += 1;
            }
            if let Some(cos) = ach.reward_cosmetic_id {
                bundle.cosmetics.push(cos);
            }
        }
        "pokedex" => {
            let Some(&(milestone_id, threshold, reward_gold, reward_dust)) = POKEDEX_MILESTONES
                .iter()
                .find(|(mid, _, _, _)| *mid == id)
            else {
                return Ok(Err(QuestError::NotFound(
                    "Pokédex milestone not found.".to_string(),
                )));
            };
            let cards = load_collection_items(tx, account_id)?;
            let summary = compute_pokedex_summary(tx, account_id, &cards)?;
            if summary.unique_owned < threshold {
                return Ok(Err(QuestError::NotClaimable(
                    "Pokédex milestone threshold not reached yet.".to_string(),
                )));
            }
            let inserted = tx.execute(
                "INSERT INTO pokedex_claims (account_id, milestone_id, claimed_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(account_id, milestone_id) DO NOTHING;",
                db_params![account_id, milestone_id, now],
            )?;
            if inserted != 1 {
                return Ok(Err(QuestError::AlreadyClaimed(
                    "Pokédex milestone already claimed.".to_string(),
                )));
            }
            bundle.gold = reward_gold;
            bundle.dust = reward_dust;
        }
        _ => return Ok(Err(QuestError::InvalidCategory)),
    }

    apply_reward_bundle_in_tx(tx, account_id, &bundle, now)?;
    Ok(Ok(bundle))
}

// ============================================================================
// HTTP Handlers (`GET /api/quests`, `POST /api/quests/claim`, `claim-all`, `reroll`)
// ============================================================================

/// `GET /api/quests` (authenticated)
pub async fn quest_hub_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<QuestHubResponse>, QuestError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let daily_cap = state.config.anticheat.daily_quest_reroll_cap;
    let weekly_cap = state.config.anticheat.weekly_quest_reroll_cap;
    let now = unix_now_secs();

    let hub = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let resp = load_quest_hub_in_tx(&tx, account_id, daily_cap, weekly_cap, now)?;
            tx.commit()?;
            Ok(resp)
        })
        .await
        .map_err(|_| QuestError::Internal)?;

    Ok(Json(hub))
}

/// `POST /api/quests/claim` (authenticated)
pub async fn claim_quest_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ClaimQuestRequest>,
) -> Result<Json<ClaimQuestResponse>, QuestError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let category = payload.category.trim().to_ascii_lowercase();
    let id = payload.id.trim().to_string();
    let daily_cap = state.config.anticheat.daily_quest_reroll_cap;
    let weekly_cap = state.config.anticheat.weekly_quest_reroll_cap;
    let now = unix_now_secs();

    let res: Result<Result<ClaimQuestResponse, QuestError>, DbError> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let bundle = match claim_single_in_tx(&tx, account_id, &category, &id, now)? {
                Ok(b) => b,
                Err(err) => return Ok(Err(err)),
            };
            let hub = load_quest_hub_in_tx(&tx, account_id, daily_cap, weekly_cap, now)?;
            tx.commit()?;
            Ok(Ok(ClaimQuestResponse {
                category,
                id,
                rewards: bundle,
                gold_balance: hub.gold,
                dust_balance: hub.dust,
                class_pack_tickets: hub.class_pack_tickets.clone(),
                hub,
            }))
        })
        .await;

    match res {
        Ok(Ok(resp)) => Ok(Json(resp)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(QuestError::Internal),
    }
}

/// `POST /api/quests/claim-all` (authenticated)
pub async fn claim_all_quests_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ClaimAllQuestsResponse>, QuestError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let parsed: ClaimAllQuestsRequest = if body.is_empty() {
        ClaimAllQuestsRequest::default()
    } else {
        serde_json::from_slice(&body).map_err(|_| QuestError::InvalidCategory)?
    };
    let filter_cat = parsed
        .category
        .unwrap_or_else(|| "all".to_string())
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        filter_cat.as_str(),
        "all" | "weekly" | "story" | "achievement" | "achievements" | "pokedex"
    ) {
        return Err(QuestError::InvalidCategory);
    }

    let daily_cap = state.config.anticheat.daily_quest_reroll_cap;
    let weekly_cap = state.config.anticheat.weekly_quest_reroll_cap;
    let now = unix_now_secs();

    let resp = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;

            let initial = load_quest_hub_in_tx(&tx, account_id, daily_cap, weekly_cap, now)?;
            let mut total_bundle = ClaimedRewardBundle::default();
            let mut claimed_count = 0_i64;

            if filter_cat == "all" || filter_cat == "weekly" {
                for q in &initial.weekly_quests {
                    if q.completed && !q.claimed {
                        let updated = tx.execute(
                            "UPDATE weekly_quests
                             SET claimed = 1, claimed_at = ?1, updated_at = ?1
                             WHERE id = ?2 AND account_id = ?3 AND completed = 1 AND claimed = 0;",
                            db_params![now, q.id, account_id],
                        )?;
                        if updated == 1 {
                            total_bundle.gold += q.reward_gold;
                            total_bundle.dust += q.reward_dust;
                            if let Some(ref cls) = q.reward_class_pack_class {
                                *total_bundle.class_packs.entry(cls.clone()).or_insert(0) += 1;
                            }
                            claimed_count += 1;
                        }
                    }
                }
                if initial.weekly_chest.claimable {
                    let inserted = tx.execute(
                        "INSERT INTO weekly_chest_claims (
                            account_id, week_key, reward_gold, reward_dust, reward_class_pack_class, claimed_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                         ON CONFLICT(account_id, week_key) DO NOTHING;",
                        db_params![
                            account_id,
                            initial.week_key,
                            WEEKLY_CHEST_REWARD_GOLD,
                            WEEKLY_CHEST_REWARD_DUST,
                            initial.starter_class,
                            now
                        ],
                    )?;
                    if inserted == 1 {
                        total_bundle.gold += WEEKLY_CHEST_REWARD_GOLD;
                        total_bundle.dust += WEEKLY_CHEST_REWARD_DUST;
                        *total_bundle
                            .class_packs
                            .entry(initial.starter_class.clone())
                            .or_insert(0) += 1;
                        claimed_count += 1;
                    }
                }
            }

            if filter_cat == "all" || filter_cat == "story" {
                for ch in &initial.story_chapters {
                    for s in &ch.steps {
                        if s.claimable {
                            let updated = tx.execute(
                                "UPDATE story_quest_progress
                                 SET claimed = 1, claimed_at = ?1, updated_at = ?1
                                 WHERE account_id = ?2 AND quest_id = ?3 AND completed = 1 AND claimed = 0;",
                                db_params![now, account_id, s.id],
                            )?;
                            if updated == 1 {
                                total_bundle.gold += s.reward_gold;
                                total_bundle.dust += s.reward_dust;
                                if s.reward_class_packs > 0 {
                                    *total_bundle
                                        .class_packs
                                        .entry(initial.starter_class.clone())
                                        .or_insert(0) += s.reward_class_packs;
                                }
                                if let Some(ref cos) = s.reward_cosmetic_id {
                                    total_bundle.cosmetics.push(cos.clone());
                                }
                                claimed_count += 1;
                            }
                        }
                    }
                }
            }

            if filter_cat == "all"
                || filter_cat == "achievement"
                || filter_cat == "achievements"
            {
                for a in &initial.achievements {
                    if a.claimable {
                        let inserted = tx.execute(
                            "INSERT INTO achievement_claims (
                                account_id, achievement_id, reward_gold, reward_dust,
                                reward_class_pack_class, reward_cosmetic_id, claimed_at
                             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                             ON CONFLICT(account_id, achievement_id) DO NOTHING;",
                            db_params![
                                account_id,
                                a.id,
                                a.reward_gold,
                                a.reward_dust,
                                a.reward_class_pack_class,
                                a.reward_cosmetic_id,
                                now
                            ],
                        )?;
                        if inserted == 1 {
                            total_bundle.gold += a.reward_gold;
                            total_bundle.dust += a.reward_dust;
                            if let Some(ref cls) = a.reward_class_pack_class {
                                *total_bundle.class_packs.entry(cls.clone()).or_insert(0) += 1;
                            }
                            if let Some(ref cos) = a.reward_cosmetic_id {
                                total_bundle.cosmetics.push(cos.clone());
                            }
                            claimed_count += 1;
                        }
                    }
                }
            }

            if filter_cat == "all"
                || filter_cat == "pokedex"
                || filter_cat == "achievement"
                || filter_cat == "achievements"
            {
                for m in &initial.pokedex.milestones {
                    if m.claimable {
                        let inserted = tx.execute(
                            "INSERT INTO pokedex_claims (account_id, milestone_id, claimed_at)
                             VALUES (?1, ?2, ?3)
                             ON CONFLICT(account_id, milestone_id) DO NOTHING;",
                            db_params![account_id, m.id, now],
                        )?;
                        if inserted == 1 {
                            total_bundle.gold += m.reward_gold;
                            total_bundle.dust += m.reward_dust;
                            claimed_count += 1;
                        }
                    }
                }
            }

            if claimed_count > 0 {
                apply_reward_bundle_in_tx(&tx, account_id, &total_bundle, now)?;
            }

            let hub = load_quest_hub_in_tx(&tx, account_id, daily_cap, weekly_cap, now)?;
            tx.commit()?;

            Ok(ClaimAllQuestsResponse {
                claimed_count,
                rewards: total_bundle,
                gold_balance: hub.gold,
                dust_balance: hub.dust,
                class_pack_tickets: hub.class_pack_tickets.clone(),
                hub,
            })
        })
        .await
        .map_err(|_| QuestError::Internal)?;

    Ok(Json(resp))
}

/// `POST /api/quests/reroll` (authenticated): rerolls a daily challenge or weekly quest.
pub async fn reroll_quest_v2_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<RerollQuestV2Request>,
) -> Result<Json<RerollQuestV2Response>, QuestError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let category = payload.category.trim().to_ascii_lowercase();
    let quest_id = payload.quest_id;
    let now = unix_now_secs();
    let day_key = today_daily_key();
    let week_key = iso_week_key_for_unix(now);
    let daily_cap = state.config.anticheat.daily_quest_reroll_cap;
    let weekly_cap = state.config.anticheat.weekly_quest_reroll_cap;
    let reroll_cooldown = state.config.anticheat.quest_reroll_cooldown_secs as i64;

    let res: Result<Result<QuestHubResponse, QuestError>, DbError> = state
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
            if reroll_cooldown > 0
                && last_reroll > 0
                && now.saturating_sub(last_reroll) < reroll_cooldown
            {
                return Ok(Err(QuestError::RerollLimited(
                    "Please wait a moment before rerolling another quest.".to_string(),
                )));
            }

            match category.as_str() {
                "daily_challenge" => {
                    let usage = load_daily_usage(&tx, account_id, &day_key)?;
                    if daily_cap > 0 && usage.quest_rerolls_used >= daily_cap {
                        return Ok(Err(QuestError::RerollLimited(format!(
                            "Daily quest reroll limit reached ({daily_cap}/day)."
                        ))));
                    }
                    let active = list_active_challenge_quests(&tx, account_id)?;
                    let Some(target) = active.iter().find(|q| q.id == quest_id) else {
                        return Ok(Err(QuestError::NotFound(
                            "Challenge quest not found.".to_string(),
                        )));
                    };
                    let excluded: Vec<String> =
                        active.iter().map(|q| q.quest_type.clone()).collect();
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
                }
                "weekly" => {
                    let used = load_weekly_rerolls_used(&tx, account_id, &week_key)?;
                    if weekly_cap > 0 && used >= weekly_cap {
                        return Ok(Err(QuestError::RerollLimited(format!(
                            "Weekly quest reroll limit reached ({weekly_cap}/week)."
                        ))));
                    }
                    let starter_class: String = tx.query_row(
                        "SELECT starter_class FROM accounts WHERE id = ?1;",
                        db_params![account_id],
                        |r| r.get(0),
                    )?;
                    let items = list_weekly_quests(&tx, account_id, &week_key)?;
                    let Some(target) = items.iter().find(|q| q.id == quest_id) else {
                        return Ok(Err(QuestError::NotFound(
                            "Weekly quest not found.".to_string(),
                        )));
                    };
                    if target.completed || target.claimed {
                        return Ok(Err(QuestError::NotClaimable(
                            "Completed weekly quests cannot be rerolled.".to_string(),
                        )));
                    }
                    let slot = target.slot_index;
                    let candidates: Vec<&WeeklyQuestDef> = WEEKLY_QUEST_POOL
                        .iter()
                        .filter(|def| def.slot_index == slot && def.quest_type != target.quest_type)
                        .collect();
                    let mut rng = OsRng;
                    let replacement = if !candidates.is_empty() {
                        candidates[rng.gen_range(0..candidates.len())]
                    } else {
                        WEEKLY_QUEST_POOL
                            .iter()
                            .find(|def| def.quest_type != target.quest_type)
                            .unwrap_or(&WEEKLY_QUEST_POOL[0])
                    };
                    let reward_pack: Option<&str> = if replacement.grants_starter_class_pack {
                        Some(starter_class.as_str())
                    } else {
                        None
                    };
                    tx.execute(
                        "UPDATE weekly_quests
                         SET quest_type = ?1, params_json = '{}', target_count = ?2, progress = 0,
                             reward_gold = ?3, reward_dust = ?4, reward_class_pack_class = ?5,
                             completed = 0, claimed = 0, updated_at = ?6
                         WHERE id = ?7 AND account_id = ?8;",
                        db_params![
                            replacement.quest_type,
                            replacement.target_count,
                            replacement.reward_gold,
                            replacement.reward_dust,
                            reward_pack,
                            now,
                            quest_id,
                            account_id
                        ],
                    )?;
                    tx.execute(
                        "UPDATE accounts SET last_quest_reroll_at = ?1 WHERE id = ?2;",
                        db_params![now, account_id],
                    )?;
                    add_weekly_reroll_usage(&tx, account_id, &week_key, now)?;
                }
                _ => return Ok(Err(QuestError::InvalidCategory)),
            }

            let hub = load_quest_hub_in_tx(&tx, account_id, daily_cap, weekly_cap, now)?;
            tx.commit()?;
            Ok(Ok(hub))
        })
        .await;

    match res {
        Ok(Ok(hub)) => Ok(Json(RerollQuestV2Response { hub })),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(QuestError::Internal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_week_key_handles_epoch_year_boundaries_and_resets() {
        // 1970-01-01 00:00:00 UTC (Thursday) -> 1970-W01
        assert_eq!(iso_week_key_for_unix(0), "1970-W01");
        assert_eq!(next_weekly_reset_unix(0), 4 * 86_400); // Monday 1970-01-05

        // 2026-12-28 00:00:00 UTC (Monday) -> 2026-W53
        let dec_28_2026 = days_from_civil(2026, 12, 28) * 86_400;
        assert_eq!(iso_week_key_for_unix(dec_28_2026), "2026-W53");
        assert_eq!(
            next_weekly_reset_unix(dec_28_2026),
            days_from_civil(2027, 1, 4) * 86_400
        );

        // 2025-12-29 (Monday) belongs to ISO week 2026-W01
        let dec_29_2025 = days_from_civil(2025, 12, 29) * 86_400;
        assert_eq!(iso_week_key_for_unix(dec_29_2025), "2026-W01");
    }

    #[test]
    fn challenge_pool_has_18_unique_types() {
        let mut seen = HashSet::new();
        for def in CHALLENGE_QUEST_POOL {
            assert!(seen.insert(def.quest_type), "duplicate {}", def.quest_type);
        }
        assert_eq!(CHALLENGE_QUEST_POOL.len(), 18);
    }
}
