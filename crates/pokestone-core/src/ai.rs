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

use crate::cards::CardEffect;
use crate::damage::{calculate_damage, target_pokemon_type};
use crate::engine::{GameEngine, HERO_POWER_COST, THE_COIN_CARD_ID};
use crate::keywords::{board_has_active_taunt, has_active_taunt, total_spell_damage};
use crate::type_chart::{effectiveness, Effectiveness};
use crate::types::{
    CardDef, CardKind, GameAction, GamePhase, HeroClass, Keyword, MinionInstance,
    PlayerId, PokemonType, TargetRef, ValidAction, MAX_BOARD_SIZE, MAX_HAND_SIZE,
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
                d.kind == CardKind::Spell
                    && matches!(
                        engine.card_effect(&d.id),
                        Some(
                            CardEffect::DestroyTargetMinion
                                | CardEffect::SilenceTarget
                                | CardEffect::RestoreHealth { .. }
                                | CardEffect::RestoreAllFriendly { .. }
                                | CardEffect::BuffMinion { .. }
                                | CardEffect::BuffAllFriendly { .. }
                        )
                    )
            })
            .unwrap_or(false);

        let keep = if card.cost <= 2 {
            !is_reactive_spell || card.cost <= 1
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
                        CardEffect::DestroyTargetMinion => {
                            if opp.board.is_empty() { 2.0 } else { 6.0 }
                        }
                        CardEffect::DealDamage { amount, .. }
                        | CardEffect::DealDamageToEnemyHero { amount } => amount as f64 * 1.1,
                        CardEffect::RestoreHealth { amount }
                        | CardEffect::RestoreAllFriendly { amount } => {
                            if low_hp { amount as f64 * 1.5 } else { 0.5 }
                        }
                        CardEffect::DrawCards { count, .. } => count as f64 * 2.5,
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
        if m.attack <= 0 || m.frozen {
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
        if let Some(w) = &me.hero.weapon {
            let max_atk: u8 = if w.keywords.contains(&Keyword::Windfury) {
                2
            } else {
                1
            };
            if w.attack > 0 && w.durability > 0 && me.hero.attacks_this_turn < max_atk {
                let rem = (max_atk - me.hero.attacks_this_turn).min(w.durability as u8);
                attackers.push(ReadyAttacker {
                    target_ref: TargetRef::Hero(player_id),
                    attack: w.attack,
                    remaining_attacks: rem,
                    pokemon_type: w.pokemon_type,
                    rush_only: false,
                    poisonous: w.keywords.contains(&Keyword::Poisonous),
                    is_hero: true,
                });
            }
        }
    }

    attackers
}

