//! Strict hidden-information redaction for WebSocket snapshots, events, and valid actions.
//!
//! Security invariants enforced for every outgoing client frame:
//! - Viewer's own hand: full `CardInstance` list.
//! - Opponent's hand: ONLY opaque card-back count (`hand_count` / `opponent_hand_count`);
//!   ZERO `card_id`, ZERO `dex_id`, ZERO cost/finish/entity_id.
//! - Both players' decks: count ONLY (`deck_count`); NEVER deck order or card IDs.
//! - Opponent's active Secrets: ONLY count + class/type color (`secret_count`, `secret_markers`);
//!   NEVER secret `card_id` or effect until triggered.
//! - RNG seed and internal `DeterministicRng` state are NEVER serialized to clients.
//! - `pending_discover` options are exposed ONLY to `pending_discover.player`.
//! - `GameEvent`s emitted to clients scrub opponent `CardDrawn` card IDs and opponent
//!   unrevealed Secret `CardPlayed` card IDs.
//! - `valid_actions` is sent ONLY to the active viewer (or empty for non-active seat).

use pokestone_core::{
    CardDatabase, CardInstance, CardKind, EntityId, GameAction, GameEngine, GameEvent, GamePhase,
    GameState, HeroClass, HeroState, MinionInstance, PassiveEffect, PendingDiscover, PlayerId,
    PokemonType, SecretInstance, ValidAction,
};
use serde::{Deserialize, Serialize};

/// Opaque placeholder replacing hidden `card_id`s in scrubbed opponent events.
pub const REDACTED_CARD_ID: &str = "redacted";

/// Publicly visible marker for an active face-down Secret.
/// `pokemon_type` is exposed ONLY for `viewer_seat` (`None` for opponent) so opponent
/// secrets cannot be identified from `(cost_paid, pokemon_type)` metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedSecretMarker {
    pub owner: PlayerId,
    pub hero_class: HeroClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pokemon_type: Option<PokemonType>,
}

/// Per-player match state projected for a specific `viewer_seat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedPlayerState {
    pub id: PlayerId,
    pub hero: HeroState,
    pub mana: u8,
    pub max_mana: u8,
    pub overloaded_mana: u8,
    pub next_turn_overload: u8,
    /// Remaining cards in deck (count ONLY for both viewer and opponent).
    pub deck_count: usize,
    /// Number of cards currently in hand.
    pub hand_count: usize,
    /// Full hand card instances ONLY for `viewer_seat`; always empty for opponent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hand: Vec<CardInstance>,
    pub board: Vec<MinionInstance>,
    /// Active secret instances ONLY for `viewer_seat`; always empty for opponent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<SecretInstance>,
    /// Count of active face-down secrets.
    pub secret_count: usize,
    /// Opaque secret markers revealing only count and class/type color (never `card_id`).
    pub secret_markers: Vec<RedactedSecretMarker>,
    pub fatigue_counter: u32,
    pub cards_played_this_turn: u32,
    pub mulligan_done: bool,
    /// Publicly visible active Gym gimmicks or Battle Tower held-item relics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_passives: Vec<PassiveEffect>,
}

/// Strictly redacted `GameState` projected for a single viewer seat.
///
/// Omits `seed`, `rng`, `event_queue`, both players' `deck` contents, opponent's `hand` contents,
/// opponent's `secrets` card IDs, and opponent's `pending_discover` options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedGameState {
    pub viewer: PlayerId,
    pub phase: GamePhase,
    pub turn_number: u32,
    pub active_player: PlayerId,
    pub players: [RedactedPlayerState; 2],
    pub opponent_hand_count: usize,
    pub opponent_deck_count: usize,
    pub opponent_secret_count: usize,
    /// Exposed ONLY when `pending_discover.player == viewer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_discover: Option<PendingDiscover>,
    /// Remaining turns during which type effectiveness matchups are inverted (`Inverse Room`).
    #[serde(default)]
    pub inverse_type_turns: u8,
    /// Entity IDs of Battle Tower Wild Pokémon currently on the battlefield.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wild_entity_ids: Vec<EntityId>,
}

