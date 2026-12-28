//! WebSocket lobby manager supporting Room Code PvP, FIFO Quick Match, AI Match hosting,
//! active-match reconnect routing, and per-match `tokio` actor lifecycle.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pokestone_core::{
    hero_class_meta, CardDatabase, CardFinish, CardKind, DeckEntry, GameAction, HeroClass,
    MatchModifiers, PassiveEffect, Rarity, DECK_SIZE, TOWER_POKE_BALL_ID, TOWER_ULTRA_BALL_ID,
};
use rand::{rngs::OsRng, Rng, RngCore};
use tokio::sync::{mpsc, oneshot};

use crate::anticheat::{
    count_completed_legit_matches, get_account_trust_state, is_shadow_or_worse,
    played_ranked_recently, queue_activity_bucket,
};
use crate::arena::load_arena_run_for_match;
use crate::auth::AccountSummary;
use crate::decks::{
    deck_error_code, load_and_validate_deck, parse_hero_class, DeckApiError, ValidatedDeck,
};
use crate::economy::MatchMode;
use crate::league::{
    boss_match_modifiers, build_boss_deck, find_boss, is_boss_unlocked, LeagueDifficulty,
};
use crate::ranked::LobbyPresenceResponse;
use crate::tower::{
    build_tower_floor_encounter, load_run_for_match, relics_to_passives, roll_tower_wild_encounter,
};
use crate::ws::match_actor::{
    spawn_match_actor, HumanSeat, MatchCommand, MatchMetaContext, MatchSeat,
};
use crate::ws::protocol::{ActionClientMeta, PartnerEmoteKind, ServerMessage};
use crate::ws::{send_ws, WsOutTx};
use crate::AppState;

const ROOM_CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const ROOM_CODE_LEN: usize = 6;
const MAX_WAITING_ROOMS: usize = 500;
const WAITING_ROOM_TTL: Duration = Duration::from_secs(15 * 60);

/// Converts Special Rule Room mutator slugs into symmetric `PassiveEffect`s for both players.
pub fn room_mutators_to_passives(mutators: &[String]) -> Vec<PassiveEffect> {
    let mut out = Vec::new();
    for raw in mutators {
        match raw.trim().to_ascii_lowercase().as_str() {
            "inverse_room" => out.push(PassiveEffect::PermanentInverseRoom),
            "turbo_mana" => out.push(PassiveEffect::StartingExtraMana { extra: 2 }),
            "unlimited_burst" => out.push(PassiveEffect::StartingTypeBurstCharges { extra: 8 }),
            "rare_candy_party" => out.push(PassiveEffect::EvolveBonus {
                cost_reduction: 1,
                bonus_attack: 2,
                bonus_health: 2,
            }),
            "choice_band_brawl" => out.push(PassiveEffect::FriendlyMinionAttackBonus { amount: 2 }),
            "master_ball_chaos" => {
                out.push(PassiveEffect::StartingBonusLegendary { cost_reduction: 3 })
            }
            _ => {}
        }
    }
    out
}

fn sanitize_room_mutators(raw: Vec<String>) -> Vec<String> {
    const ALLOWED: &[&str] = &[
        "inverse_room",
        "turbo_mana",
        "unlimited_burst",
        "rare_candy_party",
        "choice_band_brawl",
        "master_ball_chaos",
    ];
    let mut unique = Vec::new();
    for m in raw {
        let slug = m.trim().to_ascii_lowercase();
        if ALLOWED.contains(&slug.as_str()) && !unique.contains(&slug) {
            unique.push(slug);
        }
    }
    unique
}

#[derive(Debug)]
struct WaitingRoom {
    host_conn_id: u64,
    host_account_id: i64,
    host_nickname: String,
    host_deck: ValidatedDeck,
    host_tx: WsOutTx,
    host_ip_hash: String,
    host_subnet_hash: String,
    board_theme: String,
    mutators: Vec<String>,
    created_at: Instant,
}

#[derive(Debug)]
struct QueuedPlayer {
    conn_id: u64,
    account_id: i64,
    nickname: String,
    deck: ValidatedDeck,
    tx: WsOutTx,
    ip_hash: String,
    subnet_hash: String,
    is_shadow: bool,
    ranked_rp: i64,
    queued_at: Instant,
    arena_run_id: Option<i64>,
}

struct OnlineConn {
    account_id: i64,
    ip_hash: String,
    subnet_hash: String,
    connected_at: Instant,
    kick_tx: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
struct LobbyInner {
    rooms: HashMap<String, WaitingRoom>,
    quick_match_queue: VecDeque<QueuedPlayer>,
    ranked_match_queue: VecDeque<QueuedPlayer>,
    arena_match_queue: VecDeque<QueuedPlayer>,
    active_matches: HashMap<String, mpsc::Sender<MatchCommand>>,
    account_matches: HashMap<i64, String>,
    online_conns: HashMap<u64, OnlineConn>,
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

