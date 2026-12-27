//! JSON WebSocket wire protocol for `pokestone-server` (`GET /ws`).

use pokestone_core::{GameAction, GameEvent, PlayerId, ValidAction};
use serde::{Deserialize, Serialize};

use crate::auth::AccountSummary;
use crate::economy::{MatchMode, MatchRewardSettlement, QuestSummary};
use crate::ws::redaction::RedactedGameState;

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
    pub quest_updates: Vec<QuestSummary>,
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
            quest_updates: s.quest_updates.clone(),
        }
    }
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
    /// Create a private Room Code PvP lobby.
    CreateRoom {
        deck_id: i64,
        #[serde(default)]
        board_theme: Option<String>,
    },
    /// Join an existing Room Code PvP lobby.
    JoinRoom { room_code: String, deck_id: i64 },
    /// Cancel a waiting room created by this client.
    CancelRoom { room_code: String },
    /// Enter the FIFO Quick Match PvP queue.
    QueueQuickMatch {
        deck_id: i64,
        #[serde(default)]
        board_theme: Option<String>,
    },
    /// Leave the FIFO Quick Match PvP queue.
    CancelQueue,
    /// Start an authoritative server-hosted match against `pokestone_core::ai`.
    StartAiMatch {
        deck_id: i64,
        #[serde(default)]
        board_theme: Option<String>,
        #[serde(default)]
        ai_class: Option<String>,
    },
    /// Submit an authoritative `GameAction` to an active match actor.
    GameAction {
        match_id: String,
        action: GameAction,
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
        state: RedactedGameState,
        valid_actions: Vec<ValidAction>,
    },
    MatchUpdate {
        match_id: String,
        your_player_id: PlayerId,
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
