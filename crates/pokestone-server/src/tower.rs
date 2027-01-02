//! Infinitely replayable Roguelike Battle Tower (7-Floor Climb + Endless Mode Floor 8+).
//!
//! - Free entry with zero owned-card requirements: pick any of the 9 classes and start
//!   with a curated 12-card starter deck.
//! - After each floor victory, pick 1 of 3 thematic 3-card buckets to expand your run deck,
//!   plus 1 of 3 Pokemon Held-Item Relics on even floors (2, 4, 6, 8, 10, ...).
//! - Clearing Floor 7 unlocks a choice: **Claim & Finish** for Tower Victory rewards, or
//!   **Enter Endless Mode (Floor 8+)** with scaling opponent HP/passives forever!
//! - Full SQLite persistence (`tower_runs`) allows pausing and resuming across sessions.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{
    hero_class_meta, mechanics::evolves_from, CardDatabase, CardEntry, CardFinish, CardKind,
    HeroClass, Keyword, PassiveEffect, PokemonType, Rarity, DECK_SIZE,
};
use rand::{rngs::StdRng, Rng, SeedableRng};
use crate::db::{DbQuery, DbRow, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::db::{Db, DbError};
use crate::decks::parse_hero_class;
use crate::gacha::{
    duplicate_bonus_dust, duplicate_refund_gold, grant_class_pack_ticket,
    hero_class_to_starter_slug,
};
use crate::AppState;

/// Standard climb target before Endless Mode opens.
pub const TOWER_STANDARD_FLOORS: i64 = 7;
/// Maximum point budget for custom Battle Tower starter teams.
pub const TOWER_STARTER_BUDGET: i64 = 10;
/// Maximum distinct starter Pokémon allowed in a Battle Tower team.
pub const TOWER_MAX_STARTERS: usize = 6;
/// Bonus gold awarded per newly earned first-clear Tower Ribbon on Floor 7.
pub const RIBBON_FIRST_CLEAR_GOLD: i64 = 50;
/// Bonus dust awarded per newly earned first-clear Tower Ribbon on Floor 7.
pub const RIBBON_FIRST_CLEAR_DUST: i64 = 30;

fn default_relic_tier() -> String {
    "great".to_string()
}

/// Static catalog definition for a Battle Tower Held-Item Relic (matching `manifest.json` items).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TowerRelicDef {
    pub id: String,
    pub item_key: String,
    pub name: String,
    pub description: String,
    /// Ball rarity tier: `"great"`, `"ultra"`, `"rogue"`, or `"master"`.
    #[serde(default = "default_relic_tier")]
    pub tier: String,
    pub effects: Vec<PassiveEffect>,
}

/// Returns all 24 Battle Tower Held-Item Relics mapped to `manifest.json` item icons.
pub fn all_tower_relics() -> Vec<TowerRelicDef> {
    vec![
        // --- Great Tier (8) ---
        TowerRelicDef {
            id: "leftovers".to_string(),
            item_key: "leftovers".to_string(),
            name: "Leftovers".to_string(),
            description: "Restore 2 Hero Health at the end of every turn.".to_string(),
            tier: "great".to_string(),
            effects: vec![PassiveEffect::EndOfTurnHeroHeal { amount: 2 }],
        },
        TowerRelicDef {
            id: "choice_band".to_string(),
            item_key: "choice_band".to_string(),
            name: "Choice Band".to_string(),
            description: "All your summoned Pokémon gain +1 Attack.".to_string(),
            tier: "great".to_string(),
            effects: vec![PassiveEffect::FriendlyMinionAttackBonus { amount: 1 }],
        },
        TowerRelicDef {
            id: "eviolite".to_string(),
            item_key: "focus_sash".to_string(),
            name: "Eviolite".to_string(),
            description: "All your summoned Pokémon gain +2 Health.".to_string(),
            tier: "great".to_string(),
            effects: vec![PassiveEffect::FriendlyMinionHealthBonus { amount: 2 }],
        },
        TowerRelicDef {
            id: "super_potion".to_string(),
            item_key: "super_potion".to_string(),
            name: "Super Potion".to_string(),
            description: "Begin every Tower battle with +8 Max Health.".to_string(),
            tier: "great".to_string(),
            effects: vec![PassiveEffect::StartingMaxHp { amount: 8 }],
        },
        TowerRelicDef {
            id: "quick_claw".to_string(),
            item_key: "great_ball".to_string(),
            name: "Quick Claw".to_string(),
            description: "Draw 1 extra card at the start of every battle.".to_string(),
            tier: "great".to_string(),
            effects: vec![PassiveEffect::BonusCardDrawOnTurn1 { count: 1 }],
        },
        TowerRelicDef {
            id: "shell_bell".to_string(),
            item_key: "potion".to_string(),
            name: "Shell Bell".to_string(),
            description: "Whenever you defeat an enemy Pokémon on your turn, restore 2 Hero Health."
                .to_string(),
            tier: "great".to_string(),
            effects: vec![PassiveEffect::ShellBellHeroHealOnKill { amount: 2 }],
        },
        TowerRelicDef {
            id: "type_charm".to_string(),
            item_key: "potion".to_string(),
            name: "Type Surge Vial".to_string(),
            description: "Start every battle with +2 Type Burst charges and +4 Armor.".to_string(),
            tier: "great".to_string(),
            effects: vec![
                PassiveEffect::StartingTypeBurstCharges { extra: 2 },
                PassiveEffect::StartingArmor { amount: 4 },
            ],
        },
        TowerRelicDef {
            id: "inverse_orb".to_string(),
            item_key: "ultra_ball".to_string(),
            name: "Inverse Orb".to_string(),
            description: "Permanently flips Type Burst matchups (x2 <-> x0.5, x0 -> x2)."
                .to_string(),
            tier: "great".to_string(),
            effects: vec![PassiveEffect::PermanentInverseRoom],
        },
        // --- Ultra Tier (8) ---
        TowerRelicDef {
            id: "rare_candy".to_string(),
            item_key: "rare_candy".to_string(),
            name: "Rare Candy".to_string(),
            description: "Evolutions cost 1 less mana and gain an extra +2/+2.".to_string(),
            tier: "ultra".to_string(),
            effects: vec![PassiveEffect::EvolveBonus {
                cost_reduction: 1,
                bonus_attack: 2,
                bonus_health: 2,
            }],
        },
        TowerRelicDef {
            id: "choice_scarf".to_string(),
            item_key: "premier_ball".to_string(),
            name: "Choice Scarf".to_string(),
            description: "Your first card played each turn costs 1 less mana.".to_string(),
            tier: "ultra".to_string(),
            effects: vec![PassiveEffect::FirstCardCostReduction { amount: 1 }],
        },
        TowerRelicDef {
            id: "focus_sash".to_string(),
            item_key: "focus_sash".to_string(),
            name: "Focus Sash".to_string(),
            description: "Once per battle, survive lethal hero damage at 1 HP and gain +3 Armor."
                .to_string(),
            tier: "ultra".to_string(),
            effects: vec![PassiveEffect::FocusSash { armor_gain: 3 }],
        },
        TowerRelicDef {
            id: "max_revive".to_string(),
            item_key: "max_revive".to_string(),
            name: "Max Revive".to_string(),
            description: "Once per battle, revive your first fallen Pokémon with 1 Health."
                .to_string(),
            tier: "ultra".to_string(),
            effects: vec![PassiveEffect::MaxRevive],
        },
        TowerRelicDef {
            id: "kings_rock".to_string(),
            item_key: "ultra_ball".to_string(),
            name: "King's Rock".to_string(),
            description: "Your Pokémon attacks Freeze the defending enemy Pokémon.".to_string(),
            tier: "ultra".to_string(),
            effects: vec![PassiveEffect::KingRockFreezeOnAttack],
        },
        TowerRelicDef {
            id: "exp_share".to_string(),
            item_key: "rare_candy".to_string(),
            name: "Exp. Share".to_string(),
            description: "At the end of your turn, reduce the cost of a random card in hand by 1."
                .to_string(),
            tier: "ultra".to_string(),
            effects: vec![PassiveEffect::EndOfTurnHandDiscount { amount: 1 }],
        },
        TowerRelicDef {
            id: "lucky_egg".to_string(),
            item_key: "premier_ball".to_string(),
            name: "Lucky Egg".to_string(),
            description: "Start every battle with +1 Max Mana and draw 1 extra card.".to_string(),
            tier: "ultra".to_string(),
            effects: vec![
                PassiveEffect::StartingExtraMana { extra: 1 },
                PassiveEffect::BonusCardDrawOnTurn1 { count: 1 },
            ],
        },
        TowerRelicDef {
            id: "life_orb".to_string(),
            item_key: "choice_band".to_string(),
            name: "Life Orb".to_string(),
            description: "Gain Spell Damage +2 and +1 Attack to all summoned Pokémon.".to_string(),
            tier: "ultra".to_string(),
            effects: vec![
                PassiveEffect::PassiveSpellDamage { amount: 2 },
                PassiveEffect::FriendlyMinionAttackBonus { amount: 1 },
            ],
        },
        // --- Rogue Tier (4) ---
        TowerRelicDef {
            id: "throat_spray".to_string(),
            item_key: "ultra_ball".to_string(),
            name: "Throat Spray".to_string(),
            description: "Your Pokémon Battlecries and Combos trigger twice!".to_string(),
            tier: "rogue".to_string(),
            effects: vec![PassiveEffect::DoubleBattlecry],
        },
        TowerRelicDef {
            id: "spell_tag".to_string(),
            item_key: "max_revive".to_string(),
            name: "Spell Tag".to_string(),
            description: "Your Pokémon Deathrattles trigger twice!".to_string(),
            tier: "rogue".to_string(),
            effects: vec![PassiveEffect::DoubleDeathrattle],
        },
        TowerRelicDef {
            id: "metronome".to_string(),
            item_key: "super_potion".to_string(),
            name: "Metronome".to_string(),
            description: "Recharge +1 Type Burst at the start of every turn and start with +1 charge."
                .to_string(),
            tier: "rogue".to_string(),
            effects: vec![
                PassiveEffect::TurnStartTypeBurstRecharge,
                PassiveEffect::StartingTypeBurstCharges { extra: 1 },
            ],
        },
        TowerRelicDef {
            id: "weakness_orb".to_string(),
            item_key: "choice_band".to_string(),
            name: "Weakness Policy Orb".to_string(),
            description: "Super Effective hits deal 3x damage and splash overkill to the enemy hero!"
                .to_string(),
            tier: "rogue".to_string(),
            effects: vec![PassiveEffect::WeaknessOverkillBurst],
        },
        // --- Master Tier (4) ---
        TowerRelicDef {
            id: "master_ball".to_string(),
            item_key: "master_ball".to_string(),
            name: "Master Ball".to_string(),
            description: "Start every battle with a random Golden Legendary costing 2 less."
                .to_string(),
            tier: "master".to_string(),
            effects: vec![PassiveEffect::StartingBonusLegendary { cost_reduction: 2 }],
        },
        TowerRelicDef {
            id: "multi_lens".to_string(),
            item_key: "master_ball".to_string(),
            name: "Multi-Lens".to_string(),
            description: "The first spell you cast each turn triggers twice!".to_string(),
            tier: "master".to_string(),
            effects: vec![PassiveEffect::EchoFirstSpell],
        },
        TowerRelicDef {
            id: "mega_ring".to_string(),
            item_key: "rare_candy".to_string(),
            name: "Mega Ring".to_string(),
            description: "Evolutions cost 1 less, gain +2/+2, Rush, and draw 1 card!".to_string(),
            tier: "master".to_string(),
            effects: vec![
                PassiveEffect::EvolveGrantsRushAndDraw,
                PassiveEffect::EvolveBonus {
                    cost_reduction: 1,
                    bonus_attack: 2,
                    bonus_health: 2,
                },
            ],
        },
        TowerRelicDef {
            id: "assault_vest".to_string(),
            item_key: "focus_sash".to_string(),
            name: "Assault Vest".to_string(),
            description: "Your first Pokémon summoned each turn gains Divine Shield; start with +4 Armor."
                .to_string(),
            tier: "master".to_string(),
            effects: vec![
                PassiveEffect::MinionSummonDivineShield,
                PassiveEffect::StartingArmor { amount: 4 },
            ],
        },
    ]
}

fn is_stackable_relic(id: &str) -> bool {
    matches!(
        id,
        "leftovers"
            | "choice_band"
            | "eviolite"
            | "super_potion"
            | "quick_claw"
            | "shell_bell"
            | "type_charm"
            | "rare_candy"
            | "choice_scarf"
            | "focus_sash"
            | "exp_share"
            | "lucky_egg"
            | "life_orb"
            | "master_ball"
    )
}

