//! JSON WebSocket wire protocol for `pokestone-server` (`GET /ws`).

use pokestone_core::{GameAction, GameEvent, GameState, PlayerId, ValidAction};
use serde::{Deserialize, Serialize};

use crate::auth::AccountSummary;
use crate::economy::MatchMode;

/// Reason a match terminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchEndReason {
    Normal,
    Concede,
    AfkAutoConcede,
}

/// Incoming JSON frames sent by WebSocket clients.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Mandatory first frame after WebSocket upgrade; authenticates using a short-lived session token.
    Auth { session_token: String },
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
        state: GameState,
        valid_actions: Vec<ValidAction>,
    },
    MatchUpdate {
        match_id: String,
        your_player_id: PlayerId,
        state: GameState,
        events: Vec<GameEvent>,
        valid_actions: Vec<ValidAction>,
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