impl RedactedGameState {
    /// Returns the redacted state slice for `id` (`P1` or `P2`).
    pub fn player(&self, id: PlayerId) -> &RedactedPlayerState {
        &self.players[id.index()]
    }

    /// Returns the viewer's own redacted player state.
    pub fn viewer_state(&self) -> &RedactedPlayerState {
        self.player(self.viewer)
    }

    /// Returns the opponent's redacted player state.
    pub fn opponent_state(&self) -> &RedactedPlayerState {
        self.player(self.viewer.opponent())
    }
}

/// Projects an authoritative `GameState` into a strictly redacted view for `viewer_seat`.
pub fn redact_state_for(state: &GameState, viewer_seat: PlayerId) -> RedactedGameState {
    let players = [
        redact_player(state.player(PlayerId::P1), viewer_seat),
        redact_player(state.player(PlayerId::P2), viewer_seat),
    ];

    let opp = &players[viewer_seat.opponent().index()];
    let opponent_hand_count = opp.hand_count;
    let opponent_deck_count = opp.deck_count;
    let opponent_secret_count = opp.secret_count;

    let pending_discover = state
        .pending_discover
        .as_ref()
        .filter(|pd| pd.player == viewer_seat)
        .cloned();

    RedactedGameState {
        viewer: viewer_seat,
        phase: state.phase,
        turn_number: state.turn_number,
        active_player: state.active_player,
        players,
        opponent_hand_count,
        opponent_deck_count,
        opponent_secret_count,
        pending_discover,
        inverse_type_turns: state.inverse_type_turns,
        wild_entity_ids: state.wild_entity_ids.clone(),
    }
}

fn redact_player(
    player: &pokestone_core::PlayerState,
    viewer_seat: PlayerId,
) -> RedactedPlayerState {
    let is_viewer = player.id == viewer_seat;
    let secret_markers = player
        .secrets
        .iter()
        .map(|s| RedactedSecretMarker {
            owner: s.owner,
            hero_class: player.hero.class,
            pokemon_type: if is_viewer {
                Some(s.pokemon_type)
            } else {
                None
            },
        })
        .collect();

    RedactedPlayerState {
        id: player.id,
        hero: player.hero.clone(),
        mana: player.mana,
        max_mana: player.max_mana,
        overloaded_mana: player.overloaded_mana,
        next_turn_overload: player.next_turn_overload,
        deck_count: player.deck.len(),
        hand_count: player.hand.len(),
        hand: if is_viewer {
            player.hand.clone()
        } else {
            Vec::new()
        },
        board: player.board.clone(),
        secrets: if is_viewer {
            player.secrets.clone()
        } else {
            Vec::new()
        },
        secret_count: player.secrets.len(),
        secret_markers,
        fatigue_counter: player.fatigue_counter,
        cards_played_this_turn: player.cards_played_this_turn,
        mulligan_done: player.mulligan_done,
        active_passives: player.active_passives.clone(),
    }
}

/// Scrubs a batch of `GameEvent`s for `viewer_seat` so opponent hidden card draws,
/// unrevealed opponent Secrets, and RNG seeds NEVER leak in serialized frames.
pub fn redact_events_for(events: &[GameEvent], viewer_seat: PlayerId) -> Vec<GameEvent> {
    let db = CardDatabase::standard_core();
    events
        .iter()
        .map(|ev| redact_single_event(ev, viewer_seat, db))
        .collect()
}

