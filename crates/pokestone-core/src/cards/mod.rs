//! Standard Core card database (247 collectible cards + tokens), 9 Pokemon class hero powers,
//! executable `CardEffect` engine, and collection-aware 30-card deck validator.

pub mod deck_builder;
pub mod deck_validator;
pub mod hero_powers;

mod class_cards;
mod neutral_cards;
mod tokens;

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::events::GameEvent;
use crate::keywords::{
    apply_status_to_minion, clear_all_statuses_on_minion, freeze_target as apply_freeze_target,
};
use crate::mechanics::{evolves_from, CardAura, CardTrigger, Synergy, TriggerEffect, TriggerEvent};
use crate::types::{
    CardDef, CardFinish, CardInstance, CardKind, EngineError, GameState, HeroClass, Keyword,
    PendingDiscover, PlayerId, PokemonType, PrimaryStatus, Rarity, SecretInstance, StatusKind,
    TargetRef, WeaponState, DEFAULT_TYPE_BURST_CHARGES, MAX_HAND_SIZE, MAX_MANA,
};

pub use deck_builder::{
    auto_build_deck, AutoBuildError, AutoBuildOptions, AutoDeckResult, AutoDeckSummary,
    DeckArchetype, EvolutionPair, SynergyTag,
};
pub use deck_validator::{validate_deck, DeckEntry, DeckError, OwnedCollection, DECK_SIZE};
pub use hero_powers::{
    all_hero_classes, execute_hero_power, hero_class_meta, HeroClassMeta, HeroPowerDef,
    HeroPowerEffect, HERO_POWER_COST, TOKEN_PICHU_ID, WATER_TOTEM_IDS,
};

use hero_powers::{
    apply_damage_to_target, draw_one_card, restore_health_to_target, summon_token_minion,
};

/// Normal (regular) and Golden (shiny) asset keys aligned 1:1 with
/// `apps/web/src/assets/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAssetMeta {
    pub normal_glb: String,
    pub golden_glb: String,
    pub normal_artwork: String,
    pub golden_artwork: String,
    pub normal_sprite: String,
    pub golden_sprite: String,
}

impl CardAssetMeta {
    /// Builds canonical Normal/Golden asset keys for a National Pokedex `dex_id`.
    pub fn for_dex(dex_id: u16) -> Self {
        Self {
            normal_glb: format!("/assets/models/regular/{dex_id}.glb"),
            golden_glb: format!("/assets/models/shiny/{dex_id}.glb"),
            normal_artwork: format!(
                "https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/other/official-artwork/{dex_id}.png"
            ),
            golden_artwork: format!(
                "https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/other/official-artwork/shiny/{dex_id}.png"
            ),
            normal_sprite: format!(
                "https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/other/showdown/{dex_id}.gif"
            ),
            golden_sprite: format!(
                "https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/other/showdown/shiny/{dex_id}.gif"
            ),
        }
    }

    /// Builds non-Pokemon 2D artwork metadata for Spell, Secret, Weapon, and item cards.
    pub fn for_artwork(artwork_path: &str) -> Self {
        let artwork = artwork_path.to_string();
        Self {
            normal_glb: String::new(),
            golden_glb: String::new(),
            normal_artwork: artwork.clone(),
            golden_artwork: artwork.clone(),
            normal_sprite: artwork.clone(),
            golden_sprite: artwork,
        }
    }

    /// Builds canonical painted move artwork metadata (`/ui/moves/<card_id>.webp`)
    /// for collectible Spell, Secret, and Weapon cards with zero Pokemon linkage.
    pub fn for_move(card_id: &str) -> Self {
        Self::for_artwork(&format!("/ui/moves/{card_id}.webp"))
    }

    /// Returns `(glb, artwork, sprite)` paths for the given [`CardFinish`].
    pub fn for_finish(&self, finish: CardFinish) -> (&str, &str, &str) {
        match finish {
            CardFinish::Normal => (&self.normal_glb, &self.normal_artwork, &self.normal_sprite),
            CardFinish::Golden => (&self.golden_glb, &self.golden_artwork, &self.golden_sprite),
        }
    }
}

/// Trigger condition for a face-down Secret card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SecretTrigger {
    OnEnemyAttack,
    OnEnemyPlayMinion,
    OnEnemyCastSpell,
    OnHeroDamaged,
    /// Triggers BEFORE an enemy Super Effective hit lands on a friendly minion,
    /// neutralizing the Super Effective bonus to x1.
    OnIncomingSuperEffective,
    /// Triggers AFTER a friendly minion takes >= 1 Super Effective damage.
    OnSuperEffectiveDamageTaken,
}

/// Target scope for [`CardEffect::InflictStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatusTargetScope {
    /// Inflict status on the explicitly targeted enemy minion (ignored if targeting a Hero).
    TargetEnemyMinion,
    /// Inflict status on all living enemy minions.
    AllEnemyMinions,
    /// Inflict status on one random living enemy minion (preferring eligible non-immune targets).
    RandomEnemyMinion,
}

