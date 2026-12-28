//! The 9 playable Pokemon classes and their 2-mana Hearthstone-semantics hero powers.

use serde::{Deserialize, Serialize};

use crate::cards::{CardAssetMeta, CardDatabase, EffectOutcome};
use crate::events::GameEvent;
use crate::type_chart::apply_type_damage;
use crate::types::{
    CardFinish, EngineError, GameState, HeroClass, Keyword, MinionInstance, PlayerId, PokemonType,
    TargetRef, WeaponState, MAX_BOARD_SIZE, MAX_HAND_SIZE,
};

/// Standard mana cost for all 9 base hero powers.
pub const HERO_POWER_COST: u8 = 2;

/// Token ID summoned by Electric's Hero Power (`Call Pichu`).
pub const TOKEN_PICHU_ID: &str = "token_pichu";

/// The 4 Water Totem token IDs summoned by Water's Hero Power (`Water Totem`).
pub const WATER_TOTEM_IDS: [&str; 4] = [
    "token_water_totem_healing",
    "token_water_totem_taunt",
    "token_water_totem_spell",
    "token_water_totem_searing",
];

/// Executable effect specification for each class's 2-mana Hero Power.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeroPowerEffect {
    /// Esper (Sabrina/Mewtwo): Deal 1 damage to any target.
    DealDamageAnyTarget(i32),
    /// SteelRock (Steven/Metagross): Gain 2 Armor.
    GainArmor(u32),
    /// Fire (Red/Charizard): Deal 2 damage to the enemy hero.
    DealDamageEnemyHero(i32),
    /// Electric (Surge/Pikachu): Summon a 1/1 Pichu token.
    SummonPichu,
    /// Fairy (Valerie/Sylveon): Restore 2 Health to any target.
    RestoreHealthAnyTarget(i32),
    /// DarkPoison (Giovanni/Greninja): Equip a 1/2 Poison Dagger weapon.
    EquipPoisonDagger { attack: i32, durability: u32 },
    /// Water (Misty/Gyarados): Summon a random non-duplicate Water Totem.
    SummonRandomWaterTotem,
    /// Ghost (Agatha/Gengar): Draw a card and take 2 damage.
    DrawCardTakeDamage { self_damage: i32 },
    /// Grass (Erika/Venusaur): +1 Attack this turn and +1 Armor.
    GainAttackAndArmor { attack: i32, armor: u32 },
}

/// Definition of a class's 2-mana Hero Power.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeroPowerDef {
    pub name: String,
    pub cost: u8,
    pub requires_target: bool,
    pub description: String,
    pub effect: HeroPowerEffect,
}

/// Complete metadata for one of the 9 playable Pokemon classes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeroClassMeta {
    pub hero_id: String,
    pub class: HeroClass,
    pub hs_archetype: String,
    pub trainer_name: String,
    pub pokemon_name: String,
    pub dex_id: u16,
    pub primary_type: PokemonType,
    pub board_theme_id: String,
    pub hero_power: HeroPowerDef,
    pub assets: CardAssetMeta,
}

