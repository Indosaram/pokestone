//! Authoritative damage pipeline, keyword combat/spell modifiers, and 2x/game
//! Type Effectiveness burst calculation for `pokestone-core`.
//!
//! All damage in `pokestone-core` flows through this module so that:
//! - Spell Damage `+N` is ALWAYS added BEFORE `x2` / `x0.5` / `x0` multipliers.
//! - 2x/game Type Effectiveness charges are strictly validated and decremented once
//!   per action (including AoE spells and Counterspelled spells).
//! - `x0` Immune damage deals exact `0` and NEVER pops Divine Shield, triggers
//!   Lifesteal, kills via Poisonous, Freezes targets, or breaks Stealth.
//! - Divine Shield absorbs any damage `>= 1` cleanly (0 HP loss, 0 actual damage dealt),
//!   preventing Lifesteal, Poisonous, Freeze, and Stealth-break on the absorbed hit.

use crate::events::GameEvent;
use crate::type_chart::{apply_type_damage, Effectiveness};
use crate::types::{
    EngineError, GameState, Keyword, PlayerId, PokemonType, TargetRef,
};

/// Keyword modifiers attached to a single damage source (minion, weapon, or spell).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DamageModifiers {
    pub lifesteal: bool,
    pub poisonous: bool,
    pub freeze: bool,
    pub breaks_stealth: bool,
    pub source_owner: Option<PlayerId>,
}

impl DamageModifiers {
    /// Builds [`DamageModifiers`] from a slice of active keywords on a non-silenced source.
    pub fn from_keywords(
        keywords: &[Keyword],
        source_owner: Option<PlayerId>,
        breaks_stealth: bool,
    ) -> Self {
        Self {
            lifesteal: keywords.contains(&Keyword::Lifesteal),
            poisonous: keywords.contains(&Keyword::Poisonous),
            freeze: keywords.contains(&Keyword::Freeze),
            breaks_stealth,
            source_owner,
        }
    }
}

/// Detailed result of resolving a single damage instance against one target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DamageOutcome {
    /// Damage calculated after Spell Damage and optional Type Effectiveness, before Divine Shield.
    pub raw_damage: i32,
    /// Actual damage dealt to HP/Armor (`0` if `x0` Immune or absorbed by Divine Shield).
    pub actual_damage: i32,
    /// Type Effectiveness tier when Type Burst was active on this hit.
    pub effectiveness: Option<Effectiveness>,
    /// True if Divine Shield absorbed the hit.
    pub divine_shield_popped: bool,
    /// Health restored to the source controller's hero via Lifesteal.
    pub lifesteal_healed: i32,
    /// True if a minion target was marked for destruction by Poisonous (`actual_damage >= 1`).
    pub killed_by_poisonous: bool,
    /// True if the target became Frozen as a result of this hit (`actual_damage >= 1`).
    pub target_frozen: bool,
    /// True if the source minion lost Stealth by dealing `>= 1` actual damage.
    pub stealth_broken: bool,
}

/// Verifies that `player` has at least one Type Effectiveness burst charge remaining.
/// Does NOT mutate state.
pub fn ensure_type_burst_available(
    state: &GameState,
    player: PlayerId,
) -> Result<(), EngineError> {
    if state.player(player).hero.type_burst_charges == 0 {
        return Err(EngineError::NoTypeBurstCharges);
    }
    Ok(())
}

/// Consumes exactly one Type Effectiveness burst charge from `player` and returns
/// the number of charges remaining.
pub fn consume_type_burst_charge(
    state: &mut GameState,
    player: PlayerId,
) -> Result<u8, EngineError> {
    ensure_type_burst_available(state, player)?;
    let hero = &mut state.player_mut(player).hero;
    hero.type_burst_charges -= 1;
    Ok(hero.type_burst_charges)
}

