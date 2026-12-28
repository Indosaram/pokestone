//! Complete 18x18 Pokemon single-primary-type effectiveness chart and damage math.
//!
//! Each entity in `pokestone-core` carries a single primary `PokemonType`,
//! keeping the maximum type effectiveness multiplier strictly at `x2`.

use serde::{Deserialize, Serialize};

use crate::types::PokemonType;

/// Result of looking up an attacking type against a defending primary type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Effectiveness {
    /// `x2` damage multiplier.
    SuperEffective,
    /// `x1` damage multiplier.
    Neutral,
    /// `x0.5` damage multiplier (floored, strictly minimum `1` when total damage >= 1).
    NotVeryEffective,
    /// `x0` immunity (always deals exact `0` damage).
    Immune,
}

impl Effectiveness {
    /// Human-readable multiplier label for logs and UI badges.
    pub const fn multiplier_label(self) -> &'static str {
        match self {
            Self::SuperEffective => "x2",
            Self::Neutral => "x1",
            Self::NotVeryEffective => "x0.5",
            Self::Immune => "x0",
        }
    }

    pub const fn is_super_effective(self) -> bool {
        matches!(self, Self::SuperEffective)
    }

    pub const fn is_not_very_effective(self) -> bool {
        matches!(self, Self::NotVeryEffective)
    }

    pub const fn is_immune(self) -> bool {
        matches!(self, Self::Immune)
    }
}

use Effectiveness::{Immune as I, Neutral as N, NotVeryEffective as R, SuperEffective as S};

/// Official Gen 6+ 18x18 Pokemon type effectiveness matrix indexed by
/// `[attack_type.index()][defender_type.index()]`.
///
/// Axis order matches `PokemonType::ALL`:
/// `Normal, Fire, Water, Electric, Grass, Ice, Fighting, Poison, Ground,
///  Flying, Psychic, Bug, Rock, Ghost, Dragon, Dark, Steel, Fairy`.
pub const TYPE_CHART: [[Effectiveness; 18]; 18] = [
    // Def:  Nor Fir Wat Ele Gra Ice Fig Poi Gro Fly Psy Bug Roc Gho Dra Dar Ste Fai
    /*Nor*/ [N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  R,  I,  N,  N,  R,  N],
    /*Fir*/ [N,  R,  R,  N,  S,  S,  N,  N,  N,  N,  N,  S,  R,  N,  R,  N,  S,  N],
    /*Wat*/ [N,  S,  R,  N,  R,  N,  N,  N,  S,  N,  N,  N,  S,  N,  R,  N,  N,  N],
    /*Ele*/ [N,  N,  S,  R,  R,  N,  N,  N,  I,  S,  N,  N,  N,  N,  R,  N,  N,  N],
    /*Gra*/ [N,  R,  S,  N,  R,  N,  N,  R,  S,  R,  N,  R,  S,  N,  R,  N,  R,  N],
    /*Ice*/ [N,  R,  R,  N,  S,  R,  N,  N,  S,  S,  N,  N,  N,  N,  S,  N,  R,  N],
    /*Fig*/ [S,  N,  N,  N,  N,  S,  N,  R,  N,  R,  R,  R,  S,  I,  N,  S,  S,  R],
    /*Poi*/ [N,  N,  N,  N,  S,  N,  N,  R,  R,  N,  N,  N,  R,  R,  N,  N,  I,  S],
    /*Gro*/ [N,  S,  N,  S,  R,  N,  N,  S,  N,  I,  N,  R,  S,  N,  N,  N,  S,  N],
    /*Fly*/ [N,  N,  N,  R,  S,  N,  S,  N,  N,  N,  N,  S,  R,  N,  N,  N,  R,  N],
    /*Psy*/ [N,  N,  N,  N,  N,  N,  S,  S,  N,  N,  R,  N,  N,  N,  N,  I,  R,  N],
    /*Bug*/ [N,  R,  N,  N,  S,  N,  R,  R,  N,  R,  S,  N,  N,  R,  N,  S,  R,  R],
    /*Roc*/ [N,  S,  N,  N,  N,  S,  R,  N,  R,  S,  N,  S,  N,  N,  N,  N,  R,  N],
    /*Gho*/ [I,  N,  N,  N,  N,  N,  N,  N,  N,  N,  S,  N,  N,  S,  N,  R,  N,  N],
    /*Dra*/ [N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  S,  N,  R,  I],
    /*Dar*/ [N,  N,  N,  N,  N,  N,  R,  N,  N,  N,  S,  N,  N,  S,  N,  R,  N,  R],
    /*Ste*/ [N,  R,  R,  R,  N,  S,  N,  N,  N,  N,  N,  N,  S,  N,  N,  N,  R,  S],
    /*Fai*/ [N,  R,  N,  N,  N,  N,  S,  R,  N,  N,  N,  N,  N,  N,  S,  S,  R,  N],
];