/// Returns metadata for a single `HeroClass`, matching `apps/web/src/assets/manifest.json` 1:1.
pub fn hero_class_meta(class: HeroClass) -> HeroClassMeta {
    match class {
        HeroClass::Esper => HeroClassMeta {
            hero_id: "hero_esper".to_string(),
            class: HeroClass::Esper,
            hs_archetype: "Mage".to_string(),
            trainer_name: "Sabrina".to_string(),
            pokemon_name: "Mewtwo".to_string(),
            dex_id: 150,
            primary_type: PokemonType::Psychic,
            board_theme_id: "saffron-psychic-gym".to_string(),
            hero_power: HeroPowerDef {
                name: "Psybeam".to_string(),
                cost: HERO_POWER_COST,
                requires_target: true,
                description: "Deal 1 damage to any target.".to_string(),
                effect: HeroPowerEffect::DealDamageAnyTarget(1),
            },
            assets: CardAssetMeta::for_dex(150),
        },
        HeroClass::SteelRock => HeroClassMeta {
            hero_id: "hero_steel_rock".to_string(),
            class: HeroClass::SteelRock,
            hs_archetype: "Warrior".to_string(),
            trainer_name: "Steven".to_string(),
            pokemon_name: "Metagross".to_string(),
            dex_id: 376,
            primary_type: PokemonType::Steel,
            board_theme_id: "pewter-rock-arena".to_string(),
            hero_power: HeroPowerDef {
                name: "Iron Defense".to_string(),
                cost: HERO_POWER_COST,
                requires_target: false,
                description: "Gain 2 Armor.".to_string(),
                effect: HeroPowerEffect::GainArmor(2),
            },
            assets: CardAssetMeta::for_dex(376),
        },
        HeroClass::Fire => HeroClassMeta {
            hero_id: "hero_fire".to_string(),
            class: HeroClass::Fire,
            hs_archetype: "Hunter".to_string(),
            trainer_name: "Red".to_string(),
            pokemon_name: "Charizard".to_string(),
            dex_id: 6,
            primary_type: PokemonType::Fire,
            board_theme_id: "cinnabar-volcano-caldera".to_string(),
            hero_power: HeroPowerDef {
                name: "Ember Shot".to_string(),
                cost: HERO_POWER_COST,
                requires_target: false,
                description: "Deal 2 damage to the enemy hero.".to_string(),
                effect: HeroPowerEffect::DealDamageEnemyHero(2),
            },
            assets: CardAssetMeta::for_dex(6),
        },
        HeroClass::Electric => HeroClassMeta {
            hero_id: "hero_electric".to_string(),
            class: HeroClass::Electric,
            hs_archetype: "Paladin".to_string(),
            trainer_name: "Surge".to_string(),
            pokemon_name: "Pikachu".to_string(),
            dex_id: 25,
            primary_type: PokemonType::Electric,
            board_theme_id: "vermilion-power-plant".to_string(),
            hero_power: HeroPowerDef {
                name: "Call Pichu".to_string(),
                cost: HERO_POWER_COST,
                requires_target: false,
                description: "Summon a 1/1 Pichu token.".to_string(),
                effect: HeroPowerEffect::SummonPichu,
            },
            assets: CardAssetMeta::for_dex(25),
        },
        HeroClass::Fairy => HeroClassMeta {
            hero_id: "hero_fairy".to_string(),
            class: HeroClass::Fairy,
            hs_archetype: "Priest".to_string(),
            trainer_name: "Valerie".to_string(),
            pokemon_name: "Sylveon".to_string(),
            dex_id: 700,
            primary_type: PokemonType::Fairy,
            board_theme_id: "laverre-fairy-garden".to_string(),
            hero_power: HeroPowerDef {
                name: "Wish Heal".to_string(),
                cost: HERO_POWER_COST,
                requires_target: true,
                description: "Restore 2 Health to any target.".to_string(),
                effect: HeroPowerEffect::RestoreHealthAnyTarget(2),
            },
            assets: CardAssetMeta::for_dex(700),
        },
        HeroClass::DarkPoison => HeroClassMeta {
            hero_id: "hero_dark_poison".to_string(),
            class: HeroClass::DarkPoison,
            hs_archetype: "Rogue".to_string(),
            trainer_name: "Giovanni".to_string(),
            pokemon_name: "Greninja".to_string(),
            dex_id: 658,
            primary_type: PokemonType::Dark,
            board_theme_id: "celadon-rocket-hideout".to_string(),
            hero_power: HeroPowerDef {
                name: "Shadow Kunai".to_string(),
                cost: HERO_POWER_COST,
                requires_target: false,
                description: "Equip a 1/2 Poison Dagger weapon.".to_string(),
                effect: HeroPowerEffect::EquipPoisonDagger {
                    attack: 1,
                    durability: 2,
                },
            },
            assets: CardAssetMeta::for_dex(658),
        },
        HeroClass::Water => HeroClassMeta {
            hero_id: "hero_water".to_string(),
            class: HeroClass::Water,
            hs_archetype: "Shaman".to_string(),
            trainer_name: "Misty".to_string(),
            pokemon_name: "Gyarados".to_string(),
            dex_id: 130,
            primary_type: PokemonType::Water,
            board_theme_id: "cerulean-water-stadium".to_string(),
            hero_power: HeroPowerDef {
                name: "Water Totem".to_string(),
                cost: HERO_POWER_COST,
                requires_target: false,
                description: "Summon a random non-duplicate Water Totem.".to_string(),
                effect: HeroPowerEffect::SummonRandomWaterTotem,
            },
            assets: CardAssetMeta::for_dex(130),
        },
        HeroClass::Ghost => HeroClassMeta {
            hero_id: "hero_ghost".to_string(),
            class: HeroClass::Ghost,
            hs_archetype: "Warlock".to_string(),
            trainer_name: "Agatha".to_string(),
            pokemon_name: "Gengar".to_string(),
            dex_id: 94,
            primary_type: PokemonType::Ghost,
            board_theme_id: "lavender-pokemon-tower".to_string(),
            hero_power: HeroPowerDef {
                name: "Life Drain".to_string(),
                cost: HERO_POWER_COST,
                requires_target: false,
                description: "Draw a card and take 2 damage.".to_string(),
                effect: HeroPowerEffect::DrawCardTakeDamage { self_damage: 2 },
            },
            assets: CardAssetMeta::for_dex(94),
        },
        HeroClass::Grass => HeroClassMeta {
            hero_id: "hero_grass".to_string(),
            class: HeroClass::Grass,
            hs_archetype: "Druid".to_string(),
            trainer_name: "Erika".to_string(),
            pokemon_name: "Venusaur".to_string(),
            dex_id: 3,
            primary_type: PokemonType::Grass,
            board_theme_id: "viridian-ancient-forest".to_string(),
            hero_power: HeroPowerDef {
                name: "Vine Shift".to_string(),
                cost: HERO_POWER_COST,
                requires_target: false,
                description: "+1 Attack this turn and +1 Armor.".to_string(),
                effect: HeroPowerEffect::GainAttackAndArmor {
                    attack: 1,
                    armor: 1,
                },
            },
            assets: CardAssetMeta::for_dex(3),
        },
    }
}