/// Computes the canonical UTC date string `YYYY-MM-DD` for Daily Seed Battle Tower.
pub fn today_daily_key() -> String {
    let secs = unix_now_secs().max(0) as u64;
    let days = (secs / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

/// Deterministic positive 63-bit seed shared by every trainer playing today's Daily Seed Tower.
pub fn daily_seed_for_key(daily_key: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("pokestone:daily-tower:{daily_key}").as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash & 0x7FFF_FFFF_FFFF_FFFF
}

pub fn find_relic(id: &str) -> Option<TowerRelicDef> {
    all_tower_relics().into_iter().find(|r| r.id == id)
}

/// Converts a list of relic IDs into `PassiveEffect`s for the player's `MatchModifiers`.
pub fn relics_to_passives(relic_ids: &[String]) -> Vec<PassiveEffect> {
    let catalog = all_tower_relics();
    let mut passives = Vec::new();
    for id in relic_ids {
        if let Some(def) = catalog.iter().find(|r| r.id == *id) {
            passives.extend(def.effects.clone());
        }
    }
    passives
}

fn default_bucket_tier() -> String {
    "poke".to_string()
}

fn default_luck_tier() -> String {
    "D".to_string()
}

/// Base Battle Tower starter budget cost by card rarity.
pub const fn base_starter_points(rarity: Rarity) -> i64 {
    match rarity {
        Rarity::Common => 2,
        Rarity::Rare => 3,
        Rarity::Epic => 4,
        Rarity::Legendary => 6,
    }
}

/// Maximum permanent starter point reductions allowed for a rarity (effective cost never drops below 1).
pub const fn max_cost_reductions_for_rarity(rarity: Rarity) -> i64 {
    match rarity {
        Rarity::Common => 1,
        Rarity::Rare | Rarity::Epic | Rarity::Legendary => 2,
    }
}

/// Effective starter budget point cost after permanent Candy reductions.
pub const fn effective_starter_points(rarity: Rarity, cost_reductions: i64) -> i64 {
    let max_red = max_cost_reductions_for_rarity(rarity);
    let clamped = if cost_reductions < 0 {
        0
    } else if cost_reductions > max_red {
        max_red
    } else {
        cost_reductions
    };
    let reduced = base_starter_points(rarity) - clamped;
    if reduced < 1 {
        1
    } else {
        reduced
    }
}

/// Species Candy cost for the next starter point reduction, or `None` when maxed.
pub const fn cost_reduction_candy_cost(rarity: Rarity, current_reductions: i64) -> Option<i64> {
    if current_reductions >= max_cost_reductions_for_rarity(rarity) {
        return None;
    }
    match current_reductions {
        0 => Some(10),
        1 => Some(25),
        _ => None,
    }
}

/// Species Candy cost to unlock a Pokémon's permanent Battle Tower starter passive.
pub const fn passive_unlock_candy_cost(rarity: Rarity) -> i64 {
    match rarity {
        Rarity::Common | Rarity::Rare => 15,
        Rarity::Epic => 20,
        Rarity::Legendary => 25,
    }
}

/// Species Candy cost to awaken a Pokémon's permanent Golden (Shiny) form.
pub const fn shiny_awaken_candy_cost(rarity: Rarity) -> i64 {
    match rarity {
        Rarity::Common => 40,
        Rarity::Rare => 60,
        Rarity::Epic => 80,
        Rarity::Legendary => 100,
    }
}

/// Battle Tower Luck points contributed by a Golden (Shiny) starter of `rarity`.
pub const fn shiny_luck_value(rarity: Rarity) -> i64 {
    match rarity {
        Rarity::Common | Rarity::Rare => 2,
        Rarity::Epic | Rarity::Legendary => 3,
    }
}

/// Maps a numeric Battle Tower Luck score to its display rank (`D` through `SSS`).
pub const fn luck_tier_label(luck_score: i64) -> &'static str {
    match luck_score {
        i64::MIN..=0 => "D",
        1..=2 => "C",
        3..=4 => "B",
        5..=6 => "A",
        7..=8 => "S",
        9..=11 => "SS",
        _ => "SSS",
    }
}

/// Starting draft rerolls granted to a new Battle Tower run based on its Shiny Luck.
pub const fn initial_rerolls_for_luck(luck_score: i64) -> i64 {
    let bonus = if luck_score > 0 { luck_score / 4 } else { 0 };
    1 + bonus
}

/// Species Candy awarded to each active starter upon clearing `floor`.
pub const fn floor_clear_candy_reward(floor: i64) -> i64 {
    if floor == TOWER_STANDARD_FLOORS || (floor > TOWER_STANDARD_FLOORS && floor % 5 == 0) {
        3
    } else if floor > TOWER_STANDARD_FLOORS {
        2
    } else {
        1
    }
}

/// Species Candy awarded when pulling a collectible Minion card from a gacha pack.
pub const fn pack_pull_candy_reward(finish: CardFinish, is_duplicate_refund: bool) -> i64 {
    match finish {
        CardFinish::Golden => 10,
        CardFinish::Normal if is_duplicate_refund => 3,
        CardFinish::Normal => 2,
    }
}

/// Deterministic check whether any collectible card in `db` evolves directly from `dex_id`.
fn card_has_next_evolution(db: &CardDatabase, dex_id: u16) -> bool {
    if dex_id == 0 {
        return false;
    }
    db.collectible_cards()
        .any(|c| c.def.kind == CardKind::Minion && evolves_from(c.def.dex_id) == Some(dex_id))
}

/// Single Species Candy award emitted by Battle Tower clears or Gacha pack openings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandyAward {
    pub card_id: String,
    pub name: String,
    pub amount: i64,
}

/// Permanent Battle Tower passive unlockable via Species Candy for a collectible Minion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarterPassiveDef {
    pub name: String,
    pub description: String,
    pub effect: PassiveEffect,
}

/// Derives the deterministic Battle Tower Starter Passive for any collectible Minion card.
pub fn starter_passive_for_card(entry: &CardEntry) -> StarterPassiveDef {
    let db = CardDatabase::standard_core();
    let def = &entry.def;
    if def.keywords.contains(&Keyword::SpellDamage) {
        StarterPassiveDef {
            name: "Arcane Resonance".to_string(),
            description: "Permanent Spell Damage +1 in Battle Tower.".to_string(),
            effect: PassiveEffect::PassiveSpellDamage { amount: 1 },
        }
    } else if def.keywords.contains(&Keyword::Lifesteal) || def.pokemon_type == PokemonType::Fairy {
        StarterPassiveDef {
            name: "Soothing Aura".to_string(),
            description: "All your healing restores +1 extra Health.".to_string(),
            effect: PassiveEffect::BonusHealAmount { amount: 1 },
        }
    } else if def.keywords.contains(&Keyword::Stealth)
        || def.keywords.contains(&Keyword::Combo)
        || def.pokemon_type == PokemonType::Flying
    {
        StarterPassiveDef {
            name: "Quick Feet".to_string(),
            description: "Your first card played each turn costs 1 less mana.".to_string(),
            effect: PassiveEffect::FirstCardCostReduction { amount: 1 },
        }
    } else if def.keywords.contains(&Keyword::Deathrattle)
        || matches!(def.pokemon_type, PokemonType::Ghost | PokemonType::Poison)
    {
        StarterPassiveDef {
            name: "Aftermath Curse".to_string(),
            description: "Whenever your Pokémon faints, deal 1 damage to the enemy hero.".to_string(),
            effect: PassiveEffect::FriendlyDeathEnemyHeroDamage { amount: 1 },
        }
    } else if def.keywords.contains(&Keyword::Taunt)
        || matches!(
            def.pokemon_type,
            PokemonType::Steel | PokemonType::Rock | PokemonType::Ground
        )
    {
        StarterPassiveDef {
            name: "Iron Shell".to_string(),
            description: "Begin every Battle Tower fight with +4 Armor.".to_string(),
            effect: PassiveEffect::StartingArmor { amount: 4 },
        }
    } else if card_has_next_evolution(db, def.dex_id)
        || matches!(def.pokemon_type, PokemonType::Bug | PokemonType::Dragon)
    {
        StarterPassiveDef {
            name: "Evolution Surge".to_string(),
            description: "Evolutions cost 1 less mana and gain +1/+1.".to_string(),
            effect: PassiveEffect::EvolveBonus {
                cost_reduction: 1,
                bonus_attack: 1,
                bonus_health: 1,
            },
        }
    } else if matches!(
        def.pokemon_type,
        PokemonType::Fire | PokemonType::Electric | PokemonType::Fighting | PokemonType::Dark
    ) {
        StarterPassiveDef {
            name: "Battle Ferocity".to_string(),
            description: "All your summoned Pokémon gain +1 Attack.".to_string(),
            effect: PassiveEffect::FriendlyMinionAttackBonus { amount: 1 },
        }
    } else if matches!(def.pokemon_type, PokemonType::Grass | PokemonType::Water) {
        StarterPassiveDef {
            name: "Natural Cure".to_string(),
            description: "Restore 1 Hero Health at the end of every turn.".to_string(),
            effect: PassiveEffect::EndOfTurnHeroHeal { amount: 1 },
        }
    } else {
        StarterPassiveDef {
            name: "Type Mastery".to_string(),
            description: "Start every Battle Tower fight with +1 Type Burst charge.".to_string(),
            effect: PassiveEffect::StartingTypeBurstCharges { extra: 1 },
        }
    }
}

/// Atomically credits `delta` Species Candy to `account_id` for `card_id`.
pub fn credit_card_candy<C: DbQuery>(
    conn: &C,
    account_id: i64,
    card_id: &str,
    delta: i64,
    now: i64,
) -> Result<(), DbError> {
    if delta <= 0 {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO card_mastery (
            account_id, card_id, candy, cost_reductions, passive_unlocked,
            tower_ribbon, tower_clears, updated_at
         ) VALUES (?1, ?2, ?3, 0, 0, 0, 0, ?4)
         ON CONFLICT(account_id, card_id) DO UPDATE SET
            candy = card_mastery.candy + excluded.candy,
            updated_at = excluded.updated_at;",
        db_params![account_id, card_id, delta, now],
    )?;
    Ok(())
}

/// Per-species starter & mastery progression snapshot shown in the Battle Tower lobby.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarterMasteryEntry {
    pub card_id: String,
    pub name: String,
    pub dex_id: u16,
    pub hero_class: String,
    pub rarity: String,
    pub cost: u8,
    pub owned: bool,
    pub golden_owned: bool,
    pub base_points: i64,
    pub effective_points: i64,
    pub cost_reductions: i64,
    pub max_cost_reductions: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cost_reduction_candy: Option<i64>,
    pub candy: i64,
    pub passive_unlocked: bool,
    pub passive_unlock_candy: i64,
    pub passive: StarterPassiveDef,
    pub shiny_awaken_candy: i64,
    pub can_awaken_shiny: bool,
    pub shiny_luck_bonus: i64,
    pub tower_ribbon: bool,
    pub tower_clears: i64,
}

/// Single 3-card draft bundle offered after a Battle Tower victory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerCardBucket {
    pub title: String,
    pub cards: Vec<String>,
    /// Ball rarity tier: `"poke"`, `"great"`, `"ultra"`, `"rogue"`, or `"master"`.
    #[serde(default = "default_bucket_tier")]
    pub tier: String,
    /// True if the run's Shiny Luck upgraded this bucket's tier.
    #[serde(default)]
    pub upgraded_by_luck: bool,
    /// Optional slot (`0..3`) in `cards` that arrives pre-forged as Shiny (+1/+1) when drafted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shiny_slot: Option<usize>,
}

/// Pending draft choices persisted on a run after clearing a floor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingTowerDraft {
    pub cleared_floor: i64,
    pub card_buckets: Vec<TowerCardBucket>,
    #[serde(default)]
    pub relic_choices: Vec<TowerRelicDef>,
    /// True right after clearing Floor 7 so the player can either Claim Victory or enter Endless Mode.
    #[serde(default)]
    pub milestone_victory_reached: bool,
    #[serde(default)]
    pub reroll_count: i64,
    #[serde(default)]
    pub relic_upgraded_by_luck: bool,
    #[serde(default)]
    pub bonus_reroll_granted: bool,
}

/// Active or completed Battle Tower run snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerRunSummary {
    pub id: i64,
    pub hero_class: String,
    #[serde(default)]
    pub run_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_key: Option<String>,
    pub status: String,
    pub floor: i64,
    pub highest_floor_cleared: i64,
    pub endless_mode: bool,
    pub deck: Vec<String>,
    #[serde(default)]
    pub shiny_indices: Vec<usize>,
    #[serde(default)]
    pub starters: Vec<String>,
    #[serde(default)]
    pub luck_score: i64,
    #[serde(default = "default_luck_tier")]
    pub luck_tier: String,
    #[serde(default)]
    pub rerolls_remaining: i64,
    #[serde(default)]
    pub active_starter_passives: Vec<StarterPassiveDef>,
    pub relics: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_draft: Option<PendingTowerDraft>,
    pub wins: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub next_opponent_name: String,
    pub next_opponent_class: String,
    pub next_opponent_hp: i32,
    pub next_opponent_theme: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Single row on today's Daily Seed Battle Tower leaderboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyTowerLeaderboardRow {
    pub rank: usize,
    pub nickname: String,
    pub hero_class: String,
    pub highest_floor: i64,
    pub wins: i64,
    pub endless_mode: bool,
}

/// Response payload for `GET /api/tower/daily-leaderboard`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyTowerLeaderboardResponse {
    pub daily_key: String,
    pub entries: Vec<DailyTowerLeaderboardRow>,
}

/// Response payload for `GET /api/tower/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerStatusResponse {
    pub active_run: Option<TowerRunSummary>,
    pub best_floor: i64,
    pub total_clears: i64,
    pub endless_best_floor: i64,
    #[serde(default)]
    pub daily_key_today: String,
    #[serde(default)]
    pub daily_best_floor_today: i64,
    pub recent_runs: Vec<TowerRunSummary>,
    pub relic_catalog: Vec<TowerRelicDef>,
    #[serde(default)]
    pub starter_budget: i64,
    #[serde(default)]
    pub max_starters: usize,
    #[serde(default)]
    pub total_ribbons: usize,
    #[serde(default)]
    pub total_ribbon_species: usize,
    #[serde(default)]
    pub starter_mastery: Vec<StarterMasteryEntry>,
}

/// Permanent reward record for a Wild Pokémon captured during a Battle Tower battle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaughtPokemonReward {
    pub card_id: String,
    pub name: String,
    pub shiny: bool,
    pub added_to_collection: bool,
    pub added_to_run_deck: bool,
    pub candy_awarded: i64,
    pub refund_gold: i64,
    pub refund_dust: i64,
}

