//! Authoritative game events and FIFO event queue for replay, animation, and logging.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::type_chart::Effectiveness;
use crate::types::{EntityId, PlayerId, PokemonType, StatusKind, TargetRef};

/// Discrete domain events emitted by the deterministic rules engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameEvent {
    GameStarted {
        seed: u64,
        first_player: PlayerId,
    },
    TurnStarted {
        player: PlayerId,
        turn_number: u32,
        max_mana: u8,
    },
    TurnEnded {
        player: PlayerId,
        turn_number: u32,
    },
    CardDrawn {
        player: PlayerId,
        entity_id: EntityId,
        card_id: String,
    },
    CardBurned {
        player: PlayerId,
        card_id: String,
    },
    FatigueDamage {
        player: PlayerId,
        amount: i32,
        fatigue_count: u32,
    },
    CardPlayed {
        player: PlayerId,
        entity_id: EntityId,
        card_id: String,
        cost_paid: u8,
        type_burst_used: bool,
    },
    MinionSummoned {
        player: PlayerId,
        entity_id: EntityId,
        card_id: String,
        position: usize,
        summon_seq: u64,
    },
    HeroPowerUsed {
        player: PlayerId,
        target: Option<TargetRef>,
        type_burst_used: bool,
    },
    TypeBurstActivated {
        player: PlayerId,
        charges_remaining: u8,
        attack_type: PokemonType,
        defender_type: PokemonType,
        effectiveness: Effectiveness,
    },
    TypeGuardActivated {
        player: PlayerId,
        target: TargetRef,
        charges_remaining: u8,
    },
    TypeGuardTriggered {
        owner: PlayerId,
        target: TargetRef,
        attack_type: PokemonType,
        defender_type: PokemonType,
        effectiveness: Effectiveness,
        burst_canceled: bool,
    },
    TypeChanged {
        target: TargetRef,
        from: PokemonType,
        to: PokemonType,
    },
    InverseRoomActivated {
        player: PlayerId,
        turns: u8,
    },
    AttackDeclared {
        attacker: TargetRef,
        defender: TargetRef,
        type_burst_used: bool,
    },
    DamageDealt {
        source: Option<TargetRef>,
        target: TargetRef,
        amount: i32,
        effectiveness: Option<Effectiveness>,
    },
    HealingApplied {
        source: Option<TargetRef>,
        target: TargetRef,
        amount: i32,
    },
    DivineShieldPopped {
        entity_id: EntityId,
    },
    /// A Pokemon status condition was inflicted on a character.
    StatusApplied {
        target: TargetRef,
        status: StatusKind,
    },
    /// A Pokemon status condition triggered (turn-end Burn/Toxic tick, Paralyze stall, or Confuse self-hit).
    StatusTriggered {
        target: TargetRef,
        status: StatusKind,
        damage: i32,
        attack_prevented: bool,
    },
    /// A Pokemon status condition expired, woke up on damage, or was cured.
    StatusCleared {
        target: TargetRef,
        status: StatusKind,
    },
    /// A minion's elemental type made it immune to an attempted status condition.
    StatusImmune {
        target: TargetRef,
        status: StatusKind,
        pokemon_type: PokemonType,
    },
    /// `entity_id` stays the same; the card on the board changes.
    MinionEvolved {
        player: PlayerId,
        entity_id: EntityId,
        from_card_id: String,
        card_id: String,
    },
    /// An ongoing ability fired.
    AbilityTriggered {
        owner: PlayerId,
        entity_id: EntityId,
        card_id: String,
    },
    MinionDied {
        owner: PlayerId,
        entity_id: EntityId,
        card_id: String,
        summon_seq: u64,
    },
    DeathrattleTriggered {
        owner: PlayerId,
        entity_id: EntityId,
        card_id: String,
    },
    SecretTriggered {
        owner: PlayerId,
        entity_id: EntityId,
        card_id: String,
    },
    /// A board minion was returned to its owner's hand without dying.
    MinionReturnedToHand {
        owner: PlayerId,
        entity_id: EntityId,
        card_id: String,
    },
    /// A cast spell or secret was countered before resolving.
    SpellCountered {
        caster: PlayerId,
        card_id: String,
    },
    WeaponEquipped {
        player: PlayerId,
        entity_id: EntityId,
        card_id: String,
    },
    WeaponDestroyed {
        player: PlayerId,
        entity_id: EntityId,
        card_id: String,
    },
    /// A Battle Tower Poké Ball / Ultra Ball successfully captured an enemy Pokémon.
    WildPokemonCaught {
        player: PlayerId,
        entity_id: EntityId,
        card_id: String,
        shiny: bool,
    },
    /// A Catch Ball missed and the target broke free (taking 1 damage).
    CatchAttemptFailed {
        player: PlayerId,
        entity_id: EntityId,
        card_id: String,
        catch_chance_pct: u8,
    },
    GameEnded {
        winner: Option<PlayerId>,
    },
}