/// Looks up the single-primary-type effectiveness of `attack` against `defender`.
pub const fn effectiveness(attack: PokemonType, defender: PokemonType) -> Effectiveness {
    TYPE_CHART[attack.index()][defender.index()]
}

/// Official Pokemon Inverse Battle matchup flip (`x2 -> x0.5`, `x0.5 -> x2`, `x0 -> x2`).
pub const fn inverse_effectiveness(eff: Effectiveness) -> Effectiveness {
    match eff {
        Effectiveness::SuperEffective => Effectiveness::NotVeryEffective,
        Effectiveness::NotVeryEffective | Effectiveness::Immune => Effectiveness::SuperEffective,
        Effectiveness::Neutral => Effectiveness::Neutral,
    }
}

/// Looks up effectiveness, flipping matchups when `inverted` (`Inverse Room`) is active.
pub const fn effective_matchup(
    attack: PokemonType,
    defender: PokemonType,
    inverted: bool,
) -> Effectiveness {
    let base = effectiveness(attack, defender);
    if inverted {
        inverse_effectiveness(base)
    } else {
        base
    }
}

/// Applies Pokemon type effectiveness to `(base_damage + spell_damage).max(0)`,
/// optionally flipping matchups under `Inverse Room`.
///
/// Rules:
/// - `total = (base_damage + spell_damage).max(0)`
/// - If `total == 0`, returns `(0, eff)`
/// - `SuperEffective`: `total * 2`
/// - `Neutral`: `total`
/// - `NotVeryEffective`: `(total / 2).max(1)` (floors cleanly, strictly minimum 1)
/// - `Immune`: `0`
pub const fn apply_type_damage_with_inversion(
    base_damage: i32,
    spell_damage: i32,
    attack_type: PokemonType,
    defender_type: PokemonType,
    inverted: bool,
) -> (i32, Effectiveness) {
    let eff = effective_matchup(attack_type, defender_type, inverted);
    let total = base_damage.saturating_add(spell_damage);
    if total <= 0 {
        return (0, eff);
    }

    let final_damage = match eff {
        Effectiveness::SuperEffective => total.saturating_mul(2),
        Effectiveness::Neutral => total,
        Effectiveness::NotVeryEffective => {
            let halved = total / 2;
            if halved < 1 {
                1
            } else {
                halved
            }
        }
        Effectiveness::Immune => 0,
    };

    (final_damage, eff)
}