fn redact_single_event(
    event: &GameEvent,
    viewer_seat: PlayerId,
    db: &CardDatabase,
) -> GameEvent {
    match event {
        GameEvent::GameStarted { first_player, .. } => GameEvent::GameStarted {
            seed: 0,
            first_player: *first_player,
        },
        GameEvent::CardDrawn {
            player,
            entity_id,
            card_id,
        } => {
            if *player == viewer_seat {
                GameEvent::CardDrawn {
                    player: *player,
                    entity_id: *entity_id,
                    card_id: card_id.clone(),
                }
            } else {
                GameEvent::CardDrawn {
                    player: *player,
                    entity_id: EntityId(0),
                    card_id: REDACTED_CARD_ID.to_string(),
                }
            }
        }
        GameEvent::CardPlayed {
            player,
            entity_id: _,
            card_id,
            cost_paid: _,
            type_burst_used: _,
        } => {
            let is_opponent_secret = *player != viewer_seat
                && db
                    .get(card_id)
                    .is_some_and(|entry| entry.def.kind == CardKind::Secret);
            if is_opponent_secret {
                GameEvent::CardPlayed {
                    player: *player,
                    entity_id: EntityId(0),
                    card_id: REDACTED_CARD_ID.to_string(),
                    cost_paid: 0,
                    type_burst_used: false,
                }
            } else {
                event.clone()
            }
        }
        other => other.clone(),
    }
}

