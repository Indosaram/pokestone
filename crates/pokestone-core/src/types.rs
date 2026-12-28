//! Core serializable domain types for `pokestone-core`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::events::EventQueue;
use crate::modifiers::{MatchBattleStats, PassiveEffect};
use crate::rng::DeterministicRng;

/// Default starting and maximum hero health (Hearthstone standard).
pub const DEFAULT_HERO_HP: i32 = 30;
/// Default number of Type Effectiveness burst charges per player per match.
pub const DEFAULT_TYPE_BURST_CHARGES: u8 = 2;
/// Maximum minions allowed on one side of the board.
pub const MAX_BOARD_SIZE: usize = 7;
/// Maximum cards allowed in a player's hand before overdraw burn.
pub const MAX_HAND_SIZE: usize = 10;
/// Maximum base mana crystals.
pub const MAX_MANA: u8 = 10;

/// Identifies one of the two players in a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlayerId {
    P1,
    P2,
}

impl PlayerId {
    /// Returns the opposing player.
    pub const fn opponent(self) -> Self {
        match self {
            Self::P1 => Self::P2,
            Self::P2 => Self::P1,
        }
    }

    /// Returns `0` for `P1` and `1` for `P2` for indexing `[PlayerState; 2]`.
    pub const fn index(self) -> usize {
        match self {
            Self::P1 => 0,
            Self::P2 => 1,
        }
    }
}

/// The 9 playable Pokemon classes in Pokestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeroClass {
    Esper,
    SteelRock,
    Fire,
    Electric,
    Fairy,
    DarkPoison,
    Water,
    Ghost,
    Grass,
}

impl HeroClass {
    /// Canonical list of all 9 Pokemon classes.
    pub const ALL: [HeroClass; 9] = [
        Self::Esper,
        Self::SteelRock,
        Self::Fire,
        Self::Electric,
        Self::Fairy,
        Self::DarkPoison,
        Self::Water,
        Self::Ghost,
        Self::Grass,
    ];

    /// Single primary `PokemonType` associated with each class hero.
    pub const fn primary_type(self) -> PokemonType {
        match self {
            Self::Esper => PokemonType::Psychic,
            Self::SteelRock => PokemonType::Steel,
            Self::Fire => PokemonType::Fire,
            Self::Electric => PokemonType::Electric,
            Self::Fairy => PokemonType::Fairy,
            Self::DarkPoison => PokemonType::Dark,
            Self::Water => PokemonType::Water,
            Self::Ghost => PokemonType::Ghost,
            Self::Grass => PokemonType::Grass,
        }
    }
}

/// All 18 official Pokemon elemental types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PokemonType {
    Normal,
    Fire,
    Water,
    Electric,
    Grass,
    Ice,
    Fighting,
    Poison,
    Ground,
    Flying,
    Psychic,
    Bug,
    Rock,
    Ghost,
    Dragon,
    Dark,
    Steel,
    Fairy,
}

impl PokemonType {
    /// Canonical list of all 18 types in `TYPE_CHART` index order.
    pub const ALL: [PokemonType; 18] = [
        Self::Normal,
        Self::Fire,
        Self::Water,
        Self::Electric,
        Self::Grass,
        Self::Ice,
        Self::Fighting,
        Self::Poison,
        Self::Ground,
        Self::Flying,
        Self::Psychic,
        Self::Bug,
        Self::Rock,
        Self::Ghost,
        Self::Dragon,
        Self::Dark,
        Self::Steel,
        Self::Fairy,
    ];

    /// Zero-based table index matching `TYPE_CHART`.
    pub const fn index(self) -> usize {
        match self {
            Self::Normal => 0,
            Self::Fire => 1,
            Self::Water => 2,
            Self::Electric => 3,
            Self::Grass => 4,
            Self::Ice => 5,
            Self::Fighting => 6,
            Self::Poison => 7,
            Self::Ground => 8,
            Self::Flying => 9,
            Self::Psychic => 10,
            Self::Bug => 11,
            Self::Rock => 12,
            Self::Ghost => 13,
            Self::Dragon => 14,
            Self::Dark => 15,
            Self::Steel => 16,
            Self::Fairy => 17,
        }
    }
}