/// Post-match outcome attached to `ServerMessage::MatchEnded` for Tower battles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerPostMatchOutcome {
    pub run_id: i64,
    pub floor: i64,
    pub won: bool,
    pub run_finished: bool,
    pub reached_standard_victory: bool,
    pub endless_mode: bool,
    pub run_bonus_gold: i64,
    pub run_bonus_dust: i64,
    #[serde(default)]
    pub candy_awarded: Vec<CandyAward>,
    #[serde(default)]
    pub caught_pokemon: Vec<CaughtPokemonReward>,
    #[serde(default)]
    pub new_ribbons: Vec<String>,
    #[serde(default)]
    pub ribbon_class_packs_awarded: i64,
    #[serde(default)]
    pub ribbon_bonus_gold: i64,
    #[serde(default)]
    pub ribbon_bonus_dust: i64,
    #[serde(default)]
    pub bonus_reroll_granted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_draft: Option<PendingTowerDraft>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartTowerRunRequest {
    pub hero_class: String,
    #[serde(default)]
    pub run_kind: String,
    #[serde(default)]
    pub starter_card_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeMasteryRequest {
    pub card_id: String,
    /// `"reduce_cost"`, `"unlock_passive"`, or `"awaken_shiny"`.
    pub action: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpgradeMasteryResponse {
    pub entry: StarterMasteryEntry,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SubmitTowerDraftRequest {
    pub run_id: i64,
    pub bucket_index: usize,
    #[serde(default)]
    pub relic_index: Option<usize>,
    /// Optional strategic campfire node: `"trim"` (remove 1 card) or `"forge"` (upgrade 1 card to Shiny +1/+1).
    #[serde(default)]
    pub camp_action: Option<String>,
    #[serde(default)]
    pub camp_card_index: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TowerRunActionRequest {
    pub run_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishTowerRunResponse {
    pub run: TowerRunSummary,
    pub bonus_gold: i64,
    pub bonus_dust: i64,
    pub gold_balance: i64,
    pub dust_balance: i64,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

pub enum TowerError {
    Auth(AuthError),
    InvalidHeroClass,
    ActiveRunExists,
    RunNotFound,
    InvalidRunState(String),
    InvalidDraftChoice,
    InvalidStarterSelection(String),
    MasteryUpgradeError(String),
    Internal,
}

impl From<AuthError> for TowerError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for TowerError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::InvalidHeroClass => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_hero_class",
                    message: "Hero class must be one of the 9 playable Pokemon classes."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::ActiveRunExists => (
                StatusCode::CONFLICT,
                Json(ErrorBody {
                    error: "active_run_exists",
                    message: "You already have an active Battle Tower run. Finish or abandon it first."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::RunNotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "tower_run_not_found",
                    message: "Battle Tower run not found.".to_string(),
                }),
            )
                .into_response(),
            Self::InvalidRunState(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_run_state",
                    message: msg,
                }),
            )
                .into_response(),
            Self::InvalidDraftChoice => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_draft_choice",
                    message: "Selected draft option is out of bounds.".to_string(),
                }),
            )
                .into_response(),
            Self::InvalidStarterSelection(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_starter_selection",
                    message: msg,
                }),
            )
                .into_response(),
            Self::MasteryUpgradeError(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "mastery_upgrade_error",
                    message: msg,
                }),
            )
                .into_response(),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorBody {
                    error: "internal_error",
                    message: "Internal server error.".to_string(),
                }),
            )
                .into_response(),
        }
    }
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Builds a curated 12-card starter deck for `hero_class` (6 class minions + 4 class spells/weapons + 2 Neutrals).
pub fn build_tower_starter_deck(hero_class: HeroClass) -> Vec<String> {
    let db = CardDatabase::standard_core();
    let mut class_minions: Vec<_> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.kind == CardKind::Minion && c.def.rarity != Rarity::Legendary)
        .collect();
    class_minions.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    let mut class_non_minions: Vec<_> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.kind != CardKind::Minion && c.def.rarity != Rarity::Legendary)
        .collect();
    class_non_minions.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    let mut deck = Vec::with_capacity(12);
    // 1. Reserve 6 early/mid class minions so every class starts with a playable board curve.
    for entry in &class_minions {
        if deck.len() >= 6 {
            break;
        }
        let take = if entry.def.cost <= 3 { 2 } else { 1 };
        for _ in 0..take.min(entry.def.rarity.max_copies_in_deck()) {
            if deck.len() >= 6 {
                break;
            }
            deck.push(entry.def.id.clone());
        }
    }
    // 2. Add 4 low/mid class spells, weapons, or secrets (1 copy each first for variety, then 2nd copy).
    for pass in 0..2 {
        for entry in &class_non_minions {
            if deck.len() >= 10 {
                break;
            }
            let already = deck.iter().filter(|id| id.as_str() == entry.def.id).count();
            if already <= pass && already < entry.def.rarity.max_copies_in_deck() {
                deck.push(entry.def.id.clone());
            }
        }
    }
    // Fallback to additional class minions if a class has fewer than 4 non-minions.
    for entry in &class_minions {
        if deck.len() >= 10 {
            break;
        }
        let already = deck.iter().filter(|id| id.as_str() == entry.def.id).count();
        if already < entry.def.rarity.max_copies_in_deck() {
            deck.push(entry.def.id.clone());
        }
    }
    // 3. Fill remaining 2 slots with Eevee + early neutral curve.
    for neutral_id in ["neutral_25", "neutral_04"] {
        if deck.len() < 12 && db.get(neutral_id).is_some() {
            deck.push(neutral_id.to_string());
        }
    }
    deck
}

/// Deterministic floor opponent specification (works for Floors 1..7 and Endless Floor 8+!).
pub struct TowerFloorEncounter {
    pub opponent_name: String,
    pub hero_class: HeroClass,
    pub board_theme: String,
    pub hp: i32,
    pub deck: Vec<(String, CardFinish)>,
    pub ai_passives: Vec<PassiveEffect>,
}

pub fn build_tower_floor_encounter(seed: u64, floor: i64) -> TowerFloorEncounter {
    let f = floor.max(1);
    let idx = ((seed.wrapping_add((f as u64).wrapping_mul(31))) % 9) as usize;
    let hero_class = HeroClass::ALL[idx];
    let meta = hero_class_meta(hero_class);

    let (hp, title_prefix, mut ai_passives) = match f {
        1 => (20, "Tower Novice", vec![PassiveEffect::StartingMaxHp { amount: -10 }]),
        2 => (24, "Tower Scout", vec![PassiveEffect::StartingMaxHp { amount: -6 }]),
        3 => (27, "Tower Ace", vec![PassiveEffect::StartingMaxHp { amount: -3 }]),
        4 => (30, "Tower Veteran", vec![]),
        5 => (33, "Tower Specialist", vec![PassiveEffect::StartingMaxHp { amount: 3 }]),
        6 => (
            36,
            "Tower Brain",
            vec![
                PassiveEffect::StartingMaxHp { amount: 6 },
                PassiveEffect::StartingArmor { amount: 3 },
            ],
        ),
        7 => (
            40,
            "Tower Tycoon",
            vec![
                PassiveEffect::StartingMaxHp { amount: 10 },
                PassiveEffect::StartingArmor { amount: 4 },
                PassiveEffect::StartingTypeBurstCharges { extra: 1 },
            ],
        ),
        endless => {
            let extra_tiers = (endless - 7) as i32;
            let bonus_hp = 10 + extra_tiers * 5;
            let mut passives = vec![
                PassiveEffect::StartingMaxHp { amount: bonus_hp },
                PassiveEffect::StartingArmor {
                    amount: (4 + extra_tiers * 2).min(20) as u32,
                },
                PassiveEffect::StartingTypeBurstCharges { extra: 1 },
            ];
            if endless >= 9 {
                passives.push(PassiveEffect::FriendlyMinionAttackBonus { amount: 1 });
            }
            if endless >= 11 {
                passives.push(PassiveEffect::StartingExtraMana { extra: 1 });
            }
            if endless >= 13 {
                passives.push(PassiveEffect::PassiveSpellDamage { amount: 1 });
            }
            (30 + bonus_hp, "Endless Apex", passives)
        }
    };

    if f == 6 {
        ai_passives.push(PassiveEffect::PassiveSpellDamage { amount: 1 });
    }

    // Build floor-scaled deck (16 cards on floor 1 ramping up to 30 cards by floor 5+).
    let deck_size = ((14 + f * 3) as usize).min(DECK_SIZE);
    let db = CardDatabase::standard_core();
    let mut class_cards = db.class_cards(hero_class);
    let mut rng = StdRng::seed_from_u64(seed.wrapping_mul(0x9E37_79B9).wrapping_add(f as u64));

    if f <= 3 {
        class_cards.sort_by_key(|c| {
            let kind_rank = if c.def.kind == CardKind::Minion { 0 } else { 1 };
            (kind_rank, c.def.cost, c.def.id.as_str())
        });
    } else {
        class_cards.sort_by_key(|c| {
            let r = match c.def.rarity {
                Rarity::Legendary => 0,
                Rarity::Epic => 1,
                Rarity::Rare => 2,
                Rarity::Common => 3,
            };
            let kind_rank = if c.def.kind == CardKind::Minion { 0 } else { 1 };
            (r, kind_rank, c.def.cost, c.def.id.as_str())
        });
    }

    let mut deck = Vec::with_capacity(deck_size);
    let allow_legendaries = f >= 4;
    let max_non_minions = deck_size * 4 / 10;
    let mut non_minion_count = 0usize;
    for entry in class_cards {
        if !allow_legendaries && entry.def.rarity == Rarity::Legendary {
            continue;
        }
        let is_non_minion = entry.def.kind != CardKind::Minion;
        let finish = if f >= 7 && entry.def.rarity == Rarity::Legendary {
            CardFinish::Golden
        } else {
            CardFinish::Normal
        };
        for _ in 0..entry.def.rarity.max_copies_in_deck() {
            if deck.len() >= deck_size {
                break;
            }
            if is_non_minion && non_minion_count >= max_non_minions {
                break;
            }
            deck.push((entry.def.id.clone(), finish));
            if is_non_minion {
                non_minion_count += 1;
            }
        }
        if deck.len() >= deck_size {
            break;
        }
    }

    let mut neutrals = db.neutral_cards();
    neutrals.sort_by_key(|c| c.def.id.as_str());
    while deck.len() < deck_size && !neutrals.is_empty() {
        let pick = neutrals[rng.gen_range(0..neutrals.len())];
        if !allow_legendaries && pick.def.rarity == Rarity::Legendary {
            continue;
        }
        deck.push((pick.def.id.clone(), CardFinish::Normal));
    }

    TowerFloorEncounter {
        opponent_name: format!("F{f} {title_prefix} {}", meta.trainer_name),
        hero_class,
        board_theme: meta.board_theme_id,
        hp,
        deck,
        ai_passives,
    }
}

/// Deterministically rolls a Wild Pokémon encounter spawned on the opponent's board
/// at the start of a Battle Tower floor battle.
pub fn roll_tower_wild_encounter(
    seed: u64,
    floor: i64,
    hero_class: HeroClass,
    luck_score: i64,
) -> Option<PassiveEffect> {
    let f = floor.max(1);
    let mut rng = StdRng::seed_from_u64(
        seed.wrapping_mul(0xD6E8_FEB8_6659_FD93)
            .wrapping_add((f as u64).wrapping_mul(0x9E37_79B9))
            ^ 0xA5A5_5A5A,
    );

    let guaranteed = f == 1 || f == 3 || f == 5 || f > TOWER_STANDARD_FLOORS;
    if !guaranteed && rng.gen_range(0..100) >= 65 {
        return None;
    }

    let db = CardDatabase::standard_core();
    let mut all_minions: Vec<&CardEntry> = db
        .collectible_cards()
        .filter(|c| c.def.kind == CardKind::Minion)
        .filter(|c| {
            if f <= 3 {
                matches!(c.def.rarity, Rarity::Common | Rarity::Rare)
            } else {
                true
            }
        })
        .collect();
    all_minions.sort_by(|a, b| a.def.id.cmp(&b.def.id));
    if all_minions.is_empty() {
        return None;
    }

    let rare_roll_pct = ((20 + f * 5 + luck_score.max(0) * 3).min(75)) as u32;
    let rarity_pool: Vec<&CardEntry> = if f >= 6 && rng.gen_range(0..100) < rare_roll_pct {
        all_minions
            .iter()
            .copied()
            .filter(|c| matches!(c.def.rarity, Rarity::Epic | Rarity::Legendary))
            .collect()
    } else if f >= 4 && rng.gen_range(0..100) < rare_roll_pct {
        all_minions
            .iter()
            .copied()
            .filter(|c| c.def.rarity != Rarity::Common)
            .collect()
    } else {
        Vec::new()
    };
    let base_pool = if rarity_pool.is_empty() {
        &all_minions
    } else {
        &rarity_pool
    };

    let class_biased: Vec<&CardEntry> = if rng.gen_range(0..100) < 40 {
        base_pool
            .iter()
            .copied()
            .filter(|c| c.def.class == Some(hero_class) || c.def.class.is_none())
            .collect()
    } else {
        Vec::new()
    };
    let final_pool = if class_biased.is_empty() {
        base_pool
    } else {
        &class_biased
    };

    let picked = final_pool[rng.gen_range(0..final_pool.len())];
    let shiny_pct = (8 + luck_score.max(0) * 3).min(45) as u32;
    let shiny = rng.gen_range(0..100) < shiny_pct;
    let max_attack = (1 + f / 2).clamp(1, 5) as i32;
    let max_health = (2 + f).clamp(3, 8) as i32;

    Some(PassiveEffect::WildTowerEncounter {
        card_id: picked.def.id.clone(),
        shiny,
        max_attack,
        max_health,
    })
}