/// Computes exact direct damage an action deals to `TargetRef::Hero(opponent)`.
fn direct_hero_damage(
    engine: &GameEngine,
    player_id: PlayerId,
    action: &GameAction,
    apply_type_eff: bool,
) -> i32 {
    let me = engine.state.player(player_id);
    let opp_id = player_id.opponent();
    let opp = engine.state.player(opp_id);
    let opp_type = opp.hero.primary_type;

    match action {
        GameAction::Attack {
            attacker, defender, ..
        } => {
            if *defender != TargetRef::Hero(opp_id) {
                return 0;
            }
            let (base, atk_type) = match attacker {
                TargetRef::Minion(eid) => match me.board.iter().find(|m| m.entity_id == *eid) {
                    Some(m) => (m.attack.max(0), m.pokemon_type),
                    None => return 0,
                },
                TargetRef::Hero(_) => match &me.hero.weapon {
                    Some(w) => (w.attack.max(0), w.pokemon_type),
                    None => return 0,
                },
            };
            calculate_damage(base, 0, atk_type, opp_type, apply_type_eff).0
        }
        GameAction::UseHeroPower { target, .. } => match me.hero.class {
            HeroClass::Fire => {
                calculate_damage(2, 0, me.hero.primary_type, opp_type, apply_type_eff).0
            }
            HeroClass::Esper if *target == Some(TargetRef::Hero(opp_id)) => {
                calculate_damage(1, 0, me.hero.primary_type, opp_type, apply_type_eff).0
            }
            _ => 0,
        },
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
                    def.pokemon_type,
                    opp_type,
                    spell_dmg,
                    apply_type_eff,
                    me.cards_played_this_turn > 0,
                    choose_one_index.unwrap_or(0),
                )
            } else if is_spell && *target == Some(TargetRef::Hero(opp_id)) {
                if let Some(base) = def.attack {
                    calculate_damage(base, spell_dmg, def.pokemon_type, opp_type, apply_type_eff).0
                } else {
                    0
                }
            } else {
                0
            }
        }
        _ => 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn effect_hero_damage(
    effect: &CardEffect,
    target: Option<TargetRef>,
    opp_id: PlayerId,
    atk_type: PokemonType,
    opp_type: PokemonType,
    spell_dmg: i32,
    apply_type_eff: bool,
    combo_active: bool,
    choose_one_idx: usize,
) -> i32 {
    match effect {
        CardEffect::DealDamage { amount, .. } => {
            if target.is_none() || target == Some(TargetRef::Hero(opp_id)) {
                calculate_damage(*amount, spell_dmg, atk_type, opp_type, apply_type_eff).0
            } else {
                0
            }
        }
        CardEffect::DealDamageToEnemyHero { amount } => {
            calculate_damage(*amount, spell_dmg, atk_type, opp_type, apply_type_eff).0
        }
        CardEffect::DealDamageAoe {
            amount,
            include_hero: true,
            ..
        } => calculate_damage(*amount, spell_dmg, atk_type, opp_type, apply_type_eff).0,
        CardEffect::Combo { base, bonus } => {
            let mut dmg = effect_hero_damage(
                base,
                target,
                opp_id,
                atk_type,
                opp_type,
                spell_dmg,
                apply_type_eff,
                combo_active,
                choose_one_idx,
            );
            if combo_active {
                dmg += effect_hero_damage(
                    bonus,
                    target,
                    opp_id,
                    atk_type,
                    opp_type,
                    spell_dmg,
                    apply_type_eff,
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
                atk_type,
                opp_type,
                spell_dmg,
                apply_type_eff,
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
                    atk_type,
                    opp_type,
                    spell_dmg,
                    apply_type_eff,
                    combo_active,
                    choose_one_idx,
                )
            })
            .sum(),
        _ => 0,
    }
}