/// Card rarity tier determining deck copy limits and gacha rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rarity {
    Common,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    /// Maximum combined Normal + Golden copies allowed in a 30-card deck.
    pub const fn max_copies_in_deck(self) -> usize {
        match self {
            Self::Legendary => 1,
            Self::Common | Self::Rare | Self::Epic => 2,
        }
    }
}

/// Cosmetic finish of a card copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CardFinish {
    #[default]
    Normal,
    Golden,
}

/// Card category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardKind {
    Minion,
    Spell,
    Weapon,
    Secret,
}

/// Full set of Hearthstone + Pokemon status keywords supported by `pokestone-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Keyword {
    Taunt,
    Battlecry,
    Deathrattle,
    DivineShield,
    Charge,
    Rush,
    Windfury,
    Stealth,
    Lifesteal,
    Poisonous,
    Freeze,
    Burn,
    Toxic,
    Paralyze,
    Sleep,
    Confuse,
    Silence,
    Discover,
    Overload,
    Combo,
    ChooseOne,
    SpellDamage,
    Secret,
}

/// Canonical Pokemon status condition identifier used by card effects and game events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatusKind {
    Burn,
    Toxic,
    Paralyze,
    Sleep,
    Freeze,
    Confuse,
}

/// Non-volatile primary status condition held by a board minion (at most one alongside Freeze).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum PrimaryStatus {
    /// Attack reduced by up to 2 (min 1 if attack >= 1); takes 1 damage at controller's turn end.
    Burn { attack_penalty: i32 },
    /// Takes escalating damage at controller's turn end (1 -> 2 -> 3...).
    Toxic { next_damage: u8 },
    /// Disables Windfury; 25% chance to fail attack when attacking.
    Paralyze,
    /// Cannot attack; Taunt and ongoing abilities paused. Wakes on taking damage or after `turns_left` turns.
    Sleep { turns_left: u8 },
}

/// Unique runtime identifier for a card instance, minion, weapon, or secret in a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EntityId(pub u64);

/// Static card definition from the card database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDef {
    pub id: String,
    pub name: String,
    pub dex_id: u16,
    /// `None` denotes a Neutral card; `Some(class)` denotes a class-exclusive card.
    pub class: Option<HeroClass>,
    pub pokemon_type: PokemonType,
    pub kind: CardKind,
    pub rarity: Rarity,
    pub cost: u8,
    pub attack: Option<i32>,
    pub health: Option<i32>,
    pub keywords: Vec<Keyword>,
    pub spell_damage: i32,
    pub overload: u8,
    pub text: String,
    pub collectible: bool,
}

/// Runtime instance of a card residing in a player's deck or hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardInstance {
    pub entity_id: EntityId,
    pub card_id: String,
    pub finish: CardFinish,
    pub cost: u8,
    pub owner: PlayerId,
}

/// Runtime instance of a minion currently on the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinionInstance {
    pub entity_id: EntityId,
    pub card_id: String,
    pub owner: PlayerId,
    pub finish: CardFinish,
    pub pokemon_type: PokemonType,
    pub attack: i32,
    pub health: i32,
    pub max_health: i32,
    pub keywords: Vec<Keyword>,
    pub spell_damage: i32,
    pub divine_shield: bool,
    pub stealth: bool,
    pub frozen: bool,
    /// Primary non-volatile Pokemon status condition (Burn / Toxic / Paralyze / Sleep).
    #[serde(default)]
    pub status: Option<PrimaryStatus>,
    /// Remaining controller turns of volatile Confusion (0 = not confused; can coexist with primary status).
    #[serde(default)]
    pub confused_turns: u8,
    pub silenced: bool,
    pub summoning_sick: bool,
    pub attacks_this_turn: u8,
    /// When true, this minion has Type Guard active until the start of its owner's next turn.
    #[serde(default)]
    pub type_guard: bool,
    /// Monotonically increasing play-order timestamp for Deathrattle resolution.
    pub summon_seq: u64,
}

impl MinionInstance {
    /// Returns true if this minion currently has the given keyword.
    pub fn has_keyword(&self, keyword: Keyword) -> bool {
        self.keywords.contains(&keyword)
    }

