//! Pokemon League progression: 8 Gym Leaders + Champion Red across Normal and Elite
//! difficulties, Gym Badges, first-clear Class Pack rewards, repeatable rematch rewards,
//! and permanent Hall of Fame deck induction.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{
    CardDatabase, CardFinish, CardKind, DeckEntry, HeroClass, MatchModifiers, PassiveEffect,
    Rarity, DECK_SIZE, TOKEN_POISON_DAGGER_ID, TOKEN_WATER_TOTEM_ID,
};
use crate::db::{Db, DbError, DbQuery, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::gacha::{grant_class_pack_ticket, hero_class_to_starter_slug};
use crate::ws::lobby::build_legal_ai_deck;
use crate::AppState;

/// League difficulty tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeagueDifficulty {
    #[default]
    Normal,
    Elite,
}

impl LeagueDifficulty {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Elite => "elite",
        }
    }

    pub fn from_str_opt(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "normal" => Some(Self::Normal),
            "elite" => Some(Self::Elite),
            _ => None,
        }
    }
}

/// Static definition of a Pokemon League Gym Leader, Champion, or Elite Four Master.
#[derive(Debug, Clone)]
pub struct LeagueBossDef {
    pub id: &'static str,
    pub region: &'static str,
    pub order: u8,
    pub trainer_name: &'static str,
    pub title: &'static str,
    pub hero_class: HeroClass,
    pub board_theme: &'static str,
    pub badge_key: Option<&'static str>,
    pub badge_name: Option<&'static str>,
    pub is_champion: bool,
    pub normal_gimmick_desc: &'static str,
    pub elite_gimmick_desc: &'static str,
}

