//! WebSocket lobby manager supporting Room Code PvP, FIFO Quick Match, AI Match hosting,
//! active-match reconnect routing, and per-match `tokio` actor lifecycle.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pokestone_core::{CardDatabase, CardFinish, GameAction, HeroClass, DECK_SIZE};
use rand::{rngs::OsRng, Rng, RngCore};
use tokio::sync::mpsc;

use crate::auth::AccountSummary;
use crate::decks::{deck_error_code, load_and_validate_deck, parse_hero_class, DeckApiError, ValidatedDeck};
use crate::economy::MatchMode;
use crate::ws::match_actor::{spawn_match_actor, HumanSeat, MatchCommand, MatchSeat};
use crate::ws::protocol::ServerMessage;
use crate::AppState;

const ROOM_CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const ROOM_CODE_LEN: usize = 6;

#[derive(Debug)]
struct WaitingRoom {
    host_conn_id: u64,
    host_account_id: i64,
    host_nickname: String,
    host_deck: ValidatedDeck,
    host_tx: mpsc::UnboundedSender<ServerMessage>,
    board_theme: String,
}

#[derive(Debug)]
struct QueuedPlayer {
    conn_id: u64,
    account_id: i64,
    nickname: String,
    deck: ValidatedDeck,
    tx: mpsc::UnboundedSender<ServerMessage>,
    board_theme: String,
}

#[derive(Default)]
struct LobbyInner {
    rooms: HashMap<String, WaitingRoom>,
    quick_match_queue: VecDeque<QueuedPlayer>,
    active_matches: HashMap<String, mpsc::UnboundedSender<MatchCommand>>,
    account_matches: HashMap<i64, String>,
}

/// Thread-safe shared lobby & matchmaking state.
#[derive(Clone, Default)]
pub struct Lobby {
    inner: Arc<Mutex<LobbyInner>>,
    next_conn_id: Arc<AtomicU64>,
}

impl Lobby {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn alloc_conn_id(&self) -> u64 {
        self.next_conn_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Returns the active `match_id` for `account_id`, if any.
    pub fn active_match_for_account(&self, account_id: i64) -> Option<String> {
        let inner = self.lock_inner();
        let match_id = inner.account_matches.get(&account_id)?;
        if inner.active_matches.contains_key(match_id) {
            Some(match_id.clone())
        } else {
            None
        }
    }

    /// Removes a completed match actor from the routing table and account index.
    pub fn remove_match(&self, match_id: &str) {
        let mut inner = self.lock_inner();
        inner.active_matches.remove(match_id);
        inner.account_matches.retain(|_, mid| mid != match_id);
    }

    /// Cleans up waiting rooms and queue entries owned by a disconnected socket,
    /// and notifies any active match actor so the per-seat reconnect grace timer starts.
    pub fn handle_disconnect(&self, conn_id: u64, account_id: i64) {
        let active_match_tx = {
            let mut inner = self.lock_inner();
            inner.rooms.retain(|_, room| room.host_conn_id != conn_id);
            inner.quick_match_queue.retain(|q| q.conn_id != conn_id);
            inner
                .account_matches
                .get(&account_id)
                .and_then(|mid| inner.active_matches.get(mid).cloned())
        };

        if let Some(match_tx) = active_match_tx {
            let _ = match_tx.send(MatchCommand::PlayerDisconnected {
                account_id,
                conn_id,
            });
        }
    }

    /// Re-attaches a reconnecting socket to an active match actor.
    pub fn reconnect_match(
        &self,
        conn_id: u64,
        account_id: i64,
        requested_match_id: Option<&str>,
        tx: &mpsc::UnboundedSender<ServerMessage>,
    ) -> bool {
        let target_tx = {
            let inner = self.lock_inner();
            let resolved_id = match requested_match_id {
                Some(id) => Some(id.to_string()),
                None => inner.account_matches.get(&account_id).cloned(),
            };
            resolved_id.and_then(|mid| inner.active_matches.get(&mid).cloned())
        };

        let Some(match_tx) = target_tx else {
            let _ = tx.send(ServerMessage::error(
                "match_not_found",
                "No active match found to reconnect to.",
            ));
            return false;
        };

        if match_tx
            .send(MatchCommand::PlayerReconnected {
                account_id,
                conn_id,
                tx: tx.clone(),
            })
            .is_err()
        {
            let _ = tx.send(ServerMessage::error(
                "match_ended",
                "Match has already ended.",
            ));
            return false;
        }
        true
    }

