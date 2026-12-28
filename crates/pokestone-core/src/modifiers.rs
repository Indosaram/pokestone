//! Deterministic match-level passive modifiers powering both Pokemon League boss gimmicks
//! and Battle Tower held-item relics, plus per-player match battle statistics for quests.

use serde::{Deserialize, Serialize};

use crate::types::PlayerId;

/// A single deterministic passive modifier active for a player throughout a match.
///
/// Shared between Pokemon League Gym Leader / Champion gimmicks and Battle Tower
/// Held-Item Relics so all special match rules flow through one authoritative engine path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PassiveEffect {
    /// Hero begins the match with extra Armor.
    StartingArmor { amount: u32 },
    /// Hero begins the match with extra max HP (and current HP).
    StartingMaxHp { amount: i32 },
    /// Hero begins the match with extra Type Effectiveness Burst charges.
    StartingTypeBurstCharges { extra: u8 },
    /// Player begins the match with extra base Mana Crystals (capped at `MAX_MANA`).
    StartingExtraMana { extra: u8 },
    /// Hero begins the match with a weapon equipped.
    StartingWeapon {
        card_id: String,
        attack: i32,
        durability: u32,
    },
    /// Player begins the match with a token minion already on the board.
    StartingTokenMinion { card_id: String },
    /// When Mulligan ends, adds a deterministic class/neutral Legendary to hand with reduced cost.
    StartingBonusLegendary { cost_reduction: u8 },
    /// Permanent Spell Damage `+amount` for the player.
    PassiveSpellDamage { amount: i32 },
    /// Restores `amount` Health to the owner's hero at the end of each of their turns.
    EndOfTurnHeroHeal { amount: i32 },
    /// Increases all source-attributed healing performed by this player by `+amount`.
    BonusHealAmount { amount: i32 },
    /// Whenever a friendly minion dies, deals `amount` damage to the enemy hero.
    FriendlyDeathEnemyHeroDamage { amount: i32 },
    /// All friendly minions summoned/played gain `+amount` Attack.
    FriendlyMinionAttackBonus { amount: i32 },
    /// Evolution cards cost `cost_reduction` less mana and grant extra `+bonus_attack/+bonus_health`.
    EvolveBonus {
        cost_reduction: u8,
        bonus_attack: i32,
        bonus_health: i32,
    },
    /// Once per match, when the owner's hero would drop to `<= 0` HP, survive at 1 HP and gain Armor.
    FocusSash { armor_gain: u32 },
    /// Once per match, the first friendly minion that dies is immediately re-summoned with 1 HP.
    MaxRevive,
    /// Damaging Hero Powers (Fire, Esper) deal `+amount` extra damage.
    HeroPowerBonusDamage { amount: i32 },
    /// Permanently keeps Inverse Room active for the entire match (`x2 <-> x0.5`, `x0 -> x2`).
    PermanentInverseRoom,
    /// Reduces the mana cost of the first card played each turn by `amount` (minimum 0).
    FirstCardCostReduction { amount: u8 },
    /// Golden (Shiny) minions played from hand gain extra `+attack/+health`.
    GoldenCardStatBonus { attack: i32, health: i32 },
}

/// Optional per-seat match modifiers supplied when initializing a `GameEngine`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchModifiers {
    #[serde(default)]
    pub p1: Vec<PassiveEffect>,
    #[serde(default)]
    pub p2: Vec<PassiveEffect>,
}

impl MatchModifiers {
    /// Returns the passive list for `player`.
    pub fn for_player(&self, player: PlayerId) -> &[PassiveEffect] {
        match player {
            PlayerId::P1 => &self.p1,
            PlayerId::P2 => &self.p2,
        }
    }

    /// True if neither seat has any passive modifiers.
    pub fn is_empty(&self) -> bool {
        self.p1.is_empty() && self.p2.is_empty()
    }
}

/// Per-player match action counters used for gameplay-driven quest progression.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchBattleStats {
    #[serde(default)]
    pub evolutions_performed: u32,
    #[serde(default)]
    pub type_bursts_used: u32,
    #[serde(default)]
    pub spells_cast: u32,
    #[serde(default)]
    pub minions_played: u32,
    #[serde(default)]
    pub damage_dealt_to_hero: i32,
    #[serde(default)]
    pub super_effective_hits: u32,
    #[serde(default)]
    pub type_guards_used: u32,
    #[serde(default)]
    pub secrets_triggered: u32,
    #[serde(default)]
    pub weapons_equipped: u32,
    #[serde(default)]
    pub healing_done: i32,
    #[serde(default)]
    pub armor_gained: u32,
    #[serde(default)]
    pub hero_powers_used: u32,
    #[serde(default)]
    pub minions_destroyed: u32,
}

