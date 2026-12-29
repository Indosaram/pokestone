//! Fast, deterministic tactical AI opponent for `pokestone-core`.
//!
//! Covers:
//! - Mulligan curve evaluation (keeps low-cost curve cards, replaces high-cost cards unless on curve).
//! - Lethal detection including 2x/game Type Effectiveness (`apply_type_effectiveness: true`)
//!   both directly on the enemy hero and by clearing blocking Taunts.
//! - Mana-efficient card plays, Choose One / Combo / Discover evaluation,
//!   favorable minion trades (Taunt, Divine Shield, Poisonous, Lifesteal, Stealth, Rush, Windfury),
//!   and Hero Power usage.
//! - Strictly selects from `engine.compute_valid_actions(player_id)` (with optional
//!   `apply_type_effectiveness: true` ONLY when `ValidAction::can_apply_type_effectiveness` is true)
//!   so it never emits an illegal action.

use std::collections::HashSet;

use crate::cards::{CardDatabase, CardEffect, SecretTrigger, StatusTargetScope};
use crate::damage::{board_negates_weakness, resolve_damage_for_target, target_pokemon_type};
use crate::engine::{GameEngine, HERO_POWER_COST, THE_COIN_CARD_ID};
use crate::keywords::{
    board_has_active_taunt, has_active_taunt, is_immune_to_status, total_spell_damage,
};
use crate::mechanics::TriggerEvent;
use crate::type_chart::{effective_matchup, Effectiveness};
use crate::types::{
    CardDef, CardKind, EntityId, GameAction, GamePhase, HeroClass, Keyword, MinionInstance,
    PlayerId, PokemonType, StatusKind, TargetRef, ValidAction, DEFAULT_TYPE_BURST_CHARGES,
    MAX_BOARD_SIZE, MAX_HAND_SIZE,
};

/// Chooses a deterministic mulligan action for `player_id` strictly from
/// `engine.compute_valid_actions(player_id)`.
///
/// Strategy:
/// - Keep low-cost curve cards (`cost <= 3`), prioritizing 1-2 mana plays.
/// - Replace expensive cards (`cost >= 4`) unless the opening hand already has
///   a solid early curve (at least one `<= 2`-cost card and one `<= 3`-cost card),
///   in which case at most one 4-mana minion is kept on curve.
/// - Replace extra duplicate 3-cost cards when no 1- or 2-cost card is present.
pub fn choose_mulligan(engine: &GameEngine, player_id: PlayerId) -> GameAction {
    let valid_actions = engine.compute_valid_actions(player_id);
    if valid_actions.is_empty() {
        return GameAction::Mulligan {
            player: player_id,
            replace_indices: Vec::new(),
        };
    }

    let hand = &engine.state.player(player_id).hand;
    let has_one_or_two = hand.iter().any(|c| c.cost <= 2);
    let low_curve_count = hand.iter().filter(|c| c.cost <= 2).count();
    let has_three = hand.iter().any(|c| c.cost == 3);
    let already_on_curve = (has_one_or_two && has_three) || low_curve_count >= 2;

    let mut kept_three = false;
    let mut kept_four = false;
    let mut replace_indices = Vec::new();

    for (idx, card) in hand.iter().enumerate() {
        let def = engine.card_def(&card.card_id);
        let is_minion = def.map(|d| d.kind == CardKind::Minion).unwrap_or(true);
        let is_reactive_spell = def
            .map(|d| {
                if d.kind == CardKind::Secret {
                    return true;
                }
                d.kind == CardKind::Spell
                    && engine
                        .card_effect(&d.id)
                        .is_some_and(|eff| is_reactive_mulligan_effect(&eff))
            })
            .unwrap_or(false);

        let keep = if card.cost <= 2 {
            !is_reactive_spell
        } else if card.cost == 3 {
            if is_reactive_spell {
                false
            } else if has_one_or_two || !kept_three {
                kept_three = true;
                true
            } else {
                false
            }
        } else if card.cost == 4 && already_on_curve && is_minion && !kept_four {
            kept_four = true;
            true
        } else {
            false
        };

        if !keep {
            replace_indices.push(idx);
        }
    }

    // Match strictly against the engine's legal mulligan actions.
    if let Some(found) = valid_actions.iter().find(|va| {
        matches!(
            &va.action,
            GameAction::Mulligan {
                player,
                replace_indices: idxs
            } if *player == player_id && *idxs == replace_indices
        )
    }) {
        return found.action.clone();
    }

    valid_actions[0].action.clone()
}

fn is_reactive_mulligan_effect(effect: &CardEffect) -> bool {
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
        | CardEffect::InflictStatus { .. }
        | CardEffect::RestoreHealth { .. }
        | CardEffect::RestoreHeroHealth { .. }
        | CardEffect::RestoreAllFriendly { .. }
        | CardEffect::BuffMinion { .. }
        | CardEffect::BuffAllFriendly { .. }
        | CardEffect::ChangeMinionType { .. }
        | CardEffect::GrantAllFriendlyTypeGuard
        | CardEffect::ActivateInverseRoom { .. } => true,
        CardEffect::Compound(list) => list.iter().any(is_reactive_mulligan_effect),
        _ => false,
    }
}

/// Ranked legal action candidate produced by [`rank_actions`] for deterministic replay auditing.
#[derive(Debug, Clone)]
pub struct RankedActionCandidate {
    pub action: GameAction,
    pub score: f64,
    pub is_lethal: bool,
}

/// Evaluates all deduplicated legal actions (and beneficial Type Burst variants) sorted
/// descending by tactical AI score. Used by server-side anti-cheat replay analysis.
pub fn rank_actions(engine: &GameEngine, player_id: PlayerId) -> Vec<RankedActionCandidate> {
    if engine.state.phase != GamePhase::Main {
        return Vec::new();
    }

    let valid_actions = engine.compute_valid_actions(player_id);
    if valid_actions.is_empty() {
        return Vec::new();
    }

    if engine.state.pending_discover.is_some() {
        let best = choose_discover_action(engine, player_id, &valid_actions);
        let mut ranked: Vec<RankedActionCandidate> = valid_actions
            .into_iter()
            .map(|va| {
                let is_best = va.action == best;
                RankedActionCandidate {
                    action: va.action,
                    score: if is_best { 10.0 } else { 0.0 },
                    is_lethal: false,
                }
            })
            .collect();
        ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
        return ranked;
    }

    let candidates = deduplicate_valid_actions(&valid_actions);
    let lethal_action = find_lethal_action(engine, player_id, &candidates);
    let mut ranked = Vec::with_capacity(candidates.len() * 2);

    for va in &candidates {
        let base_is_lethal = lethal_action.as_ref() == Some(&va.action);
        let base_score = if base_is_lethal {
            10_000.0
        } else {
            score_action(engine, player_id, &va.action, false)
        };
        ranked.push(RankedActionCandidate {
            action: va.action.clone(),
            score: base_score,
            is_lethal: base_is_lethal,
        });

        if va.can_apply_type_effectiveness {
            let burst_action = with_type_effectiveness(&va.action, true);
            let burst_is_lethal = lethal_action.as_ref() == Some(&burst_action);
            if burst_is_lethal {
                ranked.push(RankedActionCandidate {
                    action: burst_action,
                    score: 10_000.0,
                    is_lethal: true,
                });
            } else if let Some(burst_score) = score_type_burst_variant(engine, player_id, &va.action)
            {
                ranked.push(RankedActionCandidate {
                    action: burst_action,
                    score: burst_score,
                    is_lethal: false,
                });
            }
        }
    }

    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    ranked
}

/// Chooses the best deterministic tactical action for `player_id` strictly from
/// `engine.compute_valid_actions(player_id)` (toggling `apply_type_effectiveness: true`
/// only when `ValidAction::can_apply_type_effectiveness` is `true`).
pub fn choose_action(engine: &GameEngine, player_id: PlayerId) -> GameAction {
    if engine.state.phase == GamePhase::Mulligan {
        return choose_mulligan(engine, player_id);
    }

    let valid_actions = engine.compute_valid_actions(player_id);
    if valid_actions.is_empty() {
        return GameAction::EndTurn { player: player_id };
    }
    if valid_actions.len() == 1 {
        return valid_actions[0].action.clone();
    }

    // 1. Handle pending Discover choice immediately.
    if engine.state.pending_discover.is_some() {
        return choose_discover_action(engine, player_id, &valid_actions);
    }

    // 2. Deduplicate redundant minion board positions to keep decision time sub-millisecond.
    let candidates = deduplicate_valid_actions(&valid_actions);

    // 3. Lethal search (direct face lethal, multi-action face lethal, 2x Type Burst lethal,
    //    and clearing blocking Taunts to unlock lethal).
    if let Some(lethal_action) = find_lethal_action(engine, player_id, &candidates) {
        return lethal_action;
    }

    // 4. Tactical heuristic evaluation across all legal actions (and beneficial Type Burst variants).
    let mut best_action = GameAction::EndTurn { player: player_id };
    let mut best_score = f64::NEG_INFINITY;

    for va in &candidates {
        let base_score = score_action(engine, player_id, &va.action, false);
        if base_score > best_score {
            best_score = base_score;
            best_action = va.action.clone();
        }

        if va.can_apply_type_effectiveness {
            if let Some(burst_score) = score_type_burst_variant(engine, player_id, &va.action) {
                if burst_score > best_score {
                    best_score = burst_score;
                    best_action = with_type_effectiveness(&va.action, true);
                }
            }
        }
    }

    best_action
}

/// Returns a clone of `action` with `apply_type_effectiveness` set to `enabled`.
fn with_type_effectiveness(action: &GameAction, enabled: bool) -> GameAction {
    match action.clone() {
        GameAction::PlayCard {
            player,
            hand_index,
            target,
            position,
            choose_one_index,
            ..
        } => GameAction::PlayCard {
            player,
            hand_index,
            target,
            position,
            choose_one_index,
            apply_type_effectiveness: enabled,
        },
        GameAction::Evolve { player, hand_index, onto, target, choose_one_index, .. } => {
            GameAction::Evolve {
                player,
                hand_index,
                onto,
                target,
                choose_one_index,
                apply_type_effectiveness: enabled,
            }
        }
        GameAction::Attack {
            player,
            attacker,
            defender,
            ..
        } => GameAction::Attack {
            player,
            attacker,
            defender,
            apply_type_effectiveness: enabled,
        },
        GameAction::UseHeroPower { player, target, .. } => GameAction::UseHeroPower {
            player,
            target,
            apply_type_effectiveness: enabled,
        },
        other => other,
    }
}