    /// Handles `create_room { deck_id, board_theme }`.
    pub async fn create_room(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        board_theme: Option<String>,
        tx: &mpsc::UnboundedSender<ServerMessage>,
    ) {
        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = tx.send(deck_err_to_ws(err));
                return;
            }
        };

        let theme = normalize_board_theme(board_theme);
        let room_code = {
            let mut inner = self.lock_inner();
            // Remove any prior room hosted by this same connection.
            inner.rooms.retain(|_, r| r.host_conn_id != conn_id);

            let mut code = generate_room_code();
            while inner.rooms.contains_key(&code) {
                code = generate_room_code();
            }

            inner.rooms.insert(
                code.clone(),
                WaitingRoom {
                    host_conn_id: conn_id,
                    host_account_id: account.id,
                    host_nickname: account.nickname.clone(),
                    host_deck: deck,
                    host_tx: tx.clone(),
                    board_theme: theme.clone(),
                },
            );
            code
        };

        let _ = tx.send(ServerMessage::RoomCreated {
            room_code,
            board_theme: theme,
        });
    }

    /// Handles `cancel_room { room_code }`.
    pub fn cancel_room(
        &self,
        conn_id: u64,
        room_code: &str,
        tx: &mpsc::UnboundedSender<ServerMessage>,
    ) {
        let normalized = room_code.trim().to_ascii_uppercase();
        let removed = {
            let mut inner = self.lock_inner();
            match inner.rooms.get(&normalized) {
                Some(room) if room.host_conn_id == conn_id => {
                    inner.rooms.remove(&normalized);
                    true
                }
                _ => false,
            }
        };

        if removed {
            let _ = tx.send(ServerMessage::RoomCanceled {
                room_code: normalized,
            });
        } else {
            let _ = tx.send(ServerMessage::error(
                "room_not_found",
                "Room code not found or not owned by you.",
            ));
        }
    }

    /// Handles `join_room { room_code, deck_id }`.
    pub async fn join_room(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        room_code: &str,
        deck_id: i64,
        tx: &mpsc::UnboundedSender<ServerMessage>,
    ) {
        let normalized = room_code.trim().to_ascii_uppercase();
        if normalized.len() != ROOM_CODE_LEN
            || !normalized
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            let _ = tx.send(ServerMessage::error(
                "room_not_found",
                "Invalid room code format.",
            ));
            return;
        }

        let joiner_deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = tx.send(deck_err_to_ws(err));
                return;
            }
        };

        let room = {
            let mut inner = self.lock_inner();
            match inner.rooms.get(&normalized) {
                None => {
                    let _ = tx.send(ServerMessage::error(
                        "room_not_found",
                        format!("Room '{normalized}' does not exist."),
                    ));
                    return;
                }
                Some(r) if r.host_account_id == account.id => {
                    let _ = tx.send(ServerMessage::error(
                        "cannot_join_own_room",
                        "You cannot join your own room.",
                    ));
                    return;
                }
                Some(r) if r.host_tx.is_closed() => {
                    inner.rooms.remove(&normalized);
                    let _ = tx.send(ServerMessage::error(
                        "room_not_found",
                        "Room host has disconnected.",
                    ));
                    return;
                }
                Some(_) => inner.rooms.remove(&normalized).expect("checked above"),
            }
        };

        let p1 = MatchSeat::Human(HumanSeat {
            conn_id: room.host_conn_id,
            account_id: room.host_account_id,
            nickname: room.host_nickname,
            deck: room.host_deck,
            tx: room.host_tx.clone(),
        });
        let p2 = MatchSeat::Human(HumanSeat {
            conn_id,
            account_id: account.id,
            nickname: account.nickname.clone(),
            deck: joiner_deck,
            tx: tx.clone(),
        });

        if let Err(err) = self.launch_match(state, MatchMode::Pvp, room.board_theme, p1, p2) {
            let _ = room
                .host_tx
                .send(ServerMessage::error("match_init_failed", err.clone()));
            let _ = tx.send(ServerMessage::error("match_init_failed", err));
        }
    }

    /// Handles `queue_quick_match { deck_id, board_theme }` using FIFO pairing.
    pub async fn queue_quick_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        board_theme: Option<String>,
        tx: &mpsc::UnboundedSender<ServerMessage>,
    ) {
        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = tx.send(deck_err_to_ws(err));
                return;
            }
        };

        let theme = normalize_board_theme(board_theme);

        let paired_opponent = {
            let mut inner = self.lock_inner();

            // Purge stale closed connections from queue.
            inner.quick_match_queue.retain(|q| !q.tx.is_closed());

            if inner
                .quick_match_queue
                .iter()
                .any(|q| q.account_id == account.id)
            {
                let _ = tx.send(ServerMessage::error(
                    "already_in_queue",
                    "You are already in the Quick Match queue.",
                ));
                return;
            }

            if let Some(opponent) = inner.quick_match_queue.pop_front() {
                Some(opponent)
            } else {
                inner.quick_match_queue.push_back(QueuedPlayer {
                    conn_id,
                    account_id: account.id,
                    nickname: account.nickname.clone(),
                    deck,
                    tx: tx.clone(),
                    board_theme: theme,
                });
                let position = inner.quick_match_queue.len();
                let _ = tx.send(ServerMessage::QueueJoined { position });
                return;
            }
        };

        if let Some(opp) = paired_opponent {
            let chosen_theme = if opp.board_theme != "random" {
                opp.board_theme
            } else {
                theme
            };
            let p1 = MatchSeat::Human(HumanSeat {
                conn_id: opp.conn_id,
                account_id: opp.account_id,
                nickname: opp.nickname,
                deck: opp.deck,
                tx: opp.tx.clone(),
            });
            let p2 = MatchSeat::Human(HumanSeat {
                conn_id,
                account_id: account.id,
                nickname: account.nickname.clone(),
                deck,
                tx: tx.clone(),
            });

            if let Err(err) = self.launch_match(state, MatchMode::Pvp, chosen_theme, p1, p2) {
                let _ = opp
                    .tx
                    .send(ServerMessage::error("match_init_failed", err.clone()));
                let _ = tx.send(ServerMessage::error("match_init_failed", err));
            }
        }
    }

    /// Handles `cancel_queue`.
    pub fn cancel_queue(&self, account_id: i64, tx: &mpsc::UnboundedSender<ServerMessage>) {
        {
            let mut inner = self.lock_inner();
            inner
                .quick_match_queue
                .retain(|q| q.account_id != account_id);
        }
        let _ = tx.send(ServerMessage::QueueCanceled);
    }

    /// Handles `start_ai_match { deck_id, board_theme, ai_class }`.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_ai_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        board_theme: Option<String>,
        ai_class_raw: Option<String>,
        tx: &mpsc::UnboundedSender<ServerMessage>,
    ) {
        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = tx.send(deck_err_to_ws(err));
                return;
            }
        };

        let ai_class = match ai_class_raw {
            Some(raw) if !raw.trim().is_empty() => match parse_hero_class(&raw) {
                Some(hc) => hc,
                None => {
                    let _ = tx.send(ServerMessage::error(
                        "InvalidHeroClass",
                        "AI hero class must be one of the 9 playable Pokemon classes.",
                    ));
                    return;
                }
            },
            _ => default_ai_opponent_class(deck.hero_class),
        };

        let ai_deck = build_legal_ai_deck(ai_class);
        let theme = normalize_board_theme(board_theme);

        let p1 = MatchSeat::Human(HumanSeat {
            conn_id,
            account_id: account.id,
            nickname: account.nickname.clone(),
            deck,
            tx: tx.clone(),
        });
        let p2 = MatchSeat::Ai {
            nickname: format!("Pokestone AI ({ai_class:?})"),
            hero_class: ai_class,
            deck: ai_deck,
        };

        if let Err(err) = self.launch_match(state, MatchMode::Ai, theme, p1, p2) {
            let _ = tx.send(ServerMessage::error("match_init_failed", err));
        }
    }

    /// Routes an incoming `game_action { match_id, action }` to its active match actor.
    pub fn forward_game_action(
        &self,
        account_id: i64,
        match_id: &str,
        action: GameAction,
        tx: &mpsc::UnboundedSender<ServerMessage>,
    ) {
        let target_tx = {
            let inner = self.lock_inner();
            inner.active_matches.get(match_id).cloned()
        };

        let Some(match_tx) = target_tx else {
            let _ = tx.send(ServerMessage::error(
                "match_not_found",
                format!("Active match '{match_id}' not found."),
            ));
            return;
        };

        if match_tx
            .send(MatchCommand::GameAction { account_id, action })
            .is_err()
        {
            let _ = tx.send(ServerMessage::error(
                "match_ended",
                "Match has already ended.",
            ));
        }
    }

    fn launch_match(
        &self,
        state: &AppState,
        mode: MatchMode,
        board_theme: String,
        p1: MatchSeat,
        p2: MatchSeat,
    ) -> Result<String, String> {
        let match_id = generate_match_id();
        let seed = OsRng.next_u64();

        let p1_acct = p1.human().map(|h| h.account_id);
        let p2_acct = p2.human().map(|h| h.account_id);

        let cmd_tx = spawn_match_actor(
            match_id.clone(),
            mode,
            seed,
            board_theme,
            p1,
            p2,
            state.config.match_config,
            state.db.clone(),
            self.clone(),
        )?;

        let mut inner = self.lock_inner();
        inner.active_matches.insert(match_id.clone(), cmd_tx);
        if let Some(id) = p1_acct {
            inner.account_matches.insert(id, match_id.clone());
        }
        if let Some(id) = p2_acct {
            inner.account_matches.insert(id, match_id.clone());
        }
        Ok(match_id)
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, LobbyInner> {
        match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

fn generate_room_code() -> String {
    let mut rng = OsRng;
    (0..ROOM_CODE_LEN)
        .map(|_| {
            let idx = rng.gen_range(0..ROOM_CODE_ALPHABET.len());
            ROOM_CODE_ALPHABET[idx] as char
        })
        .collect()
}

fn generate_match_id() -> String {
    let mut bytes = [0u8; 8];
    OsRng.fill_bytes(&mut bytes);
    format!("m_{}", hex::encode(bytes))
}

fn normalize_board_theme(raw: Option<String>) -> String {
    match raw {
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed.len() > 32 || trimmed.chars().any(|c| c.is_control()) {
                "random".to_string()
            } else {
                trimmed.to_ascii_lowercase()
            }
        }
        None => "random".to_string(),
    }
}

fn default_ai_opponent_class(player_class: HeroClass) -> HeroClass {
    if player_class == HeroClass::Water {
        HeroClass::Fire
    } else {
        HeroClass::Water
    }
}

/// Builds a deterministic, legal 30-card Standard Core deck for an AI opponent.
pub fn build_legal_ai_deck(hero_class: HeroClass) -> Vec<(String, CardFinish)> {
    let db = CardDatabase::standard_core();
    let mut deck = Vec::with_capacity(DECK_SIZE);

    let mut class_cards = db.class_cards(hero_class);
    class_cards.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    for entry in class_cards {
        let max_copies = entry.def.rarity.max_copies_in_deck();
        for _ in 0..max_copies {
            if deck.len() >= DECK_SIZE {
                return deck;
            }
            deck.push((entry.def.id.clone(), CardFinish::Normal));
        }
    }

    let mut neutral_cards = db.neutral_cards();
    neutral_cards.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    for entry in neutral_cards {
        let max_copies = entry.def.rarity.max_copies_in_deck();
        for _ in 0..max_copies {
            if deck.len() >= DECK_SIZE {
                return deck;
            }
            deck.push((entry.def.id.clone(), CardFinish::Normal));
        }
    }

    deck
}

fn deck_err_to_ws(err: DeckApiError) -> ServerMessage {
    match err {
        DeckApiError::DeckNotFound => ServerMessage::error("DeckNotFound", "Deck not found."),
        DeckApiError::DeckForbidden => {
            ServerMessage::error("DeckForbidden", "You do not own this deck.")
        }
        DeckApiError::InvalidHeroClass => {
            ServerMessage::error("InvalidHeroClass", "Invalid hero class on deck.")
        }
        DeckApiError::Validation(val_err) => {
            ServerMessage::error(deck_error_code(&val_err), val_err.to_string())
        }
        _ => ServerMessage::error("deck_error", "Unable to load deck for match."),
    }
}
