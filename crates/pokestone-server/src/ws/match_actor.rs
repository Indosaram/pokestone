//! Per-match authoritative `tokio` actor driving `pokestone_core::GameEngine`,
//! AI opponent decisions, turn rope warnings, auto-end-turn, and 2-AFK auto-concede.

use std::time::Duration;

use pokestone_core::ai::{choose_action, choose_mulligan};
use pokestone_core::{
    CardDatabase, CardFinish, GameAction, GameEngine, GameEvent, GamePhase, HeroClass, PlayerId,
};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::decks::ValidatedDeck;
use crate::economy::MatchMode;
use crate::gacha::hero_class_to_starter_slug;
use crate::ws::lobby::Lobby;
use crate::ws::protocol::{MatchEndReason, ServerMessage};

/// Configurable match timing & AFK enforcement parameters.
///
/// Production defaults: 75s turn timer, 15s rope warning, 2 consecutive AFK turns -> auto-concede.
/// Tests can supply accelerated durations (e.g. 200ms turn / 80ms rope) for deterministic speed.
#[derive(Debug, Clone, Copy)]
pub struct MatchConfig {
    pub turn_duration: Duration,
    pub rope_warning_before_end: Duration,
    pub max_consecutive_afk_turns: u8,
    pub ai_step_delay: Duration,
    pub auth_handshake_timeout: Duration,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            turn_duration: Duration::from_secs(75),
            rope_warning_before_end: Duration::from_secs(15),
            max_consecutive_afk_turns: 2,
            ai_step_delay: Duration::from_millis(10),
            auth_handshake_timeout: Duration::from_secs(10),
        }
    }
}

/// Commands routed from WebSocket connections to a running match actor.
#[derive(Debug)]
pub enum MatchCommand {
    GameAction {
        account_id: i64,
        action: GameAction,
    },
}

/// Human participant bound to a match slot (`P1` or `P2`).
#[derive(Debug, Clone)]
pub struct HumanSeat {
    pub account_id: i64,
    pub nickname: String,
    pub deck: ValidatedDeck,
    pub tx: mpsc::UnboundedSender<ServerMessage>,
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
}

/// Extracts the `PlayerId` claimed by a `GameAction`.
fn action_player(action: &GameAction) -> PlayerId {
    match action {
        GameAction::Mulligan { player, .. }
        | GameAction::PlayCard { player, .. }
        | GameAction::Attack { player, .. }
        | GameAction::UseHeroPower { player, .. }
        | GameAction::ChooseDiscover { player, .. }
        | GameAction::EndTurn { player }
        | GameAction::Concede { player } => *player,
    }
}

/// Spawns a dedicated `tokio` match actor task and returns its command channel.
#[allow(clippy::too_many_arguments)]
pub fn spawn_match_actor(
    match_id: String,
    mode: MatchMode,
    seed: u64,
    board_theme: String,
    p1: MatchSeat,
    p2: MatchSeat,
    config: MatchConfig,
    lobby: Lobby,
) -> Result<mpsc::UnboundedSender<MatchCommand>, String> {
    let all_defs: Vec<_> = CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|entry| entry.def.clone())
        .collect();

    let engine = GameEngine::new_match(
        seed,
        p1.hero_class(),
        p2.hero_class(),
        p1.deck_tuples(),
        p2.deck_tuples(),
        all_defs,
    )
    .map_err(|err| format!("failed to initialize match engine: {err}"))?;

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

    tokio::spawn(run_match_actor(
        match_id,
        mode,
        board_theme,
        [p1, p2],
        engine,
        config,
        cmd_rx,
        lobby,
    ));

    Ok(cmd_tx)
}

