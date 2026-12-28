//! Pokestone-native intelligent 30-card deck builder.
//!
//! Architecture:
//! 1. **Static Card Profiler**: Extracts intrinsic power, role flags, synergy dependencies,
//!    and evolution graph edges directly from `CardDatabase`, `CardEffect`, `CardTrigger`,
//!    `Synergy`, `CardAura`, and `evolves_from` (zero hardcoded card-ID whitelists).
//! 2. **Archetype Blueprints**: Defines mana-curve distributions, minion/spell/role quotas,
//!    and soft caps for `Aggro`, `Midrange`, and `Control`, plus `Auto` resolution that
//!    evaluates all 3 builds against class affinity, owned collection, and locked cards.
//! 3. **Iterative Marginal-Gain Construction**: Preserves any user-specified `locked_cards`
//!    and fills remaining slots by maximizing dynamic marginal score (curve fit + role balance
//!    + evolution/spell/tribal/combo/trigger synergy + 2-of consistency).
//! 4. **Global 1-Swap Hill-Climbing Optimizer**: Refines non-locked slots directly against
//!    the unified full-deck objective function to eliminate early-pick orphans and reach
//!    a globally coherent 30-card build, allocating Golden finishes when preferred.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{
    validate_deck, CardDatabase, CardEffect, CardEntry, DeckEntry, DeckError, OwnedCollection,
    SecretTrigger, DECK_SIZE,
};
use crate::mechanics::{evolves_from, CardAura, TriggerEvent};
use crate::types::{CardFinish, CardKind, HeroClass, Keyword, PokemonType, Rarity};

/// High-level playstyle target for automatic deck construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckArchetype {
    /// Automatically evaluates Aggro, Midrange, and Control and picks the strongest fit.
    #[default]
    Auto,
    /// Fast, low-curve pressure favoring Charge, Rush, direct damage, and wide buffs.
    Aggro,
    /// Smooth curve emphasizing stat efficiency, evolution chains, tempo removal, and draw.
    Midrange,
    /// Value & survival shell favoring AoE clears, hard removal, Taunt/Heal/Armor, and Legendaries.
    Control,
}

impl DeckArchetype {
    pub const CONCRETE: [DeckArchetype; 3] = [
        DeckArchetype::Aggro,
        DeckArchetype::Midrange,
        DeckArchetype::Control,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Aggro => "aggro",
            Self::Midrange => "midrange",
            Self::Control => "control",
        }
    }

    pub fn from_str_opt(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Some(Self::Auto),
            "aggro" => Some(Self::Aggro),
            "midrange" | "mid" => Some(Self::Midrange),
            "control" | "ctrl" => Some(Self::Control),
            _ => None,
        }
    }
}

/// Configuration for [`auto_build_deck`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoBuildOptions {
    #[serde(default)]
    pub archetype: DeckArchetype,
    /// Partial deck entries to preserve verbatim while filling the remaining slots.
    #[serde(default)]
    pub locked_cards: Vec<DeckEntry>,
    /// When true (default), allocates owned Golden copies before Normal copies.
    #[serde(default = "default_prefer_golden")]
    pub prefer_golden: bool,
    /// Optional variation seed. `None` produces the strictly deterministic optimal deck.
    #[serde(default)]
    pub seed: Option<u64>,
}

const fn default_prefer_golden() -> bool {
    true
}

impl Default for AutoBuildOptions {
    fn default() -> Self {
        Self {
            archetype: DeckArchetype::Auto,
            locked_cards: Vec::new(),
            prefer_golden: true,
            seed: None,
        }
    }
}

/// An evolution link present in a constructed deck (`base_card_id -> evolved_card_id`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EvolutionPair {
    pub base_card_id: String,
    pub evolved_card_id: String,
}

/// High-level strategic trait detected in a constructed deck (i18n-friendly enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SynergyTag {
    Evolution,
    SpellSynergy,
    TypeSynergy,
    Combo,
    CardDraw,
    BoardClear,
    Sustain,
    AggroPressure,
    WeaponSynergy,
}

impl SynergyTag {
    /// Canonical English i18n key matching frontend localization tables.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Evolution => "Evolution",
            Self::SpellSynergy => "Spell Synergy",
            Self::TypeSynergy => "Type Synergy",
            Self::Combo => "Combo",
            Self::CardDraw => "Card Draw",
            Self::BoardClear => "Board Clear",
            Self::Sustain => "Sustain",
            Self::AggroPressure => "Aggro Pressure",
            Self::WeaponSynergy => "Weapon Synergy",
        }
    }
}

/// Quantitative & strategic breakdown of an auto-built (or analyzed) 30-card deck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoDeckSummary {
    pub requested_archetype: DeckArchetype,
    /// Always one of `Aggro`, `Midrange`, or `Control`.
    pub resolved_archetype: DeckArchetype,
    /// Normalized cohesion & quality score in `0..=100`.
    pub score: u32,
    /// Average mana cost rounded to 1 decimal place.
    pub average_cost: f32,
    pub minion_count: usize,
    pub spell_count: usize,
    pub weapon_count: usize,
    pub secret_count: usize,
    pub class_card_count: usize,
    pub neutral_card_count: usize,
    pub evolution_pairs: Vec<EvolutionPair>,
    pub synergy_tags: Vec<SynergyTag>,
}

/// Output of [`auto_build_deck`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoDeckResult {
    pub cards: Vec<DeckEntry>,
    pub summary: AutoDeckSummary,
}