/// Serializable FIFO queue of `GameEvent`s produced during action resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventQueue {
    events: VecDeque<GameEvent>,
}

impl EventQueue {
    /// Creates an empty event queue.
    pub fn new() -> Self {
        Self {
            events: VecDeque::new(),
        }
    }

    /// Appends a single event to the back of the queue.
    pub fn push(&mut self, event: GameEvent) {
        self.events.push_back(event);
    }

    /// Appends an iterator of events in order.
    pub fn extend<I: IntoIterator<Item = GameEvent>>(&mut self, iter: I) {
        self.events.extend(iter);
    }

    /// Removes and returns the oldest event in FIFO order.
    pub fn pop_front(&mut self) -> Option<GameEvent> {
        self.events.pop_front()
    }

    /// Peeks at the oldest event without removing it.
    pub fn peek(&self) -> Option<&GameEvent> {
        self.events.front()
    }

    /// Drains all queued events into a `Vec` in FIFO order.
    pub fn drain_all(&mut self) -> Vec<GameEvent> {
        self.events.drain(..).collect()
    }

    /// Returns an iterator over queued events in FIFO order.
    pub fn iter(&self) -> std::collections::vec_deque::Iter<'_, GameEvent> {
        self.events.iter()
    }

    /// Returns the queued event at `index`, oldest first.
    pub fn get(&self, index: usize) -> Option<&GameEvent> {
        self.events.get(index)
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_queue_preserves_fifo_ordering() {
        let mut queue = EventQueue::new();
        assert!(queue.is_empty());

        let e1 = GameEvent::GameStarted {
            seed: 7,
            first_player: PlayerId::P1,
        };
        let e2 = GameEvent::TurnStarted {
            player: PlayerId::P1,
            turn_number: 1,
            max_mana: 1,
        };
        let e3 = GameEvent::TypeBurstActivated {
            player: PlayerId::P1,
            charges_remaining: 1,
            attack_type: PokemonType::Fire,
            defender_type: PokemonType::Grass,
            effectiveness: Effectiveness::SuperEffective,
        };

        queue.push(e1.clone());
        queue.extend([e2.clone(), e3.clone()]);

        assert_eq!(queue.len(), 3);
        assert_eq!(queue.peek(), Some(&e1));
        assert_eq!(queue.pop_front(), Some(e1));

        let remaining = queue.drain_all();
        assert_eq!(remaining, vec![e2, e3]);
        assert!(queue.is_empty());
    }

    #[test]
    fn event_queue_serde_round_trip() {
        let mut queue = EventQueue::new();
        queue.push(GameEvent::DamageDealt {
            source: Some(TargetRef::Minion(EntityId(10))),
            target: TargetRef::Hero(PlayerId::P2),
            amount: 8,
            effectiveness: Some(Effectiveness::SuperEffective),
        });
        queue.push(GameEvent::MinionDied {
            owner: PlayerId::P2,
            entity_id: EntityId(11),
            card_id: "bulbasaur".to_string(),
            summon_seq: 4,
        });
        queue.push(GameEvent::GameEnded {
            winner: Some(PlayerId::P1),
        });

        let json = serde_json::to_string(&queue).expect("serialize EventQueue");
        let parsed: EventQueue = serde_json::from_str(&json).expect("deserialize EventQueue");
        assert_eq!(parsed, queue);
    }
}
