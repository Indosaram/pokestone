//! Authoritative, deterministic Hearthstone-rules turn loop and match engine.
//!
//! Covers match initialization, coin flip, mulligan, turn progression, mana/coin/overload,
//! 10-card overdraw burn, escalating fatigue, 7-minion board cap, weapon & minion combat,
//! play-order Death Processing Phase, and legal action generation.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::events::GameEvent;
use crate::type_chart::apply_type_damage;
use crate::types::{
    CardDef, CardFinish, CardInstance, CardKind, EngineError, EntityId, GameAction, GamePhase,
    GameState, HeroClass, Keyword, MinionInstance, PlayerId, PokemonType, Rarity, SecretInstance,
    TargetRef, ValidAction, WeaponState, MAX_BOARD_SIZE, MAX_HAND_SIZE, MAX_MANA,
};

/// Canonical card ID for The Coin granted to the second player.
pub const THE_COIN_CARD_ID: &str = "the_coin";

/// Canonical token ID for Electric hero power (1/1 Pichu).
pub const TOKEN_PICHU_ID: &str = "token_pichu";

/// Canonical token ID for Water hero power (1/1 Water Totem).
pub const TOKEN_WATER_TOTEM_ID: &str = "token_water_totem";

/// Canonical weapon ID for Dark-Poison hero power (1/2 Wicked Knife / Poison Fang).
pub const TOKEN_POISON_DAGGER_ID: &str = "token_poison_dagger";

/// Maximum active secrets allowed per player (Hearthstone standard).
pub const MAX_SECRETS: usize = 5;