/// Deduplicates minion play actions that differ only in board insertion `position`,
/// keeping one canonical legal `ValidAction` per `(hand_index, target, choose_one_index)`.
fn deduplicate_valid_actions(valid_actions: &[ValidAction]) -> Vec<ValidAction> {
    let mut out = Vec::with_capacity(valid_actions.len());
    let mut seen_minion_plays: HashSet<(usize, Option<TargetRef>, Option<usize>)> = HashSet::new();

    for va in valid_actions {
        if let GameAction::PlayCard {
            hand_index,
            target,
            position: Some(_),
            choose_one_index,
            ..
        } = va.action
        {
            if !seen_minion_plays.insert((hand_index, target, choose_one_index)) {
                continue;
            }
        }
        out.push(va.clone());
    }

    out
}

/// Evaluates pending Discover options and picks the strongest card for the current game state.
fn choose_discover_action(
    engine: &GameEngine,
    player_id: PlayerId,
    valid_actions: &[ValidAction],
) -> GameAction {
    let pending = match &engine.state.pending_discover {
        Some(p) if p.player == player_id => p,
        _ => return valid_actions[0].action.clone(),
    };

    let me = engine.state.player(player_id);
    let opp = engine.state.player(player_id.opponent());
    let low_hp = me.hero.hp + me.hero.armor as i32 <= 14;
    let opp_wide = opp.board.len() >= 2;

    let mut best_action = valid_actions[0].action.clone();
    let mut best_score = f64::NEG_INFINITY;

    for va in valid_actions {
        let GameAction::ChooseDiscover { choice_index, .. } = va.action else {
            continue;
        };
        let Some(card_id) = pending.options.get(choice_index) else {
            continue;
        };
        let score = match engine.card_def(card_id) {
            Some(def) => {
                let mut s = 0.0;
                // Curve fit: playable now or next turn is very valuable.
                if def.cost <= me.mana {
                    s += 4.5;
                } else if def.cost <= (me.max_mana + 1).min(10) {
                    s += 3.0;
                } else {
                    s -= (def.cost as f64 - me.max_mana as f64) * 0.4;
                }

                // Base stats value.
                let atk = def.attack.unwrap_or(0) as f64;
                let hp = def.health.unwrap_or(0) as f64;
                s += (atk * 1.2 + hp * 1.0) / (def.cost as f64 + 1.0) * 3.0;

                // Keyword bonuses.
                for kw in &def.keywords {
                    s += match kw {
                        Keyword::Taunt => if low_hp { 5.0 } else { 2.0 },
                        Keyword::Lifesteal => if low_hp { 5.0 } else { 2.0 },
                        Keyword::Charge => 3.0,
                        Keyword::Rush => 2.5,
                        Keyword::DivineShield => 2.5,
                        Keyword::Poisonous => 2.5,
                        Keyword::Windfury => 2.5,
                        Keyword::SpellDamage => 1.5,
                        Keyword::Discover | Keyword::Battlecry => 1.5,
                        _ => 0.5,
                    };
                }

                // Effect value.
                if let Some(effect) = engine.card_effect(card_id) {
                    s += match effect {
                        CardEffect::DealDamageAoe { amount, .. } => {
                            if opp_wide {
                                amount as f64 * 2.5
                            } else {
                                amount as f64 * 0.8
                            }
                        }
                        CardEffect::DestroyTargetMinion
                        | CardEffect::DestroyDamagedMinion
                        | CardEffect::DestroyMinionWithMinAttack { .. }
                        | CardEffect::BounceToHand => {
                            if opp.board.is_empty() { 2.0 } else { 5.5 }
                        }
                        CardEffect::DestroyAllMinions => {
                            if opp_wide { 7.0 } else { 2.5 }
                        }
                        CardEffect::DealDamage { amount, .. }
                        | CardEffect::DealDamageToMinion { amount, .. }
                        | CardEffect::DealDamageToEnemyHero { amount } => amount as f64 * 1.1,
                        CardEffect::DamageByArmor => (me.hero.armor as f64).max(2.0) * 1.1,
                        CardEffect::EvolveMinion { .. } => {
                            if me.board.is_empty() { 2.0 } else { 4.5 }
                        }
                        CardEffect::RestoreHealth { amount }
                        | CardEffect::RestoreHeroHealth { amount }
                        | CardEffect::RestoreAllFriendly { amount } => {
                            if low_hp { amount as f64 * 1.5 } else { 0.5 }
                        }
                        CardEffect::DrawCards { count, .. } => count as f64 * 2.5,
                        CardEffect::InflictStatus { scope, .. } => match scope {
                            StatusTargetScope::AllEnemyMinions => if opp_wide { 5.0 } else { 2.0 },
                            _ => if opp.board.is_empty() { 1.5 } else { 3.5 },
                        },
                        _ => 1.0,
                    };
                }
                s
            }
            None => 0.0,
        };

        if score > best_score {
            best_score = score;
            best_action = va.action.clone();
        }
    }

    best_action
}

// ============================================================================
// Lethal & 2x Type-Burst Search
// ============================================================================

#[derive(Debug, Clone)]
struct ReadyAttacker {
    target_ref: TargetRef,
    attack: i32,
    remaining_attacks: u8,
    pokemon_type: PokemonType,
    rush_only: bool,
    poisonous: bool,
    is_hero: bool,
}

fn collect_ready_attackers(engine: &GameEngine, player_id: PlayerId) -> Vec<ReadyAttacker> {
    let me = engine.state.player(player_id);
    let mut attackers = Vec::new();

    for m in &me.board {
        if m.attack <= 0 || m.frozen || m.is_asleep() {
            continue;
        }
        let max_atk = m.max_attacks_per_turn();
        if m.attacks_this_turn >= max_atk {
            continue;
        }
        let rush_only = if !m.summoning_sick || (!m.silenced && m.has_keyword(Keyword::Charge)) {
            false
        } else if !m.silenced && m.has_keyword(Keyword::Rush) {
            true
        } else {
            continue;
        };
        attackers.push(ReadyAttacker {
            target_ref: TargetRef::Minion(m.entity_id),
            attack: m.attack,
            remaining_attacks: max_atk - m.attacks_this_turn,
            pokemon_type: m.pokemon_type,
            rush_only,
            poisonous: !m.silenced && m.has_keyword(Keyword::Poisonous),
            is_hero: false,
        });
    }

    if !me.hero.frozen {
        let (w_atk, atk_type, max_atk, dur_limit, poisonous) = match &me.hero.weapon {
            Some(w) if w.durability > 0 => {
                let m = if w.keywords.contains(&Keyword::Windfury) { 2 } else { 1 };
                (
                    w.attack.max(0),
                    w.pokemon_type,
                    m,
                    w.durability as u8,
                    w.keywords.contains(&Keyword::Poisonous),
                )
            }
            _ => (0, me.hero.primary_type, 1, 1, false),
        };
        let total_atk = w_atk + me.hero.temp_attack.max(0);
        if total_atk > 0 && me.hero.attacks_this_turn < max_atk {
            let rem = (max_atk - me.hero.attacks_this_turn).min(dur_limit);
            attackers.push(ReadyAttacker {
                target_ref: TargetRef::Hero(player_id),
                attack: total_atk,
                remaining_attacks: rem,
                pokemon_type: atk_type,
                rush_only: false,
                poisonous,
                is_hero: true,
            });
        }
    }

    attackers
}