/// Canonical 8 Kanto Gym Leaders + Champion Red + 4 Indigo Elite Four Masters.
pub const LEAGUE_BOSSES: &[LeagueBossDef] = &[
    LeagueBossDef {
        id: "gym_1_steven",
        region: "kanto",
        order: 1,
        trainer_name: "Steven",
        title: "Pewter Iron Leader",
        hero_class: HeroClass::SteelRock,
        board_theme: "pewter-rock-arena",
        badge_key: Some("boulder"),
        badge_name: Some("Boulder Badge"),
        is_champion: false,
        normal_gimmick_desc: "Starts with +5 Armor.",
        elite_gimmick_desc: "Starts with +10 Armor and +10 Max HP.",
    },
    LeagueBossDef {
        id: "gym_2_misty",
        region: "kanto",
        order: 2,
        trainer_name: "Misty",
        title: "Cerulean Tide Leader",
        hero_class: HeroClass::Water,
        board_theme: "cerulean-water-stadium",
        badge_key: Some("cascade"),
        badge_name: Some("Cascade Badge"),
        is_champion: false,
        normal_gimmick_desc: "Begins with a Water Totem on the board.",
        elite_gimmick_desc: "Begins with a Water Totem, +4 Armor, and +10 Max HP.",
    },
    LeagueBossDef {
        id: "gym_3_surge",
        region: "kanto",
        order: 3,
        trainer_name: "Surge",
        title: "Vermilion Volt Leader",
        hero_class: HeroClass::Electric,
        board_theme: "vermilion-power-plant",
        badge_key: Some("thunder"),
        badge_name: Some("Thunder Badge"),
        is_champion: false,
        normal_gimmick_desc: "+1 Type Burst charge and +1 Attack to all minions.",
        elite_gimmick_desc: "+2 Type Burst charges, +1 Attack to minions, and +10 Max HP.",
    },
    LeagueBossDef {
        id: "gym_4_erika",
        region: "kanto",
        order: 4,
        trainer_name: "Erika",
        title: "Viridian Grove Leader",
        hero_class: HeroClass::Grass,
        board_theme: "viridian-ancient-forest",
        badge_key: Some("rainbow"),
        badge_name: Some("Rainbow Badge"),
        is_champion: false,
        normal_gimmick_desc: "Restores 2 Hero Health at the end of her turn.",
        elite_gimmick_desc: "Restores 3 Hero Health at turn end and +10 Max HP.",
    },
    LeagueBossDef {
        id: "gym_5_agatha",
        region: "kanto",
        order: 5,
        trainer_name: "Agatha",
        title: "Lavender Spirit Leader",
        hero_class: HeroClass::Ghost,
        board_theme: "lavender-pokemon-tower",
        badge_key: Some("soul"),
        badge_name: Some("Soul Badge"),
        is_champion: false,
        normal_gimmick_desc: "Whenever her minion dies, deals 1 damage to your hero.",
        elite_gimmick_desc: "Whenever her minion dies, deals 2 damage to your hero; +10 Max HP.",
    },
    LeagueBossDef {
        id: "gym_6_sabrina",
        region: "kanto",
        order: 6,
        trainer_name: "Sabrina",
        title: "Saffron Psychic Leader",
        hero_class: HeroClass::Esper,
        board_theme: "saffron-psychic-gym",
        badge_key: Some("marsh"),
        badge_name: Some("Marsh Badge"),
        is_champion: false,
        normal_gimmick_desc: "Permanent Spell Damage +1.",
        elite_gimmick_desc: "Permanent Spell Damage +2 and +10 Max HP.",
    },
    LeagueBossDef {
        id: "gym_7_valerie",
        region: "kanto",
        order: 7,
        trainer_name: "Valerie",
        title: "Laverre Fairy Leader",
        hero_class: HeroClass::Fairy,
        board_theme: "laverre-fairy-garden",
        badge_key: Some("volcano"),
        badge_name: Some("Volcano Badge"),
        is_champion: false,
        normal_gimmick_desc: "All her healing restores +1 extra Health; +5 Max HP.",
        elite_gimmick_desc: "All her healing restores +2 extra Health; +12 Max HP.",
    },
    LeagueBossDef {
        id: "gym_8_giovanni",
        region: "kanto",
        order: 8,
        trainer_name: "Giovanni",
        title: "Rocket Shadow Leader",
        hero_class: HeroClass::DarkPoison,
        board_theme: "celadon-rocket-hideout",
        badge_key: Some("earth"),
        badge_name: Some("Earth Badge"),
        is_champion: false,
        normal_gimmick_desc: "Starts with a 1/3 Poison Fang weapon equipped.",
        elite_gimmick_desc: "Starts with a 2/4 Poison Fang weapon and +10 Max HP.",
    },
    LeagueBossDef {
        id: "champion_red",
        region: "kanto",
        order: 9,
        trainer_name: "Champion Red",
        title: "Indigo League Champion",
        hero_class: HeroClass::Fire,
        board_theme: "cinnabar-volcano-caldera",
        badge_key: None,
        badge_name: None,
        is_champion: true,
        normal_gimmick_desc: "40 Max HP and Ember Shot deals 3 damage.",
        elite_gimmick_desc: "50 Max HP, Ember Shot deals 4 damage, and starts with +1 Mana Crystal.",
    },
    LeagueBossDef {
        id: "e4_1_lorelei",
        region: "elite_four",
        order: 10,
        trainer_name: "Lorelei",
        title: "Elite Four Tide Master",
        hero_class: HeroClass::Water,
        board_theme: "cerulean-water-stadium",
        badge_key: None,
        badge_name: None,
        is_champion: false,
        normal_gimmick_desc: "+6 Armor and Permanent Spell Damage +1.",
        elite_gimmick_desc: "+14 Max HP, +8 Armor, and Permanent Spell Damage +2.",
    },
    LeagueBossDef {
        id: "e4_2_bruno",
        region: "elite_four",
        order: 11,
        trainer_name: "Bruno",
        title: "Elite Four Iron Master",
        hero_class: HeroClass::SteelRock,
        board_theme: "pewter-rock-arena",
        badge_key: None,
        badge_name: None,
        is_champion: false,
        normal_gimmick_desc: "+8 Max HP and all his minions gain +1 Attack.",
        elite_gimmick_desc: "+16 Max HP and all his minions gain +2 Attack.",
    },
    LeagueBossDef {
        id: "e4_3_lance",
        region: "elite_four",
        order: 12,
        trainer_name: "Lance",
        title: "Elite Four Dragon Master",
        hero_class: HeroClass::Fire,
        board_theme: "cinnabar-volcano-caldera",
        badge_key: None,
        badge_name: None,
        is_champion: false,
        normal_gimmick_desc: "+10 Max HP and his first card each turn costs 1 less.",
        elite_gimmick_desc: "+18 Max HP, first card costs 1 less, and starts with a Golden Legendary.",
    },
    LeagueBossDef {
        id: "e4_4_blue",
        region: "elite_four",
        order: 13,
        trainer_name: "Master Blue",
        title: "Inverse Room Grandmaster",
        hero_class: HeroClass::Esper,
        board_theme: "saffron-psychic-gym",
        badge_key: None,
        badge_name: None,
        is_champion: true,
        normal_gimmick_desc: "Permanent Inverse Room (flipped matchups), +12 Max HP, and +2 Type Bursts.",
        elite_gimmick_desc: "Permanent Inverse Room, +20 Max HP, first card costs 1 less, and +2 Type Bursts.",
    },
];