/// Errors returned by [`auto_build_deck`].
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum AutoBuildError {
    #[error("insufficient owned cards: {owned_usable} usable of {required} required")]
    InsufficientCollection {
        owned_usable: usize,
        required: usize,
    },
    #[error("invalid locked deck cards: {0}")]
    InvalidLockedCards(#[from] DeckError),
    #[error("locked cards exceed deck size ({actual} > {max})")]
    TooManyLockedCards { actual: usize, max: usize },
}

// ---------------------------------------------------------------------------
// Internal profiling & blueprint types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
struct CardRoles {
    proactive_early: bool,
    removal: bool,
    aoe: bool,
    draw_or_discover: bool,
    sustain_or_taunt: bool,
    aggro_reach: bool,
    reactive_only: bool,
    niche_tech: bool,
    damage_spell: bool,
    token_generator: bool,
    self_board_ping: bool,
    grants_armor: bool,
    needs_armor: bool,
    upgrades_weapon: bool,
    evolves_friendly: bool,
}

#[derive(Debug, Clone)]
struct CardProfile {
    entry: &'static CardEntry,
    bucket: usize, // 0: 0-1, 1: 2, 2: 3, 3: 4, 4: 5, 5: 6, 6: 7+
    usable_owned: usize,
    locked_normal: usize,
    locked_golden: usize,
    owned_normal: usize,
    owned_golden: usize,
    base_power: f64,
    aggro_bias: f64,
    midrange_bias: f64,
    control_bias: f64,
    roles: CardRoles,
    is_class_card: bool,
    needs_spell_cast: bool,
    needs_evolve_trigger: bool,
    needs_friendly_dies: bool,
    needs_self_damage_ping: bool,
    tribal_type: Option<PokemonType>,
    has_combo: bool,
    /// Indices into the candidate list that this card evolves FROM (direct predecessor).
    evo_prev: Vec<usize>,
    /// Indices into the candidate list that this card evolves INTO (direct successor).
    evo_next: Vec<usize>,
    /// True if any collectible minion in the global DB evolves from this minion (for Evolution Stone).
    can_evolve_with_stone: bool,
}

impl CardProfile {
    fn locked_total(&self) -> usize {
        self.locked_normal + self.locked_golden
    }

    fn archetype_bias(&self, arch: DeckArchetype) -> f64 {
        match arch {
            DeckArchetype::Aggro => self.aggro_bias,
            DeckArchetype::Midrange => self.midrange_bias,
            DeckArchetype::Control => self.control_bias,
            DeckArchetype::Auto => self.midrange_bias,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ArchetypeSpec {
    curve_targets: [usize; 7],
    min_minions: usize,
    max_minions: usize,
    min_proactive_early: usize,
    min_removal: usize,
    min_aoe: usize,
    min_draw: usize,
    min_sustain: usize,
    min_aggro_reach: usize,
    max_reactive: usize,
    evo_weight: f64,
    class_target_min: usize,
    class_target_max: usize,
}

const fn archetype_spec(arch: DeckArchetype) -> ArchetypeSpec {
    match arch {
        DeckArchetype::Aggro => ArchetypeSpec {
            curve_targets: [6, 8, 6, 4, 3, 2, 1],
            min_minions: 18,
            max_minions: 23,
            min_proactive_early: 10,
            min_removal: 4,
            min_aoe: 0,
            min_draw: 2,
            min_sustain: 0,
            min_aggro_reach: 7,
            max_reactive: 4,
            evo_weight: 0.9,
            class_target_min: 10,
            class_target_max: 22,
        },
        DeckArchetype::Midrange | DeckArchetype::Auto => ArchetypeSpec {
            curve_targets: [4, 6, 6, 5, 4, 3, 2],
            min_minions: 16,
            max_minions: 21,
            min_proactive_early: 7,
            min_removal: 5,
            min_aoe: 2,
            min_draw: 4,
            min_sustain: 3,
            min_aggro_reach: 3,
            max_reactive: 6,
            evo_weight: 1.2,
            class_target_min: 10,
            class_target_max: 22,
        },
        DeckArchetype::Control => ArchetypeSpec {
            curve_targets: [3, 5, 4, 5, 4, 4, 5],
            min_minions: 14,
            max_minions: 19,
            min_proactive_early: 5,
            min_removal: 7,
            min_aoe: 3,
            min_draw: 5,
            min_sustain: 7,
            min_aggro_reach: 0,
            max_reactive: 9,
            evo_weight: 0.95,
            class_target_min: 10,
            class_target_max: 22,
        },
    }
}

/// Gentle class prior used ONLY to break close races when `DeckArchetype::Auto` compares
/// the built Aggro, Midrange, and Control candidates.
const fn class_archetype_affinity(hero_class: HeroClass, arch: DeckArchetype) -> f64 {
    match (hero_class, arch) {
        (HeroClass::Fire, DeckArchetype::Aggro) => 3.5,
        (HeroClass::Fire, DeckArchetype::Midrange) => 2.0,
        (HeroClass::Fire, DeckArchetype::Control) => 0.0,

        (HeroClass::DarkPoison, DeckArchetype::Aggro) => 2.5,
        (HeroClass::DarkPoison, DeckArchetype::Midrange) => 3.2,
        (HeroClass::DarkPoison, DeckArchetype::Control) => 0.5,

        (HeroClass::Electric, DeckArchetype::Aggro) => 2.2,
        (HeroClass::Electric, DeckArchetype::Midrange) => 3.5,
        (HeroClass::Electric, DeckArchetype::Control) => 0.5,

        (HeroClass::Water, DeckArchetype::Aggro) => 0.5,
        (HeroClass::Water, DeckArchetype::Midrange) => 3.5,
        (HeroClass::Water, DeckArchetype::Control) => 2.2,

        (HeroClass::Grass, DeckArchetype::Aggro) => 0.0,
        (HeroClass::Grass, DeckArchetype::Midrange) => 3.2,
        (HeroClass::Grass, DeckArchetype::Control) => 2.6,

        (HeroClass::Esper, DeckArchetype::Aggro) => 0.5,
        (HeroClass::Esper, DeckArchetype::Midrange) => 2.2,
        (HeroClass::Esper, DeckArchetype::Control) => 3.6,

        (HeroClass::SteelRock, DeckArchetype::Aggro) => 0.0,
        (HeroClass::SteelRock, DeckArchetype::Midrange) => 1.8,
        (HeroClass::SteelRock, DeckArchetype::Control) => 3.8,

        (HeroClass::Fairy, DeckArchetype::Aggro) => 0.0,
        (HeroClass::Fairy, DeckArchetype::Midrange) => 1.8,
        (HeroClass::Fairy, DeckArchetype::Control) => 3.8,

        (HeroClass::Ghost, DeckArchetype::Aggro) => 1.0,
        (HeroClass::Ghost, DeckArchetype::Midrange) => 2.6,
        (HeroClass::Ghost, DeckArchetype::Control) => 3.2,

        (_, DeckArchetype::Auto) => 0.0,
    }
}

const fn cost_bucket(cost: u8) -> usize {
    match cost {
        0 | 1 => 0,
        2 => 1,
        3 => 2,
        4 => 3,
        5 => 4,
        6 => 5,
        _ => 6,
    }
}

/// Deterministic tiny variation jitter in `[-0.55, +0.55]` keyed by `(seed, card_id)`.
fn seed_jitter(seed: Option<u64>, card_id: &str) -> f64 {
    let Some(seed) = seed else {
        return 0.0;
    };
    let mut h: u64 = seed ^ 0x9E37_79B9_7F4A_7C15;
    for b in card_id.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    }
    h ^= h >> 31;
    let unit = ((h & 0xFFFF) as f64 / 65535.0) * 2.0 - 1.0;
    unit * 0.55
}

// ---------------------------------------------------------------------------
// Stage 1: Static Card Feature & Intrinsic Power Profiler
// ---------------------------------------------------------------------------

fn inspect_effect_roles(effect: &CardEffect, is_spell: bool, roles: &mut CardRoles) {
    match effect {
        CardEffect::Vanilla => {}
        CardEffect::DealDamage { amount, freeze } => {
            if *amount >= 2 {
                roles.removal = true;
                roles.aggro_reach = true;
            }
            if is_spell {
                roles.damage_spell = true;
            }
            if *freeze {
                roles.sustain_or_taunt = true;
            }
        }
        CardEffect::DealDamageToMinion {
            amount,
            draw_if_killed,
            ..
        } => {
            if *amount >= 1 {
                roles.removal = true;
            }
            if is_spell {
                roles.damage_spell = true;
            }
            if *draw_if_killed {
                roles.draw_or_discover = true;
            }
        }
        CardEffect::DamageByArmor => {
            roles.removal = true;
            roles.needs_armor = true;
            if is_spell {
                roles.damage_spell = true;
            }
        }
        CardEffect::DealDamageToEnemyHero { amount } => {
            if *amount >= 2 {
                roles.aggro_reach = true;
            }
            if is_spell {
                roles.damage_spell = true;
            }
        }
        CardEffect::DealDamageAoe {
            amount,
            include_hero,
            freeze,
        } => {
            if *amount >= 1 {
                roles.aoe = true;
                roles.removal = true;
            }
            if *include_hero && *amount >= 2 {
                roles.aggro_reach = true;
            }
            if *freeze {
                roles.sustain_or_taunt = true;
            }
            if is_spell {
                roles.damage_spell = true;
            }
        }
        CardEffect::DealDamageAllMinions { amount } => {
            if *amount >= 1 {
                roles.aoe = true;
                roles.removal = true;
                roles.self_board_ping = true;
            }
            if is_spell {
                roles.damage_spell = true;
            }
        }
        CardEffect::RestoreHealth { .. }
        | CardEffect::RestoreHeroHealth { .. }
        | CardEffect::RestoreAllFriendly { .. } => {
            roles.sustain_or_taunt = true;
        }
        CardEffect::GainArmor { .. } => {
            roles.sustain_or_taunt = true;
            roles.grants_armor = true;
        }
        CardEffect::DrawCards { count, .. } => {
            if *count > 0 {
                roles.draw_or_discover = true;
            }
        }
        CardEffect::DiscoverCard { .. } => {
            roles.draw_or_discover = true;
        }
        CardEffect::SummonToken { count, .. } => {
            if *count > 0 {
                roles.token_generator = true;
            }
        }
        CardEffect::BuffMinion { .. } => {}
        CardEffect::BuffAllFriendly { attack, .. } => {
            if *attack > 0 {
                roles.aggro_reach = true;
            }
        }
        CardEffect::SilenceTarget => {
            roles.removal = true;
        }
        CardEffect::FreezeEnemies { all_enemies } => {
            roles.sustain_or_taunt = true;
            if *all_enemies {
                roles.aoe = true;
            }
        }
        CardEffect::InflictStatus { scope, .. } => {
            roles.sustain_or_taunt = true;
            if matches!(scope, crate::cards::StatusTargetScope::AllEnemyMinions) {
                roles.aoe = true;
            }
        }
        CardEffect::DestroyTargetMinion
        | CardEffect::DestroyDamagedMinion
        | CardEffect::DestroyMinionWithMinAttack { .. }
        | CardEffect::BounceToHand => {
            roles.removal = true;
        }
        CardEffect::DestroyAllMinions => {
            roles.aoe = true;
            roles.removal = true;
        }
        CardEffect::ReduceAttack { .. } => {
            roles.sustain_or_taunt = true;
        }
        CardEffect::EquipWeapon { .. } => {
            roles.aggro_reach = true;
            roles.removal = true;
        }
        CardEffect::UpgradeWeapon { .. } => {
            roles.upgrades_weapon = true;
            roles.aggro_reach = true;
        }
        CardEffect::EvolveMinion { .. } => {
            roles.evolves_friendly = true;
            roles.draw_or_discover = true;
        }
        CardEffect::CounterSpell => {
            roles.sustain_or_taunt = true;
        }
        CardEffect::ExplosiveTrap { .. } => {
            roles.aoe = true;
            roles.aggro_reach = true;
        }
        CardEffect::RedirectAttack => {
            roles.sustain_or_taunt = true;
        }
        CardEffect::GainTempMana { .. } | CardEffect::RampMana { .. } => {}
        CardEffect::Combo { base, bonus } => {
            inspect_effect_roles(base, is_spell, roles);
            inspect_effect_roles(bonus, is_spell, roles);
        }
        CardEffect::ChooseOne { option_a, option_b } => {
            inspect_effect_roles(option_a, is_spell, roles);
            inspect_effect_roles(option_b, is_spell, roles);
        }
        CardEffect::Secret {
            trigger,
            on_trigger,
        } => {
            if matches!(
                trigger,
                SecretTrigger::OnIncomingSuperEffective | SecretTrigger::OnSuperEffectiveDamageTaken
            ) {
                roles.niche_tech = true;
            }
            inspect_effect_roles(on_trigger, false, roles);
        }
        CardEffect::Compound(steps) => {
            for step in steps {
                inspect_effect_roles(step, is_spell, roles);
            }
        }
        CardEffect::ChangeMinionType { .. }
        | CardEffect::GrantAllFriendlyTypeGuard
        | CardEffect::ActivateInverseRoom { .. } => {
            roles.niche_tech = true;
        }
        CardEffect::DrainOpponentTypeEnergy { .. }
        | CardEffect::GainTypeEnergy { .. }
        | CardEffect::CatchEnemyMinion { .. } => {}
    }
}

fn is_reactive_spell_effect(effect: &CardEffect) -> bool {
    match effect {
        CardEffect::DestroyTargetMinion
        | CardEffect::DestroyDamagedMinion
        | CardEffect::DestroyMinionWithMinAttack { .. }
        | CardEffect::DestroyAllMinions
        | CardEffect::DamageByArmor
        | CardEffect::BounceToHand
        | CardEffect::ReduceAttack { .. }
        | CardEffect::EvolveMinion { .. }
        | CardEffect::SilenceTarget
        | CardEffect::RestoreHealth { .. }
        | CardEffect::RestoreHeroHealth { .. }
        | CardEffect::RestoreAllFriendly { .. }
        | CardEffect::BuffMinion { .. }
        | CardEffect::BuffAllFriendly { .. }
        | CardEffect::ChangeMinionType { .. }
        | CardEffect::GrantAllFriendlyTypeGuard
        | CardEffect::ActivateInverseRoom { .. }
        | CardEffect::DealDamageToMinion { .. }
        | CardEffect::FreezeEnemies { .. }
        | CardEffect::InflictStatus { .. } => true,
        CardEffect::Compound(steps) => steps.iter().any(is_reactive_spell_effect),
        CardEffect::Combo { base, .. } => is_reactive_spell_effect(base),
        CardEffect::ChooseOne { option_a, option_b } => {
            is_reactive_spell_effect(option_a) && is_reactive_spell_effect(option_b)
        }
        _ => false,
    }
}

/// Evaluates raw mana-independent impact of an executable `CardEffect`.
fn score_effect_value(effect: &CardEffect, is_deathrattle: bool) -> f64 {
    let mult = if is_deathrattle { 0.8 } else { 1.0 };
    let raw = match effect {
        CardEffect::Vanilla => 0.0,
        CardEffect::DealDamage { amount, freeze } => {
            f64::from(*amount) * 0.95 + if *freeze { 0.8 } else { 0.0 }
        }
        CardEffect::DealDamageToMinion {
            amount,
            undamaged_only,
            draw_if_killed,
        } => {
            let cond_discount = if *undamaged_only { 0.85 } else { 1.0 };
            f64::from(*amount) * 0.82 * cond_discount + if *draw_if_killed { 1.2 } else { 0.0 }
        }
        CardEffect::DamageByArmor => 2.2, // boosted further via Armor synergy
        CardEffect::DealDamageToEnemyHero { amount } => f64::from(*amount) * 0.68,
        CardEffect::DealDamageAoe {
            amount,
            include_hero,
            freeze,
        } => {
            f64::from(*amount) * 1.95
                + if *include_hero {
                    f64::from(*amount) * 0.35
                } else {
                    0.0
                }
                + if *freeze { 1.6 } else { 0.0 }
        }
        CardEffect::DealDamageAllMinions { amount } => f64::from(*amount) * 1.6,
        CardEffect::RestoreHealth { amount } => f64::from(*amount) * 0.42,
        CardEffect::RestoreHeroHealth { amount } => f64::from(*amount) * 0.45,
        CardEffect::RestoreAllFriendly { amount } => f64::from(*amount) * 0.72,
        CardEffect::GainArmor { amount } => f64::from(*amount) * 0.48,
        CardEffect::DrawCards { count, self_damage } => {
            (*count as f64) * 2.15 - f64::from(*self_damage) * 0.3
        }
        CardEffect::DiscoverCard { .. } => 2.25,
        CardEffect::SummonToken { count, .. } => (*count as f64) * 1.45,
        CardEffect::BuffMinion {
            attack,
            health,
            grant_keyword,
        } => {
            f64::from(*attack) * 0.85
                + f64::from(*health) * 0.65
                + if grant_keyword.is_some() { 1.4 } else { 0.0 }
        }
        CardEffect::BuffAllFriendly { attack, health } => {
            (f64::from(*attack) * 1.25 + f64::from(*health) * 1.0) * 1.45
        }
        CardEffect::SilenceTarget => 1.4,
        CardEffect::FreezeEnemies { all_enemies } => {
            if *all_enemies {
                2.4
            } else {
                1.1
            }
        }
        CardEffect::InflictStatus { status, scope } => {
            let base = match status {
                crate::types::StatusKind::Burn => 1.8,
                crate::types::StatusKind::Toxic => 1.9,
                crate::types::StatusKind::Paralyze => 1.6,
                crate::types::StatusKind::Sleep => 1.8,
                crate::types::StatusKind::Freeze => 1.1,
                crate::types::StatusKind::Confuse => 1.5,
            };
            match scope {
                crate::cards::StatusTargetScope::AllEnemyMinions => base * 1.9,
                crate::cards::StatusTargetScope::TargetEnemyMinion => base,
                crate::cards::StatusTargetScope::RandomEnemyMinion => base * 0.85,
            }
        }
        CardEffect::DestroyTargetMinion => 4.8,
        CardEffect::DestroyDamagedMinion => 3.3,
        CardEffect::DestroyMinionWithMinAttack { .. } => 3.5,
        CardEffect::DestroyAllMinions => 6.4,
        CardEffect::BounceToHand => 2.6,
        CardEffect::ReduceAttack { amount } => f64::from(*amount) * 0.65,
        CardEffect::EquipWeapon { attack, durability } => {
            f64::from(*attack) * (f64::from(*durability) * 0.72).min(2.6)
        }
        CardEffect::UpgradeWeapon {
            attack,
            durability,
            fallback_attack,
            fallback_durability,
        } => {
            f64::from(*attack + *fallback_attack) * 0.75
                + f64::from(*durability + *fallback_durability) * 0.4
        }
        CardEffect::EvolveMinion { .. } => 3.4,
        CardEffect::CounterSpell => 3.0,
        CardEffect::ExplosiveTrap { damage } => f64::from(*damage) * 1.75,
        CardEffect::RedirectAttack => 2.2,
        CardEffect::GainTempMana { amount } => f64::from(*amount) * 1.35,
        CardEffect::RampMana { amount } => f64::from(*amount) * 2.5,
        CardEffect::Combo { base, bonus } => {
            score_effect_value(base, false) + score_effect_value(bonus, false) * 0.72
        }
        CardEffect::ChooseOne { option_a, option_b } => {
            let a = score_effect_value(option_a, false);
            let b = score_effect_value(option_b, false);
            a.max(b) + 0.35 * a.min(b) + 0.45
        }
        CardEffect::Secret {
            trigger,
            on_trigger,
        } => {
            let reliability = match trigger {
                SecretTrigger::OnEnemyAttack | SecretTrigger::OnEnemyPlayMinion => 0.88,
                SecretTrigger::OnEnemyCastSpell | SecretTrigger::OnHeroDamaged => 0.82,
                SecretTrigger::OnIncomingSuperEffective
                | SecretTrigger::OnSuperEffectiveDamageTaken => 0.48,
            };
            score_effect_value(on_trigger, false) * reliability
        }
        CardEffect::Compound(steps) => steps
            .iter()
            .map(|s| score_effect_value(s, false))
            .sum::<f64>(),
        CardEffect::ChangeMinionType { .. } => 0.7,
        CardEffect::GrantAllFriendlyTypeGuard => 0.8,
        CardEffect::ActivateInverseRoom { .. } => 0.9,
        CardEffect::DrainOpponentTypeEnergy { amount } => f64::from(*amount) * 0.95,
        CardEffect::GainTypeEnergy { amount } => f64::from(*amount) * 0.9,
        CardEffect::CatchEnemyMinion { .. } => 0.0,
    };
    raw * mult
}

fn build_card_profile(
    entry: &'static CardEntry,
    hero_class: HeroClass,
    owned: &OwnedCollection,
    locked_normal: usize,
    locked_golden: usize,
    evolvable_dex_ids: &HashSet<u16>,
) -> CardProfile {
    let def = &entry.def;
    let cost = f64::from(def.cost);
    let max_copies = def.rarity.max_copies_in_deck();
    let owned_normal = owned.count(&def.id, CardFinish::Normal);
    let owned_golden = owned.count(&def.id, CardFinish::Golden);
    let usable_owned = (owned_normal + owned_golden).min(max_copies);
    let is_class_card = def.class == Some(hero_class);

    let mut roles = CardRoles::default();
    let is_spell = def.kind == CardKind::Spell;
    inspect_effect_roles(&entry.effect, is_spell, &mut roles);

    if let Some(ref syn) = entry.synergy {
        inspect_effect_roles(&syn.effect, false, &mut roles);
    }
    if let Some(ref trig) = entry.trigger {
        if let crate::mechanics::TriggerEffect::Card(ref eff) = trig.effect {
            inspect_effect_roles(eff, false, &mut roles);
        }
    }

    let has_kw = |kw: Keyword| def.keywords.contains(&kw);
    if has_kw(Keyword::Taunt) || has_kw(Keyword::Lifesteal) {
        roles.sustain_or_taunt = true;
    }
    if has_kw(Keyword::Charge) || def.kind == CardKind::Weapon {
        roles.aggro_reach = true;
    }
    if has_kw(Keyword::Rush) && (has_kw(Keyword::Poisonous) || def.attack.unwrap_or(0) >= 4) {
        roles.removal = true;
    }
    if def.kind == CardKind::Weapon {
        roles.removal = true;
    }
    if def.kind == CardKind::Secret {
        roles.reactive_only = true;
    } else if def.kind == CardKind::Spell && is_reactive_spell_effect(&entry.effect) {
        roles.reactive_only = true;
    }
    if def.cost <= 2 && !roles.reactive_only && !roles.niche_tech {
        if def.kind == CardKind::Minion {
            // 0-attack passive walls are not proactive early pressure
            if def.attack.unwrap_or(0) >= 1 {
                roles.proactive_early = true;
            }
        } else if matches!(
            entry.effect,
            CardEffect::SummonToken { .. }
                | CardEffect::RampMana { .. }
                | CardEffect::DrawCards { .. }
        ) {
            roles.proactive_early = true;
        }
    }

    // --- Intrinsic power calculation ---
    let is_deathrattle = has_kw(Keyword::Deathrattle) && !has_kw(Keyword::Battlecry);
    let effect_val = score_effect_value(&entry.effect, is_deathrattle);

    let mut base_power = match def.kind {
        CardKind::Minion => {
            let atk = f64::from(def.attack.unwrap_or(0));
            let hp = f64::from(def.health.unwrap_or(1));
            let expected_stats = 2.0 * cost + 1.5;
            let actual_stats = atk * 1.15 + hp;
            let stat_delta = ((actual_stats - expected_stats) * 0.55).clamp(-3.0, 3.6);
            let mut s = 5.2 + stat_delta;

            if atk <= 0.0 {
                s -= 2.4;
            }

            // Keyword value
            if has_kw(Keyword::Rush) {
                s += 1.45;
            }
            if has_kw(Keyword::Charge) {
                s += 1.65;
            }
            if has_kw(Keyword::DivineShield) {
                s += 1.6;
            }
            if has_kw(Keyword::Windfury) {
                s += 1.2 + 0.22 * atk.min(6.0);
            }
            if has_kw(Keyword::Lifesteal) {
                s += 1.15;
            }
            if has_kw(Keyword::Poisonous) {
                s += 1.25;
                if has_kw(Keyword::Rush) || has_kw(Keyword::Taunt) {
                    s += 0.9;
                }
            }
            if has_kw(Keyword::Taunt) {
                s += 0.85 + 0.18 * (hp - 3.0).clamp(0.0, 5.0);
            }
            if has_kw(Keyword::Stealth) {
                s += 0.75;
            }
            if def.spell_damage > 0 {
                s += 0.35 * f64::from(def.spell_damage);
            }

            // Ongoing trigger standalone credit (conditional triggers score mostly dynamically)
            if let Some(ref trig) = entry.trigger {
                if trig.on == TriggerEvent::EndOfYourTurn {
                    s += match &trig.effect {
                        crate::mechanics::TriggerEffect::BuffSelf { attack, health } => {
                            f64::from(*attack + *health) * 0.9
                        }
                        crate::mechanics::TriggerEffect::DamageRandomEnemy { amount } => {
                            f64::from(*amount) * 1.05
                        }
                        crate::mechanics::TriggerEffect::Card(eff) => {
                            score_effect_value(eff, false) * 1.05
                        }
                    };
                }
            }

            // Passive board aura
            if entry.aura == Some(CardAura::NegateFriendlyWeakness) {
                s += 1.2;
            }

            // Battlecry/Deathrattle effect value
            s += effect_val * 0.65;

            // High-cost minions need immediate impact (Rush/Charge/Taunt/Battlecry/EndOfTurn)
            if def.cost >= 6
                && !has_kw(Keyword::Taunt)
                && !has_kw(Keyword::Rush)
                && !has_kw(Keyword::Charge)
                && !has_kw(Keyword::DivineShield)
                && effect_val < 1.5
                && entry
                    .trigger
                    .as_ref()
                    .is_none_or(|t| t.on != TriggerEvent::EndOfYourTurn)
            {
                s -= 1.2;
            }
            s
        }
        CardKind::Weapon => {
            let atk = f64::from(def.attack.unwrap_or(1));
            let dur = f64::from(def.health.unwrap_or(1));
            let mut s = 5.4 + (atk * (dur * 0.78).min(2.7) - cost * 0.78);
            if has_kw(Keyword::Lifesteal) {
                s += 1.4;
            }
            if has_kw(Keyword::Windfury) {
                s += 1.6;
            }
            s
        }
        CardKind::Spell => {
            let mut s = 5.5 + (effect_val - cost * 0.62) * 0.95;
            if roles.niche_tech {
                s -= 2.1;
            }
            s
        }
        CardKind::Secret => {
            let mut s = 4.9 + (effect_val - cost * 0.62) * 0.85;
            if roles.niche_tech {
                s -= 2.1;
            }
            s
        }
    };

    // Overload cost penalty
    if def.overload > 0 {
        base_power -= 0.55 * f64::from(def.overload);
    }

    // Class identity & rarity quality lift (balanced so strong Epics/Legendaries shine without breaking curve)
    if is_class_card {
        base_power += 1.2;
    }
    base_power += match def.rarity {
        Rarity::Common => 0.0,
        Rarity::Rare => 0.45,
        Rarity::Epic => 1.05,
        Rarity::Legendary => 1.85,
    };

    // --- Archetype biases ---
    let mut aggro_bias = 0.0;
    let mut midrange_bias = 0.0;
    let mut control_bias = 0.0;

    if roles.aggro_reach {
        aggro_bias += 1.8;
        midrange_bias += 0.4;
        control_bias -= 0.4;
    }
    if has_kw(Keyword::Charge) {
        aggro_bias += 1.4;
        midrange_bias += 0.3;
    }
    if has_kw(Keyword::Rush) {
        aggro_bias += 0.4;
        midrange_bias += 1.1;
        control_bias += 0.5;
    }
    if roles.proactive_early {
        aggro_bias += 1.2;
        midrange_bias += 0.6;
    }
    if roles.aoe {
        aggro_bias -= 1.2;
        midrange_bias += 0.6;
        control_bias += 2.2;
    }
    if roles.sustain_or_taunt {
        aggro_bias -= 1.1;
        midrange_bias += 0.5;
        control_bias += 1.8;
    }
    if roles.removal && !roles.aggro_reach {
        aggro_bias -= 0.5;
        midrange_bias += 0.7;
        control_bias += 1.5;
    }
    if roles.draw_or_discover {
        aggro_bias += 0.2;
        midrange_bias += 0.9;
        control_bias += 1.4;
    }
    if matches!(entry.effect, CardEffect::RampMana { .. }) {
        aggro_bias -= 1.5;
        midrange_bias += 1.0;
        control_bias += 1.6;
    }
    if def.cost >= 7 {
        aggro_bias -= 2.2;
        control_bias += 1.0;
    } else if def.cost <= 2 && def.kind == CardKind::Minion && def.attack.unwrap_or(0) >= 2 {
        aggro_bias += 0.8;
    }

    // --- Synergy dependencies ---
    let needs_spell_cast = entry
        .trigger
        .as_ref()
        .is_some_and(|t| t.on == TriggerEvent::YouCastSpell);
    let needs_evolve_trigger = entry
        .trigger
        .as_ref()
        .is_some_and(|t| t.on == TriggerEvent::YouEvolve);
    let needs_friendly_dies = entry
        .trigger
        .as_ref()
        .is_some_and(|t| t.on == TriggerEvent::FriendlyDies);
    let needs_self_damage_ping = entry
        .trigger
        .as_ref()
        .is_some_and(|t| t.on == TriggerEvent::ThisTakesDamage);
    let tribal_type = entry
        .synergy
        .as_ref()
        .map(|s| s.pokemon_type)
        .or_else(|| match entry.trigger.as_ref().map(|t| t.on) {
            Some(TriggerEvent::YouPlay(ty)) => Some(ty),
            _ => None,
        });

    let can_evolve_with_stone =
        def.kind == CardKind::Minion && evolvable_dex_ids.contains(&def.dex_id);

    CardProfile {
        entry,
        bucket: cost_bucket(def.cost),
        usable_owned,
        locked_normal,
        locked_golden,
        owned_normal,
        owned_golden,
        base_power,
        aggro_bias,
        midrange_bias,
        control_bias,
        roles,
        is_class_card,
        needs_spell_cast,
        needs_evolve_trigger,
        needs_friendly_dies,
        needs_self_damage_ping,
        tribal_type,
        has_combo: has_kw(Keyword::Combo),
        evo_prev: Vec::new(),
        evo_next: Vec::new(),
        can_evolve_with_stone,
    }
}

struct BuildContext {
    hero_class: HeroClass,
    profiles: Vec<CardProfile>,
    seed: Option<u64>,
}

impl BuildContext {
    fn new(
        hero_class: HeroClass,
        owned: &OwnedCollection,
        locked_cards: &[DeckEntry],
        seed: Option<u64>,
    ) -> Result<Self, AutoBuildError> {
        if locked_cards.len() > DECK_SIZE {
            return Err(AutoBuildError::TooManyLockedCards {
                actual: locked_cards.len(),
                max: DECK_SIZE,
            });
        }

        let db = CardDatabase::standard_core();

        // Validate locked_cards strictly against rules & live ownership.
        let mut locked_combined: HashMap<&str, usize> = HashMap::new();
        let mut locked_finish: HashMap<(&str, CardFinish), usize> = HashMap::new();
        for entry in locked_cards {
            let card = db.get(&entry.card_id).ok_or_else(|| {
                AutoBuildError::InvalidLockedCards(DeckError::UnknownCard {
                    card_id: entry.card_id.clone(),
                })
            })?;
            if !card.def.collectible {
                return Err(AutoBuildError::InvalidLockedCards(
                    DeckError::NonCollectibleCard {
                        card_id: entry.card_id.clone(),
                    },
                ));
            }
            if let Some(card_class) = card.def.class {
                if card_class != hero_class {
                    return Err(AutoBuildError::InvalidLockedCards(
                        DeckError::CrossClassCard {
                            card_id: entry.card_id.clone(),
                            card_class,
                            deck_class: hero_class,
                        },
                    ));
                }
            }
            *locked_combined.entry(card.def.id.as_str()).or_insert(0) += 1;
            *locked_finish
                .entry((card.def.id.as_str(), entry.finish))
                .or_insert(0) += 1;
        }
        for entry in locked_cards {
            let card = db.get(&entry.card_id).expect("checked above");
            let actual = locked_combined[card.def.id.as_str()];
            let max_allowed = card.def.rarity.max_copies_in_deck();
            if actual > max_allowed {
                return Err(AutoBuildError::InvalidLockedCards(
                    DeckError::CopyLimitExceeded {
                        card_id: entry.card_id.clone(),
                        max_allowed,
                        actual,
                    },
                ));
            }
        }
        for entry in locked_cards {
            let cid = entry.card_id.as_str();
            if owned.total_owned(cid) == 0 {
                return Err(AutoBuildError::InvalidLockedCards(DeckError::UnownedCard {
                    card_id: entry.card_id.clone(),
                }));
            }
            let needed = locked_finish[&(cid, entry.finish)];
            let have = owned.count(cid, entry.finish);
            if needed > have {
                return Err(AutoBuildError::InvalidLockedCards(
                    DeckError::UnownedCardFinish {
                        card_id: entry.card_id.clone(),
                        finish: entry.finish,
                        needed,
                        owned: have,
                    },
                ));
            }
        }

        // Precompute set of dex_ids that have a valid collectible next stage in the DB (for Evolution Stone).
        let evolvable_dex_ids: HashSet<u16> = db
            .collectible_cards()
            .filter(|c| c.def.kind == CardKind::Minion)
            .filter_map(|c| evolves_from(c.def.dex_id))
            .collect();

        // Build candidate profiles for all owned eligible cards (class + Neutral).
        let mut profiles = Vec::new();
        let mut total_usable = 0usize;
        for entry in db.collectible_cards() {
            if entry.def.class.is_some() && entry.def.class != Some(hero_class) {
                continue;
            }
            let ln = locked_finish
                .get(&(entry.def.id.as_str(), CardFinish::Normal))
                .copied()
                .unwrap_or(0);
            let lg = locked_finish
                .get(&(entry.def.id.as_str(), CardFinish::Golden))
                .copied()
                .unwrap_or(0);
            let profile =
                build_card_profile(entry, hero_class, owned, ln, lg, &evolvable_dex_ids);
            if profile.usable_owned > 0 {
                total_usable += profile.usable_owned;
                profiles.push(profile);
            }
        }

        if total_usable < DECK_SIZE {
            return Err(AutoBuildError::InsufficientCollection {
                owned_usable: total_usable,
                required: DECK_SIZE,
            });
        }

        // Wire evolution graph edges among owned eligible minions.
        let mut dex_to_indices: HashMap<u16, Vec<usize>> = HashMap::new();
        for (idx, p) in profiles.iter().enumerate() {
            if p.entry.def.kind == CardKind::Minion {
                dex_to_indices
                    .entry(p.entry.def.dex_id)
                    .or_default()
                    .push(idx);
            }
        }
        let n = profiles.len();
        for idx in 0..n {
            if profiles[idx].entry.def.kind != CardKind::Minion {
                continue;
            }
            if let Some(prev_dex) = evolves_from(profiles[idx].entry.def.dex_id) {
                if let Some(prev_indices) = dex_to_indices.get(&prev_dex) {
                    for &p_idx in prev_indices {
                        if p_idx != idx {
                            profiles[idx].evo_prev.push(p_idx);
                            profiles[p_idx].evo_next.push(idx);
                        }
                    }
                }
            }
        }

        Ok(Self {
            hero_class,
            profiles,
            seed,
        })
    }
}

// ---------------------------------------------------------------------------
// Unified Full-Deck Objective Function
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct DeckEvalStats {
    total_cost: usize,
    minions: usize,
    spells: usize,
    weapons: usize,
    secrets: usize,
    class_cards: usize,
    neutral_cards: usize,
    evolution_pairs_count: usize,
    spell_synergy_active: bool,
    type_synergy_active: bool,
    combo_active: bool,
    draw_count: usize,
    aoe_count: usize,
    sustain_count: usize,
    aggro_reach_count: usize,
    weapon_synergy_active: bool,
    /// Unbiased full-deck quality (card base power + curve + roles + synergies, excluding archetype bias sum)
    /// used for fair apples-to-apples comparison across Aggro / Midrange / Control in `Auto` mode
    /// and for the normalized 0..=100 deck score.
    coherence_score: f64,
}

fn evaluate_deck_counts(
    ctx: &BuildContext,
    arch: DeckArchetype,
    counts: &[usize],
) -> (f64, DeckEvalStats) {
    let spec = archetype_spec(arch);
    let mut stats = DeckEvalStats::default();

    let mut buckets = [0usize; 7];
    let mut proactive_early = 0usize;
    let mut removal = 0usize;
    let mut reactive_only = 0usize;
    let mut damage_spells = 0usize;
    let mut cheap_cards = 0usize;
    let mut token_gens = 0usize;
    let mut self_board_pings = 0usize;
    let mut armor_sources = usize::from(ctx.hero_class == HeroClass::SteelRock) * 2;
    let mut evolvable_minions = 0usize;
    let mut minion_types = [0usize; 18];
    let mut offensive_types = [false; 18];

    let mut score = 0.0;
    let mut bias_sum = 0.0;

    // Pass 1: Aggregate composition & base quality
    for (idx, &c) in counts.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let p = &ctx.profiles[idx];
        let def = &p.entry.def;
        let cf = c as f64;

        stats.total_cost += usize::from(def.cost) * c;
        buckets[p.bucket] += c;

        match def.kind {
            CardKind::Minion => {
                stats.minions += c;
                minion_types[def.pokemon_type.index()] += c;
                offensive_types[def.pokemon_type.index()] = true;
            }
            CardKind::Spell => {
                stats.spells += c;
                if p.roles.damage_spell {
                    damage_spells += c;
                    offensive_types[def.pokemon_type.index()] = true;
                }
            }
            CardKind::Weapon => {
                stats.weapons += c;
                offensive_types[def.pokemon_type.index()] = true;
            }
            CardKind::Secret => stats.secrets += c,
        }

        if p.is_class_card {
            stats.class_cards += c;
        } else {
            stats.neutral_cards += c;
        }
        if def.cost <= 2 {
            cheap_cards += c;
        }
        if p.roles.proactive_early {
            proactive_early += c;
        }
        if p.roles.removal {
            removal += c;
        }
        if p.roles.aoe {
            stats.aoe_count += c;
        }
        if p.roles.draw_or_discover {
            stats.draw_count += c;
        }
        if p.roles.sustain_or_taunt {
            stats.sustain_count += c;
        }
        if p.roles.aggro_reach {
            stats.aggro_reach_count += c;
        }
        if p.roles.reactive_only {
            reactive_only += c;
        }
        if p.roles.token_generator {
            token_gens += c;
        }
        if p.roles.self_board_ping {
            self_board_pings += c;
        }
        if p.roles.grants_armor {
            armor_sources += c;
        }
        if p.can_evolve_with_stone {
            evolvable_minions += c;
        }

        // Card intrinsic power + archetype bias + optional deterministic variation jitter
        let bias = p.archetype_bias(arch);
        let per_card = p.base_power + seed_jitter(ctx.seed, &def.id);
        score += (per_card + bias) * cf;
        bias_sum += bias * cf;

        // 2-of consistency bonus vs expensive/tech clumping penalty
        if c == 2 {
            if p.roles.niche_tech {
                score -= 1.8;
            } else if def.cost <= 5 {
                score += 1.35;
            } else if def.cost == 6 {
                score += 0.45;
            } else {
                score -= 1.05;
            }
        }
    }

    // Pass 2: Mana curve adherence
    for (b, (&actual, &target)) in buckets.iter().zip(spec.curve_targets.iter()).enumerate() {
        let diff = actual as i32 - target as i32;
        if diff == 0 {
            score += 0.6;
            continue;
        }
        let abs = diff.unsigned_abs() as f64;
        if b <= 2 && diff < 0 {
            // Starving early curve is very costly
            score -= 2.7 * abs + 0.45 * abs * abs;
        } else if b == 6 && diff > 0 {
            // Flooding 7+ cost cards bricks opening hands
            score -= 3.3 * abs + 0.85 * abs * abs;
        } else if b == 0 && diff > 2 {
            // Flooding 0-1 cost cards runs out of gas
            score -= 2.2 * abs + 0.45 * abs * abs;
        } else {
            score -= 1.55 * abs + 0.30 * abs * abs;
        }
    }

    // Pass 3: Composition & role balance
    if stats.minions < spec.min_minions {
        let short = (spec.min_minions - stats.minions) as f64;
        score -= 2.8 * short + 0.35 * short * short;
    } else if stats.minions > spec.max_minions {
        let over = (stats.minions - spec.max_minions) as f64;
        score -= 3.2 * over + 0.55 * over * over;
    }

    if proactive_early < spec.min_proactive_early {
        score -= 2.7 * (spec.min_proactive_early - proactive_early) as f64;
    }
    if removal < spec.min_removal {
        score -= 1.9 * (spec.min_removal - removal) as f64;
    }
    if stats.aoe_count < spec.min_aoe {
        score -= 2.1 * (spec.min_aoe - stats.aoe_count) as f64;
    }
    if stats.draw_count < spec.min_draw {
        score -= 1.85 * (spec.min_draw - stats.draw_count) as f64;
    }
    if stats.sustain_count < spec.min_sustain {
        score -= 1.65 * (spec.min_sustain - stats.sustain_count) as f64;
    }
    if stats.aggro_reach_count < spec.min_aggro_reach {
        score -= 1.6 * (spec.min_aggro_reach - stats.aggro_reach_count) as f64;
    }

    // Soft caps against clumping
    let has_weapon_upgrade = ctx
        .profiles
        .iter()
        .enumerate()
        .any(|(i, p)| counts[i] > 0 && p.roles.upgrades_weapon);
    let weapon_cap = if has_weapon_upgrade { 3 } else { 2 };
    if stats.weapons > weapon_cap {
        score -= 4.5 * (stats.weapons - weapon_cap) as f64;
    }
    if stats.secrets > 4 {
        score -= 3.0 * (stats.secrets - 4) as f64;
    }
    if reactive_only > spec.max_reactive {
        score -= 2.3 * (reactive_only - spec.max_reactive) as f64;
    }

    // Healthy Class/Neutral blend (prevents both 0-neutral full-collection lock & 0-class neutral soup)
    if stats.class_cards < spec.class_target_min {
        score -= 0.85 * (spec.class_target_min - stats.class_cards) as f64;
    } else if stats.class_cards > spec.class_target_max {
        score -= 0.95 * (stats.class_cards - spec.class_target_max) as f64;
    }

    // Pass 4: Pokestone-native Synergies
    // 4a. Evolution pairs & 3-stage chains
    let mut evo_pair_instances = 0usize;
    let mut three_stage_chains = 0usize;
    for (idx, &c_base) in counts.iter().enumerate() {
        if c_base == 0 {
            continue;
        }
        let p = &ctx.profiles[idx];
        for &next_idx in &p.evo_next {
            let c_next = counts[next_idx];
            if c_next > 0 {
                let matched = c_base.min(c_next);
                evo_pair_instances += matched;
                // Check 3rd stage continuation (base -> next -> final)
                for &final_idx in &ctx.profiles[next_idx].evo_next {
                    if counts[final_idx] > 0 {
                        three_stage_chains += 1;
                    }
                }
            }
        }
    }
    stats.evolution_pairs_count = evo_pair_instances;
    score += (evo_pair_instances as f64) * 2.35 * spec.evo_weight;
    score += (three_stage_chains as f64) * 1.5 * spec.evo_weight;

    // 4b. Card-specific trigger / tribal / spell / combo / armor / weapon synergies
    let mut spell_synergy_hits = 0usize;
    let mut type_synergy_hits = 0usize;
    let mut combo_cards = 0usize;

    for (idx, &c) in counts.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let p = &ctx.profiles[idx];
        let cf = c as f64;

        // Spell cast trigger & Spell Damage
        if p.needs_spell_cast {
            if stats.spells >= 6 {
                score += 0.42 * ((stats.spells - 4).min(8) as f64) * cf;
                spell_synergy_hits += c;
            } else if stats.spells < 4 {
                score -= 2.1 * cf;
            }
        }
        if p.entry.def.spell_damage > 0 {
            let sd = f64::from(p.entry.def.spell_damage);
            if damage_spells >= 4 {
                score += 0.45 * (damage_spells.min(9) as f64) * sd * cf;
                spell_synergy_hits += c;
            } else if damage_spells <= 1 {
                score -= 1.3 * cf;
            }
        }

        // Evolution trigger (`Caterpie`, `Togepi`, `Chansey`)
        if p.needs_evolve_trigger {
            if evo_pair_instances == 0 {
                score -= 3.1 * cf;
            } else {
                score += 1.25 * (evo_pair_instances.min(4) as f64) * cf;
            }
        }

        // Evolution Stone (`neutral_84`)
        if p.roles.evolves_friendly {
            if evolvable_minions >= 6 {
                score += 1.6 * cf;
            } else if evolvable_minions < 3 {
                score -= 1.8 * cf;
            }
        }

        // Tribal / Type ally synergy (`YouPlay(T)` or `with_ally(T)`)
        if let Some(ty) = p.tribal_type {
            let other_allies = minion_types[ty.index()].saturating_sub(c);
            if other_allies >= 4 {
                score += 0.55 * ((other_allies - 2).min(8) as f64) * cf;
                type_synergy_hits += c;
            } else if other_allies <= 1 {
                score -= 1.9 * cf;
            }
        }

        // Combo synergy
        if p.has_combo {
            combo_cards += c;
            if cheap_cards >= 8 {
                score += 0.25 * ((cheap_cards - 6).min(8) as f64) * cf;
            } else if cheap_cards < 5 {
                score -= 1.6 * cf;
            }
        }

        // Armor payoff (`Heavy Slam`)
        if p.roles.needs_armor {
            if armor_sources >= 4 {
                score += 0.45 * (armor_sources.min(8) as f64) * cf;
            } else if armor_sources <= 1 {
                score -= 2.2 * cf;
            }
        }

        // Weapon upgrade (`Iron Head`)
        if p.roles.upgrades_weapon && stats.weapons >= 1 {
            score += 1.1 * cf;
            stats.weapon_synergy_active = true;
        }

        // FriendlyDies (`Duskull`, `Banette`, `Marowak`)
        if p.needs_friendly_dies {
            let fodder = token_gens * 2 + buckets[0];
            if fodder >= 5 {
                score += 0.35 * ((fodder - 3).min(6) as f64) * cf;
            }
        }

        // ThisTakesDamage (`Onix`, `Golem`, `Machop`, `Primeape`)
        if p.needs_self_damage_ping && self_board_pings >= 1 {
            score += 0.9 * (self_board_pings.min(2) as f64) * cf;
        }
    }

    stats.spell_synergy_active = spell_synergy_hits >= 2 && stats.spells >= 6;
    stats.type_synergy_active = type_synergy_hits >= 2;
    stats.combo_active = combo_cards >= 4 && cheap_cards >= 8;

    // 4c. Offensive PokemonType coverage (helps Type Burst matchups)
    let distinct_offensive_types = offensive_types.iter().filter(|&&t| t).count();
    score += 0.4 * (distinct_offensive_types.min(7) as f64);

    stats.coherence_score = score - bias_sum;
    (score, stats)
}

// ---------------------------------------------------------------------------
// Stage 3 & 4: Iterative Marginal-Gain Builder + 1-Swap Hill-Climbing Optimizer
// ---------------------------------------------------------------------------

fn build_concrete_archetype(ctx: &BuildContext, arch: DeckArchetype) -> (Vec<usize>, f64, DeckEvalStats) {
    let n = ctx.profiles.len();
    let spec = archetype_spec(arch);

    let mut counts = vec![0usize; n];
    let mut current_total = 0usize;
    for (idx, p) in ctx.profiles.iter().enumerate() {
        let locked = p.locked_total();
        counts[idx] = locked;
        current_total += locked;
    }

    // Track current running tallies for fast marginal-gain greedy construction.
    let mut buckets = [0usize; 7];
    let mut minions = 0usize;
    let mut spells = 0usize;
    let mut damage_spells = 0usize;
    let mut weapons = 0usize;
    let mut secrets = 0usize;
    let mut class_cards = 0usize;
    let mut proactive_early = 0usize;
    let mut removal = 0usize;
    let mut aoe = 0usize;
    let mut draw = 0usize;
    let mut sustain = 0usize;
    let mut aggro_reach = 0usize;
    let mut reactive_only = 0usize;
    let mut cheap_cards = 0usize;
    let mut minion_types = [0usize; 18];

    for (idx, &c) in counts.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let p = &ctx.profiles[idx];
        buckets[p.bucket] += c;
        match p.entry.def.kind {
            CardKind::Minion => {
                minions += c;
                minion_types[p.entry.def.pokemon_type.index()] += c;
            }
            CardKind::Spell => {
                spells += c;
                if p.roles.damage_spell {
                    damage_spells += c;
                }
            }
            CardKind::Weapon => weapons += c,
            CardKind::Secret => secrets += c,
        }
        if p.is_class_card {
            class_cards += c;
        }
        if p.entry.def.cost <= 2 {
            cheap_cards += c;
        }
        if p.roles.proactive_early {
            proactive_early += c;
        }
        if p.roles.removal {
            removal += c;
        }
        if p.roles.aoe {
            aoe += c;
        }
        if p.roles.draw_or_discover {
            draw += c;
        }
        if p.roles.sustain_or_taunt {
            sustain += c;
        }
        if p.roles.aggro_reach {
            aggro_reach += c;
        }
        if p.roles.reactive_only {
            reactive_only += c;
        }
    }

    // Stage 3: Iterative marginal-gain greedy selection for remaining slots
    while current_total < DECK_SIZE {
        let slots_left = (DECK_SIZE - current_total) as f64;
        let urgency = (1.0 + (30.0 - slots_left) / 24.0).min(2.2);

        let mut best_idx: Option<usize> = None;
        let mut best_score = f64::NEG_INFINITY;

        for idx in 0..n {
            let p = &ctx.profiles[idx];
            if counts[idx] >= p.usable_owned {
                continue;
            }
            let def = &p.entry.def;

            let mut s = p.base_power + p.archetype_bias(arch) + seed_jitter(ctx.seed, &def.id);

            // Curve marginal delta
            let target_b = spec.curve_targets[p.bucket];
            let cur_b = buckets[p.bucket];
            if cur_b < target_b {
                let deficit = (target_b - cur_b) as f64;
                let early_boost = if p.bucket <= 2 { 1.35 } else { 1.0 };
                s += (1.7 + 0.45 * deficit) * early_boost * urgency;
            } else {
                let excess = (cur_b - target_b + 1) as f64;
                let steep = if p.bucket == 6 { 3.6 } else { 2.0 };
                s -= steep * excess;
            }

            // Minion / non-minion ratio balance
            if def.kind == CardKind::Minion {
                if minions < spec.min_minions {
                    s += 1.4 * urgency;
                } else if minions >= spec.max_minions {
                    s -= 2.4;
                }
            } else if minions + (DECK_SIZE - current_total - 1) < spec.min_minions {
                // Must preserve remaining slots for minions
                s -= 6.0;
            }

            // Role quotas & caps
            if p.roles.proactive_early && proactive_early < spec.min_proactive_early {
                s += 1.8 * urgency;
            }
            if p.roles.removal && removal < spec.min_removal {
                s += 1.5;
            }
            if p.roles.aoe && aoe < spec.min_aoe {
                s += 1.8;
            }
            if p.roles.draw_or_discover && draw < spec.min_draw {
                s += 1.5;
            }
            if p.roles.sustain_or_taunt && sustain < spec.min_sustain {
                s += 1.3;
            }
            if p.roles.aggro_reach && aggro_reach < spec.min_aggro_reach {
                s += 1.3;
            }
            if def.kind == CardKind::Weapon && weapons >= 2 {
                s -= 5.0;
            }
            if def.kind == CardKind::Secret && secrets >= 4 {
                s -= 3.5;
            }
            if p.roles.reactive_only && reactive_only >= spec.max_reactive {
                s -= 2.6;
            }
            if p.is_class_card && class_cards >= spec.class_target_max {
                s -= 1.2;
            }

            // 2-of consistency bonus vs expensive/tech duplicate penalty
            if counts[idx] == 1 {
                if p.roles.niche_tech {
                    s -= 2.0;
                } else if def.cost <= 5 {
                    s += 1.3;
                } else if def.cost == 6 {
                    s += 0.4;
                } else {
                    s -= 1.2;
                }
            }

            // Dynamic evolution synergy (both immediate completion & owned-pool lookahead)
            let mut evo_bonus: f64 = 0.0;
            for &prev_idx in &p.evo_prev {
                if counts[prev_idx] > counts[idx] {
                    evo_bonus += 2.3;
                } else if counts[prev_idx] == 0 && ctx.profiles[prev_idx].usable_owned > 0 {
                    evo_bonus += 0.65;
                }
            }
            for &next_idx in &p.evo_next {
                if counts[next_idx] > counts[idx] {
                    evo_bonus += 2.05;
                } else if counts[next_idx] == 0 && ctx.profiles[next_idx].usable_owned > 0 {
                    evo_bonus += 0.75;
                }
            }
            s += evo_bonus.min(4.0) * spec.evo_weight;

            // Dynamic spell / tribal / combo / evo-trigger synergy
            if p.needs_spell_cast {
                s += if spells >= 5 { 1.4 } else { -1.2 };
            }
            if def.spell_damage > 0 {
                s += if damage_spells >= 3 { 1.3 } else { -0.8 };
            }
            if let Some(ty) = p.tribal_type {
                let allies = minion_types[ty.index()];
                s += if allies >= 3 { 1.5 } else { -0.9 };
            }
            if p.has_combo {
                s += if cheap_cards >= 6 { 1.0 } else { -0.8 };
            }
            if p.needs_evolve_trigger {
                let has_evo_already = (0..n).any(|i| {
                    counts[i] > 0 && ctx.profiles[i].evo_next.iter().any(|&nx| counts[nx] > 0)
                });
                s += if has_evo_already { 1.4 } else { -2.4 };
            }

            // Deterministic tie-breaker: score desc, rarity desc, cost asc, id asc
            let is_better = match best_idx {
                None => true,
                Some(prev_best) => {
                    if (s - best_score).abs() > 1e-9 {
                        s > best_score
                    } else {
                        let a = &ctx.profiles[idx].entry.def;
                        let b = &ctx.profiles[prev_best].entry.def;
                        (rarity_rank(a.rarity), b.cost, b.id.as_str())
                            > (rarity_rank(b.rarity), a.cost, a.id.as_str())
                    }
                }
            };
            if is_better {
                best_score = s;
                best_idx = Some(idx);
            }
        }

        let chosen = best_idx.expect("total_usable >= DECK_SIZE guarantees at least one candidate");
        counts[chosen] += 1;
        current_total += 1;

        let p = &ctx.profiles[chosen];
        buckets[p.bucket] += 1;
        match p.entry.def.kind {
            CardKind::Minion => {
                minions += 1;
                minion_types[p.entry.def.pokemon_type.index()] += 1;
            }
            CardKind::Spell => {
                spells += 1;
                if p.roles.damage_spell {
                    damage_spells += 1;
                }
            }
            CardKind::Weapon => weapons += 1,
            CardKind::Secret => secrets += 1,
        }
        if p.is_class_card {
            class_cards += 1;
        }
        if p.entry.def.cost <= 2 {
            cheap_cards += 1;
        }
        if p.roles.proactive_early {
            proactive_early += 1;
        }
        if p.roles.removal {
            removal += 1;
        }
        if p.roles.aoe {
            aoe += 1;
        }
        if p.roles.draw_or_discover {
            draw += 1;
        }
        if p.roles.sustain_or_taunt {
            sustain += 1;
        }
        if p.roles.aggro_reach {
            aggro_reach += 1;
        }
        if p.roles.reactive_only {
            reactive_only += 1;
        }
    }

    // Stage 4: Global 1-Swap Hill-Climbing Optimization (never removes locked cards)
    let (mut best_total, mut best_stats) = evaluate_deck_counts(ctx, arch, &counts);
    const MAX_OPT_SWAPS: usize = 24;
    for _ in 0..MAX_OPT_SWAPS {
        let mut best_swap: Option<(usize, usize, f64)> = None;

        for out_idx in 0..n {
            if counts[out_idx] <= ctx.profiles[out_idx].locked_total() {
                continue;
            }
            counts[out_idx] -= 1;
            for in_idx in 0..n {
                if in_idx == out_idx || counts[in_idx] >= ctx.profiles[in_idx].usable_owned {
                    continue;
                }
                counts[in_idx] += 1;
                let (cand_score, _) = evaluate_deck_counts(ctx, arch, &counts);
                counts[in_idx] -= 1;

                if cand_score > best_total + 1e-6 {
                    let take = match best_swap {
                        None => true,
                        Some((_, _, prev_s)) => cand_score > prev_s + 1e-9,
                    };
                    if take {
                        best_swap = Some((out_idx, in_idx, cand_score));
                    }
                }
            }
            counts[out_idx] += 1;
        }

        if let Some((out_idx, in_idx, _)) = best_swap {
            counts[out_idx] -= 1;
            counts[in_idx] += 1;
            let (new_total, new_stats) = evaluate_deck_counts(ctx, arch, &counts);
            best_total = new_total;
            best_stats = new_stats;
        } else {
            break;
        }
    }

    (counts, best_total, best_stats)
}