/// Cost of every standard 2-mana Hero Power.
pub const HERO_POWER_COST: u8 = 2;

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

        // Deterministically shuffle both decks.
        let mut p1_cards = std::mem::take(&mut state.player_mut(PlayerId::P1).deck);
        state.rng.shuffle(&mut p1_cards);
        state.player_mut(PlayerId::P1).deck = p1_cards;

        let mut p2_cards = std::mem::take(&mut state.player_mut(PlayerId::P2).deck);
        state.rng.shuffle(&mut p2_cards);
        state.player_mut(PlayerId::P2).deck = p2_cards;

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

        let mut engine = Self {
            state,
            card_defs,
            deathrattles: HashMap::new(),
        };

        // First player draws 3 cards; second player draws 4 cards.
        for _ in 0..3 {
            engine.draw_card(first_player);
        }
        for _ in 0..4 {
            engine.draw_card(second_player);
        }

        Ok(engine)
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

        match action {
            GameAction::Mulligan {
                player,
                replace_indices,
            } => self.handle_mulligan(player, replace_indices),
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
            p.overloaded_mana = p.next_turn_overload;
            p.next_turn_overload = 0;
            p.mana = p.max_mana.saturating_sub(p.overloaded_mana);
            p.cards_played_this_turn = 0;
            p.hero.hero_power_used = false;
            p.hero.attacks_this_turn = 0;
            for minion in &mut p.board {
                minion.summoning_sick = false;
                minion.attacks_this_turn = 0;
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

        // Hearthstone freeze expiration: frozen characters that could not attack unfreeze at owner's turn end.
        {
            let p = self.state.player_mut(player);
            if p.hero.frozen && p.hero.attacks_this_turn == 0 {
                p.hero.frozen = false;
            }
            for minion in &mut p.board {
                if minion.frozen && !minion.summoning_sick && minion.attacks_this_turn == 0 {
                    minion.frozen = false;
                }
            }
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

    fn handle_play_card(
        &mut self,
        player: PlayerId,
        hand_index: usize,
        target: Option<TargetRef>,
        position: Option<usize>,
        _choose_one_index: Option<usize>,
        apply_type_effectiveness: bool,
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

        if p_state.mana < card.cost {
            return Err(EngineError::InsufficientMana {
                required: card.cost,
                available: p_state.mana,
            });
        }

        if apply_type_effectiveness && p_state.hero.type_burst_charges == 0 {
            return Err(EngineError::NoTypeBurstCharges);
        }

        // Validate kind-specific constraints BEFORE mutating state.
        match def.kind {
            CardKind::Minion => {
                if p_state.board.len() >= MAX_BOARD_SIZE {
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
        }

        // --- All validations passed; begin state mutation ---
        let played_card = self.state.player_mut(player).hand.remove(hand_index);
        {
            let p = self.state.player_mut(player);
            p.mana -= played_card.cost;
            p.cards_played_this_turn += 1;
            if def.overload > 0 {
                p.next_turn_overload = p.next_turn_overload.saturating_add(def.overload);
            }
        }

        self.state.event_queue.push(GameEvent::CardPlayed {
            player,
            entity_id: played_card.entity_id,
            card_id: played_card.card_id.clone(),
            cost_paid: played_card.cost,
            type_burst_used: apply_type_effectiveness,
        });

        match def.kind {
            CardKind::Minion => {
                let summon_seq = self.state.alloc_summon_seq();
                let health = def.health.unwrap_or(1).max(1);
                let attack = def.attack.unwrap_or(0).max(0);
                let divine_shield = def.keywords.contains(&Keyword::DivineShield);
                let stealth = def.keywords.contains(&Keyword::Stealth);

                let minion = MinionInstance {
                    entity_id: played_card.entity_id,
                    card_id: played_card.card_id.clone(),
                    owner: player,
                    finish: played_card.finish,
                    pokemon_type: def.pokemon_type,
                    attack,
                    health,
                    max_health: health,
                    keywords: def.keywords.clone(),
                    spell_damage: def.spell_damage,
                    divine_shield,
                    stealth,
                    frozen: false,
                    silenced: false,
                    summoning_sick: true,
                    attacks_this_turn: 0,
                    summon_seq,
                };

                let pos = position.unwrap_or(self.state.player(player).board.len());
                self.state.player_mut(player).board.insert(pos, minion);
                self.state.event_queue.push(GameEvent::MinionSummoned {
                    player,
                    entity_id: played_card.entity_id,
                    card_id: played_card.card_id,
                    position: pos,
                    summon_seq,
                });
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
                self.state.event_queue.push(GameEvent::WeaponEquipped {
                    player,
                    entity_id: played_card.entity_id,
                    card_id: played_card.card_id,
                });
            }
            CardKind::Spell => {
                if played_card.card_id == THE_COIN_CARD_ID {
                    let p = self.state.player_mut(player);
                    p.mana = (p.mana + 1).min(MAX_MANA);
                } else if let (Some(base_dmg), Some(tgt)) = (def.attack, target) {
                    let spell_dmg: i32 = self
                        .state
                        .player(player)
                        .board
                        .iter()
                        .filter(|m| !m.silenced)
                        .map(|m| m.spell_damage)
                        .sum();
                    if apply_type_effectiveness {
                        self.state.player_mut(player).hero.type_burst_charges -= 1;
                        let charges_remaining = self.state.player(player).hero.type_burst_charges;
                        let def_type = self.target_pokemon_type(tgt).unwrap_or(PokemonType::Normal);
                        let (dmg, eff) =
                            apply_type_damage(base_dmg, spell_dmg, def.pokemon_type, def_type);
                        self.state.event_queue.push(GameEvent::TypeBurstActivated {
                            player,
                            charges_remaining,
                            attack_type: def.pokemon_type,
                            defender_type: def_type,
                            effectiveness: eff,
                        });
                        self.apply_damage_to_target(
                            Some(TargetRef::Hero(player)),
                            tgt,
                            dmg,
                            Some(eff),
                        );
                    } else {
                        let dmg = base_dmg.saturating_add(spell_dmg).max(0);
                        self.apply_damage_to_target(Some(TargetRef::Hero(player)), tgt, dmg, None);
                    }
                }
            }
            CardKind::Secret => {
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

        if apply_type_effectiveness && self.state.player(player).hero.type_burst_charges == 0 {
            return Err(EngineError::NoTypeBurstCharges);
        }

        let opponent = player.opponent();

        // Validate attacker.
        let (atk_value, atk_type, rush_only) = match attacker {
            TargetRef::Minion(eid) => {
                let minion = self
                    .state
                    .player(player)
                    .board
                    .iter()
                    .find(|m| m.entity_id == eid)
                    .ok_or(EngineError::EntityNotFound(eid))?;

                if minion.attack <= 0 {
                    return Err(EngineError::IllegalAction(
                        "minion with 0 attack cannot attack".to_string(),
                    ));
                }
                if minion.frozen {
                    return Err(EngineError::IllegalAction(
                        "frozen minion cannot attack".to_string(),
                    ));
                }
                if minion.attacks_this_turn >= minion.max_attacks_per_turn() {
                    return Err(EngineError::IllegalAction(
                        "minion has already used all attacks this turn".to_string(),
                    ));
                }

                let rush_only = if minion.summoning_sick {
                    if minion.has_keyword(Keyword::Charge) {
                        false
                    } else if minion.has_keyword(Keyword::Rush) {
                        true
                    } else {
                        return Err(EngineError::IllegalAction(
                            "summoning-sick minion without Charge or Rush cannot attack"
                                .to_string(),
                        ));
                    }
                } else {
                    false
                };

                (minion.attack, minion.pokemon_type, rush_only)
            }
            TargetRef::Hero(h_player) => {
                if h_player != player {
                    return Err(EngineError::IllegalAction(
                        "cannot attack with opponent's hero".to_string(),
                    ));
                }
                let hero = &self.state.player(player).hero;
                if hero.frozen {
                    return Err(EngineError::IllegalAction(
                        "frozen hero cannot attack".to_string(),
                    ));
                }
                let weapon = hero.weapon.as_ref().ok_or_else(|| {
                    EngineError::IllegalAction("hero has no weapon equipped".to_string())
                })?;
                if weapon.attack <= 0 || weapon.durability == 0 {
                    return Err(EngineError::IllegalAction(
                        "hero weapon cannot attack".to_string(),
                    ));
                }
                let max_attacks = if weapon.keywords.contains(&Keyword::Windfury) {
                    2
                } else {
                    1
                };
                if hero.attacks_this_turn >= max_attacks {
                    return Err(EngineError::IllegalAction(
                        "hero has already attacked this turn".to_string(),
                    ));
                }
                (weapon.attack, weapon.pokemon_type, false)
            }
        };

        // Validate defender.
        let opp_has_taunt = self
            .state
            .player(opponent)
            .board
            .iter()
            .any(|m| m.has_keyword(Keyword::Taunt) && !m.stealth);

        let (def_counter_attack, def_type) = match defender {
            TargetRef::Hero(h_player) => {
                if h_player != opponent {
                    return Err(EngineError::InvalidTarget(
                        "cannot attack your own hero".to_string(),
                    ));
                }
                if rush_only {
                    return Err(EngineError::IllegalAction(
                        "Rush minion cannot attack enemy hero on the turn it is summoned"
                            .to_string(),
                    ));
                }
                if opp_has_taunt {
                    return Err(EngineError::InvalidTarget(
                        "must attack a minion with Taunt".to_string(),
                    ));
                }
                // Opponent hero NEVER deals counter-damage on the active player's turn.
                (0, self.state.player(opponent).hero.primary_type)
            }
            TargetRef::Minion(def_eid) => {
                let def_minion = self
                    .state
                    .player(opponent)
                    .board
                    .iter()
                    .find(|m| m.entity_id == def_eid)
                    .ok_or_else(|| {
                        EngineError::InvalidTarget(format!(
                            "defender {:?} is not an enemy minion",
                            def_eid
                        ))
                    })?;

                if def_minion.stealth {
                    return Err(EngineError::InvalidTarget(
                        "cannot attack a stealthed minion".to_string(),
                    ));
                }
                if opp_has_taunt && !def_minion.has_keyword(Keyword::Taunt) {
                    return Err(EngineError::InvalidTarget(
                        "must attack a minion with Taunt".to_string(),
                    ));
                }
                (def_minion.attack.max(0), def_minion.pokemon_type)
            }
        };

        // --- All validations passed; resolve combat ---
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
                    m.stealth = false;
                }
            }
            TargetRef::Hero(_) => {
                self.state.player_mut(player).hero.attacks_this_turn += 1;
            }
        }

        // Attacker deals damage to defender.
        if apply_type_effectiveness {
            self.state.player_mut(player).hero.type_burst_charges -= 1;
            let charges_remaining = self.state.player(player).hero.type_burst_charges;
            let (final_dmg, eff) = apply_type_damage(atk_value, 0, atk_type, def_type);
            self.state.event_queue.push(GameEvent::TypeBurstActivated {
                player,
                charges_remaining,
                attack_type: atk_type,
                defender_type: def_type,
                effectiveness: eff,
            });
            self.apply_damage_to_target(Some(attacker), defender, final_dmg, Some(eff));
        } else {
            self.apply_damage_to_target(Some(attacker), defender, atk_value, None);
        }

        // Defender deals counter-damage ONLY if defender is a minion with >0 attack.
        if def_counter_attack > 0 {
            self.apply_damage_to_target(Some(defender), attacker, def_counter_attack, None);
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
            HeroClass::Electric | HeroClass::Water => {
                if p_state.board.len() >= MAX_BOARD_SIZE {
                    return Err(EngineError::BoardFull);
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

        self.state.event_queue.push(GameEvent::HeroPowerUsed {
            player,
            target,
            type_burst_used: apply_type_effectiveness,
        });

        match class {
            HeroClass::Esper => {
                let tgt = target.expect("validated target");
                if apply_type_effectiveness {
                    self.state.player_mut(player).hero.type_burst_charges -= 1;
                    let charges_remaining = self.state.player(player).hero.type_burst_charges;
                    let def_type = self.target_pokemon_type(tgt).unwrap_or(PokemonType::Normal);
                    let (dmg, eff) = apply_type_damage(1, 0, primary_type, def_type);
                    self.state.event_queue.push(GameEvent::TypeBurstActivated {
                        player,
                        charges_remaining,
                        attack_type: primary_type,
                        defender_type: def_type,
                        effectiveness: eff,
                    });
                    self.apply_damage_to_target(
                        Some(TargetRef::Hero(player)),
                        tgt,
                        dmg,
                        Some(eff),
                    );
                } else {
                    self.apply_damage_to_target(Some(TargetRef::Hero(player)), tgt, 1, None);
                }
            }
            HeroClass::SteelRock => {
                self.state.player_mut(player).hero.armor += 2;
            }
            HeroClass::Fire => {
                let opp = player.opponent();
                let tgt = TargetRef::Hero(opp);
                if apply_type_effectiveness {
                    self.state.player_mut(player).hero.type_burst_charges -= 1;
                    let charges_remaining = self.state.player(player).hero.type_burst_charges;
                    let def_type = self.state.player(opp).hero.primary_type;
                    let (dmg, eff) = apply_type_damage(2, 0, primary_type, def_type);
                    self.state.event_queue.push(GameEvent::TypeBurstActivated {
                        player,
                        charges_remaining,
                        attack_type: primary_type,
                        defender_type: def_type,
                        effectiveness: eff,
                    });
                    self.apply_damage_to_target(
                        Some(TargetRef::Hero(player)),
                        tgt,
                        dmg,
                        Some(eff),
                    );
                } else {
                    self.apply_damage_to_target(Some(TargetRef::Hero(player)), tgt, 2, None);
                }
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
                self.state.event_queue.push(GameEvent::WeaponEquipped {
                    player,
                    entity_id,
                    card_id: TOKEN_POISON_DAGGER_ID.to_string(),
                });
            }
            HeroClass::Water => {
                self.summon_token(player, TOKEN_WATER_TOTEM_ID)?;
            }
            HeroClass::Ghost => {
                self.apply_damage_to_hero(Some(TargetRef::Hero(player)), player, 2, None);
                self.draw_card(player);
            }
            HeroClass::Grass => {
                self.state.player_mut(player).hero.armor += 1;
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
            .ok_or_else(|| EngineError::CardNotFound(card_id.to_string()))?
            .clone();

        let entity_id = self.state.alloc_entity_id();
        let summon_seq = self.state.alloc_summon_seq();
        let health = def.health.unwrap_or(1).max(1);
        let attack = def.attack.unwrap_or(0).max(0);
        let divine_shield = def.keywords.contains(&Keyword::DivineShield);
        let stealth = def.keywords.contains(&Keyword::Stealth);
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
            keywords: def.keywords,
            spell_damage: def.spell_damage,
            divine_shield,
            stealth,
            frozen: false,
            silenced: false,
            summoning_sick: true,
            attacks_this_turn: 0,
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

            // 4. Emit MinionDied events in play-order.
            for dead in &wave_dead {
                self.state.event_queue.push(GameEvent::MinionDied {
                    owner: dead.owner,
                    entity_id: dead.entity_id,
                    card_id: dead.card_id.clone(),
                    summon_seq: dead.summon_seq,
                });
            }

            // 5. Queue and execute Deathrattles strictly in play-order (`summon_seq`).
            let deathrattle_queue: Vec<DeadMinion> = wave_dead
                .iter()
                .filter(|d| d.had_deathrattle)
                .cloned()
                .collect();

            all_dead.extend(wave_dead);

            for dr in deathrattle_queue {
                self.state.event_queue.push(GameEvent::DeathrattleTriggered {
                    owner: dr.owner,
                    entity_id: dr.entity_id,
                    card_id: dr.card_id.clone(),
                });

                if let Some(effect) = self.deathrattles.get(&dr.card_id).cloned() {
                    self.execute_deathrattle_effect(&dr, effect);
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
        match effect {
            DeathrattleEffect::DamageBothHeroes(amount) => {
                self.apply_damage_to_hero(
                    Some(TargetRef::Minion(dr.entity_id)),
                    PlayerId::P1,
                    amount,
                    None,
                );
                self.apply_damage_to_hero(
                    Some(TargetRef::Minion(dr.entity_id)),
                    PlayerId::P2,
                    amount,
                    None,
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
                self.apply_damage_to_hero(
                    Some(TargetRef::Minion(dr.entity_id)),
                    target_player,
                    amount,
                    None,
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
                    if card.cost > p_state.mana {
                        continue;
                    }
                    let Some(def) = self.card_defs.get(&card.card_id) else {
                        continue;
                    };

                    match def.kind {
                        CardKind::Minion => {
                            if p_state.board.len() < MAX_BOARD_SIZE {
                                for pos in 0..=p_state.board.len() {
                                    actions.push(ValidAction {
                                        action: GameAction::PlayCard {
                                            player,
                                            hand_index,
                                            target: None,
                                            position: Some(pos),
                                            choose_one_index: None,
                                            apply_type_effectiveness: false,
                                        },
                                        can_apply_type_effectiveness: false,
                                    });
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
                            if card.card_id == THE_COIN_CARD_ID || def.attack.is_none() {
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
                            } else {
                                for tgt in self.all_targetable_characters(player) {
                                    actions.push(ValidAction {
                                        action: GameAction::PlayCard {
                                            player,
                                            hand_index,
                                            target: Some(tgt),
                                            position: None,
                                            choose_one_index: None,
                                            apply_type_effectiveness: false,
                                        },
                                        can_apply_type_effectiveness: can_burst,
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
                    .filter(|m| m.has_keyword(Keyword::Taunt) && !m.stealth)
                    .map(|m| TargetRef::Minion(m.entity_id))
                    .collect();

                let legal_minion_defenders: Vec<TargetRef> = if !taunt_minions.is_empty() {
                    taunt_minions
                } else {
                    opp_state
                        .board
                        .iter()
                        .filter(|m| !m.stealth)
                        .map(|m| TargetRef::Minion(m.entity_id))
                        .collect()
                };
                let can_attack_enemy_hero = !opp_state
                    .board
                    .iter()
                    .any(|m| m.has_keyword(Keyword::Taunt) && !m.stealth);

                for minion in &p_state.board {
                    if minion.attack <= 0
                        || minion.frozen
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
                            can_apply_type_effectiveness: can_burst,
                        });
                    }
                }

                // Hero attack with equipped weapon.
                if !p_state.hero.frozen {
                    if let Some(weapon) = &p_state.hero.weapon {
                        let max_hero_attacks = if weapon.keywords.contains(&Keyword::Windfury) {
                            2
                        } else {
                            1
                        };
                        if weapon.attack > 0
                            && weapon.durability > 0
                            && p_state.hero.attacks_this_turn < max_hero_attacks
                        {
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
                                    can_apply_type_effectiveness: can_burst,
                                });
                            }
                        }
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
                                    can_apply_type_effectiveness: can_burst,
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
                        HeroClass::Electric | HeroClass::Water => {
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
                        HeroClass::Fire => {
                            actions.push(ValidAction {
                                action: GameAction::UseHeroPower {
                                    player,
                                    target: None,
                                    apply_type_effectiveness: false,
                                },
                                can_apply_type_effectiveness: can_burst,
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

                // 4. End Turn is always legal during Main phase for the active player.
                actions.push(ValidAction {
                    action: GameAction::EndTurn { player },
                    can_apply_type_effectiveness: false,
                });

                actions
            }
        }
    }

    fn all_targetable_characters(&self, acting_player: PlayerId) -> Vec<TargetRef> {
        let mut targets = vec![
            TargetRef::Hero(PlayerId::P1),
            TargetRef::Hero(PlayerId::P2),
        ];
        for pid in [PlayerId::P1, PlayerId::P2] {
            for m in &self.state.player(pid).board {
                if pid != acting_player && m.stealth {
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
                        if pid != acting_player && m.stealth {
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

    fn target_pokemon_type(&self, target: TargetRef) -> Option<PokemonType> {
        match target {
            TargetRef::Hero(pid) => Some(self.state.player(pid).hero.primary_type),
            TargetRef::Minion(eid) => [PlayerId::P1, PlayerId::P2]
                .into_iter()
                .find_map(|pid| {
                    self.state
                        .player(pid)
                        .board
                        .iter()
                        .find(|m| m.entity_id == eid)
                        .map(|m| m.pokemon_type)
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
        if amount <= 0 {
            self.state.event_queue.push(GameEvent::DamageDealt {
                source,
                target,
                amount: 0,
                effectiveness,
            });
            return;
        }

        match target {
            TargetRef::Hero(pid) => self.apply_damage_to_hero(source, pid, amount, effectiveness),
            TargetRef::Minion(eid) => {
                for pid in [PlayerId::P1, PlayerId::P2] {
                    if let Some(m) = self
                        .state
                        .player_mut(pid)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        if m.divine_shield {
                            m.divine_shield = false;
                            self.state
                                .event_queue
                                .push(GameEvent::DivineShieldPopped { entity_id: eid });
                            return;
                        }
                        m.health -= amount;
                        self.state.event_queue.push(GameEvent::DamageDealt {
                            source,
                            target,
                            amount,
                            effectiveness,
                        });
                        return;
                    }
                }
            }
        }
    }

    fn apply_damage_to_hero(
        &mut self,
        source: Option<TargetRef>,
        player: PlayerId,
        amount: i32,
        effectiveness: Option<crate::type_chart::Effectiveness>,
    ) {
        if amount <= 0 {
            self.state.event_queue.push(GameEvent::DamageDealt {
                source,
                target: TargetRef::Hero(player),
                amount: 0,
                effectiveness,
            });
            return;
        }
        let hero = &mut self.state.player_mut(player).hero;
        let armor_absorbed = (hero.armor as i32).min(amount);
        hero.armor -= armor_absorbed as u32;
        let remaining = amount - armor_absorbed;
        hero.hp -= remaining;

        self.state.event_queue.push(GameEvent::DamageDealt {
            source,
            target: TargetRef::Hero(player),
            amount,
            effectiveness,
        });
    }

    fn apply_healing_to_target(
        &mut self,
        source: Option<TargetRef>,
        target: TargetRef,
        amount: i32,
    ) {
        if amount <= 0 {
            return;
        }
        match target {
            TargetRef::Hero(pid) => {
                let hero = &mut self.state.player_mut(pid).hero;
                let before = hero.hp;
                hero.hp = (hero.hp + amount).min(hero.max_hp);
                let healed = hero.hp - before;
                if healed > 0 {
                    self.state.event_queue.push(GameEvent::HealingApplied {
                        source,
                        target,
                        amount: healed,
                    });
                }
            }
            TargetRef::Minion(eid) => {
                for pid in [PlayerId::P1, PlayerId::P2] {
                    if let Some(m) = self
                        .state
                        .player_mut(pid)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        let before = m.health;
                        m.health = (m.health + amount).min(m.max_health);
                        let healed = m.health - before;
                        if healed > 0 {
                            self.state.event_queue.push(GameEvent::HealingApplied {
                                source,
                                target,
                                amount: healed,
                            });
                        }
                        return;
                    }
                }
            }
        }
    }
}