/// Computes exact direct damage an action deals to `TargetRef::Hero(opponent)`.
/// Heroes are defensively typeless (always x1), so Type Burst does not multiply face damage.
fn direct_hero_damage(
    engine: &GameEngine,
    player_id: PlayerId,
    action: &GameAction,
    _apply_type_eff: bool,
) -> i32 {
    let me = engine.state.player(player_id);
    let opp_id = player_id.opponent();

    match action {
        GameAction::Attack {
            attacker, defender, ..
        } => {
            if *defender != TargetRef::Hero(opp_id) {
                return 0;
            }
            match attacker {
                TargetRef::Minion(eid) => me
                    .board
                    .iter()
                    .find(|m| m.entity_id == *eid)
                    .map_or(0, |m| m.attack.max(0)),
                TargetRef::Hero(_) => {
                    let w_atk = me
                        .hero
                        .weapon
                        .as_ref()
                        .filter(|w| w.durability > 0)
                        .map_or(0, |w| w.attack.max(0));
                    w_atk + me.hero.temp_attack.max(0)
                }
            }
        }
        GameAction::UseHeroPower { target, .. } => {
            let hp_bonus =
                crate::modifiers::passive_hero_power_bonus_damage(&me.active_passives);
            match me.hero.class {
                HeroClass::Fire => 2 + hp_bonus,
                HeroClass::Esper if *target == Some(TargetRef::Hero(opp_id)) => 1 + hp_bonus,
                _ => 0,
            }
        }
        GameAction::PlayCard {
            hand_index,
            target,
            choose_one_index,
            ..
        } => {
            let Some(card) = me.hand.get(*hand_index) else {
                return 0;
            };
            let Some(def) = engine.card_def(&card.card_id) else {
                return 0;
            };
            let is_spell = def.kind == CardKind::Spell;
            let spell_dmg = if is_spell {
                total_spell_damage(&engine.state, player_id)
            } else {
                0
            };

            if let Some(effect) = engine.card_effect(&card.card_id) {
                let has_play_trigger = is_spell
                    || def.keywords.contains(&Keyword::Battlecry)
                    || def.keywords.contains(&Keyword::Combo)
                    || def.keywords.contains(&Keyword::ChooseOne);
                if !has_play_trigger {
                    return 0;
                }
                effect_hero_damage(
                    &effect,
                    *target,
                    opp_id,
                    spell_dmg,
                    me.cards_played_this_turn > 0,
                    choose_one_index.unwrap_or(0),
                )
            } else if is_spell && *target == Some(TargetRef::Hero(opp_id)) {
                def.attack.map_or(0, |base| (base + spell_dmg).max(0))
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn effect_hero_damage(
    effect: &CardEffect,
    target: Option<TargetRef>,
    opp_id: PlayerId,
    spell_dmg: i32,
    combo_active: bool,
    choose_one_idx: usize,
) -> i32 {
    match effect {
        CardEffect::DealDamage { amount, .. } => {
            if target.is_none() || target == Some(TargetRef::Hero(opp_id)) {
                (*amount + spell_dmg).max(0)
            } else {
                0
            }
        }
        CardEffect::DealDamageToEnemyHero { amount } => (*amount + spell_dmg).max(0),
        CardEffect::DealDamageAoe {
            amount,
            include_hero: true,
            ..
        } => (*amount + spell_dmg).max(0),
        CardEffect::Combo { base, bonus } => {
            if combo_active {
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
                    return effect_hero_damage(
                        &combined,
                        target,
                        opp_id,
                        spell_dmg,
                        combo_active,
                        choose_one_idx,
                    );
                }
            }
            let mut dmg = effect_hero_damage(
                base,
                target,
                opp_id,
                spell_dmg,
                combo_active,
                choose_one_idx,
            );
            if combo_active {
                dmg += effect_hero_damage(
                    bonus,
                    target,
                    opp_id,
                    spell_dmg,
                    combo_active,
                    choose_one_idx,
                );
            }
            dmg
        }
        CardEffect::ChooseOne { option_a, option_b } => {
            let chosen = if choose_one_idx == 1 {
                option_b
            } else {
                option_a
            };
            effect_hero_damage(
                chosen,
                target,
                opp_id,
                spell_dmg,
                combo_active,
                choose_one_idx,
            )
        }
        CardEffect::Compound(list) => list
            .iter()
            .map(|e| {
                effect_hero_damage(
                    e,
                    target,
                    opp_id,
                    spell_dmg,
                    combo_active,
                    choose_one_idx,
                )
            })
            .sum(),
        _ => 0,
    }
}

/// Computes maximum face damage achievable from ready non-rush attackers.
/// Heroes are defensively typeless (x1), so burst bonus on face is always 0.
fn max_board_face_damage(
    attackers: &[ReadyAttacker],
    _opp_hero_type: PokemonType,
    _charges: usize,
    skip_attacker: Option<TargetRef>,
) -> (i32, i32) {
    let mut normal_dmg = 0;

    for a in attackers {
        if a.rush_only || Some(a.target_ref) == skip_attacker {
            continue;
        }
        normal_dmg += a.attack * a.remaining_attacks as i32;
    }

    (normal_dmg, 0)
}

/// Computes maximum immediate face damage from currently affordable hand/hero-power actions
/// (one greedily chosen mana-feasible set) for lethal estimation.
fn hand_and_hp_face_potential(
    engine: &GameEngine,
    player_id: PlayerId,
    candidates: &[ValidAction],
    extra_mana_reserved: u8,
) -> (i32, Vec<(i32, GameAction, bool)>) {
    let me = engine.state.player(player_id);
    let mut avail_mana = me.mana.saturating_sub(extra_mana_reserved);
    let mut items: Vec<(u8, i32, i32, GameAction, bool)> = Vec::new();
    let mut seen_hand: HashSet<usize> = HashSet::new();
    let mut seen_hp = false;

    for va in candidates {
        match &va.action {
            GameAction::PlayCard { hand_index, .. } => {
                if seen_hand.contains(hand_index) {
                    continue;
                }
                let Some(card) = me.hand.get(*hand_index) else {
                    continue;
                };
                if card.cost > avail_mana {
                    continue;
                }
                let base_dmg = direct_hero_damage(engine, player_id, &va.action, false);

                // Also count Charge minions played from hand (if board has space).
                let mut charge_dmg = 0;
                if let Some(def) = engine.card_def(&card.card_id) {
                    if def.kind == CardKind::Minion
                        && me.board.len() < MAX_BOARD_SIZE
                        && def.keywords.contains(&Keyword::Charge)
                    {
                        let atk = def.attack.unwrap_or(0).max(0);
                        let mult = if def.keywords.contains(&Keyword::Windfury) {
                            2
                        } else {
                            1
                        };
                        charge_dmg = atk * mult;
                    }
                }

                let total_base = base_dmg + charge_dmg;
                if total_base > 0 {
                    seen_hand.insert(*hand_index);
                    items.push((card.cost, total_base, 0, va.action.clone(), false));
                }
            }
            GameAction::UseHeroPower { .. } => {
                if seen_hp || avail_mana < HERO_POWER_COST {
                    continue;
                }
                let base_dmg = direct_hero_damage(engine, player_id, &va.action, false);
                if base_dmg > 0 {
                    seen_hp = true;
                    items.push((HERO_POWER_COST, base_dmg, 0, va.action.clone(), false));
                }
            }
            _ => {}
        }
    }

    // Sort by damage-per-mana descending.
    items.sort_by(|a, b| {
        let eff_a = (a.1 as f64) / (a.0 as f64 + 0.5);
        let eff_b = (b.1 as f64) / (b.0 as f64 + 0.5);
        eff_b
            .partial_cmp(&eff_a)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut total_normal = 0;
    let mut chosen = Vec::new();
    for (cost, dmg, bonus, action, can_burst) in items {
        if cost <= avail_mana {
            avail_mana -= cost;
            total_normal += dmg;
            chosen.push((bonus, action, can_burst));
        }
    }
    (total_normal, chosen)
}

/// Searches for a guaranteed lethal sequence on the current turn (including 2x Type Effectiveness
/// bursts and clearing blocking Taunts).
fn find_lethal_action(
    engine: &GameEngine,
    player_id: PlayerId,
    candidates: &[ValidAction],
) -> Option<GameAction> {
    let me = engine.state.player(player_id);
    let opp_id = player_id.opponent();
    let opp = engine.state.player(opp_id);
    let enemy_ehp = opp.hero.hp + opp.hero.armor as i32;
    if enemy_ehp <= 0 {
        return None;
    }

    let charges = me.hero.type_burst_charges as usize;

    // 1. Immediate single-action lethal WITHOUT Type Burst first.
    for va in candidates {
        if direct_hero_damage(engine, player_id, &va.action, false) >= enemy_ehp {
            return Some(va.action.clone());
        }
    }

    // 2. Immediate single-action lethal WITH Type Burst (x2).
    if charges > 0 {
        for va in candidates {
            if va.can_apply_type_effectiveness
                && direct_hero_damage(engine, player_id, &va.action, true) >= enemy_ehp
            {
                return Some(with_type_effectiveness(&va.action, true));
            }
        }
    }

    let attackers = collect_ready_attackers(engine, player_id);
    let has_taunt = board_has_active_taunt(&opp.board);

    // 3. Multi-action face lethal when no enemy Taunts block face attacks.
    if !has_taunt {
        let (board_normal, _) = max_board_face_damage(&attackers, opp.hero.primary_type, 0, None);
        let (hand_normal, hand_actions) = hand_and_hp_face_potential(engine, player_id, candidates, 0);

        let total_normal = board_normal + hand_normal;
        if total_normal >= enemy_ehp {
            // Execute the highest-damage direct face action (attack, spell, or hero power).
            let mut best_face: Option<(i32, GameAction)> = None;
            for va in candidates {
                let dmg = direct_hero_damage(engine, player_id, &va.action, false);
                if dmg > 0 && best_face.as_ref().map(|(d, _)| dmg > *d).unwrap_or(true) {
                    best_face = Some((dmg, va.action.clone()));
                }
            }
            if let Some((_, act)) = best_face {
                return Some(act);
            }
            // Or play a Charge minion from hand that contributes to lethal.
            if let Some((_, act, _)) = hand_actions.first() {
                return Some(act.clone());
            }
        }
        return None;
    }

    // 4. Taunt-clearing lethal search: if enemy has 1 active Taunt, check if clearing it
    //    leaves enough remaining face damage (including remaining Type Burst charges) for lethal.
    let taunts: Vec<&MinionInstance> = opp
        .board
        .iter()
        .filter(|m| has_active_taunt(m))
        .collect();

    if taunts.len() == 1 {
        let taunt = taunts[0];
        let taunt_ref = TargetRef::Minion(taunt.entity_id);

        // 4a. Check if a Silence or Destroy card removes the Taunt and remaining face damage is lethal.
        for va in candidates {
            if let GameAction::PlayCard {
                hand_index, target, ..
            } = &va.action
            {
                let Some(card) = me.hand.get(*hand_index) else {
                    continue;
                };
                let Some(effect) = engine.card_effect(&card.card_id) else {
                    continue;
                };
                let removes_taunt = match effect {
                    CardEffect::DestroyTargetMinion => {
                        *target == Some(taunt_ref)
                            || (target.is_none()
                                && opp
                                    .board
                                    .iter()
                                    .max_by_key(|m| m.attack)
                                    .map(|m| m.entity_id == taunt.entity_id)
                                    .unwrap_or(false))
                    }
                    CardEffect::DestroyDamagedMinion => {
                        taunt.health < taunt.max_health && *target == Some(taunt_ref)
                    }
                    CardEffect::DestroyMinionWithMinAttack { min_attack } => {
                        taunt.attack >= min_attack && *target == Some(taunt_ref)
                    }
                    CardEffect::BounceToHand => *target == Some(taunt_ref),
                    CardEffect::SilenceTarget => {
                        *target == Some(taunt_ref)
                            || (target.is_none()
                                && opp
                                    .board
                                    .first()
                                    .map(|m| m.entity_id == taunt.entity_id)
                                    .unwrap_or(false))
                    }
                    _ => false,
                };
                if removes_taunt {
                    let (b_norm, b_burst) =
                        max_board_face_damage(&attackers, opp.hero.primary_type, charges, None);
                    let (h_norm, _) =
                        hand_and_hp_face_potential(engine, player_id, candidates, card.cost);
                    if b_norm + b_burst + h_norm >= enemy_ehp {
                        return Some(va.action.clone());
                    }
                }
            }
        }

        // 4b. Check if a single attacker (normal, Poisonous, or SuperEffective x2 Type Burst)
        //     kills the Taunt AND remaining attackers/hand still have lethal!
        let mut best_clear: Option<(bool, i32, GameAction)> = None; // (uses_burst, attacker_atk, action)
        for a in &attackers {
            let Some(va) = candidates.iter().find(|va| {
                matches!(
                    va.action,
                    GameAction::Attack {
                        attacker,
                        defender,
                        ..
                    } if attacker == a.target_ref && defender == taunt_ref
                )
            }) else {
                continue;
            };

            // Avoid suiciding hero into Taunt.
            if a.is_hero && taunt.attack >= me.hero.hp + me.hero.armor as i32 {
                continue;
            }

            let inverted = engine.state.inverse_type_turns > 0;
            let normal_resolved = resolve_damage_for_target(
                &engine.state,
                Some(player_id),
                taunt_ref,
                a.attack,
                0,
                a.pokemon_type,
                false,
                false,
            );
            let burst_resolved = resolve_damage_for_target(
                &engine.state,
                Some(player_id),
                taunt_ref,
                a.attack,
                0,
                a.pokemon_type,
                true,
                false,
            );
            let kills_normal = !taunt.divine_shield
                && (normal_resolved.raw_damage >= taunt.health
                    || (a.poisonous && normal_resolved.raw_damage >= 1));
            let kills_burst = !kills_normal
                && charges > 0
                && va.can_apply_type_effectiveness
                && !taunt.divine_shield
                && !taunt.type_guard
                && !board_negates_weakness(&engine.state, opp_id)
                && effective_matchup(a.pokemon_type, taunt.pokemon_type, inverted)
                    == Effectiveness::SuperEffective
                && burst_resolved.raw_damage >= taunt.health;

            if !kills_normal && !kills_burst {
                continue;
            }

            let rem_charges = if kills_burst {
                charges.saturating_sub(1)
            } else {
                charges
            };
            // Account for remaining attacks if the clearing attacker has Windfury and survives!
            let mut rem_attackers = attackers.clone();
            for ra in &mut rem_attackers {
                if ra.target_ref == a.target_ref {
                    ra.remaining_attacks = ra.remaining_attacks.saturating_sub(1);
                }
            }
            let (b_norm, b_burst) =
                max_board_face_damage(&rem_attackers, opp.hero.primary_type, rem_charges, None);
            let (h_norm, _) = hand_and_hp_face_potential(engine, player_id, candidates, 0);

            if b_norm + b_burst + h_norm >= enemy_ehp {
                let act = if kills_burst {
                    with_type_effectiveness(&va.action, true)
                } else {
                    va.action.clone()
                };
                // Prefer not using burst, and using the lowest-attack / rush-only minion to clear Taunt.
                let better = match &best_clear {
                    None => true,
                    Some((prev_burst, prev_atk, _)) => {
                        (!kills_burst && *prev_burst)
                            || (kills_burst == *prev_burst && a.attack < *prev_atk)
                    }
                };
                if better {
                    best_clear = Some((kills_burst, a.attack, act));
                }
            }
        }
        if let Some((_, _, act)) = best_clear {
            return Some(act);
        }
    }

    None
}

// ============================================================================
// Tactical Heuristic Action Scoring
// ============================================================================

fn minion_threat_value(m: &MinionInstance) -> f64 {
    let mut v = m.attack.max(0) as f64 * 2.1 + m.health.max(0) as f64 * 1.3 + 1.5;
    if !m.silenced {
        v += ability_value(&m.card_id);
        if has_active_taunt(m) {
            v += 2.5;
        }
        if m.divine_shield {
            v += 2.5 + m.attack.max(0) as f64 * 0.5;
        }
        if m.has_keyword(Keyword::Poisonous) {
            v += 3.5;
        }
        if m.has_keyword(Keyword::Windfury) {
            v += m.attack.max(0) as f64 * 1.5;
        }
        if m.has_keyword(Keyword::Lifesteal) {
            v += 2.0;
        }
        if m.spell_damage > 0 {
            v += m.spell_damage as f64 * 2.2;
        }
    }
    if m.is_asleep() {
        v *= 0.45;
    } else if m.is_paralyzed() {
        v *= 0.78;
    } else if m.is_toxic() {
        v *= 0.82;
    } else if m.is_burned() {
        v *= 0.88;
    }
    if m.is_confused() {
        v *= 0.82;
    }
    v
}

/// Evaluates whether activating `apply_type_effectiveness: true` on `action` is strictly
/// worthwhile (minion targets only; returns `None` if guarded, aura-blocked, or not Super Effective).
fn score_type_burst_variant(
    engine: &GameEngine,
    player_id: PlayerId,
    action: &GameAction,
) -> Option<f64> {
    let me = engine.state.player(player_id);
    if me.hero.type_burst_charges == 0 {
        return None;
    }
    let opp_id = player_id.opponent();
    let opp = engine.state.player(opp_id);
    if board_negates_weakness(&engine.state, opp_id) {
        return None;
    }
    let charges = me.hero.type_burst_charges;
    let inverted = engine.state.inverse_type_turns > 0;

    match action {
        GameAction::Attack {
            attacker, defender, ..
        } => {
            let TargetRef::Minion(def_eid) = *defender else {
                return None;
            };
            let (atk, atk_type, atk_poisonous) = match attacker {
                TargetRef::Minion(eid) => {
                    let m = me.board.iter().find(|m| m.entity_id == *eid)?;
                    (m.attack, m.pokemon_type, !m.silenced && m.has_keyword(Keyword::Poisonous))
                }
                TargetRef::Hero(_) => {
                    let (w_atk, t, pois) = match me.hero.weapon.as_ref().filter(|w| w.durability > 0)
                    {
                        Some(w) => (w.attack, w.pokemon_type, w.keywords.contains(&Keyword::Poisonous)),
                        None => (0, me.hero.primary_type, false),
                    };
                    (w_atk + me.hero.temp_attack.max(0), t, pois)
                }
            };
            let def = opp.board.iter().find(|m| m.entity_id == def_eid)?;
            if def.type_guard || def.divine_shield || atk >= def.health || atk_poisonous {
                return None;
            }
            if effective_matchup(atk_type, def.pokemon_type, inverted)
                != Effectiveness::SuperEffective
            {
                return None;
            }
            if atk * 2 < def.health {
                return None;
            }
            let is_big_taunt = has_active_taunt(def) && def.health >= 4;
            let is_high_threat = minion_threat_value(def) >= 12.0;
            if !is_big_taunt && !is_high_threat {
                return None;
            }
            let charge_cost = if charges >= 2 { 4.5 } else { 7.5 };
            let score = score_action(engine, player_id, action, true) - charge_cost;
            Some(score)
        }
        GameAction::UseHeroPower { target, .. } => {
            if me.hero.class != HeroClass::Esper {
                return None;
            }
            let TargetRef::Minion(def_eid) = (*target)? else {
                return None;
            };
            let def = opp.board.iter().find(|m| m.entity_id == def_eid)?;
            if def.type_guard
                || def.divine_shield
                || effective_matchup(me.hero.primary_type, def.pokemon_type, inverted)
                    != Effectiveness::SuperEffective
            {
                return None;
            }
            if def.health == 2 && (has_active_taunt(def) || def.attack >= 4) {
                let charge_cost = if charges >= 2 { 5.0 } else { 9.0 };
                return Some(score_action(engine, player_id, action, true) - charge_cost);
            }
            None
        }
        GameAction::PlayCard {
            hand_index, target, ..
        } => {
            let card = me.hand.get(*hand_index)?;
            let def = engine.card_def(&card.card_id)?;
            let TargetRef::Minion(def_eid) = (*target)? else {
                return None;
            };
            let enemy_m = opp.board.iter().find(|m| m.entity_id == def_eid)?;
            if enemy_m.type_guard || enemy_m.divine_shield {
                return None;
            }
            let def_type = target_pokemon_type(&engine.state, TargetRef::Minion(def_eid))?;
            if effective_matchup(def.pokemon_type, def_type, inverted)
                != Effectiveness::SuperEffective
            {
                return None;
            }
            if has_active_taunt(enemy_m) || minion_threat_value(enemy_m) >= 12.0 {
                let charge_cost = if charges >= 2 { 4.5 } else { 8.0 };
                return Some(score_action(engine, player_id, action, true) - charge_cost);
            }
            None
        }
        _ => None,
    }
}

/// Evaluates whether spending 1 Type Energy charge on defensive Type Guard is worthwhile.
fn score_type_guard(engine: &GameEngine, player_id: PlayerId, target: TargetRef) -> f64 {
    let TargetRef::Minion(eid) = target else {
        return -100.0;
    };
    let me = engine.state.player(player_id);
    let opp = engine.state.player(player_id.opponent());
    let Some(m) = me.board.iter().find(|m| m.entity_id == eid) else {
        return -100.0;
    };
    if m.type_guard || me.hero.type_burst_charges == 0 {
        return -100.0;
    }

    let val = minion_threat_value(m);
    if val < 9.0 && !(has_active_taunt(m) && m.health >= 4) {
        return -5.0;
    }

    let mut benefit = 0.0;
    let opp_has_burst = opp.hero.type_burst_charges > 0;
    let opp_type = opp.hero.primary_type;
    let inverted = engine.state.inverse_type_turns > 0;

    if opp_has_burst && effective_matchup(opp_type, m.pokemon_type, inverted) == Effectiveness::SuperEffective {
        benefit += 5.0;
    }
    for foe in &opp.board {
        let eff = effective_matchup(foe.pokemon_type, m.pokemon_type, inverted);
        match eff {
            Effectiveness::Immune => benefit += 6.0,
            Effectiveness::NotVeryEffective => benefit += 3.5,
            Effectiveness::SuperEffective if opp_has_burst => benefit += 4.5,
            _ => benefit += 1.0,
        }
    }
    if has_active_taunt(m) && m.health >= 5 {
        benefit += 2.5;
    }

    let charge_cost = if me.hero.type_burst_charges >= 2 { 6.5 } else { 9.5 };
    benefit - charge_cost
}

fn score_action(
    engine: &GameEngine,
    player_id: PlayerId,
    action: &GameAction,
    apply_type_eff: bool,
) -> f64 {
    match action {
        GameAction::EndTurn { .. } => 0.0,
        GameAction::Attack {
            attacker, defender, ..
        } => score_attack(engine, player_id, *attacker, *defender, apply_type_eff),
        GameAction::PlayCard {
            hand_index,
            target,
            choose_one_index,
            ..
        } => {
            score_play_card(
                engine,
                player_id,
                *hand_index,
                *target,
                *choose_one_index,
                apply_type_eff,
            ) + answered_ability_value(engine, player_id, *hand_index, None)
        }
        GameAction::Evolve { hand_index, onto, target, choose_one_index, .. } => {
            let me = engine.state.player(player_id);
            let (Some(card), Some(before)) =
                (me.hand.get(*hand_index), me.board.iter().find(|m| m.entity_id == *onto))
            else {
                return -100.0;
            };
            let saved = f64::from(card.cost - engine.evolve_cost(card, before));
            let healed = f64::from(before.max_health - before.health) * 0.8;
            let ready = if before.summoning_sick {
                0.0
            } else {
                engine.card_def(&card.card_id).and_then(|def| def.attack).unwrap_or(0) as f64 * 0.8
            };
            // The earlier stage leaves the board, but its buffs stay on the new one.
            let given_up = engine.card_def(&before.card_id).map_or(0.0, |def| {
                def.attack.unwrap_or(0) as f64 * 1.3 + def.health.unwrap_or(0) as f64 * 1.1
            });
            score_play_card(
                engine,
                player_id,
                *hand_index,
                *target,
                *choose_one_index,
                apply_type_eff,
            ) + 2.4
                + saved * 1.45
                + ready
                + healed
                - given_up
                + answered_ability_value(engine, player_id, *hand_index, Some(*onto))
        }
        GameAction::UseHeroPower { target, .. } => {
            score_hero_power(engine, player_id, *target, apply_type_eff)
        }
        GameAction::ActivateTypeGuard { target, .. } => score_type_guard(engine, player_id, *target),
        _ => -100.0,
    }
}

fn score_attack(
    engine: &GameEngine,
    player_id: PlayerId,
    attacker: TargetRef,
    defender: TargetRef,
    apply_type_eff: bool,
) -> f64 {
    let me = engine.state.player(player_id);
    let opp_id = player_id.opponent();
    let opp = engine.state.player(opp_id);
    let opp_ehp = opp.hero.hp + opp.hero.armor as i32;
    let my_ehp = me.hero.hp + me.hero.armor as i32;

    match (attacker, defender) {
        (TargetRef::Minion(atk_eid), TargetRef::Hero(h_pid)) if h_pid == opp_id => {
            let Some(m) = me.board.iter().find(|m| m.entity_id == atk_eid) else {
                return -100.0;
            };
            let dmg = m.attack.max(0);
            let mut s = dmg as f64 * 1.9 + 1.0;
            if opp_ehp <= 15 {
                s += dmg as f64 * 0.7;
            }
            if !m.silenced && m.has_keyword(Keyword::Lifesteal) && me.hero.hp < me.hero.max_hp {
                s += (me.hero.max_hp - me.hero.hp).min(dmg) as f64 * 0.8;
            }
            // Slightly prefer keeping a fragile stealthed minion hidden unless dealing good damage.
            if m.stealth && m.attack <= 2 && opp_ehp > 12 {
                s -= 1.5;
            }
            s
        }
        (TargetRef::Minion(atk_eid), TargetRef::Minion(def_eid)) => {
            let Some(atk_m) = me.board.iter().find(|m| m.entity_id == atk_eid) else {
                return -100.0;
            };
            let Some(def_m) = opp.board.iter().find(|m| m.entity_id == def_eid) else {
                return -100.0;
            };

            let dmg = resolve_damage_for_target(
                &engine.state,
                Some(player_id),
                TargetRef::Minion(def_eid),
                atk_m.attack,
                0,
                atk_m.pokemon_type,
                apply_type_eff,
                false,
            )
            .raw_damage;
            let atk_poisonous = !atk_m.silenced && atk_m.has_keyword(Keyword::Poisonous);
            let atk_lifesteal = !atk_m.silenced && atk_m.has_keyword(Keyword::Lifesteal);
            let def_poisonous = !def_m.silenced && def_m.has_keyword(Keyword::Poisonous);

            let pops_def_shield = def_m.divine_shield && dmg >= 1;
            let kills_def = !def_m.divine_shield && (dmg >= def_m.health || (atk_poisonous && dmg >= 1));

            let pops_atk_shield = atk_m.divine_shield && def_m.attack >= 1;
            let kills_atk = !atk_m.divine_shield
                && (def_m.attack >= atk_m.health || (def_poisonous && def_m.attack >= 1));

            let def_val = minion_threat_value(def_m);
            let atk_val = minion_threat_value(atk_m);

            let mut score = 0.0;

            if kills_def {
                score += def_val + 2.5;
                // Bonus for clean kill without huge overkill.
                let overkill = (dmg - def_m.health).max(0) as f64;
                score -= overkill * 0.25;
            } else if pops_def_shield {
                // Popping Divine Shield with a small minion is great; with a huge minion is wasteful.
                score += 4.5 - atk_m.attack as f64 * 0.6;
            } else {
                // Chip damage on a Taunt or big minion.
                score += dmg as f64 * 0.8;
                if has_active_taunt(def_m) {
                    score += 1.5;
                }
            }

            if kills_atk {
                score -= atk_val;
            } else if pops_atk_shield {
                score -= 2.0;
            } else {
                score -= def_m.attack as f64 * 0.55;
            }

            // Free trade (kill enemy and survive) gets a decisive tactical bonus!
            if kills_def && !kills_atk {
                score += 4.0;
            }

            // Lifesteal healing value when damaged (only if damage wasn't absorbed by Divine Shield).
            if atk_lifesteal && !def_m.divine_shield && dmg > 0 && me.hero.hp < me.hero.max_hp {
                score += (me.hero.max_hp - me.hero.hp).min(dmg) as f64 * 0.8;
            }

            // Rush minions on turn played can ONLY hit minions, so even a neutral trade is better than wasting tempo.
            if atk_m.summoning_sick && !atk_m.silenced && atk_m.has_keyword(Keyword::Rush) {
                score += 1.5;
            }

            score
        }
        (TargetRef::Hero(_), TargetRef::Hero(h_pid)) if h_pid == opp_id => {
            let (w_atk, lifesteal) = match &me.hero.weapon {
                Some(w) if w.durability > 0 => (w.attack.max(0), w.keywords.contains(&Keyword::Lifesteal)),
                _ => (0, false),
            };
            let dmg = w_atk + me.hero.temp_attack.max(0);
            if dmg <= 0 {
                return -100.0;
            }
            let mut s = dmg as f64 * 1.6 + 0.8;
            if lifesteal && me.hero.hp < me.hero.max_hp {
                s += (me.hero.max_hp - me.hero.hp).min(dmg) as f64 * 0.8;
            }
            s
        }
        (TargetRef::Hero(_), TargetRef::Minion(def_eid)) => {
            let (w_atk, atk_type, lifesteal) = match &me.hero.weapon {
                Some(w) if w.durability > 0 => (
                    w.attack.max(0),
                    w.pokemon_type,
                    w.keywords.contains(&Keyword::Lifesteal),
                ),
                _ => (0, me.hero.primary_type, false),
            };
            let total_atk = w_atk + me.hero.temp_attack.max(0);
            if total_atk <= 0 {
                return -100.0;
            }
            let Some(def_m) = opp.board.iter().find(|m| m.entity_id == def_eid) else {
                return -100.0;
            };
            // Never suicide hero into a minion!
            if def_m.attack >= my_ehp {
                return -500.0;
            }
            let dmg = resolve_damage_for_target(
                &engine.state,
                Some(player_id),
                TargetRef::Minion(def_eid),
                total_atk,
                0,
                atk_type,
                apply_type_eff,
                false,
            )
            .raw_damage;
            let kills_def = !def_m.divine_shield && dmg >= def_m.health;
            let mut score = if kills_def {
                minion_threat_value(def_m) + 2.0
            } else if def_m.divine_shield && dmg >= 1 {
                2.5
            } else {
                dmg as f64 * 0.5
            };
            // Account for face damage taken by hero.
            let hp_weight = if my_ehp <= 12 { 1.8 } else { 0.85 };
            score -= def_m.attack as f64 * hp_weight;
            if lifesteal && !def_m.divine_shield && dmg > 0 {
                score += (me.hero.max_hp - me.hero.hp).min(dmg) as f64 * 0.8;
            }
            score
        }
        _ => -100.0,
    }
}

/// What an ongoing ability is worth while its minion stays on the board.
fn ability_value(card_id: &str) -> f64 {
    let entry = CardDatabase::standard_core().get(card_id);
    entry.and_then(|entry| entry.trigger.as_ref()).map_or(0.0, |trigger| match trigger.on {
        TriggerEvent::EndOfYourTurn => 4.0,
        TriggerEvent::YouCastSpell | TriggerEvent::YouPlay(_) => 3.0,
        TriggerEvent::ThisTakesDamage | TriggerEvent::FriendlyDies => 2.5,
        TriggerEvent::YouEvolve => 2.0,
    })
}

/// Bonus for playing a card that sets off abilities already on the board or meets its own condition.
fn answered_ability_value(
    engine: &GameEngine,
    player_id: PlayerId,
    hand_index: usize,
    onto: Option<EntityId>,
) -> f64 {
    let me = engine.state.player(player_id);
    let Some(def) = me.hand.get(hand_index).and_then(|card| engine.card_def(&card.card_id)) else {
        return 0.0;
    };
    let others = || me.board.iter().filter(|m| Some(m.entity_id) != onto);
    let answered = others()
        .filter(|m| !m.silenced && !m.is_asleep() && m.health > 0)
        .filter_map(|m| engine.card_trigger(&m.card_id))
        .filter(|trigger| match trigger.on {
            TriggerEvent::YouCastSpell => matches!(def.kind, CardKind::Spell | CardKind::Secret),
            TriggerEvent::YouPlay(kind) => {
                def.kind == CardKind::Minion && def.pokemon_type == kind
            }
            TriggerEvent::YouEvolve => onto.is_some(),
            _ => false,
        })
        .count();
    let synergy = engine.card_synergy(&def.id).map_or(0.0, |synergy| {
        if others().any(|m| m.pokemon_type == synergy.pokemon_type) {
            4.0
        } else {
            -2.0
        }
    });
    ability_value(&def.id) + answered as f64 * 2.5 + synergy
}

#[allow(clippy::too_many_arguments)]
fn score_play_card(
    engine: &GameEngine,
    player_id: PlayerId,
    hand_index: usize,
    target: Option<TargetRef>,
    choose_one_index: Option<usize>,
    apply_type_eff: bool,
) -> f64 {
    let me = engine.state.player(player_id);
    let Some(card) = me.hand.get(hand_index) else {
        return -100.0;
    };
    let Some(def) = engine.card_def(&card.card_id) else {
        return -100.0;
    };

    // Special handling for The Coin: only spend Coin if +1 mana unlocks a card we couldn't play right now!
    if card.card_id == THE_COIN_CARD_ID {
        let unlocks_card = me.hand.iter().enumerate().any(|(i, c)| {
            i != hand_index
                && c.cost == me.mana + 1
                && engine
                    .card_def(&c.card_id)
                    .map(|d| d.kind != CardKind::Minion || me.board.len() < MAX_BOARD_SIZE)
                    .unwrap_or(true)
        });
        let unlocks_hp =
            !me.hero.hero_power_used && me.mana + 1 == HERO_POWER_COST && me.mana < HERO_POWER_COST;
        return if unlocks_card {
            16.0
        } else if unlocks_hp {
            2.5
        } else {
            -5.0
        };
    }

    let mana_fill_bonus = card.cost as f64 * 1.45
        + if card.cost == me.mana { 2.5 } else { 0.0 };
    let overload_penalty = def.overload as f64 * 0.7;

    let effect = engine.card_effect(&card.card_id);
    let combo_active = me.cards_played_this_turn > 0;
    let choose_idx = choose_one_index.unwrap_or(0);

    match def.kind {
        CardKind::Minion => {
            let atk = def.attack.unwrap_or(0) as f64;
            let hp = def.health.unwrap_or(1) as f64;
            let mut score = 4.0 + mana_fill_bonus + atk * 1.3 + hp * 1.1 - overload_penalty;

            let my_ehp = me.hero.hp + me.hero.armor as i32;
            for kw in &def.keywords {
                score += match kw {
                    Keyword::Taunt => if my_ehp <= 15 { 4.0 } else { 1.8 },
                    Keyword::DivineShield => 2.5,
                    Keyword::Charge => 2.5,
                    Keyword::Rush => {
                        if engine.state.player(player_id.opponent()).board.is_empty() {
                            0.5
                        } else {
                            3.0
                        }
                    }
                    Keyword::Lifesteal => if my_ehp <= 18 { 3.0 } else { 1.2 },
                    Keyword::Poisonous => 2.5,
                    Keyword::Windfury => atk * 0.9,
                    Keyword::SpellDamage => 1.5,
                    Keyword::Stealth => 1.2,
                    Keyword::Deathrattle => 1.5,
                    _ => 0.0,
                };
            }

            let has_play_trigger = def.keywords.contains(&Keyword::Battlecry)
                || def.keywords.contains(&Keyword::Combo)
                || def.keywords.contains(&Keyword::ChooseOne)
                || def.keywords.contains(&Keyword::Discover);
            if has_play_trigger {
                if let Some(eff) = &effect {
                    score += score_card_effect(
                        engine,
                        player_id,
                        def,
                        eff,
                        target,
                        false,
                        apply_type_eff,
                        combo_active,
                        choose_idx,
                    );
                }
            }

            // Slight preference to play a cheap enabler before a Combo card if both are affordable.
            if def.keywords.contains(&Keyword::Combo) && !combo_active {
                let has_cheaper_enabler = me.hand.iter().enumerate().any(|(i, c)| {
                    i != hand_index && c.cost + card.cost <= me.mana && c.cost <= card.cost
                });
                if has_cheaper_enabler {
                    score -= 4.0;
                }
            }

            score
        }
        CardKind::Weapon => {
            let atk = def.attack.unwrap_or(1) as f64;
            let dur = def.health.unwrap_or(1) as f64;
            // Don't overwrite a stronger or healthy existing weapon unnecessarily.
            if let Some(existing) = &me.hero.weapon {
                if existing.attack as f64 * existing.durability as f64 >= atk * dur {
                    return -4.0;
                }
            }
            let mut score = 4.5 + mana_fill_bonus + atk * dur * 0.9 - overload_penalty;
            if def.keywords.contains(&Keyword::Lifesteal) {
                score += 2.0;
            }
            score
        }
        CardKind::Secret => {
            if let Some(CardEffect::Secret { trigger, .. }) = &effect {
                let opp = engine.state.player(player_id.opponent());
                match trigger {
                    SecretTrigger::OnIncomingSuperEffective
                    | SecretTrigger::OnSuperEffectiveDamageTaken => {
                        if opp.hero.type_burst_charges == 0 {
                            return -8.0;
                        }
                        if me.board.is_empty() {
                            return -2.0;
                        }
                        let inverted = engine.state.inverse_type_turns > 0;
                        let vulnerable = me.board.iter().any(|m| {
                            effective_matchup(opp.hero.primary_type, m.pokemon_type, inverted)
                                == Effectiveness::SuperEffective
                                || opp.board.iter().any(|f| {
                                    effective_matchup(f.pokemon_type, m.pokemon_type, inverted)
                                        == Effectiveness::SuperEffective
                                })
                        });
                        if vulnerable {
                            5.5 + mana_fill_bonus * 0.5 - overload_penalty
                        } else {
                            2.5 + mana_fill_bonus * 0.4 - overload_penalty
                        }
                    }
                    _ => 5.0 + mana_fill_bonus - overload_penalty,
                }
            } else {
                5.0 + mana_fill_bonus - overload_penalty
            }
        }
        CardKind::Spell => {
            let eff_score = if let Some(eff) = &effect {
                score_card_effect(
                    engine,
                    player_id,
                    def,
                    eff,
                    target,
                    true,
                    apply_type_eff,
                    combo_active,
                    choose_idx,
                )
            } else if let (Some(base), Some(tgt)) = (def.attack, target) {
                score_damage_target(
                    engine,
                    player_id,
                    def.pokemon_type,
                    base,
                    total_spell_damage(&engine.state, player_id),
                    tgt,
                    apply_type_eff,
                )
            } else {
                0.0
            };

            if eff_score <= 0.0 {
                eff_score
            } else {
                eff_score + mana_fill_bonus * 0.4 - overload_penalty
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn score_card_effect(
    engine: &GameEngine,
    player_id: PlayerId,
    def: &CardDef,
    effect: &CardEffect,
    target: Option<TargetRef>,
    is_spell: bool,
    apply_type_eff: bool,
    combo_active: bool,
    choose_idx: usize,
) -> f64 {
    let me = engine.state.player(player_id);
    let opp_id = player_id.opponent();
    let opp = engine.state.player(opp_id);
    let spell_dmg = if is_spell {
        total_spell_damage(&engine.state, player_id)
    } else {
        0
    };

    match effect {
        CardEffect::Vanilla
        | CardEffect::Secret { .. }
        | CardEffect::CounterSpell
        | CardEffect::ExplosiveTrap { .. }
        | CardEffect::RedirectAttack => 0.0,
        CardEffect::DealDamage { amount, freeze } => {
            let tgt = target.unwrap_or(TargetRef::Hero(opp_id));
            let mut s = score_damage_target(
                engine,
                player_id,
                def.pokemon_type,
                *amount,
                spell_dmg,
                tgt,
                apply_type_eff,
            );
            if *freeze && s > 0.0 {
                s += 1.5;
            }
            s
        }
        CardEffect::DealDamageToMinion {
            amount,
            undamaged_only,
            draw_if_killed,
        } => {
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -10.0 } else { 0.0 };
            };
            let Some(m) = opp.board.iter().find(|m| m.entity_id == eid) else {
                return -200.0;
            };
            if *undamaged_only && m.health < m.max_health {
                return -20.0;
            }
            let mut s = score_damage_target(
                engine,
                player_id,
                def.pokemon_type,
                *amount,
                spell_dmg,
                TargetRef::Minion(eid),
                apply_type_eff,
            );
            if *draw_if_killed {
                let dmg = resolve_damage_for_target(
                    &engine.state,
                    Some(player_id),
                    TargetRef::Minion(eid),
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    apply_type_eff,
                    false,
                )
                .raw_damage;
                if !m.divine_shield && dmg >= m.health && me.hand.len() < MAX_HAND_SIZE {
                    s += 3.8;
                }
            }
            s
        }
        CardEffect::DamageByArmor => {
            let base = me.hero.armor as i32;
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -10.0 } else { 0.0 };
            };
            if base + spell_dmg <= 0 {
                return if is_spell { -8.0 } else { 0.0 };
            }
            score_damage_target(
                engine,
                player_id,
                def.pokemon_type,
                base,
                spell_dmg,
                TargetRef::Minion(eid),
                apply_type_eff,
            )
        }
        CardEffect::DealDamageToEnemyHero { amount } => {
            (*amount + spell_dmg).max(0) as f64 * 1.9
        }
        CardEffect::DealDamageAoe {
            amount,
            include_hero,
            freeze,
        } => {
            let mut s = 0.0;
            for m in &opp.board {
                let dmg = resolve_damage_for_target(
                    &engine.state,
                    Some(player_id),
                    TargetRef::Minion(m.entity_id),
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    apply_type_eff,
                    false,
                )
                .raw_damage;
                if m.divine_shield && dmg >= 1 {
                    s += 2.5;
                } else if dmg >= m.health {
                    s += minion_threat_value(m);
                } else {
                    s += dmg as f64 * 1.2;
                }
                if *freeze && !m.frozen {
                    s += m.attack as f64 * 0.5;
                }
            }
            if *include_hero {
                let dmg = (*amount + spell_dmg).max(0);
                s += dmg as f64 * 1.5;
            }
            if opp.board.is_empty() && !*include_hero {
                return -6.0;
            }
            s
        }
        CardEffect::DealDamageAllMinions { amount } => {
            if opp.board.is_empty() {
                return -8.0;
            }
            let mut net = 0.0;
            for m in &opp.board {
                let dmg = resolve_damage_for_target(
                    &engine.state,
                    Some(player_id),
                    TargetRef::Minion(m.entity_id),
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    apply_type_eff,
                    false,
                )
                .raw_damage;
                if !m.divine_shield && dmg >= m.health {
                    net += minion_threat_value(m);
                } else {
                    net += dmg as f64 * 1.1;
                }
            }
            for m in &me.board {
                let dmg = resolve_damage_for_target(
                    &engine.state,
                    Some(player_id),
                    TargetRef::Minion(m.entity_id),
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    apply_type_eff,
                    false,
                )
                .raw_damage;
                if !m.divine_shield && dmg >= m.health {
                    net -= minion_threat_value(m) * 1.1;
                } else {
                    net -= dmg as f64 * 0.9;
                }
            }
            net
        }
        CardEffect::RestoreHealth { amount } | CardEffect::RestoreHeroHealth { amount } => {
            let own_hero = TargetRef::Hero(player_id);
            let tgt = match effect {
                CardEffect::RestoreHealth { .. } => target.unwrap_or(own_hero),
                _ => own_hero,
            };
            match tgt {
                TargetRef::Hero(pid) if pid == player_id => {
                    let missing = (me.hero.max_hp - me.hero.hp).max(0);
                    let healed = missing.min(*amount);
                    if healed <= 0 {
                        return if is_spell { -5.0 } else { 0.0 };
                    }
                    let urgency = if me.hero.hp <= 14 { 1.6 } else { 0.8 };
                    healed as f64 * urgency
                }
                TargetRef::Minion(eid) => {
                    if let Some(m) = me.board.iter().find(|m| m.entity_id == eid) {
                        let healed = (m.max_health - m.health).max(0).min(*amount);
                        if healed <= 0 {
                            return if is_spell { -5.0 } else { 0.0 };
                        }
                        healed as f64 * 1.1
                    } else {
                        -20.0 // Never heal enemy minions!
                    }
                }
                _ => -20.0, // Never heal enemy hero!
            }
        }
        CardEffect::RestoreAllFriendly { amount } => {
            let mut total = (me.hero.max_hp - me.hero.hp).max(0).min(*amount) as f64 * 1.2;
            for m in &me.board {
                total += (m.max_health - m.health).max(0).min(*amount) as f64 * 1.1;
            }
            if total <= 0.0 && is_spell {
                -5.0
            } else {
                total
            }
        }
        CardEffect::GainArmor { amount } => {
            let urgency = if me.hero.hp <= 15 { 1.3 } else { 0.8 };
            *amount as f64 * urgency
        }
        CardEffect::DrawCards { count, self_damage } => {
            let my_ehp = me.hero.hp + me.hero.armor as i32;
            if *self_damage >= my_ehp {
                return -200.0;
            }
            if me.deck.is_empty() {
                return if is_spell { -15.0 } else { -4.0 };
            }
            let room = MAX_HAND_SIZE.saturating_sub(me.hand.len());
            let effective = (*count).min(room).min(me.deck.len());
            if effective == 0 && is_spell {
                return -6.0;
            }
            effective as f64 * 3.8 - *self_damage as f64 * 0.9
        }
        CardEffect::SummonToken { count, .. } => {
            let room = MAX_BOARD_SIZE.saturating_sub(me.board.len());
            let summoned = (*count).min(room);
            if summoned == 0 && is_spell {
                return -6.0;
            }
            summoned as f64 * 3.2
        }
        CardEffect::BuffMinion {
            attack,
            health,
            grant_keyword,
        } => {
            if me.board.is_empty() {
                return if is_spell { -8.0 } else { 0.0 };
            }
            if let Some(TargetRef::Minion(eid)) = target {
                if !me.board.iter().any(|m| m.entity_id == eid) {
                    return -25.0; // Never buff enemy minion!
                }
            }
            let kw_val = if grant_keyword.is_some() { 3.0 } else { 0.0 };
            (*attack as f64 * 1.6 + *health as f64 * 1.2 + kw_val).max(1.0)
        }
        CardEffect::BuffAllFriendly { attack, health } => {
            if me.board.is_empty() {
                return if is_spell { -8.0 } else { 0.0 };
            }
            me.board.len() as f64 * (*attack as f64 * 1.5 + *health as f64 * 1.1)
        }
        CardEffect::SilenceTarget => {
            if opp.board.is_empty() {
                return if is_spell { -8.0 } else { 0.0 };
            }
            let tgt_m = match target {
                Some(TargetRef::Minion(eid)) => opp.board.iter().find(|m| m.entity_id == eid),
                _ => opp.board.first(),
            };
            match tgt_m {
                Some(m) if !m.silenced => {
                    let mut val = 1.0;
                    if has_active_taunt(m) {
                        val += 4.0;
                    }
                    if m.divine_shield {
                        val += 3.0;
                    }
                    if m.has_keyword(Keyword::Poisonous)
                        || m.has_keyword(Keyword::Deathrattle)
                        || m.has_keyword(Keyword::Lifesteal)
                        || m.spell_damage > 0
                    {
                        val += 3.5;
                    }
                    val
                }
                _ => if is_spell { -6.0 } else { 0.0 },
            }
        }
        CardEffect::FreezeEnemies { all_enemies } => {
            if opp.board.is_empty() {
                return if is_spell { -5.0 } else { 0.0 };
            }
            if *all_enemies {
                opp.board
                    .iter()
                    .filter(|m| !m.frozen)
                    .map(|m| m.attack.max(1) as f64 * 1.2)
                    .sum()
            } else {
                opp.board
                    .iter()
                    .filter(|m| !m.frozen)
                    .map(|m| m.attack.max(1) as f64 * 1.1)
                    .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
                    .unwrap_or(0.0)
            }
        }
        CardEffect::InflictStatus { status, scope } => {
            if opp.board.is_empty() {
                return if is_spell { -4.0 } else { 0.0 };
            }
            let score_one = |m: &MinionInstance| -> f64 {
                if is_immune_to_status(m.pokemon_type, *status) {
                    return -0.5;
                }
                if *status != StatusKind::Confuse && m.has_primary_status() {
                    return 0.0;
                }
                if *status == StatusKind::Confuse && m.is_confused() {
                    return 0.2;
                }
                match status {
                    StatusKind::Burn => {
                        let atk_drop = if m.attack > 1 { (m.attack - 1).min(2) } else { 0 };
                        atk_drop as f64 * 1.6 + 1.8
                    }
                    StatusKind::Toxic => m.health.max(1) as f64 * 0.65 + 1.5,
                    StatusKind::Paralyze => {
                        let wf = if !m.silenced && m.has_keyword(Keyword::Windfury) {
                            2.5
                        } else {
                            0.0
                        };
                        m.attack.max(1) as f64 * 0.75 + 1.5 + wf
                    }
                    StatusKind::Sleep => {
                        let taunt_bonus = if has_active_taunt(m) { 3.5 } else { 0.0 };
                        m.attack.max(1) as f64 * 1.0 + 1.5 + taunt_bonus
                    }
                    StatusKind::Confuse => m.attack.max(1) as f64 * 0.8 + 1.6,
                    StatusKind::Freeze => m.attack.max(1) as f64 * 1.1,
                }
            };
            match scope {
                StatusTargetScope::TargetEnemyMinion => match target {
                    Some(TargetRef::Minion(eid)) => opp
                        .board
                        .iter()
                        .find(|m| m.entity_id == eid)
                        .map_or(0.0, score_one),
                    Some(TargetRef::Hero(_)) => 0.0,
                    None => opp
                        .board
                        .iter()
                        .map(score_one)
                        .fold(0.0_f64, f64::max),
                },
                StatusTargetScope::AllEnemyMinions => opp.board.iter().map(score_one).sum(),
                StatusTargetScope::RandomEnemyMinion => {
                    let vals: Vec<f64> = opp.board.iter().map(score_one).collect();
                    vals.iter().sum::<f64>() / vals.len().max(1) as f64
                }
            }
        }
        CardEffect::DestroyTargetMinion => {
            if opp.board.is_empty() {
                return if is_spell { -10.0 } else { 0.0 };
            }
            let tgt_m = match target {
                Some(TargetRef::Minion(eid)) => opp.board.iter().find(|m| m.entity_id == eid),
                _ => opp.board.iter().max_by_key(|m| m.attack),
            };
            match tgt_m {
                Some(m) => minion_threat_value(m) + 2.0,
                None => -20.0,
            }
        }
        CardEffect::DestroyDamagedMinion => {
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -10.0 } else { 0.0 };
            };
            match opp
                .board
                .iter()
                .find(|m| m.entity_id == eid && m.health < m.max_health)
            {
                Some(m) => minion_threat_value(m) + 2.0,
                None => -20.0,
            }
        }
        CardEffect::DestroyMinionWithMinAttack { min_attack } => {
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -10.0 } else { 0.0 };
            };
            match opp
                .board
                .iter()
                .find(|m| m.entity_id == eid && m.attack >= *min_attack)
            {
                Some(m) => minion_threat_value(m) + 2.5,
                None => -20.0,
            }
        }
        CardEffect::DestroyAllMinions => {
            if opp.board.is_empty() {
                return if is_spell { -12.0 } else { 0.0 };
            }
            let opp_val: f64 = opp.board.iter().map(minion_threat_value).sum();
            let my_val: f64 = me.board.iter().map(minion_threat_value).sum();
            opp_val - my_val * 1.15
        }
        CardEffect::BounceToHand => {
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -10.0 } else { 0.0 };
            };
            let Some(m) = opp.board.iter().find(|m| m.entity_id == eid) else {
                return -25.0;
            };
            let base_cost = engine.card_def(&m.card_id).map_or(2, |d| d.cost) as f64;
            let full_hand_bonus = if opp.hand.len() >= MAX_HAND_SIZE { 4.5 } else { 0.0 };
            minion_threat_value(m) * 0.75 + base_cost * 0.8 + full_hand_bonus
        }
        CardEffect::ReduceAttack { amount } => {
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -8.0 } else { 0.0 };
            };
            let Some(m) = opp.board.iter().find(|m| m.entity_id == eid) else {
                return -25.0;
            };
            let effective = m.attack.min(*amount).max(0);
            if effective == 0 {
                if is_spell { -6.0 } else { 0.0 }
            } else {
                effective as f64 * 1.9
            }
        }
        CardEffect::EquipWeapon { attack, durability } => *attack as f64 * *durability as f64 * 0.9,
        CardEffect::UpgradeWeapon {
            attack,
            durability,
            fallback_attack,
            fallback_durability,
        } => {
            if let Some(w) = &me.hero.weapon {
                let new_val = (w.attack + *attack) as f64 * (w.durability + *durability) as f64;
                let old_val = w.attack as f64 * w.durability as f64;
                (new_val - old_val) * 0.85
            } else {
                *fallback_attack as f64 * *fallback_durability as f64 * 0.9
            }
        }
        CardEffect::EvolveMinion {
            fallback_attack,
            fallback_health,
            fallback_draw,
        } => {
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -8.0 } else { 0.0 };
            };
            let Some(m) = me.board.iter().find(|m| m.entity_id == eid) else {
                return -25.0;
            };
            let base_dex = engine.card_def(&m.card_id).map(|d| d.dex_id);
            let can_evolve = base_dex.is_some_and(|dex| {
                CardDatabase::standard_core().collectible_cards().any(|c| {
                    c.def.kind == CardKind::Minion
                        && crate::mechanics::evolves_from(c.def.dex_id) == Some(dex)
                })
            });
            if can_evolve {
                let heal_val = (m.max_health - m.health).max(0) as f64 * 0.9;
                6.5 + heal_val
            } else {
                *fallback_attack as f64 * 1.5
                    + *fallback_health as f64 * 1.1
                    + *fallback_draw as f64 * 3.2
            }
        }
        CardEffect::GainTempMana { amount } => {
            let can_use = me.hand.len() > 1 && me.mana < 10;
            if can_use {
                *amount as f64 * 2.5
            } else {
                -4.0
            }
        }
        CardEffect::RampMana { amount } => {
            if me.max_mana < 10 {
                *amount as f64 * 5.0
            } else {
                -2.0
            }
        }
        CardEffect::DiscoverCard { .. } => {
            if me.hand.len() < MAX_HAND_SIZE {
                4.2
            } else {
                -2.0
            }
        }
        CardEffect::Combo { base, bonus } => {
            if combo_active {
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
                    return score_card_effect(
                        engine,
                        player_id,
                        def,
                        &combined,
                        target,
                        is_spell,
                        apply_type_eff,
                        combo_active,
                        choose_idx,
                    );
                }
            }
            let mut s = score_card_effect(
                engine,
                player_id,
                def,
                base,
                target,
                is_spell,
                apply_type_eff,
                combo_active,
                choose_idx,
            );
            if combo_active {
                s += score_card_effect(
                    engine,
                    player_id,
                    def,
                    bonus,
                    target,
                    is_spell,
                    apply_type_eff,
                    combo_active,
                    choose_idx,
                );
            }
            s
        }
        CardEffect::ChooseOne { option_a, option_b } => {
            let chosen = if choose_idx == 1 { option_b } else { option_a };
            score_card_effect(
                engine,
                player_id,
                def,
                chosen,
                target,
                is_spell,
                apply_type_eff,
                combo_active,
                choose_idx,
            )
        }
        CardEffect::Compound(list) => {
            let mut sum = 0.0;
            let mut bonus_armor: i32 = 0;
            for e in list {
                if let CardEffect::GainArmor { amount } = e {
                    bonus_armor = bonus_armor.saturating_add(*amount as i32);
                }
                if matches!(e, CardEffect::DamageByArmor) && bonus_armor > 0 {
                    let base = (me.hero.armor as i32).saturating_add(bonus_armor);
                    if let Some(TargetRef::Minion(eid)) = target {
                        if base + spell_dmg > 0 {
                            sum += score_damage_target(
                                engine,
                                player_id,
                                def.pokemon_type,
                                base,
                                spell_dmg,
                                TargetRef::Minion(eid),
                                apply_type_eff,
                            );
                            continue;
                        }
                    }
                }
                sum += score_card_effect(
                    engine,
                    player_id,
                    def,
                    e,
                    target,
                    is_spell,
                    apply_type_eff,
                    combo_active,
                    choose_idx,
                );
            }
            sum
        }
        CardEffect::ChangeMinionType {
            new_type,
            friendly_only,
        } => {
            let Some(TargetRef::Minion(eid)) = target else {
                return if is_spell { -4.0 } else { 0.0 };
            };
            if let Some(enemy_m) = opp.board.iter().find(|m| m.entity_id == eid) {
                if *friendly_only || enemy_m.pokemon_type == *new_type {
                    return -4.0;
                }
                let helps_burst = me.hero.type_burst_charges > 0
                    && me.board.iter().any(|a| {
                        effective_matchup(a.pokemon_type, *new_type, engine.state.inverse_type_turns > 0)
                            == Effectiveness::SuperEffective
                    });
                if helps_burst { 4.5 } else { 1.0 }
            } else if let Some(ally_m) = me.board.iter().find(|m| m.entity_id == eid) {
                if ally_m.pokemon_type == *new_type {
                    0.5
                } else {
                    2.5
                }
            } else {
                -6.0
            }
        }
        CardEffect::GrantAllFriendlyTypeGuard => {
            let unguarded: Vec<&MinionInstance> =
                me.board.iter().filter(|m| !m.type_guard).collect();
            if unguarded.is_empty() {
                if is_spell { -5.0 } else { 0.0 }
            } else if opp.board.is_empty() && opp.hero.type_burst_charges == 0 {
                0.5
            } else {
                let board_value: f64 = unguarded
                    .iter()
                    .map(|m| if m.health >= 4 { 2.2 } else { 1.1 })
                    .sum();
                board_value
            }
        }
        CardEffect::ActivateInverseRoom { .. } => {
            if engine.state.inverse_type_turns > 0 || opp.board.is_empty() {
                return if is_spell { -3.0 } else { 0.0 };
            }
            let enables_super = me.hero.type_burst_charges > 0
                && me.board.iter().any(|a| {
                    opp.board.iter().any(|d| {
                        effective_matchup(a.pokemon_type, d.pokemon_type, true)
                            == Effectiveness::SuperEffective
                            && effective_matchup(a.pokemon_type, d.pokemon_type, false)
                                != Effectiveness::SuperEffective
                    })
                });
            if enables_super { 5.0 } else { 0.5 }
        }
        CardEffect::DrainOpponentTypeEnergy { amount } => {
            if opp.hero.type_burst_charges > 0 {
                (*amount).min(opp.hero.type_burst_charges) as f64 * 3.5
            } else {
                0.5
            }
        }
        CardEffect::GainTypeEnergy { amount } => {
            let missing = DEFAULT_TYPE_BURST_CHARGES.saturating_sub(me.hero.type_burst_charges);
            (*amount).min(missing) as f64 * 3.0
        }
        CardEffect::CatchEnemyMinion { ball_bonus_pct } => {
            let target_minion = match target {
                Some(TargetRef::Minion(eid)) => opp.board.iter().find(|m| m.entity_id == eid),
                _ => opp.board.first(),
            };
            if let Some(m) = target_minion {
                let hp = m.health;
                let max_hp = m.max_health.max(1);
                let chance: f64 = if hp <= 1 {
                    1.0
                } else {
                    let missing_pct = ((max_hp - hp).max(0) * 100 / max_hp) as u8;
                    let base = if hp <= 2 {
                        75
                    } else {
                        25_u8.saturating_add(((u16::from(missing_pct) * 60) / 100) as u8)
                    };
                    f64::from(base.saturating_add(*ball_bonus_pct).min(100)) / 100.0
                };
                chance * (m.attack as f64 + m.health as f64 + 3.0)
            } else {
                0.0
            }
        }
    }
}