/// Looks up a boss definition by ID.
pub fn find_boss(boss_id: &str) -> Option<&'static LeagueBossDef> {
    LEAGUE_BOSSES.iter().find(|b| b.id == boss_id.trim())
}

/// Returns the deterministic `PassiveEffect` list for a boss at the requested difficulty.
pub fn boss_passives(boss: &LeagueBossDef, difficulty: LeagueDifficulty) -> Vec<PassiveEffect> {
    match (boss.id, difficulty) {
        ("gym_1_steven", LeagueDifficulty::Normal) => vec![PassiveEffect::StartingArmor { amount: 5 }],
        ("gym_1_steven", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingArmor { amount: 10 },
            PassiveEffect::StartingMaxHp { amount: 10 },
        ],
        ("gym_2_misty", LeagueDifficulty::Normal) => vec![PassiveEffect::StartingTokenMinion {
            card_id: TOKEN_WATER_TOTEM_ID.to_string(),
        }],
        ("gym_2_misty", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingTokenMinion {
                card_id: TOKEN_WATER_TOTEM_ID.to_string(),
            },
            PassiveEffect::StartingArmor { amount: 4 },
            PassiveEffect::StartingMaxHp { amount: 10 },
        ],
        ("gym_3_surge", LeagueDifficulty::Normal) => vec![
            PassiveEffect::StartingTypeBurstCharges { extra: 1 },
            PassiveEffect::FriendlyMinionAttackBonus { amount: 1 },
        ],
        ("gym_3_surge", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingTypeBurstCharges { extra: 2 },
            PassiveEffect::FriendlyMinionAttackBonus { amount: 1 },
            PassiveEffect::StartingMaxHp { amount: 10 },
        ],
        ("gym_4_erika", LeagueDifficulty::Normal) => {
            vec![PassiveEffect::EndOfTurnHeroHeal { amount: 2 }]
        }
        ("gym_4_erika", LeagueDifficulty::Elite) => vec![
            PassiveEffect::EndOfTurnHeroHeal { amount: 3 },
            PassiveEffect::StartingMaxHp { amount: 10 },
        ],
        ("gym_5_agatha", LeagueDifficulty::Normal) => {
            vec![PassiveEffect::FriendlyDeathEnemyHeroDamage { amount: 1 }]
        }
        ("gym_5_agatha", LeagueDifficulty::Elite) => vec![
            PassiveEffect::FriendlyDeathEnemyHeroDamage { amount: 2 },
            PassiveEffect::StartingMaxHp { amount: 10 },
        ],
        ("gym_6_sabrina", LeagueDifficulty::Normal) => {
            vec![PassiveEffect::PassiveSpellDamage { amount: 1 }]
        }
        ("gym_6_sabrina", LeagueDifficulty::Elite) => vec![
            PassiveEffect::PassiveSpellDamage { amount: 2 },
            PassiveEffect::StartingMaxHp { amount: 10 },
        ],
        ("gym_7_valerie", LeagueDifficulty::Normal) => vec![
            PassiveEffect::BonusHealAmount { amount: 1 },
            PassiveEffect::StartingMaxHp { amount: 5 },
        ],
        ("gym_7_valerie", LeagueDifficulty::Elite) => vec![
            PassiveEffect::BonusHealAmount { amount: 2 },
            PassiveEffect::StartingMaxHp { amount: 12 },
        ],
        ("gym_8_giovanni", LeagueDifficulty::Normal) => vec![PassiveEffect::StartingWeapon {
            card_id: TOKEN_POISON_DAGGER_ID.to_string(),
            attack: 1,
            durability: 3,
        }],
        ("gym_8_giovanni", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingWeapon {
                card_id: TOKEN_POISON_DAGGER_ID.to_string(),
                attack: 2,
                durability: 4,
            },
            PassiveEffect::StartingMaxHp { amount: 10 },
        ],
        ("champion_red", LeagueDifficulty::Normal) => vec![
            PassiveEffect::StartingMaxHp { amount: 10 },
            PassiveEffect::HeroPowerBonusDamage { amount: 1 },
        ],
        ("champion_red", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingMaxHp { amount: 20 },
            PassiveEffect::HeroPowerBonusDamage { amount: 2 },
            PassiveEffect::StartingExtraMana { extra: 1 },
        ],
        ("e4_1_lorelei", LeagueDifficulty::Normal) => vec![
            PassiveEffect::StartingArmor { amount: 6 },
            PassiveEffect::PassiveSpellDamage { amount: 1 },
        ],
        ("e4_1_lorelei", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingMaxHp { amount: 14 },
            PassiveEffect::StartingArmor { amount: 8 },
            PassiveEffect::PassiveSpellDamage { amount: 2 },
        ],
        ("e4_2_bruno", LeagueDifficulty::Normal) => vec![
            PassiveEffect::StartingMaxHp { amount: 8 },
            PassiveEffect::FriendlyMinionAttackBonus { amount: 1 },
        ],
        ("e4_2_bruno", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingMaxHp { amount: 16 },
            PassiveEffect::FriendlyMinionAttackBonus { amount: 2 },
        ],
        ("e4_3_lance", LeagueDifficulty::Normal) => vec![
            PassiveEffect::StartingMaxHp { amount: 10 },
            PassiveEffect::FirstCardCostReduction { amount: 1 },
        ],
        ("e4_3_lance", LeagueDifficulty::Elite) => vec![
            PassiveEffect::StartingMaxHp { amount: 18 },
            PassiveEffect::FirstCardCostReduction { amount: 1 },
            PassiveEffect::StartingBonusLegendary { cost_reduction: 2 },
        ],
        ("e4_4_blue", LeagueDifficulty::Normal) => vec![
            PassiveEffect::PermanentInverseRoom,
            PassiveEffect::StartingMaxHp { amount: 12 },
            PassiveEffect::StartingTypeBurstCharges { extra: 2 },
        ],
        ("e4_4_blue", LeagueDifficulty::Elite) => vec![
            PassiveEffect::PermanentInverseRoom,
            PassiveEffect::StartingMaxHp { amount: 20 },
            PassiveEffect::FirstCardCostReduction { amount: 1 },
            PassiveEffect::StartingTypeBurstCharges { extra: 2 },
        ],
        _ => Vec::new(),
    }
}