    /// Returns true if this minion currently has any primary status condition (including Freeze).
    pub fn has_primary_status(&self) -> bool {
        self.frozen || self.status.is_some()
    }

    /// Returns true if this minion is currently Burned.
    pub fn is_burned(&self) -> bool {
        matches!(self.status, Some(PrimaryStatus::Burn { .. }))
    }

    /// Returns true if this minion is currently badly poisoned (Toxic).
    pub fn is_toxic(&self) -> bool {
        matches!(self.status, Some(PrimaryStatus::Toxic { .. }))
    }

    /// Returns true if this minion is currently Paralyzed.
    pub fn is_paralyzed(&self) -> bool {
        matches!(self.status, Some(PrimaryStatus::Paralyze))
    }

    /// Returns true if this minion is currently Asleep.
    pub fn is_asleep(&self) -> bool {
        matches!(self.status, Some(PrimaryStatus::Sleep { .. }))
    }

    /// Returns true if this minion is currently Confused.
    pub fn is_confused(&self) -> bool {
        self.confused_turns > 0
    }

    /// Maximum attacks this minion can perform in a single turn.
    /// Paralyzed minions lose Windfury extra attacks.
    pub fn max_attacks_per_turn(&self) -> u8 {
        if self.has_keyword(Keyword::Windfury) && !self.silenced && !self.is_paralyzed() {
            2
        } else {
            1
        }
    }
}

/// Equipped weapon state on a hero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponState {
    pub entity_id: EntityId,
    pub card_id: String,
    pub pokemon_type: PokemonType,
    pub attack: i32,
    pub durability: u32,
    pub keywords: Vec<Keyword>,
}

/// Mutable per-match state of a player's hero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeroState {
    pub class: HeroClass,
    pub primary_type: PokemonType,
    pub hp: i32,
    pub max_hp: i32,
    pub armor: u32,
    pub weapon: Option<WeaponState>,
    pub hero_power_used: bool,
    pub type_burst_charges: u8,
    pub attacks_this_turn: u8,
    pub frozen: bool,
    /// Temporary hero attack gained this turn (e.g. Grass Hero Power Vine Shift).
    #[serde(default)]
    pub temp_attack: i32,
}

impl HeroState {
    /// Initializes a fresh hero with 30 HP, 0 armor, no weapon, and 2 Type Energy charges.
    pub fn new(class: HeroClass) -> Self {
        Self {
            class,
            primary_type: class.primary_type(),
            hp: DEFAULT_HERO_HP,
            max_hp: DEFAULT_HERO_HP,
            armor: 0,
            weapon: None,
            hero_power_used: false,
            type_burst_charges: DEFAULT_TYPE_BURST_CHARGES,
            attacks_this_turn: 0,
            frozen: false,
            temp_attack: 0,
        }
    }
}

impl Default for HeroState {
    fn default() -> Self {
        Self::new(HeroClass::Fire)
    }
}

/// Active face-down Secret waiting to trigger on the opponent's turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretInstance {
    pub entity_id: EntityId,
    pub card_id: String,
    pub owner: PlayerId,
    pub pokemon_type: PokemonType,
    pub play_seq: u64,
}

/// Reference to a targetable combatant (either hero or a specific board minion).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetRef {
    Hero(PlayerId),
    Minion(EntityId),
}

/// High-level phase of a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GamePhase {
    Mulligan,
    Main,
    GameOver { winner: Option<PlayerId> },
}

/// Pending Discover prompt awaiting a player choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDiscover {
    pub player: PlayerId,
    pub options: Vec<String>,
}

