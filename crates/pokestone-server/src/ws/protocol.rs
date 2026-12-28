//! JSON WebSocket wire protocol for `pokestone-server` (`GET /ws`).

use pokestone_core::{GameAction, GameEvent, PlayerId, ValidAction};
use serde::{Deserialize, Serialize};

use crate::arena::ArenaPostMatchOutcome;
use crate::auth::AccountSummary;
use crate::economy::{MatchMode, MatchRewardSettlement, QuestSummary};
use crate::league::{LeagueDifficulty, LeaguePostMatchOutcome};
use crate::quests::{AchievementSummary, StoryStepSummary, WeeklyQuestItem};
use crate::ranked::RankedPostMatchOutcome;
use crate::tower::TowerPostMatchOutcome;
use crate::ws::redaction::RedactedGameState;

/// Mode-specific post-match progression payload attached to `ServerMessage::MatchEnded`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MatchMetaOutcome {
    League(LeaguePostMatchOutcome),
    Tower(TowerPostMatchOutcome),
    Ranked(RankedPostMatchOutcome),
    Arena(ArenaPostMatchOutcome),
}

/// Cosmetic Partner Pokemon equipped by a match seat (zero gameplay impact).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerInfo {
    pub dex_id: u16,
    #[serde(default)]
    pub shiny: bool,
}

impl Default for PartnerInfo {
    fn default() -> Self {
        Self {
            dex_id: 25,
            shiny: false,
        }
    }
}

/// Safe preset Partner Pokemon emote kinds relayed during a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartnerEmoteKind {
    Greet,
    Cheer,
    Sweat,
    Think,
    Gg,
}

/// Reason a match terminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchEndReason {
    Normal,
    Concede,
    AfkAutoConcede,
    DisconnectForfeit,
}

/// Per-player reward breakdown delivered in `ServerMessage::MatchEnded`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchEndReward {
    pub eligible: bool,
    pub anti_farm_blocked: bool,
    pub match_gold: i64,
    pub quest_gold: i64,
    pub gold_earned: i64,
    pub new_gold_balance: i64,
    #[serde(default)]
    pub match_dust: i64,
    #[serde(default)]
    pub quest_dust: i64,
    #[serde(default)]
    pub dust_earned: i64,
    #[serde(default)]
    pub new_dust_balance: i64,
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

impl From<&MatchRewardSettlement> for MatchEndReward {
    fn from(s: &MatchRewardSettlement) -> Self {
        Self {
            eligible: s.eligible,
            anti_farm_blocked: s.anti_farm_blocked,
            match_gold: s.match_gold,
            quest_gold: s.quest_gold,
            gold_earned: s.total_gold_awarded,
            new_gold_balance: s.new_gold_balance,
            match_dust: s.match_dust,
            quest_dust: s.quest_dust,
            dust_earned: s.total_dust_awarded,
            new_dust_balance: s.new_dust_balance,
            quest_updates: s.quest_updates.clone(),
            newly_completed_weekly: s.newly_completed_weekly.clone(),
            newly_completed_story: s.newly_completed_story.clone(),
            newly_unlocked_achievements: s.newly_unlocked_achievements.clone(),
            claimable_quests_count: s.claimable_quests_count,
        }
    }
}

/// Lightweight corroborating input telemetry optionally attached to `ClientMessage::GameAction`.
/// Contains zero raw coordinate arrays or PII and is NEVER used as a standalone ban trigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionClientMeta {
    #[serde(default)]
    pub input_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gesture_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer_samples: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_trusted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_blur_count: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms_since_focus: Option<u32>,
}