/// Executable card effect specification. Every variant is implemented in [`execute_card_effect`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardEffect {
    /// Pure stat/keyword minion (e.g. Taunt, DivineShield, Charge, Rush, Windfury, Stealth, Lifesteal, Poisonous, SpellDamage).
    Vanilla,
    /// Deal `amount` damage to a target (defaults to enemy hero if no target provided), optionally freezing it.
    DealDamage { amount: i32, freeze: bool },
    /// Deal `amount` damage to an enemy minion (optionally undamaged only, optionally drawing a card if killed).
    DealDamageToMinion {
        amount: i32,
        undamaged_only: bool,
        draw_if_killed: bool,
    },
    /// Deal damage equal to the caster's current Armor to an enemy minion.
    DamageByArmor,
    /// Deal `amount` damage directly to the enemy hero.
    DealDamageToEnemyHero { amount: i32 },
    /// Deal `amount` damage to all enemy minions (and optionally enemy hero), optionally freezing hit targets.
    DealDamageAoe {
        amount: i32,
        include_hero: bool,
        freeze: bool,
    },
    /// Deal `amount` damage to all minions on both sides of the board.
    DealDamageAllMinions { amount: i32 },
    /// Restore `amount` Health to a target (defaults to friendly hero if no target provided).
    RestoreHealth { amount: i32 },
    /// Restore `amount` Health to all friendly characters (hero + minions).
    RestoreAllFriendly { amount: i32 },
    /// Restores the caster's own hero, whatever the card targets.
    RestoreHeroHealth { amount: i32 },
    /// Grant `amount` Armor to the caster's hero.
    GainArmor { amount: u32 },
    /// Draw `count` cards, optionally dealing `self_damage` to the caster's hero.
    DrawCards { count: usize, self_damage: i32 },
    /// Summon `count` copies of `token_card_id` onto the caster's board.
    SummonToken { token_card_id: String, count: usize },
    /// Buff a target friendly minion (or first friendly minion) by `+attack/+health` and optional keyword.
    BuffMinion {
        attack: i32,
        health: i32,
        grant_keyword: Option<Keyword>,
    },
    /// Buff all friendly minions by `+attack/+health`.
    BuffAllFriendly { attack: i32, health: i32 },
    /// Silence a target enemy minion (or first enemy minion).
    SilenceTarget,
    /// Freeze a target enemy character, or all enemies when `all_enemies` is true.
    FreezeEnemies { all_enemies: bool },
    /// Inflict a Pokemon status condition on enemy minion(s).
    InflictStatus {
        status: StatusKind,
        scope: StatusTargetScope,
    },
    /// Destroy a target enemy minion (or the highest-attack enemy minion).
    DestroyTargetMinion,
    /// Destroy a damaged enemy minion.
    DestroyDamagedMinion,
    /// Destroy an enemy minion with attack >= `min_attack`.
    DestroyMinionWithMinAttack { min_attack: i32 },
    /// Destroy all minions on both sides of the board.
    DestroyAllMinions,
    /// Return a target enemy minion to its owner's hand (or destroy it if their hand is full).
    BounceToHand,
    /// Permanently reduce a target enemy minion's Attack by `amount` (clamped at 0).
    ReduceAttack { amount: i32 },
    /// Equip a weapon with the specified attack and durability.
    EquipWeapon { attack: i32, durability: u32 },
    /// Give your equipped weapon `+attack/+durability`, or equip a fallback weapon if unarmed.
    UpgradeWeapon {
        attack: i32,
        durability: u32,
        fallback_attack: i32,
        fallback_durability: u32,
    },
    /// Evolve a friendly minion into its next stage (if one exists), or buff and draw instead.
    EvolveMinion {
        fallback_attack: i32,
        fallback_health: i32,
        fallback_draw: usize,
    },
    /// Secret trigger payload: counters an opponent's spell (maps to `SecretBehavior::Counterspell`).
    CounterSpell,
    /// Secret trigger payload: deals `damage` to all enemies when the opponent attacks your hero.
    ExplosiveTrap { damage: i32 },
    /// Secret trigger payload: redirects an enemy hero attack to a random other character.
    RedirectAttack,
    /// Gain `amount` temporary mana crystals this turn (capped at `MAX_MANA`).
    GainTempMana { amount: u8 },
    /// Gain `amount` permanent max mana crystal (capped at `MAX_MANA`).
    RampMana { amount: u8 },
    /// Present 3 deterministic Discover choices from the Standard Core database.
    DiscoverCard { class_filter: Option<HeroClass> },
    /// Execute `base`, and also execute `bonus` if `cards_played_this_turn > 0`.
    Combo {
        base: Box<CardEffect>,
        bonus: Box<CardEffect>,
    },
    /// Execute `option_a` (choice 0) or `option_b` (choice 1).
    ChooseOne {
        option_a: Box<CardEffect>,
        option_b: Box<CardEffect>,
    },
    /// Register a face-down Secret with its trigger condition and executable trigger effect.
    Secret {
        trigger: SecretTrigger,
        on_trigger: Box<CardEffect>,
    },
    /// Execute a sequence of effects in order.
    Compound(Vec<CardEffect>),
    /// Change a target minion's Pokemon type (friendly or enemy when `friendly_only == false`).
    ChangeMinionType {
        new_type: PokemonType,
        friendly_only: bool,
    },
    /// Grant Type Guard to all friendly minions until the start of your next turn.
    GrantAllFriendlyTypeGuard,
    /// Invert type effectiveness matchups (`x2 <-> x0.5`, `x0 -> x2`) for `turns` turns.
    ActivateInverseRoom { turns: u8 },
    /// Remove up to `amount` Type Energy charges from the opponent.
    DrainOpponentTypeEnergy { amount: u8 },
    /// Restore up to `amount` Type Energy charges (up to default cap) for the controller.
    GainTypeEnergy { amount: u8 },
    /// Battle Tower Catch Ball: attempt to capture a target enemy collectible Pokémon.
    /// Higher missing HP increases catch rate; `ball_bonus_pct` boosts catch probability.
    CatchEnemyMinion { ball_bonus_pct: u8 },
}

/// Which characters a card may be aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetRule {
    Any,
    Enemy,
    EnemyMinion,
    UndamagedEnemyMinion,
    DamagedEnemyMinion,
    EnemyMinionWithMinAttack(i32),
    FriendlyMinion,
    AnyMinion,
}

impl CardEffect {
    /// What the player has to choose for this effect, or `None` when it needs no target.
    pub fn target_rule(&self, choose_one_index: usize, combo_active: bool) -> Option<TargetRule> {
        match self {
            CardEffect::DealDamage { .. } | CardEffect::RestoreHealth { .. } => Some(TargetRule::Any),
            CardEffect::DealDamageToMinion { undamaged_only, .. } => Some(if *undamaged_only {
                TargetRule::UndamagedEnemyMinion
            } else {
                TargetRule::EnemyMinion
            }),
            CardEffect::FreezeEnemies { all_enemies: false } => Some(TargetRule::Enemy),
            CardEffect::InflictStatus {
                scope: StatusTargetScope::TargetEnemyMinion,
                ..
            } => Some(TargetRule::EnemyMinion),
            CardEffect::DestroyTargetMinion
            | CardEffect::SilenceTarget
            | CardEffect::DamageByArmor
            | CardEffect::BounceToHand
            | CardEffect::ReduceAttack { .. }
            | CardEffect::CatchEnemyMinion { .. } => Some(TargetRule::EnemyMinion),
            CardEffect::DestroyDamagedMinion => Some(TargetRule::DamagedEnemyMinion),
            CardEffect::DestroyMinionWithMinAttack { min_attack } => {
                Some(TargetRule::EnemyMinionWithMinAttack(*min_attack))
            }
            CardEffect::BuffMinion { .. } | CardEffect::EvolveMinion { .. } => {
                Some(TargetRule::FriendlyMinion)
            }
            CardEffect::ChangeMinionType { friendly_only, .. } => Some(if *friendly_only {
                TargetRule::FriendlyMinion
            } else {
                TargetRule::AnyMinion
            }),
            CardEffect::Combo { base, bonus } => base
                .target_rule(choose_one_index, combo_active)
                .or_else(|| bonus.target_rule(choose_one_index, combo_active).filter(|_| combo_active)),
            CardEffect::ChooseOne { option_a, option_b } => {
                let chosen = if choose_one_index == 1 { option_b } else { option_a };
                chosen.target_rule(choose_one_index, combo_active)
            }
            CardEffect::Compound(steps) => {
                steps.iter().find_map(|step| step.target_rule(choose_one_index, combo_active))
            }
            _ => None,
        }
    }