/// Player-submitted authoritative game actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameAction {
    Mulligan {
        player: PlayerId,
        replace_indices: Vec<usize>,
    },
    PlayCard {
        player: PlayerId,
        hand_index: usize,
        target: Option<TargetRef>,
        position: Option<usize>,
        choose_one_index: Option<usize>,
        apply_type_effectiveness: bool,
    },
    /// Plays a minion from hand onto the friendly minion it evolves from.
    Evolve {
        player: PlayerId,
        hand_index: usize,
        onto: EntityId,
        target: Option<TargetRef>,
        choose_one_index: Option<usize>,
        apply_type_effectiveness: bool,
    },
    Attack {
        player: PlayerId,
        attacker: TargetRef,
        defender: TargetRef,
        apply_type_effectiveness: bool,
    },
    UseHeroPower {
        player: PlayerId,
        target: Option<TargetRef>,
        apply_type_effectiveness: bool,
    },
    /// Spends 1 Type Energy charge (0 mana) to grant Type Guard to a friendly minion
    /// until the start of the player's next turn.
    ActivateTypeGuard {
        player: PlayerId,
        target: TargetRef,
    },
    ChooseDiscover {
        player: PlayerId,
        choice_index: usize,
    },
    EndTurn {
        player: PlayerId,
    },
    Concede {
        player: PlayerId,
    },
}

/// Legal action descriptor generated for UI highlighting and AI search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidAction {
    pub action: GameAction,
    pub can_apply_type_effectiveness: bool,
}

/// Errors returned by the rules engine when an action is rejected without mutating state.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum EngineError {
    #[error("illegal action: {0}")]
    IllegalAction(String),
    #[error("not your turn: expected {expected:?}, got {actual:?}")]
    NotYourTurn {
        expected: PlayerId,
        actual: PlayerId,
    },
    #[error("wrong game phase: expected {expected}, got {actual}")]
    WrongPhase { expected: String, actual: String },
    #[error("insufficient mana: required {required}, available {available}")]
    InsufficientMana { required: u8, available: u8 },
    #[error("board is full (maximum 7 minions)")]
    BoardFull,
    #[error("no type effectiveness burst charges remaining")]
    NoTypeBurstCharges,
    #[error("invalid target: {0}")]
    InvalidTarget(String),
    #[error("card not found: {0}")]
    CardNotFound(String),
    #[error("entity not found: {0:?}")]
    EntityNotFound(EntityId),
    #[error("game is already over")]
    GameAlreadyOver,
}

/// Complete state of one player within a match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub hero: HeroState,
    pub mana: u8,
    pub max_mana: u8,
    pub overloaded_mana: u8,
    pub next_turn_overload: u8,
    pub deck: Vec<CardInstance>,
    pub hand: Vec<CardInstance>,
    pub board: Vec<MinionInstance>,
    pub secrets: Vec<SecretInstance>,
    pub fatigue_counter: u32,
    pub cards_played_this_turn: u32,
    #[serde(default)]
    pub spells_cast_this_turn: u32,
    #[serde(default)]
    pub minions_summoned_this_turn: u32,
    pub mulligan_done: bool,
    /// Active League boss gimmicks or Battle Tower held-item relics for this player.
    #[serde(default)]
    pub active_passives: Vec<PassiveEffect>,
    /// Tracks whether once-per-match `FocusSash` has already triggered.
    #[serde(default)]
    pub focus_sash_used: bool,
    /// Tracks whether once-per-match `MaxRevive` has already triggered.
    #[serde(default)]
    pub max_revive_used: bool,
    /// Collectible Pokémon captured during a Battle Tower match `(card_id, is_shiny)`.
    #[serde(default)]
    pub caught_pokemon: Vec<(String, bool)>,
    /// Per-match gameplay statistics used to advance quest objectives.
    #[serde(default)]
    pub battle_stats: MatchBattleStats,
}

impl PlayerState {
    /// Creates an empty player state with a freshly initialized hero.
    pub fn new(id: PlayerId, class: HeroClass) -> Self {
        Self {
            id,
            hero: HeroState::new(class),
            mana: 0,
            max_mana: 0,
            overloaded_mana: 0,
            next_turn_overload: 0,
            deck: Vec::new(),
            hand: Vec::new(),
            board: Vec::new(),
            secrets: Vec::new(),
            fatigue_counter: 0,
            cards_played_this_turn: 0,
            spells_cast_this_turn: 0,
            minions_summoned_this_turn: 0,
            mulligan_done: false,
            active_passives: Vec::new(),
            focus_sash_used: false,
            max_revive_used: false,
            caught_pokemon: Vec::new(),
            battle_stats: MatchBattleStats::default(),
        }
    }
}

