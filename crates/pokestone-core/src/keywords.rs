//! Exact Hearthstone keyword rules, targeting predicates, Silence/Freeze/Discover/Combo/
//! Choose One/Overload/Spell Damage helpers, and opponent-turn Secret behaviors.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::cards::{CardEffect, SecretTrigger};
use crate::types::{
    CardDef, EngineError, EntityId, GameState, HeroClass, HeroState, Keyword, MinionInstance,
    PendingDiscover, PlayerId, PlayerState, PokemonType, TargetRef,
};

/// Authoritative executable behavior for a face-down Secret card.
///
/// Secrets trigger **ONLY on the opponent's turn** and resolve in ascending `play_seq` order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecretBehavior {
    /// Triggers when the opponent casts a spell: cancels the spell completely.
    /// If the caster activated Type Effectiveness, the charge is STILL consumed.
    Counterspell,
    /// Triggers when an enemy attacks the secret owner's hero: deals `damage`
    /// to all enemy characters (minions + hero) before the attack connects.
    /// If the attacker dies, the attack is cancelled.
    ExplosiveTrap { damage: i32 },
    /// Triggers when an enemy minion attacks the secret owner's hero:
    /// destroys the attacking minion before it deals damage.
    Vaporize,
    /// Triggers when an enemy character attacks the secret owner's hero (and at least
    /// one other character exists): redirects the attack to a random other character,
    /// recalculating Type Effectiveness against the redirected target's primary type.
    Misdirection,
    /// Generic secret payload backed by [`SecretTrigger`] and [`CardEffect`].
    Custom {
        trigger: SecretTrigger,
        effect: CardEffect,
    },
}

/// Returns true if `minion` currently enforces Taunt.
///
/// Exact HS semantics: a Taunt minion with active Stealth does NOT block attacks
/// until its Stealth is broken, and a Silenced minion loses Taunt.
pub fn has_active_taunt(minion: &MinionInstance) -> bool {
    !minion.silenced && minion.has_keyword(Keyword::Taunt) && !minion.stealth
}

/// Returns true if `board` contains at least one minion with active (non-Stealthed) Taunt.
pub fn board_has_active_taunt(board: &[MinionInstance]) -> bool {
    board.iter().any(has_active_taunt)
}

/// Returns true if `acting_player` can directly target `minion` with an attack, spell,
/// Battlecry, or Hero Power.
///
/// Exact HS semantics: Stealthed minions cannot be targeted by the opponent,
/// but CAN be targeted by their own controller and CAN be hit by untargeted AoE.
pub fn is_minion_targetable_by(acting_player: PlayerId, minion: &MinionInstance) -> bool {
    minion.owner == acting_player || !minion.stealth
}

/// Validates whether a board minion is legally able to declare an attack right now.
///
/// Returns `Ok(rush_only)` where `rush_only == true` means the minion is summoning-sick
/// with Rush (may only attack enemy minions, NOT the enemy hero).
pub fn can_minion_attack_now(minion: &MinionInstance) -> Result<bool, EngineError> {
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

    if minion.summoning_sick {
        if !minion.silenced && minion.has_keyword(Keyword::Charge) {
            Ok(false)
        } else if !minion.silenced && minion.has_keyword(Keyword::Rush) {
            Ok(true)
        } else {
            Err(EngineError::IllegalAction(
                "summoning-sick minion without Charge or Rush cannot attack".to_string(),
            ))
        }
    } else {
        Ok(false)
    }
}

/// Validates whether a hero with an equipped weapon or temporary attack can declare an attack right now.
///
/// Returns `(total_attack, attack_pokemon_type, weapon_keywords)`.
pub fn can_hero_attack_now(
    hero: &HeroState,
) -> Result<(i32, PokemonType, Vec<Keyword>), EngineError> {
    if hero.frozen {
        return Err(EngineError::IllegalAction(
            "frozen hero cannot attack".to_string(),
        ));
    }
    let (weapon_attack, atk_type, keywords, max_attacks) = match hero.weapon.as_ref() {
        Some(weapon) if weapon.durability > 0 => {
            let max_atk = if weapon.keywords.contains(&Keyword::Windfury) {
                2
            } else {
                1
            };
            (
                weapon.attack.max(0),
                weapon.pokemon_type,
                weapon.keywords.clone(),
                max_atk,
            )
        }
        _ => (0, hero.primary_type, Vec::new(), 1),
    };
    let total_attack = weapon_attack + hero.temp_attack.max(0);
    if total_attack <= 0 {
        return Err(EngineError::IllegalAction(
            "hero has no attack power".to_string(),
        ));
    }
    if hero.attacks_this_turn >= max_attacks {
        return Err(EngineError::IllegalAction(
            "hero has already attacked this turn".to_string(),
        ));
    }
    Ok((total_attack, atk_type, keywords))
}

