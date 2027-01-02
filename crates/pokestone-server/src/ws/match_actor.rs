//! Per-match authoritative `tokio` actor driving `pokestone_core::GameEngine`,
//! strict hidden-info redaction, AI opponent decisions, turn rope warnings,
//! auto-end-turn, 2-AFK auto-concede, 60s disconnect grace window + reconnect snapshot recovery,
//! and atomic idempotent match reward settlement.

use std::time::Duration;

use pokestone_core::ai::{choose_action, choose_mulligan};
use pokestone_core::{
    hero_class_meta, CardDatabase, CardFinish, DeckEntry, GameAction, GameEngine, GameEvent,
    GamePhase, HeroClass, MatchModifiers, PlayerId,
};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::anticheat::{
    evaluate_ranked_integrity, record_post_match_anticheat, ActionCheckResult, AntiCheatConfig,
    MatchPostGameRecord, MatchTelemetryTracker, ReplayAnalysisJob,
};
use crate::arena::settle_arena_battle_with_cap;
use crate::db::Db;
use crate::decks::ValidatedDeck;
use crate::economy::{settle_match_rewards_idempotent_with_context, MatchMode};
use crate::quests::{snapshot_completed_achievement_ids, sync_post_match_milestones};
use crate::gacha::hero_class_to_starter_slug;
use crate::league::{settle_league_match, LeagueDifficulty};
use crate::ranked::settle_ranked_match_with_verdict;
use crate::tower::settle_tower_battle_with_catches;
use crate::ws::lobby::Lobby;
use crate::ws::protocol::{
    ActionClientMeta, MatchEndReason, MatchEndReward, MatchMetaOutcome, PartnerEmoteKind,
    PartnerInfo, ServerMessage,
};
use crate::ws::redaction::{redact_events_for, redact_state_for, valid_actions_for};
use crate::ws::{send_ws, WsOutTx};

/// Optional progression metadata attached to a match actor for League, Battle Tower, Ranked, or Arena.
#[derive(Debug, Clone, Default)]
pub enum MatchMetaContext {
    #[default]
    Standard,
    League {
        boss_id: String,
        difficulty: LeagueDifficulty,
        player_class_slug: String,
        deck_name: String,
        deck_cards: Vec<DeckEntry>,
    },
    Tower {
        run_id: i64,
        floor: i64,
    },
    Ranked,
    Arena {
        p1_run_id: i64,
        p2_run_id: Option<i64>,
    },
}

/// Configurable match timing, AFK, and disconnect grace parameters.
///
/// Production defaults: 75s turn timer, 15s rope warning, 2 consecutive AFK turns -> auto-concede,
/// 60s disconnect grace window before forfeit.
/// Tests can supply accelerated durations (e.g. 200ms turn / 80ms rope / 250ms grace).
#[derive(Debug, Clone, Copy)]
pub struct MatchConfig {
    pub turn_duration: Duration,
    pub rope_warning_before_end: Duration,
    pub max_consecutive_afk_turns: u8,
    pub ai_step_delay: Duration,
    pub auth_handshake_timeout: Duration,
    pub reconnect_grace: Duration,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            turn_duration: Duration::from_secs(75),
            rope_warning_before_end: Duration::from_secs(15),
            max_consecutive_afk_turns: 2,
            ai_step_delay: Duration::from_millis(10),
            auth_handshake_timeout: Duration::from_secs(10),
            reconnect_grace: Duration::from_secs(60),
        }
    }
}

/// Commands routed from WebSocket connections to a running match actor.
#[derive(Debug)]
pub enum MatchCommand {
    GameAction {
        account_id: i64,
        action: GameAction,
        state_nonce: Option<u64>,
        client_meta: Option<ActionClientMeta>,
    },
    PartnerEmote {
        account_id: i64,
        emote: PartnerEmoteKind,
    },
    PlayerDisconnected {
        account_id: i64,
        conn_id: u64,
    },
    PlayerReconnected {
        account_id: i64,
        conn_id: u64,
        tx: WsOutTx,
    },
    /// The account started another match, so this one is conceded without further messages to it.
    Abandoned {
        account_id: i64,
    },
}

/// Human participant bound to a match slot (`P1` or `P2`).
#[derive(Debug, Clone)]
pub struct HumanSeat {
    pub conn_id: u64,
    pub account_id: i64,
    pub nickname: String,
    pub deck: ValidatedDeck,
    pub tx: WsOutTx,
    pub ip_hash: String,
    pub subnet_hash: String,
}

/// Match seat: either a connected human or the built-in `pokestone_core::ai`.
#[derive(Debug, Clone)]
pub enum MatchSeat {
    Human(HumanSeat),
    Ai {
        nickname: String,
        hero_class: HeroClass,
        deck: Vec<(String, CardFinish)>,
    },
}

impl MatchSeat {
    pub fn hero_class(&self) -> HeroClass {
        match self {
            Self::Human(h) => h.deck.hero_class,
            Self::Ai { hero_class, .. } => *hero_class,
        }
    }

    pub fn nickname(&self) -> &str {
        match self {
            Self::Human(h) => &h.nickname,
            Self::Ai { nickname, .. } => nickname,
        }
    }

    pub fn deck_tuples(&self) -> Vec<(String, CardFinish)> {
        match self {
            Self::Human(h) => h
                .deck
                .cards
                .iter()
                .map(|e| (e.card_id.clone(), e.finish))
                .collect(),
            Self::Ai { deck, .. } => deck.clone(),
        }
    }

    pub fn is_ai(&self) -> bool {
        matches!(self, Self::Ai { .. })
    }

    pub fn human(&self) -> Option<&HumanSeat> {
        match self {
            Self::Human(h) => Some(h),
            Self::Ai { .. } => None,
        }
    }

    pub fn human_mut(&mut self) -> Option<&mut HumanSeat> {
        match self {
            Self::Human(h) => Some(h),
            Self::Ai { .. } => None,
        }
    }
}

/// Extracts the `PlayerId` claimed by a `GameAction`.
fn action_player(action: &GameAction) -> PlayerId {
    match action {
        GameAction::Mulligan { player, .. }
        | GameAction::PlayCard { player, .. }
        | GameAction::Evolve { player, .. }
        | GameAction::Attack { player, .. }
        | GameAction::UseHeroPower { player, .. }
        | GameAction::ActivateTypeGuard { player, .. }
        | GameAction::ChooseDiscover { player, .. }
        | GameAction::EndTurn { player }
        | GameAction::Concede { player } => *player,
    }
}

