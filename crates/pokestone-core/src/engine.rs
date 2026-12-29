//! Authoritative, deterministic Hearthstone-rules turn loop and match engine.
//!
//! Covers match initialization, coin flip, mulligan, turn progression, mana/coin/overload,
//! 10-card overdraw burn, escalating fatigue, 7-minion board cap, weapon & minion combat,
//! play-order Death Processing Phase, and legal action generation.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::cards::{
    execute_inflict_status, CardDatabase, CardEffect, SecretTrigger, TargetRule, WATER_TOTEM_IDS,
};
use crate::damage::{
    apply_aoe_damage, apply_damage, apply_healing, board_negates_weakness,
    consume_type_burst_charge, consume_type_guard_charge, ensure_type_burst_available,
    resolve_damage_for_target, DamageModifiers, DamageOutcome,
};
use crate::events::GameEvent;
use crate::keywords::{
    active_status_kinds_on_minion, adjust_minion_attack_with_burn, apply_overload,
    board_has_active_taunt, build_discover_options, can_hero_attack_now, can_minion_attack_now,
    freeze_target, has_active_taunt, is_combo_active, is_minion_targetable_by,
    pick_misdirection_target, process_status_effects_at_turn_end, refresh_overload_on_turn_start,
    silence_minion, thaw_frozen_characters_with_events, total_spell_damage, validate_attack_target,
    validate_choose_one_index, SecretBehavior, CONFUSE_SELF_DAMAGE, CONFUSE_SELF_HIT_PCT,
    PARALYZE_STALL_PCT,
};
use crate::mechanics::{evolves_from, CardTrigger, Synergy, TriggerEffect, TriggerEvent};
use crate::modifiers::{
    passive_bonus_card_draw_turn1, passive_end_of_turn_hand_discount,
    passive_end_of_turn_hero_heal, passive_evolve_bonus, passive_first_card_cost_reduction,
    passive_friendly_death_hero_damage, passive_friendly_minion_attack_bonus,
    passive_friendly_minion_health_bonus, passive_golden_card_stat_bonus,
    passive_has_double_battlecry, passive_has_double_deathrattle, passive_has_echo_first_spell,
    passive_has_evolve_rush_draw, passive_has_kings_rock_freeze, passive_has_max_revive,
    passive_has_minion_summon_divine_shield, passive_has_permanent_inverse_room,
    passive_has_turn_start_type_recharge, passive_has_weakness_overkill_burst,
    passive_hero_power_bonus_damage, passive_shell_bell_heal_on_kill, MatchModifiers,
    PassiveEffect,
};
use crate::type_chart::{effective_matchup, Effectiveness};
use crate::types::{
    CardDef, CardFinish, CardInstance, CardKind, EngineError, EntityId, GameAction, GamePhase,
    GameState, HeroClass, Keyword, MinionInstance, PlayerId, PokemonType, PrimaryStatus, Rarity,
    SecretInstance, StatusKind, TargetRef, ValidAction, WeaponState, DEFAULT_TYPE_BURST_CHARGES,
    MAX_BOARD_SIZE, MAX_HAND_SIZE, MAX_MANA,
};

/// Attack and Health an evolved minion gains.
pub const EVOLVE_BONUS: i32 = 1;

/// Canonical card ID for The Coin granted to the second player.
pub const THE_COIN_CARD_ID: &str = "the_coin";

/// Canonical token ID for Electric hero power (1/1 Pichu).
pub const TOKEN_PICHU_ID: &str = "token_pichu";

/// Canonical token ID for Water hero power (1/1 Water Totem).
pub const TOKEN_WATER_TOTEM_ID: &str = "token_water_totem";

/// Canonical weapon ID for Dark-Poison hero power (1/2 Wicked Knife / Poison Fang).
pub const TOKEN_POISON_DAGGER_ID: &str = "token_poison_dagger";

/// Canonical Battle Tower Catch Ball spell ID (1-mana Poké Ball).
pub const TOWER_POKE_BALL_ID: &str = "tower_poke_ball";

/// Canonical Battle Tower Ultra Ball spell ID (1-mana +25% catch rate).
pub const TOWER_ULTRA_BALL_ID: &str = "tower_ultra_ball";

/// Maximum active secrets allowed per player (Hearthstone standard).
pub const MAX_SECRETS: usize = 5;

/// Cost of every standard 2-mana Hero Power.
pub const HERO_POWER_COST: u8 = 2;

/// Armor the second player starts with, on top of the extra card and The Coin.
pub const SECOND_PLAYER_ARMOR: u32 = 5;

/// Returns the built-in `CardDef` for The Coin (0-mana +1 temporary mana spell).
pub fn the_coin_card_def() -> CardDef {
    CardDef {
        id: THE_COIN_CARD_ID.to_string(),
        name: "The Coin".to_string(),
        dex_id: 0,
        class: None,
        pokemon_type: PokemonType::Normal,
        kind: CardKind::Spell,
        rarity: Rarity::Common,
        cost: 0,
        attack: None,
        health: None,
        keywords: Vec::new(),
        spell_damage: 0,
        overload: 0,
        text: "Gain 1 Mana Crystal this turn only.".to_string(),
        collectible: false,
    }
}

/// Returns built-in non-collectible token definitions used by core Hero Powers.
pub fn builtin_token_defs() -> Vec<CardDef> {
    vec![
        the_coin_card_def(),
        CardDef {
            id: TOKEN_PICHU_ID.to_string(),
            name: "Pichu".to_string(),
            dex_id: 172,
            class: Some(HeroClass::Electric),
            pokemon_type: PokemonType::Electric,
            kind: CardKind::Minion,
            rarity: Rarity::Common,
            cost: 1,
            attack: Some(1),
            health: Some(1),
            keywords: Vec::new(),
            spell_damage: 0,
            overload: 0,
            text: String::new(),
            collectible: false,
        },
        CardDef {
            id: TOKEN_WATER_TOTEM_ID.to_string(),
            name: "Water Totem".to_string(),
            dex_id: 183,
            class: Some(HeroClass::Water),
            pokemon_type: PokemonType::Water,
            kind: CardKind::Minion,
            rarity: Rarity::Common,
            cost: 1,
            attack: Some(1),
            health: Some(1),
            keywords: Vec::new(),
            spell_damage: 0,
            overload: 0,
            text: String::new(),
            collectible: false,
        },
        CardDef {
            id: TOKEN_POISON_DAGGER_ID.to_string(),
            name: "Poison Fang".to_string(),
            dex_id: 0,
            class: Some(HeroClass::DarkPoison),
            pokemon_type: PokemonType::Poison,
            kind: CardKind::Weapon,
            rarity: Rarity::Common,
            cost: 1,
            attack: Some(1),
            health: Some(2),
            keywords: Vec::new(),
            spell_damage: 0,
            overload: 0,
            text: String::new(),
            collectible: false,
        },
        CardDef {
            id: TOWER_POKE_BALL_ID.to_string(),
            name: "Poké Ball".to_string(),
            dex_id: 0,
            class: None,
            pokemon_type: PokemonType::Normal,
            kind: CardKind::Spell,
            rarity: Rarity::Common,
            cost: 1,
            attack: None,
            health: None,
            keywords: Vec::new(),
            spell_damage: 0,
            overload: 0,
            text: "Throw at a weakened enemy Pokémon to capture it for your run & collection."
                .to_string(),
            collectible: false,
        },
        CardDef {
            id: TOWER_ULTRA_BALL_ID.to_string(),
            name: "Ultra Ball".to_string(),
            dex_id: 0,
            class: None,
            pokemon_type: PokemonType::Normal,
            kind: CardKind::Spell,
            rarity: Rarity::Rare,
            cost: 1,
            attack: None,
            health: None,
            keywords: Vec::new(),
            spell_damage: 0,
            overload: 0,
            text: "High catch rate! Throw at a weakened enemy Pokémon to capture it for your run & collection."
                .to_string(),
            collectible: false,
        },
    ]
}

/// Optional deterministic Deathrattle effect that can be attached to a `card_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeathrattleEffect {
    /// Deals damage to both heroes simultaneously (useful for testing simultaneous lethal draws).
    DamageBothHeroes(i32),
    /// Deals damage to either the owning hero or the opposing hero.
    DamageHero { target_opponent: bool, amount: i32 },
    /// Deals damage to all minions on both boards.
    DamageAllMinions(i32),
    /// Owner draws `count` cards.
    DrawCards(usize),
    /// Summons a token minion for the owner if board space permits.
    SummonToken { card_id: String },
}

/// Snapshot of a minion removed during the Death Processing Phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadMinion {
    pub owner: PlayerId,
    pub entity_id: EntityId,
    pub card_id: String,
    pub summon_seq: u64,
    pub had_deathrattle: bool,
}

/// Authoritative, deterministic rules engine wrapping `GameState` and static `CardDef` metadata.
#[derive(Debug, Clone)]
pub struct GameEngine {
    pub state: GameState,
    card_defs: HashMap<String, CardDef>,
    deathrattles: HashMap<String, DeathrattleEffect>,
    card_effects: HashMap<String, CardEffect>,
    secret_behaviors: HashMap<String, SecretBehavior>,
    /// First queued event whose damage and deaths have not been answered by ongoing abilities yet.
    next_reaction: usize,
}

impl GameEngine {
    /// Creates and initializes a new match with deterministic coin flip, deck shuffles,
    /// and opening hands (3 cards for first player, 4 cards for second player; The Coin is
    /// added to the second player's hand when mulligan completes).
    pub fn new_match(
        seed: u64,
        p1_class: HeroClass,
        p2_class: HeroClass,
        p1_deck: Vec<(String, CardFinish)>,
        p2_deck: Vec<(String, CardFinish)>,
        defs: impl IntoIterator<Item = CardDef>,
    ) -> Result<Self, EngineError> {
        Self::new_match_with_modifiers(
            seed,
            p1_class,
            p2_class,
            p1_deck,
            p2_deck,
            defs,
            MatchModifiers::default(),
        )
    }

    /// Creates and initializes a new match with optional per-seat [`MatchModifiers`]
    /// (used for Pokemon League boss gimmicks and Battle Tower held-item relics).
    pub fn new_match_with_modifiers(
        seed: u64,
        p1_class: HeroClass,
        p2_class: HeroClass,
        p1_deck: Vec<(String, CardFinish)>,
        p2_deck: Vec<(String, CardFinish)>,
        defs: impl IntoIterator<Item = CardDef>,
        modifiers: MatchModifiers,
    ) -> Result<Self, EngineError> {
        let mut card_defs = HashMap::new();
        for token in builtin_token_defs() {
            card_defs.insert(token.id.clone(), token);
        }
        for def in defs {
            card_defs.insert(def.id.clone(), def);
        }

        // Validate all deck cards exist before mutating anything.
        for (card_id, _) in p1_deck.iter().chain(p2_deck.iter()) {
            if !card_defs.contains_key(card_id) {
                return Err(EngineError::CardNotFound(card_id.clone()));
            }
        }

        let mut state = GameState::new(seed, p1_class, p2_class);

        // Deterministically shuffle raw decks BEFORE allocating opaque entity IDs so
        // internal counter progression never correlates with input decklist ordering.
        let mut p1_deck = p1_deck;
        state.rng.shuffle(&mut p1_deck);
        let mut p2_deck = p2_deck;
        state.rng.shuffle(&mut p2_deck);

        // Populate decks.
        for (card_id, finish) in p1_deck {
            let cost = card_defs[&card_id].cost;
            let entity_id = state.alloc_entity_id();
            state.player_mut(PlayerId::P1).deck.push(CardInstance {
                entity_id,
                card_id,
                finish,
                cost,
                owner: PlayerId::P1,
            });
        }
        for (card_id, finish) in p2_deck {
            let cost = card_defs[&card_id].cost;
            let entity_id = state.alloc_entity_id();
            state.player_mut(PlayerId::P2).deck.push(CardInstance {
                entity_id,
                card_id,
                finish,
                cost,
                owner: PlayerId::P2,
            });
        }

        // Deterministic coin flip for first player.
        let first_player = if state.rng.gen_bool() {
            PlayerId::P1
        } else {
            PlayerId::P2
        };
        let second_player = first_player.opponent();

        state.active_player = first_player;
        state.phase = GamePhase::Mulligan;
        state.turn_number = 0;

        state.event_queue.push(GameEvent::GameStarted {
            seed,
            first_player,
        });

        let mut card_effects = HashMap::new();
        card_effects.insert(
            TOWER_POKE_BALL_ID.to_string(),
            CardEffect::CatchEnemyMinion { ball_bonus_pct: 0 },
        );
        card_effects.insert(
            TOWER_ULTRA_BALL_ID.to_string(),
            CardEffect::CatchEnemyMinion { ball_bonus_pct: 25 },
        );
        let mut engine = Self {
            state,
            card_defs,
            deathrattles: HashMap::new(),
            card_effects,
            secret_behaviors: HashMap::new(),
            next_reaction: 0,
        };

        // First player draws 3 cards; second player draws 4 cards.
        for _ in 0..3 {
            engine.draw_card(first_player);
        }
        for _ in 0..4 {
            engine.draw_card(second_player);
        }

        if !modifiers.is_empty() {
            engine.apply_starting_passives(PlayerId::P1, modifiers.p1);
            engine.apply_starting_passives(PlayerId::P2, modifiers.p2);
        }

        Ok(engine)
    }

    fn apply_starting_passives(&mut self, player: PlayerId, passives: Vec<PassiveEffect>) {
        self.state.player_mut(player).active_passives = passives.clone();
        for passive in passives {
            match passive {
                PassiveEffect::StartingArmor { amount } => {
                    self.state.player_mut(player).hero.armor =
                        self.state.player(player).hero.armor.saturating_add(amount);
                }
                PassiveEffect::StartingMaxHp { amount } => {
                    let hero = &mut self.state.player_mut(player).hero;
                    hero.max_hp = (hero.max_hp + amount).max(1);
                    hero.hp = (hero.hp + amount).max(1);
                }
                PassiveEffect::StartingTypeBurstCharges { extra } => {
                    let hero = &mut self.state.player_mut(player).hero;
                    hero.type_burst_charges = hero.type_burst_charges.saturating_add(extra);
                }
                PassiveEffect::StartingExtraMana { extra } => {
                    let p = self.state.player_mut(player);
                    p.max_mana = p.max_mana.saturating_add(extra).min(MAX_MANA);
                }
                PassiveEffect::StartingWeapon {
                    card_id,
                    attack,
                    durability,
                } => {
                    let entity_id = self.state.alloc_entity_id();
                    let pokemon_type = self
                        .card_defs
                        .get(&card_id)
                        .map(|d| d.pokemon_type)
                        .unwrap_or_else(|| self.state.player(player).hero.primary_type);
                    let weapon = WeaponState {
                        entity_id,
                        card_id: card_id.clone(),
                        pokemon_type,
                        attack: attack.max(0),
                        durability: durability.max(1),
                        keywords: Vec::new(),
                    };
                    self.state.player_mut(player).hero.weapon = Some(weapon);
                    self.state.event_queue.push(GameEvent::WeaponEquipped {
                        player,
                        entity_id,
                        card_id,
                    });
                }
                PassiveEffect::StartingTokenMinion { card_id } => {
                    let _ = self.summon_token(player, &card_id);
                }
                PassiveEffect::WildTowerEncounter {
                    card_id,
                    shiny,
                    max_attack,
                    max_health,
                } => {
                    if let Ok(wild_eid) = self.summon_token(player, &card_id) {
                        if let Some(m) = self
                            .state
                            .player_mut(player)
                            .board
                            .iter_mut()
                            .find(|m| m.entity_id == wild_eid)
                        {
                            m.finish = if shiny {
                                CardFinish::Golden
                            } else {
                                CardFinish::Normal
                            };
                            m.attack = m.attack.min(max_attack).max(1);
                            let capped_hp = m.max_health.min(max_health).max(2);
                            m.max_health = capped_hp;
                            m.health = capped_hp;
                        }
                        self.state.wild_entity_ids.push(wild_eid);
                    }
                }
                PassiveEffect::PermanentInverseRoom => {
                    self.state.inverse_type_turns = 255;
                }
                _ => {}
            }
        }
    }

    fn apply_post_mulligan_passives(&mut self) {
        for pid in [PlayerId::P1, PlayerId::P2] {
            let bonus_draws =
                passive_bonus_card_draw_turn1(&self.state.player(pid).active_passives);
            for _ in 0..bonus_draws {
                self.draw_card(pid);
            }

            let catch_balls: Vec<String> = self
                .state
                .player(pid)
                .active_passives
                .iter()
                .filter_map(|p| match p {
                    PassiveEffect::StartingCatchBall { ball_card_id } => Some(ball_card_id.clone()),
                    _ => None,
                })
                .collect();
            for ball_id in catch_balls {
                let cost = self.card_defs.get(&ball_id).map(|d| d.cost).unwrap_or(1);
                let entity_id = self.state.alloc_entity_id();
                if self.state.player(pid).hand.len() < MAX_HAND_SIZE {
                    self.state.player_mut(pid).hand.push(CardInstance {
                        entity_id,
                        card_id: ball_id.clone(),
                        finish: CardFinish::Normal,
                        cost,
                        owner: pid,
                    });
                    self.state.event_queue.push(GameEvent::CardDrawn {
                        player: pid,
                        entity_id,
                        card_id: ball_id,
                    });
                }
            }

            let bonus_legendaries: Vec<u8> = self
                .state
                .player(pid)
                .active_passives
                .iter()
                .filter_map(|p| match p {
                    PassiveEffect::StartingBonusLegendary { cost_reduction } => {
                        Some(*cost_reduction)
                    }
                    _ => None,
                })
                .collect();
            if bonus_legendaries.is_empty() {
                continue;
            }
            let hero_class = self.state.player(pid).hero.class;
            let mut candidates: Vec<(String, u8)> = self
                .card_defs
                .values()
                .filter(|d| {
                    d.collectible
                        && d.rarity == Rarity::Legendary
                        && (d.class == Some(hero_class) || d.class.is_none())
                })
                .map(|d| (d.id.clone(), d.cost))
                .collect();
            candidates.sort_by(|a, b| a.0.cmp(&b.0));
            if candidates.is_empty() {
                continue;
            }
            for cost_reduction in bonus_legendaries {
                let idx = self.state.rng.gen_range_usize(0..candidates.len());
                let (card_id, base_cost) = candidates[idx].clone();
                let cost = base_cost.saturating_sub(cost_reduction);
                let entity_id = self.state.alloc_entity_id();
                if self.state.player(pid).hand.len() < MAX_HAND_SIZE {
                    self.state.player_mut(pid).hand.push(CardInstance {
                        entity_id,
                        card_id: card_id.clone(),
                        finish: CardFinish::Golden,
                        cost,
                        owner: pid,
                    });
                    self.state.event_queue.push(GameEvent::CardDrawn {
                        player: pid,
                        entity_id,
                        card_id,
                    });
                } else {
                    self.state
                        .event_queue
                        .push(GameEvent::CardBurned { player: pid, card_id });
                }
            }
        }
    }