/// Incoming JSON frames sent by WebSocket clients.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Mandatory first frame after WebSocket upgrade; authenticates using a short-lived session token.
    Auth { session_token: String },
    /// Explicitly re-attach to an active match during the reconnect grace window.
    Reconnect {
        #[serde(default)]
        match_id: Option<String>,
    },
    /// Create a private Room Code PvP lobby with optional Special Rule mutators.
    CreateRoom {
        deck_id: i64,
        #[serde(default)]
        mutators: Vec<String>,
    },
    /// Join an existing Room Code PvP lobby.
    JoinRoom { room_code: String, deck_id: i64 },
    /// Cancel a waiting room created by this client.
    CancelRoom { room_code: String },
    /// Enter the FIFO Quick Match PvP queue.
    QueueQuickMatch { deck_id: i64 },
    /// Enter the Ranked PvP ladder queue (awards/deducts Elo RP & Poké Ball tiers).
    QueueRankedMatch { deck_id: i64 },
    /// Leave any active PvP matchmaking queue (Quick or Ranked).
    CancelQueue,
    /// Start an authoritative server-hosted match against `pokestone_core::ai`.
    StartAiMatch {
        deck_id: i64,
        #[serde(default)]
        ai_class: Option<String>,
    },
    /// Challenge a Pokemon League Gym Leader or Champion Red using an owned 30-card deck.
    StartLeagueMatch {
        deck_id: i64,
        boss_id: String,
        #[serde(default)]
        difficulty: LeagueDifficulty,
    },
    /// Launch the current floor battle of an active Roguelike Battle Tower run.
    StartTowerMatch { run_id: i64 },
    /// Queue a drafted 30-card Arena run into online Arena PvP matchmaking.
    QueueArenaMatch { run_id: i64 },
    /// Battle an AI Arena challenger using a drafted 30-card Arena run.
    StartArenaAiMatch { run_id: i64 },
    /// Submit an authoritative `GameAction` to an active match actor.
    GameAction {
        match_id: String,
        action: GameAction,
        #[serde(default)]
        state_nonce: Option<u64>,
        #[serde(default)]
        client_meta: Option<ActionClientMeta>,
    },
    /// Send a purely cosmetic Partner Pokemon emote to the match (3s per-seat cooldown).
    PartnerEmote {
        match_id: String,
        emote: PartnerEmoteKind,
    },
    /// Lightweight keep-alive ping.
    Ping,
}

/// Outgoing JSON frames pushed by `pokestone-server` to WebSocket clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Authenticated {
        account: AccountSummary,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        active_match_id: Option<String>,
    },
    RoomCreated {
        room_code: String,
        board_theme: String,
        #[serde(default)]
        mutators: Vec<String>,
    },
    RoomCanceled {
        room_code: String,
    },
    QueueJoined {
        position: usize,
    },
    QueueCanceled,
    MatchStarted {
        match_id: String,
        mode: MatchMode,
        your_player_id: PlayerId,
        board_theme: String,
        opponent_nickname: String,
        opponent_class: String,
        #[serde(default)]
        your_card_back: String,
        #[serde(default)]
        opponent_card_back: String,
        #[serde(default)]
        your_partner: PartnerInfo,
        #[serde(default)]
        opponent_partner: PartnerInfo,
        #[serde(default)]
        state_nonce: u64,
        state: RedactedGameState,
        valid_actions: Vec<ValidAction>,
    },
    MatchUpdate {
        match_id: String,
        your_player_id: PlayerId,
        #[serde(default)]
        state_nonce: u64,
        state: RedactedGameState,
        events: Vec<GameEvent>,
        valid_actions: Vec<ValidAction>,
    },
    MatchReconnected {
        match_id: String,
        mode: MatchMode,
        your_player_id: PlayerId,
        seat: PlayerId,
        board_theme: String,
        opponent_nickname: String,
        opponent_class: String,
        #[serde(default)]
        your_card_back: String,
        #[serde(default)]
        opponent_card_back: String,
        #[serde(default)]
        your_partner: PartnerInfo,
        #[serde(default)]
        opponent_partner: PartnerInfo,
        #[serde(default)]
        state_nonce: u64,
        state: RedactedGameState,
        valid_actions: Vec<ValidAction>,
        turn_remaining_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rope_remaining_ms: Option<u64>,
    },
    OpponentDisconnected {
        match_id: String,
        player: PlayerId,
        grace_seconds: u64,
        grace_ms: u64,
    },
    OpponentReconnected {
        match_id: String,
        player: PlayerId,
    },
    RopeWarning {
        match_id: String,
        player: PlayerId,
        turn_number: u32,
        remaining_ms: u64,
        seconds_remaining: u64,
    },
    TurnTimedOut {
        match_id: String,
        player: PlayerId,
        turn_number: u32,
        consecutive_afk_turns: u8,
        auto_conceded: bool,
    },
    MatchEnded {
        match_id: String,
        winner: Option<PlayerId>,
        reason: MatchEndReason,
        turns_played: u32,
        #[serde(default)]
        duration_secs: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reward: Option<MatchEndReward>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meta_outcome: Option<MatchMetaOutcome>,
    },
    PartnerEmote {
        match_id: String,
        player: PlayerId,
        emote: PartnerEmoteKind,
    },
    Error {
        code: String,
        message: String,
    },
    Pong,
}

impl ServerMessage {
    pub fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Error {
            code: code.into(),
            message: message.into(),
        }
    }
}