/// Spawns a dedicated `tokio` match actor task and returns its bounded command channel.
#[allow(clippy::too_many_arguments)]
pub fn spawn_match_actor(
    match_id: String,
    mode: MatchMode,
    seed: u64,
    board_theme: String,
    p1: MatchSeat,
    p2: MatchSeat,
    modifiers: MatchModifiers,
    meta_context: MatchMetaContext,
    config: MatchConfig,
    anticheat: AntiCheatConfig,
    db: Db,
    lobby: Lobby,
    replay_tx: Option<mpsc::Sender<ReplayAnalysisJob>>,
) -> Result<mpsc::Sender<MatchCommand>, String> {
    let all_defs: Vec<_> = CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|entry| entry.def.clone())
        .collect();

    let p1_deck = p1.deck_tuples();
    let p2_deck = p2.deck_tuples();
    let engine = GameEngine::new_match_with_modifiers(
        seed,
        p1.hero_class(),
        p2.hero_class(),
        p1_deck.clone(),
        p2_deck.clone(),
        all_defs,
        modifiers.clone(),
    )
    .map_err(|err| format!("failed to initialize match engine: {err}"))?;

    let (cmd_tx, cmd_rx) = mpsc::channel(256);

    tokio::spawn(run_match_actor(
        match_id,
        mode,
        seed,
        board_theme,
        [p1, p2],
        [p1_deck, p2_deck],
        modifiers,
        engine,
        meta_context,
        config,
        anticheat,
        db,
        cmd_rx,
        lobby,
        replay_tx,
    ));

    Ok(cmd_tx)
}

async fn resolve_seat_card_back(
    db: &Db,
    seat: &MatchSeat,
    meta_context: &MatchMetaContext,
) -> String {
    match seat {
        MatchSeat::Human(h) => {
            let account_id = h.account_id;
            db.call(move |conn| {
                use crate::db::DbQuery;
                let back: Result<String, _> = conn.query_row(
                    "SELECT equipped_card_back FROM accounts WHERE id = ?1;",
                    crate::db_params![account_id],
                    |r| r.get(0),
                );
                Ok(back.unwrap_or_else(|_| "classic".to_string()))
            })
            .await
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "classic".to_string())
        }
        MatchSeat::Ai { .. } => match meta_context {
            MatchMetaContext::Tower { .. } => "tower_prism".to_string(),
            MatchMetaContext::League {
                boss_id,
                difficulty,
                ..
            } => {
                if *difficulty == LeagueDifficulty::Elite
                    || boss_id == "champion_red"
                    || boss_id.starts_with("e4_")
                {
                    "indigo_gold".to_string()
                } else {
                    "classic".to_string()
                }
            }
            _ => "classic".to_string(),
        },
    }
}

const PARTNER_EMOTE_COOLDOWN: Duration = Duration::from_secs(3);