    /// Registers or replaces a `CardDef` in the engine's card registry.
    pub fn register_card_def(&mut self, def: CardDef) {
        self.card_defs.insert(def.id.clone(), def);
    }

    /// Looks up a registered `CardDef` by ID.
    pub fn card_def(&self, card_id: &str) -> Option<&CardDef> {
        self.card_defs.get(card_id)
    }

    /// Registers an executable `DeathrattleEffect` for a given `card_id`.
    pub fn register_deathrattle(&mut self, card_id: impl Into<String>, effect: DeathrattleEffect) {
        self.deathrattles.insert(card_id.into(), effect);
    }

    /// Registers an executable `CardEffect` (Battlecry, Spell, Combo, Choose One, Discover, etc.)
    /// for a given `card_id`.
    pub fn register_card_effect(&mut self, card_id: impl Into<String>, effect: CardEffect) {
        self.card_effects.insert(card_id.into(), effect);
    }

    /// Registers an executable [`SecretBehavior`] (Counterspell, ExplosiveTrap, Vaporize,
    /// Misdirection, or Custom) for a given `card_id`.
    pub fn register_secret_behavior(&mut self, card_id: impl Into<String>, behavior: SecretBehavior) {
        self.secret_behaviors.insert(card_id.into(), behavior);
    }

    /// Looks up an executable `CardEffect` for `card_id`, checking custom registrations first
    /// and falling back to `CardDatabase::standard_core()`.
    pub fn card_effect(&self, card_id: &str) -> Option<CardEffect> {
        if let Some(effect) = self.card_effects.get(card_id) {
            return Some(effect.clone());
        }
        CardDatabase::standard_core()
            .get(card_id)
            .map(|entry| entry.effect.clone())
    }

    /// Looks up an executable [`SecretBehavior`] for `card_id`, checking custom registrations
    /// first and falling back to `CardDatabase::standard_core()` Secret definitions.
    pub fn secret_behavior(&self, card_id: &str) -> Option<SecretBehavior> {
        if let Some(behavior) = self.secret_behaviors.get(card_id) {
            return Some(behavior.clone());
        }
        if let Some(CardEffect::Secret {
            trigger,
            on_trigger,
        }) = self.card_effect(card_id)
        {
            return Some(match *on_trigger {
                CardEffect::CounterSpell => SecretBehavior::Counterspell,
                CardEffect::ExplosiveTrap { damage } => SecretBehavior::ExplosiveTrap { damage },
                CardEffect::RedirectAttack => SecretBehavior::Misdirection,
                other => SecretBehavior::Custom {
                    trigger,
                    effect: other,
                },
            });
        }
        None
    }

    /// Convenience wrapper for submitting a mulligan decision.
    pub fn submit_mulligan(
        &mut self,
        player: PlayerId,
        replace_indices: Vec<usize>,
    ) -> Result<(), EngineError> {
        self.apply_action(GameAction::Mulligan {
            player,
            replace_indices,
        })
    }

    /// Applies an authoritative `GameAction`.
    ///
    /// Guarantees that any `Err(EngineError)` leaves `self.state` completely untouched.
    pub fn apply_action(&mut self, action: GameAction) -> Result<(), EngineError> {
        // Concede is valid in Mulligan or Main, invalid once GameOver.
        if let GameAction::Concede { player } = action {
            if matches!(self.state.phase, GamePhase::GameOver { .. }) {
                return Err(EngineError::GameAlreadyOver);
            }
            let winner = Some(player.opponent());
            self.state.phase = GamePhase::GameOver { winner };
            self.state.event_queue.push(GameEvent::GameEnded { winner });
            return Ok(());
        }

        if matches!(self.state.phase, GamePhase::GameOver { .. }) {
            return Err(EngineError::GameAlreadyOver);
        }

        self.next_reaction = self.state.event_queue.len();
        self.dispatch(action)?;
        self.resolve_reactions();
        Ok(())
    }

    fn dispatch(&mut self, action: GameAction) -> Result<(), EngineError> {
        match action {
            GameAction::Mulligan {
                player,
                replace_indices,
            } => self.handle_mulligan(player, replace_indices),
            GameAction::Evolve {
                player,
                hand_index,
                onto,
                target,
                choose_one_index,
                apply_type_effectiveness,
            } => self.handle_play_card(
                player,
                hand_index,
                target,
                None,
                choose_one_index,
                apply_type_effectiveness,
                Some(onto),
            ),
            GameAction::PlayCard {
                player,
                hand_index,
                target,
                position,
                choose_one_index,
                apply_type_effectiveness,
            } => self.handle_play_card(
                player,
                hand_index,
                target,
                position,
                choose_one_index,
                apply_type_effectiveness,
                None,
            ),
            GameAction::Attack {
                player,
                attacker,
                defender,
                apply_type_effectiveness,
            } => self.handle_attack(player, attacker, defender, apply_type_effectiveness),
            GameAction::UseHeroPower {
                player,
                target,
                apply_type_effectiveness,
            } => self.handle_hero_power(player, target, apply_type_effectiveness),
            GameAction::ActivateTypeGuard { player, target } => {
                self.handle_activate_type_guard(player, target)
            }
            GameAction::ChooseDiscover {
                player,
                choice_index,
            } => self.handle_choose_discover(player, choice_index),
            GameAction::EndTurn { player } => self.handle_end_turn(player),
            GameAction::Concede { .. } => unreachable!("handled above"),
        }
    }

    fn handle_mulligan(
        &mut self,
        player: PlayerId,
        replace_indices: Vec<usize>,
    ) -> Result<(), EngineError> {
        if self.state.phase != GamePhase::Mulligan {
            return Err(EngineError::WrongPhase {
                expected: "Mulligan".to_string(),
                actual: format!("{:?}", self.state.phase),
            });
        }

        let p_state = self.state.player(player);
        if p_state.mulligan_done {
            return Err(EngineError::IllegalAction(format!(
                "{:?} already submitted mulligan",
                player
            )));
        }

        let hand_len = p_state.hand.len();
        let mut seen = HashSet::with_capacity(replace_indices.len());
        for &idx in &replace_indices {
            if idx >= hand_len {
                return Err(EngineError::IllegalAction(format!(
                    "mulligan index {} out of bounds for hand size {}",
                    idx, hand_len
                )));
            }
            if !seen.insert(idx) {
                return Err(EngineError::IllegalAction(format!(
                    "duplicate mulligan index {}",
                    idx
                )));
            }
        }

        // All validation passed; now perform mulligan replacement.
        if !replace_indices.is_empty() {
            let mut kept = Vec::with_capacity(hand_len);
            let mut returned = Vec::with_capacity(replace_indices.len());

            let old_hand = std::mem::take(&mut self.state.player_mut(player).hand);
            for (idx, card) in old_hand.into_iter().enumerate() {
                if seen.contains(&idx) {
                    returned.push(card);
                } else {
                    kept.push(card);
                }
            }
            self.state.player_mut(player).hand = kept;

            // Draw replacements before shuffling returned cards back into the deck.
            let replace_count = returned.len();
            for _ in 0..replace_count {
                if let Some(drawn) = self.state.player_mut(player).deck.pop() {
                    self.state.event_queue.push(GameEvent::CardDrawn {
                        player,
                        entity_id: drawn.entity_id,
                        card_id: drawn.card_id.clone(),
                    });
                    self.state.player_mut(player).hand.push(drawn);
                }
            }

            // Return mulliganed cards to deck and shuffle deterministically.
            let mut deck = std::mem::take(&mut self.state.player_mut(player).deck);
            deck.extend(returned);
            self.state.rng.shuffle(&mut deck);
            self.state.player_mut(player).deck = deck;
        }

        self.state.player_mut(player).mulligan_done = true;

        // Transition to Main phase once both players have submitted mulligan.
        if self.state.player(PlayerId::P1).mulligan_done
            && self.state.player(PlayerId::P2).mulligan_done
        {
            let second_player = self.state.active_player.opponent();
            let coin_id = self.state.alloc_entity_id();
            let coin = CardInstance {
                entity_id: coin_id,
                card_id: THE_COIN_CARD_ID.to_string(),
                finish: CardFinish::Normal,
                cost: 0,
                owner: second_player,
            };
            if self.state.player(second_player).hand.len() < MAX_HAND_SIZE {
                self.state.player_mut(second_player).hand.push(coin);
                self.state.event_queue.push(GameEvent::CardDrawn {
                    player: second_player,
                    entity_id: coin_id,
                    card_id: THE_COIN_CARD_ID.to_string(),
                });
            } else {
                self.state.event_queue.push(GameEvent::CardBurned {
                    player: second_player,
                    card_id: THE_COIN_CARD_ID.to_string(),
                });
            }

            self.state.player_mut(second_player).hero.armor += SECOND_PLAYER_ARMOR;
            self.apply_post_mulligan_passives();

            self.state.phase = GamePhase::Main;
            self.start_turn();
        }

        Ok(())
    }

    fn validate_main_turn(&self, player: PlayerId) -> Result<(), EngineError> {
        if self.state.phase != GamePhase::Main {
            return Err(EngineError::WrongPhase {
                expected: "Main".to_string(),
                actual: format!("{:?}", self.state.phase),
            });
        }
        if self.state.active_player != player {
            return Err(EngineError::NotYourTurn {
                expected: self.state.active_player,
                actual: player,
            });
        }
        if self.state.pending_discover.is_some() {
            return Err(EngineError::IllegalAction(
                "must resolve pending Discover choice first".to_string(),
            ));
        }
        Ok(())
    }

    fn start_turn(&mut self) {
        self.state.turn_number += 1;
        let player = self.state.active_player;
        let turn_number = self.state.turn_number;

        let max_mana = {
            let p = self.state.player_mut(player);
            p.max_mana = (p.max_mana + 1).min(MAX_MANA);
            refresh_overload_on_turn_start(p);
            p.cards_played_this_turn = 0;
            p.spells_cast_this_turn = 0;
            p.minions_summoned_this_turn = 0;
            p.hero.hero_power_used = false;
            p.hero.attacks_this_turn = 0;
            p.hero.temp_attack = 0;
            if passive_has_turn_start_type_recharge(&p.active_passives)
                && p.hero.type_burst_charges < 5
            {
                p.hero.type_burst_charges += 1;
            }
            for minion in &mut p.board {
                minion.summoning_sick = false;
                minion.attacks_this_turn = 0;
                minion.type_guard = false;
            }
            p.max_mana
        };

        self.state.event_queue.push(GameEvent::TurnStarted {
            player,
            turn_number,
            max_mana,
        });

        self.draw_card(player);
        self.resolve_deaths();
    }

    /// Draws one card for `player`, applying the 10-card overdraw burn cap or empty-deck Fatigue.
    pub fn draw_card(&mut self, player: PlayerId) {
        if let Some(card) = self.state.player_mut(player).deck.pop() {
            if self.state.player(player).hand.len() >= MAX_HAND_SIZE {
                self.state.event_queue.push(GameEvent::CardBurned {
                    player,
                    card_id: card.card_id,
                });
            } else {
                self.state.event_queue.push(GameEvent::CardDrawn {
                    player,
                    entity_id: card.entity_id,
                    card_id: card.card_id.clone(),
                });
                self.state.player_mut(player).hand.push(card);
            }
        } else {
            let fatigue_count = {
                let p = self.state.player_mut(player);
                p.fatigue_counter += 1;
                p.fatigue_counter
            };
            let amount = fatigue_count as i32;
            self.state.event_queue.push(GameEvent::FatigueDamage {
                player,
                amount,
                fatigue_count,
            });
            self.apply_damage_to_hero(None, player, amount, None);
        }
    }

    fn handle_end_turn(&mut self, player: PlayerId) -> Result<(), EngineError> {
        self.validate_main_turn(player)?;

        self.fire_triggers(player, TriggerEvent::EndOfYourTurn, None);
        self.resolve_reactions();
        if matches!(self.state.phase, GamePhase::GameOver { .. }) {
            return Ok(());
        }

        let end_turn_heal =
            passive_end_of_turn_hero_heal(&self.state.player(player).active_passives);
        if end_turn_heal > 0 {
            self.apply_healing_to_target(None, TargetRef::Hero(player), end_turn_heal);
        }

        let hand_discount =
            passive_end_of_turn_hand_discount(&self.state.player(player).active_passives);
        if hand_discount > 0 {
            let discountable: Vec<usize> = self
                .state
                .player(player)
                .hand
                .iter()
                .enumerate()
                .filter_map(|(idx, c)| if c.cost > 0 { Some(idx) } else { None })
                .collect();
            if !discountable.is_empty() {
                let pick = self.state.rng.gen_range_usize(0..discountable.len());
                let hand_idx = discountable[pick];
                let card = &mut self.state.player_mut(player).hand[hand_idx];
                card.cost = card.cost.saturating_sub(hand_discount);
            }
        }

        // End-of-turn Pokemon status ticks (Burn, Toxic) and turn countdowns (Sleep, Confuse).
        process_status_effects_at_turn_end(&mut self.state, player);
        self.resolve_deaths();
        self.resolve_reactions();
        if matches!(self.state.phase, GamePhase::GameOver { .. }) {
            return Ok(());
        }

        // Hearthstone freeze expiration: frozen characters that could have attacked and did not
        // thaw at the end of their controller's turn.
        thaw_frozen_characters_with_events(&mut self.state, player);
        self.state.player_mut(player).hero.temp_attack = 0;
        let permanent_inverse = passive_has_permanent_inverse_room(
            &self.state.player(PlayerId::P1).active_passives,
        ) || passive_has_permanent_inverse_room(
            &self.state.player(PlayerId::P2).active_passives,
        );
        if permanent_inverse {
            self.state.inverse_type_turns = 255;
        } else {
            self.state.inverse_type_turns = self.state.inverse_type_turns.saturating_sub(1);
        }

        self.state.event_queue.push(GameEvent::TurnEnded {
            player,
            turn_number: self.state.turn_number,
        });

        self.resolve_deaths();
        if matches!(self.state.phase, GamePhase::GameOver { .. }) {
            return Ok(());
        }

        self.state.active_player = player.opponent();
        self.start_turn();
        Ok(())
    }

    /// Effective mana cost to play `card` from hand, applying `FirstCardCostReduction`
    /// (e.g. Choice Scarf) to the first card played each turn.
    pub fn effective_card_cost(&self, player: PlayerId, card: &CardInstance) -> u8 {
        let p = self.state.player(player);
        let discount = if p.cards_played_this_turn == 0 {
            passive_first_card_cost_reduction(&p.active_passives)
        } else {
            0
        };
        card.cost.saturating_sub(discount)
    }

    /// Mana needed to play `card` onto `onto`: the earlier stage pays for its own part,
    /// minus any `EvolveBonus` passive discount (e.g. Rare Candy).
    pub fn evolve_cost(&self, card: &CardInstance, onto: &MinionInstance) -> u8 {
        let paid = self.card_defs.get(&onto.card_id).map_or(0, |def| def.cost);
        let (cost_reduction, _, _) =
            passive_evolve_bonus(&self.state.player(card.owner).active_passives);
        let first_discount = if self.state.player(card.owner).cards_played_this_turn == 0 {
            passive_first_card_cost_reduction(&self.state.player(card.owner).active_passives)
        } else {
            0
        };
        card.cost
            .saturating_sub(paid)
            .saturating_sub(cost_reduction)
            .saturating_sub(first_discount)
    }

    /// True when `def` is the next stage of the species on the board.
    pub fn can_evolve(&self, def: &CardDef, onto: &MinionInstance) -> bool {
        def.kind == CardKind::Minion
            && evolves_from(def.dex_id).is_some()
            && evolves_from(def.dex_id)
                == self.card_defs.get(&onto.card_id).map(|base| base.dex_id)
    }