fn valid_action_player(action: &GameAction) -> PlayerId {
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

/// Computes `valid_actions` strictly scoped to `viewer_seat`.
/// Returns empty for non-active seat during `GamePhase::Main` and after `GamePhase::GameOver`.
pub fn valid_actions_for(engine: &GameEngine, viewer_seat: PlayerId) -> Vec<ValidAction> {
    match engine.state.phase {
        GamePhase::GameOver { .. } => Vec::new(),
        GamePhase::Main if engine.state.active_player != viewer_seat => Vec::new(),
        _ => engine
            .compute_valid_actions(viewer_seat)
            .into_iter()
            .filter(|va| valid_action_player(&va.action) == viewer_seat)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pokestone_core::{CardFinish, SecretInstance};

    fn sample_state() -> GameState {
        let mut state = GameState::new(999_888_777, HeroClass::Fire, HeroClass::Electric);
        state.phase = GamePhase::Main;
        state.turn_number = 3;
        state.active_player = PlayerId::P1;

        let p1_hand_eid = state.alloc_entity_id();
        let p1_deck_eid = state.alloc_entity_id();
        let p2_hand_eid = state.alloc_entity_id();
        let p2_deck_eid = state.alloc_entity_id();
        let p2_secret_eid = state.alloc_entity_id();
        let p2_secret_seq = state.alloc_summon_seq();

        state.player_mut(PlayerId::P1).hand.push(CardInstance {
            entity_id: p1_hand_eid,
            card_id: "fire_01".to_string(),
            finish: CardFinish::Golden,
            cost: 1,
            owner: PlayerId::P1,
        });
        state.player_mut(PlayerId::P1).deck.push(CardInstance {
            entity_id: p1_deck_eid,
            card_id: "fire_02".to_string(),
            finish: CardFinish::Normal,
            cost: 2,
            owner: PlayerId::P1,
        });

        state.player_mut(PlayerId::P2).hand.push(CardInstance {
            entity_id: p2_hand_eid,
            card_id: "electric_01".to_string(),
            finish: CardFinish::Golden,
            cost: 1,
            owner: PlayerId::P2,
        });
        state.player_mut(PlayerId::P2).deck.push(CardInstance {
            entity_id: p2_deck_eid,
            card_id: "electric_02".to_string(),
            finish: CardFinish::Normal,
            cost: 2,
            owner: PlayerId::P2,
        });
        state.player_mut(PlayerId::P2).secrets.push(SecretInstance {
            entity_id: p2_secret_eid,
            card_id: "electric_09".to_string(),
            owner: PlayerId::P2,
            pokemon_type: PokemonType::Electric,
            play_seq: p2_secret_seq,
        });

        state.pending_discover = Some(PendingDiscover {
            player: PlayerId::P2,
            options: vec!["electric_03".to_string(), "electric_04".to_string()],
        });

        state
    }

    #[test]
    fn redacts_opponent_hand_both_decks_opponent_secrets_discover_and_seed() {
        let state = sample_state();
        let redacted = redact_state_for(&state, PlayerId::P1);
        let raw_json = serde_json::to_string(&redacted).expect("serialize RedactedGameState");

        // Viewer sees own hand
        assert_eq!(redacted.viewer_state().hand.len(), 1);
        assert_eq!(redacted.viewer_state().hand[0].card_id, "fire_01");
        assert!(raw_json.contains("fire_01"));

        // Viewer does NOT see own deck card IDs, only count
        assert_eq!(redacted.viewer_state().deck_count, 1);
        assert!(!raw_json.contains("fire_02"));

        // Viewer does NOT see opponent hand card IDs, only count
        assert_eq!(redacted.opponent_hand_count, 1);
        assert_eq!(redacted.opponent_state().hand_count, 1);
        assert!(redacted.opponent_state().hand.is_empty());
        assert!(!raw_json.contains("electric_01"));

        // Viewer does NOT see opponent deck card IDs, only count
        assert_eq!(redacted.opponent_deck_count, 1);
        assert_eq!(redacted.opponent_state().deck_count, 1);
        assert!(!raw_json.contains("electric_02"));

        // Viewer sees opponent secret count & class marker ONLY — NEVER card_id or pokemon_type
        assert_eq!(redacted.opponent_secret_count, 1);
        assert!(redacted.opponent_state().secrets.is_empty());
        assert_eq!(redacted.opponent_state().secret_markers.len(), 1);
        assert_eq!(redacted.opponent_state().secret_markers[0].pokemon_type, None);
        assert!(!raw_json.contains("electric_09"));

        // Viewer does NOT see opponent's pending discover options
        assert!(redacted.pending_discover.is_none());
        assert!(!raw_json.contains("electric_03"));
        assert!(!raw_json.contains("electric_04"));

        // Seed is never leaked
        assert!(!raw_json.contains("999888777"));
    }

    #[test]
    fn scrubs_opponent_drawn_cards_and_unrevealed_secret_plays_in_events() {
        let events = vec![
            GameEvent::GameStarted {
                seed: 123456789,
                first_player: PlayerId::P1,
            },
            GameEvent::CardDrawn {
                player: PlayerId::P1,
                entity_id: EntityId(10),
                card_id: "fire_01".to_string(),
            },
            GameEvent::CardDrawn {
                player: PlayerId::P2,
                entity_id: EntityId(11),
                card_id: "electric_09".to_string(),
            },
            GameEvent::CardPlayed {
                player: PlayerId::P2,
                entity_id: EntityId(11),
                card_id: "electric_09".to_string(),
                cost_paid: 1,
                type_burst_used: false,
            },
            GameEvent::CardPlayed {
                player: PlayerId::P2,
                entity_id: EntityId(12),
                card_id: "electric_01".to_string(),
                cost_paid: 1,
                type_burst_used: false,
            },
            GameEvent::SecretTriggered {
                owner: PlayerId::P2,
                entity_id: EntityId(11),
                card_id: "fire_07".to_string(),
            },
        ];

        let p1_events = redact_events_for(&events, PlayerId::P1);
        let raw_json = serde_json::to_string(&p1_events).expect("serialize events");

        // Own draw preserved
        assert!(raw_json.contains("fire_01"));
        // Opponent secret draw and unrevealed secret play scrubbed
        assert!(!raw_json.contains("electric_09"));
        // Seed scrubbed
        assert!(!raw_json.contains("123456789"));
        // Non-secret card played by opponent is public
        assert!(raw_json.contains("electric_01"));
        // Triggered secret IS revealed
        assert!(raw_json.contains("fire_07"));
    }
}