    /// Registers an authenticated WebSocket connection and enforces the per-account
    /// simultaneous connection cap (evicting the oldest connection if exceeded).
    pub fn register_connection(
        &self,
        conn_id: u64,
        account_id: i64,
        ip_hash: String,
        subnet_hash: String,
        kick_tx: oneshot::Sender<()>,
        max_conns_per_account: usize,
    ) {
        let mut evicted_kicks = Vec::new();
        {
            let mut inner = self.lock_inner();
            inner.online_conns.insert(
                conn_id,
                OnlineConn {
                    account_id,
                    ip_hash,
                    subnet_hash,
                    connected_at: Instant::now(),
                    kick_tx: Some(kick_tx),
                },
            );
            if max_conns_per_account > 0 {
                let mut same_account: Vec<(u64, Instant)> = inner
                    .online_conns
                    .iter()
                    .filter(|(_, c)| c.account_id == account_id)
                    .map(|(&cid, c)| (cid, c.connected_at))
                    .collect();
                if same_account.len() > max_conns_per_account {
                    same_account.sort_by_key(|&(_, ts)| ts);
                    let to_evict = same_account.len() - max_conns_per_account;
                    for (old_cid, _) in same_account.into_iter().take(to_evict) {
                        if let Some(mut old) = inner.online_conns.remove(&old_cid) {
                            if let Some(k) = old.kick_tx.take() {
                                evicted_kicks.push(k);
                            }
                        }
                    }
                }
            }
        }
        for kick in evicted_kicks {
            let _ = kick.send(());
        }
    }

    fn conn_network_hashes(&self, conn_id: u64) -> (String, String) {
        let inner = self.lock_inner();
        inner
            .online_conns
            .get(&conn_id)
            .map(|c| (c.ip_hash.clone(), c.subnet_hash.clone()))
            .unwrap_or_default()
    }

    /// Forces abandonment of any active match owned by `account_id` (used when retiring
    /// Tower/Arena runs mid-battle via HTTP API).
    pub fn abandon_active_match(&self, account_id: i64) {
        let actor_tx = {
            let mut inner = self.lock_inner();
            inner
                .account_matches
                .remove(&account_id)
                .and_then(|mid| inner.active_matches.get(&mid).cloned())
        };
        if let Some(tx) = actor_tx {
            let _ = tx.try_send(MatchCommand::Abandoned { account_id });
        }
    }

    /// Returns live online trainers, coarsened queue buckets (anti-queue-sniping), and active match count.
    pub fn presence(&self) -> LobbyPresenceResponse {
        let inner = self.lock_inner();
        let unique_online: HashSet<i64> =
            inner.online_conns.values().map(|c| c.account_id).collect();
        let (ranked_act, ranked_bucket) = queue_activity_bucket(inner.ranked_match_queue.len());
        let (quick_act, quick_bucket) = queue_activity_bucket(inner.quick_match_queue.len());
        let (arena_act, arena_bucket) = queue_activity_bucket(inner.arena_match_queue.len());
        LobbyPresenceResponse {
            online_trainers: unique_online.len(),
            ranked_queue_size: ranked_bucket,
            quick_queue_size: quick_bucket,
            arena_queue_size: arena_bucket,
            active_matches: inner.active_matches.len(),
            ranked_queue_activity: ranked_act.to_string(),
            quick_queue_activity: quick_act.to_string(),
            arena_queue_activity: arena_act.to_string(),
        }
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
            inner.online_conns.remove(&conn_id);
            inner.rooms.retain(|_, room| room.host_conn_id != conn_id);
            inner.quick_match_queue.retain(|q| q.conn_id != conn_id);
            inner.ranked_match_queue.retain(|q| q.conn_id != conn_id);
            inner.arena_match_queue.retain(|q| q.conn_id != conn_id);
            inner
                .account_matches
                .get(&account_id)
                .and_then(|mid| inner.active_matches.get(mid).cloned())
        };

        if let Some(match_tx) = active_match_tx {
            let _ = match_tx.try_send(MatchCommand::PlayerDisconnected {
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
        tx: &WsOutTx,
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
            let _ = send_ws(
                tx,
                ServerMessage::error(
                    "match_not_found",
                    "No active match found to reconnect to.",
                ),
            );
            return false;
        };

        if match_tx
            .try_send(MatchCommand::PlayerReconnected {
                account_id,
                conn_id,
                tx: tx.clone(),
            })
            .is_err()
        {
            let _ = send_ws(
                tx,
                ServerMessage::error("match_ended", "Match has already ended."),
            );
            return false;
        }
        true
    }

    /// Handles `create_room { deck_id, mutators }`.
    pub async fn create_room(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        mutators: Vec<String>,
        tx: &WsOutTx,
    ) {
        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = send_ws(tx, deck_err_to_ws(err));
                return;
            }
        };