const fn rarity_rank(rarity: Rarity) -> u8 {
    match rarity {
        Rarity::Common => 0,
        Rarity::Rare => 1,
        Rarity::Epic => 2,
        Rarity::Legendary => 3,
    }
}

fn materialize_entries(
    ctx: &BuildContext,
    counts: &[usize],
    prefer_golden: bool,
) -> Vec<DeckEntry> {
    let mut entries = Vec::with_capacity(DECK_SIZE);
    for (idx, &total_take) in counts.iter().enumerate() {
        if total_take == 0 {
            continue;
        }
        let p = &ctx.profiles[idx];
        let id = &p.entry.def.id;

        // Always keep locked finishes verbatim.
        for _ in 0..p.locked_golden {
            entries.push(DeckEntry::golden(id.clone()));
        }
        for _ in 0..p.locked_normal {
            entries.push(DeckEntry::normal(id.clone()));
        }

        let extra = total_take.saturating_sub(p.locked_total());
        if extra == 0 {
            continue;
        }

        let rem_golden = p.owned_golden.saturating_sub(p.locked_golden);
        let rem_normal = p.owned_normal.saturating_sub(p.locked_normal);

        if prefer_golden {
            let g_take = extra.min(rem_golden);
            let n_take = (extra - g_take).min(rem_normal);
            for _ in 0..g_take {
                entries.push(DeckEntry::golden(id.clone()));
            }
            for _ in 0..n_take {
                entries.push(DeckEntry::normal(id.clone()));
            }
        } else {
            let n_take = extra.min(rem_normal);
            let g_take = (extra - n_take).min(rem_golden);
            for _ in 0..n_take {
                entries.push(DeckEntry::normal(id.clone()));
            }
            for _ in 0..g_take {
                entries.push(DeckEntry::golden(id.clone()));
            }
        }
    }

    // Sort cleanly by (cost asc, name asc, Golden before Normal)
    let db = CardDatabase::standard_core();
    entries.sort_by(|a, b| {
        let da = db.get(&a.card_id).map(|e| &e.def);
        let db_def = db.get(&b.card_id).map(|e| &e.def);
        let cost_a = da.map_or(0, |d| d.cost);
        let cost_b = db_def.map_or(0, |d| d.cost);
        let name_a = da.map_or(a.card_id.as_str(), |d| d.name.as_str());
        let name_b = db_def.map_or(b.card_id.as_str(), |d| d.name.as_str());
        let fin_a = if a.finish == CardFinish::Golden { 0 } else { 1 };
        let fin_b = if b.finish == CardFinish::Golden { 0 } else { 1 };
        (cost_a, name_a, fin_a, a.card_id.as_str()).cmp(&(
            cost_b,
            name_b,
            fin_b,
            b.card_id.as_str(),
        ))
    });

    entries
}