/// Applies Pokemon type effectiveness to `(base_damage + spell_damage).max(0)`.
pub const fn apply_type_damage(
    base_damage: i32,
    spell_damage: i32,
    attack_type: PokemonType,
    defender_type: PokemonType,
) -> (i32, Effectiveness) {
    apply_type_damage_with_inversion(base_damage, spell_damage, attack_type, defender_type, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use PokemonType::*;

    #[test]
    fn key_canonical_matchups_are_exact() {
        assert_eq!(effectiveness(Fire, Grass), Effectiveness::SuperEffective);
        assert_eq!(effectiveness(Water, Fire), Effectiveness::SuperEffective);
        assert_eq!(effectiveness(Electric, Water), Effectiveness::SuperEffective);
        assert_eq!(effectiveness(Electric, Ground), Effectiveness::Immune);
        assert_eq!(effectiveness(Normal, Ghost), Effectiveness::Immune);
        assert_eq!(effectiveness(Ghost, Normal), Effectiveness::Immune);
        assert_eq!(effectiveness(Fighting, Ghost), Effectiveness::Immune);
        assert_eq!(effectiveness(Poison, Steel), Effectiveness::Immune);
        assert_eq!(effectiveness(Ground, Flying), Effectiveness::Immune);
        assert_eq!(effectiveness(Psychic, Dark), Effectiveness::Immune);
        assert_eq!(effectiveness(Dragon, Fairy), Effectiveness::Immune);
        assert_eq!(effectiveness(Fire, Water), Effectiveness::NotVeryEffective);
        // Gen 6+ Steel no longer resists Ghost or Dark
        assert_eq!(effectiveness(Ghost, Steel), Effectiveness::Neutral);
        assert_eq!(effectiveness(Dark, Steel), Effectiveness::Neutral);
    }

    #[test]
    fn exactly_eight_immunities_exist_in_18x18_chart() {
        let mut immunities = Vec::new();
        for &atk in &PokemonType::ALL {
            for &def in &PokemonType::ALL {
                if effectiveness(atk, def) == Effectiveness::Immune {
                    immunities.push((atk, def));
                }
            }
        }
        assert_eq!(immunities.len(), 8);
        assert!(immunities.contains(&(Normal, Ghost)));
        assert!(immunities.contains(&(Electric, Ground)));
        assert!(immunities.contains(&(Fighting, Ghost)));
        assert!(immunities.contains(&(Poison, Steel)));
        assert!(immunities.contains(&(Ground, Flying)));
        assert!(immunities.contains(&(Psychic, Dark)));
        assert!(immunities.contains(&(Ghost, Normal)));
        assert!(immunities.contains(&(Dragon, Fairy)));
    }

    #[test]
    fn not_very_effective_floors_with_strict_minimum_one() {
        // Odd base damage 1 -> 1 (never 0!)
        assert_eq!(
            apply_type_damage(1, 0, Fire, Water),
            (1, Effectiveness::NotVeryEffective)
        );
        // Odd base damage 3 -> 1
        assert_eq!(
            apply_type_damage(3, 0, Fire, Water),
            (1, Effectiveness::NotVeryEffective)
        );
        // Even base damage 2 -> 1
        assert_eq!(
            apply_type_damage(2, 0, Fire, Water),
            (1, Effectiveness::NotVeryEffective)
        );
        // Odd base damage 5 -> 2
        assert_eq!(
            apply_type_damage(5, 0, Fire, Water),
            (2, Effectiveness::NotVeryEffective)
        );
        // Even base damage 6 -> 3
        assert_eq!(
            apply_type_damage(6, 0, Fire, Water),
            (3, Effectiveness::NotVeryEffective)
        );
    }

    #[test]
    fn immune_always_returns_exact_zero() {
        assert_eq!(
            apply_type_damage(10, 5, Electric, Ground),
            (0, Effectiveness::Immune)
        );
        assert_eq!(
            apply_type_damage(1, 0, Normal, Ghost),
            (0, Effectiveness::Immune)
        );
        assert_eq!(
            apply_type_damage(7, 2, Dragon, Fairy),
            (0, Effectiveness::Immune)
        );
    }

    #[test]
    fn spell_damage_is_added_before_type_multiplier() {
        // (4 + 2) * 2 = 12
        assert_eq!(
            apply_type_damage(4, 2, Fire, Grass),
            (12, Effectiveness::SuperEffective)
        );
        // (3 + 1) / 2 = 2
        assert_eq!(
            apply_type_damage(3, 1, Fire, Water),
            (2, Effectiveness::NotVeryEffective)
        );
        // (4 + 1) * 1 = 5
        assert_eq!(
            apply_type_damage(4, 1, Normal, Fire),
            (5, Effectiveness::Neutral)
        );
    }

    #[test]
    fn zero_or_negative_total_damage_returns_zero() {
        assert_eq!(
            apply_type_damage(0, 0, Fire, Grass),
            (0, Effectiveness::SuperEffective)
        );
        assert_eq!(
            apply_type_damage(-3, 1, Fire, Water),
            (0, Effectiveness::NotVeryEffective)
        );
    }

    #[test]
    fn effectiveness_serde_round_trip() {
        for eff in [
            Effectiveness::SuperEffective,
            Effectiveness::Neutral,
            Effectiveness::NotVeryEffective,
            Effectiveness::Immune,
        ] {
            let json = serde_json::to_string(&eff).expect("serialize Effectiveness");
            let parsed: Effectiveness =
                serde_json::from_str(&json).expect("deserialize Effectiveness");
            assert_eq!(parsed, eff);
        }
    }
}