    /// A Type Burst only changes damage, so cards without any cannot spend one.
    pub fn deals_damage(&self) -> bool {
        match self {
            CardEffect::DealDamage { .. }
            | CardEffect::DealDamageToMinion { .. }
            | CardEffect::DamageByArmor
            | CardEffect::DealDamageToEnemyHero { .. }
            | CardEffect::DealDamageAoe { .. }
            | CardEffect::DealDamageAllMinions { .. } => true,
            CardEffect::Combo { base, bonus } => base.deals_damage() || bonus.deals_damage(),
            CardEffect::ChooseOne { option_a, option_b } => {
                option_a.deals_damage() || option_b.deals_damage()
            }
            CardEffect::Compound(steps) => steps.iter().any(CardEffect::deals_damage),
            _ => false,
        }
    }

    /// True when this effect can deal damage to at least one Minion for the chosen `target`.
    /// Heroes are defensively typeless (always x1), so hero-only effects cannot spend Type Burst.
    pub fn deals_minion_damage(&self, target: Option<TargetRef>) -> bool {
        self.deals_minion_damage_with_context(target, None, true)
    }

    /// Context-aware version of [`Self::deals_minion_damage`] that inspects only the active
    /// `ChooseOne` / `Combo` branch.
    pub fn deals_minion_damage_with_context(
        &self,
        target: Option<TargetRef>,
        choose_one_index: Option<usize>,
        combo_active: bool,
    ) -> bool {
        match self {
            CardEffect::DealDamage { .. }
            | CardEffect::DealDamageToMinion { .. }
            | CardEffect::DamageByArmor => matches!(target, Some(TargetRef::Minion(_))),
            CardEffect::DealDamageToEnemyHero { .. } => false,
            CardEffect::DealDamageAoe { .. } | CardEffect::DealDamageAllMinions { .. } => true,
            CardEffect::Combo { base, bonus } => {
                base.deals_minion_damage_with_context(target, choose_one_index, combo_active)
                    || (combo_active
                        && bonus.deals_minion_damage_with_context(
                            target,
                            choose_one_index,
                            combo_active,
                        ))
            }
            CardEffect::ChooseOne { option_a, option_b } => match choose_one_index {
                Some(0) => {
                    option_a.deals_minion_damage_with_context(target, choose_one_index, combo_active)
                }
                Some(1) => {
                    option_b.deals_minion_damage_with_context(target, choose_one_index, combo_active)
                }
                _ => {
                    option_a.deals_minion_damage_with_context(target, choose_one_index, combo_active)
                        || option_b.deals_minion_damage_with_context(
                            target,
                            choose_one_index,
                            combo_active,
                        )
                }
            },
            CardEffect::Compound(steps) => steps
                .iter()
                .any(|s| s.deals_minion_damage_with_context(target, choose_one_index, combo_active)),
            _ => false,
        }
    }
}

/// Observable summary of state changes caused by executing a card or hero power effect.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectOutcome {
    pub damage_dealt: i32,
    pub healing_applied: i32,
    pub armor_gained: u32,
    pub temp_hero_attack_gained: i32,
    pub cards_drawn: usize,
    pub minions_summoned: usize,
    pub minions_buffed: usize,
    pub minions_destroyed: usize,
    pub minions_bounced: usize,
    pub minions_debuffed: usize,
    pub minions_evolved: usize,
    pub minions_silenced: usize,
    pub targets_frozen: usize,
    pub statuses_applied: usize,
    pub weapon_equipped: bool,
    pub weapon_buffed: bool,
    pub mana_gained: u8,
    pub discover_options_created: usize,
    pub secret_registered: bool,
    pub type_effects_applied: usize,
}

/// Full card record stored in [`CardDatabase`]: core definition + Normal/Golden asset metadata + executable effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardEntry {
    pub def: CardDef,
    pub assets: CardAssetMeta,
    pub effect: CardEffect,
    pub trigger: Option<CardTrigger>,
    pub synergy: Option<Synergy>,
    #[serde(default)]
    pub aura: Option<CardAura>,
}

impl CardEntry {
    /// Adds an ongoing ability that works while the minion is on the board.
    pub(crate) fn whenever(mut self, on: TriggerEvent, effect: TriggerEffect) -> Self {
        self.trigger = Some(CardTrigger { on, effect });
        self
    }

    /// Adds a Battlecry that needs another friendly minion of `pokemon_type`.
    pub(crate) fn with_ally(mut self, pokemon_type: PokemonType, effect: CardEffect) -> Self {
        self.synergy = Some(Synergy { pokemon_type, effect });
        self
    }

    /// Adds a passive board aura active while this minion is not silenced.
    pub(crate) fn with_aura(mut self, aura: CardAura) -> Self {
        self.aura = Some(aura);
        self
    }

    /// Appends an additional keyword to this card's definition if not already present.
    pub(crate) fn with_keyword(mut self, keyword: Keyword) -> Self {
        if !self.def.keywords.contains(&keyword) {
            self.def.keywords.push(keyword);
        }
        self
    }
}

/// Authoritative in-memory Standard Core card database (247 collectible cards + non-collectible tokens).
#[derive(Debug, Clone)]
pub struct CardDatabase {
    cards: Vec<CardEntry>,
    by_id: HashMap<String, usize>,
}

static STANDARD_CORE_DB: OnceLock<CardDatabase> = OnceLock::new();

impl CardDatabase {
    /// Returns the lazily initialized global Standard Core card database.
    pub fn standard_core() -> &'static CardDatabase {
        STANDARD_CORE_DB.get_or_init(|| {
            let mut cards = Vec::with_capacity(253);
            cards.extend(class_cards::all_class_cards());
            cards.extend(neutral_cards::all_neutral_cards());
            cards.extend(tokens::token_cards());

            let mut by_id = HashMap::with_capacity(cards.len());
            for (idx, card) in cards.iter().enumerate() {
                let prev = by_id.insert(card.def.id.clone(), idx);
                assert!(
                    prev.is_none(),
                    "duplicate card_id in CardDatabase: {}",
                    card.def.id
                );
            }
            Self { cards, by_id }
        })
    }

    /// Returns all cards in the database (collectible + tokens).
    pub fn all_cards(&self) -> &[CardEntry] {
        &self.cards
    }

    /// Iterates over all collectible cards (exact 247 in Standard Core).
    pub fn collectible_cards(&self) -> impl Iterator<Item = &CardEntry> {
        self.cards.iter().filter(|c| c.def.collectible)
    }

    /// Iterates over all non-collectible token cards.
    pub fn token_cards(&self) -> impl Iterator<Item = &CardEntry> {
        self.cards.iter().filter(|c| !c.def.collectible)
    }

    /// Looks up a card by its canonical `card_id`.
    pub fn get(&self, card_id: &str) -> Option<&CardEntry> {
        self.by_id.get(card_id).map(|&idx| &self.cards[idx])
    }

    /// Returns all collectible cards belonging to a specific `HeroClass`.
    pub fn class_cards(&self, class: HeroClass) -> Vec<&CardEntry> {
        self.collectible_cards()
            .filter(|c| c.def.class == Some(class))
            .collect()
    }

    /// Returns all collectible Neutral cards.
    pub fn neutral_cards(&self) -> Vec<&CardEntry> {
        self.collectible_cards()
            .filter(|c| c.def.class.is_none())
            .collect()
    }
}

