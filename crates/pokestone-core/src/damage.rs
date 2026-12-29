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

use crate::cards::CardDatabase;
use crate::events::GameEvent;
use crate::keywords::{apply_status_to_minion, is_immune_to_status};
use crate::mechanics::CardAura;
use crate::modifiers::{passive_bonus_heal, passive_focus_sash_armor};
use crate::type_chart::{apply_type_damage_with_inversion, effective_matchup, Effectiveness};
use crate::types::{
    EngineError, GameState, Keyword, PlayerId, PokemonType, StatusKind, TargetRef,
};

/// Keyword modifiers attached to a single damage source (minion, weapon, or spell).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DamageModifiers {
    pub lifesteal: bool,
    pub poisonous: bool,
    pub freeze: bool,
    /// Optional Pokemon status inflicted on a surviving minion when `actual_damage >= 1`
    /// (e.g., `Burn` on Flame Fang weapon attacks).
    pub on_hit_status: Option<StatusKind>,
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
            on_hit_status: None,
            breaks_stealth,
            source_owner,
        }
    }

    /// Attaches an on-hit status keyword from a weapon or passive combat source.
    pub fn with_weapon_status_keywords(mut self, keywords: &[Keyword]) -> Self {
        for (kw, st) in [
            (Keyword::Burn, StatusKind::Burn),
            (Keyword::Toxic, StatusKind::Toxic),
            (Keyword::Paralyze, StatusKind::Paralyze),
            (Keyword::Sleep, StatusKind::Sleep),
            (Keyword::Confuse, StatusKind::Confuse),
        ] {
            if keywords.contains(&kw) {
                self.on_hit_status = Some(st);
                break;
            }
        }
        self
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

/// Consumes exactly one Type Effectiveness burst charge from `player` for a Type Burst attack/spell
/// and returns the number of charges remaining.
pub fn consume_type_burst_charge(
    state: &mut GameState,
    player: PlayerId,
) -> Result<u8, EngineError> {
    ensure_type_burst_available(state, player)?;
    let p = state.player_mut(player);
    p.hero.type_burst_charges -= 1;
    p.battle_stats.type_bursts_used = p.battle_stats.type_bursts_used.saturating_add(1);
    Ok(p.hero.type_burst_charges)
}

/// Consumes exactly one Type Energy charge from `player` for Type Guard (does not count as a
/// Type Burst attack/spell in `battle_stats.type_bursts_used`).
pub(crate) fn consume_type_guard_charge(
    state: &mut GameState,
    player: PlayerId,
) -> Result<u8, EngineError> {
    ensure_type_burst_available(state, player)?;
    let p = state.player_mut(player);
    p.hero.type_burst_charges -= 1;
    p.battle_stats.type_guards_used = p.battle_stats.type_guards_used.saturating_add(1);
    Ok(p.hero.type_burst_charges)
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
        let (dmg, eff) = apply_type_damage_with_inversion(
            base_damage,
            spell_damage,
            attack_type,
            defender_type,
            false,
        );
        (dmg, Some(eff))
    } else {
        let total = base_damage.saturating_add(spell_damage);
        let dmg = if total < 0 { 0 } else { total };
        (dmg, None)
    }
}

/// Returns true if `owner` has a non-silenced, awake board minion with `NegateFriendlyWeakness` aura.
pub fn board_negates_weakness(state: &GameState, owner: PlayerId) -> bool {
    let db = CardDatabase::standard_core();
    state.player(owner).board.iter().any(|m| {
        !m.silenced
            && !m.is_asleep()
            && m.health > 0
            && db
                .get(&m.card_id)
                .is_some_and(|entry| entry.aura == Some(CardAura::NegateFriendlyWeakness))
    })
}

/// Outcome of computing typed damage against a hero or minion before applying HP/Divine Shield.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedTypedDamage {
    pub raw_damage: i32,
    pub effectiveness: Option<Effectiveness>,
    pub defender_type: Option<PokemonType>,
    pub defender_owner: Option<PlayerId>,
    pub guard_triggered: bool,
    pub burst_canceled_by_guard: bool,
    pub guard_effectiveness: Option<Effectiveness>,
}