/// Builds `MatchModifiers` with P2 holding the boss passives.
pub fn boss_match_modifiers(boss: &LeagueBossDef, difficulty: LeagueDifficulty) -> MatchModifiers {
    MatchModifiers {
        p1: Vec::new(),
        p2: boss_passives(boss, difficulty),
    }
}

/// Builds a 30-card legal boss deck, upgrading to Shiny Legendary/Epic-heavy builds for Champion & Elite.
pub fn build_boss_deck(boss: &LeagueBossDef, difficulty: LeagueDifficulty) -> Vec<(String, CardFinish)> {
    if difficulty == LeagueDifficulty::Normal && !boss.is_champion {
        return build_legal_ai_deck(boss.hero_class);
    }
    let db = CardDatabase::standard_core();
    let mut deck = Vec::with_capacity(DECK_SIZE);

    // Prioritize class Legendaries + balanced minion core (>= 16 minions) + high-rarity spells/weapons,
    // preserving Golden finish for Champion/Elite prestige and leaving 4 slots for Neutral curve.
    let class_cards = db.class_cards(boss.hero_class);
    let finish_for = |rarity: Rarity| {
        if rarity == Rarity::Legendary || difficulty == LeagueDifficulty::Elite {
            CardFinish::Golden
        } else {
            CardFinish::Normal
        }
    };
    let rarity_rank = |rarity: Rarity| match rarity {
        Rarity::Legendary => 0,
        Rarity::Epic => 1,
        Rarity::Rare => 2,
        Rarity::Common => 3,
    };

    let mut class_minions: Vec<_> = class_cards
        .iter()
        .copied()
        .filter(|c| c.def.kind == CardKind::Minion)
        .collect();
    class_minions.sort_by_key(|c| (rarity_rank(c.def.rarity), c.def.cost, c.def.id.as_str()));

    let mut class_non_minions: Vec<_> = class_cards
        .iter()
        .copied()
        .filter(|c| c.def.kind != CardKind::Minion)
        .collect();
    class_non_minions.sort_by_key(|c| (rarity_rank(c.def.rarity), c.def.cost, c.def.id.as_str()));

    // 1. Add class minions up to 16 (keeps all Legendaries & evolution lines intact).
    for entry in &class_minions {
        let finish = finish_for(entry.def.rarity);
        for _ in 0..entry.def.rarity.max_copies_in_deck() {
            if deck.len() >= 16 {
                break;
            }
            deck.push((entry.def.id.clone(), finish));
        }
    }

    // 2. Add 1 copy of each high-rarity spell/secret/weapon first, then 2nd copies up to 26 class cards.
    for pass in 0..2 {
        for entry in &class_non_minions {
            if deck.len() >= 26 {
                break;
            }
            let already = deck.iter().filter(|(id, _)| id == &entry.def.id).count();
            if already <= pass && already < entry.def.rarity.max_copies_in_deck() {
                deck.push((entry.def.id.clone(), finish_for(entry.def.rarity)));
            }
        }
    }

    // 3. Fill remaining slots with low/mid Neutral minions so Elite/Champion decks stay board-consistent.
    let mut neutrals: Vec<_> = db
        .neutral_cards()
        .into_iter()
        .filter(|c| c.def.kind == CardKind::Minion && c.def.rarity != Rarity::Legendary)
        .collect();
    neutrals.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));
    for entry in neutrals {
        let max_copies = entry.def.rarity.max_copies_in_deck();
        for _ in 0..max_copies {
            if deck.len() >= DECK_SIZE {
                return deck;
            }
            deck.push((entry.def.id.clone(), CardFinish::Normal));
        }
    }
    deck
}