async fn resolve_seat_partner(
    db: &Db,
    seat: &MatchSeat,
    meta_context: &MatchMetaContext,
) -> PartnerInfo {
    match seat {
        MatchSeat::Human(h) => {
            let account_id = h.account_id;
            let fallback_dex = hero_class_meta(h.deck.hero_class).dex_id;
            db.call(move |conn| {
                use crate::db::DbQuery;
                let row: Result<(String, i64, i64), _> = conn.query_row(
                    "SELECT starter_class, equipped_partner_dex_id, equipped_partner_shiny
                     FROM accounts WHERE id = ?1;",
                    crate::db_params![account_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                );
                Ok(row.ok())
            })
            .await
            .ok()
            .flatten()
            .map(|(starter_class, stored_dex, stored_shiny)| PartnerInfo {
                dex_id: crate::cosmetics::resolve_partner_dex(stored_dex, &starter_class),
                shiny: stored_shiny != 0,
            })
            .unwrap_or(PartnerInfo {
                dex_id: fallback_dex,
                shiny: false,
            })
        }
        MatchSeat::Ai { hero_class, .. } => {
            let dex_id = hero_class_meta(*hero_class).dex_id;
            let shiny = match meta_context {
                MatchMetaContext::Tower { floor, .. } => *floor >= 5,
                MatchMetaContext::League {
                    boss_id,
                    difficulty,
                    ..
                } => {
                    *difficulty == LeagueDifficulty::Elite
                        || boss_id == "champion_red"
                        || boss_id.starts_with("e4_")
                }
                _ => false,
            };
            PartnerInfo { dex_id, shiny }
        }
    }
}

struct MatchCleanupGuard {
    lobby: Lobby,
    match_id: String,
}

impl Drop for MatchCleanupGuard {
    fn drop(&mut self) {
        self.lobby.remove_match(&self.match_id);
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_match_actor(
    match_id: String,
    mode: MatchMode,
    seed: u64,
    board_theme: String,
    mut seats: [MatchSeat; 2],
    initial_decks: [Vec<(String, CardFinish)>; 2],
    modifiers: MatchModifiers,
    mut engine: GameEngine,
    meta_context: MatchMetaContext,
    config: MatchConfig,
    anticheat: AntiCheatConfig,
    db: Db,
    mut cmd_rx: mpsc::Receiver<MatchCommand>,
    lobby: Lobby,
    replay_tx: Option<mpsc::Sender<ReplayAnalysisJob>>,
) {
    let _cleanup_guard = MatchCleanupGuard {
        lobby: lobby.clone(),
        match_id: match_id.clone(),
    };
    let started_at = Instant::now();
    let mut telemetry = MatchTelemetryTracker::new(anticheat.clone());
    let seat_card_backs = [
        resolve_seat_card_back(&db, &seats[0], &meta_context).await,
        resolve_seat_card_back(&db, &seats[1], &meta_context).await,
    ];
    let seat_partners = [
        resolve_seat_partner(&db, &seats[0], &meta_context).await,
        resolve_seat_partner(&db, &seats[1], &meta_context).await,
    ];
    let mut last_emote_at: [Option<Instant>; 2] = [None, None];

    // Drain initial GameStarted / opening CardDrawn events before sending MatchStarted snapshot.
    let _initial_events = engine.state.event_queue.drain_all();

    // Send initial strictly redacted MatchStarted snapshot to each human participant.
    let initial_valid = [
        valid_actions_for(&engine, PlayerId::P1),
        valid_actions_for(&engine, PlayerId::P2),
    ];
    telemetry.set_initial_prompts([initial_valid[0].len(), initial_valid[1].len()]);
    let start_nonce = telemetry.current_nonce();
    for pid in [PlayerId::P1, PlayerId::P2] {
        if let Some(human) = seats[pid.index()].human() {
            let opp = &seats[pid.opponent().index()];
            let _ = send_ws(
                &human.tx,
                ServerMessage::MatchStarted {
                    match_id: match_id.clone(),
                    mode,
                    your_player_id: pid,
                    board_theme: board_theme.clone(),
                    opponent_nickname: opp.nickname().to_string(),
                    opponent_class: hero_class_to_starter_slug(opp.hero_class()).to_string(),
                    your_card_back: seat_card_backs[pid.index()].clone(),
                    opponent_card_back: seat_card_backs[pid.opponent().index()].clone(),
                    your_partner: seat_partners[pid.index()],
                    opponent_partner: seat_partners[pid.opponent().index()],
                    state_nonce: start_nonce,
                    state: redact_state_for(&engine.state, pid),
                    valid_actions: initial_valid[pid.index()].clone(),
                },
            );
        }
    }

    // If either seat is AI, submit its mulligan immediately so the human never waits on AI mulligan.
    for pid in [PlayerId::P1, PlayerId::P2] {
        if seats[pid.index()].is_ai()
            && engine.state.phase == GamePhase::Mulligan
            && !engine.state.player(pid).mulligan_done
        {
            let mulligan_action = choose_mulligan(&engine, pid);
            if engine.apply_action(mulligan_action.clone()).is_ok() {
                telemetry.record_applied_action(
                    pid,
                    engine.state.turn_number,
                    &mulligan_action,
                    true,
                    None,
                );
                let events = engine.state.event_queue.drain_all();
                broadcast_update(&match_id, &seats, &engine, &events, &mut telemetry);
            }
        }
    }

    let mut consecutive_afk_turns = [0_u8; 2];
    let mut acted_this_turn = false;

    // If the game already entered Main phase and it's an AI's turn, drive AI immediately.
    if drive_ai_if_needed(
        &db,
        &lobby,
        &match_id,
        mode,
        seed,
        &board_theme,
        &seats,
        &initial_decks,
        &modifiers,
        &mut engine,
        &meta_context,
        config,
        &anticheat,
        &mut telemetry,
        replay_tx.as_ref(),
        started_at,
    )
    .await
    {
        lobby.remove_match(&match_id);
        return;
    }

    // Turn timer state (armed only during Main phase when the active player is human).
    let mut timer_active = is_human_main_turn(&engine, &seats);
    let mut rope_emitted = false;
    let rope_delay = config
        .turn_duration
        .saturating_sub(config.rope_warning_before_end);

    let now = Instant::now();
    let rope_sleep = tokio::time::sleep_until(now + rope_delay);
    let turn_sleep = tokio::time::sleep_until(now + config.turn_duration);
    let mulligan_sleep = tokio::time::sleep_until(now + config.turn_duration);
    tokio::pin!(rope_sleep);
    tokio::pin!(turn_sleep);
    tokio::pin!(mulligan_sleep);

    // Per-seat disconnect grace window timers (60s default, configurable in tests).
    let mut disconnected = [false; 2];
    let p1_grace_sleep = tokio::time::sleep_until(now + config.reconnect_grace);
    let p2_grace_sleep = tokio::time::sleep_until(now + config.reconnect_grace);
    tokio::pin!(p1_grace_sleep);
    tokio::pin!(p2_grace_sleep);

    let arm_timers = |rope_sleep: &mut std::pin::Pin<&mut tokio::time::Sleep>,
                      turn_sleep: &mut std::pin::Pin<&mut tokio::time::Sleep>,
                      rope_emitted: &mut bool| {
        let start = Instant::now();
        rope_sleep.as_mut().reset(start + rope_delay);
        turn_sleep.as_mut().reset(start + config.turn_duration);
        *rope_emitted = false;
    };

    if timer_active {
        arm_timers(&mut rope_sleep, &mut turn_sleep, &mut rope_emitted);
    }

    loop {
        tokio::select! {
            maybe_cmd = cmd_rx.recv() => {
                let Some(cmd) = maybe_cmd else {
                    break;
                };

                let cmd = match cmd {
                    MatchCommand::Abandoned { account_id } => {
                        let Some(player) = seat_for_account(&seats, account_id) else {
                            continue;
                        };
                        if let Some(human) = seats[player.index()].human_mut() {
                            human.tx = mpsc::channel(1).0;
                        }
                        MatchCommand::GameAction {
                            account_id,
                            action: GameAction::Concede { player },
                            state_nonce: None,
                            client_meta: None,
                        }
                    }
                    other => other,
                };

                match cmd {
                    MatchCommand::Abandoned { .. } => unreachable!("turned into a concede above"),
                    MatchCommand::PartnerEmote { account_id, emote } => {
                        let Some(sender_pid) = seat_for_account(&seats, account_id) else {
                            continue;
                        };
                        let now = Instant::now();
                        if let Some(prev) = last_emote_at[sender_pid.index()] {
                            if now.saturating_duration_since(prev) < PARTNER_EMOTE_COOLDOWN {
                                continue;
                            }
                        }
                        last_emote_at[sender_pid.index()] = Some(now);

                        for seat in &seats {
                            if let Some(human) = seat.human() {
                                let _ = send_ws(
                                    &human.tx,
                                    ServerMessage::PartnerEmote {
                                        match_id: match_id.clone(),
                                        player: sender_pid,
                                        emote,
                                    },
                                );
                            }
                        }

                        // Friendly AI partner echo on social emotes (subject to same 3s cooldown).
                        let opp_pid = sender_pid.opponent();
                        if seats[opp_pid.index()].is_ai()
                            && matches!(
                                emote,
                                PartnerEmoteKind::Greet
                                    | PartnerEmoteKind::Gg
                                    | PartnerEmoteKind::Cheer
                            )
                        {
                            let can_reply = last_emote_at[opp_pid.index()]
                                .map(|prev| {
                                    now.saturating_duration_since(prev) >= PARTNER_EMOTE_COOLDOWN
                                })
                                .unwrap_or(true);
                            if can_reply {
                                last_emote_at[opp_pid.index()] = Some(now);
                                if let Some(human) = seats[sender_pid.index()].human() {
                                    let _ = send_ws(
                                        &human.tx,
                                        ServerMessage::PartnerEmote {
                                            match_id: match_id.clone(),
                                            player: opp_pid,
                                            emote,
                                        },
                                    );
                                }
                            }
                        }
                    }
                    MatchCommand::GameAction {
                        account_id,
                        action,
                        state_nonce,
                        client_meta,
                    } => {
                        let Some(sender_pid) = seat_for_account(&seats, account_id) else {
                            continue;
                        };
                        let Some(sender_human) = seats[sender_pid.index()].human() else {
                            continue;
                        };

                        // Enforce strict player identity: a client cannot submit actions for the opponent.
                        if action_player(&action) != sender_pid {
                            let _ = send_ws(
                                &sender_human.tx,
                                ServerMessage::error(
                                    "player_mismatch",
                                    "Action player does not match your assigned seat.",
                                ),
                            );
                            continue;
                        }

                        match telemetry.check_human_action(sender_pid, &action, state_nonce) {
                            ActionCheckResult::Allowed => {}
                            ActionCheckResult::StaleNonce { expected } => {
                                let _ = send_ws(
                                    &sender_human.tx,
                                    ServerMessage::error(
                                        "stale_state_nonce",
                                        format!(
                                            "Match state nonce out of sync (expected {expected}); resync required."
                                        ),
                                    ),
                                );
                                continue;
                            }
                            ActionCheckResult::ApmRateLimited => {
                                let _ = send_ws(
                                    &sender_human.tx,
                                    ServerMessage::error(
                                        "action_rate_limited",
                                        "Actions are being submitted too quickly.",
                                    ),
                                );
                                continue;
                            }
                        }

                        let was_phase = engine.state.phase;
                        let was_active = engine.state.active_player;
                        let was_turn_number = engine.state.turn_number;
                        let is_concede = matches!(action, GameAction::Concede { .. });

                        if let Err(err) = engine.apply_action(action.clone()) {
                            let _ = send_ws(
                                &sender_human.tx,
                                ServerMessage::error("illegal_action", err.to_string()),
                            );
                            continue;
                        }

                        telemetry.record_applied_action(
                            sender_pid,
                            was_turn_number,
                            &action,
                            false,
                            client_meta,
                        );

                        if was_phase == GamePhase::Main && was_active == sender_pid {
                            acted_this_turn = true;
                            consecutive_afk_turns[sender_pid.index()] = 0;
                        }

                        let events = engine.state.event_queue.drain_all();
                        broadcast_update(&match_id, &seats, &engine, &events, &mut telemetry);

                        if let GamePhase::GameOver { winner } = engine.state.phase {
                            let reason = if is_concede {
                                MatchEndReason::Concede
                            } else {
                                MatchEndReason::Normal
                            };
                            finish_match_and_settle(
                                &db,
                                &lobby,
                                &match_id,
                                mode,
                                seed,
                                &board_theme,
                                &seats,
                                &initial_decks,
                                &modifiers,
                                &engine,
                                &meta_context,
                                &anticheat,
                                &telemetry,
                                replay_tx.as_ref(),
                                winner,
                                reason,
                                engine.state.turn_number,
                                started_at,
                            )
                            .await;
                            break;
                        }

                        // If it's now an AI turn, let the AI play out its turn(s).
                        if drive_ai_if_needed(
                            &db,
                            &lobby,
                            &match_id,
                            mode,
                            seed,
                            &board_theme,
                            &seats,
                            &initial_decks,
                            &modifiers,
                            &mut engine,
                            &meta_context,
                            config,
                            &anticheat,
                            &mut telemetry,
                            replay_tx.as_ref(),
                            started_at,
                        )
                        .await
                        {
                            break;
                        }

                        let entered_main = was_phase != GamePhase::Main && engine.state.phase == GamePhase::Main;
                        let turn_changed = engine.state.active_player != was_active
                            || engine.state.turn_number != was_turn_number;

                        if entered_main || turn_changed {
                            acted_this_turn = false;
                            timer_active = is_human_main_turn(&engine, &seats);
                            if timer_active {
                                arm_timers(&mut rope_sleep, &mut turn_sleep, &mut rope_emitted);
                            }
                        }
                    }

                    MatchCommand::PlayerDisconnected { account_id, conn_id } => {
                        let Some(pid) = seat_for_account(&seats, account_id) else {
                            continue;
                        };
                        let Some(human) = seats[pid.index()].human() else {
                            continue;
                        };
                        // Ignore stale disconnect notifications if the player already reconnected on a newer socket.
                        if human.conn_id != conn_id {
                            continue;
                        }

                        if !disconnected[pid.index()] {
                            disconnected[pid.index()] = true;
                            let deadline = Instant::now() + config.reconnect_grace;
                            match pid {
                                PlayerId::P1 => p1_grace_sleep.as_mut().reset(deadline),
                                PlayerId::P2 => p2_grace_sleep.as_mut().reset(deadline),
                            }

                            if let Some(opp_human) = seats[pid.opponent().index()].human() {
                                let _ = send_ws(
                                    &opp_human.tx,
                                    ServerMessage::OpponentDisconnected {
                                        match_id: match_id.clone(),
                                        player: pid,
                                        grace_seconds: config.reconnect_grace.as_secs(),
                                        grace_ms: config.reconnect_grace.as_millis() as u64,
                                    },
                                );
                            }
                        }
                    }

                    MatchCommand::PlayerReconnected { account_id, conn_id, tx } => {
                        let Some(pid) = seat_for_account(&seats, account_id) else {
                            let _ = send_ws(
                                &tx,
                                ServerMessage::error(
                                    "match_not_found",
                                    "You are not a participant in this match.",
                                ),
                            );
                            continue;
                        };

                        let was_disconnected = disconnected[pid.index()];
                        disconnected[pid.index()] = false;

                        if let Some(human) = seats[pid.index()].human_mut() {
                            human.conn_id = conn_id;
                            human.tx = tx;
                        }

                        if was_disconnected {
                            if let Some(opp_human) = seats[pid.opponent().index()].human() {
                                let _ = send_ws(
                                    &opp_human.tx,
                                    ServerMessage::OpponentReconnected {
                                        match_id: match_id.clone(),
                                        player: pid,
                                    },
                                );
                            }
                        }

                        let now = Instant::now();
                        let turn_remaining_ms = if timer_active {
                            turn_sleep
                                .deadline()
                                .saturating_duration_since(now)
                                .as_millis() as u64
                        } else if engine.state.phase == GamePhase::Mulligan {
                            mulligan_sleep
                                .deadline()
                                .saturating_duration_since(now)
                                .as_millis() as u64
                        } else {
                            0
                        };
                        let rope_remaining_ms = if timer_active {
                            Some(
                                rope_sleep
                                    .deadline()
                                    .saturating_duration_since(now)
                                    .as_millis() as u64,
                            )
                        } else {
                            None
                        };

                        let opp = &seats[pid.opponent().index()];
                        let opp_nickname = opp.nickname().to_string();
                        let opp_class = hero_class_to_starter_slug(opp.hero_class()).to_string();

                        if let Some(human) = seats[pid.index()].human() {
                            let _ = send_ws(
                                &human.tx,
                                ServerMessage::MatchReconnected {
                                    match_id: match_id.clone(),
                                    mode,
                                    your_player_id: pid,
                                    seat: pid,
                                    board_theme: board_theme.clone(),
                                    opponent_nickname: opp_nickname,
                                    opponent_class: opp_class,
                                    your_card_back: seat_card_backs[pid.index()].clone(),
                                    opponent_card_back: seat_card_backs[pid.opponent().index()].clone(),
                                    your_partner: seat_partners[pid.index()],
                                    opponent_partner: seat_partners[pid.opponent().index()],
                                    state_nonce: telemetry.current_nonce(),
                                    state: redact_state_for(&engine.state, pid),
                                    valid_actions: valid_actions_for(&engine, pid),
                                    turn_remaining_ms,
                                    rope_remaining_ms,
                                },
                            );

                            let absent = pid.opponent();
                            if disconnected[absent.index()] {
                                let deadline = match absent {
                                    PlayerId::P1 => p1_grace_sleep.deadline(),
                                    PlayerId::P2 => p2_grace_sleep.deadline(),
                                };
                                let left = deadline.saturating_duration_since(now);
                                let _ = send_ws(
                                    &human.tx,
                                    ServerMessage::OpponentDisconnected {
                                        match_id: match_id.clone(),
                                        player: absent,
                                        grace_seconds: left.as_secs(),
                                        grace_ms: left.as_millis() as u64,
                                    },
                                );
                            }
                        }
                    }
                }
            }

            () = &mut p1_grace_sleep, if disconnected[0] => {
                let forfeited_pid = PlayerId::P1;
                let action = GameAction::Concede { player: forfeited_pid };
                if engine.apply_action(action.clone()).is_ok() {
                    telemetry.record_applied_action(forfeited_pid, engine.state.turn_number, &action, true, None);
                }
                let events = engine.state.event_queue.drain_all();
                broadcast_update(&match_id, &seats, &engine, &events, &mut telemetry);
                let winner = match engine.state.phase {
                    GamePhase::GameOver { winner } => winner,
                    _ => Some(forfeited_pid.opponent()),
                };
                finish_match_and_settle(
                    &db,
                    &lobby,
                    &match_id,
                    mode,
                    seed,
                    &board_theme,
                    &seats,
                    &initial_decks,
                    &modifiers,
                    &engine,
                    &meta_context,
                    &anticheat,
                    &telemetry,
                    replay_tx.as_ref(),
                    winner,
                    MatchEndReason::DisconnectForfeit,
                    engine.state.turn_number,
                    started_at,
                )
                .await;
                break;
            }

            () = &mut p2_grace_sleep, if disconnected[1] => {
                let forfeited_pid = PlayerId::P2;
                let action = GameAction::Concede { player: forfeited_pid };
                if engine.apply_action(action.clone()).is_ok() {
                    telemetry.record_applied_action(forfeited_pid, engine.state.turn_number, &action, true, None);
                }
                let events = engine.state.event_queue.drain_all();
                broadcast_update(&match_id, &seats, &engine, &events, &mut telemetry);
                let winner = match engine.state.phase {
                    GamePhase::GameOver { winner } => winner,
                    _ => Some(forfeited_pid.opponent()),
                };
                finish_match_and_settle(
                    &db,
                    &lobby,
                    &match_id,
                    mode,
                    seed,
                    &board_theme,
                    &seats,
                    &initial_decks,
                    &modifiers,
                    &engine,
                    &meta_context,
                    &anticheat,
                    &telemetry,
                    replay_tx.as_ref(),
                    winner,
                    MatchEndReason::DisconnectForfeit,
                    engine.state.turn_number,
                    started_at,
                )
                .await;
                break;
            }

            () = &mut mulligan_sleep, if engine.state.phase == GamePhase::Mulligan => {
                // Whoever has not chosen keeps the whole opening hand, so nobody waits forever.
                for player in [PlayerId::P1, PlayerId::P2] {
                    if !engine.state.player(player).mulligan_done {
                        let action = GameAction::Mulligan {
                            player,
                            replace_indices: Vec::new(),
                        };
                        if engine.apply_action(action.clone()).is_ok() {
                            telemetry.record_applied_action(player, engine.state.turn_number, &action, true, None);
                        }
                    }
                }
                let events = engine.state.event_queue.drain_all();
                broadcast_update(&match_id, &seats, &engine, &events, &mut telemetry);

                if drive_ai_if_needed(
                    &db,
                    &lobby,
                    &match_id,
                    mode,
                    seed,
                    &board_theme,
                    &seats,
                    &initial_decks,
                    &modifiers,
                    &mut engine,
                    &meta_context,
                    config,
                    &anticheat,
                    &mut telemetry,
                    replay_tx.as_ref(),
                    started_at,
                )
                .await
                {
                    break;
                }

                acted_this_turn = false;
                timer_active = is_human_main_turn(&engine, &seats);
                if timer_active {
                    arm_timers(&mut rope_sleep, &mut turn_sleep, &mut rope_emitted);
                }
            }

            () = &mut rope_sleep, if timer_active && !rope_emitted => {
                rope_emitted = true;
                let active = engine.state.active_player;
                let remaining_ms = config.rope_warning_before_end.as_millis() as u64;
                let seconds_remaining = config.rope_warning_before_end.as_secs();
                broadcast_all(&seats, ServerMessage::RopeWarning {
                    match_id: match_id.clone(),
                    player: active,
                    turn_number: engine.state.turn_number,
                    remaining_ms,
                    seconds_remaining,
                });
            }

            () = &mut turn_sleep, if timer_active => {
                let active = engine.state.active_player;
                let turn_number = engine.state.turn_number;

                if !acted_this_turn {
                    consecutive_afk_turns[active.index()] =
                        consecutive_afk_turns[active.index()].saturating_add(1);
                }

                let afk_count = consecutive_afk_turns[active.index()];
                let should_auto_concede = afk_count >= config.max_consecutive_afk_turns;

                if should_auto_concede {
                    let action = GameAction::Concede { player: active };
                    if engine.apply_action(action.clone()).is_ok() {
                        telemetry.record_applied_action(active, turn_number, &action, true, None);
                    }
                    let events = engine.state.event_queue.drain_all();
                    broadcast_all(&seats, ServerMessage::TurnTimedOut {
                        match_id: match_id.clone(),
                        player: active,
                        turn_number,
                        consecutive_afk_turns: afk_count,
                        auto_conceded: true,
                    });
                    broadcast_update(&match_id, &seats, &engine, &events, &mut telemetry);
                    let winner = match engine.state.phase {
                        GamePhase::GameOver { winner } => winner,
                        _ => Some(active.opponent()),
                    };
                    finish_match_and_settle(
                        &db,
                        &lobby,
                        &match_id,
                        mode,
                        seed,
                        &board_theme,
                        &seats,
                        &initial_decks,
                        &modifiers,
                        &engine,
                        &meta_context,
                        &anticheat,
                        &telemetry,
                        replay_tx.as_ref(),
                        winner,
                        MatchEndReason::AfkAutoConcede,
                        engine.state.turn_number,
                        started_at,
                    )
                    .await;
                    break;
                } else {
                    // Resolve any pending Discover choice automatically before ending turn.
                    if let Some(pending) = engine.state.pending_discover.clone() {
                        if pending.player == active {
                            let d_act = GameAction::ChooseDiscover {
                                player: active,
                                choice_index: 0,
                            };
                            if engine.apply_action(d_act.clone()).is_ok() {
                                telemetry.record_applied_action(active, turn_number, &d_act, true, None);
                            }
                        }
                    }

                    let end_act = GameAction::EndTurn { player: active };
                    if engine.apply_action(end_act.clone()).is_ok() {
                        telemetry.record_applied_action(active, turn_number, &end_act, true, None);
                    }
                    let events = engine.state.event_queue.drain_all();
                    broadcast_all(&seats, ServerMessage::TurnTimedOut {
                        match_id: match_id.clone(),
                        player: active,
                        turn_number,
                        consecutive_afk_turns: afk_count,
                        auto_conceded: false,
                    });
                    broadcast_update(&match_id, &seats, &engine, &events, &mut telemetry);

                    if let GamePhase::GameOver { winner } = engine.state.phase {
                        finish_match_and_settle(
                            &db,
                            &lobby,
                            &match_id,
                            mode,
                            seed,
                            &board_theme,
                            &seats,
                            &initial_decks,
                            &modifiers,
                            &engine,
                            &meta_context,
                            &anticheat,
                            &telemetry,
                            replay_tx.as_ref(),
                            winner,
                            MatchEndReason::Normal,
                            engine.state.turn_number,
                            started_at,
                        )
                        .await;
                        break;
                    }

                    // If next active player is AI, run AI turn.
                    if drive_ai_if_needed(
                        &db,
                        &lobby,
                        &match_id,
                        mode,
                        seed,
                        &board_theme,
                        &seats,
                        &initial_decks,
                        &modifiers,
                        &mut engine,
                        &meta_context,
                        config,
                        &anticheat,
                        &mut telemetry,
                        replay_tx.as_ref(),
                        started_at,
                    )
                    .await
                    {
                        break;
                    }

                    acted_this_turn = false;
                    timer_active = is_human_main_turn(&engine, &seats);
                    if timer_active {
                        arm_timers(&mut rope_sleep, &mut turn_sleep, &mut rope_emitted);
                    }
                }
            }
        }
    }

    lobby.remove_match(&match_id);
}

fn is_human_main_turn(engine: &GameEngine, seats: &[MatchSeat; 2]) -> bool {
    engine.state.phase == GamePhase::Main && !seats[engine.state.active_player.index()].is_ai()
}

fn seat_for_account(seats: &[MatchSeat; 2], account_id: i64) -> Option<PlayerId> {
    for pid in [PlayerId::P1, PlayerId::P2] {
        if let Some(human) = seats[pid.index()].human() {
            if human.account_id == account_id {
                return Some(pid);
            }
        }
    }
    None
}

fn broadcast_all(seats: &[MatchSeat; 2], msg: ServerMessage) {
    for seat in seats {
        if let Some(human) = seat.human() {
            let _ = send_ws(&human.tx, msg.clone());
        }
    }
}

fn broadcast_update(
    match_id: &str,
    seats: &[MatchSeat; 2],
    engine: &GameEngine,
    events: &[GameEvent],
    telemetry: &mut MatchTelemetryTracker,
) {
    let valid_lists = [
        valid_actions_for(engine, PlayerId::P1),
        valid_actions_for(engine, PlayerId::P2),
    ];
    let state_nonce = telemetry.on_state_broadcast([valid_lists[0].len(), valid_lists[1].len()]);
    for pid in [PlayerId::P1, PlayerId::P2] {
        if let Some(human) = seats[pid.index()].human() {
            let _ = send_ws(
                &human.tx,
                ServerMessage::MatchUpdate {
                    match_id: match_id.to_string(),
                    your_player_id: pid,
                    state_nonce,
                    state: redact_state_for(&engine.state, pid),
                    events: redact_events_for(events, pid),
                    valid_actions: valid_lists[pid.index()].clone(),
                },
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn finish_match_and_settle(
    db: &Db,
    lobby: &Lobby,
    match_id: &str,
    mode: MatchMode,
    seed: u64,
    board_theme: &str,
    seats: &[MatchSeat; 2],
    initial_decks: &[Vec<(String, CardFinish)>; 2],
    modifiers: &MatchModifiers,
    engine: &GameEngine,
    meta_context: &MatchMetaContext,
    anticheat: &AntiCheatConfig,
    telemetry: &MatchTelemetryTracker,
    replay_tx: Option<&mpsc::Sender<ReplayAnalysisJob>>,
    winner: Option<PlayerId>,
    reason: MatchEndReason,
    turns_played: u32,
    started_at: Instant,
) {
    let _settlement_guard = lobby.begin_settlement();
    let duration_secs = started_at.elapsed().as_secs();

    let p1_account_id = seats[0].human().map(|h| h.account_id);
    let p2_account_id = seats[1].human().map(|h| h.account_id);
    let winner_account_id = winner.and_then(|w| seats[w.index()].human().map(|h| h.account_id));

    let mut pre_completed_achievements: std::collections::HashMap<
        i64,
        std::collections::HashSet<String>,
    > = std::collections::HashMap::new();
    for account_id in [p1_account_id, p2_account_id].into_iter().flatten() {
        if let Ok(ids) = snapshot_completed_achievement_ids(db, account_id).await {
            pre_completed_achievements.insert(account_id, ids);
        }
    }

    let p1_stats = engine.state.player(PlayerId::P1).battle_stats;
    let p2_stats = engine.state.player(PlayerId::P2).battle_stats;
    let p1_actions = telemetry.meaningful_actions(PlayerId::P1);
    let p2_actions = telemetry.meaningful_actions(PlayerId::P2);

    let p1_ip_hash = seats[0]
        .human()
        .map(|h| h.ip_hash.clone())
        .unwrap_or_default();
    let p2_ip_hash = seats[1]
        .human()
        .map(|h| h.ip_hash.clone())
        .unwrap_or_default();
    let p1_subnet_hash = seats[0]
        .human()
        .map(|h| h.subnet_hash.clone())
        .unwrap_or_default();
    let p2_subnet_hash = seats[1]
        .human()
        .map(|h| h.subnet_hash.clone())
        .unwrap_or_default();

    let settlements = if let Some(p1_id) = p1_account_id {
        match settle_match_rewards_idempotent_with_context(
            db,
            match_id,
            mode,
            board_theme,
            p1_id,
            p2_account_id,
            winner_account_id,
            turns_played,
            duration_secs,
            p1_stats,
            p2_stats,
            Some(seats[0].hero_class()),
            Some(seats[1].hero_class()),
            p1_actions,
            p2_actions,
            anticheat,
        )
        .await
        {
            Ok(map) => Some(map),
            Err(err) => {
                tracing::error!(match_id = %match_id, %err, "failed to settle match rewards");
                None
            }
        }
    } else {
        None
    };

    // Apply mode-specific meta progression (League, Battle Tower, Ranked PvP, or Draft Arena).
    let mut meta_outcomes: std::collections::HashMap<i64, MatchMetaOutcome> =
        std::collections::HashMap::new();
    let mut extra_gold: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    let mut extra_dust: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();

    match meta_context {
        MatchMetaContext::Standard => {}
        MatchMetaContext::League {
            boss_id,
            difficulty,
            player_class_slug,
            deck_name,
            deck_cards,
        } => {
            if let Some(p1_id) = p1_account_id {
                let won = winner == Some(PlayerId::P1);
                match settle_league_match(
                    db,
                    p1_id,
                    boss_id,
                    *difficulty,
                    won,
                    player_class_slug,
                    deck_name,
                    deck_cards,
                    turns_played,
                )
                .await
                {
                    Ok(outcome) => {
                        extra_gold.insert(p1_id, outcome.bonus_gold);
                        extra_dust.insert(p1_id, outcome.bonus_dust);
                        meta_outcomes.insert(p1_id, MatchMetaOutcome::League(outcome));
                    }
                    Err(err) => {
                        tracing::error!(match_id = %match_id, account_id = p1_id, %err, "failed to settle league match");
                    }
                }
            }
        }
        MatchMetaContext::Tower { run_id, floor } => {
            if let Some(p1_id) = p1_account_id {
                let won = winner == Some(PlayerId::P1);
                let p1_eligible = settlements
                    .as_ref()
                    .and_then(|m| m.get(&p1_id))
                    .is_some_and(|s| s.eligible);
                // Prevent Turn-1 Wild Catch + instant Concede/Disconnect/AFK farming while
                // keeping catches on genuine battle losses or victories.
                let p1_caught = if !won
                    && matches!(
                        reason,
                        MatchEndReason::Concede
                            | MatchEndReason::DisconnectForfeit
                            | MatchEndReason::AfkAutoConcede
                    )
                    && !p1_eligible
                {
                    Vec::new()
                } else {
                    engine.state.player(PlayerId::P1).caught_pokemon.clone()
                };
                match settle_tower_battle_with_catches(
                    db, p1_id, *run_id, *floor, won, &p1_caught,
                )
                .await
                {
                    Ok(outcome) => {
                        let catch_gold: i64 =
                            outcome.caught_pokemon.iter().map(|c| c.refund_gold).sum();
                        let catch_dust: i64 =
                            outcome.caught_pokemon.iter().map(|c| c.refund_dust).sum();
                        extra_gold.insert(
                            p1_id,
                            outcome.run_bonus_gold + outcome.ribbon_bonus_gold + catch_gold,
                        );
                        extra_dust.insert(
                            p1_id,
                            outcome.run_bonus_dust + outcome.ribbon_bonus_dust + catch_dust,
                        );
                        meta_outcomes.insert(p1_id, MatchMetaOutcome::Tower(outcome));
                    }
                    Err(err) => {
                        tracing::error!(match_id = %match_id, account_id = p1_id, %err, "failed to settle tower battle");
                    }
                }
            }
        }
        MatchMetaContext::Ranked => {
            if let (Some(p1_id), Some(p2_id)) = (p1_account_id, p2_account_id) {
                let verdict = evaluate_ranked_integrity(
                    db,
                    p1_id,
                    p2_id,
                    reason,
                    turns_played,
                    duration_secs,
                    p1_actions,
                    p2_actions,
                    &p1_ip_hash,
                    &p2_ip_hash,
                    anticheat,
                )
                .await;
                match settle_ranked_match_with_verdict(
                    db,
                    p1_id,
                    p2_id,
                    winner_account_id,
                    verdict,
                )
                .await
                {
                    Ok(ranked_map) => {
                        for (aid, outcome) in ranked_map {
                            extra_gold.insert(aid, outcome.promotion_gold);
                            extra_dust.insert(aid, outcome.promotion_dust);
                            meta_outcomes.insert(aid, MatchMetaOutcome::Ranked(outcome));
                        }
                    }
                    Err(err) => {
                        tracing::error!(match_id = %match_id, %err, "failed to settle ranked match");
                    }
                }
            }
        }
        MatchMetaContext::Arena {
            p1_run_id,
            p2_run_id,
        } => {
            let cap = anticheat.daily_arena_reward_cap;
            if let Some(p1_id) = p1_account_id {
                let won = winner == Some(PlayerId::P1);
                match settle_arena_battle_with_cap(db, p1_id, *p1_run_id, won, cap).await {
                    Ok(outcome) => {
                        extra_gold.insert(p1_id, outcome.bonus_gold);
                        extra_dust.insert(p1_id, outcome.bonus_dust);
                        meta_outcomes.insert(p1_id, MatchMetaOutcome::Arena(outcome));
                    }
                    Err(err) => {
                        tracing::error!(match_id = %match_id, account_id = p1_id, %err, "failed to settle p1 arena battle");
                    }
                }
            }
            if let (Some(p2_id), Some(run2)) = (p2_account_id, p2_run_id) {
                let won = winner == Some(PlayerId::P2);
                match settle_arena_battle_with_cap(db, p2_id, *run2, won, cap).await {
                    Ok(outcome) => {
                        extra_gold.insert(p2_id, outcome.bonus_gold);
                        extra_dust.insert(p2_id, outcome.bonus_dust);
                        meta_outcomes.insert(p2_id, MatchMetaOutcome::Arena(outcome));
                    }
                    Err(err) => {
                        tracing::error!(match_id = %match_id, account_id = p2_id, %err, "failed to settle p2 arena battle");
                    }
                }
            }
        }
    }

    // Persist Layer 3/4/5 audit, deterministic replay (Ranked/Arena), and behavioral signals.
    let post_record = MatchPostGameRecord {
        match_id: match_id.to_string(),
        mode,
        seed,
        p1_account_id,
        p2_account_id,
        winner_account_id,
        end_reason: reason,
        turns: turns_played,
        duration_secs,
        p1_class: hero_class_to_starter_slug(seats[0].hero_class()).to_string(),
        p2_class: hero_class_to_starter_slug(seats[1].hero_class()).to_string(),
        p1_deck: initial_decks[0].clone(),
        p2_deck: initial_decks[1].clone(),
        modifiers: modifiers.clone(),
        p1_ip_hash,
        p2_ip_hash,
        p1_subnet_hash,
        p2_subnet_hash,
        p1_actions,
        p2_actions,
        actions: telemetry.recorded_actions().to_vec(),
        p1_signals: telemetry.collect_seat_signals(PlayerId::P1, mode),
        p2_signals: telemetry.collect_seat_signals(PlayerId::P2, mode),
    };
    record_post_match_anticheat(db, post_record, replay_tx).await;

    for pid in [PlayerId::P1, PlayerId::P2] {
        if let Some(human) = seats[pid.index()].human() {
            let mut reward = settlements
                .as_ref()
                .and_then(|map| map.get(&human.account_id))
                .map(MatchEndReward::from);
            if let Some(r) = reward.as_mut() {
                let bonus_g = extra_gold.get(&human.account_id).copied().unwrap_or(0);
                let bonus_d = extra_dust.get(&human.account_id).copied().unwrap_or(0);
                r.gold_earned += bonus_g;
                r.new_gold_balance += bonus_g;
                r.dust_earned += bonus_d;
                r.new_dust_balance += bonus_d;
                if r.eligible || meta_outcomes.contains_key(&human.account_id) {
                    let prev_completed = pre_completed_achievements
                        .get(&human.account_id)
                        .cloned()
                        .unwrap_or_default();
                    match sync_post_match_milestones(
                        db,
                        human.account_id,
                        r.newly_completed_weekly.clone(),
                        &prev_completed,
                    )
                    .await
                    {
                        Ok(milestones) => {
                            r.newly_completed_weekly = milestones.newly_completed_weekly;
                            r.newly_completed_story = milestones.newly_completed_story;
                            r.newly_unlocked_achievements = milestones.newly_unlocked_achievements;
                            r.claimable_quests_count = milestones.claimable_quests_count;
                        }
                        Err(err) => {
                            tracing::error!(match_id = %match_id, account_id = human.account_id, %err, "failed to sync post-match quest milestones");
                        }
                    }
                }
            }
            let meta_outcome = meta_outcomes.remove(&human.account_id);
            let _ = send_ws(
                &human.tx,
                ServerMessage::MatchEnded {
                    match_id: match_id.to_string(),
                    winner,
                    reason,
                    turns_played,
                    duration_secs,
                    reward,
                    meta_outcome,
                },
            );
        }
    }
}

/// Runs AI actions while `engine.state.phase == GamePhase::Main` and the active seat is AI.
/// Returns `true` if the match ended during AI execution.
#[allow(clippy::too_many_arguments)]
async fn drive_ai_if_needed(
    db: &Db,
    lobby: &Lobby,
    match_id: &str,
    mode: MatchMode,
    seed: u64,
    board_theme: &str,
    seats: &[MatchSeat; 2],
    initial_decks: &[Vec<(String, CardFinish)>; 2],
    modifiers: &MatchModifiers,
    engine: &mut GameEngine,
    meta_context: &MatchMetaContext,
    config: MatchConfig,
    anticheat: &AntiCheatConfig,
    telemetry: &mut MatchTelemetryTracker,
    replay_tx: Option<&mpsc::Sender<ReplayAnalysisJob>>,
    started_at: Instant,
) -> bool {
    const MAX_AI_ACTIONS_PER_TURN: usize = 64;

    while engine.state.phase == GamePhase::Main {
        let active = engine.state.active_player;
        if !seats[active.index()].is_ai() {
            return false;
        }

        let mut actions_taken = 0;
        while engine.state.phase == GamePhase::Main && engine.state.active_player == active {
            if config.ai_step_delay > Duration::ZERO {
                tokio::time::sleep(config.ai_step_delay).await;
            }

            let turn_before = engine.state.turn_number;
            let action = if actions_taken >= MAX_AI_ACTIONS_PER_TURN {
                if engine
                    .state
                    .pending_discover
                    .as_ref()
                    .is_some_and(|pd| pd.player == active)
                {
                    GameAction::ChooseDiscover {
                        player: active,
                        choice_index: 0,
                    }
                } else {
                    GameAction::EndTurn { player: active }
                }
            } else {
                choose_action(engine, active)
            };

            let applied = if engine.apply_action(action.clone()).is_ok() {
                action
            } else {
                if engine
                    .state
                    .pending_discover
                    .as_ref()
                    .is_some_and(|pd| pd.player == active)
                {
                    let disc = GameAction::ChooseDiscover {
                        player: active,
                        choice_index: 0,
                    };
                    let _ = engine.apply_action(disc.clone());
                    telemetry.record_applied_action(active, turn_before, &disc, true, None);
                }
                let fallback = GameAction::EndTurn { player: active };
                if engine.apply_action(fallback.clone()).is_err() {
                    break;
                }
                fallback
            };
            telemetry.record_applied_action(active, turn_before, &applied, true, None);

            let events = engine.state.event_queue.drain_all();
            broadcast_update(match_id, seats, engine, &events, telemetry);
            actions_taken += 1;

            if let GamePhase::GameOver { winner } = engine.state.phase {
                finish_match_and_settle(
                    db,
                    lobby,
                    match_id,
                    mode,
                    seed,
                    board_theme,
                    seats,
                    initial_decks,
                    modifiers,
                    engine,
                    meta_context,
                    anticheat,
                    telemetry,
                    replay_tx,
                    winner,
                    MatchEndReason::Normal,
                    engine.state.turn_number,
                    started_at,
                )
                .await;
                return true;
            }
        }
    }

    matches!(engine.state.phase, GamePhase::GameOver { .. })
}