/// Executes a card's [`CardEffect`] against `GameState` deterministically.
pub fn execute_card_effect(
    state: &mut GameState,
    player: PlayerId,
    card: &CardEntry,
    target: Option<TargetRef>,
    choose_one_index: Option<usize>,
) -> Result<EffectOutcome, EngineError> {
    let mut outcome = EffectOutcome::default();
    execute_effect_inner(
        state,
        player,
        card,
        &card.effect,
        target,
        choose_one_index,
        &mut outcome,
    )?;
    Ok(outcome)
}

fn execute_effect_inner(
    state: &mut GameState,
    player: PlayerId,
    card: &CardEntry,
    effect: &CardEffect,
    target: Option<TargetRef>,
    choose_one_index: Option<usize>,
    outcome: &mut EffectOutcome,
) -> Result<(), EngineError> {
    let opponent = player.opponent();
    let attack_type = card.def.pokemon_type;
    let spell_dmg = if matches!(card.def.kind, CardKind::Spell | CardKind::Secret) {
        crate::keywords::total_spell_damage(state, player)
    } else {
        0
    };

    match effect {
        CardEffect::Vanilla
        | CardEffect::CounterSpell
        | CardEffect::ExplosiveTrap { .. }
        | CardEffect::RedirectAttack => {}
        CardEffect::DealDamage { amount, freeze } => {
            let resolved = target.unwrap_or(TargetRef::Hero(opponent));
            let dmg = apply_damage_to_target(
                state,
                Some(TargetRef::Hero(player)),
                resolved,
                amount.saturating_add(spell_dmg).max(0),
                attack_type,
                false,
            )?;
            outcome.damage_dealt += dmg;
            if *freeze && apply_freeze_target(state, resolved) {
                outcome.targets_frozen += 1;
            }
        }
        CardEffect::DealDamageToMinion {
            amount,
            undamaged_only,
            draw_if_killed,
        } => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state
                    .player(opponent)
                    .board
                    .iter()
                    .find(|m| !*undamaged_only || m.health == m.max_health)
                    .map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                let dmg = apply_damage_to_target(
                    state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Minion(eid),
                    amount.saturating_add(spell_dmg).max(0),
                    attack_type,
                    false,
                )?;
                outcome.damage_dealt += dmg;
                if *draw_if_killed
                    && dmg > 0
                    && !state
                        .player(opponent)
                        .board
                        .iter()
                        .any(|m| m.entity_id == eid)
                    && draw_one_card(state, player)
                {
                    outcome.cards_drawn += 1;
                }
            }
        }
        CardEffect::DamageByArmor => {
            let amount = (state.player(player).hero.armor as i32)
                .saturating_add(spell_dmg)
                .max(0);
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state.player(opponent).board.first().map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                let dmg = apply_damage_to_target(
                    state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Minion(eid),
                    amount,
                    attack_type,
                    false,
                )?;
                outcome.damage_dealt += dmg;
            }
        }
        CardEffect::DealDamageToEnemyHero { amount } => {
            let dmg = apply_damage_to_target(
                state,
                Some(TargetRef::Hero(player)),
                TargetRef::Hero(opponent),
                amount.saturating_add(spell_dmg).max(0),
                attack_type,
                false,
            )?;
            outcome.damage_dealt += dmg;
        }
        CardEffect::DealDamageAoe {
            amount,
            include_hero,
            freeze,
        } => {
            let enemy_minion_ids: Vec<_> = state
                .player(opponent)
                .board
                .iter()
                .map(|m| m.entity_id)
                .collect();
            for eid in enemy_minion_ids {
                let dmg = apply_damage_to_target(
                    state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Minion(eid),
                    amount.saturating_add(spell_dmg).max(0),
                    attack_type,
                    false,
                )?;
                outcome.damage_dealt += dmg;
                if *freeze && apply_freeze_target(state, TargetRef::Minion(eid)) {
                    outcome.targets_frozen += 1;
                }
            }
            if *include_hero {
                let dmg = apply_damage_to_target(
                    state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Hero(opponent),
                    amount.saturating_add(spell_dmg).max(0),
                    attack_type,
                    false,
                )?;
                outcome.damage_dealt += dmg;
                if *freeze && apply_freeze_target(state, TargetRef::Hero(opponent)) {
                    outcome.targets_frozen += 1;
                }
            }
        }
        CardEffect::DealDamageAllMinions { amount } => {
            let all_ids: Vec<_> = state
                .player(PlayerId::P1)
                .board
                .iter()
                .chain(state.player(PlayerId::P2).board.iter())
                .map(|m| m.entity_id)
                .collect();
            for eid in all_ids {
                let dmg = apply_damage_to_target(
                    state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Minion(eid),
                    amount.saturating_add(spell_dmg).max(0),
                    attack_type,
                    false,
                )?;
                outcome.damage_dealt += dmg;
            }
        }
        CardEffect::RestoreHealth { amount } => {
            let resolved = target.unwrap_or(TargetRef::Hero(player));
            let healed = restore_health_to_target(
                state,
                Some(TargetRef::Hero(player)),
                resolved,
                *amount,
            )?;
            outcome.healing_applied += healed;
        }
        CardEffect::RestoreHeroHealth { amount } => {
            let hero = TargetRef::Hero(player);
            outcome.healing_applied += restore_health_to_target(state, Some(hero), hero, *amount)?;
        }
        CardEffect::RestoreAllFriendly { amount } => {
            let healed_hero = restore_health_to_target(
                state,
                Some(TargetRef::Hero(player)),
                TargetRef::Hero(player),
                *amount,
            )?;
            outcome.healing_applied += healed_hero;
            let friendly_ids: Vec<_> = state
                .player(player)
                .board
                .iter()
                .map(|m| m.entity_id)
                .collect();
            for eid in friendly_ids {
                let healed = restore_health_to_target(
                    state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Minion(eid),
                    *amount,
                )?;
                outcome.healing_applied += healed;
            }
        }
        CardEffect::GainArmor { amount } => {
            state.player_mut(player).hero.armor += *amount;
            outcome.armor_gained += *amount;
        }
        CardEffect::DrawCards { count, self_damage } => {
            if *self_damage > 0 {
                let dmg = apply_damage_to_target(
                    state,
                    Some(TargetRef::Hero(player)),
                    TargetRef::Hero(player),
                    *self_damage,
                    attack_type,
                    false,
                )?;
                outcome.damage_dealt += dmg;
            }
            for _ in 0..*count {
                if draw_one_card(state, player) {
                    outcome.cards_drawn += 1;
                }
            }
        }
        CardEffect::SummonToken {
            token_card_id,
            count,
        } => {
            for _ in 0..*count {
                let before = state.player(player).board.len();
                summon_token_minion(state, player, token_card_id)?;
                if state.player(player).board.len() > before {
                    outcome.minions_summoned += 1;
                }
            }
        }
        CardEffect::BuffMinion {
            attack,
            health,
            grant_keyword,
        } => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state.player(player).board.first().map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                for pid in [player, opponent] {
                    if let Some(m) = state
                        .player_mut(pid)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        m.attack = (m.attack + *attack).max(0);
                        m.health += *health;
                        m.max_health += *health;
                        if let Some(kw) = grant_keyword {
                            if !m.keywords.contains(kw) {
                                m.keywords.push(*kw);
                            }
                            if *kw == Keyword::DivineShield {
                                m.divine_shield = true;
                            }
                            if *kw == Keyword::Stealth {
                                m.stealth = true;
                            }
                        }
                        outcome.minions_buffed += 1;
                        break;
                    }
                }
            }
        }
        CardEffect::BuffAllFriendly { attack, health } => {
            for m in &mut state.player_mut(player).board {
                m.attack = (m.attack + *attack).max(0);
                m.health += *health;
                m.max_health += *health;
                outcome.minions_buffed += 1;
            }
        }
        CardEffect::SilenceTarget => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state.player(opponent).board.first().map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                for pid in [opponent, player] {
                    if let Some(m) = state
                        .player_mut(pid)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        m.keywords.clear();
                        m.divine_shield = false;
                        m.stealth = false;
                        clear_all_statuses_on_minion(m);
                        m.spell_damage = 0;
                        m.silenced = true;
                        outcome.minions_silenced += 1;
                        break;
                    }
                }
            }
        }
        CardEffect::FreezeEnemies { all_enemies } => {
            if *all_enemies {
                let ids: Vec<_> = state
                    .player(opponent)
                    .board
                    .iter()
                    .map(|m| m.entity_id)
                    .collect();
                for eid in ids {
                    if apply_freeze_target(state, TargetRef::Minion(eid)) {
                        outcome.targets_frozen += 1;
                    }
                }
                if apply_freeze_target(state, TargetRef::Hero(opponent)) {
                    outcome.targets_frozen += 1;
                }
            } else {
                let resolved = target.unwrap_or_else(|| {
                    state
                        .player(opponent)
                        .board
                        .first()
                        .map(|m| TargetRef::Minion(m.entity_id))
                        .unwrap_or(TargetRef::Hero(opponent))
                });
                if apply_freeze_target(state, resolved) {
                    outcome.targets_frozen += 1;
                }
            }
        }
        CardEffect::InflictStatus { status, scope } => {
            let applied = execute_inflict_status(state, opponent, *status, *scope, target);
            outcome.statuses_applied += applied;
        }
        CardEffect::DestroyTargetMinion => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state
                    .player(opponent)
                    .board
                    .iter()
                    .max_by_key(|m| m.attack)
                    .map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                for pid in [opponent, player] {
                    if let Some(pos) = state
                        .player(pid)
                        .board
                        .iter()
                        .position(|m| m.entity_id == eid)
                    {
                        let dead = state.player_mut(pid).board.remove(pos);
                        state.event_queue.push(GameEvent::MinionDied {
                            owner: pid,
                            entity_id: dead.entity_id,
                            card_id: dead.card_id,
                            summon_seq: dead.summon_seq,
                        });
                        outcome.minions_destroyed += 1;
                        break;
                    }
                }
            }
        }
        CardEffect::DestroyDamagedMinion => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state
                    .player(opponent)
                    .board
                    .iter()
                    .find(|m| m.health < m.max_health)
                    .map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                if let Some(pos) = state
                    .player(opponent)
                    .board
                    .iter()
                    .position(|m| m.entity_id == eid && m.health < m.max_health)
                {
                    let dead = state.player_mut(opponent).board.remove(pos);
                    state.event_queue.push(GameEvent::MinionDied {
                        owner: opponent,
                        entity_id: dead.entity_id,
                        card_id: dead.card_id,
                        summon_seq: dead.summon_seq,
                    });
                    outcome.minions_destroyed += 1;
                }
            }
        }
        CardEffect::DestroyMinionWithMinAttack { min_attack } => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state
                    .player(opponent)
                    .board
                    .iter()
                    .filter(|m| m.attack >= *min_attack)
                    .max_by_key(|m| m.attack)
                    .map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                if let Some(pos) = state
                    .player(opponent)
                    .board
                    .iter()
                    .position(|m| m.entity_id == eid && m.attack >= *min_attack)
                {
                    let dead = state.player_mut(opponent).board.remove(pos);
                    state.event_queue.push(GameEvent::MinionDied {
                        owner: opponent,
                        entity_id: dead.entity_id,
                        card_id: dead.card_id,
                        summon_seq: dead.summon_seq,
                    });
                    outcome.minions_destroyed += 1;
                }
            }
        }
        CardEffect::DestroyAllMinions => {
            for pid in [PlayerId::P1, PlayerId::P2] {
                let removed: Vec<_> = state.player_mut(pid).board.drain(..).collect();
                for dead in removed {
                    state.event_queue.push(GameEvent::MinionDied {
                        owner: pid,
                        entity_id: dead.entity_id,
                        card_id: dead.card_id,
                        summon_seq: dead.summon_seq,
                    });
                    outcome.minions_destroyed += 1;
                }
            }
        }
        CardEffect::BounceToHand => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state.player(opponent).board.first().map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                for pid in [opponent, player] {
                    if let Some(pos) = state
                        .player(pid)
                        .board
                        .iter()
                        .position(|m| m.entity_id == eid)
                    {
                        let bounced = state.player_mut(pid).board.remove(pos);
                        if state.player(pid).hand.len() < MAX_HAND_SIZE {
                            let new_eid = state.alloc_entity_id();
                            let base_cost = CardDatabase::standard_core()
                                .get(&bounced.card_id)
                                .map_or(1, |e| e.def.cost);
                            state.player_mut(pid).hand.push(CardInstance {
                                entity_id: new_eid,
                                card_id: bounced.card_id.clone(),
                                finish: bounced.finish,
                                cost: base_cost,
                                owner: pid,
                            });
                            state.event_queue.push(GameEvent::MinionReturnedToHand {
                                owner: pid,
                                entity_id: new_eid,
                                card_id: bounced.card_id,
                            });
                            outcome.minions_bounced += 1;
                        } else {
                            state.event_queue.push(GameEvent::MinionDied {
                                owner: pid,
                                entity_id: bounced.entity_id,
                                card_id: bounced.card_id,
                                summon_seq: bounced.summon_seq,
                            });
                            outcome.minions_destroyed += 1;
                        }
                        break;
                    }
                }
            }
        }
        CardEffect::ReduceAttack { amount } => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state.player(opponent).board.first().map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                for pid in [opponent, player] {
                    if let Some(m) = state
                        .player_mut(pid)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        m.attack = (m.attack - *amount).max(0);
                        outcome.minions_debuffed += 1;
                        break;
                    }
                }
            }
        }
        CardEffect::EquipWeapon { attack, durability } => {
            let eid = state.alloc_entity_id();
            if let Some(old) = state.player_mut(player).hero.weapon.take() {
                state.event_queue.push(GameEvent::WeaponDestroyed {
                    player,
                    entity_id: old.entity_id,
                    card_id: old.card_id,
                });
            }
            state.player_mut(player).hero.weapon = Some(WeaponState {
                entity_id: eid,
                card_id: card.def.id.clone(),
                pokemon_type: card.def.pokemon_type,
                attack: *attack,
                durability: *durability,
                keywords: card.def.keywords.clone(),
            });
            state.event_queue.push(GameEvent::WeaponEquipped {
                player,
                entity_id: eid,
                card_id: card.def.id.clone(),
            });
            outcome.weapon_equipped = true;
        }
        CardEffect::UpgradeWeapon {
            attack,
            durability,
            fallback_attack,
            fallback_durability,
        } => {
            if let Some(w) = state.player_mut(player).hero.weapon.as_mut() {
                w.attack = (w.attack + *attack).max(0);
                w.durability = w.durability.saturating_add(*durability);
                outcome.weapon_buffed = true;
            } else {
                let eid = state.alloc_entity_id();
                state.player_mut(player).hero.weapon = Some(WeaponState {
                    entity_id: eid,
                    card_id: card.def.id.clone(),
                    pokemon_type: card.def.pokemon_type,
                    attack: *fallback_attack,
                    durability: *fallback_durability,
                    keywords: Vec::new(),
                });
                state.event_queue.push(GameEvent::WeaponEquipped {
                    player,
                    entity_id: eid,
                    card_id: card.def.id.clone(),
                });
                outcome.weapon_equipped = true;
            }
        }
        CardEffect::EvolveMinion {
            fallback_attack,
            fallback_health,
            fallback_draw,
        } => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state.player(player).board.first().map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                if let Some(slot) = state
                    .player(player)
                    .board
                    .iter()
                    .position(|m| m.entity_id == eid)
                {
                    let db = CardDatabase::standard_core();
                    let before = state.player(player).board[slot].clone();
                    let base_entry = db.get(&before.card_id);
                    let player_class = state.player(player).hero.class;
                    let next_entry = base_entry.and_then(|base| {
                        let mut candidates: Vec<&CardEntry> = db
                            .collectible_cards()
                            .filter(|c| {
                                c.def.kind == CardKind::Minion
                                    && evolves_from(c.def.dex_id) == Some(base.def.dex_id)
                            })
                            .collect();
                        candidates.sort_by(|a, b| a.def.id.cmp(&b.def.id));
                        if candidates.is_empty() {
                            return None;
                        }
                        if let Some(same_class) =
                            candidates.iter().find(|c| c.def.class == Some(player_class))
                        {
                            return Some(*same_class);
                        }
                        let idx = state.rng.gen_range_usize(0..candidates.len());
                        Some(candidates[idx])
                    });
                    if let Some(next) = next_entry {
                        let base_atk = base_entry.and_then(|e| e.def.attack).unwrap_or(0);
                        let base_hp = base_entry.and_then(|e| e.def.health).unwrap_or(1);
                        let base_kws = base_entry.map_or(&[][..], |e| &e.def.keywords);
                        let mut keywords = next.def.keywords.clone();
                        for kw in &before.keywords {
                            if !base_kws.contains(kw) && !keywords.contains(kw) {
                                keywords.push(*kw);
                            }
                        }
                        let burn_restore = match before.status {
                            Some(PrimaryStatus::Burn { attack_penalty }) => attack_penalty,
                            _ => 0,
                        };
                        let new_max_hp =
                            (next.def.health.unwrap_or(1) + before.max_health - base_hp + 1).max(1);
                        let new_atk = (next.def.attack.unwrap_or(0)
                            + (before.attack + burn_restore)
                            - base_atk
                            + 1)
                        .max(0);
                        let m = &mut state.player_mut(player).board[slot];
                        m.card_id = next.def.id.clone();
                        m.pokemon_type = next.def.pokemon_type;
                        m.attack = new_atk;
                        m.health = new_max_hp;
                        m.max_health = new_max_hp;
                        m.spell_damage = next.def.spell_damage;
                        m.divine_shield =
                            next.def.keywords.contains(&Keyword::DivineShield) || before.divine_shield;
                        m.stealth =
                            next.def.keywords.contains(&Keyword::Stealth) || before.stealth;
                        m.keywords = keywords;
                        m.frozen = false;
                        m.status = None;
                        m.confused_turns = 0;
                        m.silenced = false;
                        state.event_queue.push(GameEvent::MinionEvolved {
                            player,
                            entity_id: before.entity_id,
                            from_card_id: before.card_id,
                            card_id: next.def.id.clone(),
                        });
                        outcome.minions_evolved += 1;
                    } else {
                        let m = &mut state.player_mut(player).board[slot];
                        m.attack = (m.attack + *fallback_attack).max(0);
                        m.health += *fallback_health;
                        m.max_health += *fallback_health;
                        outcome.minions_buffed += 1;
                        for _ in 0..*fallback_draw {
                            if draw_one_card(state, player) {
                                outcome.cards_drawn += 1;
                            }
                        }
                    }
                }
            }
        }
        CardEffect::GainTempMana { amount } => {
            let p = state.player_mut(player);
            let before = p.mana;
            p.mana = (p.mana + *amount).min(MAX_MANA);
            outcome.mana_gained += p.mana.saturating_sub(before);
        }
        CardEffect::RampMana { amount } => {
            let p = state.player_mut(player);
            let before = p.max_mana;
            p.max_mana = (p.max_mana + *amount).min(MAX_MANA);
            outcome.mana_gained += p.max_mana.saturating_sub(before);
        }
        CardEffect::DiscoverCard { class_filter } => {
            let db = CardDatabase::standard_core();
            let pool: Vec<String> = db
                .collectible_cards()
                .filter(|c| match class_filter {
                    Some(cls) => c.def.class == Some(*cls),
                    None => true,
                })
                .map(|c| c.def.id.clone())
                .collect();
            let mut options = Vec::new();
            let mut remaining = pool;
            while options.len() < 3 && !remaining.is_empty() {
                let idx = state.rng.gen_range_usize(0..remaining.len());
                options.push(remaining.swap_remove(idx));
            }
            outcome.discover_options_created += options.len();
            state.pending_discover = Some(PendingDiscover { player, options });
        }
        CardEffect::Combo { base, bonus } => {
            if state.player(player).cards_played_this_turn > 0 {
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
                    return execute_effect_inner(
                        state,
                        player,
                        card,
                        &combined,
                        target,
                        choose_one_index,
                        outcome,
                    );
                }
            }
            execute_effect_inner(state, player, card, base, target, choose_one_index, outcome)?;
            if state.player(player).cards_played_this_turn > 0 {
                execute_effect_inner(
                    state,
                    player,
                    card,
                    bonus,
                    target,
                    choose_one_index,
                    outcome,
                )?;
            }
        }
        CardEffect::ChooseOne { option_a, option_b } => {
            let chosen = if choose_one_index == Some(1) {
                option_b
            } else {
                option_a
            };
            execute_effect_inner(
                state,
                player,
                card,
                chosen,
                target,
                choose_one_index,
                outcome,
            )?;
        }
        CardEffect::Secret {
            trigger: _,
            on_trigger,
        } => {
            let eid = state.alloc_entity_id();
            let seq = state.alloc_summon_seq();
            state.player_mut(player).secrets.push(SecretInstance {
                entity_id: eid,
                card_id: card.def.id.clone(),
                owner: player,
                pokemon_type: card.def.pokemon_type,
                play_seq: seq,
            });
            outcome.secret_registered = true;
            // Verify the secret's trigger payload is also executable (no-op check only if invoked via trigger).
            let _ = on_trigger;
        }
        CardEffect::Compound(effects) => {
            for sub in effects {
                execute_effect_inner(state, player, card, sub, target, choose_one_index, outcome)?;
            }
        }
        CardEffect::ChangeMinionType {
            new_type,
            friendly_only,
        } => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => {
                    if *friendly_only {
                        state.player(player).board.first().map(|m| m.entity_id)
                    } else {
                        state
                            .player(opponent)
                            .board
                            .first()
                            .or_else(|| state.player(player).board.first())
                            .map(|m| m.entity_id)
                    }
                }
            };
            if let Some(eid) = target_eid {
                for pid in [player, opponent] {
                    if let Some(m) = state
                        .player_mut(pid)
                        .board
                        .iter_mut()
                        .find(|m| m.entity_id == eid)
                    {
                        let from = m.pokemon_type;
                        m.pokemon_type = *new_type;
                        state.event_queue.push(GameEvent::TypeChanged {
                            target: TargetRef::Minion(eid),
                            from,
                            to: *new_type,
                        });
                        outcome.type_effects_applied += 1;
                        break;
                    }
                }
            }
        }
        CardEffect::GrantAllFriendlyTypeGuard => {
            for m in &mut state.player_mut(player).board {
                m.type_guard = true;
                outcome.type_effects_applied += 1;
            }
        }
        CardEffect::ActivateInverseRoom { turns } => {
            state.inverse_type_turns = state.inverse_type_turns.max(*turns);
            state.event_queue.push(GameEvent::InverseRoomActivated {
                player,
                turns: *turns,
            });
            outcome.type_effects_applied += 1;
        }
        CardEffect::DrainOpponentTypeEnergy { amount } => {
            let opp_hero = &mut state.player_mut(opponent).hero;
            let before = opp_hero.type_burst_charges;
            opp_hero.type_burst_charges = opp_hero.type_burst_charges.saturating_sub(*amount);
            if opp_hero.type_burst_charges < before || *amount > 0 {
                outcome.type_effects_applied += 1;
            }
        }
        CardEffect::GainTypeEnergy { amount } => {
            let hero = &mut state.player_mut(player).hero;
            if hero.type_burst_charges < DEFAULT_TYPE_BURST_CHARGES {
                hero.type_burst_charges = hero
                    .type_burst_charges
                    .saturating_add(*amount)
                    .min(DEFAULT_TYPE_BURST_CHARGES);
            }
            outcome.type_effects_applied += 1;
        }
        CardEffect::CatchEnemyMinion { ball_bonus_pct } => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => Some(eid),
                _ => state.player(opponent).board.first().map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                if let Some(pos) = state
                    .player(opponent)
                    .board
                    .iter()
                    .position(|m| m.entity_id == eid)
                {
                    let (hp, max_hp, card_id) = {
                        let m = &state.player(opponent).board[pos];
                        (m.health, m.max_health.max(1), m.card_id.clone())
                    };
                    let chance: u8 = if hp <= 1 {
                        100
                    } else {
                        let missing_pct = ((max_hp - hp).max(0) * 100 / max_hp) as u8;
                        let base = if hp <= 2 {
                            75
                        } else {
                            25_u8.saturating_add(((u16::from(missing_pct) * 60) / 100) as u8)
                        };
                        base.saturating_add(*ball_bonus_pct).min(100)
                    };
                    let roll = state.rng.gen_range_usize(0..100) as u8;
                    if roll < chance {
                        let caught = state.player_mut(opponent).board.remove(pos);
                        state.wild_entity_ids.retain(|&id| id != caught.entity_id);
                        let is_shiny = caught.finish == CardFinish::Golden;
                        let is_collectible = CardDatabase::standard_core()
                            .get(&caught.card_id)
                            .is_some_and(|e| e.def.collectible);
                        if is_collectible {
                            state
                                .player_mut(player)
                                .caught_pokemon
                                .push((caught.card_id.clone(), is_shiny));
                        }
                        if state.player(player).hand.len() < MAX_HAND_SIZE {
                            let new_eid = state.alloc_entity_id();
                            let base_cost = CardDatabase::standard_core()
                                .get(&caught.card_id)
                                .map_or(1, |e| e.def.cost);
                            state.player_mut(player).hand.push(CardInstance {
                                entity_id: new_eid,
                                card_id: caught.card_id.clone(),
                                finish: caught.finish,
                                cost: base_cost.saturating_sub(1),
                                owner: player,
                            });
                        }
                        state.event_queue.push(GameEvent::WildPokemonCaught {
                            player,
                            entity_id: caught.entity_id,
                            card_id: caught.card_id,
                            shiny: is_shiny,
                        });
                    } else {
                        state.event_queue.push(GameEvent::CatchAttemptFailed {
                            player,
                            entity_id: eid,
                            card_id,
                            catch_chance_pct: chance,
                        });
                    }
                }
            }
        }
    }

    Ok(())
}