/// Computes raw damage for a hit using the canonical formula:
/// - With Type Effectiveness: `(base_damage + spell_damage) * multiplier`
///   (`x2`, `x1`, `x0.5` floored min `1`, or `x0` Immune).
/// - Without Type Effectiveness: `(base_damage + spell_damage).max(0)`.
pub const fn calculate_damage(
    base_damage: i32,
    spell_damage: i32,
    attack_type: PokemonType,
    defender_type: PokemonType,
    apply_type_effectiveness: bool,
) -> (i32, Option<Effectiveness>) {
    if apply_type_effectiveness {
        let (dmg, eff) = apply_type_damage(base_damage, spell_damage, attack_type, defender_type);
        (dmg, Some(eff))
    } else {
        let total = base_damage.saturating_add(spell_damage);
        let dmg = if total < 0 { 0 } else { total };
        (dmg, None)
    }
}

/// Looks up the single primary [`PokemonType`] of a target hero or board minion.
pub fn target_pokemon_type(state: &GameState, target: TargetRef) -> Option<PokemonType> {
    match target {
        TargetRef::Hero(pid) => Some(state.player(pid).hero.primary_type),
        TargetRef::Minion(eid) => [PlayerId::P1, PlayerId::P2]
            .into_iter()
            .find_map(|pid| {
                state
                    .player(pid)
                    .board
                    .iter()
                    .find(|m| m.entity_id == eid)
                    .map(|m| m.pokemon_type)
            }),
    }
}

/// Applies pre-calculated `raw_damage` to `target`, enforcing exact Hearthstone
/// semantics for `x0` Immune, Divine Shield, Armor, Lifesteal, Poisonous, Freeze,
/// and Stealth breaking.
pub fn apply_damage(
    state: &mut GameState,
    source: Option<TargetRef>,
    target: TargetRef,
    raw_damage: i32,
    effectiveness: Option<Effectiveness>,
    modifiers: DamageModifiers,
) -> DamageOutcome {
    let mut outcome = DamageOutcome {
        raw_damage: raw_damage.max(0),
        effectiveness,
        ..DamageOutcome::default()
    };

    // Exact 0 damage (including x0 Immune): MUST NOT pop Divine Shield,
    // trigger Lifesteal, kill via Poisonous, Freeze, or break Stealth.
    if raw_damage <= 0 {
        state.event_queue.push(GameEvent::DamageDealt {
            source,
            target,
            amount: 0,
            effectiveness,
        });
        return outcome;
    }

    match target {
        TargetRef::Hero(pid) => {
            let hero = &mut state.player_mut(pid).hero;
            let armor_absorbed = (hero.armor as i32).min(raw_damage);
            hero.armor -= armor_absorbed as u32;
            let remaining = raw_damage - armor_absorbed;
            hero.hp -= remaining;
            outcome.actual_damage = raw_damage;

            if modifiers.freeze {
                hero.frozen = true;
                outcome.target_frozen = true;
            }

            state.event_queue.push(GameEvent::DamageDealt {
                source,
                target,
                amount: outcome.actual_damage,
                effectiveness,
            });
        }
        TargetRef::Minion(eid) => {
            let mut found = false;
            for pid in [PlayerId::P1, PlayerId::P2] {
                if let Some(m) = state
                    .player_mut(pid)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    found = true;
                    if m.divine_shield {
                        m.divine_shield = false;
                        outcome.divine_shield_popped = true;
                        outcome.actual_damage = 0;
                        state
                            .event_queue
                            .push(GameEvent::DivineShieldPopped { entity_id: eid });
                        return outcome;
                    }

                    m.health -= raw_damage;
                    outcome.actual_damage = raw_damage;

                    if modifiers.poisonous {
                        // Destroy minion during Death Processing Phase regardless of remaining HP.
                        m.health = m.health.min(0);
                        outcome.killed_by_poisonous = true;
                    }
                    if modifiers.freeze {
                        m.frozen = true;
                        outcome.target_frozen = true;
                    }

                    state.event_queue.push(GameEvent::DamageDealt {
                        source,
                        target,
                        amount: outcome.actual_damage,
                        effectiveness,
                    });
                    break;
                }
            }
            if !found {
                return outcome;
            }
        }
    }

    // Post-damage triggers fire ONLY when actual_damage >= 1.
    if outcome.actual_damage >= 1 {
        // Lifesteal heals the source controller's hero for actual damage dealt.
        if modifiers.lifesteal {
            if let Some(owner) = modifiers.source_owner.or_else(|| infer_source_owner(state, source))
            {
                outcome.lifesteal_healed =
                    apply_healing(state, source, TargetRef::Hero(owner), outcome.actual_damage);
            }
        }

        // Stealth breaks when the Stealthed minion deals >= 1 actual damage.
        if modifiers.breaks_stealth {
            if let Some(TargetRef::Minion(src_eid)) = source {
                for pid in [PlayerId::P1, PlayerId::P2] {
                    if let Some(m) = state
                        .player_mut(pid)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == src_eid)
                    {
                        if m.stealth {
                            m.stealth = false;
                            outcome.stealth_broken = true;
                        }
                        break;
                    }
                }
            }
        }
    }

    outcome
}