/// Helpers for summing passive modifiers from a slice of `PassiveEffect`.
pub fn passive_spell_damage(passives: &[PassiveEffect]) -> i32 {
    passives
        .iter()
        .filter_map(|p| match p {
            PassiveEffect::PassiveSpellDamage { amount } => Some(*amount),
            _ => None,
        })
        .sum()
}

pub fn passive_end_of_turn_hero_heal(passives: &[PassiveEffect]) -> i32 {
    passives
        .iter()
        .filter_map(|p| match p {
            PassiveEffect::EndOfTurnHeroHeal { amount } => Some(*amount),
            _ => None,
        })
        .sum()
}

pub fn passive_bonus_heal(passives: &[PassiveEffect]) -> i32 {
    passives
        .iter()
        .filter_map(|p| match p {
            PassiveEffect::BonusHealAmount { amount } => Some(*amount),
            _ => None,
        })
        .sum()
}

pub fn passive_friendly_death_hero_damage(passives: &[PassiveEffect]) -> i32 {
    passives
        .iter()
        .filter_map(|p| match p {
            PassiveEffect::FriendlyDeathEnemyHeroDamage { amount } => Some(*amount),
            _ => None,
        })
        .sum()
}

pub fn passive_friendly_minion_attack_bonus(passives: &[PassiveEffect]) -> i32 {
    passives
        .iter()
        .filter_map(|p| match p {
            PassiveEffect::FriendlyMinionAttackBonus { amount } => Some(*amount),
            _ => None,
        })
        .sum()
}

pub fn passive_evolve_bonus(passives: &[PassiveEffect]) -> (u8, i32, i32) {
    passives
        .iter()
        .fold((0u8, 0i32, 0i32), |(cost, atk, hp), p| match p {
            PassiveEffect::EvolveBonus {
                cost_reduction,
                bonus_attack,
                bonus_health,
            } => (
                cost.saturating_add(*cost_reduction),
                atk.saturating_add(*bonus_attack),
                hp.saturating_add(*bonus_health),
            ),
            _ => (cost, atk, hp),
        })
}

pub fn passive_focus_sash_armor(passives: &[PassiveEffect]) -> Option<u32> {
    let mut found = false;
    let mut total = 0u32;
    for p in passives {
        if let PassiveEffect::FocusSash { armor_gain } = p {
            found = true;
            total = total.saturating_add(*armor_gain);
        }
    }
    if found {
        Some(total)
    } else {
        None
    }
}

pub fn passive_has_max_revive(passives: &[PassiveEffect]) -> bool {
    passives
        .iter()
        .any(|p| matches!(p, PassiveEffect::MaxRevive))
}

pub fn passive_hero_power_bonus_damage(passives: &[PassiveEffect]) -> i32 {
    passives
        .iter()
        .filter_map(|p| match p {
            PassiveEffect::HeroPowerBonusDamage { amount } => Some(*amount),
            _ => None,
        })
        .sum()
}

pub fn passive_has_permanent_inverse_room(passives: &[PassiveEffect]) -> bool {
    passives
        .iter()
        .any(|p| matches!(p, PassiveEffect::PermanentInverseRoom))
}

pub fn passive_first_card_cost_reduction(passives: &[PassiveEffect]) -> u8 {
    passives
        .iter()
        .filter_map(|p| match p {
            PassiveEffect::FirstCardCostReduction { amount } => Some(*amount),
            _ => None,
        })
        .fold(0u8, u8::saturating_add)
}

pub fn passive_golden_card_stat_bonus(passives: &[PassiveEffect]) -> (i32, i32) {
    passives.iter().fold((0i32, 0i32), |(atk, hp), p| match p {
        PassiveEffect::GoldenCardStatBonus { attack, health } => {
            (atk.saturating_add(*attack), hp.saturating_add(*health))
        }
        _ => (atk, hp),
    })
}