#[allow(clippy::too_many_arguments)]
async fn run_match_actor(
    match_id: String,
    mode: MatchMode,
    board_theme: String,
    seats: [MatchSeat; 2],
    mut engine: GameEngine,
    config: MatchConfig,
    mut cmd_rx: mpsc::UnboundedReceiver<MatchCommand>,
    lobby: Lobby,
) {
    // Drain initial GameStarted / opening CardDrawn events before sending MatchStarted snapshot.
    let _initial_events = engine.state.event_queue.drain_all();

    // Send initial MatchStarted snapshot to each human participant.
    for pid in [PlayerId::P1, PlayerId::P2] {
        if let Some(human) = seats[pid.index()].human() {
            let opp = &seats[pid.opponent().index()];
            let _ = human.tx.send(ServerMessage::MatchStarted {
                match_id: match_id.clone(),
                mode,
                your_player_id: pid,
                board_theme: board_theme.clone(),
                opponent_nickname: opp.nickname().to_string(),
                opponent_class: hero_class_to_starter_slug(opp.hero_class()).to_string(),
                state: engine.state.clone(),
                valid_actions: engine.compute_valid_actions(pid),
            });
        }
    }

    // If either seat is AI, submit its mulligan immediately so the human never waits on AI mulligan.
    for pid in [PlayerId::P1, PlayerId::P2] {
        if seats[pid.index()].is_ai()
            && engine.state.phase == GamePhase::Mulligan
            && !engine.state.player(pid).mulligan_done
        {
            let mulligan_action = choose_mulligan(&engine, pid);
            if engine.apply_action(mulligan_action).is_ok() {
                let events = engine.state.event_queue.drain_all();
                broadcast_update(&match_id, &seats, &engine, events);
            }
        }
    }

    let mut consecutive_afk_turns = [0_u8; 2];
    let mut acted_this_turn = false;

    // If the game already entered Main phase and it's an AI's turn, drive AI immediately.
    if drive_ai_if_needed(&match_id, &seats, &mut engine, config).await {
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
    tokio::pin!(rope_sleep);
    tokio::pin!(turn_sleep);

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

                match cmd {
                    MatchCommand::GameAction { account_id, action } => {
                        let Some(sender_pid) = seat_for_account(&seats, account_id) else {
                            continue;
                        };
                        let Some(sender_human) = seats[sender_pid.index()].human() else {
                            continue;
                        };

                        // Enforce strict player identity: a client cannot submit actions for the opponent.
                        if action_player(&action) != sender_pid {
                            let _ = sender_human.tx.send(ServerMessage::error(
                                "player_mismatch",
                                "Action player does not match your assigned seat.",
                            ));
                            continue;
                        }

                        let was_phase = engine.state.phase;
                        let was_active = engine.state.active_player;
                        let was_turn_number = engine.state.turn_number;
                        let is_concede = matches!(action, GameAction::Concede { .. });

                        if let Err(err) = engine.apply_action(action) {
                            let _ = sender_human.tx.send(ServerMessage::error(
                                "illegal_action",
                                err.to_string(),
                            ));
                            continue;
                        }

                        if was_phase == GamePhase::Main && was_active == sender_pid {
                            acted_this_turn = true;
                            consecutive_afk_turns[sender_pid.index()] = 0;
                        }

                        let events = engine.state.event_queue.drain_all();
                        broadcast_update(&match_id, &seats, &engine, events);

                        if let GamePhase::GameOver { winner } = engine.state.phase {
                            let reason = if is_concede {
                                MatchEndReason::Concede
                            } else {
                                MatchEndReason::Normal
                            };
                            broadcast_match_ended(
                                &match_id,
                                &seats,
                                winner,
                                reason,
                                engine.state.turn_number,
                            );
                            break;
                        }

                        // If it's now an AI turn, let the AI play out its turn(s).
                        if drive_ai_if_needed(&match_id, &seats, &mut engine, config).await {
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
                    let _ = engine.apply_action(GameAction::Concede { player: active });
                    let events = engine.state.event_queue.drain_all();
                    broadcast_all(&seats, ServerMessage::TurnTimedOut {
                        match_id: match_id.clone(),
                        player: active,
                        turn_number,
                        consecutive_afk_turns: afk_count,
                        auto_conceded: true,
                    });
                    broadcast_update(&match_id, &seats, &engine, events);
                    let winner = match engine.state.phase {
                        GamePhase::GameOver { winner } => winner,
                        _ => Some(active.opponent()),
                    };
                    broadcast_match_ended(
                        &match_id,
                        &seats,
                        winner,
                        MatchEndReason::AfkAutoConcede,
                        engine.state.turn_number,
                    );
                    break;
                } else {
                    // Resolve any pending Discover choice automatically before ending turn.
                    if let Some(pending) = engine.state.pending_discover.clone() {
                        if pending.player == active {
                            let _ = engine.apply_action(GameAction::ChooseDiscover {
                                player: active,
                                choice_index: 0,
                            });
                        }
                    }

                    let _ = engine.apply_action(GameAction::EndTurn { player: active });
                    let events = engine.state.event_queue.drain_all();
                    broadcast_all(&seats, ServerMessage::TurnTimedOut {
                        match_id: match_id.clone(),
                        player: active,
                        turn_number,
                        consecutive_afk_turns: afk_count,
                        auto_conceded: false,
                    });
                    broadcast_update(&match_id, &seats, &engine, events);

                    if let GamePhase::GameOver { winner } = engine.state.phase {
                        broadcast_match_ended(
                            &match_id,
                            &seats,
                            winner,
                            MatchEndReason::Normal,
                            engine.state.turn_number,
                        );
                        break;
                    }

                    // If next active player is AI, run AI turn.
                    if drive_ai_if_needed(&match_id, &seats, &mut engine, config).await {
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
            let _ = human.tx.send(msg.clone());
        }
    }
}

fn broadcast_update(
    match_id: &str,
    seats: &[MatchSeat; 2],
    engine: &GameEngine,
    events: Vec<GameEvent>,
) {
    for pid in [PlayerId::P1, PlayerId::P2] {
        if let Some(human) = seats[pid.index()].human() {
            let _ = human.tx.send(ServerMessage::MatchUpdate {
                match_id: match_id.to_string(),
                your_player_id: pid,
                state: engine.state.clone(),
                events: events.clone(),
                valid_actions: engine.compute_valid_actions(pid),
            });
        }
    }
}

fn broadcast_match_ended(
    match_id: &str,
    seats: &[MatchSeat; 2],
    winner: Option<PlayerId>,
    reason: MatchEndReason,
    turns_played: u32,
) {
    broadcast_all(
        seats,
        ServerMessage::MatchEnded {
            match_id: match_id.to_string(),
            winner,
            reason,
            turns_played,
        },
    );
}

/// Runs AI actions while `engine.state.phase == GamePhase::Main` and the active seat is AI.
/// Returns `true` if the match ended during AI execution.
async fn drive_ai_if_needed(
    match_id: &str,
    seats: &[MatchSeat; 2],
    engine: &mut GameEngine,
    config: MatchConfig,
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

            let action = if actions_taken >= MAX_AI_ACTIONS_PER_TURN {
                GameAction::EndTurn { player: active }
            } else {
                choose_action(engine, active)
            };

            if engine.apply_action(action).is_err() {
                let _ = engine.apply_action(GameAction::EndTurn { player: active });
            }

            let events = engine.state.event_queue.drain_all();
            broadcast_update(match_id, seats, engine, events);
            actions_taken += 1;

            if let GamePhase::GameOver { winner } = engine.state.phase {
                broadcast_match_ended(
                    match_id,
                    seats,
                    winner,
                    MatchEndReason::Normal,
                    engine.state.turn_number,
                );
                return true;
            }
        }
    }

    matches!(engine.state.phase, GamePhase::GameOver { .. })
}