        let (host_ip_hash, host_subnet_hash) = self.conn_network_hashes(conn_id);
        let theme = random_board_theme();
        let clean_mutators = sanitize_room_mutators(mutators);
        let now = Instant::now();
        let room_code = {
            let mut inner = self.lock_inner();
            // Purge expired or disconnected rooms and any prior room hosted by this account.
            inner.rooms.retain(|_, r| {
                r.host_conn_id != conn_id
                    && r.host_account_id != account.id
                    && !r.host_tx.is_closed()
                    && now.saturating_duration_since(r.created_at) < WAITING_ROOM_TTL
            });

            if inner.rooms.len() >= MAX_WAITING_ROOMS {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "lobby_full",
                        "Too many open rooms right now; please try again shortly.",
                    ),
                );
                return;
            }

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
                    host_ip_hash,
                    host_subnet_hash,
                    board_theme: theme.clone(),
                    mutators: clean_mutators.clone(),
                    created_at: now,
                },
            );
            code
        };

        let _ = send_ws(
            tx,
            ServerMessage::RoomCreated {
                room_code,
                board_theme: theme,
                mutators: clean_mutators,
            },
        );
    }

    /// Handles `cancel_room { room_code }`.
    pub fn cancel_room(&self, conn_id: u64, room_code: &str, tx: &WsOutTx) {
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
            let _ = send_ws(
                tx,
                ServerMessage::RoomCanceled {
                    room_code: normalized,
                },
            );
        } else {
            let _ = send_ws(
                tx,
                ServerMessage::error(
                    "room_not_found",
                    "Room code not found or not owned by you.",
                ),
            );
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
        tx: &WsOutTx,
    ) {
        let normalized = room_code.trim().to_ascii_uppercase();
        if normalized.len() != ROOM_CODE_LEN
            || !normalized
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            let _ = send_ws(
                tx,
                ServerMessage::error("room_not_found", "Invalid room code format."),
            );
            return;
        }

        let joiner_deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = send_ws(tx, deck_err_to_ws(err));
                return;
            }
        };

        let room = {
            let mut inner = self.lock_inner();
            let now = Instant::now();
            match inner.rooms.get(&normalized) {
                None => {
                    let _ = send_ws(
                        tx,
                        ServerMessage::error(
                            "room_not_found",
                            format!("Room '{normalized}' does not exist."),
                        ),
                    );
                    return;
                }
                Some(r) if r.host_account_id == account.id => {
                    let _ = send_ws(
                        tx,
                        ServerMessage::error(
                            "cannot_join_own_room",
                            "You cannot join your own room.",
                        ),
                    );
                    return;
                }
                Some(r)
                    if r.host_tx.is_closed()
                        || now.saturating_duration_since(r.created_at) >= WAITING_ROOM_TTL =>
                {
                    inner.rooms.remove(&normalized);
                    let _ = send_ws(
                        tx,
                        ServerMessage::error("room_not_found", "Room host has disconnected."),
                    );
                    return;
                }
                Some(_) => inner.rooms.remove(&normalized).expect("checked above"),
            }
        };

        let (joiner_ip_hash, joiner_subnet_hash) = self.conn_network_hashes(conn_id);
        let p1 = MatchSeat::Human(HumanSeat {
            conn_id: room.host_conn_id,
            account_id: room.host_account_id,
            nickname: room.host_nickname,
            deck: room.host_deck,
            tx: room.host_tx.clone(),
            ip_hash: room.host_ip_hash,
            subnet_hash: room.host_subnet_hash,
        });
        let p2 = MatchSeat::Human(HumanSeat {
            conn_id,
            account_id: account.id,
            nickname: account.nickname.clone(),
            deck: joiner_deck,
            tx: tx.clone(),
            ip_hash: joiner_ip_hash,
            subnet_hash: joiner_subnet_hash,
        });

        let shared_passives = room_mutators_to_passives(&room.mutators);
        let match_mode = if shared_passives.is_empty() {
            MatchMode::Pvp
        } else {
            // Special Rule Mutator rooms never grant gold/dust/quest progress.
            MatchMode::Custom
        };
        let modifiers = MatchModifiers {
            p1: shared_passives.clone(),
            p2: shared_passives,
        };

        if let Err(err) = self.launch_match_with_meta(
            state,
            match_mode,
            room.board_theme,
            p1,
            p2,
            modifiers,
            MatchMetaContext::Standard,
        ) {
            let _ = send_ws(
                &room.host_tx,
                ServerMessage::error("match_init_failed", err.clone()),
            );
            let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
        }
    }

    /// Handles `queue_quick_match { deck_id }` using FIFO pairing.
    pub async fn queue_quick_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        tx: &WsOutTx,
    ) {
        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = send_ws(tx, deck_err_to_ws(err));
                return;
            }
        };
        let (ip_hash, subnet_hash) = self.conn_network_hashes(conn_id);
        let trust_state = get_account_trust_state(&state.db, account.id).await;
        let is_shadow = is_shadow_or_worse(&trust_state);

        let paired_opponent = {
            let mut inner = self.lock_inner();

            // Purge stale closed connections from queue.
            inner.quick_match_queue.retain(|q| !q.tx.is_closed());

            if inner
                .quick_match_queue
                .iter()
                .any(|q| q.account_id == account.id)
            {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "already_in_queue",
                        "You are already in the Quick Match queue.",
                    ),
                );
                return;
            }

            let match_idx = inner
                .quick_match_queue
                .iter()
                .position(|q| q.is_shadow == is_shadow);
            if let Some(idx) = match_idx {
                inner.quick_match_queue.remove(idx)
            } else {
                inner.quick_match_queue.push_back(QueuedPlayer {
                    conn_id,
                    account_id: account.id,
                    nickname: account.nickname.clone(),
                    deck,
                    tx: tx.clone(),
                    ip_hash,
                    subnet_hash,
                    is_shadow,
                    ranked_rp: account.ranked_rp,
                    queued_at: Instant::now(),
                    arena_run_id: None,
                });
                let position = inner.quick_match_queue.len();
                let _ = send_ws(tx, ServerMessage::QueueJoined { position });
                return;
            }
        };

        if let Some(opp) = paired_opponent {
            let chosen_theme = random_board_theme();
            let p1 = MatchSeat::Human(HumanSeat {
                conn_id: opp.conn_id,
                account_id: opp.account_id,
                nickname: opp.nickname,
                deck: opp.deck,
                tx: opp.tx.clone(),
                ip_hash: opp.ip_hash,
                subnet_hash: opp.subnet_hash,
            });
            let p2 = MatchSeat::Human(HumanSeat {
                conn_id,
                account_id: account.id,
                nickname: account.nickname.clone(),
                deck,
                tx: tx.clone(),
                ip_hash,
                subnet_hash,
            });

            if let Err(err) = self.launch_match(state, MatchMode::Pvp, chosen_theme, p1, p2) {
                let _ = send_ws(&opp.tx, ServerMessage::error("match_init_failed", err.clone()));
                let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
            }
        }
    }

    /// Handles `cancel_queue` for Quick Match, Ranked, and Arena queues.
    pub fn cancel_queue(&self, account_id: i64, tx: &WsOutTx) {
        {
            let mut inner = self.lock_inner();
            inner
                .quick_match_queue
                .retain(|q| q.account_id != account_id);
            inner
                .ranked_match_queue
                .retain(|q| q.account_id != account_id);
            inner
                .arena_match_queue
                .retain(|q| q.account_id != account_id);
        }
        let _ = send_ws(tx, ServerMessage::QueueCanceled);
    }

    /// Handles `queue_ranked_match { deck_id }` with RP-range expanding matchmaking,
    /// ranked unlock gate, shadow pool isolation, same-IP/subnet blocking, and rematch cooldown.
    pub async fn queue_ranked_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        tx: &WsOutTx,
    ) {
        let min_matches = state.config.anticheat.min_matches_for_ranked;
        if min_matches > 0 {
            let completed = count_completed_legit_matches(&state.db, account.id).await;
            if completed < min_matches {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "ranked_locked",
                        format!(
                            "Complete at least {min_matches} legitimate matches before entering Ranked PvP."
                        ),
                    ),
                );
                return;
            }
        }

        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = send_ws(tx, deck_err_to_ws(err));
                return;
            }
        };
        let (ip_hash, subnet_hash) = self.conn_network_hashes(conn_id);
        let trust_state = get_account_trust_state(&state.db, account.id).await;
        let is_shadow = is_shadow_or_worse(&trust_state);
        let block_same_ip = state.config.anticheat.block_same_ip_ranked;
        let rematch_cooldown = state.config.anticheat.recent_opponent_cooldown_secs;
        let my_rp = account.ranked_rp;
        let now = Instant::now();

        // Snapshot eligible candidate account IDs under lock, then verify DB rematch cooldown async.
        let candidate_ids: Vec<(i64, i64)> = {
            let mut inner = self.lock_inner();
            inner.ranked_match_queue.retain(|q| !q.tx.is_closed());
            if inner
                .ranked_match_queue
                .iter()
                .any(|q| q.account_id == account.id)
            {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "already_queued",
                        "You are already in the Ranked PvP queue.",
                    ),
                );
                return;
            }
            inner
                .quick_match_queue
                .retain(|q| q.account_id != account.id);
            inner
                .arena_match_queue
                .retain(|q| q.account_id != account.id);
            inner.rooms.retain(|_, r| r.host_account_id != account.id);

            let mut list: Vec<(i64, i64)> = inner
                .ranked_match_queue
                .iter()
                .filter_map(|q| {
                    if q.is_shadow != is_shadow {
                        return None;
                    }
                    if block_same_ip
                        && ((!ip_hash.is_empty() && q.ip_hash == ip_hash)
                            || (!subnet_hash.is_empty() && q.subnet_hash == subnet_hash))
                    {
                        return None;
                    }
                    let diff = (q.ranked_rp - my_rp).abs();
                    let waited_secs = now.saturating_duration_since(q.queued_at).as_secs();
                    let allowed_gap = if waited_secs >= 30 {
                        i64::MAX
                    } else if waited_secs >= 15 {
                        350
                    } else {
                        150
                    };
                    if diff <= allowed_gap {
                        Some((q.account_id, diff))
                    } else {
                        None
                    }
                })
                .collect();
            list.sort_by_key(|&(_, diff)| diff);
            list
        };

        let mut chosen_opp_account_id: Option<i64> = None;
        for (cand_id, _) in candidate_ids {
            if !played_ranked_recently(&state.db, account.id, cand_id, rematch_cooldown).await {
                chosen_opp_account_id = Some(cand_id);
                break;
            }
        }

        let paired_opponent = {
            let mut inner = self.lock_inner();
            inner.ranked_match_queue.retain(|q| !q.tx.is_closed());
            if let Some(target_id) = chosen_opp_account_id {
                if let Some(idx) = inner
                    .ranked_match_queue
                    .iter()
                    .position(|q| q.account_id == target_id)
                {
                    inner.ranked_match_queue.remove(idx)
                } else {
                    inner.ranked_match_queue.push_back(QueuedPlayer {
                        conn_id,
                        account_id: account.id,
                        nickname: account.nickname.clone(),
                        deck: deck.clone(),
                        tx: tx.clone(),
                        ip_hash: ip_hash.clone(),
                        subnet_hash: subnet_hash.clone(),
                        is_shadow,
                        ranked_rp: my_rp,
                        queued_at: now,
                        arena_run_id: None,
                    });
                    let position = inner.ranked_match_queue.len();
                    let _ = send_ws(tx, ServerMessage::QueueJoined { position });
                    None
                }
            } else {
                inner.ranked_match_queue.push_back(QueuedPlayer {
                    conn_id,
                    account_id: account.id,
                    nickname: account.nickname.clone(),
                    deck: deck.clone(),
                    tx: tx.clone(),
                    ip_hash: ip_hash.clone(),
                    subnet_hash: subnet_hash.clone(),
                    is_shadow,
                    ranked_rp: my_rp,
                    queued_at: now,
                    arena_run_id: None,
                });
                let position = inner.ranked_match_queue.len();
                let _ = send_ws(tx, ServerMessage::QueueJoined { position });
                None
            }
        };

        if let Some(opp) = paired_opponent {
            let chosen_theme = random_board_theme();
            let p1 = MatchSeat::Human(HumanSeat {
                conn_id: opp.conn_id,
                account_id: opp.account_id,
                nickname: opp.nickname,
                deck: opp.deck,
                tx: opp.tx.clone(),
                ip_hash: opp.ip_hash,
                subnet_hash: opp.subnet_hash,
            });
            let p2 = MatchSeat::Human(HumanSeat {
                conn_id,
                account_id: account.id,
                nickname: account.nickname.clone(),
                deck,
                tx: tx.clone(),
                ip_hash,
                subnet_hash,
            });
            if let Err(err) = self.launch_match_with_meta(
                state,
                MatchMode::Ranked,
                chosen_theme,
                p1,
                p2,
                MatchModifiers::default(),
                MatchMetaContext::Ranked,
            ) {
                let _ = send_ws(&opp.tx, ServerMessage::error("match_init_failed", err.clone()));
                let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
            }
        }
    }

    /// Handles `start_league_match { deck_id, boss_id, difficulty }`.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_league_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        boss_id: &str,
        difficulty: LeagueDifficulty,
        tx: &WsOutTx,
    ) {
        let Some(boss) = find_boss(boss_id) else {
            let _ = send_ws(
                tx,
                ServerMessage::error("boss_not_found", "Unknown Pokemon League boss."),
            );
            return;
        };

        let unlocked = is_boss_unlocked(&state.db, account.id, boss.id, difficulty)
            .await
            .unwrap_or(false);
        if !unlocked {
            let _ = send_ws(
                tx,
                ServerMessage::error(
                    "boss_locked",
                    "This Pokemon League challenger is still locked.",
                ),
            );
            return;
        }

        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = send_ws(tx, deck_err_to_ws(err));
                return;
            }
        };

        let meta_context = MatchMetaContext::League {
            boss_id: boss.id.to_string(),
            difficulty,
            player_class_slug: deck.hero_class_slug.clone(),
            deck_name: deck.name.clone(),
            deck_cards: deck.cards.clone(),
        };
        let boss_deck = build_boss_deck(boss, difficulty);
        let modifiers = boss_match_modifiers(boss, difficulty);
        let boss_label = if difficulty == LeagueDifficulty::Elite {
            format!("Elite {}", boss.trainer_name)
        } else {
            boss.trainer_name.to_string()
        };

        let (ip_hash, subnet_hash) = self.conn_network_hashes(conn_id);
        let p1 = MatchSeat::Human(HumanSeat {
            conn_id,
            account_id: account.id,
            nickname: account.nickname.clone(),
            deck,
            tx: tx.clone(),
            ip_hash,
            subnet_hash,
        });
        let p2 = MatchSeat::Ai {
            nickname: boss_label,
            hero_class: boss.hero_class,
            deck: boss_deck,
        };

        if let Err(err) = self.launch_match_with_meta(
            state,
            MatchMode::League,
            boss.board_theme.to_string(),
            p1,
            p2,
            modifiers,
            meta_context,
        ) {
            let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
        }
    }

    /// Handles `start_tower_match { run_id }` using the active Battle Tower run's deck & relics.
    pub async fn start_tower_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        run_id: i64,
        tx: &WsOutTx,
    ) {
        let loaded = match load_run_for_match(&state.db, account.id, run_id).await {
            Ok(Ok(pair)) => pair,
            Ok(Err(_)) => {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "tower_run_unavailable",
                        "Battle Tower run is not ready for battle (finish your draft or start a new run).",
                    ),
                );
                return;
            }
            Err(_) => {
                let _ = send_ws(
                    tx,
                    ServerMessage::error("internal_error", "Could not load Battle Tower run."),
                );
                return;
            }
        };

        let (run, seed) = loaded;
        let Some(hero_class) = parse_hero_class(&run.hero_class) else {
            let _ = send_ws(
                tx,
                ServerMessage::error("InvalidHeroClass", "Invalid Tower hero class."),
            );
            return;
        };

        let shiny_set: HashSet<usize> = run.shiny_indices.iter().copied().collect();
        let player_deck = ValidatedDeck {
            id: -run.id,
            account_id: account.id,
            name: format!("Battle Tower F{}", run.floor),
            hero_class,
            hero_class_slug: run.hero_class.clone(),
            cards: run
                .deck
                .iter()
                .enumerate()
                .map(|(idx, cid)| {
                    if shiny_set.contains(&idx) {
                        DeckEntry::golden(cid.clone())
                    } else {
                        DeckEntry::normal(cid.clone())
                    }
                })
                .collect(),
        };

        let mut encounter = build_tower_floor_encounter(seed, run.floor);
        let mut p1_passives = relics_to_passives(&run.relics);
        p1_passives.extend(
            run.active_starter_passives
                .iter()
                .map(|passive| passive.effect.clone()),
        );
        if !shiny_set.is_empty() {
            p1_passives.push(PassiveEffect::GoldenCardStatBonus {
                attack: 1,
                health: 1,
            });
        }
        let ball_card_id = if run.luck_score >= 4 || run.floor >= 5 {
            TOWER_ULTRA_BALL_ID
        } else {
            TOWER_POKE_BALL_ID
        };
        p1_passives.push(PassiveEffect::StartingCatchBall {
            ball_card_id: ball_card_id.to_string(),
        });
        if let Some(wild_passive) =
            roll_tower_wild_encounter(seed, run.floor, hero_class, run.luck_score)
        {
            encounter.ai_passives.push(wild_passive);
        }
        let modifiers = MatchModifiers {
            p1: p1_passives,
            p2: encounter.ai_passives,
        };

        let (ip_hash, subnet_hash) = self.conn_network_hashes(conn_id);
        let p1 = MatchSeat::Human(HumanSeat {
            conn_id,
            account_id: account.id,
            nickname: account.nickname.clone(),
            deck: player_deck,
            tx: tx.clone(),
            ip_hash,
            subnet_hash,
        });
        let p2 = MatchSeat::Ai {
            nickname: encounter.opponent_name,
            hero_class: encounter.hero_class,
            deck: encounter.deck,
        };

        if let Err(err) = self.launch_match_with_meta(
            state,
            MatchMode::Tower,
            encounter.board_theme,
            p1,
            p2,
            modifiers,
            MatchMetaContext::Tower {
                run_id: run.id,
                floor: run.floor,
            },
        ) {
            let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
        }
    }

    /// Handles `start_arena_ai_match { run_id }` using a completed 30-card Draft Arena deck.
    pub async fn start_arena_ai_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        run_id: i64,
        tx: &WsOutTx,
    ) {
        let run = match load_arena_run_for_match(&state.db, account.id, run_id).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "arena_run_unavailable",
                        "Draft Arena run is not ready for battle.",
                    ),
                );
                return;
            }
            Err(_) => {
                let _ = send_ws(
                    tx,
                    ServerMessage::error("internal_error", "Could not load Draft Arena run."),
                );
                return;
            }
        };
        let Some(hero_class) = parse_hero_class(&run.hero_class) else {
            let _ = send_ws(
                tx,
                ServerMessage::error("InvalidHeroClass", "Invalid Arena hero class."),
            );
            return;
        };

        let player_deck = ValidatedDeck {
            id: -100_000 - run.id,
            account_id: account.id,
            name: format!("Draft Arena ({}W-{}L)", run.wins, run.losses),
            hero_class,
            hero_class_slug: run.hero_class.clone(),
            cards: run
                .deck
                .iter()
                .map(|cid| DeckEntry::normal(cid.clone()))
                .collect(),
        };

        let opp_idx = ((run.id as usize).wrapping_add(run.wins as usize * 3 + run.losses as usize)) % 9;
        let ai_class = HeroClass::ALL[opp_idx];
        let ai_deck = build_legal_ai_deck(ai_class);

        let (ip_hash, subnet_hash) = self.conn_network_hashes(conn_id);
        let p1 = MatchSeat::Human(HumanSeat {
            conn_id,
            account_id: account.id,
            nickname: account.nickname.clone(),
            deck: player_deck,
            tx: tx.clone(),
            ip_hash,
            subnet_hash,
        });
        let p2 = MatchSeat::Ai {
            nickname: format!("Arena Challenger ({ai_class:?})"),
            hero_class: ai_class,
            deck: ai_deck,
        };

        if let Err(err) = self.launch_match_with_meta(
            state,
            MatchMode::Arena,
            random_board_theme(),
            p1,
            p2,
            MatchModifiers::default(),
            MatchMetaContext::Arena {
                p1_run_id: run.id,
                p2_run_id: None,
            },
        ) {
            let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
        }
    }

    /// Handles `queue_arena_match { run_id }` pairing two drafted 30-card Arena decks online.
    pub async fn queue_arena_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        run_id: i64,
        tx: &WsOutTx,
    ) {
        let run = match load_arena_run_for_match(&state.db, account.id, run_id).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "arena_run_unavailable",
                        "Draft Arena run is not ready for battle.",
                    ),
                );
                return;
            }
            Err(_) => {
                let _ = send_ws(
                    tx,
                    ServerMessage::error("internal_error", "Could not load Draft Arena run."),
                );
                return;
            }
        };
        let Some(hero_class) = parse_hero_class(&run.hero_class) else {
            let _ = send_ws(
                tx,
                ServerMessage::error("InvalidHeroClass", "Invalid Arena hero class."),
            );
            return;
        };

        let deck = ValidatedDeck {
            id: -100_000 - run.id,
            account_id: account.id,
            name: format!("Draft Arena ({}W-{}L)", run.wins, run.losses),
            hero_class,
            hero_class_slug: run.hero_class.clone(),
            cards: run
                .deck
                .iter()
                .map(|cid| DeckEntry::normal(cid.clone()))
                .collect(),
        };

        let (ip_hash, subnet_hash) = self.conn_network_hashes(conn_id);
        let trust_state = get_account_trust_state(&state.db, account.id).await;
        let is_shadow = is_shadow_or_worse(&trust_state);
        let block_same_ip = state.config.anticheat.block_same_ip_ranked;

        let paired_opponent = {
            let mut inner = self.lock_inner();
            inner.arena_match_queue.retain(|q| !q.tx.is_closed());
            if inner
                .arena_match_queue
                .iter()
                .any(|q| q.account_id == account.id)
            {
                let _ = send_ws(
                    tx,
                    ServerMessage::error(
                        "already_queued",
                        "You are already in the Draft Arena queue.",
                    ),
                );
                return;
            }
            inner.quick_match_queue.retain(|q| q.account_id != account.id);
            inner.ranked_match_queue.retain(|q| q.account_id != account.id);
            inner.rooms.retain(|_, r| r.host_account_id != account.id);

            let match_idx = inner.arena_match_queue.iter().position(|q| {
                q.is_shadow == is_shadow
                    && (!block_same_ip
                        || ((ip_hash.is_empty() || q.ip_hash != ip_hash)
                            && (subnet_hash.is_empty() || q.subnet_hash != subnet_hash)))
            });
            if let Some(idx) = match_idx {
                inner.arena_match_queue.remove(idx)
            } else {
                inner.arena_match_queue.push_back(QueuedPlayer {
                    conn_id,
                    account_id: account.id,
                    nickname: account.nickname.clone(),
                    deck: deck.clone(),
                    tx: tx.clone(),
                    ip_hash: ip_hash.clone(),
                    subnet_hash: subnet_hash.clone(),
                    is_shadow,
                    ranked_rp: account.ranked_rp,
                    queued_at: Instant::now(),
                    arena_run_id: Some(run.id),
                });
                let position = inner.arena_match_queue.len();
                let _ = send_ws(tx, ServerMessage::QueueJoined { position });
                None
            }
        };

        if let Some(opp) = paired_opponent {
            let p1 = MatchSeat::Human(HumanSeat {
                conn_id: opp.conn_id,
                account_id: opp.account_id,
                nickname: opp.nickname,
                deck: opp.deck,
                tx: opp.tx.clone(),
                ip_hash: opp.ip_hash,
                subnet_hash: opp.subnet_hash,
            });
            let p2 = MatchSeat::Human(HumanSeat {
                conn_id,
                account_id: account.id,
                nickname: account.nickname.clone(),
                deck,
                tx: tx.clone(),
                ip_hash,
                subnet_hash,
            });
            if let Err(err) = self.launch_match_with_meta(
                state,
                MatchMode::Arena,
                random_board_theme(),
                p1,
                p2,
                MatchModifiers::default(),
                MatchMetaContext::Arena {
                    p1_run_id: opp.arena_run_id.unwrap_or(0),
                    p2_run_id: Some(run.id),
                },
            ) {
                let _ = send_ws(&opp.tx, ServerMessage::error("match_init_failed", err.clone()));
                let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
            }
        }
    }

    /// Handles `start_ai_match { deck_id, ai_class }`.
    pub async fn start_ai_match(
        &self,
        state: &AppState,
        conn_id: u64,
        account: &AccountSummary,
        deck_id: i64,
        ai_class_raw: Option<String>,
        tx: &WsOutTx,
    ) {
        let deck = match load_and_validate_deck(&state.db, account.id, deck_id).await {
            Ok(d) => d,
            Err(err) => {
                let _ = send_ws(tx, deck_err_to_ws(err));
                return;
            }
        };

        let ai_class = match ai_class_raw {
            Some(raw) if !raw.trim().is_empty() => match parse_hero_class(&raw) {
                Some(hc) => hc,
                None => {
                    let _ = send_ws(
                        tx,
                        ServerMessage::error(
                            "InvalidHeroClass",
                            "AI hero class must be one of the 9 playable Pokemon classes.",
                        ),
                    );
                    return;
                }
            },
            _ => default_ai_opponent_class(deck.hero_class),
        };

        let ai_deck = build_legal_ai_deck(ai_class);
        let theme = random_board_theme();

        let (ip_hash, subnet_hash) = self.conn_network_hashes(conn_id);
        let p1 = MatchSeat::Human(HumanSeat {
            conn_id,
            account_id: account.id,
            nickname: account.nickname.clone(),
            deck,
            tx: tx.clone(),
            ip_hash,
            subnet_hash,
        });
        let p2 = MatchSeat::Ai {
            nickname: format!("Pokestone AI ({ai_class:?})"),
            hero_class: ai_class,
            deck: ai_deck,
        };

        if let Err(err) = self.launch_match(state, MatchMode::Ai, theme, p1, p2) {
            let _ = send_ws(tx, ServerMessage::error("match_init_failed", err));
        }
    }

    /// Routes an incoming `game_action { match_id, action, state_nonce, client_meta }` to its active match actor.
    pub fn forward_game_action(
        &self,
        account_id: i64,
        match_id: &str,
        action: GameAction,
        state_nonce: Option<u64>,
        client_meta: Option<ActionClientMeta>,
        tx: &WsOutTx,
    ) {
        let target_tx = {
            let inner = self.lock_inner();
            inner.active_matches.get(match_id).cloned()
        };

        let Some(match_tx) = target_tx else {
            let _ = send_ws(
                tx,
                ServerMessage::error(
                    "match_not_found",
                    format!("Active match '{match_id}' not found."),
                ),
            );
            return;
        };

        if match_tx
            .try_send(MatchCommand::GameAction {
                account_id,
                action,
                state_nonce,
                client_meta,
            })
            .is_err()
        {
            let _ = send_ws(
                tx,
                ServerMessage::error("match_ended", "Match has already ended."),
            );
        }
    }

    pub fn forward_partner_emote(
        &self,
        account_id: i64,
        match_id: &str,
        emote: PartnerEmoteKind,
        tx: &WsOutTx,
    ) {
        let target_tx = {
            let inner = self.lock_inner();
            inner.active_matches.get(match_id).cloned()
        };

        let Some(match_tx) = target_tx else {
            return;
        };

        if match_tx
            .try_send(MatchCommand::PartnerEmote { account_id, emote })
            .is_err()
        {
            let _ = send_ws(
                tx,
                ServerMessage::error("match_ended", "Match has already ended."),
            );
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
        self.launch_match_with_meta(
            state,
            mode,
            board_theme,
            p1,
            p2,
            MatchModifiers::default(),
            MatchMetaContext::Standard,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn launch_match_with_meta(
        &self,
        state: &AppState,
        mode: MatchMode,
        board_theme: String,
        p1: MatchSeat,
        p2: MatchSeat,
        modifiers: MatchModifiers,
        meta_context: MatchMetaContext,
    ) -> Result<String, String> {
        let match_id = generate_match_id();
        let seed = OsRng.next_u64();
        let board_theme = if board_theme.trim().is_empty() || board_theme == "random" {
            random_board_theme()
        } else {
            board_theme
        };

        let p1_acct = p1.human().map(|h| h.account_id);
        let p2_acct = p2.human().map(|h| h.account_id);

        let cmd_tx = spawn_match_actor(
            match_id.clone(),
            mode,
            seed,
            board_theme,
            p1,
            p2,
            modifiers,
            meta_context,
            state.config.match_config,
            state.config.anticheat.clone(),
            state.db.clone(),
            self.clone(),
            state.replay_tx.clone(),
        )?;

        let mut inner = self.lock_inner();
        inner.active_matches.insert(match_id.clone(), cmd_tx);
        for account_id in [p1_acct, p2_acct].into_iter().flatten() {
            // One seat per account: other waiting spots close, and an earlier match is given up.
            inner.rooms.retain(|_, r| r.host_account_id != account_id);
            inner.quick_match_queue.retain(|q| q.account_id != account_id);
            inner.ranked_match_queue.retain(|q| q.account_id != account_id);
            inner.arena_match_queue.retain(|q| q.account_id != account_id);
            let previous = inner.account_matches.insert(account_id, match_id.clone());
            if let Some(actor) = previous.and_then(|mid| inner.active_matches.get(&mid).cloned()) {
                let _ = actor.try_send(MatchCommand::Abandoned { account_id });
            }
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

fn random_board_theme() -> String {
    let idx = OsRng.gen_range(0..HeroClass::ALL.len());
    hero_class_meta(HeroClass::ALL[idx]).board_theme_id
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

    let class_cards = db.class_cards(hero_class);
    let mut legendaries: Vec<_> = class_cards
        .iter()
        .copied()
        .filter(|c| c.def.rarity == Rarity::Legendary)
        .collect();
    legendaries.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    let mut class_minions: Vec<_> = class_cards
        .iter()
        .copied()
        .filter(|c| c.def.rarity != Rarity::Legendary && c.def.kind == CardKind::Minion)
        .collect();
    class_minions.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    let mut class_non_minions: Vec<_> = class_cards
        .iter()
        .copied()
        .filter(|c| c.def.rarity != Rarity::Legendary && c.def.kind != CardKind::Minion)
        .collect();
    class_non_minions.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    // 1. Always include each class Legendary (1 copy each).
    for entry in &legendaries {
        if deck.len() < DECK_SIZE {
            deck.push((entry.def.id.clone(), CardFinish::Normal));
        }
    }

    // 2. Include class minions (up to 16 total minions in the class core).
    let mut minion_count = deck
        .iter()
        .filter(|(id, _)| db.get(id).is_some_and(|e| e.def.kind == CardKind::Minion))
        .count();
    for entry in &class_minions {
        for _ in 0..entry.def.rarity.max_copies_in_deck() {
            if minion_count >= 16 || deck.len() >= 26 {
                break;
            }
            deck.push((entry.def.id.clone(), CardFinish::Normal));
            minion_count += 1;
        }
    }

    // 3. Include 1 copy of every class spell/secret/weapon (ensuring high-cost Epics & secrets appear),
    //    then fill 2nd copies up to 26 total class cards.
    for pass in 0..2 {
        for entry in &class_non_minions {
            if deck.len() >= 26 {
                break;
            }
            let already = deck.iter().filter(|(id, _)| id == &entry.def.id).count();
            if already <= pass && already < entry.def.rarity.max_copies_in_deck() {
                deck.push((entry.def.id.clone(), CardFinish::Normal));
            }
        }
    }

    // 4. Fill remaining slots (at least 4) with balanced low/mid Neutral minions.
    let mut neutral_cards: Vec<_> = db
        .neutral_cards()
        .into_iter()
        .filter(|c| c.def.kind == CardKind::Minion && c.def.rarity != Rarity::Legendary)
        .collect();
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