fn build_summary(
    ctx: &BuildContext,
    requested: DeckArchetype,
    resolved: DeckArchetype,
    counts: &[usize],
    stats: &DeckEvalStats,
) -> AutoDeckSummary {
    let mut evolution_pairs = Vec::new();
    for (idx, &c_base) in counts.iter().enumerate() {
        if c_base == 0 {
            continue;
        }
        let base_id = &ctx.profiles[idx].entry.def.id;
        for &next_idx in &ctx.profiles[idx].evo_next {
            if counts[next_idx] > 0 {
                evolution_pairs.push(EvolutionPair {
                    base_card_id: base_id.clone(),
                    evolved_card_id: ctx.profiles[next_idx].entry.def.id.clone(),
                });
            }
        }
    }
    evolution_pairs.sort_by(|a, b| {
        (&a.base_card_id, &a.evolved_card_id).cmp(&(&b.base_card_id, &b.evolved_card_id))
    });

    let mut synergy_tags = Vec::new();
    if !evolution_pairs.is_empty() {
        synergy_tags.push(SynergyTag::Evolution);
    }
    if stats.spell_synergy_active {
        synergy_tags.push(SynergyTag::SpellSynergy);
    }
    if stats.type_synergy_active {
        synergy_tags.push(SynergyTag::TypeSynergy);
    }
    if stats.combo_active {
        synergy_tags.push(SynergyTag::Combo);
    }
    if stats.weapon_synergy_active {
        synergy_tags.push(SynergyTag::WeaponSynergy);
    }
    if stats.aoe_count >= 3 {
        synergy_tags.push(SynergyTag::BoardClear);
    }
    if stats.draw_count >= 5 {
        synergy_tags.push(SynergyTag::CardDraw);
    }
    if stats.sustain_count >= 7 {
        synergy_tags.push(SynergyTag::Sustain);
    }
    if resolved == DeckArchetype::Aggro && stats.aggro_reach_count >= 7 {
        synergy_tags.push(SynergyTag::AggroPressure);
    }
    synergy_tags.truncate(4);

    // Map unbiased coherence score (~135..290) onto an informative 0..=100 score.
    let normalized = ((stats.coherence_score - 135.0) / 1.55)
        .clamp(15.0, 100.0)
        .round() as u32;
    let avg_cost = ((stats.total_cost as f32 / DECK_SIZE as f32) * 10.0).round() / 10.0;

    AutoDeckSummary {
        requested_archetype: requested,
        resolved_archetype: resolved,
        score: normalized,
        average_cost: avg_cost,
        minion_count: stats.minions,
        spell_count: stats.spells,
        weapon_count: stats.weapons,
        secret_count: stats.secrets,
        class_card_count: stats.class_cards,
        neutral_card_count: stats.neutral_cards,
        evolution_pairs,
        synergy_tags,
    }
}