    pub fn card_trigger(&self, card_id: &str) -> Option<&'static CardTrigger> {
        CardDatabase::standard_core().get(card_id)?.trigger.as_ref()
    }

    pub fn card_synergy(&self, card_id: &str) -> Option<&'static Synergy> {
        CardDatabase::standard_core().get(card_id)?.synergy.as_ref()
    }

    /// Fires every matching ongoing ability of `owner`, oldest minion first.
    fn fire_triggers(&mut self, owner: PlayerId, on: TriggerEvent, except: Option<EntityId>) {
        let mut ready: Vec<(u64, EntityId)> = self
            .state
            .player(owner)
            .board
            .iter()
            .filter(|m| Some(m.entity_id) != except)
            .map(|m| (m.summon_seq, m.entity_id))
            .collect();
        ready.sort_unstable();
        for (_, entity_id) in ready {
            self.fire_trigger(owner, entity_id, on);
        }
    }

    fn fire_trigger(&mut self, owner: PlayerId, entity_id: EntityId, on: TriggerEvent) {
        if matches!(self.state.phase, GamePhase::GameOver { .. }) {
            return;
        }
        let board = &self.state.player(owner).board;
        let Some(minion) = board
            .iter()
            .find(|m| m.entity_id == entity_id && !m.silenced && !m.is_asleep() && m.health > 0)
        else {
            return;
        };
        let card_id = minion.card_id.clone();
        let runtime_keywords = minion.keywords.clone();
        let Some(trigger) = self.card_trigger(&card_id).filter(|t| t.on == on) else {
            return;
        };
        let Some(def) = self.card_defs.get(&card_id).cloned() else {
            return;
        };
        self.state.event_queue.push(GameEvent::AbilityTriggered { owner, entity_id, card_id });
        let source = Some(TargetRef::Minion(entity_id));
        match &trigger.effect {
            TriggerEffect::BuffSelf { attack, health } => {
                let board = &mut self.state.player_mut(owner).board;
                if let Some(minion) = board.iter_mut().find(|m| m.entity_id == entity_id) {
                    adjust_minion_attack_with_burn(minion, *attack);
                    minion.health += health;
                    minion.max_health += health;
                }
            }
            TriggerEffect::DamageRandomEnemy { amount } => {
                let opponent = owner.opponent();
                let mut targets = vec![TargetRef::Hero(opponent)];
                targets.extend(
                    self.state
                        .player(opponent)
                        .board
                        .iter()
                        .filter(|m| m.health > 0)
                        .map(|m| TargetRef::Minion(m.entity_id)),
                );
                let picked = self.state.rng.gen_range_usize(0..targets.len());
                let mods = DamageModifiers::from_keywords(&runtime_keywords, Some(owner), true);
                apply_damage(&mut self.state, source, targets[picked], *amount, None, mods);
            }
            TriggerEffect::Card(effect) => {
                self.execute_engine_effect(owner, source, &def, effect, None, 0, false, false, None);
            }
        }
        self.resolve_deaths();
    }

    /// Answers the damage and deaths of the current action with ongoing abilities. Abilities can set
    /// each other off, so the number of answers per action is capped.
    fn resolve_reactions(&mut self) {
        const MAX_REACTIONS: usize = 40;
        for _ in 0..MAX_REACTIONS {
            let answered = loop {
                let Some(event) = self.state.event_queue.get(self.next_reaction) else {
                    return;
                };
                self.next_reaction += 1;
                match *event {
                    GameEvent::DamageDealt { target: TargetRef::Minion(id), amount, .. }
                        if amount > 0 =>
                    {
                        break (id, None);
                    }
                    GameEvent::MinionDied { owner, entity_id, .. } => {
                        break (entity_id, Some(owner));
                    }
                    _ => {}
                }
            };
            match answered {
                (dead, Some(owner)) => {
                    self.fire_triggers(owner, TriggerEvent::FriendlyDies, Some(dead));
                }
                (hurt, None) => {
                    for owner in [PlayerId::P1, PlayerId::P2] {
                        self.fire_trigger(owner, hurt, TriggerEvent::ThisTakesDamage);
                    }
                }
            }
        }
        self.next_reaction = self.state.event_queue.len();
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_play_card(
        &mut self,
        player: PlayerId,
        hand_index: usize,
        target: Option<TargetRef>,
        position: Option<usize>,
        choose_one_index: Option<usize>,
        apply_type_effectiveness: bool,
        onto: Option<EntityId>,
    ) -> Result<(), EngineError> {
        self.validate_main_turn(player)?;

        let p_state = self.state.player(player);
        let card = p_state.hand.get(hand_index).ok_or_else(|| {
            EngineError::IllegalAction(format!(
                "hand index {} out of bounds for hand size {}",
                hand_index,
                p_state.hand.len()
            ))
        })?;
        let def = self
            .card_defs
            .get(&card.card_id)
            .ok_or_else(|| EngineError::CardNotFound(card.card_id.clone()))?
            .clone();

        let earlier_stage = match onto {
            None => None,
            Some(entity_id) => {
                let slot = p_state
                    .board
                    .iter()
                    .position(|m| m.entity_id == entity_id && self.can_evolve(&def, m))
                    .ok_or_else(|| {
                        EngineError::IllegalAction(format!("{} cannot evolve from that minion", def.id))
                    })?;
                Some((slot, p_state.board[slot].clone()))
            }
        };
        let cost = earlier_stage
            .as_ref()
            .map_or_else(|| self.effective_card_cost(player, card), |(_, m)| self.evolve_cost(card, m));

        if p_state.mana < cost {
            return Err(EngineError::InsufficientMana {
                required: cost,
                available: p_state.mana,
            });
        }

        if apply_type_effectiveness {
            ensure_type_burst_available(&self.state, player)?;
        }

        let is_choose_one = def.keywords.contains(&Keyword::ChooseOne);
        let resolved_choose_one = validate_choose_one_index(is_choose_one, choose_one_index)?;

        // Validate kind-specific constraints BEFORE mutating state.
        match def.kind {
            CardKind::Minion => {
                if onto.is_none() && p_state.board.len() >= MAX_BOARD_SIZE {
                    return Err(EngineError::BoardFull);
                }
                if let Some(pos) = position {
                    if pos > p_state.board.len() {
                        return Err(EngineError::IllegalAction(format!(
                            "board position {} out of bounds for board size {}",
                            pos,
                            p_state.board.len()
                        )));
                    }
                }
            }
            CardKind::Secret => {
                if p_state.secrets.len() >= MAX_SECRETS {
                    return Err(EngineError::IllegalAction(
                        "maximum 5 secrets already active".to_string(),
                    ));
                }
                if p_state.secrets.iter().any(|s| s.card_id == def.id) {
                    return Err(EngineError::IllegalAction(format!(
                        "secret {} is already active",
                        def.id
                    )));
                }
            }
            CardKind::Spell | CardKind::Weapon => {
                if let Some(t) = target {
                    self.validate_target_exists_and_targetable(player, t)?;
                }
            }
        }

        if let Some(t) = target {
            self.validate_target_exists_and_targetable(player, t)?;
            let allowed = self.card_targets(player, &def, resolved_choose_one);
            if allowed.is_some_and(|list| !list.contains(&t)) {
                return Err(EngineError::InvalidTarget(format!("{} cannot target that", def.id)));
            }
        } else if def.kind == CardKind::Spell {
            if let Some(allowed) = self.card_targets(player, &def, resolved_choose_one) {
                if allowed.is_empty() {
                    return Err(EngineError::InvalidTarget(format!(
                        "{} has no valid targets",
                        def.id
                    )));
                }
                return Err(EngineError::InvalidTarget(format!(
                    "{} requires a valid target",
                    def.id
                )));
            }
        }

        // --- All validations passed; begin state mutation ---
        let cards_played_before = self.state.player(player).cards_played_this_turn;
        let was_combo_active = is_combo_active(cards_played_before);

        let played_card = self.state.player_mut(player).hand.remove(hand_index);
        {
            let p = self.state.player_mut(player);
            p.mana -= cost;
            p.cards_played_this_turn += 1;
            if !matches!(def.kind, CardKind::Spell | CardKind::Secret) {
                apply_overload(p, def.overload);
            }
        }

        // Consume Type Effectiveness burst charge once on cast/play (even if Counterspelled!).
        let type_burst_charges_remaining = if apply_type_effectiveness {
            Some(consume_type_burst_charge(&mut self.state, player)?)
        } else {
            None
        };

        self.state.event_queue.push(GameEvent::CardPlayed {
            player,
            entity_id: played_card.entity_id,
            card_id: played_card.card_id.clone(),
            cost_paid: cost,
            type_burst_used: apply_type_effectiveness,
        });

        match def.kind {
            CardKind::Minion => {
                self.state.player_mut(player).battle_stats.minions_played = self
                    .state
                    .player(player)
                    .battle_stats
                    .minions_played
                    .saturating_add(1);
                let summon_seq = self.state.alloc_summon_seq();
                let (gold_atk, gold_hp) = if played_card.finish == CardFinish::Golden
                    && earlier_stage.is_none()
                {
                    passive_golden_card_stat_bonus(&self.state.player(player).active_passives)
                } else {
                    (0, 0)
                };
                let hp_aura = if earlier_stage.is_none() {
                    passive_friendly_minion_health_bonus(&self.state.player(player).active_passives)
                } else {
                    0
                };
                let health = (def.health.unwrap_or(1) + gold_hp + hp_aura).max(1);
                let atk_aura = if earlier_stage.is_none() {
                    passive_friendly_minion_attack_bonus(&self.state.player(player).active_passives)
                } else {
                    0
                };
                let attack = (def.attack.unwrap_or(0) + atk_aura + gold_atk).max(0);
                let mut keywords = def.keywords.clone();
                let mut divine_shield = keywords.contains(&Keyword::DivineShield);
                let stealth = keywords.contains(&Keyword::Stealth);
                if earlier_stage.is_none() {
                    self.state.player_mut(player).minions_summoned_this_turn = self
                        .state
                        .player(player)
                        .minions_summoned_this_turn
                        .saturating_add(1);
                    if self.state.player(player).minions_summoned_this_turn == 1
                        && passive_has_minion_summon_divine_shield(
                            &self.state.player(player).active_passives,
                        )
                        && !divine_shield
                    {
                        divine_shield = true;
                        if !keywords.contains(&Keyword::DivineShield) {
                            keywords.push(Keyword::DivineShield);
                        }
                    }
                }

                let minion = MinionInstance {
                    entity_id: played_card.entity_id,
                    card_id: played_card.card_id.clone(),
                    owner: player,
                    finish: played_card.finish,
                    pokemon_type: def.pokemon_type,
                    attack,
                    health,
                    max_health: health,
                    keywords,
                    spell_damage: def.spell_damage,
                    divine_shield,
                    stealth,
                    frozen: false,
                    status: None,
                    confused_turns: 0,
                    silenced: false,
                    summoning_sick: true,
                    attacks_this_turn: 0,
                    type_guard: false,
                    summon_seq,
                };

                let entity_id = if let Some((slot, before)) = &earlier_stage {
                    self.state
                        .player_mut(player)
                        .battle_stats
                        .evolutions_performed = self
                        .state
                        .player(player)
                        .battle_stats
                        .evolutions_performed
                        .saturating_add(1);
                    let mut evolved = self.evolved_minion(minion, before);
                    let has_mega_ring = passive_has_evolve_rush_draw(
                        &self.state.player(player).active_passives,
                    );
                    if has_mega_ring && !evolved.keywords.contains(&Keyword::Rush) {
                        evolved.keywords.push(Keyword::Rush);
                    }
                    let cured_statuses = active_status_kinds_on_minion(before);
                    let entity_id = evolved.entity_id;
                    self.state.player_mut(player).board[*slot] = evolved;
                    self.state.event_queue.push(GameEvent::MinionEvolved {
                        player,
                        entity_id,
                        from_card_id: before.card_id.clone(),
                        card_id: played_card.card_id.clone(),
                    });
                    for status in cured_statuses {
                        self.state.event_queue.push(GameEvent::StatusCleared {
                            target: TargetRef::Minion(entity_id),
                            status,
                        });
                    }
                    if has_mega_ring {
                        self.draw_card(player);
                    }
                    entity_id
                } else {
                    let pos = position.unwrap_or(self.state.player(player).board.len());
                    self.state.player_mut(player).board.insert(pos, minion);
                    self.state.event_queue.push(GameEvent::MinionSummoned {
                        player,
                        entity_id: played_card.entity_id,
                        card_id: played_card.card_id.clone(),
                        position: pos,
                        summon_seq,
                    });
                    played_card.entity_id
                };

                self.find_next_stage(player, def.dex_id);

                // Battlecry / Combo / Choose One / Discover trigger ONLY when played from hand
                // (never when summoned by `summon_token` or other effects).
                let has_play_trigger = def.keywords.contains(&Keyword::Battlecry)
                    || def.keywords.contains(&Keyword::Combo)
                    || def.keywords.contains(&Keyword::ChooseOne)
                    || def.keywords.contains(&Keyword::Discover);
                let has_double_bc =
                    passive_has_double_battlecry(&self.state.player(player).active_passives);
                if has_play_trigger {
                    if let Some(effect) = self.card_effect(&played_card.card_id) {
                        let repeat_bc = has_double_bc && !effect_contains_discover(&effect);
                        let trigger_times = if repeat_bc { 2 } else { 1 };
                        for i in 0..trigger_times {
                            if i > 0 {
                                self.resolve_deaths();
                                if matches!(self.state.phase, GamePhase::GameOver { .. }) {
                                    break;
                                }
                            }
                            self.execute_engine_effect(
                                player,
                                Some(TargetRef::Minion(entity_id)),
                                &def,
                                &effect,
                                target,
                                resolved_choose_one,
                                was_combo_active,
                                false,
                                if i == 0 {
                                    type_burst_charges_remaining
                                } else {
                                    None
                                },
                            );
                        }
                    }
                }

                if let Some(synergy) = self.card_synergy(&played_card.card_id) {
                    let has_ally = self
                        .state
                        .player(player)
                        .board
                        .iter()
                        .any(|m| m.entity_id != entity_id && m.pokemon_type == synergy.pokemon_type);
                    if has_ally {
                        let repeat_syn =
                            has_double_bc && !effect_contains_discover(&synergy.effect);
                        let syn_times = if repeat_syn { 2 } else { 1 };
                        for i in 0..syn_times {
                            if i > 0 {
                                self.resolve_deaths();
                                if matches!(self.state.phase, GamePhase::GameOver { .. }) {
                                    break;
                                }
                            }
                            self.execute_engine_effect(
                                player,
                                Some(TargetRef::Minion(entity_id)),
                                &def,
                                &synergy.effect,
                                target,
                                0,
                                was_combo_active,
                                false,
                                None,
                            );
                        }
                    }
                }

                // Trigger opponent's OnEnemyPlayMinion secrets (only on opponent's turn).
                self.trigger_opponent_minion_secrets(player, entity_id);
                self.resolve_deaths();
                if onto.is_some() {
                    self.fire_triggers(player, TriggerEvent::YouEvolve, Some(entity_id));
                }
                self.fire_triggers(player, TriggerEvent::YouPlay(def.pokemon_type), Some(entity_id));
            }
            CardKind::Weapon => {
                if let Some(old_weapon) = self.state.player_mut(player).hero.weapon.take() {
                    self.state.event_queue.push(GameEvent::WeaponDestroyed {
                        player,
                        entity_id: old_weapon.entity_id,
                        card_id: old_weapon.card_id,
                    });
                }
                let weapon = WeaponState {
                    entity_id: played_card.entity_id,
                    card_id: played_card.card_id.clone(),
                    pokemon_type: def.pokemon_type,
                    attack: def.attack.unwrap_or(1).max(0),
                    durability: def.health.unwrap_or(1).max(1) as u32,
                    keywords: def.keywords.clone(),
                };
                self.state.player_mut(player).hero.weapon = Some(weapon);
                self.state.player_mut(player).battle_stats.weapons_equipped = self
                    .state
                    .player(player)
                    .battle_stats
                    .weapons_equipped
                    .saturating_add(1);
                self.state.event_queue.push(GameEvent::WeaponEquipped {
                    player,
                    entity_id: played_card.entity_id,
                    card_id: played_card.card_id.clone(),
                });

                let has_play_trigger = def.keywords.contains(&Keyword::Battlecry)
                    || def.keywords.contains(&Keyword::Combo)
                    || def.keywords.contains(&Keyword::ChooseOne)
                    || def.keywords.contains(&Keyword::Discover);
                if has_play_trigger {
                    if let Some(effect) = self.card_effect(&played_card.card_id) {
                        if !matches!(effect, CardEffect::EquipWeapon { .. }) {
                            self.execute_engine_effect(
                                player,
                                Some(TargetRef::Hero(player)),
                                &def,
                                &effect,
                                target,
                                resolved_choose_one,
                                was_combo_active,
                                false,
                                type_burst_charges_remaining,
                            );
                        }
                    }
                }
            }
            CardKind::Spell => {
                self.state.player_mut(player).battle_stats.spells_cast = self
                    .state
                    .player(player)
                    .battle_stats
                    .spells_cast
                    .saturating_add(1);
                // Opponent's Counterspell / OnEnemyCastSpell secrets trigger BEFORE spell resolution.
                // Note: Type Effectiveness charge was ALREADY consumed above when cast!
                if self.trigger_opponent_spell_secrets(player, &played_card.card_id) {
                    self.resolve_deaths();
                    return Ok(());
                }
                apply_overload(self.state.player_mut(player), def.overload);

                let is_echo_eligible_spell = played_card.card_id != THE_COIN_CARD_ID
                    && played_card.card_id != TOWER_POKE_BALL_ID
                    && played_card.card_id != TOWER_ULTRA_BALL_ID;
                if is_echo_eligible_spell {
                    self.state.player_mut(player).spells_cast_this_turn = self
                        .state
                        .player(player)
                        .spells_cast_this_turn
                        .saturating_add(1);
                }

                if played_card.card_id == THE_COIN_CARD_ID {
                    let p = self.state.player_mut(player);
                    p.mana = (p.mana + 1).min(MAX_MANA);
                } else if let Some(effect) = self.card_effect(&played_card.card_id) {
                    let echo_spell = is_echo_eligible_spell
                        && self.state.player(player).spells_cast_this_turn == 1
                        && passive_has_echo_first_spell(
                            &self.state.player(player).active_passives,
                        )
                        && !effect_contains_discover(&effect);
                    let casts = if echo_spell { 2 } else { 1 };
                    for i in 0..casts {
                        if i > 0 {
                            self.resolve_deaths();
                            if matches!(self.state.phase, GamePhase::GameOver { .. }) {
                                break;
                            }
                        }
                        self.execute_engine_effect(
                            player,
                            Some(TargetRef::Hero(player)),
                            &def,
                            &effect,
                            target,
                            resolved_choose_one,
                            was_combo_active,
                            true,
                            if i == 0 {
                                type_burst_charges_remaining
                            } else {
                                None
                            },
                        );
                    }
                } else if let (Some(base_dmg), Some(tgt)) = (def.attack, target) {
                    let spell_dmg = total_spell_damage(&self.state, player);
                    let mods = DamageModifiers::from_keywords(&def.keywords, Some(player), false);
                    self.deal_typed_damage(
                        player,
                        Some(TargetRef::Hero(player)),
                        tgt,
                        base_dmg,
                        spell_dmg,
                        def.pokemon_type,
                        type_burst_charges_remaining,
                        mods,
                    );
                }
            }
            CardKind::Secret => {
                self.state.player_mut(player).battle_stats.spells_cast = self
                    .state
                    .player(player)
                    .battle_stats
                    .spells_cast
                    .saturating_add(1);
                if self.trigger_opponent_spell_secrets(player, &played_card.card_id) {
                    self.resolve_deaths();
                    return Ok(());
                }
                apply_overload(self.state.player_mut(player), def.overload);
                let play_seq = self.state.alloc_summon_seq();
                self.state.player_mut(player).secrets.push(SecretInstance {
                    entity_id: played_card.entity_id,
                    card_id: played_card.card_id,
                    owner: player,
                    pokemon_type: def.pokemon_type,
                    play_seq,
                });
            }
        }

        self.resolve_deaths();
        if matches!(def.kind, CardKind::Spell | CardKind::Secret) {
            self.fire_triggers(player, TriggerEvent::YouCastSpell, None);
        }
        Ok(())
    }

    /// Playing a Pokemon puts its next stage on top of the deck, unless one is already in hand.
    fn find_next_stage(&mut self, player: PlayerId, dex_id: u16) {
        let is_next = |card: &CardInstance| {
            self.card_defs.get(&card.card_id).is_some_and(|def| {
                def.kind == CardKind::Minion && evolves_from(def.dex_id) == Some(dex_id)
            })
        };
        let me = self.state.player(player);
        if me.hand.iter().any(is_next) {
            return;
        }
        if let Some(index) = me.deck.iter().rposition(is_next) {
            let deck = &mut self.state.player_mut(player).deck;
            let card = deck.remove(index);
            deck.push(card);
        }
    }

    /// Puts the next stage in place of `before`. It keeps the buffs, gains +1/+1, is fully healed and
    /// thawed, and may attack again unless the earlier stage only arrived this turn.
    fn evolved_minion(&self, fresh: MinionInstance, before: &MinionInstance) -> MinionInstance {
        let base = self.card_defs.get(&before.card_id);
        let base_attack = base.and_then(|def| def.attack).unwrap_or(0);
        let base_health = base.and_then(|def| def.health).unwrap_or(1);
        let base_keywords = base.map_or(&[][..], |def| &def.keywords);
        let (_, extra_attack, extra_health) =
            passive_evolve_bonus(&self.state.player(fresh.owner).active_passives);
        let max_health = (fresh.max_health + before.max_health - base_health
            + EVOLVE_BONUS
            + extra_health)
            .max(1);
        let mut keywords = fresh.keywords.clone();
        for keyword in &before.keywords {
            if !base_keywords.contains(keyword) && !keywords.contains(keyword) {
                keywords.push(*keyword);
            }
        }
        let burn_restore = match before.status {
            Some(PrimaryStatus::Burn { attack_penalty }) => attack_penalty,
            _ => 0,
        };
        MinionInstance {
            entity_id: before.entity_id,
            attack: (fresh.attack + (before.attack + burn_restore) - base_attack
                + EVOLVE_BONUS
                + extra_attack)
                .max(0),
            health: max_health,
            max_health,
            keywords,
            divine_shield: fresh.divine_shield || before.divine_shield,
            stealth: fresh.stealth || before.stealth,
            frozen: false,
            status: None,
            confused_turns: 0,
            summoning_sick: before.summoning_sick,
            attacks_this_turn: 0,
            type_guard: before.type_guard,
            summon_seq: before.summon_seq,
            ..fresh
        }
    }

    fn handle_activate_type_guard(
        &mut self,
        player: PlayerId,
        target: TargetRef,
    ) -> Result<(), EngineError> {
        self.validate_main_turn(player)?;
        ensure_type_burst_available(&self.state, player)?;

        let TargetRef::Minion(eid) = target else {
            return Err(EngineError::InvalidTarget(
                "Type Guard can only target a friendly minion".to_string(),
            ));
        };

        let existing = self
            .state
            .player(player)
            .board
            .iter()
            .find(|m| m.entity_id == eid && m.health > 0)
            .ok_or_else(|| {
                EngineError::InvalidTarget(format!(
                    "target {:?} is not an active friendly minion",
                    eid
                ))
            })?;

        if existing.type_guard {
            return Err(EngineError::IllegalAction(
                "minion already has Type Guard active".to_string(),
            ));
        }

        let charges_remaining = consume_type_guard_charge(&mut self.state, player)?;
        if let Some(m) = self
            .state
            .player_mut(player)
            .board
            .iter_mut()
            .find(|m| m.entity_id == eid)
        {
            m.type_guard = true;
        }
        self.state.event_queue.push(GameEvent::TypeGuardActivated {
            player,
            target,
            charges_remaining,
        });
        Ok(())
    }

    fn handle_attack(
        &mut self,
        player: PlayerId,
        attacker: TargetRef,
        defender: TargetRef,
        apply_type_effectiveness: bool,
    ) -> Result<(), EngineError> {
        self.validate_main_turn(player)?;

        if apply_type_effectiveness {
            ensure_type_burst_available(&self.state, player)?;
        }

        // Validate attacker.
        let rush_only = match attacker {
            TargetRef::Minion(eid) => {
                let minion = self
                    .state
                    .player(player)
                    .board
                    .iter()
                    .find(|m| m.entity_id == eid)
                    .ok_or(EngineError::EntityNotFound(eid))?;
                can_minion_attack_now(minion)?
            }
            TargetRef::Hero(h_player) => {
                if h_player != player {
                    return Err(EngineError::IllegalAction(
                        "cannot attack with opponent's hero".to_string(),
                    ));
                }
                let _ = can_hero_attack_now(&self.state.player(player).hero)?;
                false
            }
        };

        // Validate defender (Taunt, Stealth, Rush minion-only).
        validate_attack_target(&self.state, player, rush_only, defender)?;

        // Mainline Pokemon attack-attempt status checks: Paralysis (25% stall) -> Confusion (33% self-hit for 2).
        // Failed attacks consume the minion's attack for the turn without spending Type Burst or triggering Secrets.
        if let TargetRef::Minion(eid) = attacker {
            let (is_paralyzed, is_confused) = self
                .state
                .player(player)
                .board
                .iter()
                .find(|m| m.entity_id == eid)
                .map(|m| (m.is_paralyzed(), m.is_confused()))
                .unwrap_or((false, false));

            if is_paralyzed && self.state.rng.gen_range_usize(0..100) < PARALYZE_STALL_PCT {
                if let Some(m) = self
                    .state
                    .player_mut(player)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    m.attacks_this_turn += 1;
                }
                self.state.event_queue.push(GameEvent::StatusTriggered {
                    target: attacker,
                    status: StatusKind::Paralyze,
                    damage: 0,
                    attack_prevented: true,
                });
                return Ok(());
            }

            if is_confused && self.state.rng.gen_range_usize(0..100) < CONFUSE_SELF_HIT_PCT {
                if let Some(m) = self
                    .state
                    .player_mut(player)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    m.attacks_this_turn += 1;
                }
                let self_hit = apply_damage(
                    &mut self.state,
                    None,
                    attacker,
                    CONFUSE_SELF_DAMAGE,
                    None,
                    DamageModifiers::default(),
                );
                self.state.event_queue.push(GameEvent::StatusTriggered {
                    target: attacker,
                    status: StatusKind::Confuse,
                    damage: self_hit.actual_damage,
                    attack_prevented: true,
                });
                self.resolve_deaths();
                return Ok(());
            }
        }

        // --- All validations passed; resolve combat ---
        let type_burst_charges_remaining = if apply_type_effectiveness {
            Some(consume_type_burst_charge(&mut self.state, player)?)
        } else {
            None
        };

        self.state.event_queue.push(GameEvent::AttackDeclared {
            attacker,
            defender,
            type_burst_used: apply_type_effectiveness,
        });

        match attacker {
            TargetRef::Minion(eid) => {
                if let Some(m) = self
                    .state
                    .player_mut(player)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    m.attacks_this_turn += 1;
                }
            }
            TargetRef::Hero(_) => {
                self.state.player_mut(player).hero.attacks_this_turn += 1;
            }
        }

        // Trigger opponent's attack secrets (ExplosiveTrap, Vaporize, Misdirection, Custom).
        // Secrets trigger ONLY on opponent's turn and in ascending play_seq order.
        let (attack_cancelled, effective_defender) =
            self.trigger_opponent_attack_secrets(player, attacker, defender);

        if attack_cancelled || matches!(self.state.phase, GamePhase::GameOver { .. }) {
            self.resolve_deaths();
            return Ok(());
        }

        // Re-read attacker stats/keywords after any Secret resolution.
        let (atk_value, atk_type, atk_keywords) = match attacker {
            TargetRef::Minion(eid) => {
                let Some(m) = self
                    .state
                    .player(player)
                    .board
                    .iter()
                    .find(|m| m.entity_id == eid && m.health > 0)
                else {
                    self.resolve_deaths();
                    return Ok(());
                };
                let kws = if m.silenced {
                    Vec::new()
                } else {
                    m.keywords.clone()
                };
                (m.attack.max(0), m.pokemon_type, kws)
            }
            TargetRef::Hero(_) => {
                let hero = &self.state.player(player).hero;
                let (w_atk, atk_type, kws) = match hero.weapon.as_ref() {
                    Some(w) if w.durability > 0 => {
                        (w.attack.max(0), w.pokemon_type, w.keywords.clone())
                    }
                    _ => (0, hero.primary_type, Vec::new()),
                };
                let total_atk = w_atk + hero.temp_attack.max(0);
                if total_atk <= 0 {
                    self.resolve_deaths();
                    return Ok(());
                }
                (total_atk, atk_type, kws)
            }
        };

        // Re-read effective defender stats/type/keywords (critical for Misdirection!).
        let (def_counter_attack, def_type, def_keywords, def_owner) = match effective_defender {
            TargetRef::Hero(h_pid) => (
                0,
                self.state.player(h_pid).hero.primary_type,
                Vec::new(),
                h_pid,
            ),
            TargetRef::Minion(def_eid) => {
                let found = [PlayerId::P1, PlayerId::P2].into_iter().find_map(|pid| {
                    self.state
                        .player(pid)
                        .board
                        .iter()
                        .find(|m| m.entity_id == def_eid && m.health > 0)
                        .map(|m| {
                            let kws = if m.silenced {
                                Vec::new()
                            } else {
                                m.keywords.clone()
                            };
                            (m.attack.max(0), m.pokemon_type, kws, pid)
                        })
                });
                let Some(info) = found else {
                    self.resolve_deaths();
                    return Ok(());
                };
                info
            }
        };

        // Attacker deals damage to effective_defender (Heroes are typeless x1; Minions apply
        // Type Burst, Inverse Room, Solid Rock aura, Resist Berry, Type Guard, Weakness Policy).
        let mut atk_mods = if matches!(attacker, TargetRef::Hero(_)) {
            DamageModifiers::from_keywords(&atk_keywords, Some(player), true)
                .with_weapon_status_keywords(&atk_keywords)
        } else {
            DamageModifiers::from_keywords(&atk_keywords, Some(player), true)
        };
        // King's Rock: friendly minion attacks Freeze the defending enemy minion on actual damage.
        if matches!(attacker, TargetRef::Minion(_))
            && matches!(effective_defender, TargetRef::Minion(_))
            && def_owner != player
            && passive_has_kings_rock_freeze(&self.state.player(player).active_passives)
        {
            atk_mods.freeze = true;
        }
        self.deal_typed_damage(
            player,
            Some(attacker),
            effective_defender,
            atk_value,
            0,
            atk_type,
            type_burst_charges_remaining,
            atk_mods,
        );

        // Defender deals counter-damage ONLY if effective_defender is a minion with >0 attack.
        if def_counter_attack > 0 {
            let def_mods = DamageModifiers::from_keywords(&def_keywords, Some(def_owner), true);
            self.deal_typed_damage(
                def_owner,
                Some(effective_defender),
                attacker,
                def_counter_attack,
                0,
                def_type,
                None,
                def_mods,
            );
        }

        // Hero weapon loses 1 durability on attack (destruction handled in resolve_deaths).
        if matches!(attacker, TargetRef::Hero(_)) {
            if let Some(weapon) = self.state.player_mut(player).hero.weapon.as_mut() {
                weapon.durability = weapon.durability.saturating_sub(1);
            }
        }

        self.resolve_deaths();
        Ok(())
    }

    fn handle_hero_power(
        &mut self,
        player: PlayerId,
        target: Option<TargetRef>,
        apply_type_effectiveness: bool,
    ) -> Result<(), EngineError> {
        self.validate_main_turn(player)?;

        let p_state = self.state.player(player);
        if p_state.hero.hero_power_used {
            return Err(EngineError::IllegalAction(
                "hero power already used this turn".to_string(),
            ));
        }
        if p_state.mana < HERO_POWER_COST {
            return Err(EngineError::InsufficientMana {
                required: HERO_POWER_COST,
                available: p_state.mana,
            });
        }
        if apply_type_effectiveness && p_state.hero.type_burst_charges == 0 {
            return Err(EngineError::NoTypeBurstCharges);
        }

        let class = p_state.hero.class;
        let primary_type = p_state.hero.primary_type;

        // Validate class-specific requirements before mutating state.
        match class {
            HeroClass::Esper | HeroClass::Fairy => {
                let t = target.ok_or_else(|| {
                    EngineError::InvalidTarget("hero power requires a target".to_string())
                })?;
                self.validate_target_exists_and_targetable(player, t)?;
            }
            HeroClass::Electric => {
                if p_state.board.len() >= MAX_BOARD_SIZE {
                    return Err(EngineError::BoardFull);
                }
            }
            HeroClass::Water => {
                if p_state.board.len() >= MAX_BOARD_SIZE {
                    return Err(EngineError::BoardFull);
                }
                let has_available_totem = WATER_TOTEM_IDS
                    .iter()
                    .any(|tid| !p_state.board.iter().any(|m| m.card_id == *tid));
                if !has_available_totem {
                    return Err(EngineError::IllegalAction(
                        "all 4 Water Totems are already on the board".to_string(),
                    ));
                }
            }
            HeroClass::SteelRock
            | HeroClass::Fire
            | HeroClass::DarkPoison
            | HeroClass::Ghost
            | HeroClass::Grass => {}
        }

        // --- All validations passed; execute hero power ---
        {
            let p = self.state.player_mut(player);
            p.mana -= HERO_POWER_COST;
            p.hero.hero_power_used = true;
        }

        let type_burst_charges_remaining = if apply_type_effectiveness {
            Some(consume_type_burst_charge(&mut self.state, player)?)
        } else {
            None
        };

        self.state.player_mut(player).battle_stats.hero_powers_used = self
            .state
            .player(player)
            .battle_stats
            .hero_powers_used
            .saturating_add(1);
        self.state.event_queue.push(GameEvent::HeroPowerUsed {
            player,
            target,
            type_burst_used: apply_type_effectiveness,
        });

        let hp_bonus = passive_hero_power_bonus_damage(&self.state.player(player).active_passives);
        match class {
            HeroClass::Esper => {
                let tgt = target.expect("validated target");
                self.deal_typed_damage(
                    player,
                    Some(TargetRef::Hero(player)),
                    tgt,
                    1 + hp_bonus,
                    0,
                    primary_type,
                    type_burst_charges_remaining,
                    DamageModifiers {
                        source_owner: Some(player),
                        ..DamageModifiers::default()
                    },
                );
            }
            HeroClass::SteelRock => {
                let p = self.state.player_mut(player);
                p.hero.armor += 2;
                p.battle_stats.armor_gained = p.battle_stats.armor_gained.saturating_add(2);
            }
            HeroClass::Fire => {
                let opp = player.opponent();
                // Heroes are defensively typeless (always x1).
                apply_damage(
                    &mut self.state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Hero(opp),
                    2 + hp_bonus,
                    None,
                    DamageModifiers {
                        source_owner: Some(player),
                        ..DamageModifiers::default()
                    },
                );
            }
            HeroClass::Electric => {
                self.summon_token(player, TOKEN_PICHU_ID)?;
            }
            HeroClass::Fairy => {
                let tgt = target.expect("validated target");
                self.apply_healing_to_target(Some(TargetRef::Hero(player)), tgt, 2);
            }
            HeroClass::DarkPoison => {
                if let Some(old_weapon) = self.state.player_mut(player).hero.weapon.take() {
                    self.state.event_queue.push(GameEvent::WeaponDestroyed {
                        player,
                        entity_id: old_weapon.entity_id,
                        card_id: old_weapon.card_id,
                    });
                }
                let entity_id = self.state.alloc_entity_id();
                let weapon = WeaponState {
                    entity_id,
                    card_id: TOKEN_POISON_DAGGER_ID.to_string(),
                    pokemon_type: PokemonType::Poison,
                    attack: 1,
                    durability: 2,
                    keywords: Vec::new(),
                };
                self.state.player_mut(player).hero.weapon = Some(weapon);
                self.state.player_mut(player).battle_stats.weapons_equipped = self
                    .state
                    .player(player)
                    .battle_stats
                    .weapons_equipped
                    .saturating_add(1);
                self.state.event_queue.push(GameEvent::WeaponEquipped {
                    player,
                    entity_id,
                    card_id: TOKEN_POISON_DAGGER_ID.to_string(),
                });
            }
            HeroClass::Water => {
                let available: Vec<&str> = WATER_TOTEM_IDS
                    .iter()
                    .copied()
                    .filter(|totem_id| {
                        !self
                            .state
                            .player(player)
                            .board
                            .iter()
                            .any(|m| m.card_id == *totem_id)
                    })
                    .collect();
                let idx = self.state.rng.gen_range_usize(0..available.len());
                let chosen = available[idx];
                self.summon_token(player, chosen)?;
            }
            HeroClass::Ghost => {
                self.apply_damage_to_hero(Some(TargetRef::Hero(player)), player, 2, None);
                self.draw_card(player);
            }
            HeroClass::Grass => {
                let p = self.state.player_mut(player);
                p.hero.armor += 1;
                p.hero.temp_attack += 1;
                p.battle_stats.armor_gained = p.battle_stats.armor_gained.saturating_add(1);
            }
        }

        self.resolve_deaths();
        Ok(())
    }

    fn handle_choose_discover(
        &mut self,
        player: PlayerId,
        choice_index: usize,
    ) -> Result<(), EngineError> {
        if self.state.phase != GamePhase::Main {
            return Err(EngineError::WrongPhase {
                expected: "Main".to_string(),
                actual: format!("{:?}", self.state.phase),
            });
        }
        let pending = self.state.pending_discover.as_ref().ok_or_else(|| {
            EngineError::IllegalAction("no pending Discover prompt".to_string())
        })?;
        if pending.player != player {
            return Err(EngineError::NotYourTurn {
                expected: pending.player,
                actual: player,
            });
        }
        if choice_index >= pending.options.len() {
            return Err(EngineError::IllegalAction(format!(
                "discover choice {} out of bounds",
                choice_index
            )));
        }
        let card_id = pending.options[choice_index].clone();
        let cost = self
            .card_defs
            .get(&card_id)
            .map(|d| d.cost)
            .unwrap_or(0);
        self.state.pending_discover = None;

        let entity_id = self.state.alloc_entity_id();
        if self.state.player(player).hand.len() < MAX_HAND_SIZE {
            self.state.player_mut(player).hand.push(CardInstance {
                entity_id,
                card_id: card_id.clone(),
                finish: CardFinish::Normal,
                cost,
                owner: player,
            });
            self.state.event_queue.push(GameEvent::CardDrawn {
                player,
                entity_id,
                card_id,
            });
        } else {
            self.state
                .event_queue
                .push(GameEvent::CardBurned { player, card_id });
        }

        Ok(())
    }

    /// Summons a minion directly onto `player`'s board from a registered `card_id`.
    /// Rejects with `EngineError::BoardFull` if the board already has 7 minions.
    pub fn summon_token(
        &mut self,
        player: PlayerId,
        card_id: &str,
    ) -> Result<EntityId, EngineError> {
        if self.state.player(player).board.len() >= MAX_BOARD_SIZE {
            return Err(EngineError::BoardFull);
        }
        let def = self
            .card_defs
            .get(card_id)
            .cloned()
            .or_else(|| CardDatabase::standard_core().get(card_id).map(|e| e.def.clone()))
            .ok_or_else(|| EngineError::CardNotFound(card_id.to_string()))?;
        self.card_defs
            .entry(def.id.clone())
            .or_insert_with(|| def.clone());

        let entity_id = self.state.alloc_entity_id();
        let summon_seq = self.state.alloc_summon_seq();
        let hp_aura =
            passive_friendly_minion_health_bonus(&self.state.player(player).active_passives);
        let health = (def.health.unwrap_or(1) + hp_aura).max(1);
        let atk_aura =
            passive_friendly_minion_attack_bonus(&self.state.player(player).active_passives);
        let attack = (def.attack.unwrap_or(0) + atk_aura).max(0);
        let mut keywords = def.keywords;
        let mut divine_shield = keywords.contains(&Keyword::DivineShield);
        let stealth = keywords.contains(&Keyword::Stealth);
        self.state.player_mut(player).minions_summoned_this_turn = self
            .state
            .player(player)
            .minions_summoned_this_turn
            .saturating_add(1);
        if self.state.player(player).minions_summoned_this_turn == 1
            && passive_has_minion_summon_divine_shield(&self.state.player(player).active_passives)
            && !divine_shield
        {
            divine_shield = true;
            if !keywords.contains(&Keyword::DivineShield) {
                keywords.push(Keyword::DivineShield);
            }
        }
        let position = self.state.player(player).board.len();

        let minion = MinionInstance {
            entity_id,
            card_id: def.id.clone(),
            owner: player,
            finish: CardFinish::Normal,
            pokemon_type: def.pokemon_type,
            attack,
            health,
            max_health: health,
            keywords,
            spell_damage: def.spell_damage,
            divine_shield,
            stealth,
            frozen: false,
            status: None,
            confused_turns: 0,
            silenced: false,
            summoning_sick: true,
            attacks_this_turn: 0,
            type_guard: false,
            summon_seq,
        };

        self.state.player_mut(player).board.push(minion);
        self.state.event_queue.push(GameEvent::MinionSummoned {
            player,
            entity_id,
            card_id: def.id,
            position,
            summon_seq,
        });

        Ok(entity_id)
    }

    /// Explicit **Death Processing Phase**:
    /// 1. Destroys broken weapons (`durability == 0`).
    /// 2. Identifies all simultaneous dead minions (`health <= 0`) across both boards.
    /// 3. Sorts dead minions strictly by ascending play-order timestamp (`summon_seq`).
    /// 4. Removes them from their boards and emits `MinionDied` in `summon_seq` order.
    /// 5. Queues and triggers Deathrattles strictly in `summon_seq` order, repeating
    ///    death processing if any Deathrattle causes additional deaths.
    /// 6. Checks simultaneous hero lethal (`hp <= 0`) for Draw (`winner: None`) vs Win.
    pub fn resolve_deaths(&mut self) -> Vec<DeadMinion> {
        let mut all_dead = Vec::new();

        loop {
            // 1. Destroy weapons with 0 durability.
            for pid in [PlayerId::P1, PlayerId::P2] {
                let broken = self
                    .state
                    .player(pid)
                    .hero
                    .weapon
                    .as_ref()
                    .is_some_and(|w| w.durability == 0);
                if broken {
                    if let Some(w) = self.state.player_mut(pid).hero.weapon.take() {
                        self.state.event_queue.push(GameEvent::WeaponDestroyed {
                            player: pid,
                            entity_id: w.entity_id,
                            card_id: w.card_id,
                        });
                    }
                }
            }

            // 2. Collect all dead minions simultaneously across both boards.
            let mut wave_dead: Vec<DeadMinion> = Vec::new();
            for pid in [PlayerId::P1, PlayerId::P2] {
                let board = &mut self.state.player_mut(pid).board;
                let mut i = 0;
                while i < board.len() {
                    if board[i].health <= 0 {
                        let m = board.remove(i);
                        let had_deathrattle =
                            !m.silenced && m.has_keyword(Keyword::Deathrattle);
                        wave_dead.push(DeadMinion {
                            owner: m.owner,
                            entity_id: m.entity_id,
                            card_id: m.card_id,
                            summon_seq: m.summon_seq,
                            had_deathrattle,
                        });
                    } else {
                        i += 1;
                    }
                }
            }

            if wave_dead.is_empty() {
                break;
            }

            // 3. Sort strictly by play-order timestamp (`summon_seq`).
            wave_dead.sort_by_key(|d| d.summon_seq);

            // 4. Emit MinionDied events in play-order and credit opponent's destroyed counter.
            for dead in &wave_dead {
                self.state.wild_entity_ids.retain(|&id| id != dead.entity_id);
                let killer = dead.owner.opponent();
                let stats = &mut self.state.player_mut(killer).battle_stats;
                stats.minions_destroyed = stats.minions_destroyed.saturating_add(1);
                self.state.event_queue.push(GameEvent::MinionDied {
                    owner: dead.owner,
                    entity_id: dead.entity_id,
                    card_id: dead.card_id.clone(),
                    summon_seq: dead.summon_seq,
                });
            }

            // 5. Queue and execute Deathrattles strictly in play-order (`summon_seq`),
            // plus passive on-death modifiers (Agatha ping, Max Revive, Shell Bell, Spell Tag).
            let deathrattle_queue: Vec<DeadMinion> = wave_dead
                .iter()
                .filter(|d| d.had_deathrattle)
                .cloned()
                .collect();
            let passive_death_queue = wave_dead.clone();

            all_dead.extend(wave_dead);

            for dr in deathrattle_queue {
                let repeat_dr = passive_has_double_deathrattle(
                    &self.state.player(dr.owner).active_passives,
                );
                let dr_times = if repeat_dr { 2 } else { 1 };
                for _ in 0..dr_times {
                    self.state.event_queue.push(GameEvent::DeathrattleTriggered {
                        owner: dr.owner,
                        entity_id: dr.entity_id,
                        card_id: dr.card_id.clone(),
                    });

                    if let Some(effect) = self.deathrattles.get(&dr.card_id).cloned() {
                        self.execute_deathrattle_effect(&dr, effect);
                    } else if let Some(effect) = self.card_effect(&dr.card_id) {
                        if let Some(def) = self
                            .card_defs
                            .get(&dr.card_id)
                            .cloned()
                            .or_else(|| {
                                CardDatabase::standard_core()
                                    .get(&dr.card_id)
                                    .map(|e| e.def.clone())
                            })
                        {
                            self.execute_engine_effect(
                                dr.owner,
                                Some(TargetRef::Minion(dr.entity_id)),
                                &def,
                                &effect,
                                None,
                                0,
                                false,
                                false,
                                None,
                            );
                        }
                    }
                }
            }

            for dead in passive_death_queue {
                let death_ping = passive_friendly_death_hero_damage(
                    &self.state.player(dead.owner).active_passives,
                );
                if death_ping > 0 {
                    self.apply_damage_to_hero(
                        Some(TargetRef::Hero(dead.owner)),
                        dead.owner.opponent(),
                        death_ping,
                        None,
                    );
                }
                if dead.owner != self.state.active_player {
                    let shell_heal = passive_shell_bell_heal_on_kill(
                        &self.state.player(self.state.active_player).active_passives,
                    );
                    if shell_heal > 0 {
                        self.apply_healing_to_target(
                            None,
                            TargetRef::Hero(self.state.active_player),
                            shell_heal,
                        );
                    }
                }
                let can_revive = !self.state.player(dead.owner).max_revive_used
                    && passive_has_max_revive(&self.state.player(dead.owner).active_passives)
                    && self.state.player(dead.owner).board.len() < MAX_BOARD_SIZE;
                if can_revive {
                    self.state.player_mut(dead.owner).max_revive_used = true;
                    if let Ok(revived_id) = self.summon_token(dead.owner, &dead.card_id) {
                        if let Some(m) = self
                            .state
                            .player_mut(dead.owner)
                            .board
                            .iter_mut()
                            .find(|m| m.entity_id == revived_id)
                        {
                            m.health = 1;
                        }
                    }
                }
            }
        }

        // 6. Check simultaneous hero lethal.
        if !matches!(self.state.phase, GamePhase::GameOver { .. }) {
            let p1_dead = self.state.player(PlayerId::P1).hero.hp <= 0;
            let p2_dead = self.state.player(PlayerId::P2).hero.hp <= 0;
            if p1_dead || p2_dead {
                let winner = match (p1_dead, p2_dead) {
                    (true, true) => None, // Simultaneous lethal -> Draw
                    (true, false) => Some(PlayerId::P2),
                    (false, true) => Some(PlayerId::P1),
                    (false, false) => unreachable!(),
                };
                self.state.phase = GamePhase::GameOver { winner };
                self.state.event_queue.push(GameEvent::GameEnded { winner });
            }
        }

        all_dead
    }

    fn execute_deathrattle_effect(&mut self, dr: &DeadMinion, effect: DeathrattleEffect) {
        let dr_mods = DamageModifiers {
            source_owner: Some(dr.owner),
            ..DamageModifiers::default()
        };
        match effect {
            DeathrattleEffect::DamageBothHeroes(amount) => {
                apply_damage(
                    &mut self.state,
                    Some(TargetRef::Minion(dr.entity_id)),
                    TargetRef::Hero(PlayerId::P1),
                    amount,
                    None,
                    dr_mods,
                );
                apply_damage(
                    &mut self.state,
                    Some(TargetRef::Minion(dr.entity_id)),
                    TargetRef::Hero(PlayerId::P2),
                    amount,
                    None,
                    dr_mods,
                );
            }
            DeathrattleEffect::DamageHero {
                target_opponent,
                amount,
            } => {
                let target_player = if target_opponent {
                    dr.owner.opponent()
                } else {
                    dr.owner
                };
                apply_damage(
                    &mut self.state,
                    Some(TargetRef::Minion(dr.entity_id)),
                    TargetRef::Hero(target_player),
                    amount,
                    None,
                    dr_mods,
                );
            }
            DeathrattleEffect::DamageAllMinions(amount) => {
                let targets: Vec<EntityId> = self
                    .state
                    .player(PlayerId::P1)
                    .board
                    .iter()
                    .chain(self.state.player(PlayerId::P2).board.iter())
                    .map(|m| m.entity_id)
                    .collect();
                for eid in targets {
                    self.apply_damage_to_target(
                        Some(TargetRef::Minion(dr.entity_id)),
                        TargetRef::Minion(eid),
                        amount,
                        None,
                    );
                }
            }
            DeathrattleEffect::DrawCards(count) => {
                for _ in 0..count {
                    self.draw_card(dr.owner);
                }
            }
            DeathrattleEffect::SummonToken { card_id } => {
                let _ = self.summon_token(dr.owner, &card_id);
            }
        }
    }

    /// Computes every legal `ValidAction` available to `player` in the current state.
    pub fn compute_valid_actions(&self, player: PlayerId) -> Vec<ValidAction> {
        match self.state.phase {
            GamePhase::GameOver { .. } => Vec::new(),
            GamePhase::Mulligan => {
                let p_state = self.state.player(player);
                if p_state.mulligan_done {
                    return Vec::new();
                }
                let n = p_state.hand.len();
                let mut actions = Vec::with_capacity(1 << n);
                for mask in 0..(1usize << n) {
                    let mut replace_indices = Vec::new();
                    for i in 0..n {
                        if (mask & (1 << i)) != 0 {
                            replace_indices.push(i);
                        }
                    }
                    actions.push(ValidAction {
                        action: GameAction::Mulligan {
                            player,
                            replace_indices,
                        },
                        can_apply_type_effectiveness: false,
                    });
                }
                actions
            }
            GamePhase::Main => {
                if self.state.active_player != player {
                    return Vec::new();
                }

                if let Some(pending) = &self.state.pending_discover {
                    if pending.player == player {
                        return (0..pending.options.len())
                            .map(|choice_index| ValidAction {
                                action: GameAction::ChooseDiscover {
                                    player,
                                    choice_index,
                                },
                                can_apply_type_effectiveness: false,
                            })
                            .collect();
                    }
                    return Vec::new();
                }

                let mut actions = Vec::new();
                let p_state = self.state.player(player);
                let opponent = player.opponent();
                let can_burst = p_state.hero.type_burst_charges > 0;

                // 1. Playable cards from hand.
                for (hand_index, card) in p_state.hand.iter().enumerate() {
                    let Some(def) = self.card_defs.get(&card.card_id) else {
                        continue;
                    };
                    let choices: &[Option<usize>] = if def.keywords.contains(&Keyword::ChooseOne) {
                        &[Some(0), Some(1)]
                    } else {
                        &[None]
                    };
                    for minion in &p_state.board {
                        if !self.can_evolve(def, minion)
                            || self.evolve_cost(card, minion) > p_state.mana
                        {
                            continue;
                        }
                        let combo_ready = is_combo_active(p_state.cards_played_this_turn);
                        let has_play_damage_kw = def.keywords.contains(&Keyword::Battlecry)
                            || def.keywords.contains(&Keyword::Combo)
                            || def.keywords.contains(&Keyword::ChooseOne);
                        for (choose_one_index, target) in choices.iter().flat_map(|&choice| {
                            let targets = self.card_targets(player, def, choice.unwrap_or(0));
                            let aimed = targets.filter(|list| !list.is_empty());
                            let aimed = aimed.map_or(vec![None], |list| list.into_iter().map(Some).collect());
                            aimed.into_iter().map(move |target| (choice, target))
                        }) {
                            let can_burst_evolve = can_burst
                                && has_play_damage_kw
                                && self.card_effect(&def.id).is_some_and(|e| {
                                    e.deals_minion_damage_with_context(
                                        target,
                                        choose_one_index,
                                        combo_ready,
                                    )
                                });
                            actions.push(ValidAction {
                                action: GameAction::Evolve {
                                    player,
                                    hand_index,
                                    onto: minion.entity_id,
                                    target,
                                    choose_one_index,
                                    apply_type_effectiveness: false,
                                },
                                can_apply_type_effectiveness: can_burst_evolve,
                            });
                        }
                    }
                    if self.effective_card_cost(player, card) > p_state.mana {
                        continue;
                    }

                    match def.kind {
                        CardKind::Minion => {
                            if p_state.board.len() < MAX_BOARD_SIZE {
                                let effect = self.card_effect(&def.id);
                                let end = p_state.board.len();
                                for &choose_one_index in choices {
                                    let targets = self.card_targets(
                                        player,
                                        def,
                                        choose_one_index.unwrap_or(0),
                                    );
                                    // A Battlecry without a legal target is skipped, so the minion can still be played.
                                    let aimed = targets.filter(|list| !list.is_empty());
                                    let plays: Vec<(Option<TargetRef>, usize)> = match aimed {
                                        Some(list) => list.into_iter().map(|t| (Some(t), end)).collect(),
                                        None => (0..=end).map(|position| (None, position)).collect(),
                                    };
                                    let combo_ready =
                                        is_combo_active(p_state.cards_played_this_turn);
                                    let has_play_damage_kw =
                                        def.keywords.contains(&Keyword::Battlecry)
                                            || def.keywords.contains(&Keyword::Combo)
                                            || def.keywords.contains(&Keyword::ChooseOne);
                                    for (target, position) in plays {
                                        let burst = can_burst
                                            && has_play_damage_kw
                                            && effect.as_ref().is_some_and(|e| {
                                                e.deals_minion_damage_with_context(
                                                    target,
                                                    choose_one_index,
                                                    combo_ready,
                                                )
                                            });
                                        actions.push(ValidAction {
                                            action: GameAction::PlayCard {
                                                player,
                                                hand_index,
                                                target,
                                                position: Some(position),
                                                choose_one_index,
                                                apply_type_effectiveness: false,
                                            },
                                            can_apply_type_effectiveness: burst,
                                        });
                                    }
                                }
                            }
                        }
                        CardKind::Weapon => {
                            actions.push(ValidAction {
                                action: GameAction::PlayCard {
                                    player,
                                    hand_index,
                                    target: None,
                                    position: None,
                                    choose_one_index: None,
                                    apply_type_effectiveness: false,
                                },
                                can_apply_type_effectiveness: false,
                            });
                        }
                        CardKind::Secret => {
                            if p_state.secrets.len() < MAX_SECRETS
                                && !p_state.secrets.iter().any(|s| s.card_id == def.id)
                            {
                                actions.push(ValidAction {
                                    action: GameAction::PlayCard {
                                        player,
                                        hand_index,
                                        target: None,
                                        position: None,
                                        choose_one_index: None,
                                        apply_type_effectiveness: false,
                                    },
                                    can_apply_type_effectiveness: false,
                                });
                            }
                        }
                        CardKind::Spell => {
                            let effect = self.card_effect(&def.id);
                            for &choose_one_index in choices {
                                let targets = match &effect {
                                    Some(_) => self.card_targets(player, def, choose_one_index.unwrap_or(0)),
                                    None => def.attack.map(|_| self.all_targetable_characters(player)),
                                };
                                let aimed = targets
                                    .map_or(vec![None], |list| list.into_iter().map(Some).collect());
                                let combo_ready = is_combo_active(p_state.cards_played_this_turn);
                                for target in aimed {
                                    let burst = can_burst
                                        && effect.as_ref().map_or(
                                            def.attack.is_some()
                                                && matches!(target, Some(TargetRef::Minion(_))),
                                            |e| {
                                                e.deals_minion_damage_with_context(
                                                    target,
                                                    choose_one_index,
                                                    combo_ready,
                                                )
                                            },
                                        );
                                    actions.push(ValidAction {
                                        action: GameAction::PlayCard {
                                            player,
                                            hand_index,
                                            target,
                                            position: None,
                                            choose_one_index,
                                            apply_type_effectiveness: false,
                                        },
                                        can_apply_type_effectiveness: burst,
                                    });
                                }
                            }
                        }
                    }
                }

                // 2. Legal attacks (minions + hero with weapon).
                let opp_state = self.state.player(opponent);
                let taunt_minions: Vec<TargetRef> = opp_state
                    .board
                    .iter()
                    .filter(|m| has_active_taunt(m))
                    .map(|m| TargetRef::Minion(m.entity_id))
                    .collect();

                let legal_minion_defenders: Vec<TargetRef> = if !taunt_minions.is_empty() {
                    taunt_minions
                } else {
                    opp_state
                        .board
                        .iter()
                        .filter(|m| is_minion_targetable_by(player, m))
                        .map(|m| TargetRef::Minion(m.entity_id))
                        .collect()
                };
                let can_attack_enemy_hero = !board_has_active_taunt(&opp_state.board);

                for minion in &p_state.board {
                    if minion.attack <= 0
                        || minion.frozen
                        || minion.is_asleep()
                        || minion.attacks_this_turn >= minion.max_attacks_per_turn()
                    {
                        continue;
                    }
                    let (can_attack_minions, can_attack_hero) = if !minion.summoning_sick
                        || minion.has_keyword(Keyword::Charge)
                    {
                        (true, can_attack_enemy_hero)
                    } else if minion.has_keyword(Keyword::Rush) {
                        (true, false)
                    } else {
                        (false, false)
                    };

                    if can_attack_minions {
                        for &def in &legal_minion_defenders {
                            actions.push(ValidAction {
                                action: GameAction::Attack {
                                    player,
                                    attacker: TargetRef::Minion(minion.entity_id),
                                    defender: def,
                                    apply_type_effectiveness: false,
                                },
                                can_apply_type_effectiveness: can_burst,
                            });
                        }
                    }
                    if can_attack_hero {
                        actions.push(ValidAction {
                            action: GameAction::Attack {
                                player,
                                attacker: TargetRef::Minion(minion.entity_id),
                                defender: TargetRef::Hero(opponent),
                                apply_type_effectiveness: false,
                            },
                            can_apply_type_effectiveness: false,
                        });
                    }
                }

                // Hero attack with equipped weapon and/or temporary attack (e.g. Grass Hero Power).
                if can_hero_attack_now(&p_state.hero).is_ok() {
                    for &def in &legal_minion_defenders {
                        actions.push(ValidAction {
                            action: GameAction::Attack {
                                player,
                                attacker: TargetRef::Hero(player),
                                defender: def,
                                apply_type_effectiveness: false,
                            },
                            can_apply_type_effectiveness: can_burst,
                        });
                    }
                    if can_attack_enemy_hero {
                        actions.push(ValidAction {
                            action: GameAction::Attack {
                                player,
                                attacker: TargetRef::Hero(player),
                                defender: TargetRef::Hero(opponent),
                                apply_type_effectiveness: false,
                            },
                            can_apply_type_effectiveness: false,
                        });
                    }
                }

                // 3. Hero Power.
                if !p_state.hero.hero_power_used && p_state.mana >= HERO_POWER_COST {
                    match p_state.hero.class {
                        HeroClass::Esper => {
                            for tgt in self.all_targetable_characters(player) {
                                actions.push(ValidAction {
                                    action: GameAction::UseHeroPower {
                                        player,
                                        target: Some(tgt),
                                        apply_type_effectiveness: false,
                                    },
                                    can_apply_type_effectiveness: can_burst
                                        && matches!(tgt, TargetRef::Minion(_)),
                                });
                            }
                        }
                        HeroClass::Fairy => {
                            for tgt in self.all_targetable_characters(player) {
                                actions.push(ValidAction {
                                    action: GameAction::UseHeroPower {
                                        player,
                                        target: Some(tgt),
                                        apply_type_effectiveness: false,
                                    },
                                    can_apply_type_effectiveness: false,
                                });
                            }
                        }
                        HeroClass::Electric => {
                            if p_state.board.len() < MAX_BOARD_SIZE {
                                actions.push(ValidAction {
                                    action: GameAction::UseHeroPower {
                                        player,
                                        target: None,
                                        apply_type_effectiveness: false,
                                    },
                                    can_apply_type_effectiveness: false,
                                });
                            }
                        }
                        HeroClass::Water => {
                            let has_available_totem = WATER_TOTEM_IDS
                                .iter()
                                .any(|tid| !p_state.board.iter().any(|m| m.card_id == *tid));
                            if p_state.board.len() < MAX_BOARD_SIZE && has_available_totem {
                                actions.push(ValidAction {
                                    action: GameAction::UseHeroPower {
                                        player,
                                        target: None,
                                        apply_type_effectiveness: false,
                                    },
                                    can_apply_type_effectiveness: false,
                                });
                            }
                        }
                        HeroClass::Fire => {
                            actions.push(ValidAction {
                                action: GameAction::UseHeroPower {
                                    player,
                                    target: None,
                                    apply_type_effectiveness: false,
                                },
                                can_apply_type_effectiveness: false,
                            });
                        }
                        HeroClass::SteelRock
                        | HeroClass::DarkPoison
                        | HeroClass::Ghost
                        | HeroClass::Grass => {
                            actions.push(ValidAction {
                                action: GameAction::UseHeroPower {
                                    player,
                                    target: None,
                                    apply_type_effectiveness: false,
                                },
                                can_apply_type_effectiveness: false,
                            });
                        }
                    }
                }

                // 3b. Defensive Type Guard (0 mana, spends 1 Type Energy charge on a friendly minion).
                if can_burst {
                    for minion in &p_state.board {
                        if minion.health > 0 && !minion.type_guard {
                            actions.push(ValidAction {
                                action: GameAction::ActivateTypeGuard {
                                    player,
                                    target: TargetRef::Minion(minion.entity_id),
                                },
                                can_apply_type_effectiveness: false,
                            });
                        }
                    }
                }

                // 4. End Turn is always legal during Main phase for the active player.
                actions.push(ValidAction {
                    action: GameAction::EndTurn { player },
                    can_apply_type_effectiveness: false,
                });

                actions
            }
        }
    }

    /// Characters `def` may be aimed at. `None` when the card takes no target; an empty list when it
    /// needs one and there is none.
    fn card_targets(&self, player: PlayerId, def: &CardDef, choose_one: usize) -> Option<Vec<TargetRef>> {
        let has_play_trigger = def.kind == CardKind::Spell
            || [Keyword::Battlecry, Keyword::Combo, Keyword::ChooseOne]
                .iter()
                .any(|keyword| def.keywords.contains(keyword));
        if !has_play_trigger {
            return None;
        }
        let combo = is_combo_active(self.state.player(player).cards_played_this_turn);
        let rule = self.card_effect(&def.id)?.target_rule(choose_one, combo)?;
        let mut targets = self.all_targetable_characters(player);
        let is_friendly = |target: &TargetRef| match target {
            TargetRef::Hero(owner) => *owner == player,
            TargetRef::Minion(id) => self.state.player(player).board.iter().any(|m| m.entity_id == *id),
        };
        let is_minion = |target: &TargetRef| matches!(target, TargetRef::Minion(_));
        let enemy_board = &self.state.player(player.opponent()).board;
        targets.retain(|target| match rule {
            TargetRule::Any => true,
            TargetRule::Enemy => !is_friendly(target),
            TargetRule::EnemyMinion => is_minion(target) && !is_friendly(target),
            TargetRule::UndamagedEnemyMinion => matches!(target, TargetRef::Minion(id) if enemy_board.iter().any(|m| m.entity_id == *id && m.health == m.max_health)),
            TargetRule::DamagedEnemyMinion => matches!(target, TargetRef::Minion(id) if enemy_board.iter().any(|m| m.entity_id == *id && m.health < m.max_health)),
            TargetRule::EnemyMinionWithMinAttack(min_atk) => matches!(target, TargetRef::Minion(id) if enemy_board.iter().any(|m| m.entity_id == *id && m.attack >= min_atk)),
            TargetRule::FriendlyMinion => is_minion(target) && is_friendly(target),
            TargetRule::AnyMinion => is_minion(target),
        });
        Some(targets)
    }

    fn all_targetable_characters(&self, acting_player: PlayerId) -> Vec<TargetRef> {
        let mut targets = vec![
            TargetRef::Hero(PlayerId::P1),
            TargetRef::Hero(PlayerId::P2),
        ];
        for pid in [PlayerId::P1, PlayerId::P2] {
            for m in &self.state.player(pid).board {
                if !is_minion_targetable_by(acting_player, m) {
                    continue;
                }
                targets.push(TargetRef::Minion(m.entity_id));
            }
        }
        targets
    }

    fn validate_target_exists_and_targetable(
        &self,
        acting_player: PlayerId,
        target: TargetRef,
    ) -> Result<(), EngineError> {
        match target {
            TargetRef::Hero(_) => Ok(()),
            TargetRef::Minion(eid) => {
                for pid in [PlayerId::P1, PlayerId::P2] {
                    if let Some(m) = self
                        .state
                        .player(pid)
                        .board
                        .iter()
                        .find(|m| m.entity_id == eid)
                    {
                        if !is_minion_targetable_by(acting_player, m) {
                            return Err(EngineError::InvalidTarget(
                                "cannot target stealthed enemy minion".to_string(),
                            ));
                        }
                        return Ok(());
                    }
                }
                Err(EngineError::EntityNotFound(eid))
            }
        }
    }

    /// Returns `true` if `eid` currently exists on either board with `health > 0`.
    fn is_minion_alive(&self, eid: EntityId) -> bool {
        [PlayerId::P1, PlayerId::P2].into_iter().any(|pid| {
            self.state
                .player(pid)
                .board
                .iter()
                .any(|m| m.entity_id == eid && m.health > 0)
        })
    }

    /// Executes a `CardEffect` inside `GameEngine` with full support for Spell Damage +N,
    /// 2x/game Type Effectiveness (single-target & 1-charge AoE), Lifesteal, Poisonous,
    /// Freeze, Silence, Discover, Combo, Choose One, and non-Battlecry SummonToken.
    #[allow(clippy::too_many_arguments)]
    fn execute_engine_effect(
        &mut self,
        player: PlayerId,
        source: Option<TargetRef>,
        def: &CardDef,
        effect: &CardEffect,
        target: Option<TargetRef>,
        choose_one_index: usize,
        was_combo_active: bool,
        is_spell: bool,
        type_burst_charges_remaining: Option<u8>,
    ) {
        self.execute_engine_effect_with_on_hit(
            player,
            source,
            def,
            effect,
            target,
            choose_one_index,
            was_combo_active,
            is_spell,
            type_burst_charges_remaining,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_engine_effect_with_on_hit(
        &mut self,
        player: PlayerId,
        source: Option<TargetRef>,
        def: &CardDef,
        effect: &CardEffect,
        target: Option<TargetRef>,
        choose_one_index: usize,
        was_combo_active: bool,
        is_spell: bool,
        type_burst_charges_remaining: Option<u8>,
        on_hit_status: Option<StatusKind>,
    ) {
        let opponent = player.opponent();
        let spell_dmg = if is_spell {
            total_spell_damage(&self.state, player)
        } else {
            0
        };
        let mut base_mods = DamageModifiers::from_keywords(&def.keywords, Some(player), !is_spell);
        if on_hit_status.is_some() {
            base_mods.on_hit_status = on_hit_status;
        }

        match effect {
            CardEffect::Vanilla
            | CardEffect::Secret { .. }
            | CardEffect::CounterSpell
            | CardEffect::ExplosiveTrap { .. }
            | CardEffect::RedirectAttack => {}
            CardEffect::DealDamage { amount, freeze } => {
                let resolved = target.unwrap_or(TargetRef::Hero(opponent));
                if let TargetRef::Minion(eid) = resolved {
                    if !self.is_minion_alive(eid) {
                        return;
                    }
                }
                let mut mods = base_mods;
                mods.freeze = *freeze;
                if matches!(resolved, TargetRef::Minion(eid) if !self.state.player(opponent).board.iter().any(|m| m.entity_id == eid))
                {
                    // `TargetEnemyMinion` paired on-hit status must never afflict a friendly minion.
                    mods.on_hit_status = None;
                }
                self.deal_typed_damage(
                    player,
                    source,
                    resolved,
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    type_burst_charges_remaining,
                    mods,
                );
            }
            CardEffect::DealDamageToMinion {
                amount,
                undamaged_only,
                draw_if_killed,
            } => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => {
                        if self.is_minion_alive(eid) {
                            Some(eid)
                        } else {
                            None
                        }
                    }
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .find(|m| {
                            m.health > 0
                                && is_minion_targetable_by(player, m)
                                && (!*undamaged_only || m.health == m.max_health)
                        })
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    let mut mods = base_mods;
                    if !self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .any(|m| m.entity_id == eid)
                    {
                        mods.on_hit_status = None;
                    }
                    let outcome = self.deal_typed_damage(
                        player,
                        source,
                        TargetRef::Minion(eid),
                        *amount,
                        spell_dmg,
                        def.pokemon_type,
                        type_burst_charges_remaining,
                        mods,
                    );
                    if *draw_if_killed && outcome.actual_damage >= 1 {
                        let killed = [opponent, player].into_iter().any(|pid| {
                            self.state
                                .player(pid)
                                .board
                                .iter()
                                .any(|m| m.entity_id == eid && m.health <= 0)
                        });
                        if killed {
                            self.draw_card(player);
                        }
                    }
                }
            }
            CardEffect::DamageByArmor => {
                let base = self.state.player(player).hero.armor as i32;
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => {
                        if self.is_minion_alive(eid) {
                            Some(eid)
                        } else {
                            None
                        }
                    }
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .find(|m| m.health > 0 && is_minion_targetable_by(player, m))
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    self.deal_typed_damage(
                        player,
                        source,
                        TargetRef::Minion(eid),
                        base,
                        spell_dmg,
                        def.pokemon_type,
                        type_burst_charges_remaining,
                        base_mods,
                    );
                }
            }
            CardEffect::DealDamageToEnemyHero { amount } => {
                let resolved = TargetRef::Hero(opponent);
                self.deal_typed_damage(
                    player,
                    source,
                    resolved,
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    type_burst_charges_remaining,
                    base_mods,
                );
            }
            CardEffect::DealDamageAoe {
                amount,
                include_hero,
                freeze,
            } => {
                let mut targets: Vec<TargetRef> = self
                    .state
                    .player(opponent)
                    .board
                    .iter()
                    .filter(|m| m.health > 0)
                    .map(|m| TargetRef::Minion(m.entity_id))
                    .collect();
                if *include_hero {
                    targets.push(TargetRef::Hero(opponent));
                }
                let mut mods = base_mods;
                mods.freeze = *freeze;
                self.deal_typed_aoe_damage(
                    player,
                    source,
                    &targets,
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    type_burst_charges_remaining,
                    mods,
                );
            }
            CardEffect::DealDamageAllMinions { amount } => {
                let targets: Vec<TargetRef> = self
                    .state
                    .player(PlayerId::P1)
                    .board
                    .iter()
                    .chain(self.state.player(PlayerId::P2).board.iter())
                    .filter(|m| m.health > 0)
                    .map(|m| TargetRef::Minion(m.entity_id))
                    .collect();
                self.deal_typed_aoe_damage(
                    player,
                    source,
                    &targets,
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    type_burst_charges_remaining,
                    base_mods,
                );
            }
            CardEffect::RestoreHealth { amount } => {
                let resolved = target.unwrap_or(TargetRef::Hero(player));
                apply_healing(&mut self.state, source, resolved, *amount);
            }
            CardEffect::RestoreHeroHealth { amount } => {
                apply_healing(&mut self.state, source, TargetRef::Hero(player), *amount);
            }
            CardEffect::RestoreAllFriendly { amount } => {
                apply_healing(&mut self.state, source, TargetRef::Hero(player), *amount);
                let ids: Vec<EntityId> = self
                    .state
                    .player(player)
                    .board
                    .iter()
                    .filter(|m| m.health > 0)
                    .map(|m| m.entity_id)
                    .collect();
                for eid in ids {
                    apply_healing(&mut self.state, source, TargetRef::Minion(eid), *amount);
                }
            }
            CardEffect::GainArmor { amount } => {
                let p = self.state.player_mut(player);
                p.hero.armor += *amount;
                p.battle_stats.armor_gained = p.battle_stats.armor_gained.saturating_add(*amount);
            }
            CardEffect::DrawCards { count, self_damage } => {
                if *self_damage > 0 {
                    apply_damage(
                        &mut self.state,
                        source,
                        TargetRef::Hero(player),
                        *self_damage,
                        None,
                        DamageModifiers::default(),
                    );
                }
                for _ in 0..*count {
                    self.draw_card(player);
                }
            }
            CardEffect::SummonToken {
                token_card_id,
                count,
            } => {
                for _ in 0..*count {
                    // `summon_token` NEVER triggers Battlecry!
                    let _ = self.summon_token(player, token_card_id);
                }
            }
            CardEffect::BuffMinion {
                attack,
                health,
                grant_keyword,
            } => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid))
                        if self
                            .state
                            .player(player)
                            .board
                            .iter()
                            .any(|m| m.entity_id == eid && m.health > 0) =>
                    {
                        Some(eid)
                    }
                    _ => self
                        .state
                        .player(player)
                        .board
                        .iter()
                        .find(|m| m.health > 0)
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    if let Some(m) = self
                        .state
                        .player_mut(player)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        adjust_minion_attack_with_burn(m, *attack);
                        m.health += *health;
                        m.max_health += *health;
                        if let Some(kw) = grant_keyword {
                            if !m.keywords.contains(kw) {
                                m.keywords.push(*kw);
                            }
                            if *kw == Keyword::DivineShield {
                                m.divine_shield = true;
                            }
                            if *kw == Keyword::Stealth {
                                m.stealth = true;
                            }
                        }
                    }
                }
            }
            CardEffect::BuffAllFriendly { attack, health } => {
                for m in &mut self.state.player_mut(player).board {
                    if m.health <= 0 {
                        continue;
                    }
                    adjust_minion_attack_with_burn(m, *attack);
                    m.health += *health;
                    m.max_health += *health;
                }
            }
            CardEffect::SilenceTarget => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .find(|m| m.health > 0 && is_minion_targetable_by(player, m))
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    let _ = silence_minion(&mut self.state, &self.card_defs, eid);
                }
            }
            CardEffect::FreezeEnemies { all_enemies } => {
                if *all_enemies {
                    let ids: Vec<EntityId> = self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .filter(|m| m.health > 0)
                        .map(|m| m.entity_id)
                        .collect();
                    for eid in ids {
                        freeze_target(&mut self.state, TargetRef::Minion(eid));
                    }
                    freeze_target(&mut self.state, TargetRef::Hero(opponent));
                } else {
                    let resolved = target.or_else(|| {
                        self.state
                            .player(opponent)
                            .board
                            .iter()
                            .find(|m| m.health > 0 && is_minion_targetable_by(player, m))
                            .map(|m| TargetRef::Minion(m.entity_id))
                            .or_else(|| {
                                let can_hit_hero = self
                                    .card_targets(player, def, choose_one_index)
                                    .is_some_and(|list| list.contains(&TargetRef::Hero(opponent)));
                                can_hit_hero.then_some(TargetRef::Hero(opponent))
                            })
                    });
                    if let Some(t) = resolved {
                        freeze_target(&mut self.state, t);
                    }
                }
            }
            CardEffect::InflictStatus { status, scope } => {
                let _ = execute_inflict_status(&mut self.state, opponent, *status, *scope, target);
            }
            CardEffect::DestroyTargetMinion => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .filter(|m| m.health > 0 && is_minion_targetable_by(player, m))
                        .max_by_key(|m| m.attack)
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    for pid in [opponent, player] {
                        if let Some(m) = self
                            .state
                            .player_mut(pid)
                            .board
                            .iter_mut()
                            .find(|m| m.entity_id == eid)
                        {
                            // Mark dead so Death Processing Phase removes it and runs Deathrattles.
                            m.health = 0;
                            break;
                        }
                    }
                }
            }
            CardEffect::DestroyDamagedMinion => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .find(|m| {
                            m.health > 0
                                && m.health < m.max_health
                                && is_minion_targetable_by(player, m)
                        })
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    if let Some(m) = self
                        .state
                        .player_mut(opponent)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid && m.health < m.max_health)
                    {
                        m.health = 0;
                    }
                }
            }
            CardEffect::DestroyMinionWithMinAttack { min_attack } => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .filter(|m| {
                            m.health > 0
                                && m.attack >= *min_attack
                                && is_minion_targetable_by(player, m)
                        })
                        .max_by_key(|m| m.attack)
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    if let Some(m) = self
                        .state
                        .player_mut(opponent)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid && m.attack >= *min_attack)
                    {
                        m.health = 0;
                    }
                }
            }
            CardEffect::DestroyAllMinions => {
                for pid in [PlayerId::P1, PlayerId::P2] {
                    for m in &mut self.state.player_mut(pid).board {
                        m.health = 0;
                    }
                }
            }
            CardEffect::BounceToHand => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .find(|m| m.health > 0 && is_minion_targetable_by(player, m))
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    for pid in [opponent, player] {
                        if let Some(pos) = self
                            .state
                            .player(pid)
                            .board
                            .iter()
                            .position(|m| m.entity_id == eid)
                        {
                            if self.state.player(pid).hand.len() >= MAX_HAND_SIZE {
                                // Hearthstone Vanish/Sap rule: bouncing into a full hand destroys the minion.
                                self.state.player_mut(pid).board[pos].health = 0;
                            } else {
                                let bounced = self.state.player_mut(pid).board.remove(pos);
                                self.state.wild_entity_ids.retain(|&id| id != bounced.entity_id);
                                let new_eid = self.state.alloc_entity_id();
                                let base_cost = self
                                    .card_defs
                                    .get(&bounced.card_id)
                                    .map(|d| d.cost)
                                    .or_else(|| {
                                        CardDatabase::standard_core()
                                            .get(&bounced.card_id)
                                            .map(|e| e.def.cost)
                                    })
                                    .unwrap_or(1);
                                self.state.player_mut(pid).hand.push(CardInstance {
                                    entity_id: new_eid,
                                    card_id: bounced.card_id.clone(),
                                    finish: bounced.finish,
                                    cost: base_cost,
                                    owner: pid,
                                });
                                self.state.event_queue.push(GameEvent::MinionReturnedToHand {
                                    owner: pid,
                                    entity_id: new_eid,
                                    card_id: bounced.card_id,
                                });
                            }
                            break;
                        }
                    }
                }
            }
            CardEffect::ReduceAttack { amount } => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .find(|m| m.health > 0 && is_minion_targetable_by(player, m))
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    for pid in [opponent, player] {
                        if let Some(m) = self
                            .state
                            .player_mut(pid)
                            .board
                            .iter_mut()
                            .find(|m| m.entity_id == eid)
                        {
                            adjust_minion_attack_with_burn(m, -*amount);
                            break;
                        }
                    }
                }
            }
            CardEffect::EquipWeapon { attack, durability } => {
                let eid = self.state.alloc_entity_id();
                if let Some(old) = self.state.player_mut(player).hero.weapon.take() {
                    self.state.event_queue.push(GameEvent::WeaponDestroyed {
                        player,
                        entity_id: old.entity_id,
                        card_id: old.card_id,
                    });
                }
                let weapon_keywords: Vec<Keyword> = def
                    .keywords
                    .iter()
                    .copied()
                    .filter(|kw| {
                        matches!(
                            kw,
                            Keyword::Windfury
                                | Keyword::Lifesteal
                                | Keyword::Poisonous
                                | Keyword::Freeze
                                | Keyword::Burn
                                | Keyword::Toxic
                                | Keyword::Paralyze
                                | Keyword::Sleep
                                | Keyword::Confuse
                        )
                    })
                    .collect();
                self.state.player_mut(player).hero.weapon = Some(WeaponState {
                    entity_id: eid,
                    card_id: def.id.clone(),
                    pokemon_type: def.pokemon_type,
                    attack: *attack,
                    durability: *durability,
                    keywords: weapon_keywords,
                });
                self.state.player_mut(player).battle_stats.weapons_equipped = self
                    .state
                    .player(player)
                    .battle_stats
                    .weapons_equipped
                    .saturating_add(1);
                self.state.event_queue.push(GameEvent::WeaponEquipped {
                    player,
                    entity_id: eid,
                    card_id: def.id.clone(),
                });
            }
            CardEffect::UpgradeWeapon {
                attack,
                durability,
                fallback_attack,
                fallback_durability,
            } => {
                if let Some(w) = self.state.player_mut(player).hero.weapon.as_mut() {
                    w.attack = (w.attack + *attack).max(0);
                    w.durability = w.durability.saturating_add(*durability);
                } else {
                    let eid = self.state.alloc_entity_id();
                    self.state.player_mut(player).hero.weapon = Some(WeaponState {
                        entity_id: eid,
                        card_id: def.id.clone(),
                        pokemon_type: def.pokemon_type,
                        attack: *fallback_attack,
                        durability: *fallback_durability,
                        keywords: Vec::new(),
                    });
                    self.state.player_mut(player).battle_stats.weapons_equipped = self
                        .state
                        .player(player)
                        .battle_stats
                        .weapons_equipped
                        .saturating_add(1);
                    self.state.event_queue.push(GameEvent::WeaponEquipped {
                        player,
                        entity_id: eid,
                        card_id: def.id.clone(),
                    });
                }
            }
            CardEffect::EvolveMinion {
                fallback_attack,
                fallback_health,
                fallback_draw,
            } => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid))
                        if self.state.player(player).board.iter().any(|m| m.entity_id == eid) =>
                    {
                        Some(eid)
                    }
                    _ => self.state.player(player).board.first().map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    if let Some(slot) = self
                        .state
                        .player(player)
                        .board
                        .iter()
                        .position(|m| m.entity_id == eid)
                    {
                        let before = self.state.player(player).board[slot].clone();
                        let base_dex = self
                            .card_defs
                            .get(&before.card_id)
                            .map(|d| d.dex_id)
                            .or_else(|| {
                                CardDatabase::standard_core()
                                    .get(&before.card_id)
                                    .map(|e| e.def.dex_id)
                            });
                        let player_class = self.state.player(player).hero.class;
                        let next_def = base_dex.and_then(|dex| {
                            let mut candidates: Vec<CardDef> = CardDatabase::standard_core()
                                .collectible_cards()
                                .filter(|c| {
                                    c.def.kind == CardKind::Minion
                                        && evolves_from(c.def.dex_id) == Some(dex)
                                })
                                .map(|c| c.def.clone())
                                .collect();
                            candidates.sort_by(|a, b| a.id.cmp(&b.id));
                            if candidates.is_empty() {
                                return None;
                            }
                            if let Some(same_class) =
                                candidates.iter().find(|d| d.class == Some(player_class))
                            {
                                return Some(same_class.clone());
                            }
                            let idx = self.state.rng.gen_range_usize(0..candidates.len());
                            Some(candidates[idx].clone())
                        });

                        if let Some(next_d) = next_def {
                            self.card_defs
                                .entry(next_d.id.clone())
                                .or_insert_with(|| next_d.clone());
                            let health = next_d.health.unwrap_or(1).max(1);
                            let attack = next_d.attack.unwrap_or(0).max(0);
                            let fresh = MinionInstance {
                                entity_id: before.entity_id,
                                card_id: next_d.id.clone(),
                                owner: player,
                                finish: before.finish,
                                pokemon_type: next_d.pokemon_type,
                                attack,
                                health,
                                max_health: health,
                                keywords: next_d.keywords.clone(),
                                spell_damage: next_d.spell_damage,
                                divine_shield: next_d.keywords.contains(&Keyword::DivineShield),
                                stealth: next_d.keywords.contains(&Keyword::Stealth),
                                frozen: false,
                                status: None,
                                confused_turns: 0,
                                silenced: false,
                                summoning_sick: before.summoning_sick,
                                attacks_this_turn: before.attacks_this_turn,
                                type_guard: before.type_guard,
                                summon_seq: before.summon_seq,
                            };
                            let mut evolved = self.evolved_minion(fresh, &before);
                            // Spell-driven evolution preserves attacks_this_turn to prevent pseudo-Windfury.
                            evolved.attacks_this_turn = before.attacks_this_turn;
                            let has_mega_ring = passive_has_evolve_rush_draw(
                                &self.state.player(player).active_passives,
                            );
                            if has_mega_ring && !evolved.keywords.contains(&Keyword::Rush) {
                                evolved.keywords.push(Keyword::Rush);
                            }
                            let cured_statuses = active_status_kinds_on_minion(&before);
                            let entity_id = evolved.entity_id;
                            self.state.player_mut(player).board[slot] = evolved;
                            self.state
                                .player_mut(player)
                                .battle_stats
                                .evolutions_performed = self
                                .state
                                .player(player)
                                .battle_stats
                                .evolutions_performed
                                .saturating_add(1);
                            self.state.event_queue.push(GameEvent::MinionEvolved {
                                player,
                                entity_id,
                                from_card_id: before.card_id,
                                card_id: next_d.id.clone(),
                            });
                            for status in cured_statuses {
                                self.state.event_queue.push(GameEvent::StatusCleared {
                                    target: TargetRef::Minion(entity_id),
                                    status,
                                });
                            }
                            if has_mega_ring {
                                self.draw_card(player);
                            }
                            self.find_next_stage(player, next_d.dex_id);
                            self.fire_triggers(player, TriggerEvent::YouEvolve, Some(entity_id));
                        } else {
                            let m = &mut self.state.player_mut(player).board[slot];
                            adjust_minion_attack_with_burn(m, *fallback_attack);
                            m.health += *fallback_health;
                            m.max_health += *fallback_health;
                            for _ in 0..*fallback_draw {
                                self.draw_card(player);
                            }
                        }
                    }
                }
            }
            CardEffect::GainTempMana { amount } => {
                let p = self.state.player_mut(player);
                p.mana = (p.mana + *amount).min(MAX_MANA);
            }
            CardEffect::RampMana { amount } => {
                let p = self.state.player_mut(player);
                p.max_mana = (p.max_mana + *amount).min(MAX_MANA);
            }
            CardEffect::DiscoverCard { class_filter } => {
                let _ = build_discover_options(
                    &mut self.state,
                    &self.card_defs,
                    player,
                    *class_filter,
                );
            }
            CardEffect::Combo { base, bonus } => {
                if was_combo_active {
                    if let (
                        CardEffect::DealDamage {
                            amount: base_amt,
                            freeze: base_freeze,
                        },
                        CardEffect::DealDamage {
                            amount: bonus_amt,
                            freeze: bonus_freeze,
                        },
                    ) = (base.as_ref(), bonus.as_ref())
                    {
                        let combined = CardEffect::DealDamage {
                            amount: base_amt.saturating_add(*bonus_amt),
                            freeze: *base_freeze || *bonus_freeze,
                        };
                        self.execute_engine_effect_with_on_hit(
                            player,
                            source,
                            def,
                            &combined,
                            target,
                            choose_one_index,
                            was_combo_active,
                            is_spell,
                            type_burst_charges_remaining,
                            on_hit_status,
                        );
                        return;
                    }
                }
                self.execute_engine_effect_with_on_hit(
                    player,
                    source,
                    def,
                    base,
                    target,
                    choose_one_index,
                    was_combo_active,
                    is_spell,
                    type_burst_charges_remaining,
                    on_hit_status,
                );
                if was_combo_active {
                    self.execute_engine_effect_with_on_hit(
                        player,
                        source,
                        def,
                        bonus,
                        target,
                        choose_one_index,
                        was_combo_active,
                        is_spell,
                        type_burst_charges_remaining,
                        None,
                    );
                }
            }
            CardEffect::ChooseOne { option_a, option_b } => {
                let chosen = if choose_one_index == 1 {
                    option_b
                } else {
                    option_a
                };
                self.execute_engine_effect_with_on_hit(
                    player,
                    source,
                    def,
                    chosen,
                    target,
                    choose_one_index,
                    was_combo_active,
                    is_spell,
                    type_burst_charges_remaining,
                    on_hit_status,
                );
            }
            CardEffect::Compound(effects) => {
                let mut i = 0;
                while i < effects.len() {
                    let sub = &effects[i];
                    let paired_status = match (sub, effects.get(i + 1)) {
                        (
                            CardEffect::DealDamage { .. }
                            | CardEffect::DealDamageToMinion { .. }
                            | CardEffect::Combo { .. },
                            Some(CardEffect::InflictStatus {
                                status,
                                scope: crate::cards::StatusTargetScope::TargetEnemyMinion,
                            }),
                        ) => Some(*status),
                        (
                            CardEffect::DealDamageAoe { .. },
                            Some(CardEffect::InflictStatus {
                                status,
                                scope: crate::cards::StatusTargetScope::AllEnemyMinions,
                            }),
                        ) => Some(*status),
                        _ => None,
                    };
                    if let Some(status) = paired_status {
                        self.execute_engine_effect_with_on_hit(
                            player,
                            source,
                            def,
                            sub,
                            target,
                            choose_one_index,
                            was_combo_active,
                            is_spell,
                            type_burst_charges_remaining,
                            Some(status),
                        );
                        i += 2;
                        continue;
                    }
                    self.execute_engine_effect_with_on_hit(
                        player,
                        source,
                        def,
                        sub,
                        target,
                        choose_one_index,
                        was_combo_active,
                        is_spell,
                        type_burst_charges_remaining,
                        None,
                    );
                    i += 1;
                }
            }
            CardEffect::ChangeMinionType {
                new_type,
                friendly_only,
            } => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => {
                        if *friendly_only {
                            self.state
                                .player(player)
                                .board
                                .iter()
                                .find(|m| m.health > 0)
                                .map(|m| m.entity_id)
                        } else {
                            self.state
                                .player(opponent)
                                .board
                                .iter()
                                .find(|m| m.health > 0 && is_minion_targetable_by(player, m))
                                .or_else(|| {
                                    self.state.player(player).board.iter().find(|m| m.health > 0)
                                })
                                .map(|m| m.entity_id)
                        }
                    }
                };
                if let Some(eid) = target_eid {
                    for pid in [player, opponent] {
                        if let Some(m) = self
                            .state
                            .player_mut(pid)
                            .board
                            .iter_mut()
                            .find(|m| m.entity_id == eid)
                        {
                            let from = m.pokemon_type;
                            m.pokemon_type = *new_type;
                            self.state.event_queue.push(GameEvent::TypeChanged {
                                target: TargetRef::Minion(eid),
                                from,
                                to: *new_type,
                            });
                            break;
                        }
                    }
                }
            }
            CardEffect::GrantAllFriendlyTypeGuard => {
                let ids: Vec<EntityId> = self
                    .state
                    .player(player)
                    .board
                    .iter()
                    .filter(|m| m.health > 0)
                    .map(|m| m.entity_id)
                    .collect();
                let charges_remaining = self.state.player(player).hero.type_burst_charges;
                for eid in ids {
                    if let Some(m) = self
                        .state
                        .player_mut(player)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        m.type_guard = true;
                        self.state.event_queue.push(GameEvent::TypeGuardActivated {
                            player,
                            target: TargetRef::Minion(eid),
                            charges_remaining,
                        });
                    }
                }
            }
            CardEffect::ActivateInverseRoom { turns } => {
                self.state.inverse_type_turns = self.state.inverse_type_turns.max(*turns);
                self.state.event_queue.push(GameEvent::InverseRoomActivated {
                    player,
                    turns: *turns,
                });
            }
            CardEffect::DrainOpponentTypeEnergy { amount } => {
                let opp_hero = &mut self.state.player_mut(opponent).hero;
                opp_hero.type_burst_charges = opp_hero.type_burst_charges.saturating_sub(*amount);
            }
            CardEffect::GainTypeEnergy { amount } => {
                let hero = &mut self.state.player_mut(player).hero;
                if hero.type_burst_charges < DEFAULT_TYPE_BURST_CHARGES {
                    hero.type_burst_charges = hero
                        .type_burst_charges
                        .saturating_add(*amount)
                        .min(DEFAULT_TYPE_BURST_CHARGES);
                }
            }
            CardEffect::CatchEnemyMinion { ball_bonus_pct } => {
                let target_eid = match target {
                    Some(TargetRef::Minion(eid)) => Some(eid),
                    _ => self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .find(|m| m.health > 0 && is_minion_targetable_by(player, m))
                        .map(|m| m.entity_id),
                };
                if let Some(eid) = target_eid {
                    if let Some(pos) = self
                        .state
                        .player(opponent)
                        .board
                        .iter()
                        .position(|m| m.entity_id == eid)
                    {
                        let (hp, max_hp, card_id) = {
                            let m = &self.state.player(opponent).board[pos];
                            (m.health, m.max_health.max(1), m.card_id.clone())
                        };
                        let chance: u8 = if hp <= 1 {
                            100
                        } else {
                            let missing_pct = ((max_hp - hp).max(0) * 100 / max_hp) as u8;
                            let base = if hp <= 2 {
                                75
                            } else {
                                25_u8.saturating_add(((u16::from(missing_pct) * 60) / 100) as u8)
                            };
                            base.saturating_add(*ball_bonus_pct).min(100)
                        };
                        let roll = self.state.rng.gen_range_usize(0..100) as u8;
                        if roll < chance {
                            let caught = self.state.player_mut(opponent).board.remove(pos);
                            self.state.wild_entity_ids.retain(|&id| id != caught.entity_id);
                            let is_shiny = caught.finish == CardFinish::Golden;
                            let is_collectible = CardDatabase::standard_core()
                                .get(&caught.card_id)
                                .is_some_and(|e| e.def.collectible);
                            if is_collectible {
                                self.state
                                    .player_mut(player)
                                    .caught_pokemon
                                    .push((caught.card_id.clone(), is_shiny));
                            }
                            if self.state.player(player).hand.len() < MAX_HAND_SIZE {
                                let new_eid = self.state.alloc_entity_id();
                                if !self.card_defs.contains_key(&caught.card_id) {
                                    if let Some(entry) =
                                        CardDatabase::standard_core().get(&caught.card_id)
                                    {
                                        self.card_defs
                                            .insert(caught.card_id.clone(), entry.def.clone());
                                    }
                                }
                                let base_cost = self
                                    .card_defs
                                    .get(&caught.card_id)
                                    .map(|d| d.cost)
                                    .unwrap_or(1);
                                self.state.player_mut(player).hand.push(CardInstance {
                                    entity_id: new_eid,
                                    card_id: caught.card_id.clone(),
                                    finish: caught.finish,
                                    cost: base_cost.saturating_sub(1),
                                    owner: player,
                                });
                                self.state.event_queue.push(GameEvent::CardDrawn {
                                    player,
                                    entity_id: new_eid,
                                    card_id: caught.card_id.clone(),
                                });
                            }
                            self.state.event_queue.push(GameEvent::WildPokemonCaught {
                                player,
                                entity_id: caught.entity_id,
                                card_id: caught.card_id,
                                shiny: is_shiny,
                            });
                        } else {
                            let _ = apply_damage(
                                &mut self.state,
                                source,
                                TargetRef::Minion(eid),
                                1,
                                None,
                                DamageModifiers::default(),
                            );
                            self.state.event_queue.push(GameEvent::CatchAttemptFailed {
                                player,
                                entity_id: eid,
                                card_id,
                                catch_chance_pct: chance,
                            });
                        }
                    }
                }
            }
        }
    }

    /// Unified typed-damage pipeline used by Attacks, Spells, Battlecries, Hero Powers, and AoEs.
    ///
    /// - Heroes are defensively typeless (`x1`).
    /// - Minions apply Inverse Room, Solid Rock aura (`NegateFriendlyWeakness`), `Resist Berry`
    ///   (`OnIncomingSuperEffective`), `Type Guard`, and `Weakness Policy` (`OnSuperEffectiveDamageTaken`).
    #[allow(clippy::too_many_arguments)]
    fn deal_typed_damage(
        &mut self,
        acting_player: PlayerId,
        source: Option<TargetRef>,
        target: TargetRef,
        base_damage: i32,
        spell_damage: i32,
        attack_type: PokemonType,
        type_burst_charges_remaining: Option<u8>,
        modifiers: DamageModifiers,
    ) -> DamageOutcome {
        let mut secret_canceled = false;
        if let (TargetRef::Minion(eid), Some(_)) = (target, type_burst_charges_remaining) {
            let total = base_damage.saturating_add(spell_damage);
            if total > 0 {
                let found = [PlayerId::P1, PlayerId::P2].into_iter().find_map(|pid| {
                    self.state
                        .player(pid)
                        .board
                        .iter()
                        .find(|m| m.entity_id == eid && m.health > 0)
                        .map(|m| (pid, m.pokemon_type, m.type_guard))
                });
                if let Some((def_owner, def_type, type_guard)) = found {
                    let inverted = self.state.inverse_type_turns > 0;
                    let raw_eff = effective_matchup(attack_type, def_type, inverted);
                    if def_owner != acting_player
                        && raw_eff == Effectiveness::SuperEffective
                        && !type_guard
                        && !board_negates_weakness(&self.state, def_owner)
                    {
                        secret_canceled =
                            self.trigger_incoming_super_effective_secrets(acting_player, def_owner);
                    }
                }
            }
        }

        let resolved = resolve_damage_for_target(
            &self.state,
            Some(acting_player),
            target,
            base_damage,
            spell_damage,
            attack_type,
            type_burst_charges_remaining.is_some(),
            secret_canceled,
        );

        if resolved.guard_triggered {
            if let (Some(owner), Some(def_type), Some(eff_val)) = (
                resolved.defender_owner,
                resolved.defender_type,
                resolved.guard_effectiveness,
            ) {
                self.state.event_queue.push(GameEvent::TypeGuardTriggered {
                    owner,
                    target,
                    attack_type,
                    defender_type: def_type,
                    effectiveness: eff_val,
                    burst_canceled: resolved.burst_canceled_by_guard,
                });
            }
        }

        if let (Some(charges_remaining), Some(eff_val), Some(def_type)) = (
            type_burst_charges_remaining,
            resolved.effectiveness,
            resolved.defender_type,
        ) {
            self.state.event_queue.push(GameEvent::TypeBurstActivated {
                player: acting_player,
                charges_remaining,
                attack_type,
                defender_type: def_type,
                effectiveness: eff_val,
            });
        }

        let mut effective_raw_damage = resolved.raw_damage;
        let mut target_hp_before: Option<i32> = None;
        let weakness_overkill = resolved.effectiveness == Some(Effectiveness::SuperEffective)
            && matches!(target, TargetRef::Minion(_))
            && resolved.defender_owner != Some(acting_player)
            && passive_has_weakness_overkill_burst(
                &self.state.player(acting_player).active_passives,
            );
        if weakness_overkill {
            if let TargetRef::Minion(eid) = target {
                target_hp_before = [PlayerId::P1, PlayerId::P2].into_iter().find_map(|pid| {
                    self.state
                        .player(pid)
                        .board
                        .iter()
                        .find(|m| m.entity_id == eid)
                        .map(|m| m.health)
                });
            }
            if effective_raw_damage > 0 {
                effective_raw_damage =
                    effective_raw_damage.saturating_add((effective_raw_damage / 2).max(1));
            }
        }

        let outcome = apply_damage(
            &mut self.state,
            source,
            target,
            effective_raw_damage,
            resolved.effectiveness,
            modifiers,
        );

        if weakness_overkill {
            if let (Some(hp_before), Some(def_owner)) = (target_hp_before, resolved.defender_owner) {
                if def_owner != acting_player && outcome.actual_damage > hp_before.max(0) {
                    let overkill = outcome.actual_damage - hp_before.max(0);
                    if overkill > 0 {
                        self.apply_damage_to_hero(
                            source,
                            def_owner,
                            overkill,
                            Some(Effectiveness::SuperEffective),
                        );
                    }
                }
            }
        }

        if outcome.actual_damage >= 1
            && outcome.effectiveness == Some(Effectiveness::SuperEffective)
            && matches!(target, TargetRef::Minion(_))
        {
            if let Some(def_owner) = resolved.defender_owner {
                if def_owner != acting_player {
                    self.trigger_super_effective_taken_secrets(acting_player, def_owner, target);
                }
            }
        }

        outcome
    }

    #[allow(clippy::too_many_arguments)]
    fn deal_typed_aoe_damage(
        &mut self,
        acting_player: PlayerId,
        source: Option<TargetRef>,
        targets: &[TargetRef],
        base_damage: i32,
        spell_damage: i32,
        attack_type: PokemonType,
        type_burst_charges_remaining: Option<u8>,
        modifiers: DamageModifiers,
    ) -> Vec<DamageOutcome> {
        let mut outcomes = Vec::with_capacity(targets.len());
        for &target in targets {
            let outcome = self.deal_typed_damage(
                acting_player,
                source,
                target,
                base_damage,
                spell_damage,
                attack_type,
                type_burst_charges_remaining,
                modifiers,
            );
            outcomes.push(outcome);
        }
        outcomes
    }

    /// Triggers defender's `OnIncomingSuperEffective` secrets (e.g. Resist Berry) ONLY on opponent's turn.
    /// Returns `true` if a secret neutralized the incoming Super Effective bonus.
    fn trigger_incoming_super_effective_secrets(
        &mut self,
        acting_player: PlayerId,
        secret_owner: PlayerId,
    ) -> bool {
        if self.state.active_player == secret_owner || acting_player == secret_owner {
            return false;
        }
        let mut secrets = self.state.player(secret_owner).secrets.clone();
        secrets.sort_by_key(|s| s.play_seq);

        for secret in secrets {
            let Some(SecretBehavior::Custom {
                trigger: SecretTrigger::OnIncomingSuperEffective,
                effect,
            }) = self.secret_behavior(&secret.card_id)
            else {
                continue;
            };
            self.consume_secret(secret_owner, &secret);
            if let Some(def) = self
                .card_defs
                .get(&secret.card_id)
                .cloned()
                .or_else(|| CardDatabase::standard_core().get(&secret.card_id).map(|e| e.def.clone()))
            {
                self.execute_engine_effect(
                    secret_owner,
                    Some(TargetRef::Hero(secret_owner)),
                    &def,
                    &effect,
                    None,
                    0,
                    false,
                    true,
                    None,
                );
            }
            return true;
        }
        false
    }

    /// Triggers defender's `OnSuperEffectiveDamageTaken` secrets (e.g. Weakness Policy) ONLY on opponent's turn.
    fn trigger_super_effective_taken_secrets(
        &mut self,
        acting_player: PlayerId,
        secret_owner: PlayerId,
        damaged_target: TargetRef,
    ) {
        if self.state.active_player == secret_owner || acting_player == secret_owner {
            return;
        }
        let mut secrets = self.state.player(secret_owner).secrets.clone();
        secrets.sort_by_key(|s| s.play_seq);

        for secret in secrets {
            let Some(SecretBehavior::Custom {
                trigger: SecretTrigger::OnSuperEffectiveDamageTaken,
                effect,
            }) = self.secret_behavior(&secret.card_id)
            else {
                continue;
            };
            self.consume_secret(secret_owner, &secret);
            if let Some(def) = self
                .card_defs
                .get(&secret.card_id)
                .cloned()
                .or_else(|| CardDatabase::standard_core().get(&secret.card_id).map(|e| e.def.clone()))
            {
                self.execute_engine_effect(
                    secret_owner,
                    Some(TargetRef::Hero(secret_owner)),
                    &def,
                    &effect,
                    Some(damaged_target),
                    0,
                    false,
                    true,
                    None,
                );
            }
        }
    }

    /// Triggers opponent's `OnEnemyCastSpell` / `Counterspell` secrets (ONLY on opponent's turn).
    /// Returns `true` if the spell was countered (cancelled).
    fn trigger_opponent_spell_secrets(&mut self, caster: PlayerId, cast_card_id: &str) -> bool {
        let secret_owner = caster.opponent();
        // Secrets NEVER trigger on their owner's own turn.
        if self.state.active_player == secret_owner {
            return false;
        }

        let mut secrets = self.state.player(secret_owner).secrets.clone();
        secrets.sort_by_key(|s| s.play_seq);

        for secret in secrets {
            let Some(behavior) = self.secret_behavior(&secret.card_id) else {
                continue;
            };
            match behavior {
                SecretBehavior::Counterspell => {
                    self.consume_secret(secret_owner, &secret);
                    self.state.event_queue.push(GameEvent::SpellCountered {
                        caster,
                        card_id: cast_card_id.to_string(),
                    });
                    return true;
                }
                SecretBehavior::Custom {
                    trigger: SecretTrigger::OnEnemyCastSpell,
                    effect,
                } => {
                    self.consume_secret(secret_owner, &secret);
                    if let Some(def) = self
                        .card_defs
                        .get(&secret.card_id)
                        .cloned()
                        .or_else(|| {
                            CardDatabase::standard_core()
                                .get(&secret.card_id)
                                .map(|e| e.def.clone())
                        })
                    {
                        self.execute_engine_effect(
                            secret_owner,
                            Some(TargetRef::Hero(secret_owner)),
                            &def,
                            &effect,
                            None,
                            0,
                            false,
                            true,
                            None,
                        );
                    }
                }
                _ => {}
            }
        }

        false
    }

    /// Triggers opponent's `OnEnemyPlayMinion` secrets (ONLY on opponent's turn).
    fn trigger_opponent_minion_secrets(&mut self, player: PlayerId, minion_id: EntityId) {
        let secret_owner = player.opponent();
        if self.state.active_player == secret_owner {
            return;
        }

        let mut secrets = self.state.player(secret_owner).secrets.clone();
        secrets.sort_by_key(|s| s.play_seq);

        for secret in secrets {
            if !self.is_target_alive(TargetRef::Minion(minion_id))
                || matches!(self.state.phase, GamePhase::GameOver { .. })
            {
                return;
            }
            let Some(SecretBehavior::Custom {
                trigger: SecretTrigger::OnEnemyPlayMinion,
                effect,
            }) = self.secret_behavior(&secret.card_id)
            else {
                continue;
            };
            self.consume_secret(secret_owner, &secret);
            if let Some(def) = self
                .card_defs
                .get(&secret.card_id)
                .cloned()
                .or_else(|| {
                    CardDatabase::standard_core()
                        .get(&secret.card_id)
                        .map(|e| e.def.clone())
                })
            {
                self.execute_engine_effect(
                    secret_owner,
                    Some(TargetRef::Hero(secret_owner)),
                    &def,
                    &effect,
                    Some(TargetRef::Minion(minion_id)),
                    0,
                    false,
                    true,
                    None,
                );
            }
            self.resolve_deaths();
        }
    }

    /// Triggers opponent's attack secrets (`ExplosiveTrap`, `Vaporize`, `Misdirection`,
    /// `Custom { trigger: OnEnemyAttack }`) in ascending `play_seq` order.
    ///
    /// Returns `(attack_cancelled, effective_defender)`.
    fn trigger_opponent_attack_secrets(
        &mut self,
        attacker_owner: PlayerId,
        attacker: TargetRef,
        original_defender: TargetRef,
    ) -> (bool, TargetRef) {
        let secret_owner = attacker_owner.opponent();
        // Secrets NEVER trigger on their owner's own turn.
        if self.state.active_player == secret_owner {
            return (false, original_defender);
        }

        let mut effective_defender = original_defender;
        let mut secrets = self.state.player(secret_owner).secrets.clone();
        secrets.sort_by_key(|s| s.play_seq);

        for secret in secrets {
            // Re-check attacker is still alive before evaluating subsequent secrets.
            if !self.is_target_alive(attacker)
                || matches!(self.state.phase, GamePhase::GameOver { .. })
            {
                return (true, effective_defender);
            }

            let Some(behavior) = self.secret_behavior(&secret.card_id) else {
                continue;
            };

            match behavior {
                SecretBehavior::ExplosiveTrap { damage } => {
                    if effective_defender == TargetRef::Hero(secret_owner) {
                        self.consume_secret(secret_owner, &secret);
                        let mut targets: Vec<TargetRef> = self
                            .state
                            .player(attacker_owner)
                            .board
                            .iter()
                            .map(|m| TargetRef::Minion(m.entity_id))
                            .collect();
                        targets.push(TargetRef::Hero(attacker_owner));
                        let spell_dmg = total_spell_damage(&self.state, secret_owner);
                        apply_aoe_damage(
                            &mut self.state,
                            secret_owner,
                            Some(TargetRef::Hero(secret_owner)),
                            &targets,
                            damage,
                            spell_dmg,
                            secret.pokemon_type,
                            None,
                            DamageModifiers {
                                source_owner: Some(secret_owner),
                                ..DamageModifiers::default()
                            },
                        );
                        self.resolve_deaths();
                        if !self.is_target_alive(attacker)
                            || matches!(self.state.phase, GamePhase::GameOver { .. })
                        {
                            return (true, effective_defender);
                        }
                    }
                }
                SecretBehavior::Vaporize => {
                    if effective_defender == TargetRef::Hero(secret_owner) {
                        if let TargetRef::Minion(atk_eid) = attacker {
                            self.consume_secret(secret_owner, &secret);
                            if let Some(m) = self
                                .state
                                .player_mut(attacker_owner)
                                .board
                                .iter_mut()
                                .find(|m| m.entity_id == atk_eid)
                            {
                                m.health = 0;
                            }
                            self.resolve_deaths();
                            return (true, effective_defender);
                        }
                    }
                }
                SecretBehavior::Misdirection => {
                    if effective_defender == TargetRef::Hero(secret_owner) {
                        if let Some(redirected) = pick_misdirection_target(
                            &mut self.state,
                            attacker,
                            effective_defender,
                        ) {
                            self.consume_secret(secret_owner, &secret);
                            effective_defender = redirected;
                        }
                    }
                }
                SecretBehavior::Custom {
                    trigger: SecretTrigger::OnEnemyAttack,
                    effect,
                } => {
                    self.consume_secret(secret_owner, &secret);
                    if let Some(def) = self
                        .card_defs
                        .get(&secret.card_id)
                        .cloned()
                        .or_else(|| {
                            CardDatabase::standard_core()
                                .get(&secret.card_id)
                                .map(|e| e.def.clone())
                        })
                    {
                        self.execute_engine_effect(
                            secret_owner,
                            Some(TargetRef::Hero(secret_owner)),
                            &def,
                            &effect,
                            Some(attacker),
                            0,
                            false,
                            true,
                            None,
                        );
                    }
                    self.resolve_deaths();
                    if !self.is_target_alive(attacker)
                        || matches!(self.state.phase, GamePhase::GameOver { .. })
                    {
                        return (true, effective_defender);
                    }
                }
                _ => {}
            }
        }

        (!self.is_target_alive(attacker), effective_defender)
    }

    fn consume_secret(&mut self, owner: PlayerId, secret: &SecretInstance) {
        self.state
            .player_mut(owner)
            .secrets
            .retain(|s| s.entity_id != secret.entity_id);
        self.state.player_mut(owner).battle_stats.secrets_triggered = self
            .state
            .player(owner)
            .battle_stats
            .secrets_triggered
            .saturating_add(1);
        self.state.event_queue.push(GameEvent::SecretTriggered {
            owner,
            entity_id: secret.entity_id,
            card_id: secret.card_id.clone(),
        });
    }

    fn is_target_alive(&self, target: TargetRef) -> bool {
        match target {
            TargetRef::Hero(pid) => self.state.player(pid).hero.hp > 0,
            TargetRef::Minion(eid) => [PlayerId::P1, PlayerId::P2].into_iter().any(|pid| {
                self.state
                    .player(pid)
                    .board
                    .iter()
                    .any(|m| m.entity_id == eid && m.health > 0)
            }),
        }
    }

    fn apply_damage_to_target(
        &mut self,
        source: Option<TargetRef>,
        target: TargetRef,
        amount: i32,
        effectiveness: Option<crate::type_chart::Effectiveness>,
    ) {
        apply_damage(
            &mut self.state,
            source,
            target,
            amount,
            effectiveness,
            DamageModifiers::default(),
        );
    }

    fn apply_damage_to_hero(
        &mut self,
        source: Option<TargetRef>,
        player: PlayerId,
        amount: i32,
        effectiveness: Option<crate::type_chart::Effectiveness>,
    ) {
        apply_damage(
            &mut self.state,
            source,
            TargetRef::Hero(player),
            amount,
            effectiveness,
            DamageModifiers::default(),
        );
    }

    fn apply_healing_to_target(
        &mut self,
        source: Option<TargetRef>,
        target: TargetRef,
        amount: i32,
    ) {
        apply_healing(&mut self.state, source, target, amount);
    }
}

/// Returns true if executing `effect` opens a pending Discover modal prompt.
/// Used to skip repeating Discover prompts on `DoubleBattlecry` / `EchoFirstSpell`.
fn effect_contains_discover(effect: &CardEffect) -> bool {
    match effect {
        CardEffect::DiscoverCard { .. } => true,
        CardEffect::Combo { base, bonus } => {
            effect_contains_discover(base) || effect_contains_discover(bonus)
        }
        CardEffect::ChooseOne { option_a, option_b } => {
            effect_contains_discover(option_a) || effect_contains_discover(option_b)
        }
        CardEffect::Compound(steps) => steps.iter().any(effect_contains_discover),
        _ => false,
    }
}