/// Resolves damage against `target` with full Pokestone rules:
/// - **Heroes are strictly typeless defensively** (always neutral `x1`, no type multiplier).
/// - **Minions** respect `Inverse Room` (`state.inverse_type_turns > 0`),
///   `CardAura::NegateFriendlyWeakness` (Solid Rock / Filter), and `MinionInstance.type_guard`.
pub fn resolve_damage_for_target(
    state: &GameState,
    attacker_owner: Option<PlayerId>,
    target: TargetRef,
    base_damage: i32,
    spell_damage: i32,
    attack_type: PokemonType,
    apply_type_burst: bool,
    cancel_super_effective: bool,
) -> ResolvedTypedDamage {
    let total = base_damage.saturating_add(spell_damage).max(0);

    match target {
        TargetRef::Hero(pid) => ResolvedTypedDamage {
            raw_damage: total,
            effectiveness: None,
            defender_type: None,
            defender_owner: Some(pid),
            guard_triggered: false,
            burst_canceled_by_guard: false,
            guard_effectiveness: None,
        },
        TargetRef::Minion(eid) => {
            let found = [PlayerId::P1, PlayerId::P2].into_iter().find_map(|pid| {
                state
                    .player(pid)
                    .board
                    .iter()
                    .find(|m| m.entity_id == eid)
                    .map(|m| (pid, m.pokemon_type, m.type_guard))
            });
            let Some((def_owner, def_type, type_guard)) = found else {
                return ResolvedTypedDamage {
                    raw_damage: total,
                    effectiveness: None,
                    defender_type: None,
                    defender_owner: None,
                    guard_triggered: false,
                    burst_canceled_by_guard: false,
                    guard_effectiveness: None,
                };
            };

            let inverted = state.inverse_type_turns > 0;
            let raw_eff = effective_matchup(attack_type, def_type, inverted);
            let is_enemy_hit = attacker_owner.is_some_and(|o| o != def_owner);
            let weakness_blocked =
                cancel_super_effective || (is_enemy_hit && board_negates_weakness(state, def_owner));

            if total <= 0 {
                return ResolvedTypedDamage {
                    raw_damage: 0,
                    effectiveness: if apply_type_burst { Some(raw_eff) } else { None },
                    defender_type: Some(def_type),
                    defender_owner: Some(def_owner),
                    guard_triggered: false,
                    burst_canceled_by_guard: false,
                    guard_effectiveness: None,
                };
            }

            // Defensive Type Guard activates on enemy hits:
            // - Cancels enemy Super Effective burst to x1 Neutral.
            // - Activates x0 Immune and x0.5 Resistance.
            // - Reduces Neutral (or un-bursted Super Effective) hits by 1 (min 1).
            if is_enemy_hit && type_guard {
                if apply_type_burst && raw_eff == Effectiveness::SuperEffective {
                    return ResolvedTypedDamage {
                        raw_damage: total,
                        effectiveness: Some(Effectiveness::Neutral),
                        defender_type: Some(def_type),
                        defender_owner: Some(def_owner),
                        guard_triggered: true,
                        burst_canceled_by_guard: true,
                        guard_effectiveness: Some(Effectiveness::Neutral),
                    };
                }
                match raw_eff {
                    Effectiveness::Immune => {
                        return ResolvedTypedDamage {
                            raw_damage: 0,
                            effectiveness: Some(Effectiveness::Immune),
                            defender_type: Some(def_type),
                            defender_owner: Some(def_owner),
                            guard_triggered: true,
                            burst_canceled_by_guard: false,
                            guard_effectiveness: Some(Effectiveness::Immune),
                        };
                    }
                    Effectiveness::NotVeryEffective => {
                        return ResolvedTypedDamage {
                            raw_damage: (total / 2).max(1),
                            effectiveness: Some(Effectiveness::NotVeryEffective),
                            defender_type: Some(def_type),
                            defender_owner: Some(def_owner),
                            guard_triggered: true,
                            burst_canceled_by_guard: false,
                            guard_effectiveness: Some(Effectiveness::NotVeryEffective),
                        };
                    }
                    Effectiveness::Neutral | Effectiveness::SuperEffective => {
                        return ResolvedTypedDamage {
                            raw_damage: (total - 1).max(1),
                            effectiveness: if apply_type_burst {
                                Some(Effectiveness::Neutral)
                            } else {
                                None
                            },
                            defender_type: Some(def_type),
                            defender_owner: Some(def_owner),
                            guard_triggered: true,
                            burst_canceled_by_guard: false,
                            guard_effectiveness: Some(Effectiveness::Neutral),
                        };
                    }
                }
            }

            if apply_type_burst {
                if raw_eff == Effectiveness::SuperEffective && weakness_blocked {
                    return ResolvedTypedDamage {
                        raw_damage: total,
                        effectiveness: Some(Effectiveness::Neutral),
                        defender_type: Some(def_type),
                        defender_owner: Some(def_owner),
                        guard_triggered: false,
                        burst_canceled_by_guard: false,
                        guard_effectiveness: None,
                    };
                }
                let (dmg, eff) = apply_type_damage_with_inversion(
                    base_damage,
                    spell_damage,
                    attack_type,
                    def_type,
                    inverted,
                );
                return ResolvedTypedDamage {
                    raw_damage: dmg,
                    effectiveness: Some(eff),
                    defender_type: Some(def_type),
                    defender_owner: Some(def_owner),
                    guard_triggered: false,
                    burst_canceled_by_guard: false,
                    guard_effectiveness: None,
                };
            }

            ResolvedTypedDamage {
                raw_damage: total,
                effectiveness: None,
                defender_type: Some(def_type),
                defender_owner: Some(def_owner),
                guard_triggered: false,
                burst_canceled_by_guard: false,
                guard_effectiveness: None,
            }
        }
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
            let p = state.player_mut(pid);
            let armor_absorbed = (p.hero.armor as i32).min(raw_damage);
            p.hero.armor -= armor_absorbed as u32;
            let remaining = raw_damage - armor_absorbed;
            p.hero.hp -= remaining;
            if p.hero.hp <= 0 && !p.focus_sash_used {
                if let Some(armor_gain) = passive_focus_sash_armor(&p.active_passives) {
                    p.hero.hp = 1;
                    p.hero.armor = p.hero.armor.saturating_add(armor_gain);
                    p.battle_stats.armor_gained =
                        p.battle_stats.armor_gained.saturating_add(armor_gain);
                    p.focus_sash_used = true;
                }
            }
            outcome.actual_damage = raw_damage;

            let mut hero_frozen_now = false;
            if modifiers.freeze {
                p.hero.frozen = true;
                outcome.target_frozen = true;
                hero_frozen_now = true;
            }

            if let Some(attacker_owner) =
                modifiers.source_owner.or_else(|| infer_source_owner(state, source))
            {
                if attacker_owner != pid {
                    let stats = &mut state.player_mut(attacker_owner).battle_stats;
                    stats.damage_dealt_to_hero =
                        stats.damage_dealt_to_hero.saturating_add(outcome.actual_damage);
                }
            }

            state.event_queue.push(GameEvent::DamageDealt {
                source,
                target,
                amount: outcome.actual_damage,
                effectiveness,
            });
            if hero_frozen_now {
                state.event_queue.push(GameEvent::StatusApplied {
                    target,
                    status: StatusKind::Freeze,
                });
            }
        }
        TargetRef::Minion(eid) => {
            let mut found = false;
            let mut hit_owner: Option<PlayerId> = None;
            let mut woke_from_sleep = false;
            let mut should_apply_freeze = false;
            let mut freeze_immune_type: Option<PokemonType> = None;
            let mut should_apply_on_hit = false;
            for pid in [PlayerId::P1, PlayerId::P2] {
                if let Some(m) = state
                    .player_mut(pid)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    found = true;
                    hit_owner = Some(pid);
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

                    // Any actual non-lethal damage wakes a sleeping minion immediately.
                    if m.is_asleep() && m.health > 0 {
                        m.status = None;
                        woke_from_sleep = true;
                    }

                    if modifiers.freeze && m.health > 0 {
                        if is_immune_to_status(m.pokemon_type, StatusKind::Freeze) {
                            freeze_immune_type = Some(m.pokemon_type);
                        } else if m.status.is_none() {
                            m.frozen = true;
                            outcome.target_frozen = true;
                            should_apply_freeze = true;
                        }
                    }
                    if modifiers.on_hit_status.is_some() && m.health > 0 {
                        should_apply_on_hit = true;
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
            if woke_from_sleep {
                state.event_queue.push(GameEvent::StatusCleared {
                    target,
                    status: StatusKind::Sleep,
                });
            }
            if let Some(ptype) = freeze_immune_type {
                state.event_queue.push(GameEvent::StatusImmune {
                    target,
                    status: StatusKind::Freeze,
                    pokemon_type: ptype,
                });
            }
            if should_apply_freeze {
                state.event_queue.push(GameEvent::StatusApplied {
                    target,
                    status: StatusKind::Freeze,
                });
            }
            if should_apply_on_hit {
                if let Some(st) = modifiers.on_hit_status {
                    let _ = apply_status_to_minion(state, eid, st);
                }
            }
            if outcome.actual_damage > 0 && effectiveness == Some(Effectiveness::SuperEffective) {
                if let (Some(def_owner), Some(attacker_owner)) = (
                    hit_owner,
                    modifiers
                        .source_owner
                        .or_else(|| infer_source_owner(state, source)),
                ) {
                    if attacker_owner != def_owner {
                        let stats = &mut state.player_mut(attacker_owner).battle_stats;
                        stats.super_effective_hits = stats.super_effective_hits.saturating_add(1);
                    }
                }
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
/// already consumed **1** Type Energy charge for the entire AoE action, and each
/// struck **minion** receives its own per-target multiplier (while heroes always take x1).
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
        let resolved = resolve_damage_for_target(
            state,
            Some(acting_player),
            target,
            base_damage,
            spell_damage,
            attack_type,
            apply_type_eff,
            false,
        );

        if resolved.guard_triggered {
            if let (Some(owner), Some(def_type), Some(eff_val)) = (
                resolved.defender_owner,
                resolved.defender_type,
                resolved.guard_effectiveness,
            ) {
                state.event_queue.push(GameEvent::TypeGuardTriggered {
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
            state.event_queue.push(GameEvent::TypeBurstActivated {
                player: acting_player,
                charges_remaining,
                attack_type,
                defender_type: def_type,
                effectiveness: eff_val,
            });
        }

        let outcome = apply_damage(
            state,
            source,
            target,
            resolved.raw_damage,
            resolved.effectiveness,
            modifiers,
        );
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

    let healer_owner = infer_source_owner(state, source);
    let bonus = healer_owner
        .map(|owner| passive_bonus_heal(&state.player(owner).active_passives))
        .unwrap_or(0);
    let amount = amount.saturating_add(bonus);

    match target {
        TargetRef::Hero(pid) => {
            let hero = &mut state.player_mut(pid).hero;
            let before = hero.hp;
            hero.hp = (hero.hp + amount).min(hero.max_hp);
            let healed = hero.hp - before;
            if healed > 0 {
                let credit_owner = healer_owner.unwrap_or(pid);
                let stats = &mut state.player_mut(credit_owner).battle_stats;
                stats.healing_done = stats.healing_done.saturating_add(healed);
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
                        let credit_owner = healer_owner.unwrap_or(pid);
                        let stats = &mut state.player_mut(credit_owner).battle_stats;
                        stats.healing_done = stats.healing_done.saturating_add(healed);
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
