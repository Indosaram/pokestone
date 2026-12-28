//! Authoritative, deterministic Hearthstone-rules Pokemon fan-game core engine.
//!
//! This crate is intentionally pure Rust (no async runtime, HTTP, or database dependencies)
//! so it can be shared cleanly by the online server, fuzzers, and optional WASM builds.

pub mod ai;
pub mod cards;
pub mod damage;
pub mod engine;
pub mod events;
pub mod keywords;
pub mod mechanics;
pub mod modifiers;
pub mod rng;
pub mod type_chart;
pub mod types;

pub use ai::{choose_action, choose_mulligan};

pub use cards::{
    all_hero_classes, auto_build_deck, execute_card_effect, execute_hero_power, hero_class_meta,
    validate_deck, AutoBuildError, AutoBuildOptions, AutoDeckResult, AutoDeckSummary,
    CardAssetMeta, CardDatabase, CardEffect, CardEntry, DeckArchetype, DeckEntry, DeckError,
    EffectOutcome, EvolutionPair, HeroClassMeta, HeroPowerDef, HeroPowerEffect, OwnedCollection,
    SecretTrigger, StatusTargetScope, SynergyTag, DECK_SIZE,
};
pub use damage::{
    apply_aoe_damage, apply_damage, apply_healing, board_negates_weakness, calculate_damage,
    consume_type_burst_charge, ensure_type_burst_available, resolve_damage_for_target,
    target_pokemon_type, DamageModifiers, DamageOutcome, ResolvedTypedDamage,
};
pub use engine::{
    builtin_token_defs, the_coin_card_def, DeadMinion, DeathrattleEffect, GameEngine,
    HERO_POWER_COST, MAX_SECRETS, SECOND_PLAYER_ARMOR, THE_COIN_CARD_ID, TOKEN_PICHU_ID,
    TOKEN_POISON_DAGGER_ID, TOKEN_WATER_TOTEM_ID, TOWER_POKE_BALL_ID, TOWER_ULTRA_BALL_ID,
};
pub use events::{EventQueue, GameEvent};
pub use keywords::{
    apply_overload, apply_status_to_minion, board_has_active_taunt, build_discover_options,
    can_hero_attack_now, can_minion_attack_now, clear_all_statuses_on_minion, freeze_target,
    has_active_taunt, is_combo_active, is_immune_to_status, is_minion_targetable_by,
    misdirection_candidates, pick_misdirection_target, process_status_effects_at_turn_end,
    refresh_overload_on_turn_start, silence_minion, thaw_frozen_characters_at_turn_end,
    total_spell_damage, validate_attack_target, validate_choose_one_index, SecretBehavior,
    BURN_ATTACK_PENALTY, BURN_TURN_END_DAMAGE, CONFUSE_MAX_TURNS, CONFUSE_SELF_DAMAGE,
    CONFUSE_SELF_HIT_PCT, PARALYZE_STALL_PCT, SLEEP_MAX_TURNS,
};
pub use modifiers::{
    passive_bonus_card_draw_turn1, passive_bonus_heal, passive_end_of_turn_hand_discount,
    passive_end_of_turn_hero_heal, passive_evolve_bonus, passive_first_card_cost_reduction,
    passive_focus_sash_armor, passive_friendly_death_hero_damage,
    passive_friendly_minion_attack_bonus, passive_friendly_minion_health_bonus,
    passive_golden_card_stat_bonus, passive_has_double_battlecry, passive_has_double_deathrattle,
    passive_has_echo_first_spell, passive_has_evolve_rush_draw, passive_has_kings_rock_freeze,
    passive_has_max_revive, passive_has_minion_summon_divine_shield,
    passive_has_permanent_inverse_room, passive_has_turn_start_type_recharge,
    passive_has_weakness_overkill_burst, passive_hero_power_bonus_damage,
    passive_shell_bell_heal_on_kill, passive_spell_damage, MatchBattleStats, MatchModifiers,
    PassiveEffect,
};
pub use mechanics::CardAura;
pub use rng::DeterministicRng;
pub use type_chart::{
    apply_type_damage, apply_type_damage_with_inversion, effective_matchup, effectiveness,
    inverse_effectiveness, Effectiveness, TYPE_CHART,
};
pub use types::{
    CardDef, CardFinish, CardInstance, CardKind, EngineError, EntityId, GameAction, GamePhase,
    GameState, HeroClass, HeroState, Keyword, MinionInstance, PendingDiscover, PlayerId,
    PlayerState, PokemonType, PrimaryStatus, Rarity, SecretInstance, StatusKind, TargetRef,
    ValidAction, WeaponState, DEFAULT_HERO_HP, DEFAULT_TYPE_BURST_CHARGES, MAX_BOARD_SIZE,
    MAX_HAND_SIZE, MAX_MANA,
};

use serde::{Deserialize, Serialize};

/// Semantic version of the `pokestone-core` rules engine.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Minimal engine metadata exposed for health checks and handshake diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    pub name: String,
    pub version: String,
}

impl EngineInfo {
    /// Returns metadata for the current `pokestone-core` build.
    pub fn current() -> Self {
        Self {
            name: "pokestone-core".to_string(),
            version: ENGINE_VERSION.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_info_serializes_cleanly() {
        let info = EngineInfo::current();
        let json = serde_json::to_string(&info).expect("serialize EngineInfo");
        let parsed: EngineInfo = serde_json::from_str(&json).expect("deserialize EngineInfo");
        assert_eq!(parsed, info);
    }
}