/// Authoritative, fully serializable state of a Pokestone match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub seed: u64,
    pub rng: DeterministicRng,
    pub phase: GamePhase,
    pub turn_number: u32,
    pub active_player: PlayerId,
    pub players: [PlayerState; 2],
    pub next_entity_id: u64,
    pub next_summon_seq: u64,
    pub pending_discover: Option<PendingDiscover>,
    /// Remaining turns during which type effectiveness matchups are inverted (`Inverse Room`).
    #[serde(default)]
    pub inverse_type_turns: u8,
    /// Board `EntityId`s of spawned Battle Tower Wild Encounter Pokémon.
    #[serde(default)]
    pub wild_entity_ids: Vec<EntityId>,
    pub event_queue: EventQueue,
}

impl GameState {
    /// Initializes a new match state in `GamePhase::Mulligan` with a seeded RNG.
    pub fn new(seed: u64, p1_class: HeroClass, p2_class: HeroClass) -> Self {
        Self {
            seed,
            rng: DeterministicRng::from_seed(seed),
            phase: GamePhase::Mulligan,
            turn_number: 0,
            active_player: PlayerId::P1,
            players: [
                PlayerState::new(PlayerId::P1, p1_class),
                PlayerState::new(PlayerId::P2, p2_class),
            ],
            next_entity_id: 1,
            next_summon_seq: 1,
            pending_discover: None,
            inverse_type_turns: 0,
            wild_entity_ids: Vec::new(),
            event_queue: EventQueue::new(),
        }
    }

    pub fn player(&self, id: PlayerId) -> &PlayerState {
        &self.players[id.index()]
    }

    pub fn player_mut(&mut self, id: PlayerId) -> &mut PlayerState {
        &mut self.players[id.index()]
    }

    /// Allocates the next unique, opaque, non-sequential `EntityId`.
    ///
    /// Uses a deterministic 4-round 32-bit Feistel permutation keyed from `self.seed`
    /// so IDs are collision-free, stay well within JS `Number.MAX_SAFE_INTEGER`, remain
    /// 100% deterministic for replays, and never leak deck order or hidden generation counts.
    pub fn alloc_entity_id(&mut self) -> EntityId {
        let raw = self.next_entity_id as u32;
        self.next_entity_id += 1;
        EntityId(permute_entity_id(raw, self.seed))
    }

    /// Allocates the next monotonically increasing summon/play sequence number.
    pub fn alloc_summon_seq(&mut self) -> u64 {
        let seq = self.next_summon_seq;
        self.next_summon_seq += 1;
        seq
    }
}

fn feistel_round_key(seed: u64, round: u64) -> u16 {
    let mut z = seed
        .wrapping_add(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(round.wrapping_add(1)));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) & 0xFFFF) as u16
}