/// First-clear and repeat bonus rewards `(gold, dust, class_pack_tickets)`.
pub const fn league_victory_bonus(
    boss: &LeagueBossDef,
    difficulty: LeagueDifficulty,
    first_clear: bool,
) -> (i64, i64, i64) {
    match (boss.is_champion, difficulty, first_clear) {
        (false, LeagueDifficulty::Normal, true) => (120, 60, 1),
        (false, LeagueDifficulty::Normal, false) => (20, 10, 0),
        (true, LeagueDifficulty::Normal, true) => (300, 200, 2),
        (true, LeagueDifficulty::Normal, false) => (50, 30, 0),
        (false, LeagueDifficulty::Elite, true) => (200, 120, 1),
        (false, LeagueDifficulty::Elite, false) => (40, 25, 0),
        (true, LeagueDifficulty::Elite, true) => (500, 400, 3),
        (true, LeagueDifficulty::Elite, false) => (90, 60, 0),
    }
}

/// Per-boss status returned by `GET /api/league/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeagueBossStatus {
    pub id: String,
    #[serde(default)]
    pub region: String,
    pub order: u8,
    pub trainer_name: String,
    pub title: String,
    pub hero_class: String,
    pub board_theme: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge_name: Option<String>,
    pub is_champion: bool,
    pub normal_gimmick: String,
    pub elite_gimmick: String,
    pub normal_unlocked: bool,
    pub normal_cleared: bool,
    pub normal_clears: i64,
    pub normal_best_turns: i64,
    pub elite_unlocked: bool,
    pub elite_cleared: bool,
    pub elite_clears: i64,
    pub elite_best_turns: i64,
    pub normal_first_reward_gold: i64,
    pub normal_first_reward_dust: i64,
    pub normal_first_reward_packs: i64,
    pub elite_first_reward_gold: i64,
    pub elite_first_reward_dust: i64,
    pub elite_first_reward_packs: i64,
}