/// Applies damage to multiple targets (e.g. AoE spells).
///
/// When `type_burst_charges_remaining` is `Some(charges_remaining)`, the caller has
/// already consumed **1** Type Effectiveness charge for the entire AoE action, and
/// each struck target receives its own per-target multiplier against its primary type.
#[allow(clippy::too_many_arguments)]
pub fn apply_aoe_damage(
    state: &mut GameState,
    acting_player: PlayerId,
    source: Option<TargetRef>,
    targets: &[TargetRef],
    base_damage: i32,
    spell_damage: i32,
    attack_type: PokemonType,
    type_burst_charges_remaining: Option<u8>,
    modifiers: DamageModifiers,
) -> Vec<DamageOutcome> {
    let apply_type_eff = type_burst_charges_remaining.is_some();
    let mut outcomes = Vec::with_capacity(targets.len());

    for &target in targets {
        let def_type = target_pokemon_type(state, target).unwrap_or(PokemonType::Normal);
        let (raw_dmg, eff) = calculate_damage(
            base_damage,
            spell_damage,
            attack_type,
            def_type,
            apply_type_eff,
        );

        if let (Some(charges_remaining), Some(eff_val)) = (type_burst_charges_remaining, eff) {
            state.event_queue.push(GameEvent::TypeBurstActivated {
                player: acting_player,
                charges_remaining,
                attack_type,
                defender_type: def_type,
                effectiveness: eff_val,
            });
        }

        let outcome = apply_damage(state, source, target, raw_dmg, eff, modifiers);
        outcomes.push(outcome);
    }

    outcomes
}

/// Restores `amount` Health to a hero or minion (capped at `max_hp`/`max_health`)
/// and emits [`GameEvent::HealingApplied`] when actual healing > 0.
pub fn apply_healing(
    state: &mut GameState,
    source: Option<TargetRef>,
    target: TargetRef,
    amount: i32,
) -> i32 {
    if amount <= 0 {
        return 0;
    }

    match target {
        TargetRef::Hero(pid) => {
            let hero = &mut state.player_mut(pid).hero;
            let before = hero.hp;
            hero.hp = (hero.hp + amount).min(hero.max_hp);
            let healed = hero.hp - before;
            if healed > 0 {
                state.event_queue.push(GameEvent::HealingApplied {
                    source,
                    target,
                    amount: healed,
                });
            }
            healed
        }
        TargetRef::Minion(eid) => {
            for pid in [PlayerId::P1, PlayerId::P2] {
                if let Some(m) = state
                    .player_mut(pid)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    let before = m.health;
                    m.health = (m.health + amount).min(m.max_health);
                    let healed = m.health - before;
                    if healed > 0 {
                        state.event_queue.push(GameEvent::HealingApplied {
                            source,
                            target,
                            amount: healed,
                        });
                    }
                    return healed;
                }
            }
            0
        }
    }
}

fn infer_source_owner(state: &GameState, source: Option<TargetRef>) -> Option<PlayerId> {
    match source? {
        TargetRef::Hero(pid) => Some(pid),
        TargetRef::Minion(eid) => [PlayerId::P1, PlayerId::P2]
            .into_iter()
            .find(|&pid| state.player(pid).board.iter().any(|m| m.entity_id == eid)),
    }
}