fn permute_entity_id(index: u32, seed: u64) -> u64 {
    let mut l = (index >> 16) as u16;
    let mut r = (index & 0xFFFF) as u16;
    for round in 0..4 {
        let k = feistel_round_key(seed, round);
        let mixed = ((u32::from(r) ^ u32::from(k)).wrapping_mul(0x9E37_79B1)) >> 16;
        let f = (mixed as u16).rotate_left(5) ^ k.rotate_right(3);
        let next_r = l ^ f;
        l = r;
        r = next_r;
    }
    let permuted = (u64::from(l) << 16) | u64::from(r);
    // Shift by +1 so EntityId(0) remains exclusively reserved as the redacted sentinel.
    permuted + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_id_opponent_and_index_are_consistent() {
        assert_eq!(PlayerId::P1.opponent(), PlayerId::P2);
        assert_eq!(PlayerId::P2.opponent(), PlayerId::P1);
        assert_eq!(PlayerId::P1.index(), 0);
        assert_eq!(PlayerId::P2.index(), 1);
    }

    #[test]
    fn nine_hero_classes_and_eighteen_pokemon_types_exist() {
        assert_eq!(HeroClass::ALL.len(), 9);
        assert_eq!(PokemonType::ALL.len(), 18);

        for (idx, ty) in PokemonType::ALL.iter().enumerate() {
            assert_eq!(ty.index(), idx);
        }
    }

    #[test]
    fn hero_state_defaults_match_rules() {
        let hero = HeroState::new(HeroClass::Electric);
        assert_eq!(hero.hp, 30);
        assert_eq!(hero.max_hp, 30);
        assert_eq!(hero.armor, 0);
        assert_eq!(hero.weapon, None);
        assert!(!hero.hero_power_used);
        assert_eq!(hero.type_burst_charges, 2);
        assert_eq!(hero.primary_type, PokemonType::Electric);
    }

    #[test]
    fn rarity_copy_limits_follow_hearthstone_rules() {
        assert_eq!(Rarity::Common.max_copies_in_deck(), 2);
        assert_eq!(Rarity::Rare.max_copies_in_deck(), 2);
        assert_eq!(Rarity::Epic.max_copies_in_deck(), 2);
        assert_eq!(Rarity::Legendary.max_copies_in_deck(), 1);
    }

    #[test]
    fn game_state_and_actions_serde_round_trip() {
        let mut state = GameState::new(202604, HeroClass::Fire, HeroClass::Grass);
        let card_eid = state.alloc_entity_id();
        let minion_eid = state.alloc_entity_id();
        let seq = state.alloc_summon_seq();

        state.player_mut(PlayerId::P1).hand.push(CardInstance {
            entity_id: card_eid,
            card_id: "fire_charmander".to_string(),
            finish: CardFinish::Golden,
            cost: 1,
            owner: PlayerId::P1,
        });
        state.player_mut(PlayerId::P1).board.push(MinionInstance {
            entity_id: minion_eid,
            card_id: "fire_charizard".to_string(),
            owner: PlayerId::P1,
            finish: CardFinish::Normal,
            pokemon_type: PokemonType::Fire,
            attack: 6,
            health: 6,
            max_health: 6,
            keywords: vec![Keyword::Battlecry, Keyword::Rush],
            spell_damage: 0,
            divine_shield: false,
            stealth: false,
            frozen: false,
            status: None,
            confused_turns: 0,
            silenced: false,
            summoning_sick: false,
            attacks_this_turn: 0,
            type_guard: false,
            summon_seq: seq,
        });

        let json = serde_json::to_string(&state).expect("serialize GameState");
        let parsed: GameState = serde_json::from_str(&json).expect("deserialize GameState");
        assert_eq!(parsed, state);

        let action = ValidAction {
            action: GameAction::Attack {
                player: PlayerId::P1,
                attacker: TargetRef::Minion(minion_eid),
                defender: TargetRef::Hero(PlayerId::P2),
                apply_type_effectiveness: true,
            },
            can_apply_type_effectiveness: true,
        };
        let action_json = serde_json::to_string(&action).expect("serialize ValidAction");
        let parsed_action: ValidAction =
            serde_json::from_str(&action_json).expect("deserialize ValidAction");
        assert_eq!(parsed_action, action);

        let err = EngineError::NoTypeBurstCharges;
        let err_json = serde_json::to_string(&err).expect("serialize EngineError");
        let parsed_err: EngineError =
            serde_json::from_str(&err_json).expect("deserialize EngineError");
        assert_eq!(parsed_err, err);
    }

    #[test]
    fn card_def_serde_round_trip() {
        let def = CardDef {
            id: "electric_pikachu".to_string(),
            name: "Pikachu".to_string(),
            dex_id: 25,
            class: Some(HeroClass::Electric),
            pokemon_type: PokemonType::Electric,
            kind: CardKind::Minion,
            rarity: Rarity::Rare,
            cost: 2,
            attack: Some(3),
            health: Some(2),
            keywords: vec![Keyword::Battlecry, Keyword::Overload],
            spell_damage: 1,
            overload: 1,
            text: "Battlecry: Deal 1 damage. Overload: (1)".to_string(),
            collectible: true,
        };
        let json = serde_json::to_string(&def).expect("serialize CardDef");
        let parsed: CardDef = serde_json::from_str(&json).expect("deserialize CardDef");
        assert_eq!(parsed, def);
    }
}