/// Computes maximum face damage achievable from ready non-rush attackers plus remaining
/// `charges` of 2x Type Effectiveness, optionally skipping one attacker (e.g. used on Taunt).
fn max_board_face_damage(
    attackers: &[ReadyAttacker],
    opp_hero_type: PokemonType,
    charges: usize,
    skip_attacker: Option<TargetRef>,
) -> (i32, i32) {
    let mut normal_dmg = 0;
    let mut burst_bonuses = Vec::new();

    for a in attackers {
        if a.rush_only || Some(a.target_ref) == skip_attacker {
            continue;
        }
        normal_dmg += a.attack * a.remaining_attacks as i32;
        if effectiveness(a.pokemon_type, opp_hero_type) == Effectiveness::SuperEffective {
            for _ in 0..a.remaining_attacks {
                burst_bonuses.push(a.attack);
            }
        }
    }

    burst_bonuses.sort_unstable_by(|a, b| b.cmp(a));
    let burst_bonus: i32 = burst_bonuses.into_iter().take(charges).sum();
    (normal_dmg, burst_bonus)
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
    let opp_id = player_id.opponent();
    let opp_type = engine.state.player(opp_id).hero.primary_type;
    let mut avail_mana = me.mana.saturating_sub(extra_mana_reserved);
    let mut items: Vec<(u8, i32, i32, GameAction, bool)> = Vec::new();
    let mut seen_hand: HashSet<usize> = HashSet::new();
    let mut seen_hp = false;

    for va in candidates {
        match &va.action {
            GameAction::PlayCard { hand_index, .. } => {
                if !seen_hand.insert(*hand_index) {
                    continue;
                }
                let Some(card) = me.hand.get(*hand_index) else {
                    continue;
                };
                if card.cost > avail_mana {
                    continue;
                }
                let base_dmg = direct_hero_damage(engine, player_id, &va.action, false);
                let burst_dmg = if va.can_apply_type_effectiveness {
                    direct_hero_damage(engine, player_id, &va.action, true)
                } else {
                    base_dmg
                };

                // Also count Charge minions played from hand (if board has space).
                let mut charge_dmg = 0;
                let mut charge_burst_bonus = 0;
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
                        if effectiveness(def.pokemon_type, opp_type)
                            == Effectiveness::SuperEffective
                        {
                            charge_burst_bonus = atk;
                        }
                    }
                }

                let total_base = base_dmg + charge_dmg;
                let total_bonus = (burst_dmg - base_dmg).max(0) + charge_burst_bonus;
                if total_base > 0 {
                    items.push((
                        card.cost,
                        total_base,
                        total_bonus,
                        va.action.clone(),
                        va.can_apply_type_effectiveness && burst_dmg > base_dmg,
                    ));
                }
            }
            GameAction::UseHeroPower { .. } => {
                if seen_hp || avail_mana < HERO_POWER_COST {
                    continue;
                }
                let base_dmg = direct_hero_damage(engine, player_id, &va.action, false);
                if base_dmg > 0 {
                    seen_hp = true;
                    let burst_dmg = if va.can_apply_type_effectiveness {
                        direct_hero_damage(engine, player_id, &va.action, true)
                    } else {
                        base_dmg
                    };
                    items.push((
                        HERO_POWER_COST,
                        base_dmg,
                        (burst_dmg - base_dmg).max(0),
                        va.action.clone(),
                        va.can_apply_type_effectiveness && burst_dmg > base_dmg,
                    ));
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

        // Combine all SuperEffective burst bonuses from board + affordable hand/HP.
        let mut all_bonuses: Vec<i32> = Vec::new();
        for a in &attackers {
            if !a.rush_only
                && effectiveness(a.pokemon_type, opp.hero.primary_type)
                    == Effectiveness::SuperEffective
            {
                for _ in 0..a.remaining_attacks {
                    all_bonuses.push(a.attack);
                }
            }
        }
        for (bonus, _, _) in &hand_actions {
            if *bonus > 0 {
                all_bonuses.push(*bonus);
            }
        }
        all_bonuses.sort_unstable_by(|a, b| b.cmp(a));
        let max_burst_bonus: i32 = all_bonuses.into_iter().take(charges).sum();

        let total_normal = board_normal + hand_normal;
        if total_normal + max_burst_bonus >= enemy_ehp {
            let needs_burst = total_normal < enemy_ehp;

            // If Type Burst is required for lethal, pick the highest-bonus SuperEffective face action now.
            if needs_burst && charges > 0 {
                let mut best_burst: Option<(i32, GameAction)> = None;
                for va in candidates {
                    if !va.can_apply_type_effectiveness {
                        continue;
                    }
                    let normal_d = direct_hero_damage(engine, player_id, &va.action, false);
                    let burst_d = direct_hero_damage(engine, player_id, &va.action, true);
                    let bonus = burst_d - normal_d;
                    if bonus > 0
                        && best_burst.as_ref().map(|(b, _)| bonus > *b).unwrap_or(true)
                    {
                        best_burst = Some((bonus, with_type_effectiveness(&va.action, true)));
                    }
                }
                if let Some((_, act)) = best_burst {
                    return Some(act);
                }
            }

            // Otherwise execute the highest-damage direct face action (attack, spell, or hero power).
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

            let kills_normal = !taunt.divine_shield && (a.attack >= taunt.health || a.poisonous);
            let kills_burst = !kills_normal
                && charges > 0
                && va.can_apply_type_effectiveness
                && !taunt.divine_shield
                && effectiveness(a.pokemon_type, taunt.pokemon_type)
                    == Effectiveness::SuperEffective
                && a.attack * 2 >= taunt.health;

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
    v
}

/// Evaluates whether activating `apply_type_effectiveness: true` on `action` is strictly
/// worthwhile (returns `None` if it is not Super Effective or wastes a charge).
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
    let charges = me.hero.type_burst_charges;

    match action {
        GameAction::Attack {
            attacker, defender, ..
        } => {
            let (atk, atk_type, atk_poisonous) = match attacker {
                TargetRef::Minion(eid) => {
                    let m = me.board.iter().find(|m| m.entity_id == *eid)?;
                    (m.attack, m.pokemon_type, !m.silenced && m.has_keyword(Keyword::Poisonous))
                }
                TargetRef::Hero(_) => {
                    let w = me.hero.weapon.as_ref()?;
                    (w.attack, w.pokemon_type, w.keywords.contains(&Keyword::Poisonous))
                }
            };
            let def_type = target_pokemon_type(&engine.state, *defender)?;
            if effectiveness(atk_type, def_type) != Effectiveness::SuperEffective {
                return None;
            }

            match defender {
                TargetRef::Minion(def_eid) => {
                    let def = opp.board.iter().find(|m| m.entity_id == *def_eid)?;
                    // Never waste Type Burst on Divine Shield or when normal attack already kills!
                    if def.divine_shield || atk >= def.health || atk_poisonous {
                        return None;
                    }
                    // Only worth it if x2 actually secures a kill on a high-value minion or Taunt.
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
                TargetRef::Hero(h_pid) if *h_pid == opp_id => {
                    // For non-lethal face damage, only spend Type Burst on huge burst (>= 5 base atk)
                    // when enemy is pressured or we have 2 charges.
                    let opp_ehp = opp.hero.hp + opp.hero.armor as i32;
                    if atk >= 5 && (charges >= 2 || opp_ehp <= 16) {
                        let charge_cost = if charges >= 2 { 5.0 } else { 8.0 };
                        Some(score_action(engine, player_id, action, true) - charge_cost)
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        GameAction::UseHeroPower { target, .. } => {
            let tgt = match me.hero.class {
                HeroClass::Fire => TargetRef::Hero(opp_id),
                HeroClass::Esper => (*target)?,
                _ => return None,
            };
            let def_type = target_pokemon_type(&engine.state, tgt)?;
            if effectiveness(me.hero.primary_type, def_type) != Effectiveness::SuperEffective {
                return None;
            }
            // Only use Type Burst on a 1-2 dmg hero power when it kills a dangerous 2-HP minion
            // (Esper) or pushes lethal (already handled in find_lethal_action).
            if let TargetRef::Minion(def_eid) = tgt {
                let def = opp.board.iter().find(|m| m.entity_id == def_eid)?;
                if !def.divine_shield && def.health == 2 && (has_active_taunt(def) || def.attack >= 4)
                {
                    let charge_cost = if charges >= 2 { 5.0 } else { 9.0 };
                    return Some(score_action(engine, player_id, action, true) - charge_cost);
                }
            }
            None
        }
        GameAction::PlayCard {
            hand_index, target, ..
        } => {
            let card = me.hand.get(*hand_index)?;
            let def = engine.card_def(&card.card_id)?;
            let tgt = target.unwrap_or(TargetRef::Hero(opp_id));
            let def_type = target_pokemon_type(&engine.state, tgt)?;
            if effectiveness(def.pokemon_type, def_type) != Effectiveness::SuperEffective {
                return None;
            }
            if let TargetRef::Minion(def_eid) = tgt {
                let enemy_m = opp.board.iter().find(|m| m.entity_id == def_eid)?;
                if enemy_m.divine_shield {
                    return None;
                }
                if has_active_taunt(enemy_m) || minion_threat_value(enemy_m) >= 12.0 {
                    let charge_cost = if charges >= 2 { 4.5 } else { 8.0 };
                    return Some(score_action(engine, player_id, action, true) - charge_cost);
                }
            }
            None
        }
        _ => None,
    }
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
        } => score_play_card(
            engine,
            player_id,
            *hand_index,
            *target,
            *choose_one_index,
            apply_type_eff,
        ),
        GameAction::UseHeroPower { target, .. } => {
            score_hero_power(engine, player_id, *target, apply_type_eff)
        }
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
            let (dmg, _) = calculate_damage(
                m.attack,
                0,
                m.pokemon_type,
                opp.hero.primary_type,
                apply_type_eff,
            );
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

            let (dmg, _) = calculate_damage(
                atk_m.attack,
                0,
                atk_m.pokemon_type,
                def_m.pokemon_type,
                apply_type_eff,
            );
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
            let Some(w) = &me.hero.weapon else {
                return -100.0;
            };
            let (dmg, _) = calculate_damage(
                w.attack,
                0,
                w.pokemon_type,
                opp.hero.primary_type,
                apply_type_eff,
            );
            let mut s = dmg as f64 * 1.6 + 0.8;
            if w.keywords.contains(&Keyword::Lifesteal) && me.hero.hp < me.hero.max_hp {
                s += (me.hero.max_hp - me.hero.hp).min(dmg) as f64 * 0.8;
            }
            s
        }
        (TargetRef::Hero(_), TargetRef::Minion(def_eid)) => {
            let Some(w) = &me.hero.weapon else {
                return -100.0;
            };
            let Some(def_m) = opp.board.iter().find(|m| m.entity_id == def_eid) else {
                return -100.0;
            };
            // Never suicide hero into a minion!
            if def_m.attack >= my_ehp {
                return -500.0;
            }
            let (dmg, _) = calculate_damage(
                w.attack,
                0,
                w.pokemon_type,
                def_m.pokemon_type,
                apply_type_eff,
            );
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
            if w.keywords.contains(&Keyword::Lifesteal) && !def_m.divine_shield && dmg > 0 {
                score += (me.hero.max_hp - me.hero.hp).min(dmg) as f64 * 0.8;
            }
            score
        }
        _ => -100.0,
    }
}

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
        CardKind::Secret => 5.0 + mana_fill_bonus - overload_penalty,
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
        CardEffect::Vanilla | CardEffect::Secret { .. } => 0.0,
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
        CardEffect::DealDamageToEnemyHero { amount } => {
            let (dmg, _) = calculate_damage(
                *amount,
                spell_dmg,
                def.pokemon_type,
                opp.hero.primary_type,
                apply_type_eff,
            );
            dmg as f64 * 1.9
        }
        CardEffect::DealDamageAoe {
            amount,
            include_hero,
            freeze,
        } => {
            let mut s = 0.0;
            for m in &opp.board {
                let (dmg, _) = calculate_damage(
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    m.pokemon_type,
                    apply_type_eff,
                );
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
                let (dmg, _) = calculate_damage(
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    opp.hero.primary_type,
                    apply_type_eff,
                );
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
                let (dmg, _) = calculate_damage(
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    m.pokemon_type,
                    apply_type_eff,
                );
                if !m.divine_shield && dmg >= m.health {
                    net += minion_threat_value(m);
                } else {
                    net += dmg as f64 * 1.1;
                }
            }
            for m in &me.board {
                let (dmg, _) = calculate_damage(
                    *amount,
                    spell_dmg,
                    def.pokemon_type,
                    m.pokemon_type,
                    apply_type_eff,
                );
                if !m.divine_shield && dmg >= m.health {
                    net -= minion_threat_value(m) * 1.1;
                } else {
                    net -= dmg as f64 * 0.9;
                }
            }
            net
        }
        CardEffect::RestoreHealth { amount } => {
            let tgt = target.unwrap_or(TargetRef::Hero(player_id));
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
        CardEffect::EquipWeapon { attack, durability } => *attack as f64 * *durability as f64 * 0.9,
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
        CardEffect::Compound(list) => list
            .iter()
            .map(|e| {
                score_card_effect(
                    engine,
                    player_id,
                    def,
                    e,
                    target,
                    is_spell,
                    apply_type_eff,
                    combo_active,
                    choose_idx,
                )
            })
            .sum(),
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
            let (dmg, _) = calculate_damage(
                base_dmg,
                spell_dmg,
                atk_type,
                opp.hero.primary_type,
                apply_type_eff,
            );
            dmg as f64 * 1.7
        }
        TargetRef::Minion(eid) => {
            if let Some(m) = opp.board.iter().find(|m| m.entity_id == eid) {
                let (dmg, _) =
                    calculate_damage(base_dmg, spell_dmg, atk_type, m.pokemon_type, apply_type_eff);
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
                TargetRef::Hero(pid) if pid == opp_id => {
                    let (dmg, _) = calculate_damage(
                        1,
                        0,
                        me.hero.primary_type,
                        opp.hero.primary_type,
                        apply_type_eff,
                    );
                    dmg as f64 * 2.2
                }
                TargetRef::Minion(eid) => {
                    if let Some(m) = opp.board.iter().find(|m| m.entity_id == eid) {
                        let (dmg, _) = calculate_damage(
                            1,
                            0,
                            me.hero.primary_type,
                            m.pokemon_type,
                            apply_type_eff,
                        );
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
        HeroClass::Fire => {
            let (dmg, _) = calculate_damage(
                2,
                0,
                me.hero.primary_type,
                opp.hero.primary_type,
                apply_type_eff,
            );
            dmg as f64 * 2.3
        }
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
        HeroClass::Grass => 2.8,
    }
}