/// Builds a 12-card Battle Tower starting deck placing chosen collection starters up front
/// (and marking Golden-owned starters in `shiny_indices`), falling back to the free starter deck.
pub fn build_tower_starter_deck_with_starters(
    hero_class: HeroClass,
    starters: &[String],
    golden_starters: &HashSet<String>,
) -> (Vec<String>, Vec<usize>) {
    let base = build_tower_starter_deck(hero_class);
    if starters.is_empty() {
        return (base, Vec::new());
    }
    let db = CardDatabase::standard_core();
    let mut deck = Vec::with_capacity(12);
    let mut shiny_indices = Vec::new();
    for cid in starters {
        let idx = deck.len();
        deck.push(cid.clone());
        if golden_starters.contains(cid) {
            shiny_indices.push(idx);
        }
    }
    for cid in base {
        if deck.len() >= 12 {
            break;
        }
        let max_copies = db
            .get(&cid)
            .map(|e| e.def.rarity.max_copies_in_deck())
            .unwrap_or(2);
        let already = deck.iter().filter(|id| *id == &cid).count();
        if already < max_copies {
            deck.push(cid);
        }
    }
    if deck.len() < 12 {
        let mut fallback: Vec<_> = db
            .class_cards(hero_class)
            .into_iter()
            .chain(db.neutral_cards())
            .filter(|c| c.def.rarity != Rarity::Legendary)
            .collect();
        fallback.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));
        for entry in fallback {
            if deck.len() >= 12 {
                break;
            }
            let already = deck.iter().filter(|id| id.as_str() == entry.def.id).count();
            if already < entry.def.rarity.max_copies_in_deck() {
                deck.push(entry.def.id.clone());
            }
        }
    }
    (deck, shiny_indices)
}

fn bucket_tier_name(tier: u8) -> &'static str {
    match tier {
        0 => "poke",
        1 => "great",
        2 => "ultra",
        3 => "rogue",
        _ => "master",
    }
}

/// Generates 3 thematic card buckets + optional 3 Held-Item Relic choices after clearing `cleared_floor`.
pub fn generate_tower_draft(
    seed: u64,
    hero_class: HeroClass,
    cleared_floor: i64,
    owned_relics: &[String],
) -> PendingTowerDraft {
    generate_tower_draft_with_meta(seed, hero_class, cleared_floor, owned_relics, 0, &[], 0, false)
}

/// Luck- and evolution-aware Battle Tower draft generator supporting deterministic rerolls.
#[allow(clippy::too_many_arguments)]
pub fn generate_tower_draft_with_meta(
    seed: u64,
    hero_class: HeroClass,
    cleared_floor: i64,
    owned_relics: &[String],
    luck_score: i64,
    starters: &[String],
    reroll_count: i64,
    bonus_reroll_granted: bool,
) -> PendingTowerDraft {
    let mut rng = StdRng::seed_from_u64(
        seed.wrapping_mul(0x517C_C1B7)
            .wrapping_add((cleared_floor as u64).wrapping_mul(997))
            .wrapping_add((reroll_count.max(0) as u64).wrapping_mul(0x9E37_79B9)),
    );
    let db = CardDatabase::standard_core();
    let class_cards: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .map(|c| c.def.id.clone())
        .collect();
    let class_low: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.cost <= 3)
        .map(|c| c.def.id.clone())
        .collect();
    let class_high: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.cost >= 4)
        .map(|c| c.def.id.clone())
        .collect();
    let rare_plus: Vec<String> = db
        .collectible_cards()
        .filter(|c| {
            c.def.rarity != Rarity::Common
                && (c.def.class == Some(hero_class) || c.def.class.is_none())
        })
        .map(|c| c.def.id.clone())
        .collect();
    let epic_plus: Vec<String> = db
        .collectible_cards()
        .filter(|c| {
            matches!(c.def.rarity, Rarity::Epic | Rarity::Legendary)
                && (c.def.class == Some(hero_class) || c.def.class.is_none())
        })
        .map(|c| c.def.id.clone())
        .collect();
    let legendaries: Vec<String> = db
        .collectible_cards()
        .filter(|c| {
            c.def.rarity == Rarity::Legendary
                && (c.def.class == Some(hero_class) || c.def.class.is_none())
        })
        .map(|c| c.def.id.clone())
        .collect();
    let neutrals: Vec<String> = db
        .neutral_cards()
        .into_iter()
        .map(|c| c.def.id.clone())
        .collect();

    // Evolution-line cards that evolve from any of the player's chosen starters.
    let starter_dex_ids: HashSet<u16> = starters
        .iter()
        .filter_map(|cid| db.get(cid))
        .map(|e| e.def.dex_id)
        .filter(|&d| d > 0)
        .collect();
    let starter_evolutions: Vec<String> = if starter_dex_ids.is_empty() {
        Vec::new()
    } else {
        db.collectible_cards()
            .filter(|c| {
                c.def.kind == CardKind::Minion
                    && (c.def.class == Some(hero_class) || c.def.class.is_none())
                    && evolves_from(c.def.dex_id).is_some_and(|prev| starter_dex_ids.contains(&prev))
            })
            .map(|c| c.def.id.clone())
            .collect()
    };

    let pick_one = |rng: &mut StdRng, pool: &[String], fallback: &[String]| -> String {
        let src = if pool.is_empty() { fallback } else { pool };
        src[rng.gen_range(0..src.len())].clone()
    };
    let pick3 = |rng: &mut StdRng, pool: &[String], fallback: &[String]| -> Vec<String> {
        (0..3).map(|_| pick_one(rng, pool, fallback)).collect()
    };

    let roll_tier = |rng: &mut StdRng, base_tier: u8| -> (u8, bool) {
        if luck_score <= 0 {
            return (base_tier, false);
        }
        let mut tier = base_tier;
        let mut upgraded = false;
        let step1_pct = (luck_score * 6).min(60) as u32;
        if tier < 4 && rng.gen_range(0..100) < step1_pct {
            tier += 1;
            upgraded = true;
            let step2_pct = (luck_score * 3).min(35) as u32;
            if tier < 4 && rng.gen_range(0..100) < step2_pct {
                tier += 1;
                if tier < 4 && luck_score >= 6 {
                    let step3_pct = (luck_score * 2).min(20) as u32;
                    if rng.gen_range(0..100) < step3_pct {
                        tier += 1;
                    }
                }
            }
        }
        (tier, upgraded)
    };

    let enhance_bucket = |rng: &mut StdRng,
                          cards: &mut Vec<String>,
                          tier: u8,
                          preserve_slot0: bool|
     -> Option<usize> {
        let keep_slot0 = preserve_slot0
            || cards
                .first()
                .and_then(|cid| db.get(cid))
                .is_some_and(|e| e.def.rarity == Rarity::Legendary);
        match tier {
            0 => None,
            1 => {
                if !rare_plus.is_empty() && !keep_slot0 {
                    cards[0] = pick_one(rng, &rare_plus, &class_cards);
                } else if !rare_plus.is_empty() && cards.len() > 1 {
                    cards[1] = pick_one(rng, &rare_plus, &class_cards);
                }
                None
            }
            2 => {
                if !epic_plus.is_empty() && !keep_slot0 {
                    cards[0] = pick_one(rng, &epic_plus, &class_cards);
                } else if !epic_plus.is_empty() && cards.len() > 1 {
                    cards[1] = pick_one(rng, &epic_plus, &class_cards);
                }
                None
            }
            3 => {
                if !epic_plus.is_empty() && !keep_slot0 {
                    cards[0] = pick_one(rng, &epic_plus, &class_cards);
                } else if !epic_plus.is_empty() && cards.len() > 1 {
                    cards[1] = pick_one(rng, &epic_plus, &class_cards);
                }
                Some(0)
            }
            _ => {
                if !legendaries.is_empty() && !keep_slot0 {
                    cards[0] = pick_one(rng, &legendaries, &epic_plus);
                    if !epic_plus.is_empty() && cards.len() > 1 {
                        cards[1] = pick_one(rng, &epic_plus, &class_cards);
                    }
                } else if !legendaries.is_empty() && cards.len() > 1 {
                    cards[1] = pick_one(rng, &legendaries, &epic_plus);
                } else if !epic_plus.is_empty() && cards.len() > 1 {
                    cards[1] = pick_one(rng, &epic_plus, &class_cards);
                }
                Some(0)
            }
        }
    };

    // Bucket 0: Tempo & Evolution Pack (boosts direct evolutions of active starters)
    let mut bucket_tempo = pick3(&mut rng, &class_low, &class_cards);
    let has_starter_evo_slot0 = !starter_evolutions.is_empty() && rng.gen_range(0..100) < 65;
    if has_starter_evo_slot0 {
        bucket_tempo[0] = pick_one(&mut rng, &starter_evolutions, &class_low);
    }
    let (tier0, up0) = roll_tier(&mut rng, 0);
    let shiny0 = enhance_bucket(&mut rng, &mut bucket_tempo, tier0, has_starter_evo_slot0);

    // Bucket 1: Ace & Legendary Pack
    let mut bucket_ace = Vec::with_capacity(3);
    if !legendaries.is_empty() && cleared_floor >= 2 {
        bucket_ace.push(pick_one(&mut rng, &legendaries, &class_cards));
        bucket_ace.extend(pick3(&mut rng, &class_high, &class_cards).into_iter().take(2));
    } else {
        bucket_ace = pick3(&mut rng, &class_high, &class_cards);
    }
    let base_ace_tier = if cleared_floor >= 4 {
        2
    } else if cleared_floor >= 2 {
        1
    } else {
        0
    };
    let (tier1, up1) = roll_tier(&mut rng, base_ace_tier);
    let shiny1 = if up1 {
        enhance_bucket(&mut rng, &mut bucket_ace, tier1, false)
    } else if tier1 >= 3 {
        Some(0)
    } else {
        None
    };

    // Bucket 2: Wild Synergy Pack
    let mut bucket_wild = vec![
        pick_one(&mut rng, &class_cards, &neutrals),
        pick_one(&mut rng, &neutrals, &class_cards),
        pick_one(&mut rng, &neutrals, &class_cards),
    ];
    let (tier2, up2) = roll_tier(&mut rng, 0);
    let shiny2 = enhance_bucket(&mut rng, &mut bucket_wild, tier2, false);

    let card_buckets = vec![
        TowerCardBucket {
            title: "Tempo & Evolution Pack".to_string(),
            cards: bucket_tempo,
            tier: bucket_tier_name(tier0).to_string(),
            upgraded_by_luck: up0,
            shiny_slot: shiny0,
        },
        TowerCardBucket {
            title: if cleared_floor >= 2 {
                "Ace & Legendary Pack".to_string()
            } else {
                "Heavy Power Pack".to_string()
            },
            cards: bucket_ace,
            tier: bucket_tier_name(tier1).to_string(),
            upgraded_by_luck: up1,
            shiny_slot: shiny1,
        },
        TowerCardBucket {
            title: "Wild Synergy Pack".to_string(),
            cards: bucket_wild,
            tier: bucket_tier_name(tier2).to_string(),
            upgraded_by_luck: up2,
            shiny_slot: shiny2,
        },
    ];

    // Offer a Held-Item Relic on even floors (2, 4, 6, 8, 10, ...) AND on Floor 1 so the run feels roguelike fast!
    let offers_relic = cleared_floor == 1 || cleared_floor % 2 == 0;
    let mut relic_upgraded_by_luck = false;
    let relic_choices = if offers_relic {
        let all = all_tower_relics();
        // Non-stackable rule-breakers never duplicate; numeric relics can stack in deeper floors.
        let eligible: Vec<TowerRelicDef> = all
            .iter()
            .filter(|r| !owned_relics.iter().any(|o| o == &r.id) || is_stackable_relic(&r.id))
            .cloned()
            .collect();
        let unowned: Vec<TowerRelicDef> = eligible
            .iter()
            .filter(|r| !owned_relics.iter().any(|o| o == &r.id))
            .cloned()
            .collect();
        let mut pool = if cleared_floor <= 4 && unowned.len() >= 3 {
            unowned
        } else if eligible.len() >= 3 {
            eligible
        } else {
            all
        };

        // Floor-scaled Ball tier filtering (deep floors unlock Rogue & Master pools naturally).
        let tier_filtered: Vec<TowerRelicDef> = pool
            .iter()
            .filter(|r| match cleared_floor {
                i64::MIN..=2 => r.tier == "great" || r.tier == "ultra" || r.tier == "rogue",
                3..=5 => true,
                _ => r.tier == "ultra" || r.tier == "rogue" || r.tier == "master",
            })
            .cloned()
            .collect();
        if tier_filtered.len() >= 3 {
            pool = tier_filtered;
        }

        // Shiny Luck can upgrade the relic pool directly to Rogue/Master (or Ultra+) tiers!
        if luck_score > 0 {
            let relic_luck_pct = (luck_score * 7).min(60) as u32;
            if rng.gen_range(0..100) < relic_luck_pct {
                let top_pool: Vec<TowerRelicDef> = pool
                    .iter()
                    .filter(|r| r.tier == "rogue" || r.tier == "master")
                    .cloned()
                    .collect();
                if top_pool.len() >= 3 {
                    pool = top_pool;
                    relic_upgraded_by_luck = true;
                } else {
                    let upper_pool: Vec<TowerRelicDef> = pool
                        .iter()
                        .filter(|r| r.tier != "great")
                        .cloned()
                        .collect();
                    if upper_pool.len() >= 3 {
                        pool = upper_pool;
                        relic_upgraded_by_luck = true;
                    }
                }
            }
        }
        let mut chosen = Vec::with_capacity(3);
        while chosen.len() < 3 && !pool.is_empty() {
            let idx = rng.gen_range(0..pool.len());
            chosen.push(pool.swap_remove(idx));
        }
        chosen
    } else {
        Vec::new()
    };

    PendingTowerDraft {
        cleared_floor,
        card_buckets,
        relic_choices,
        milestone_victory_reached: cleared_floor == TOWER_STANDARD_FLOORS,
        reroll_count,
        relic_upgraded_by_luck,
        bonus_reroll_granted,
    }
}