/// Builds a legal, curve-balanced, synergy-optimized 30-card deck for `hero_class`
/// strictly from `owned`, honoring `options` (archetype, locked cards, golden finish preference,
/// and optional variation seed).
pub fn auto_build_deck(
    hero_class: HeroClass,
    owned: &OwnedCollection,
    options: &AutoBuildOptions,
) -> Result<AutoDeckResult, AutoBuildError> {
    let ctx = BuildContext::new(hero_class, owned, &options.locked_cards, options.seed)?;

    let (resolved_arch, best_counts, best_stats) = match options.archetype {
        DeckArchetype::Auto => {
            let mut winner: Option<(DeckArchetype, Vec<usize>, f64, DeckEvalStats)> = None;
            for arch in DeckArchetype::CONCRETE {
                let (counts, _raw_score, stats) = build_concrete_archetype(&ctx, arch);
                let adjusted = stats.coherence_score + class_archetype_affinity(hero_class, arch);
                let replace = match &winner {
                    None => true,
                    Some((_, _, prev_adj, _)) => adjusted > *prev_adj + 1e-9,
                };
                if replace {
                    winner = Some((arch, counts, adjusted, stats));
                }
            }
            let (arch, counts, _, stats) = winner.expect("CONCRETE is non-empty");
            (arch, counts, stats)
        }
        concrete => {
            let (counts, _raw_score, stats) = build_concrete_archetype(&ctx, concrete);
            (concrete, counts, stats)
        }
    };

    let cards = materialize_entries(&ctx, &best_counts, options.prefer_golden);
    debug_assert_eq!(cards.len(), DECK_SIZE);
    debug_assert!(
        validate_deck(hero_class, &cards, owned).is_ok(),
        "auto_build_deck must always emit a 100% legal deck"
    );

    let summary = build_summary(
        &ctx,
        options.archetype,
        resolved_arch,
        &best_counts,
        &best_stats,
    );

    Ok(AutoDeckResult { cards, summary })
}