/// Returns metadata for all 9 playable Pokemon classes in canonical order.
pub fn all_hero_classes() -> Vec<HeroClassMeta> {
    HeroClass::ALL.into_iter().map(hero_class_meta).collect()
}

/// Executes the active player's class Hero Power against `GameState`.
pub fn execute_hero_power(
    state: &mut GameState,
    player: PlayerId,
    target: Option<TargetRef>,
    apply_type_effectiveness: bool,
) -> Result<EffectOutcome, EngineError> {
    let class = state.player(player).hero.class;
    let meta = hero_class_meta(class);
    let mut outcome = EffectOutcome::default();
    let attack_type = meta.primary_type;

    match meta.hero_power.effect {
        HeroPowerEffect::DealDamageAnyTarget(base_dmg) => {
            let resolved_target = target.unwrap_or(TargetRef::Hero(player.opponent()));
            let dmg = apply_damage_to_target(
                state,
                Some(TargetRef::Hero(player)),
                resolved_target,
                base_dmg,
                attack_type,
                apply_type_effectiveness,
            )?;
            outcome.damage_dealt += dmg;
        }
        HeroPowerEffect::GainArmor(amount) => {
            state.player_mut(player).hero.armor += amount;
            outcome.armor_gained += amount;
        }
        HeroPowerEffect::DealDamageEnemyHero(base_dmg) => {
            let resolved_target = TargetRef::Hero(player.opponent());
            let dmg = apply_damage_to_target(
                state,
                Some(TargetRef::Hero(player)),
                resolved_target,
                base_dmg,
                attack_type,
                apply_type_effectiveness,
            )?;
            outcome.damage_dealt += dmg;
        }
        HeroPowerEffect::SummonPichu => {
            if state.player(player).board.len() >= MAX_BOARD_SIZE {
                return Err(EngineError::BoardFull);
            }
            summon_token_minion(state, player, TOKEN_PICHU_ID)?;
            outcome.minions_summoned += 1;
        }
        HeroPowerEffect::RestoreHealthAnyTarget(amount) => {
            let resolved_target = target.unwrap_or(TargetRef::Hero(player));
            let healed = restore_health_to_target(
                state,
                Some(TargetRef::Hero(player)),
                resolved_target,
                amount,
            )?;
            outcome.healing_applied += healed;
        }
        HeroPowerEffect::EquipPoisonDagger { attack, durability } => {
            let eid = state.alloc_entity_id();
            if let Some(old) = state.player_mut(player).hero.weapon.take() {
                state.event_queue.push(GameEvent::WeaponDestroyed {
                    player,
                    entity_id: old.entity_id,
                    card_id: old.card_id,
                });
            }
            state.player_mut(player).hero.weapon = Some(WeaponState {
                entity_id: eid,
                card_id: "token_poison_dagger".to_string(),
                pokemon_type: PokemonType::Poison,
                attack,
                durability,
                keywords: Vec::new(),
            });
            state.event_queue.push(GameEvent::WeaponEquipped {
                player,
                entity_id: eid,
                card_id: "token_poison_dagger".to_string(),
            });
            outcome.weapon_equipped = true;
        }
        HeroPowerEffect::SummonRandomWaterTotem => {
            if state.player(player).board.len() >= MAX_BOARD_SIZE {
                return Err(EngineError::BoardFull);
            }
            let available: Vec<&str> = WATER_TOTEM_IDS
                .iter()
                .copied()
                .filter(|totem_id| {
                    !state
                        .player(player)
                        .board
                        .iter()
                        .any(|m| m.card_id == *totem_id)
                })
                .collect();
            if available.is_empty() {
                return Err(EngineError::IllegalAction(
                    "all 4 Water Totems are already on the board".to_string(),
                ));
            }
            let idx = state.rng.gen_range_usize(0..available.len());
            let chosen = available[idx];
            summon_token_minion(state, player, chosen)?;
            outcome.minions_summoned += 1;
        }
        HeroPowerEffect::DrawCardTakeDamage { self_damage } => {
            let dmg = apply_damage_to_target(
                state,
                Some(TargetRef::Hero(player)),
                TargetRef::Hero(player),
                self_damage,
                attack_type,
                false,
            )?;
            outcome.damage_dealt += dmg;
            if draw_one_card(state, player) {
                outcome.cards_drawn += 1;
            }
        }
        HeroPowerEffect::GainAttackAndArmor { attack, armor } => {
            let hero = &mut state.player_mut(player).hero;
            hero.armor += armor;
            hero.temp_attack += attack;
            outcome.armor_gained += armor;
            outcome.temp_hero_attack_gained += attack;
        }
    }

    state.event_queue.push(GameEvent::HeroPowerUsed {
        player,
        target,
        type_burst_used: apply_type_effectiveness,
    });

    Ok(outcome)
}