/// Permanent Hall of Fame induction record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HallOfFameEntry {
    pub id: i64,
    pub difficulty: LeagueDifficulty,
    pub hero_class: String,
    pub deck_name: String,
    pub turns: i64,
    pub cleared_at: i64,
}

/// Response payload for `GET /api/league/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeagueStatusResponse {
    pub bosses: Vec<LeagueBossStatus>,
    pub normal_badges: usize,
    pub elite_badges: usize,
    pub elite_unlocked: bool,
    pub hall_of_fame_classes: Vec<String>,
    pub hall_of_fame: Vec<HallOfFameEntry>,
}

/// Post-match outcome attached to `ServerMessage::MatchEnded` when a League match finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaguePostMatchOutcome {
    pub boss_id: String,
    pub boss_name: String,
    pub difficulty: LeagueDifficulty,
    pub won: bool,
    pub first_clear: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge_earned: Option<String>,
    pub hall_of_fame_inducted: bool,
    pub elite_unlocked_now: bool,
    pub bonus_gold: i64,
    pub bonus_dust: i64,
    pub class_packs_awarded: i64,
    pub class_pack_hero: String,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

pub enum LeagueError {
    Auth(AuthError),
    Internal,
}

impl From<AuthError> for LeagueError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for LeagueError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorBody {
                    error: "internal_error",
                    message: "Internal server error.".to_string(),
                }),
            )
                .into_response(),
        }
    }
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Loads full League status for `account_id` inside a synchronous SQLite connection.
pub fn load_league_status<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<LeagueStatusResponse, DbError> {
    let mut progress_map: HashMap<(String, String), (i64, i64)> = HashMap::new();
    let rows = conn.query_map(
        "SELECT boss_id, difficulty, clear_count, best_turns
         FROM league_progress
         WHERE account_id = ?1;",
        db_params![account_id],
        |row| {
            Ok((
                row.get::<String>(0)?,
                row.get::<String>(1)?,
                row.get::<i64>(2)?,
                row.get::<i64>(3)?,
            ))
        },
    )?;
    for (bid, diff, clears, best) in rows {
        progress_map.insert((bid, diff), (clears, best));
    }

    let normal_badges = LEAGUE_BOSSES
        .iter()
        .filter(|b| b.region == "kanto" && !b.is_champion)
        .filter(|b| {
            progress_map
                .get(&(b.id.to_string(), "normal".to_string()))
                .is_some_and(|(c, _)| *c > 0)
        })
        .count();

    let elite_unlocked = progress_map
        .get(&("champion_red".to_string(), "normal".to_string()))
        .is_some_and(|(c, _)| *c > 0);

    let elite_badges = LEAGUE_BOSSES
        .iter()
        .filter(|b| b.region == "kanto" && !b.is_champion)
        .filter(|b| {
            progress_map
                .get(&(b.id.to_string(), "elite".to_string()))
                .is_some_and(|(c, _)| *c > 0)
        })
        .count();

    let bosses = LEAGUE_BOSSES
        .iter()
        .map(|b| {
            let (nc, nbest) = progress_map
                .get(&(b.id.to_string(), "normal".to_string()))
                .copied()
                .unwrap_or((0, 0));
            let (ec, ebest) = progress_map
                .get(&(b.id.to_string(), "elite".to_string()))
                .copied()
                .unwrap_or((0, 0));
            let normal_unlocked = if b.region == "elite_four" {
                elite_unlocked
            } else if b.is_champion {
                normal_badges >= 8
            } else {
                true
            };
            let elite_boss_unlocked = if !elite_unlocked {
                false
            } else if b.region == "elite_four" {
                true
            } else if b.is_champion {
                elite_badges >= 8
            } else {
                true
            };
            let (ng, nd, np) = league_victory_bonus(b, LeagueDifficulty::Normal, true);
            let (eg, ed, ep) = league_victory_bonus(b, LeagueDifficulty::Elite, true);
            LeagueBossStatus {
                id: b.id.to_string(),
                region: b.region.to_string(),
                order: b.order,
                trainer_name: b.trainer_name.to_string(),
                title: b.title.to_string(),
                hero_class: hero_class_to_starter_slug(b.hero_class).to_string(),
                board_theme: b.board_theme.to_string(),
                badge_key: b.badge_key.map(str::to_string),
                badge_name: b.badge_name.map(str::to_string),
                is_champion: b.is_champion,
                normal_gimmick: b.normal_gimmick_desc.to_string(),
                elite_gimmick: b.elite_gimmick_desc.to_string(),
                normal_unlocked,
                normal_cleared: nc > 0,
                normal_clears: nc,
                normal_best_turns: nbest,
                elite_unlocked: elite_boss_unlocked,
                elite_cleared: ec > 0,
                elite_clears: ec,
                elite_best_turns: ebest,
                normal_first_reward_gold: ng,
                normal_first_reward_dust: nd,
                normal_first_reward_packs: np,
                elite_first_reward_gold: eg,
                elite_first_reward_dust: ed,
                elite_first_reward_packs: ep,
            }
        })
        .collect();

    let mut hall_of_fame = Vec::new();
    let mut hof_classes_set = HashSet::new();
    let hof_rows = conn.query_map(
        "SELECT id, difficulty, hero_class, deck_name, turns, cleared_at
         FROM league_hall_of_fame
         WHERE account_id = ?1
         ORDER BY cleared_at DESC, id DESC
         LIMIT 30;",
        db_params![account_id],
        |row| {
            let diff_raw: String = row.get(1)?;
            Ok(HallOfFameEntry {
                id: row.get(0)?,
                difficulty: LeagueDifficulty::from_str_opt(&diff_raw)
                    .unwrap_or(LeagueDifficulty::Normal),
                hero_class: row.get(2)?,
                deck_name: row.get(3)?,
                turns: row.get(4)?,
                cleared_at: row.get(5)?,
            })
        },
    )?;
    for entry in hof_rows {
        hof_classes_set.insert(entry.hero_class.clone());
        hall_of_fame.push(entry);
    }

    let mut hall_of_fame_classes: Vec<String> = hof_classes_set.into_iter().collect();
    hall_of_fame_classes.sort();

    Ok(LeagueStatusResponse {
        bosses,
        normal_badges,
        elite_badges,
        elite_unlocked,
        hall_of_fame_classes,
        hall_of_fame,
    })
}