fn score_damage_target(
    engine: &GameEngine,
    player_id: PlayerId,
    atk_type: PokemonType,
    base_dmg: i32,
    spell_dmg: i32,
    target: TargetRef,
    apply_type_eff: bool,
) -> f64 {
    let opp_id = player_id.opponent();
    let opp = engine.state.player(opp_id);

    match target {
        TargetRef::Hero(pid) if pid == player_id => -200.0, // Never damage own hero!
        TargetRef::Hero(pid) if pid == opp_id => {
            let dmg = (base_dmg + spell_dmg).max(0);
            dmg as f64 * 1.7
        }
        TargetRef::Minion(eid) => {
            if let Some(m) = opp.board.iter().find(|m| m.entity_id == eid) {
                let dmg = resolve_damage_for_target(
                    &engine.state,
                    Some(player_id),
                    TargetRef::Minion(eid),
                    base_dmg,
                    spell_dmg,
                    atk_type,
                    apply_type_eff,
                    false,
                )
                .raw_damage;
                if m.divine_shield && dmg >= 1 {
                    3.0 - (dmg as f64 * 0.3)
                } else if dmg >= m.health {
                    let overkill = (dmg - m.health).max(0) as f64;
                    minion_threat_value(m) + 2.0 - overkill * 0.35
                } else {
                    dmg as f64 * 1.3
                }
            } else {
                -200.0 // Never damage own minion!
            }
        }
        _ => -100.0,
    }
}