/// Inflicts `status` across `scope` on `opponent`'s living minions, returning count applied.
pub(crate) fn execute_inflict_status(
    state: &mut GameState,
    opponent: PlayerId,
    status: StatusKind,
    scope: StatusTargetScope,
    target: Option<TargetRef>,
) -> usize {
    match scope {
        StatusTargetScope::TargetEnemyMinion => {
            let target_eid = match target {
                Some(TargetRef::Minion(eid)) => state
                    .player(opponent)
                    .board
                    .iter()
                    .find(|m| m.entity_id == eid && m.health > 0)
                    .map(|m| m.entity_id),
                // Explicit Hero target never falls back to a minion.
                Some(TargetRef::Hero(_)) => None,
                // Never bypass Stealth when no explicit target was supplied.
                None => state
                    .player(opponent)
                    .board
                    .iter()
                    .find(|m| m.health > 0 && !m.stealth)
                    .map(|m| m.entity_id),
            };
            if let Some(eid) = target_eid {
                usize::from(apply_status_to_minion(state, eid, status))
            } else {
                0
            }
        }
        StatusTargetScope::AllEnemyMinions => {
            let ids: Vec<_> = state
                .player(opponent)
                .board
                .iter()
                .filter(|m| m.health > 0)
                .map(|m| m.entity_id)
                .collect();
            let mut count = 0;
            for eid in ids {
                if apply_status_to_minion(state, eid, status) {
                    count += 1;
                }
            }
            count
        }
        StatusTargetScope::RandomEnemyMinion => {
            // Prefer living enemy minions that don't already have a blocking primary status;
            // fall back to any living enemy minion so type-immunity events still surface.
            let mut preferred: Vec<_> = state
                .player(opponent)
                .board
                .iter()
                .filter(|m| {
                    m.health > 0
                        && (status == StatusKind::Confuse || !m.has_primary_status())
                })
                .map(|m| m.entity_id)
                .collect();
            if preferred.is_empty() {
                preferred = state
                    .player(opponent)
                    .board
                    .iter()
                    .filter(|m| m.health > 0)
                    .map(|m| m.entity_id)
                    .collect();
            }
            if preferred.is_empty() {
                return 0;
            }
            let idx = state.rng.gen_range_usize(0..preferred.len());
            usize::from(apply_status_to_minion(state, preferred[idx], status))
        }
    }
}