/// Checks whether `account_id` has unlocked `boss_id` at `difficulty`.
pub async fn is_boss_unlocked(
    db: &Db,
    account_id: i64,
    boss_id: &str,
    difficulty: LeagueDifficulty,
) -> Result<bool, DbError> {
    let boss_id = boss_id.to_string();
    db.call(move |conn| {
        let status = load_league_status(conn, account_id)?;
        let Some(boss) = status.bosses.iter().find(|b| b.id == boss_id) else {
            return Ok(false);
        };
        Ok(match difficulty {
            LeagueDifficulty::Normal => boss.normal_unlocked,
            LeagueDifficulty::Elite => boss.elite_unlocked,
        })
    })
    .await
}

/// Atomically records a League boss victory (or defeat summary), awarding badges,
/// bonus gold/dust, free Class Pack tickets, and Hall of Fame induction on Champion clear.
#[allow(clippy::too_many_arguments)]
pub async fn settle_league_match(
    db: &Db,
    account_id: i64,
    boss_id: &str,
    difficulty: LeagueDifficulty,
    won: bool,
    player_class_slug: &str,
    deck_name: &str,
    deck_cards: &[DeckEntry],
    turns: u32,
) -> Result<LeaguePostMatchOutcome, DbError> {
    let boss = find_boss(boss_id).expect("validated league boss");
    let class_pack_hero = hero_class_to_starter_slug(boss.hero_class).to_string();

    if !won {
        return Ok(LeaguePostMatchOutcome {
            boss_id: boss.id.to_string(),
            boss_name: boss.trainer_name.to_string(),
            difficulty,
            won: false,
            first_clear: false,
            badge_earned: None,
            hall_of_fame_inducted: false,
            elite_unlocked_now: false,
            bonus_gold: 0,
            bonus_dust: 0,
            class_packs_awarded: 0,
            class_pack_hero,
        });
    }

    let now = unix_now_secs();
    let boss_id_owned = boss.id.to_string();
    let diff_str = difficulty.as_str().to_string();
    let player_class_slug = player_class_slug.to_string();
    let deck_name = deck_name.to_string();
    let deck_cards_json = serde_json::to_string(deck_cards).unwrap_or_else(|_| "[]".to_string());
    let turns_i64 = i64::from(turns.max(1));

    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        let existing: Option<(i64, i64)> = tx
            .query_row(
                "SELECT clear_count, best_turns
                 FROM league_progress
                 WHERE account_id = ?1 AND boss_id = ?2 AND difficulty = ?3;",
                db_params![account_id, boss_id_owned, diff_str],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        let first_clear = existing.is_none();
        if let Some((clears, best_turns)) = existing {
            let next_best = if best_turns == 0 {
                turns_i64
            } else {
                best_turns.min(turns_i64)
            };
            tx.execute(
                "UPDATE league_progress
                 SET clear_count = ?1, last_cleared_at = ?2, best_turns = ?3
                 WHERE account_id = ?4 AND boss_id = ?5 AND difficulty = ?6;",
                db_params![
                    clears + 1,
                    now,
                    next_best,
                    account_id,
                    boss_id_owned,
                    diff_str
                ],
            )?;
        } else {
            tx.execute(
                "INSERT INTO league_progress (
                    account_id, boss_id, difficulty, clear_count,
                    first_cleared_at, last_cleared_at, best_turns
                 ) VALUES (?1, ?2, ?3, 1, ?4, ?4, ?5);",
                db_params![account_id, boss_id_owned, diff_str, now, turns_i64],
            )?;
        }

        let (bonus_gold, bonus_dust, class_packs_awarded) =
            league_victory_bonus(boss, difficulty, first_clear);

        tx.execute(
            "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
            db_params![bonus_gold, bonus_dust, account_id],
        )?;
        if class_packs_awarded > 0 {
            grant_class_pack_ticket(&tx, account_id, &class_pack_hero, class_packs_awarded, now)?;
        }

        let hall_of_fame_inducted = boss.is_champion;
        if hall_of_fame_inducted {
            tx.execute(
                "INSERT INTO league_hall_of_fame (
                    account_id, difficulty, hero_class, deck_name, deck_cards_json, turns, cleared_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7);",
                db_params![
                    account_id,
                    diff_str,
                    player_class_slug,
                    deck_name,
                    deck_cards_json,
                    turns_i64,
                    now
                ],
            )?;
        }

        tx.commit()?;

        Ok(LeaguePostMatchOutcome {
            boss_id: boss.id.to_string(),
            boss_name: boss.trainer_name.to_string(),
            difficulty,
            won: true,
            first_clear,
            badge_earned: if first_clear {
                boss.badge_key.map(str::to_string)
            } else {
                None
            },
            hall_of_fame_inducted,
            elite_unlocked_now: boss.is_champion && difficulty == LeagueDifficulty::Normal && first_clear,
            bonus_gold,
            bonus_dust,
            class_packs_awarded,
            class_pack_hero,
        })
    })
    .await
}

/// `GET /api/league/status` (authenticated)
pub async fn league_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<LeagueStatusResponse>, LeagueError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let status = state
        .db
        .call(move |conn| load_league_status(conn, account_id))
        .await
        .map_err(|_| LeagueError::Internal)?;
    Ok(Json(status))
}

/// `GET /api/league/hall-of-fame` (authenticated)
pub async fn league_hall_of_fame_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<HallOfFameEntry>>, LeagueError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let entries = state
        .db
        .call(move |conn| {
            let status = load_league_status(conn, account_id)?;
            Ok(status.hall_of_fame)
        })
        .await
        .map_err(|_| LeagueError::Internal)?;
    Ok(Json(entries))
}