pub(crate) fn apply_damage_to_target(
    state: &mut GameState,
    source: Option<TargetRef>,
    target: TargetRef,
    base_damage: i32,
    attack_type: PokemonType,
    apply_type_effectiveness: bool,
) -> Result<i32, EngineError> {
    if base_damage <= 0 {
        return Ok(0);
    }

    match target {
        TargetRef::Hero(pid) => {
            // Heroes are defensively typeless (always x1).
            let final_dmg = base_damage;
            let eff = None;
            let hero = &mut state.player_mut(pid).hero;
            let absorbed = (hero.armor as i32).min(final_dmg);
            hero.armor -= absorbed as u32;
            let remainder = final_dmg - absorbed;
            hero.hp -= remainder;

            state.event_queue.push(GameEvent::DamageDealt {
                source,
                target,
                amount: final_dmg,
                effectiveness: eff,
            });
            Ok(final_dmg)
        }
        TargetRef::Minion(eid) => {
            for pid in [PlayerId::P1, PlayerId::P2] {
                if let Some(pos) = state.player(pid).board.iter().position(|m| m.entity_id == eid) {
                    let defender_type = state.player(pid).board[pos].pokemon_type;
                    let (final_dmg, eff) = if apply_type_effectiveness {
                        let (d, e) = apply_type_damage(base_damage, 0, attack_type, defender_type);
                        (d, Some(e))
                    } else {
                        (base_damage, None)
                    };

                    let minion = &mut state.player_mut(pid).board[pos];
                    if minion.divine_shield && final_dmg > 0 {
                        minion.divine_shield = false;
                        state
                            .event_queue
                            .push(GameEvent::DivineShieldPopped { entity_id: eid });
                        return Ok(0);
                    }
                    minion.health -= final_dmg;
                    state.event_queue.push(GameEvent::DamageDealt {
                        source,
                        target,
                        amount: final_dmg,
                        effectiveness: eff,
                    });
                    if state.player(pid).board[pos].health <= 0 {
                        let dead = state.player_mut(pid).board.remove(pos);
                        state.event_queue.push(GameEvent::MinionDied {
                            owner: pid,
                            entity_id: dead.entity_id,
                            card_id: dead.card_id,
                            summon_seq: dead.summon_seq,
                        });
                    }
                    return Ok(final_dmg);
                }
            }
            Err(EngineError::EntityNotFound(eid))
        }
    }
}