/// Concise builder for collectible Minion cards.
#[allow(clippy::too_many_arguments)]
pub(crate) fn minion(
    id: &str,
    name: &str,
    dex_id: u16,
    class: Option<HeroClass>,
    pokemon_type: PokemonType,
    rarity: Rarity,
    cost: u8,
    attack: i32,
    health: i32,
    keywords: &[Keyword],
    spell_damage: i32,
    overload: u8,
    text: &str,
    effect: CardEffect,
) -> CardEntry {
    CardEntry {
        def: CardDef {
            id: id.to_string(),
            name: name.to_string(),
            dex_id,
            class,
            pokemon_type,
            kind: CardKind::Minion,
            rarity,
            cost,
            attack: Some(attack),
            health: Some(health),
            keywords: keywords.to_vec(),
            spell_damage,
            overload,
            text: text.to_string(),
            collectible: true,
        },
        assets: CardAssetMeta::for_dex(dex_id),
        effect,
        trigger: None,
        synergy: None,
        aura: None,
    }
}

/// Concise builder for collectible Spell cards (non-Pokemon: always `dex_id: 0` and move artwork).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spell(
    id: &str,
    name: &str,
    class: Option<HeroClass>,
    pokemon_type: PokemonType,
    rarity: Rarity,
    cost: u8,
    keywords: &[Keyword],
    overload: u8,
    text: &str,
    effect: CardEffect,
) -> CardEntry {
    CardEntry {
        def: CardDef {
            id: id.to_string(),
            name: name.to_string(),
            dex_id: 0,
            class,
            pokemon_type,
            kind: CardKind::Spell,
            rarity,
            cost,
            attack: None,
            health: None,
            keywords: keywords.to_vec(),
            spell_damage: 0,
            overload,
            text: text.to_string(),
            collectible: true,
        },
        assets: CardAssetMeta::for_move(id),
        effect,
        trigger: None,
        synergy: None,
        aura: None,
    }
}