fn score_hero_power(
    engine: &GameEngine,
    player_id: PlayerId,
    target: Option<TargetRef>,
    apply_type_eff: bool,
) -> f64 {
    let me = engine.state.player(player_id);
    let opp_id = player_id.opponent();
    let opp = engine.state.player(opp_id);
    let my_ehp = me.hero.hp + me.hero.armor as i32;

    match me.hero.class {
        HeroClass::Esper => {
            let Some(tgt) = target else {
                return -100.0;
            };
            match tgt {
                TargetRef::Hero(pid) if pid == player_id => -200.0,
                TargetRef::Hero(pid) if pid == opp_id => 2.2,
                TargetRef::Minion(eid) => {
                    if let Some(m) = opp.board.iter().find(|m| m.entity_id == eid) {
                        let dmg = resolve_damage_for_target(
                            &engine.state,
                            Some(player_id),
                            TargetRef::Minion(eid),
                            1,
                            0,
                            me.hero.primary_type,
                            apply_type_eff,
                            false,
                        )
                        .raw_damage;
                        if m.divine_shield && dmg >= 1 {
                            6.5
                        } else if dmg >= m.health {
                            minion_threat_value(m) + 3.0
                        } else {
                            2.5
                        }
                    } else {
                        -200.0
                    }
                }
                _ => -100.0,
            }
        }
        HeroClass::Fire => 2.0 * 2.3,
        HeroClass::SteelRock => {
            if my_ehp <= 16 {
                4.2
            } else {
                2.6
            }
        }
        HeroClass::Electric | HeroClass::Water => {
            if me.board.len() < MAX_BOARD_SIZE {
                3.6
            } else {
                -10.0
            }
        }
        HeroClass::Fairy => {
            let Some(tgt) = target else {
                return -100.0;
            };
            match tgt {
                TargetRef::Hero(pid) if pid == player_id => {
                    let healed = (me.hero.max_hp - me.hero.hp).max(0).min(2);
                    if healed == 0 {
                        -2.0
                    } else {
                        healed as f64 * if me.hero.hp <= 15 { 2.2 } else { 1.4 }
                    }
                }
                TargetRef::Minion(eid) => {
                    if let Some(m) = me.board.iter().find(|m| m.entity_id == eid) {
                        let healed = (m.max_health - m.health).max(0).min(2);
                        if healed == 0 {
                            -2.0
                        } else {
                            healed as f64 * 1.9
                        }
                    } else {
                        -200.0
                    }
                }
                _ => -200.0,
            }
        }
        HeroClass::DarkPoison => {
            if let Some(w) = &me.hero.weapon {
                if w.attack >= 2 || (w.attack == 1 && w.durability >= 2) {
                    return -4.0;
                }
            }
            3.4
        }
        HeroClass::Ghost => {
            if my_ehp <= 6 || me.hand.len() >= MAX_HAND_SIZE - 1 || me.deck.is_empty() {
                -15.0
            } else {
                3.8
            }
        }
        HeroClass::Grass => {
            if opp.board.iter().any(|m| m.health == 1 && !m.divine_shield) {
                4.2
            } else {
                3.2
            }
        }
    }
}