/// Validates that `defender` is a legal combat target for `attacker_owner`,
/// enforcing Rush minion-only targeting, Stealth untargetability, and active Taunt.
pub fn validate_attack_target(
    state: &GameState,
    attacker_owner: PlayerId,
    rush_only: bool,
    defender: TargetRef,
) -> Result<(), EngineError> {
    let opponent = attacker_owner.opponent();
    let opp_board = &state.player(opponent).board;
    let opp_has_taunt = board_has_active_taunt(opp_board);

    match defender {
        TargetRef::Hero(h_player) => {
            if h_player != opponent {
                return Err(EngineError::InvalidTarget(
                    "cannot attack your own hero".to_string(),
                ));
            }
            if rush_only {
                return Err(EngineError::IllegalAction(
                    "Rush minion cannot attack enemy hero on the turn it is summoned".to_string(),
                ));
            }
            if opp_has_taunt {
                return Err(EngineError::InvalidTarget(
                    "must attack a minion with Taunt".to_string(),
                ));
            }
            Ok(())
        }
        TargetRef::Minion(def_eid) => {
            let def_minion = opp_board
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
            if opp_has_taunt && !has_active_taunt(def_minion) {
                return Err(EngineError::InvalidTarget(
                    "must attack a minion with Taunt".to_string(),
                ));
            }
            Ok(())
        }
    }
}

/// Applies Hearthstone's exact Freeze thaw rule at the end of `player_state`'s turn:
/// a frozen character thaws if and only if it could have attacked this turn and did not
/// attack (`attacks_this_turn == 0` and, for minions, not summoning-sick unless Charge/Rush).
pub fn thaw_frozen_characters_at_turn_end(player_state: &mut PlayerState) {
    if player_state.hero.frozen && player_state.hero.attacks_this_turn == 0 {
        player_state.hero.frozen = false;
    }
    for minion in &mut player_state.board {
        let could_have_attacked = !minion.summoning_sick
            || (!minion.silenced
                && (minion.has_keyword(Keyword::Charge) || minion.has_keyword(Keyword::Rush)));
        if minion.frozen && could_have_attacked && minion.attacks_this_turn == 0 {
            minion.frozen = false;
        }
    }
}

/// Freezes a target hero or board minion. Returns `true` if the target was found.
pub fn freeze_target(state: &mut GameState, target: TargetRef) -> bool {
    match target {
        TargetRef::Hero(pid) => {
            state.player_mut(pid).hero.frozen = true;
            true
        }
        TargetRef::Minion(eid) => {
            for pid in [PlayerId::P1, PlayerId::P2] {
                if let Some(m) = state
                    .player_mut(pid)
                    .board
                    .iter_mut()
                    .find(|m| m.entity_id == eid)
                {
                    m.frozen = true;
                    return true;
                }
            }
            false
        }
    }
}

/// Computes total active Spell Damage `+N` from all non-silenced minions on `player`'s board
/// plus any active `PassiveSpellDamage` modifiers.
pub fn total_spell_damage(state: &GameState, player: PlayerId) -> i32 {
    let p = state.player(player);
    let board_sd: i32 = p
        .board
        .iter()
        .filter(|m| !m.silenced)
        .map(|m| m.spell_damage)
        .sum();
    board_sd + crate::modifiers::passive_spell_damage(&p.active_passives)
}

/// Applies Hearthstone Silence to a board minion:
/// strips card text, all keywords (Taunt, Divine Shield, Deathrattle, Stealth, Windfury,
/// Lifesteal, Poisonous, Charge, Rush, Spell Damage), Freeze, and stat buffs/enchantments
/// (restoring base attack and base max health from `card_defs`, clamping current health to
/// the restored `max_health`).
pub fn silence_minion(
    state: &mut GameState,
    card_defs: &HashMap<String, CardDef>,
    entity_id: EntityId,
) -> Result<bool, EngineError> {
    for pid in [PlayerId::P1, PlayerId::P2] {
        if let Some(m) = state
            .player_mut(pid)
            .board
            .iter_mut()
            .find(|m| m.entity_id == entity_id)
        {
            m.keywords.clear();
            m.divine_shield = false;
            m.stealth = false;
            m.frozen = false;
            m.spell_damage = 0;
            m.type_guard = false;
            m.silenced = true;

            if let Some(def) = card_defs.get(&m.card_id) {
                let base_atk = def.attack.unwrap_or(0).max(0);
                let base_hp = def.health.unwrap_or(1).max(1);
                m.attack = base_atk;
                m.max_health = base_hp;
                m.health = m.health.min(m.max_health);
                m.pokemon_type = def.pokemon_type;
            }
            return Ok(true);
        }
    }
    Err(EngineError::EntityNotFound(entity_id))
}