pub(crate) fn restore_health_to_target(
    state: &mut GameState,
    source: Option<TargetRef>,
    target: TargetRef,
    amount: i32,
) -> Result<i32, EngineError> {
    if amount <= 0 {
        return Ok(0);
    }

    let credit_owner = match source {
        Some(TargetRef::Hero(pid)) => Some(pid),
        Some(TargetRef::Minion(eid)) => [PlayerId::P1, PlayerId::P2]
            .into_iter()
            .find(|&pid| state.player(pid).board.iter().any(|m| m.entity_id == eid)),
        None => None,
    };

    match target {
        TargetRef::Hero(pid) => {
            let hero = &mut state.player_mut(pid).hero;
            let missing = (hero.max_hp - hero.hp).max(0);
            let healed = missing.min(amount);
            hero.hp += healed;
            if healed > 0 {
                let owner = credit_owner.unwrap_or(pid);
                let stats = &mut state.player_mut(owner).battle_stats;
                stats.healing_done = stats.healing_done.saturating_add(healed);
            }
            state.event_queue.push(GameEvent::HealingApplied {
                source,
                target,
                amount: healed,
            });
            Ok(healed)
        }
        TargetRef::Minion(eid) => {
            for pid in [PlayerId::P1, PlayerId::P2] {
                if let Some(m) = state
                    .player_mut(pid)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    let missing = (m.max_health - m.health).max(0);
                    let healed = missing.min(amount);
                    m.health += healed;
                    if healed > 0 {
                        let owner = credit_owner.unwrap_or(pid);
                        let stats = &mut state.player_mut(owner).battle_stats;
                        stats.healing_done = stats.healing_done.saturating_add(healed);
                    }
                    state.event_queue.push(GameEvent::HealingApplied {
                        source,
                        target,
                        amount: healed,
                    });
                    return Ok(healed);
                }
            }
            Err(EngineError::EntityNotFound(eid))
        }
    }
}

pub(crate) fn summon_token_minion(
    state: &mut GameState,
    player: PlayerId,
    card_id: &str,
) -> Result<(), EngineError> {
    if state.player(player).board.len() >= MAX_BOARD_SIZE {
        return Ok(());
    }
    let db = CardDatabase::standard_core();
    let entry = db
        .get(card_id)
        .ok_or_else(|| EngineError::CardNotFound(card_id.to_string()))?;
    let eid = state.alloc_entity_id();
    let seq = state.alloc_summon_seq();
    let attack = entry.def.attack.unwrap_or(1);
    let health = entry.def.health.unwrap_or(1);
    let keywords = entry.def.keywords.clone();
    let divine_shield = keywords.contains(&Keyword::DivineShield);
    let stealth = keywords.contains(&Keyword::Stealth);
    let summoning_sick =
        !keywords.contains(&Keyword::Charge) && !keywords.contains(&Keyword::Rush);

    let position = state.player(player).board.len();
    state.player_mut(player).board.push(MinionInstance {
        entity_id: eid,
        card_id: entry.def.id.clone(),
        owner: player,
        finish: CardFinish::Normal,
        pokemon_type: entry.def.pokemon_type,
        attack,
        health,
        max_health: health,
        keywords,
        spell_damage: entry.def.spell_damage,
        divine_shield,
        stealth,
        frozen: false,
        status: None,
        confused_turns: 0,
        silenced: false,
        summoning_sick,
        attacks_this_turn: 0,
        type_guard: false,
        summon_seq: seq,
    });
    state.event_queue.push(GameEvent::MinionSummoned {
        player,
        entity_id: eid,
        card_id: entry.def.id.clone(),
        position,
        summon_seq: seq,
    });
    Ok(())
}

pub(crate) fn draw_one_card(state: &mut GameState, player: PlayerId) -> bool {
    if let Some(card) = state.player_mut(player).deck.pop() {
        if state.player(player).hand.len() >= MAX_HAND_SIZE {
            state.event_queue.push(GameEvent::CardBurned {
                player,
                card_id: card.card_id,
            });
            false
        } else {
            let eid = card.entity_id;
            let cid = card.card_id.clone();
            state.player_mut(player).hand.push(card);
            state.event_queue.push(GameEvent::CardDrawn {
                player,
                entity_id: eid,
                card_id: cid,
            });
            true
        }
    } else {
        let p = state.player_mut(player);
        p.fatigue_counter += 1;
        let fatigue = p.fatigue_counter as i32;
        let absorbed = (p.hero.armor as i32).min(fatigue);
        p.hero.armor -= absorbed as u32;
        p.hero.hp -= fatigue - absorbed;
        let count = p.fatigue_counter;
        state.event_queue.push(GameEvent::FatigueDamage {
            player,
            amount: fatigue,
            fatigue_count: count,
        });
        false
    }
}