/// Concise builder for collectible Weapon cards (non-Pokemon: always `dex_id: 0` and move artwork).
#[allow(clippy::too_many_arguments)]
pub(crate) fn weapon(
    id: &str,
    name: &str,
    class: Option<HeroClass>,
    pokemon_type: PokemonType,
    rarity: Rarity,
    cost: u8,
    attack: i32,
    durability: u32,
    keywords: &[Keyword],
    text: &str,
) -> CardEntry {
    CardEntry {
        def: CardDef {
            id: id.to_string(),
            name: name.to_string(),
            dex_id: 0,
            class,
            pokemon_type,
            kind: CardKind::Weapon,
            rarity,
            cost,
            attack: Some(attack),
            health: Some(durability as i32),
            keywords: keywords.to_vec(),
            spell_damage: 0,
            overload: 0,
            text: text.to_string(),
            collectible: true,
        },
        assets: CardAssetMeta::for_move(id),
        effect: CardEffect::EquipWeapon { attack, durability },
        trigger: None,
        synergy: None,
        aura: None,
    }
}

/// Concise builder for collectible Secret cards (non-Pokemon: always `dex_id: 0` and move artwork).
#[allow(clippy::too_many_arguments)]
pub(crate) fn secret(
    id: &str,
    name: &str,
    class: Option<HeroClass>,
    pokemon_type: PokemonType,
    rarity: Rarity,
    cost: u8,
    text: &str,
    trigger: SecretTrigger,
    on_trigger: CardEffect,
) -> CardEntry {
    CardEntry {
        def: CardDef {
            id: id.to_string(),
            name: name.to_string(),
            dex_id: 0,
            class,
            pokemon_type,
            kind: CardKind::Secret,
            rarity,
            cost,
            attack: None,
            health: None,
            keywords: vec![Keyword::Secret],
            spell_damage: 0,
            overload: 0,
            text: text.to_string(),
            collectible: true,
        },
        assets: CardAssetMeta::for_move(id),
        effect: CardEffect::Secret {
            trigger,
            on_trigger: Box::new(on_trigger),
        },
        trigger: None,
        synergy: None,
        aura: None,
    }
}