/// Computes end-of-run bonus `(gold, dust)` based on `highest_floor_cleared`.
pub const fn tower_run_payout(highest_floor_cleared: i64) -> (i64, i64) {
    let base_gold = highest_floor_cleared * 25;
    let base_dust = highest_floor_cleared * 20;
    let clear_bonus_gold = if highest_floor_cleared >= TOWER_STANDARD_FLOORS {
        120
    } else {
        0
    };
    let clear_bonus_dust = if highest_floor_cleared >= TOWER_STANDARD_FLOORS {
        100
    } else {
        0
    };
    (base_gold + clear_bonus_gold, base_dust + clear_bonus_dust)
}

fn row_to_run_summary(row: &DbRow<'_>) -> Result<TowerRunSummary, DbError> {
    let id: i64 = row.get(0)?;
    let hero_class: String = row.get(1)?;
    let status: String = row.get(2)?;
    let floor: i64 = row.get(3)?;
    let highest_floor_cleared: i64 = row.get(4)?;
    let endless_mode: bool = row.get::<i64>(5)? != 0;
    let deck_json: String = row.get(6)?;
    let relics_json: String = row.get(7)?;
    let pending_json: Option<String> = row.get(8)?;
    let wins: i64 = row.get(9)?;
    let seed: i64 = row.get(10)?;
    let reward_gold: i64 = row.get(11)?;
    let reward_dust: i64 = row.get(12)?;
    let created_at: i64 = row.get(13)?;
    let updated_at: i64 = row.get(14)?;
    let run_kind: String = row.get(15)?;
    let daily_key: Option<String> = row.get(16)?;
    let shiny_json: String = row.get(17)?;
    let starters_json: String = row.get(18)?;
    let luck_score: i64 = row.get(19)?;
    let rerolls_remaining: i64 = row.get(20)?;

    let deck: Vec<String> = serde_json::from_str(&deck_json).unwrap_or_default();
    let relics: Vec<String> = serde_json::from_str(&relics_json).unwrap_or_default();
    let shiny_indices: Vec<usize> = serde_json::from_str(&shiny_json).unwrap_or_default();
    let starters: Vec<String> = serde_json::from_str(&starters_json).unwrap_or_default();
    let pending_draft: Option<PendingTowerDraft> = pending_json
        .as_deref()
        .and_then(|raw| serde_json::from_str(raw).ok());
    let encounter = build_tower_floor_encounter(seed as u64, floor);

    Ok(TowerRunSummary {
        id,
        hero_class,
        run_kind,
        daily_key,
        status,
        floor,
        highest_floor_cleared,
        endless_mode,
        deck,
        shiny_indices,
        starters,
        luck_score,
        luck_tier: luck_tier_label(luck_score).to_string(),
        rerolls_remaining,
        active_starter_passives: Vec::new(),
        relics,
        pending_draft,
        wins,
        reward_gold,
        reward_dust,
        next_opponent_name: encounter.opponent_name,
        next_opponent_class: hero_class_to_starter_slug(encounter.hero_class).to_string(),
        next_opponent_hp: encounter.hp,
        next_opponent_theme: encounter.board_theme,
        created_at,
        updated_at,
    })
}

const SELECT_RUN_COLS: &str = "id, hero_class, status, floor, highest_floor_cleared, endless_mode,
    deck_json, relics_json, pending_draft_json, wins, seed,
    reward_gold, reward_dust, created_at, updated_at, run_kind, daily_key, shiny_indices_json,
    starters_json, luck_score, rerolls_remaining";

fn attach_starter_passives<C: DbQuery>(
    conn: &C,
    account_id: i64,
    summary: &mut TowerRunSummary,
) -> Result<(), DbError> {
    if summary.starters.is_empty() {
        return Ok(());
    }
    let unlocked_rows = conn.query_map(
        "SELECT card_id FROM card_mastery WHERE account_id = ?1 AND passive_unlocked != 0;",
        db_params![account_id],
        |r| r.get::<String>(0),
    )?;
    let unlocked_set: HashSet<String> = unlocked_rows.into_iter().collect();
    let db = CardDatabase::standard_core();
    summary.active_starter_passives = summary
        .starters
        .iter()
        .filter(|cid| unlocked_set.contains(*cid))
        .filter_map(|cid| db.get(cid))
        .map(starter_passive_for_card)
        .collect();
    Ok(())
}

/// Loads permanent `StarterMasteryEntry` records for all owned collectible minions
/// (plus any minion with stored candy or Tower ribbon) for `account_id`.
pub fn load_starter_mastery_entries<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<(Vec<StarterMasteryEntry>, usize, usize), DbError> {
    let owned_rows = conn.query_map(
        "SELECT card_id, normal_count, golden_count FROM collection WHERE account_id = ?1;",
        db_params![account_id],
        |r| Ok((r.get::<String>(0)?, r.get::<i64>(1)?, r.get::<i64>(2)?)),
    )?;
    let mut owned_map: HashMap<String, (i64, i64)> = HashMap::with_capacity(owned_rows.len());
    for (cid, n, g) in owned_rows {
        owned_map.insert(cid, (n, g));
    }

    let mastery_rows = conn.query_map(
        "SELECT card_id, candy, cost_reductions, passive_unlocked, tower_ribbon, tower_clears
         FROM card_mastery WHERE account_id = ?1;",
        db_params![account_id],
        |r| {
            Ok((
                r.get::<String>(0)?,
                r.get::<i64>(1)?,
                r.get::<i64>(2)?,
                r.get::<i64>(3)? != 0,
                r.get::<i64>(4)? != 0,
                r.get::<i64>(5)?,
            ))
        },
    )?;
    let mut mastery_map: HashMap<String, (i64, i64, bool, bool, i64)> =
        HashMap::with_capacity(mastery_rows.len());
    for (cid, candy, reductions, passive, ribbon, clears) in mastery_rows {
        mastery_map.insert(cid, (candy, reductions, passive, ribbon, clears));
    }

    let db = CardDatabase::standard_core();
    let mut entries = Vec::new();
    let mut total_ribbons = 0usize;
    let mut total_ribbon_species = 0usize;

    for card in db.collectible_cards() {
        if card.def.kind != CardKind::Minion {
            continue;
        }
        total_ribbon_species += 1;
        let (normal_count, golden_count) = owned_map.get(&card.def.id).copied().unwrap_or((0, 0));
        let owned = normal_count + golden_count > 0;
        let golden_owned = golden_count > 0;
        let (candy, cost_reductions, passive_unlocked, tower_ribbon, tower_clears) =
            mastery_map.get(&card.def.id).copied().unwrap_or((0, 0, false, false, 0));
        if tower_ribbon {
            total_ribbons += 1;
        }
        if !owned && candy == 0 && !tower_ribbon {
            continue;
        }
        entries.push(build_mastery_entry(
            card,
            owned,
            normal_count,
            golden_owned,
            candy,
            cost_reductions,
            passive_unlocked,
            tower_ribbon,
            tower_clears,
        ));
    }

    entries.sort_by(|a, b| {
        b.golden_owned
            .cmp(&a.golden_owned)
            .then_with(|| b.candy.cmp(&a.candy))
            .then_with(|| a.effective_points.cmp(&b.effective_points))
            .then_with(|| a.cost.cmp(&b.cost))
            .then_with(|| a.card_id.cmp(&b.card_id))
    });

    Ok((entries, total_ribbons, total_ribbon_species))
}

#[allow(clippy::too_many_arguments)]
fn build_mastery_entry(
    card: &CardEntry,
    owned: bool,
    normal_count: i64,
    golden_owned: bool,
    candy: i64,
    cost_reductions: i64,
    passive_unlocked: bool,
    tower_ribbon: bool,
    tower_clears: i64,
) -> StarterMasteryEntry {
    let rarity = card.def.rarity;
    let hero_class = card
        .def
        .class
        .map(hero_class_to_starter_slug)
        .unwrap_or("neutral")
        .to_string();
    let base_points = base_starter_points(rarity);
    let max_red = max_cost_reductions_for_rarity(rarity);
    let effective_points = effective_starter_points(rarity, cost_reductions);
    StarterMasteryEntry {
        card_id: card.def.id.clone(),
        name: card.def.name.clone(),
        dex_id: card.def.dex_id,
        hero_class,
        rarity: format!("{rarity:?}"),
        cost: card.def.cost,
        owned,
        golden_owned,
        base_points,
        effective_points,
        cost_reductions,
        max_cost_reductions: max_red,
        next_cost_reduction_candy: cost_reduction_candy_cost(rarity, cost_reductions),
        candy,
        passive_unlocked,
        passive_unlock_candy: passive_unlock_candy_cost(rarity),
        passive: starter_passive_for_card(card),
        shiny_awaken_candy: shiny_awaken_candy_cost(rarity),
        can_awaken_shiny: owned && normal_count > 0 && !golden_owned,
        shiny_luck_bonus: shiny_luck_value(rarity),
        tower_ribbon,
        tower_clears,
    }
}

/// Loads a live Battle Tower run ready to start a floor match.
pub async fn load_run_for_match(
    db: &Db,
    account_id: i64,
    run_id: i64,
) -> Result<Result<(TowerRunSummary, u64), TowerError>, DbError> {
    db.call(move |conn| {
        let sql = format!(
            "SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1 AND account_id = ?2;"
        );
        let row: Option<(TowerRunSummary, i64)> = conn
            .query_row(&sql, db_params![run_id, account_id], |r| {
                Ok((row_to_run_summary(r)?, r.get::<i64>(10)?))
            })
            .optional()?;
        let Some((mut summary, seed)) = row else {
            return Ok(Err(TowerError::RunNotFound));
        };
        if summary.status != "active" {
            return Ok(Err(TowerError::InvalidRunState(format!(
                "Tower run status is '{}' — complete draft or start a new run.",
                summary.status
            ))));
        }
        attach_starter_passives(conn, account_id, &mut summary)?;
        Ok(Ok((summary, seed as u64)))
    })
    .await
}