/// Queues `overload` locked mana crystals for `player_state`'s next turn.
pub fn apply_overload(player_state: &mut PlayerState, overload: u8) {
    if overload > 0 {
        player_state.next_turn_overload = player_state.next_turn_overload.saturating_add(overload);
    }
}

/// Moves queued `next_turn_overload` into `overloaded_mana` at the start of the turn
/// and locks that many mana crystals from the refreshed mana pool.
pub fn refresh_overload_on_turn_start(player_state: &mut PlayerState) {
    player_state.overloaded_mana = player_state.next_turn_overload;
    player_state.next_turn_overload = 0;
    player_state.mana = player_state
        .max_mana
        .saturating_sub(player_state.overloaded_mana);
}

/// Returns true if Combo is active (at least one other card was already played earlier this turn).
pub const fn is_combo_active(cards_played_before_this_card: u32) -> bool {
    cards_played_before_this_card > 0
}

/// Validates and normalizes `choose_one_index` for a card play.
///
/// Option A is `0` (default if `None`), Option B is `1`. Any index `>= 2` is rejected.
pub fn validate_choose_one_index(
    is_choose_one: bool,
    choose_one_index: Option<usize>,
) -> Result<usize, EngineError> {
    match choose_one_index {
        None => Ok(0),
        Some(idx) if idx <= 1 => Ok(idx),
        Some(idx) => Err(EngineError::IllegalAction(format!(
            "invalid choose_one_index {} (must be 0 or 1; is_choose_one={})",
            idx, is_choose_one
        ))),
    }
}

/// Deterministically builds up to 3 unique Discover options from collectible cards
/// matching `class_filter` (or `player`'s hero class + Neutral when `class_filter` is `None`),
/// stores `state.pending_discover`, and returns the chosen option IDs.
pub fn build_discover_options(
    state: &mut GameState,
    card_defs: &HashMap<String, CardDef>,
    player: PlayerId,
    class_filter: Option<HeroClass>,
) -> Vec<String> {
    let player_class = state.player(player).hero.class;
    let mut pool: Vec<String> = card_defs
        .values()
        .filter(|def| {
            if !def.collectible {
                return false;
            }
            match class_filter {
                Some(cls) => def.class == Some(cls),
                None => def.class == Some(player_class) || def.class.is_none(),
            }
        })
        .map(|def| def.id.clone())
        .collect();

    // Sort before sampling so HashMap iteration order never affects determinism.
    pool.sort();

    let mut options = Vec::with_capacity(3);
    while options.len() < 3 && !pool.is_empty() {
        let idx = state.rng.gen_range_usize(0..pool.len());
        options.push(pool.swap_remove(idx));
    }

    if !options.is_empty() {
        state.pending_discover = Some(PendingDiscover {
            player,
            options: options.clone(),
        });
    }
    options
}

/// Returns all valid Misdirection redirect targets (every living character on the
/// battlefield other than `attacker` and `original_defender`), in deterministic order.
pub fn misdirection_candidates(
    state: &GameState,
    attacker: TargetRef,
    original_defender: TargetRef,
) -> Vec<TargetRef> {
    let mut candidates = Vec::new();

    for pid in [PlayerId::P1, PlayerId::P2] {
        let hero_ref = TargetRef::Hero(pid);
        if hero_ref != attacker && hero_ref != original_defender && state.player(pid).hero.hp > 0 {
            candidates.push(hero_ref);
        }
        for minion in &state.player(pid).board {
            if minion.health <= 0 {
                continue;
            }
            let m_ref = TargetRef::Minion(minion.entity_id);
            if m_ref != attacker && m_ref != original_defender {
                candidates.push(m_ref);
            }
        }
    }

    candidates
}

/// Deterministically picks a Misdirection redirect target using `state.rng`, or returns
/// `None` if no other valid character exists.
pub fn pick_misdirection_target(
    state: &mut GameState,
    attacker: TargetRef,
    original_defender: TargetRef,
) -> Option<TargetRef> {
    let candidates = misdirection_candidates(state, attacker, original_defender);
    if candidates.is_empty() {
        return None;
    }
    let idx = state.rng.gen_range_usize(0..candidates.len());
    Some(candidates[idx])
}