/// Permanently settles every Wild Pokémon captured during a Tower battle into `collection`,
/// `card_mastery` (Species Candy), and duplicate gold/dust refunds — kept even if the floor was lost!
fn settle_caught_pokemon_in_tx<C: DbQuery>(
    tx: &C,
    account_id: i64,
    caught: &[(String, bool)],
    added_to_run_deck: bool,
    now: i64,
) -> Result<(Vec<CaughtPokemonReward>, i64, i64), DbError> {
    if caught.is_empty() {
        return Ok((Vec::new(), 0, 0));
    }
    let db_cards = CardDatabase::standard_core();
    let mut rewards = Vec::with_capacity(caught.len());
    let mut total_refund_gold = 0_i64;
    let mut total_refund_dust = 0_i64;

    for (card_id, is_shiny) in caught {
        let Some(entry) = db_cards
            .get(card_id)
            .filter(|e| e.def.collectible && e.def.kind == CardKind::Minion)
        else {
            continue;
        };
        let (normal_count, golden_count): (i64, i64) = tx
            .query_row(
                "SELECT normal_count, golden_count FROM collection
                 WHERE account_id = ?1 AND card_id = ?2;",
                db_params![account_id, card_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or((0, 0));
        let cap = entry.def.rarity.max_copies_in_deck() as i64;
        let finish = if *is_shiny {
            CardFinish::Golden
        } else {
            CardFinish::Normal
        };
        let cur_for_finish = if *is_shiny {
            golden_count
        } else {
            normal_count
        };

        let (added_to_collection, refund_gold, refund_dust) = if cur_for_finish < cap {
            let (add_n, add_g) = if *is_shiny { (0_i64, 1_i64) } else { (1_i64, 0_i64) };
            tx.execute(
                "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(account_id, card_id) DO UPDATE SET
                    normal_count = collection.normal_count + excluded.normal_count,
                    golden_count = collection.golden_count + excluded.golden_count,
                    updated_at = excluded.updated_at;",
                db_params![account_id, card_id, add_n, add_g, now],
            )?;
            (true, 0, 0)
        } else {
            (
                false,
                duplicate_refund_gold(entry.def.rarity, finish),
                duplicate_bonus_dust(entry.def.rarity, finish),
            )
        };

        let candy = if *is_shiny { 12_i64 } else { 3_i64 };
        credit_card_candy(tx, account_id, card_id, candy, now)?;

        total_refund_gold += refund_gold;
        total_refund_dust += refund_dust;
        rewards.push(CaughtPokemonReward {
            card_id: card_id.clone(),
            name: entry.def.name.clone(),
            shiny: *is_shiny,
            added_to_collection,
            added_to_run_deck,
            candy_awarded: candy,
            refund_gold,
            refund_dust,
        });
    }

    if total_refund_gold > 0 || total_refund_dust > 0 {
        tx.execute(
            "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
            db_params![total_refund_gold, total_refund_dust, account_id],
        )?;
    }

    Ok((rewards, total_refund_gold, total_refund_dust))
}

/// Records the outcome of a Battle Tower floor battle inside `match_actor.rs`.
pub async fn settle_tower_battle(
    db: &Db,
    account_id: i64,
    run_id: i64,
    floor: i64,
    won: bool,
) -> Result<TowerPostMatchOutcome, DbError> {
    settle_tower_battle_with_catches(db, account_id, run_id, floor, won, &[]).await
}

/// Records the outcome of a Battle Tower floor battle AND permanently settles any Wild Pokémon
/// captured during the fight (kept in collection + Species Candy even if the floor was lost!).
pub async fn settle_tower_battle_with_catches(
    db: &Db,
    account_id: i64,
    run_id: i64,
    floor: i64,
    won: bool,
    caught: &[(String, bool)],
) -> Result<TowerPostMatchOutcome, DbError> {
    let now = unix_now_secs();
    let caught_vec: Vec<(String, bool)> = caught.to_vec();
    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_account(account_id)?;
        let row: Option<(
            String,
            String,
            i64,
            i64,
            i64,
            String,
            i64,
            i64,
            String,
            i64,
            i64,
            String,
            String,
            String,
        )> = tx
            .query_row(
                "SELECT status, hero_class, floor, highest_floor_cleared, endless_mode, relics_json,
                        wins, seed, starters_json, luck_score, rerolls_remaining,
                        deck_json, shiny_indices_json, run_kind
                 FROM tower_runs
                 WHERE id = ?1 AND account_id = ?2;",
                db_params![run_id, account_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                        r.get(12)?,
                        r.get(13)?,
                    ))
                },
            )
            .optional()?;

        let Some((
            status,
            hero_slug,
            cur_floor,
            highest_before,
            endless_int,
            relics_json,
            wins,
            seed,
            starters_json,
            luck_score,
            rerolls_remaining,
            deck_json,
            shiny_json,
            run_kind,
        )) = row
        else {
            return Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won,
                run_finished: true,
                reached_standard_victory: false,
                endless_mode: false,
                run_bonus_gold: 0,
                run_bonus_dust: 0,
                candy_awarded: Vec::new(),
                caught_pokemon: Vec::new(),
                new_ribbons: Vec::new(),
                ribbon_class_packs_awarded: 0,
                ribbon_bonus_gold: 0,
                ribbon_bonus_dust: 0,
                bonus_reroll_granted: false,
                pending_draft: None,
            });
        };

        let endless_mode = endless_int != 0;

        // Guard against mid-battle abandon double-payout and post-abandon run resurrection.
        if status != "active" || cur_floor != floor {
            return Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won,
                run_finished: true,
                reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                endless_mode,
                run_bonus_gold: 0,
                run_bonus_dust: 0,
                candy_awarded: Vec::new(),
                caught_pokemon: Vec::new(),
                new_ribbons: Vec::new(),
                ribbon_class_packs_awarded: 0,
                ribbon_bonus_gold: 0,
                ribbon_bonus_dust: 0,
                bonus_reroll_granted: false,
                pending_draft: None,
            });
        }

        if won {
            let hero_class = parse_hero_class(&hero_slug).unwrap_or(HeroClass::Fire);
            let relics: Vec<String> = serde_json::from_str(&relics_json).unwrap_or_default();
            let starters: Vec<String> = serde_json::from_str(&starters_json).unwrap_or_default();
            let mut deck: Vec<String> = serde_json::from_str(&deck_json).unwrap_or_default();
            let mut shiny_indices: Vec<usize> =
                serde_json::from_str(&shiny_json).unwrap_or_default();
            let db_cards = CardDatabase::standard_core();
            for (cid, is_shiny) in &caught_vec {
                if db_cards
                    .get(cid)
                    .is_some_and(|e| e.def.collectible && e.def.kind == CardKind::Minion)
                {
                    let idx = deck.len();
                    deck.push(cid.clone());
                    if *is_shiny && !shiny_indices.contains(&idx) {
                        shiny_indices.push(idx);
                    }
                }
            }
            let updated_deck_json =
                serde_json::to_string(&deck).unwrap_or_else(|_| deck_json.clone());
            let updated_shiny_json =
                serde_json::to_string(&shiny_indices).unwrap_or_else(|_| shiny_json.clone());
            let new_highest = highest_before.max(floor);

            // Deterministic Luck roll for bonus free reroll + milestone reroll replenishment.
            let milestone_reroll = if floor == 4 || (floor >= 7 && (floor - 7) % 3 == 0) {
                1_i64
            } else {
                0_i64
            };
            let mut luck_reroll_rng = StdRng::seed_from_u64(
                (seed as u64)
                    .wrapping_mul(0xBF58_476D)
                    .wrapping_add((floor as u64).wrapping_mul(7919)),
            );
            let bonus_reroll_granted = luck_score > 0
                && luck_reroll_rng.gen_range(0..100) < ((luck_score * 4).min(40) as u32);
            let next_rerolls =
                rerolls_remaining + milestone_reroll + i64::from(bonus_reroll_granted);

            let draft = generate_tower_draft_with_meta(
                seed as u64,
                hero_class,
                floor,
                &relics,
                luck_score,
                &starters,
                0,
                bonus_reroll_granted,
            );
            let draft_json = serde_json::to_string(&draft).unwrap_or_else(|_| "{}".to_string());
            let next_status = if floor == TOWER_STANDARD_FLOORS && !endless_mode {
                "awaiting_endless_choice"
            } else {
                "awaiting_draft"
            };
            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = ?1, highest_floor_cleared = ?2, wins = ?3,
                     pending_draft_json = ?4, rerolls_remaining = ?5,
                     deck_json = ?6, shiny_indices_json = ?7, updated_at = ?8
                 WHERE id = ?9 AND account_id = ?10 AND status = 'active' AND floor = ?11;",
                db_params![
                    next_status,
                    new_highest,
                    wins + 1,
                    draft_json,
                    next_rerolls,
                    updated_deck_json,
                    updated_shiny_json,
                    now,
                    run_id,
                    account_id,
                    floor
                ],
            )?;
            if updated != 1 {
                return Ok(TowerPostMatchOutcome {
                    run_id,
                    floor,
                    won,
                    run_finished: true,
                    reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                    endless_mode,
                    run_bonus_gold: 0,
                    run_bonus_dust: 0,
                    candy_awarded: Vec::new(),
                    caught_pokemon: Vec::new(),
                    new_ribbons: Vec::new(),
                    ribbon_class_packs_awarded: 0,
                    ribbon_bonus_gold: 0,
                    ribbon_bonus_dust: 0,
                    bonus_reroll_granted: false,
                    pending_draft: None,
                });
            }

            let (caught_pokemon, _, _) = if run_kind == "daily_practice" {
                (Vec::new(), 0_i64, 0_i64)
            } else {
                settle_caught_pokemon_in_tx(&tx, account_id, &caught_vec, true, now)?
            };

            // Award per-floor Species Candy to every active starter (kept even if a later floor loses!).
            let floor_candy = floor_clear_candy_reward(floor);
            let mut candy_awarded = Vec::new();
            for cid in &starters {
                credit_card_candy(&tx, account_id, cid, floor_candy, now)?;
                let name = db_cards
                    .get(cid)
                    .map(|c| c.def.name.clone())
                    .unwrap_or_else(|| cid.clone());
                candy_awarded.push(CandyAward {
                    card_id: cid.clone(),
                    name,
                    amount: floor_candy,
                });
            }

            // Award permanent Tower Ribbons + Free Class Pack Tickets on standard Floor 7 clear!
            // Exempt from daily_match_gold_cap so PvE meta progression never hits a wall.
            let mut new_ribbons = Vec::new();
            let mut ribbon_class_packs_awarded = 0_i64;
            let mut ribbon_bonus_gold = 0_i64;
            let mut ribbon_bonus_dust = 0_i64;
            if floor == TOWER_STANDARD_FLOORS && !endless_mode && !starters.is_empty() {
                for cid in &starters {
                    let prev_ribbon: i64 = tx
                        .query_row(
                            "SELECT tower_ribbon FROM card_mastery
                             WHERE account_id = ?1 AND card_id = ?2;",
                            db_params![account_id, cid],
                            |r| r.get(0),
                        )
                        .optional()?
                        .unwrap_or(0);
                    tx.execute(
                        "INSERT INTO card_mastery (
                            account_id, card_id, candy, cost_reductions, passive_unlocked,
                            tower_ribbon, tower_clears, updated_at
                         ) VALUES (?1, ?2, 0, 0, 0, 1, 1, ?3)
                         ON CONFLICT(account_id, card_id) DO UPDATE SET
                            tower_ribbon = 1,
                            tower_clears = card_mastery.tower_clears + 1,
                            updated_at = excluded.updated_at;",
                        db_params![account_id, cid, now],
                    )?;
                    if prev_ribbon == 0 {
                        let ticket_class_slug = db_cards
                            .get(cid)
                            .and_then(|c| c.def.class)
                            .map(hero_class_to_starter_slug)
                            .unwrap_or(hero_slug.as_str());
                        grant_class_pack_ticket(&tx, account_id, ticket_class_slug, 1, now)?;
                        new_ribbons.push(cid.clone());
                        ribbon_class_packs_awarded += 1;
                        ribbon_bonus_gold += RIBBON_FIRST_CLEAR_GOLD;
                        ribbon_bonus_dust += RIBBON_FIRST_CLEAR_DUST;
                    }
                }
                if ribbon_bonus_gold > 0 || ribbon_bonus_dust > 0 {
                    tx.execute(
                        "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                        db_params![ribbon_bonus_gold, ribbon_bonus_dust, account_id],
                    )?;
                }
            }

            tx.commit()?;
            Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won: true,
                run_finished: false,
                reached_standard_victory: floor == TOWER_STANDARD_FLOORS && !endless_mode,
                endless_mode,
                run_bonus_gold: 0,
                run_bonus_dust: 0,
                candy_awarded,
                caught_pokemon,
                new_ribbons,
                ribbon_class_packs_awarded,
                ribbon_bonus_gold,
                ribbon_bonus_dust,
                bonus_reroll_granted,
                pending_draft: Some(draft),
            })
        } else {
            let (bonus_gold, bonus_dust) = tower_run_payout(highest_before);
            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = 'completed', pending_draft_json = NULL,
                     reward_gold = ?1, reward_dust = ?2, updated_at = ?3, finished_at = ?3
                 WHERE id = ?4 AND account_id = ?5 AND status = 'active' AND floor = ?6;",
                db_params![bonus_gold, bonus_dust, now, run_id, account_id, floor],
            )?;
            if updated != 1 {
                return Ok(TowerPostMatchOutcome {
                    run_id,
                    floor,
                    won: false,
                    run_finished: true,
                    reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                    endless_mode,
                    run_bonus_gold: 0,
                    run_bonus_dust: 0,
                    candy_awarded: Vec::new(),
                    caught_pokemon: Vec::new(),
                    new_ribbons: Vec::new(),
                    ribbon_class_packs_awarded: 0,
                    ribbon_bonus_gold: 0,
                    ribbon_bonus_dust: 0,
                    bonus_reroll_granted: false,
                    pending_draft: None,
                });
            }
            tx.execute(
                "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                db_params![bonus_gold, bonus_dust, account_id],
            )?;
            let (caught_pokemon, _, _) = if run_kind == "daily_practice" {
                (Vec::new(), 0_i64, 0_i64)
            } else {
                settle_caught_pokemon_in_tx(&tx, account_id, &caught_vec, false, now)?
            };
            tx.commit()?;
            Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won: false,
                run_finished: true,
                reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                endless_mode,
                run_bonus_gold: bonus_gold,
                run_bonus_dust: bonus_dust,
                candy_awarded: Vec::new(),
                caught_pokemon,
                new_ribbons: Vec::new(),
                ribbon_class_packs_awarded: 0,
                ribbon_bonus_gold: 0,
                ribbon_bonus_dust: 0,
                bonus_reroll_granted: false,
                pending_draft: None,
            })
        }
    })
    .await
}

/// `GET /api/tower/status` (authenticated)
pub async fn tower_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<TowerStatusResponse>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let today = today_daily_key();

    let resp = state
        .db
        .call(move |conn| {
            let active_sql = format!(
                "SELECT {SELECT_RUN_COLS}
                 FROM tower_runs
                 WHERE account_id = ?1
                   AND status IN ('active', 'awaiting_draft', 'awaiting_endless_choice')
                 ORDER BY updated_at DESC, id DESC
                 LIMIT 1;"
            );
            let mut active_run = conn
                .query_row(&active_sql, db_params![account_id], row_to_run_summary)
                .optional()?;
            if let Some(ref mut run) = active_run {
                attach_starter_passives(conn, account_id, run)?;
            }

            let (best_floor, total_clears, endless_best_floor): (i64, i64, i64) = conn.query_row(
                "SELECT COALESCE(MAX(highest_floor_cleared), 0),
                        COALESCE(SUM(CASE WHEN highest_floor_cleared >= 7 THEN 1 ELSE 0 END), 0),
                        COALESCE(MAX(CASE WHEN endless_mode = 1 THEN highest_floor_cleared ELSE 0 END), 0)
                 FROM tower_runs
                 WHERE account_id = ?1;",
                db_params![account_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;

            let daily_best_floor_today: i64 = conn.query_row(
                "SELECT COALESCE(MAX(highest_floor_cleared), 0)
                 FROM tower_runs
                 WHERE account_id = ?1 AND run_kind = 'daily' AND daily_key = ?2;",
                db_params![account_id, today],
                |r| r.get(0),
            )?;

            let recent_sql = format!(
                "SELECT {SELECT_RUN_COLS}
                 FROM tower_runs
                 WHERE account_id = ?1 AND status IN ('completed', 'abandoned')
                 ORDER BY updated_at DESC, id DESC
                 LIMIT 10;"
            );
            let recent_runs =
                conn.query_map(&recent_sql, db_params![account_id], row_to_run_summary)?;
            let (starter_mastery, total_ribbons, total_ribbon_species) =
                load_starter_mastery_entries(conn, account_id)?;

            Ok(TowerStatusResponse {
                active_run,
                best_floor,
                total_clears,
                endless_best_floor,
                daily_key_today: today,
                daily_best_floor_today,
                recent_runs,
                relic_catalog: all_tower_relics(),
                starter_budget: TOWER_STARTER_BUDGET,
                max_starters: TOWER_MAX_STARTERS,
                total_ribbons,
                total_ribbon_species,
                starter_mastery,
            })
        })
        .await
        .map_err(|_| TowerError::Internal)?;

    Ok(Json(resp))
}

/// `GET /api/tower/daily-leaderboard` (authenticated): today's shared-seed Battle Tower leaderboard.
pub async fn daily_tower_leaderboard_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DailyTowerLeaderboardResponse>, TowerError> {
    let _account = authenticate_bearer(&state, &headers).await?;
    let today = today_daily_key();
    let today_db = today.clone();

    let entries = state
        .db
        .call(move |conn| {
            let rows = conn.query_map(
                "SELECT a.nickname,
                        (SELECT t2.hero_class FROM tower_runs t2
                         WHERE t2.account_id = a.id AND t2.run_kind = 'daily' AND t2.daily_key = ?1
                         ORDER BY t2.highest_floor_cleared DESC, t2.wins DESC, t2.id DESC LIMIT 1),
                        MAX(t.highest_floor_cleared) AS best_floor,
                        MAX(t.wins) AS best_wins,
                        MAX(t.endless_mode) AS endless
                 FROM tower_runs t
                 INNER JOIN accounts a ON a.id = t.account_id
                 LEFT JOIN account_trust tr ON tr.account_id = a.id
                 WHERE t.run_kind = 'daily'
                   AND t.daily_key = ?1
                   AND t.highest_floor_cleared > 0
                   AND COALESCE(tr.trust_state, 'clean') NOT IN ('shadow_restricted', 'pending_wave_ban', 'banned')
                 GROUP BY a.id, a.nickname
                 ORDER BY best_floor DESC, best_wins DESC, a.id ASC
                 LIMIT 50;",
                db_params![today_db],
                |r| {
                    Ok((
                        r.get::<String>(0)?,
                        r.get::<Option<String>>(1)?,
                        r.get::<i64>(2)?,
                        r.get::<i64>(3)?,
                        r.get::<i64>(4)?,
                    ))
                },
            )?;
            let mut out = Vec::with_capacity(rows.len());
            for (i, (nickname, hc, highest_floor, wins, endless)) in rows.into_iter().enumerate() {
                out.push(DailyTowerLeaderboardRow {
                    rank: i + 1,
                    nickname,
                    hero_class: hc.unwrap_or_else(|| "fire".to_string()),
                    highest_floor,
                    wins,
                    endless_mode: endless != 0,
                });
            }
            Ok(out)
        })
        .await
        .map_err(|_| TowerError::Internal)?;

    Ok(Json(DailyTowerLeaderboardResponse {
        daily_key: today,
        entries,
    }))
}

/// `POST /api/tower/start` (authenticated): starts a free Floor 1 Battle Tower run
/// (`run_kind`: `"standard"` or `"daily"`), optionally customizing up to 10pt of owned starters.
pub async fn start_tower_run_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<StartTowerRunRequest>,
) -> Result<(StatusCode, Json<TowerRunSummary>), TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let hero_class = parse_hero_class(&payload.hero_class).ok_or(TowerError::InvalidHeroClass)?;
    let hero_slug = hero_class_to_starter_slug(hero_class).to_string();

    // Pre-validate starter card list syntax & eligibility against CardDatabase.
    let mut cleaned_starters = Vec::with_capacity(payload.starter_card_ids.len());
    let mut seen_starters = HashSet::new();
    let db_cards = CardDatabase::standard_core();
    for raw_id in &payload.starter_card_ids {
        let cid = raw_id.trim();
        if cid.is_empty() {
            continue;
        }
        if !seen_starters.insert(cid.to_string()) {
            return Err(TowerError::InvalidStarterSelection(
                "Duplicate starter Pokémon selected.".to_string(),
            ));
        }
        let Some(entry) = db_cards.get(cid).filter(|c| c.def.collectible) else {
            return Err(TowerError::InvalidStarterSelection(format!(
                "Unknown collectible starter card '{cid}'."
            )));
        };
        if entry.def.kind != CardKind::Minion {
            return Err(TowerError::InvalidStarterSelection(
                "Only Pokémon minion cards can be selected as Tower starters.".to_string(),
            ));
        }
        if entry.def.class.is_some() && entry.def.class != Some(hero_class) {
            return Err(TowerError::InvalidStarterSelection(
                "Starter Pokémon must belong to the chosen class or be Neutral.".to_string(),
            ));
        }
        cleaned_starters.push(cid.to_string());
    }
    if cleaned_starters.len() > TOWER_MAX_STARTERS {
        return Err(TowerError::InvalidStarterSelection(format!(
            "At most {TOWER_MAX_STARTERS} starter Pokémon can be chosen."
        )));
    }

    let is_daily = payload.run_kind.trim().eq_ignore_ascii_case("daily");
    let run_kind = if is_daily { "daily" } else { "standard" }.to_string();
    let daily_key = if is_daily {
        Some(today_daily_key())
    } else {
        None
    };
    let seed = if let Some(ref key) = daily_key {
        daily_seed_for_key(key) as i64
    } else {
        (rand::rngs::OsRng.gen::<u64>() & 0x7FFF_FFFF_FFFF_FFFF) as i64
    };
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<TowerRunSummary, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let existing: bool = tx
                .query_row(
                    "SELECT 1 FROM tower_runs
                     WHERE account_id = ?1
                       AND status IN ('active', 'awaiting_draft', 'awaiting_endless_choice')
                     LIMIT 1;",
                    db_params![account_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if existing {
                return Ok(Err(TowerError::ActiveRunExists));
            }

            // Validate starter ownership, point budget (<= 10pt), and compute Shiny Luck!
            let db_cards = CardDatabase::standard_core();
            let mut golden_starters = HashSet::new();
            let mut total_points = 0_i64;
            let mut luck_score = 0_i64;

            for cid in &cleaned_starters {
                let owned: (i64, i64) = tx
                    .query_row(
                        "SELECT normal_count, golden_count FROM collection
                         WHERE account_id = ?1 AND card_id = ?2;",
                        db_params![account_id, cid],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?
                    .unwrap_or((0, 0));
                if owned.0 + owned.1 <= 0 {
                    return Ok(Err(TowerError::InvalidStarterSelection(format!(
                        "You must collect '{cid}' before using it as a Tower starter."
                    ))));
                }
                let reductions: i64 = tx
                    .query_row(
                        "SELECT cost_reductions FROM card_mastery
                         WHERE account_id = ?1 AND card_id = ?2;",
                        db_params![account_id, cid],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or(0);
                let rarity = db_cards
                    .get(cid)
                    .map(|e| e.def.rarity)
                    .unwrap_or(Rarity::Common);
                total_points += effective_starter_points(rarity, reductions);
                if owned.1 > 0 {
                    golden_starters.insert(cid.clone());
                    luck_score += shiny_luck_value(rarity);
                }
            }
            if total_points > TOWER_STARTER_BUDGET {
                return Ok(Err(TowerError::InvalidStarterSelection(format!(
                    "Starter team exceeds the {TOWER_STARTER_BUDGET}pt budget ({total_points}pt)."
                ))));
            }

            let (starter_deck, initial_shiny_indices) =
                build_tower_starter_deck_with_starters(hero_class, &cleaned_starters, &golden_starters);
            let deck_json = serde_json::to_string(&starter_deck)
                .map_err(|e| DbError::Serialization(e.to_string()))?;
            let shiny_json = serde_json::to_string(&initial_shiny_indices)
                .map_err(|e| DbError::Serialization(e.to_string()))?;
            let starters_json = serde_json::to_string(&cleaned_starters)
                .map_err(|e| DbError::Serialization(e.to_string()))?;
            let initial_rerolls = initial_rerolls_for_luck(luck_score);

            // Anti-retry rule for Daily Seed Tower: only the first daily attempt counts on the
            // official leaderboard; subsequent attempts the same day run as `daily_practice`.
            let effective_run_kind = if let Some(ref key) = daily_key {
                let already_tried_today: bool = tx
                    .query_row(
                        "SELECT 1 FROM tower_runs
                         WHERE account_id = ?1 AND run_kind = 'daily' AND daily_key = ?2
                         LIMIT 1;",
                        db_params![account_id, key],
                        |_| Ok(true),
                    )
                    .optional()?
                    .unwrap_or(false);
                if already_tried_today {
                    "daily_practice".to_string()
                } else {
                    run_kind
                }
            } else {
                run_kind
            };

            let run_id: i64 = tx.query_row(
                "INSERT INTO tower_runs (
                    account_id, hero_class, status, floor, highest_floor_cleared, endless_mode,
                    deck_json, relics_json, pending_draft_json, wins, seed,
                    reward_gold, reward_dust, created_at, updated_at,
                    run_kind, daily_key, shiny_indices_json,
                    starters_json, luck_score, rerolls_remaining
                 ) VALUES (?1, ?2, 'active', 1, 0, 0, ?3, '[]', NULL, 0, ?4, 0, 0, ?5, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 RETURNING id;",
                db_params![
                    account_id,
                    hero_slug,
                    deck_json,
                    seed,
                    now,
                    effective_run_kind,
                    daily_key,
                    shiny_json,
                    starters_json,
                    luck_score,
                    initial_rerolls
                ],
                |r| r.get(0),
            )?;
            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let mut summary = tx.query_row(&select_sql, db_params![run_id], row_to_run_summary)?;
            attach_starter_passives(&tx, account_id, &mut summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok((StatusCode::CREATED, Json(summary))),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/draft` (authenticated): commits card bucket + optional relic + optional
/// Campfire action (`trim` remove 1 card OR `forge` upgrade 1 card to Shiny +1/+1).
pub async fn submit_tower_draft_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<SubmitTowerDraftRequest>,
) -> Result<Json<TowerRunSummary>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<TowerRunSummary, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let row: Option<(String, i64, String, String, Option<String>, String)> = tx
                .query_row(
                    "SELECT status, floor, deck_json, relics_json, pending_draft_json, shiny_indices_json
                     FROM tower_runs
                     WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .optional()?;
            let Some((status, floor, deck_json, relics_json, pending_json, shiny_json)) = row
            else {
                return Ok(Err(TowerError::RunNotFound));
            };
            if status != "awaiting_draft" && status != "awaiting_endless_choice" {
                return Ok(Err(TowerError::InvalidRunState(
                    "This run does not have a pending draft.".to_string(),
                )));
            }
            let Some(draft) = pending_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<PendingTowerDraft>(s).ok())
            else {
                return Ok(Err(TowerError::InvalidRunState(
                    "Missing draft choices.".to_string(),
                )));
            };

            let Some(bucket) = draft.card_buckets.get(payload.bucket_index) else {
                return Ok(Err(TowerError::InvalidDraftChoice));
            };

            let mut deck: Vec<String> = serde_json::from_str(&deck_json).unwrap_or_default();
            let mut shiny_indices: Vec<usize> =
                serde_json::from_str(&shiny_json).unwrap_or_default();

            // Apply optional Campfire Strategic Node BEFORE appending the new bucket!
            if let Some(action) = payload.camp_action.as_deref() {
                match action.trim().to_ascii_lowercase().as_str() {
                    "trim" => {
                        if let Some(idx) = payload.camp_card_index {
                            if deck.len() > 8 && idx < deck.len() {
                                deck.remove(idx);
                                shiny_indices.retain(|&s| s != idx);
                                for s in &mut shiny_indices {
                                    if *s > idx {
                                        *s -= 1;
                                    }
                                }
                            }
                        }
                    }
                    "forge" => {
                        if let Some(idx) = payload.camp_card_index {
                            if idx < deck.len() && !shiny_indices.contains(&idx) {
                                shiny_indices.push(idx);
                                shiny_indices.sort_unstable();
                            }
                        }
                    }
                    _ => {}
                }
            }

            let base_idx = deck.len();
            deck.extend(bucket.cards.iter().cloned());
            if let Some(slot) = bucket.shiny_slot {
                if slot < bucket.cards.len() {
                    let target_idx = base_idx + slot;
                    if !shiny_indices.contains(&target_idx) {
                        shiny_indices.push(target_idx);
                        shiny_indices.sort_unstable();
                    }
                }
            }

            let mut relics: Vec<String> = serde_json::from_str(&relics_json).unwrap_or_default();
            if !draft.relic_choices.is_empty() {
                let Some(relic_idx) = payload.relic_index else {
                    return Ok(Err(TowerError::InvalidDraftChoice));
                };
                let Some(relic) = draft.relic_choices.get(relic_idx) else {
                    return Ok(Err(TowerError::InvalidDraftChoice));
                };
                relics.push(relic.id.clone());
            }

            let new_deck_json = serde_json::to_string(&deck).unwrap_or_else(|_| "[]".to_string());
            let new_relics_json =
                serde_json::to_string(&relics).unwrap_or_else(|_| "[]".to_string());
            let new_shiny_json =
                serde_json::to_string(&shiny_indices).unwrap_or_else(|_| "[]".to_string());
            let next_endless = if status == "awaiting_endless_choice" { 1 } else { 0 };

            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = 'active', floor = ?1,
                     endless_mode = CASE WHEN endless_mode > ?2 THEN endless_mode ELSE ?2 END,
                     deck_json = ?3, relics_json = ?4, shiny_indices_json = ?5,
                     pending_draft_json = NULL, updated_at = ?6
                 WHERE id = ?7 AND account_id = ?8
                   AND status IN ('awaiting_draft', 'awaiting_endless_choice')
                   AND floor = ?9;",
                db_params![
                    floor + 1,
                    next_endless,
                    new_deck_json,
                    new_relics_json,
                    new_shiny_json,
                    now,
                    payload.run_id,
                    account_id,
                    floor
                ],
            )?;
            if updated != 1 {
                return Ok(Err(TowerError::InvalidRunState(
                    "This draft has already been submitted.".to_string(),
                )));
            }

            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let mut summary =
                tx.query_row(&select_sql, db_params![payload.run_id], row_to_run_summary)?;
            attach_starter_passives(&tx, account_id, &mut summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok(Json(summary)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/reroll` (authenticated): spends 1 run reroll to regenerate the pending
/// card buckets & relics with fresh Shiny Luck tier rolls.
pub async fn reroll_tower_draft_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<TowerRunActionRequest>,
) -> Result<Json<TowerRunSummary>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<TowerRunSummary, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let row: Option<(String, String, i64, String, Option<String>, i64, String, i64, i64)> = tx
                .query_row(
                    "SELECT status, hero_class, floor, relics_json, pending_draft_json,
                            seed, starters_json, luck_score, rerolls_remaining
                     FROM tower_runs
                     WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                        ))
                    },
                )
                .optional()?;
            let Some((
                status,
                hero_slug,
                floor,
                relics_json,
                pending_json,
                seed,
                starters_json,
                luck_score,
                rerolls_remaining,
            )) = row
            else {
                return Ok(Err(TowerError::RunNotFound));
            };
            if status != "awaiting_draft" {
                return Ok(Err(TowerError::InvalidRunState(
                    "You can only reroll while a Battle Tower draft is open.".to_string(),
                )));
            }
            if rerolls_remaining <= 0 {
                return Ok(Err(TowerError::InvalidRunState(
                    "No draft rerolls remaining for this run.".to_string(),
                )));
            }
            let Some(prev_draft) = pending_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<PendingTowerDraft>(s).ok())
            else {
                return Ok(Err(TowerError::InvalidRunState(
                    "Missing draft choices.".to_string(),
                )));
            };

            let hero_class = parse_hero_class(&hero_slug).unwrap_or(HeroClass::Fire);
            let relics: Vec<String> = serde_json::from_str(&relics_json).unwrap_or_default();
            let starters: Vec<String> = serde_json::from_str(&starters_json).unwrap_or_default();
            let next_reroll_count = prev_draft.reroll_count + 1;
            let new_draft = generate_tower_draft_with_meta(
                seed as u64,
                hero_class,
                prev_draft.cleared_floor,
                &relics,
                luck_score,
                &starters,
                next_reroll_count,
                false,
            );
            let new_draft_json =
                serde_json::to_string(&new_draft).unwrap_or_else(|_| "{}".to_string());

            let updated = tx.execute(
                "UPDATE tower_runs
                 SET pending_draft_json = ?1,
                     rerolls_remaining = rerolls_remaining - 1,
                     updated_at = ?2
                 WHERE id = ?3 AND account_id = ?4
                   AND status = 'awaiting_draft'
                   AND floor = ?5
                   AND rerolls_remaining >= 1;",
                db_params![new_draft_json, now, payload.run_id, account_id, floor],
            )?;
            if updated != 1 {
                return Ok(Err(TowerError::InvalidRunState(
                    "Could not reroll draft right now.".to_string(),
                )));
            }

            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let mut summary =
                tx.query_row(&select_sql, db_params![payload.run_id], row_to_run_summary)?;
            attach_starter_passives(&tx, account_id, &mut summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok(Json(summary)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/mastery/upgrade` (authenticated): spends Species Candy for permanent
/// starter point reduction (`reduce_cost`), Tower passive unlock (`unlock_passive`), or
/// Golden (Shiny) awakening (`awaken_shiny`).
pub async fn upgrade_card_mastery_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<UpgradeMasteryRequest>,
) -> Result<Json<UpgradeMasteryResponse>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let card_id = payload.card_id.trim().to_string();
    let action = payload.action.trim().to_ascii_lowercase();
    let card_entry = CardDatabase::standard_core()
        .get(&card_id)
        .filter(|e| e.def.collectible && e.def.kind == CardKind::Minion)
        .ok_or_else(|| {
            TowerError::MasteryUpgradeError(
                "Only collectible Pokémon minion cards support mastery upgrades.".to_string(),
            )
        })?
        .clone();
    let rarity = card_entry.def.rarity;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<UpgradeMasteryResponse, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;

            let (normal_count, golden_count): (i64, i64) = tx
                .query_row(
                    "SELECT normal_count, golden_count FROM collection
                     WHERE account_id = ?1 AND card_id = ?2;",
                    db_params![account_id, card_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .unwrap_or((0, 0));
            if normal_count + golden_count <= 0 {
                return Ok(Err(TowerError::MasteryUpgradeError(
                    "Collect this Pokémon first before upgrading its mastery.".to_string(),
                )));
            }

            let (candy, cost_reductions, passive_unlocked, tower_ribbon, tower_clears): (
                i64,
                i64,
                bool,
                bool,
                i64,
            ) = tx
                .query_row(
                    "SELECT candy, cost_reductions, passive_unlocked, tower_ribbon, tower_clears
                     FROM card_mastery
                     WHERE account_id = ?1 AND card_id = ?2;",
                    db_params![account_id, card_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get::<i64>(2)? != 0,
                            r.get::<i64>(3)? != 0,
                            r.get(4)?,
                        ))
                    },
                )
                .optional()?
                .unwrap_or((0, 0, false, false, 0));

            let new_candy;
            let mut new_reductions = cost_reductions;
            let mut new_passive = passive_unlocked;
            let mut new_golden_count = golden_count;

            match action.as_str() {
                "reduce_cost" => {
                    let Some(cost) = cost_reduction_candy_cost(rarity, cost_reductions) else {
                        return Ok(Err(TowerError::MasteryUpgradeError(
                            "Starter point cost is already at minimum.".to_string(),
                        )));
                    };
                    if candy < cost {
                        return Ok(Err(TowerError::MasteryUpgradeError(format!(
                            "Need {cost} Candy to reduce starter point cost (have {candy})."
                        ))));
                    }
                    new_candy = candy - cost;
                    new_reductions = cost_reductions + 1;
                    let updated = tx.execute(
                        "UPDATE card_mastery
                         SET candy = ?1, cost_reductions = ?2, updated_at = ?3
                         WHERE account_id = ?4 AND card_id = ?5 AND candy >= ?6;",
                        db_params![new_candy, new_reductions, now, account_id, card_id, cost],
                    )?;
                    if updated != 1 {
                        return Ok(Err(TowerError::MasteryUpgradeError(
                            "Insufficient Species Candy for this upgrade.".to_string(),
                        )));
                    }
                }
                "unlock_passive" => {
                    if passive_unlocked {
                        return Ok(Err(TowerError::MasteryUpgradeError(
                            "Tower passive is already unlocked for this Pokémon.".to_string(),
                        )));
                    }
                    let cost = passive_unlock_candy_cost(rarity);
                    if candy < cost {
                        return Ok(Err(TowerError::MasteryUpgradeError(format!(
                            "Need {cost} Candy to unlock Tower passive (have {candy})."
                        ))));
                    }
                    new_candy = candy - cost;
                    new_passive = true;
                    let updated = tx.execute(
                        "UPDATE card_mastery
                         SET candy = ?1, passive_unlocked = 1, updated_at = ?2
                         WHERE account_id = ?3 AND card_id = ?4 AND candy >= ?5;",
                        db_params![new_candy, now, account_id, card_id, cost],
                    )?;
                    if updated != 1 {
                        return Ok(Err(TowerError::MasteryUpgradeError(
                            "Insufficient Species Candy for this upgrade.".to_string(),
                        )));
                    }
                }
                "awaken_shiny" => {
                    if golden_count > 0 {
                        return Ok(Err(TowerError::MasteryUpgradeError(
                            "You already own the Golden (Shiny) form of this Pokémon.".to_string(),
                        )));
                    }
                    if normal_count <= 0 {
                        return Ok(Err(TowerError::MasteryUpgradeError(
                            "Collect a regular copy before awakening Shiny form.".to_string(),
                        )));
                    }
                    let cost = shiny_awaken_candy_cost(rarity);
                    if candy < cost {
                        return Ok(Err(TowerError::MasteryUpgradeError(format!(
                            "Need {cost} Candy to awaken Shiny form (have {candy})."
                        ))));
                    }
                    new_candy = candy - cost;
                    new_golden_count = golden_count + 1;
                    let updated = tx.execute(
                        "UPDATE card_mastery
                         SET candy = ?1, updated_at = ?2
                         WHERE account_id = ?3 AND card_id = ?4 AND candy >= ?5;",
                        db_params![new_candy, now, account_id, card_id, cost],
                    )?;
                    if updated != 1 {
                        return Ok(Err(TowerError::MasteryUpgradeError(
                            "Insufficient Species Candy for Shiny Awakening.".to_string(),
                        )));
                    }
                    tx.execute(
                        "UPDATE collection
                         SET golden_count = golden_count + 1, updated_at = ?1
                         WHERE account_id = ?2 AND card_id = ?3;",
                        db_params![now, account_id, card_id],
                    )?;
                }
                _ => {
                    return Ok(Err(TowerError::MasteryUpgradeError(
                        "Unknown mastery upgrade action.".to_string(),
                    )));
                }
            }

            let entry = build_mastery_entry(
                &card_entry,
                true,
                normal_count,
                new_golden_count > 0,
                new_candy,
                new_reductions,
                new_passive,
                tower_ribbon,
                tower_clears,
            );
            tx.commit()?;
            Ok(Ok(UpgradeMasteryResponse { entry }))
        })
        .await;

    match res {
        Ok(Ok(resp)) => Ok(Json(resp)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/continue-endless` (authenticated): switches a Floor-7-cleared run into
/// Endless Mode so the player can draft and climb Floors 8, 9, 10... infinitely.
pub async fn continue_tower_endless_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<TowerRunActionRequest>,
) -> Result<Json<TowerRunSummary>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<TowerRunSummary, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let status: Option<String> = tx
                .query_row(
                    "SELECT status FROM tower_runs WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(status) = status else {
                return Ok(Err(TowerError::RunNotFound));
            };
            if status != "awaiting_endless_choice" {
                return Ok(Err(TowerError::InvalidRunState(
                    "Clear Floor 7 first to enter Endless Mode.".to_string(),
                )));
            }
            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = 'awaiting_draft', endless_mode = 1, updated_at = ?1
                 WHERE id = ?2 AND account_id = ?3 AND status = 'awaiting_endless_choice';",
                db_params![now, payload.run_id, account_id],
            )?;
            if updated != 1 {
                return Ok(Err(TowerError::InvalidRunState(
                    "Run is no longer awaiting endless mode choice.".to_string(),
                )));
            }
            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let mut summary =
                tx.query_row(&select_sql, db_params![payload.run_id], row_to_run_summary)?;
            attach_starter_passives(&tx, account_id, &mut summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok(Json(summary)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/abandon` (authenticated): claims victory (after Floor 7) or abandons
/// an active run and settles Gold + Dust for all floors cleared so far.
pub async fn abandon_tower_run_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<TowerRunActionRequest>,
) -> Result<Json<FinishTowerRunResponse>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<FinishTowerRunResponse, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let row: Option<(String, i64)> = tx
                .query_row(
                    "SELECT status, highest_floor_cleared
                     FROM tower_runs WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((status, highest_cleared)) = row else {
                return Ok(Err(TowerError::RunNotFound));
            };
            if status == "completed" || status == "abandoned" {
                return Ok(Err(TowerError::InvalidRunState(
                    "This Battle Tower run is already finished.".to_string(),
                )));
            }

            let final_status = if highest_cleared >= TOWER_STANDARD_FLOORS {
                "completed"
            } else {
                "abandoned"
            };
            let (bonus_gold, bonus_dust) = tower_run_payout(highest_cleared);

            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = ?1, pending_draft_json = NULL,
                     reward_gold = ?2, reward_dust = ?3, updated_at = ?4, finished_at = ?4
                 WHERE id = ?5 AND account_id = ?6
                   AND status IN ('active', 'awaiting_draft', 'awaiting_endless_choice');",
                db_params![
                    final_status,
                    bonus_gold,
                    bonus_dust,
                    now,
                    payload.run_id,
                    account_id
                ],
            )?;
            if updated != 1 {
                return Ok(Err(TowerError::InvalidRunState(
                    "This Battle Tower run is already finished.".to_string(),
                )));
            }
            tx.execute(
                "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                db_params![bonus_gold, bonus_dust, account_id],
            )?;
            let (gold_balance, dust_balance): (i64, i64) = tx.query_row(
                "SELECT gold, dust FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let mut run = tx.query_row(&select_sql, db_params![payload.run_id], row_to_run_summary)?;
            attach_starter_passives(&tx, account_id, &mut run)?;
            tx.commit()?;
            Ok(Ok(FinishTowerRunResponse {
                run,
                bonus_gold,
                bonus_dust,
                gold_balance,
                dust_balance,
            }))
        })
        .await;

    match res {
        Ok(Ok(resp)) => {
            state
                .lobby
                .abandon_active_match_for_tower_run(account_id, payload.run_id);
            Ok(Json(resp))
        }
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}
