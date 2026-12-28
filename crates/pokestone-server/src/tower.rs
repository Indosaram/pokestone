//! Infinitely replayable Roguelike Battle Tower (7-Floor Climb + Endless Mode Floor 8+).
//!
//! - Free entry with zero owned-card requirements: pick any of the 9 classes and start
//!   with a curated 12-card starter deck.
//! - After each floor victory, pick 1 of 3 thematic 3-card buckets to expand your run deck,
//!   plus 1 of 3 Pokemon Held-Item Relics on even floors (2, 4, 6, 8, 10, ...).
//! - Clearing Floor 7 unlocks a choice: **Claim & Finish** for Tower Victory rewards, or
//!   **Enter Endless Mode (Floor 8+)** with scaling opponent HP/passives forever!
//! - Full SQLite persistence (`tower_runs`) allows pausing and resuming across sessions.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{
    hero_class_meta, CardDatabase, CardFinish, CardKind, HeroClass, PassiveEffect, Rarity,
    DECK_SIZE,
};
use rand::{rngs::StdRng, Rng, SeedableRng};
use crate::db::{DbQuery, DbRow, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::db::{Db, DbError};
use crate::decks::parse_hero_class;
use crate::gacha::hero_class_to_starter_slug;
use crate::AppState;

/// Standard climb target before Endless Mode opens.
pub const TOWER_STANDARD_FLOORS: i64 = 7;

/// Static catalog definition for a Battle Tower Held-Item Relic (matching `manifest.json` items).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TowerRelicDef {
    pub id: String,
    pub item_key: String,
    pub name: String,
    pub description: String,
    pub effects: Vec<PassiveEffect>,
}

/// Returns all 8 Battle Tower Held-Item Relics mapped to `manifest.json` item icons.
pub fn all_tower_relics() -> Vec<TowerRelicDef> {
    vec![
        TowerRelicDef {
            id: "leftovers".to_string(),
            item_key: "leftovers".to_string(),
            name: "Leftovers".to_string(),
            description: "Restore 2 Hero Health at the end of every turn.".to_string(),
            effects: vec![PassiveEffect::EndOfTurnHeroHeal { amount: 2 }],
        },
        TowerRelicDef {
            id: "choice_band".to_string(),
            item_key: "choice_band".to_string(),
            name: "Choice Band".to_string(),
            description: "All your summoned Pokémon gain +1 Attack.".to_string(),
            effects: vec![PassiveEffect::FriendlyMinionAttackBonus { amount: 1 }],
        },
        TowerRelicDef {
            id: "focus_sash".to_string(),
            item_key: "focus_sash".to_string(),
            name: "Focus Sash".to_string(),
            description: "Once per battle, survive lethal hero damage at 1 HP and gain +3 Armor."
                .to_string(),
            effects: vec![PassiveEffect::FocusSash { armor_gain: 3 }],
        },
        TowerRelicDef {
            id: "rare_candy".to_string(),
            item_key: "rare_candy".to_string(),
            name: "Rare Candy".to_string(),
            description: "Evolutions cost 1 less mana and gain an extra +2/+2.".to_string(),
            effects: vec![PassiveEffect::EvolveBonus {
                cost_reduction: 1,
                bonus_attack: 2,
                bonus_health: 2,
            }],
        },
        TowerRelicDef {
            id: "super_potion".to_string(),
            item_key: "super_potion".to_string(),
            name: "Super Potion".to_string(),
            description: "Begin every Tower battle with +8 Max Health.".to_string(),
            effects: vec![PassiveEffect::StartingMaxHp { amount: 8 }],
        },
        TowerRelicDef {
            id: "max_revive".to_string(),
            item_key: "max_revive".to_string(),
            name: "Max Revive".to_string(),
            description: "Once per battle, revive your first fallen Pokémon with 1 Health."
                .to_string(),
            effects: vec![PassiveEffect::MaxRevive],
        },
        TowerRelicDef {
            id: "master_ball".to_string(),
            item_key: "master_ball".to_string(),
            name: "Master Ball".to_string(),
            description: "Start every battle with a random Golden Legendary costing 2 less."
                .to_string(),
            effects: vec![PassiveEffect::StartingBonusLegendary { cost_reduction: 2 }],
        },
        TowerRelicDef {
            id: "type_charm".to_string(),
            item_key: "potion".to_string(),
            name: "Type Surge Vial".to_string(),
            description: "Start every battle with +2 Type Burst charges and +4 Armor.".to_string(),
            effects: vec![
                PassiveEffect::StartingTypeBurstCharges { extra: 2 },
                PassiveEffect::StartingArmor { amount: 4 },
            ],
        },
        TowerRelicDef {
            id: "choice_scarf".to_string(),
            item_key: "premier_ball".to_string(),
            name: "Choice Scarf".to_string(),
            description: "Your first card played each turn costs 1 less mana.".to_string(),
            effects: vec![PassiveEffect::FirstCardCostReduction { amount: 1 }],
        },
        TowerRelicDef {
            id: "inverse_orb".to_string(),
            item_key: "ultra_ball".to_string(),
            name: "Inverse Orb".to_string(),
            description: "Permanently flips Type Burst matchups (x2 <-> x0.5, x0 -> x2)."
                .to_string(),
            effects: vec![PassiveEffect::PermanentInverseRoom],
        },
    ]
}

/// Computes the canonical UTC date string `YYYY-MM-DD` for Daily Seed Battle Tower.
pub fn today_daily_key() -> String {
    let secs = unix_now_secs().max(0) as u64;
    let days = (secs / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

/// Deterministic positive 63-bit seed shared by every trainer playing today's Daily Seed Tower.
pub fn daily_seed_for_key(daily_key: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("pokestone:daily-tower:{daily_key}").as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash & 0x7FFF_FFFF_FFFF_FFFF
}

pub fn find_relic(id: &str) -> Option<TowerRelicDef> {
    all_tower_relics().into_iter().find(|r| r.id == id)
}

/// Converts a list of relic IDs into `PassiveEffect`s for the player's `MatchModifiers`.
pub fn relics_to_passives(relic_ids: &[String]) -> Vec<PassiveEffect> {
    let catalog = all_tower_relics();
    let mut passives = Vec::new();
    for id in relic_ids {
        if let Some(def) = catalog.iter().find(|r| r.id == *id) {
            passives.extend(def.effects.clone());
        }
    }
    passives
}

/// Single 3-card draft bundle offered after a Battle Tower victory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerCardBucket {
    pub title: String,
    pub cards: Vec<String>,
}

/// Pending draft choices persisted on a run after clearing a floor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingTowerDraft {
    pub cleared_floor: i64,
    pub card_buckets: Vec<TowerCardBucket>,
    #[serde(default)]
    pub relic_choices: Vec<TowerRelicDef>,
    /// True right after clearing Floor 7 so the player can either Claim Victory or enter Endless Mode.
    #[serde(default)]
    pub milestone_victory_reached: bool,
}

/// Active or completed Battle Tower run snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerRunSummary {
    pub id: i64,
    pub hero_class: String,
    #[serde(default)]
    pub run_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_key: Option<String>,
    pub status: String,
    pub floor: i64,
    pub highest_floor_cleared: i64,
    pub endless_mode: bool,
    pub deck: Vec<String>,
    #[serde(default)]
    pub shiny_indices: Vec<usize>,
    pub relics: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_draft: Option<PendingTowerDraft>,
    pub wins: i64,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub next_opponent_name: String,
    pub next_opponent_class: String,
    pub next_opponent_hp: i32,
    pub next_opponent_theme: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Single row on today's Daily Seed Battle Tower leaderboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyTowerLeaderboardRow {
    pub rank: usize,
    pub nickname: String,
    pub hero_class: String,
    pub highest_floor: i64,
    pub wins: i64,
    pub endless_mode: bool,
}

/// Response payload for `GET /api/tower/daily-leaderboard`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyTowerLeaderboardResponse {
    pub daily_key: String,
    pub entries: Vec<DailyTowerLeaderboardRow>,
}

/// Response payload for `GET /api/tower/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerStatusResponse {
    pub active_run: Option<TowerRunSummary>,
    pub best_floor: i64,
    pub total_clears: i64,
    pub endless_best_floor: i64,
    #[serde(default)]
    pub daily_key_today: String,
    #[serde(default)]
    pub daily_best_floor_today: i64,
    pub recent_runs: Vec<TowerRunSummary>,
    pub relic_catalog: Vec<TowerRelicDef>,
}

/// Post-match outcome attached to `ServerMessage::MatchEnded` for Tower battles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerPostMatchOutcome {
    pub run_id: i64,
    pub floor: i64,
    pub won: bool,
    pub run_finished: bool,
    pub reached_standard_victory: bool,
    pub endless_mode: bool,
    pub run_bonus_gold: i64,
    pub run_bonus_dust: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_draft: Option<PendingTowerDraft>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartTowerRunRequest {
    pub hero_class: String,
    #[serde(default)]
    pub run_kind: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SubmitTowerDraftRequest {
    pub run_id: i64,
    pub bucket_index: usize,
    #[serde(default)]
    pub relic_index: Option<usize>,
    /// Optional strategic campfire node: `"trim"` (remove 1 card) or `"forge"` (upgrade 1 card to Shiny +1/+1).
    #[serde(default)]
    pub camp_action: Option<String>,
    #[serde(default)]
    pub camp_card_index: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TowerRunActionRequest {
    pub run_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishTowerRunResponse {
    pub run: TowerRunSummary,
    pub bonus_gold: i64,
    pub bonus_dust: i64,
    pub gold_balance: i64,
    pub dust_balance: i64,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

pub enum TowerError {
    Auth(AuthError),
    InvalidHeroClass,
    ActiveRunExists,
    RunNotFound,
    InvalidRunState(String),
    InvalidDraftChoice,
    Internal,
}

impl From<AuthError> for TowerError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for TowerError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::InvalidHeroClass => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_hero_class",
                    message: "Hero class must be one of the 9 playable Pokemon classes."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::ActiveRunExists => (
                StatusCode::CONFLICT,
                Json(ErrorBody {
                    error: "active_run_exists",
                    message: "You already have an active Battle Tower run. Finish or abandon it first."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::RunNotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "tower_run_not_found",
                    message: "Battle Tower run not found.".to_string(),
                }),
            )
                .into_response(),
            Self::InvalidRunState(msg) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_run_state",
                    message: msg,
                }),
            )
                .into_response(),
            Self::InvalidDraftChoice => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_draft_choice",
                    message: "Selected draft option is out of bounds.".to_string(),
                }),
            )
                .into_response(),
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

/// Builds a curated 12-card starter deck for `hero_class` (6 class minions + 4 class spells/weapons + 2 Neutrals).
pub fn build_tower_starter_deck(hero_class: HeroClass) -> Vec<String> {
    let db = CardDatabase::standard_core();
    let mut class_minions: Vec<_> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.kind == CardKind::Minion && c.def.rarity != Rarity::Legendary)
        .collect();
    class_minions.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    let mut class_non_minions: Vec<_> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.kind != CardKind::Minion && c.def.rarity != Rarity::Legendary)
        .collect();
    class_non_minions.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));

    let mut deck = Vec::with_capacity(12);
    // 1. Reserve 6 early/mid class minions so every class starts with a playable board curve.
    for entry in &class_minions {
        if deck.len() >= 6 {
            break;
        }
        let take = if entry.def.cost <= 3 { 2 } else { 1 };
        for _ in 0..take.min(entry.def.rarity.max_copies_in_deck()) {
            if deck.len() >= 6 {
                break;
            }
            deck.push(entry.def.id.clone());
        }
    }
    // 2. Add 4 low/mid class spells, weapons, or secrets (1 copy each first for variety, then 2nd copy).
    for pass in 0..2 {
        for entry in &class_non_minions {
            if deck.len() >= 10 {
                break;
            }
            let already = deck.iter().filter(|id| id.as_str() == entry.def.id).count();
            if already <= pass && already < entry.def.rarity.max_copies_in_deck() {
                deck.push(entry.def.id.clone());
            }
        }
    }
    // Fallback to additional class minions if a class has fewer than 4 non-minions.
    for entry in &class_minions {
        if deck.len() >= 10 {
            break;
        }
        let already = deck.iter().filter(|id| id.as_str() == entry.def.id).count();
        if already < entry.def.rarity.max_copies_in_deck() {
            deck.push(entry.def.id.clone());
        }
    }
    // 3. Fill remaining 2 slots with Eevee + early neutral curve.
    for neutral_id in ["neutral_25", "neutral_04"] {
        if deck.len() < 12 && db.get(neutral_id).is_some() {
            deck.push(neutral_id.to_string());
        }
    }
    deck
}

/// Deterministic floor opponent specification (works for Floors 1..7 and Endless Floor 8+!).
pub struct TowerFloorEncounter {
    pub opponent_name: String,
    pub hero_class: HeroClass,
    pub board_theme: String,
    pub hp: i32,
    pub deck: Vec<(String, CardFinish)>,
    pub ai_passives: Vec<PassiveEffect>,
}

pub fn build_tower_floor_encounter(seed: u64, floor: i64) -> TowerFloorEncounter {
    let f = floor.max(1);
    let idx = ((seed.wrapping_add((f as u64).wrapping_mul(31))) % 9) as usize;
    let hero_class = HeroClass::ALL[idx];
    let meta = hero_class_meta(hero_class);

    let (hp, title_prefix, mut ai_passives) = match f {
        1 => (20, "Tower Novice", vec![PassiveEffect::StartingMaxHp { amount: -10 }]),
        2 => (24, "Tower Scout", vec![PassiveEffect::StartingMaxHp { amount: -6 }]),
        3 => (27, "Tower Ace", vec![PassiveEffect::StartingMaxHp { amount: -3 }]),
        4 => (30, "Tower Veteran", vec![]),
        5 => (33, "Tower Specialist", vec![PassiveEffect::StartingMaxHp { amount: 3 }]),
        6 => (
            36,
            "Tower Brain",
            vec![
                PassiveEffect::StartingMaxHp { amount: 6 },
                PassiveEffect::StartingArmor { amount: 3 },
            ],
        ),
        7 => (
            40,
            "Tower Tycoon",
            vec![
                PassiveEffect::StartingMaxHp { amount: 10 },
                PassiveEffect::StartingArmor { amount: 4 },
                PassiveEffect::StartingTypeBurstCharges { extra: 1 },
            ],
        ),
        endless => {
            let extra_tiers = (endless - 7) as i32;
            let bonus_hp = 10 + extra_tiers * 5;
            let mut passives = vec![
                PassiveEffect::StartingMaxHp { amount: bonus_hp },
                PassiveEffect::StartingArmor {
                    amount: (4 + extra_tiers * 2).min(20) as u32,
                },
                PassiveEffect::StartingTypeBurstCharges { extra: 1 },
            ];
            if endless >= 9 {
                passives.push(PassiveEffect::FriendlyMinionAttackBonus { amount: 1 });
            }
            if endless >= 11 {
                passives.push(PassiveEffect::StartingExtraMana { extra: 1 });
            }
            if endless >= 13 {
                passives.push(PassiveEffect::PassiveSpellDamage { amount: 1 });
            }
            (30 + bonus_hp, "Endless Apex", passives)
        }
    };

    if f == 6 {
        ai_passives.push(PassiveEffect::PassiveSpellDamage { amount: 1 });
    }

    // Build floor-scaled deck (16 cards on floor 1 ramping up to 30 cards by floor 5+).
    let deck_size = ((14 + f * 3) as usize).min(DECK_SIZE);
    let db = CardDatabase::standard_core();
    let mut class_cards = db.class_cards(hero_class);
    let mut rng = StdRng::seed_from_u64(seed.wrapping_mul(0x9E37_79B9).wrapping_add(f as u64));

    if f <= 3 {
        class_cards.sort_by_key(|c| {
            let kind_rank = if c.def.kind == CardKind::Minion { 0 } else { 1 };
            (kind_rank, c.def.cost, c.def.id.as_str())
        });
    } else {
        class_cards.sort_by_key(|c| {
            let r = match c.def.rarity {
                Rarity::Legendary => 0,
                Rarity::Epic => 1,
                Rarity::Rare => 2,
                Rarity::Common => 3,
            };
            let kind_rank = if c.def.kind == CardKind::Minion { 0 } else { 1 };
            (r, kind_rank, c.def.cost, c.def.id.as_str())
        });
    }

    let mut deck = Vec::with_capacity(deck_size);
    let allow_legendaries = f >= 4;
    let max_non_minions = deck_size * 4 / 10;
    let mut non_minion_count = 0usize;
    for entry in class_cards {
        if !allow_legendaries && entry.def.rarity == Rarity::Legendary {
            continue;
        }
        let is_non_minion = entry.def.kind != CardKind::Minion;
        let finish = if f >= 7 && entry.def.rarity == Rarity::Legendary {
            CardFinish::Golden
        } else {
            CardFinish::Normal
        };
        for _ in 0..entry.def.rarity.max_copies_in_deck() {
            if deck.len() >= deck_size {
                break;
            }
            if is_non_minion && non_minion_count >= max_non_minions {
                break;
            }
            deck.push((entry.def.id.clone(), finish));
            if is_non_minion {
                non_minion_count += 1;
            }
        }
        if deck.len() >= deck_size {
            break;
        }
    }

    let mut neutrals = db.neutral_cards();
    neutrals.sort_by_key(|c| c.def.id.as_str());
    while deck.len() < deck_size && !neutrals.is_empty() {
        let pick = neutrals[rng.gen_range(0..neutrals.len())];
        if !allow_legendaries && pick.def.rarity == Rarity::Legendary {
            continue;
        }
        deck.push((pick.def.id.clone(), CardFinish::Normal));
    }

    TowerFloorEncounter {
        opponent_name: format!("F{f} {title_prefix} {}", meta.trainer_name),
        hero_class,
        board_theme: meta.board_theme_id,
        hp,
        deck,
        ai_passives,
    }
}

/// Generates 3 thematic card buckets + optional 3 Held-Item Relic choices after clearing `cleared_floor`.
pub fn generate_tower_draft(
    seed: u64,
    hero_class: HeroClass,
    cleared_floor: i64,
    owned_relics: &[String],
) -> PendingTowerDraft {
    let mut rng = StdRng::seed_from_u64(
        seed.wrapping_mul(0x517C_C1B7)
            .wrapping_add((cleared_floor as u64).wrapping_mul(997)),
    );
    let db = CardDatabase::standard_core();
    let class_cards: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .map(|c| c.def.id.clone())
        .collect();
    let class_low: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.cost <= 3)
        .map(|c| c.def.id.clone())
        .collect();
    let class_high: Vec<String> = db
        .class_cards(hero_class)
        .into_iter()
        .filter(|c| c.def.cost >= 4)
        .map(|c| c.def.id.clone())
        .collect();
    let legendaries: Vec<String> = db
        .collectible_cards()
        .filter(|c| {
            c.def.rarity == Rarity::Legendary
                && (c.def.class == Some(hero_class) || c.def.class.is_none())
        })
        .map(|c| c.def.id.clone())
        .collect();
    let neutrals: Vec<String> = db
        .neutral_cards()
        .into_iter()
        .map(|c| c.def.id.clone())
        .collect();

    let pick3 = |rng: &mut StdRng, pool: &[String], fallback: &[String]| -> Vec<String> {
        let src = if pool.is_empty() { fallback } else { pool };
        (0..3)
            .map(|_| src[rng.gen_range(0..src.len())].clone())
            .collect()
    };

    let mut bucket_ace = Vec::with_capacity(3);
    if !legendaries.is_empty() && cleared_floor >= 2 {
        bucket_ace.push(legendaries[rng.gen_range(0..legendaries.len())].clone());
        bucket_ace.extend(pick3(&mut rng, &class_high, &class_cards).into_iter().take(2));
    } else {
        bucket_ace = pick3(&mut rng, &class_high, &class_cards);
    }

    let card_buckets = vec![
        TowerCardBucket {
            title: "Tempo & Evolution Pack".to_string(),
            cards: pick3(&mut rng, &class_low, &class_cards),
        },
        TowerCardBucket {
            title: if cleared_floor >= 2 {
                "Ace & Legendary Pack".to_string()
            } else {
                "Heavy Power Pack".to_string()
            },
            cards: bucket_ace,
        },
        TowerCardBucket {
            title: "Wild Synergy Pack".to_string(),
            cards: vec![
                class_cards[rng.gen_range(0..class_cards.len())].clone(),
                neutrals[rng.gen_range(0..neutrals.len())].clone(),
                neutrals[rng.gen_range(0..neutrals.len())].clone(),
            ],
        },
    ];

    // Offer a Held-Item Relic on even floors (2, 4, 6, 8, 10, ...) AND on Floor 1 so the run feels roguelike fast!
    let offers_relic = cleared_floor == 1 || cleared_floor % 2 == 0;
    let relic_choices = if offers_relic {
        let all = all_tower_relics();
        let unowned: Vec<TowerRelicDef> = all
            .iter()
            .filter(|r| !owned_relics.iter().any(|o| o == &r.id))
            .cloned()
            .collect();
        let mut pool = if unowned.len() >= 3 { unowned } else { all };
        let mut chosen = Vec::with_capacity(3);
        while chosen.len() < 3 && !pool.is_empty() {
            let idx = rng.gen_range(0..pool.len());
            chosen.push(pool.swap_remove(idx));
        }
        chosen
    } else {
        Vec::new()
    };

    PendingTowerDraft {
        cleared_floor,
        card_buckets,
        relic_choices,
        milestone_victory_reached: cleared_floor == TOWER_STANDARD_FLOORS,
    }
}

/// Computes end-of-run bonus `(gold, dust)` based on `highest_floor_cleared`.
pub const fn tower_run_payout(highest_floor_cleared: i64) -> (i64, i64) {
    let base_gold = highest_floor_cleared * 25;
    let base_dust = highest_floor_cleared * 20;
    let clear_bonus_gold = if highest_floor_cleared >= TOWER_STANDARD_FLOORS {
        120
    } else {
        0
    };
    let clear_bonus_dust = if highest_floor_cleared >= TOWER_STANDARD_FLOORS {
        100
    } else {
        0
    };
    (base_gold + clear_bonus_gold, base_dust + clear_bonus_dust)
}

fn row_to_run_summary(row: &DbRow<'_>) -> Result<TowerRunSummary, DbError> {
    let id: i64 = row.get(0)?;
    let hero_class: String = row.get(1)?;
    let status: String = row.get(2)?;
    let floor: i64 = row.get(3)?;
    let highest_floor_cleared: i64 = row.get(4)?;
    let endless_mode: bool = row.get::<i64>(5)? != 0;
    let deck_json: String = row.get(6)?;
    let relics_json: String = row.get(7)?;
    let pending_json: Option<String> = row.get(8)?;
    let wins: i64 = row.get(9)?;
    let seed: i64 = row.get(10)?;
    let reward_gold: i64 = row.get(11)?;
    let reward_dust: i64 = row.get(12)?;
    let created_at: i64 = row.get(13)?;
    let updated_at: i64 = row.get(14)?;
    let run_kind: String = row.get(15)?;
    let daily_key: Option<String> = row.get(16)?;
    let shiny_json: String = row.get(17)?;

    let deck: Vec<String> = serde_json::from_str(&deck_json).unwrap_or_default();
    let relics: Vec<String> = serde_json::from_str(&relics_json).unwrap_or_default();
    let shiny_indices: Vec<usize> = serde_json::from_str(&shiny_json).unwrap_or_default();
    let pending_draft: Option<PendingTowerDraft> = pending_json
        .as_deref()
        .and_then(|raw| serde_json::from_str(raw).ok());
    let encounter = build_tower_floor_encounter(seed as u64, floor);

    Ok(TowerRunSummary {
        id,
        hero_class,
        run_kind,
        daily_key,
        status,
        floor,
        highest_floor_cleared,
        endless_mode,
        deck,
        shiny_indices,
        relics,
        pending_draft,
        wins,
        reward_gold,
        reward_dust,
        next_opponent_name: encounter.opponent_name,
        next_opponent_class: hero_class_to_starter_slug(encounter.hero_class).to_string(),
        next_opponent_hp: encounter.hp,
        next_opponent_theme: encounter.board_theme,
        created_at,
        updated_at,
    })
}

const SELECT_RUN_COLS: &str = "id, hero_class, status, floor, highest_floor_cleared, endless_mode,
    deck_json, relics_json, pending_draft_json, wins, seed,
    reward_gold, reward_dust, created_at, updated_at, run_kind, daily_key, shiny_indices_json";

/// Loads a live Battle Tower run ready to start a floor match.
pub async fn load_run_for_match(
    db: &Db,
    account_id: i64,
    run_id: i64,
) -> Result<Result<(TowerRunSummary, u64), TowerError>, DbError> {
    db.call(move |conn| {
        let sql = format!(
            "SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1 AND account_id = ?2;"
        );
        let row: Option<(TowerRunSummary, i64)> = conn
            .query_row(&sql, db_params![run_id, account_id], |r| {
                Ok((row_to_run_summary(r)?, r.get::<i64>(10)?))
            })
            .optional()?;
        let Some((summary, seed)) = row else {
            return Ok(Err(TowerError::RunNotFound));
        };
        if summary.status != "active" {
            return Ok(Err(TowerError::InvalidRunState(format!(
                "Tower run status is '{}' — complete draft or start a new run.",
                summary.status
            ))));
        }
        Ok(Ok((summary, seed as u64)))
    })
    .await
}

/// Records the outcome of a Battle Tower floor battle inside `match_actor.rs`.
pub async fn settle_tower_battle(
    db: &Db,
    account_id: i64,
    run_id: i64,
    floor: i64,
    won: bool,
) -> Result<TowerPostMatchOutcome, DbError> {
    let now = unix_now_secs();
    db.call(move |conn| {
        let tx = conn.transaction_immediate()?;
        tx.lock_account(account_id)?;
        let row: Option<(String, String, i64, i64, i64, String, i64, i64)> = tx
            .query_row(
                "SELECT status, hero_class, floor, highest_floor_cleared, endless_mode, relics_json, wins, seed
                 FROM tower_runs
                 WHERE id = ?1 AND account_id = ?2;",
                db_params![run_id, account_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )
            .optional()?;

        let Some((status, hero_slug, cur_floor, highest_before, endless_int, relics_json, wins, seed)) =
            row
        else {
            return Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won,
                run_finished: true,
                reached_standard_victory: false,
                endless_mode: false,
                run_bonus_gold: 0,
                run_bonus_dust: 0,
                pending_draft: None,
            });
        };

        let endless_mode = endless_int != 0;

        // Guard against mid-battle abandon double-payout and post-abandon run resurrection.
        if status != "active" || cur_floor != floor {
            return Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won,
                run_finished: true,
                reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                endless_mode,
                run_bonus_gold: 0,
                run_bonus_dust: 0,
                pending_draft: None,
            });
        }

        if won {
            let hero_class = parse_hero_class(&hero_slug).unwrap_or(HeroClass::Fire);
            let relics: Vec<String> = serde_json::from_str(&relics_json).unwrap_or_default();
            let new_highest = highest_before.max(floor);
            let draft = generate_tower_draft(seed as u64, hero_class, floor, &relics);
            let draft_json = serde_json::to_string(&draft).unwrap_or_else(|_| "{}".to_string());
            let next_status = if floor == TOWER_STANDARD_FLOORS && !endless_mode {
                "awaiting_endless_choice"
            } else {
                "awaiting_draft"
            };
            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = ?1, highest_floor_cleared = ?2, wins = ?3,
                     pending_draft_json = ?4, updated_at = ?5
                 WHERE id = ?6 AND account_id = ?7 AND status = 'active' AND floor = ?8;",
                db_params![
                    next_status,
                    new_highest,
                    wins + 1,
                    draft_json,
                    now,
                    run_id,
                    account_id,
                    floor
                ],
            )?;
            if updated != 1 {
                return Ok(TowerPostMatchOutcome {
                    run_id,
                    floor,
                    won,
                    run_finished: true,
                    reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                    endless_mode,
                    run_bonus_gold: 0,
                    run_bonus_dust: 0,
                    pending_draft: None,
                });
            }
            tx.commit()?;
            Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won: true,
                run_finished: false,
                reached_standard_victory: floor == TOWER_STANDARD_FLOORS && !endless_mode,
                endless_mode,
                run_bonus_gold: 0,
                run_bonus_dust: 0,
                pending_draft: Some(draft),
            })
        } else {
            let (bonus_gold, bonus_dust) = tower_run_payout(highest_before);
            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = 'completed', pending_draft_json = NULL,
                     reward_gold = ?1, reward_dust = ?2, updated_at = ?3, finished_at = ?3
                 WHERE id = ?4 AND account_id = ?5 AND status = 'active' AND floor = ?6;",
                db_params![bonus_gold, bonus_dust, now, run_id, account_id, floor],
            )?;
            if updated != 1 {
                return Ok(TowerPostMatchOutcome {
                    run_id,
                    floor,
                    won: false,
                    run_finished: true,
                    reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                    endless_mode,
                    run_bonus_gold: 0,
                    run_bonus_dust: 0,
                    pending_draft: None,
                });
            }
            tx.execute(
                "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                db_params![bonus_gold, bonus_dust, account_id],
            )?;
            tx.commit()?;
            Ok(TowerPostMatchOutcome {
                run_id,
                floor,
                won: false,
                run_finished: true,
                reached_standard_victory: highest_before >= TOWER_STANDARD_FLOORS,
                endless_mode,
                run_bonus_gold: bonus_gold,
                run_bonus_dust: bonus_dust,
                pending_draft: None,
            })
        }
    })
    .await
}

/// `GET /api/tower/status` (authenticated)
pub async fn tower_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<TowerStatusResponse>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let today = today_daily_key();

    let resp = state
        .db
        .call(move |conn| {
            let active_sql = format!(
                "SELECT {SELECT_RUN_COLS}
                 FROM tower_runs
                 WHERE account_id = ?1
                   AND status IN ('active', 'awaiting_draft', 'awaiting_endless_choice')
                 ORDER BY updated_at DESC, id DESC
                 LIMIT 1;"
            );
            let active_run = conn
                .query_row(&active_sql, db_params![account_id], row_to_run_summary)
                .optional()?;

            let (best_floor, total_clears, endless_best_floor): (i64, i64, i64) = conn.query_row(
                "SELECT COALESCE(MAX(highest_floor_cleared), 0),
                        COALESCE(SUM(CASE WHEN highest_floor_cleared >= 7 THEN 1 ELSE 0 END), 0),
                        COALESCE(MAX(CASE WHEN endless_mode = 1 THEN highest_floor_cleared ELSE 0 END), 0)
                 FROM tower_runs
                 WHERE account_id = ?1;",
                db_params![account_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;

            let daily_best_floor_today: i64 = conn.query_row(
                "SELECT COALESCE(MAX(highest_floor_cleared), 0)
                 FROM tower_runs
                 WHERE account_id = ?1 AND run_kind = 'daily' AND daily_key = ?2;",
                db_params![account_id, today],
                |r| r.get(0),
            )?;

            let recent_sql = format!(
                "SELECT {SELECT_RUN_COLS}
                 FROM tower_runs
                 WHERE account_id = ?1 AND status IN ('completed', 'abandoned')
                 ORDER BY updated_at DESC, id DESC
                 LIMIT 10;"
            );
            let recent_runs =
                conn.query_map(&recent_sql, db_params![account_id], row_to_run_summary)?;

            Ok(TowerStatusResponse {
                active_run,
                best_floor,
                total_clears,
                endless_best_floor,
                daily_key_today: today,
                daily_best_floor_today,
                recent_runs,
                relic_catalog: all_tower_relics(),
            })
        })
        .await
        .map_err(|_| TowerError::Internal)?;

    Ok(Json(resp))
}

/// `GET /api/tower/daily-leaderboard` (authenticated): today's shared-seed Battle Tower leaderboard.
pub async fn daily_tower_leaderboard_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DailyTowerLeaderboardResponse>, TowerError> {
    let _account = authenticate_bearer(&state, &headers).await?;
    let today = today_daily_key();
    let today_db = today.clone();

    let entries = state
        .db
        .call(move |conn| {
            let rows = conn.query_map(
                "SELECT a.nickname,
                        (SELECT t2.hero_class FROM tower_runs t2
                         WHERE t2.account_id = a.id AND t2.run_kind = 'daily' AND t2.daily_key = ?1
                         ORDER BY t2.highest_floor_cleared DESC, t2.wins DESC, t2.id DESC LIMIT 1),
                        MAX(t.highest_floor_cleared) AS best_floor,
                        MAX(t.wins) AS best_wins,
                        MAX(t.endless_mode) AS endless
                 FROM tower_runs t
                 INNER JOIN accounts a ON a.id = t.account_id
                 LEFT JOIN account_trust tr ON tr.account_id = a.id
                 WHERE t.run_kind = 'daily'
                   AND t.daily_key = ?1
                   AND t.highest_floor_cleared > 0
                   AND COALESCE(tr.trust_state, 'clean') NOT IN ('shadow_restricted', 'pending_wave_ban', 'banned')
                 GROUP BY a.id, a.nickname
                 ORDER BY best_floor DESC, best_wins DESC, a.id ASC
                 LIMIT 50;",
                db_params![today_db],
                |r| {
                    Ok((
                        r.get::<String>(0)?,
                        r.get::<Option<String>>(1)?,
                        r.get::<i64>(2)?,
                        r.get::<i64>(3)?,
                        r.get::<i64>(4)?,
                    ))
                },
            )?;
            let mut out = Vec::with_capacity(rows.len());
            for (i, (nickname, hc, highest_floor, wins, endless)) in rows.into_iter().enumerate() {
                out.push(DailyTowerLeaderboardRow {
                    rank: i + 1,
                    nickname,
                    hero_class: hc.unwrap_or_else(|| "fire".to_string()),
                    highest_floor,
                    wins,
                    endless_mode: endless != 0,
                });
            }
            Ok(out)
        })
        .await
        .map_err(|_| TowerError::Internal)?;

    Ok(Json(DailyTowerLeaderboardResponse {
        daily_key: today,
        entries,
    }))
}

/// `POST /api/tower/start` (authenticated): starts a free Floor 1 Battle Tower run
/// (`run_kind`: `"standard"` or `"daily"`).
pub async fn start_tower_run_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<StartTowerRunRequest>,
) -> Result<(StatusCode, Json<TowerRunSummary>), TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let hero_class = parse_hero_class(&payload.hero_class).ok_or(TowerError::InvalidHeroClass)?;
    let hero_slug = hero_class_to_starter_slug(hero_class).to_string();
    let starter_deck = build_tower_starter_deck(hero_class);
    let deck_json = serde_json::to_string(&starter_deck).map_err(|_| TowerError::Internal)?;
    let is_daily = payload.run_kind.trim().eq_ignore_ascii_case("daily");
    let run_kind = if is_daily { "daily" } else { "standard" }.to_string();
    let daily_key = if is_daily {
        Some(today_daily_key())
    } else {
        None
    };
    let seed = if let Some(ref key) = daily_key {
        daily_seed_for_key(key) as i64
    } else {
        (rand::rngs::OsRng.gen::<u64>() & 0x7FFF_FFFF_FFFF_FFFF) as i64
    };
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<TowerRunSummary, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let existing: bool = tx
                .query_row(
                    "SELECT 1 FROM tower_runs
                     WHERE account_id = ?1
                       AND status IN ('active', 'awaiting_draft', 'awaiting_endless_choice')
                     LIMIT 1;",
                    db_params![account_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if existing {
                return Ok(Err(TowerError::ActiveRunExists));
            }

            // Anti-retry rule for Daily Seed Tower: only the first daily attempt counts on the
            // official leaderboard; subsequent attempts the same day run as `daily_practice`.
            let effective_run_kind = if let Some(ref key) = daily_key {
                let already_tried_today: bool = tx
                    .query_row(
                        "SELECT 1 FROM tower_runs
                         WHERE account_id = ?1 AND run_kind = 'daily' AND daily_key = ?2
                         LIMIT 1;",
                        db_params![account_id, key],
                        |_| Ok(true),
                    )
                    .optional()?
                    .unwrap_or(false);
                if already_tried_today {
                    "daily_practice".to_string()
                } else {
                    run_kind
                }
            } else {
                run_kind
            };

            let run_id: i64 = tx.query_row(
                "INSERT INTO tower_runs (
                    account_id, hero_class, status, floor, highest_floor_cleared, endless_mode,
                    deck_json, relics_json, pending_draft_json, wins, seed,
                    reward_gold, reward_dust, created_at, updated_at,
                    run_kind, daily_key, shiny_indices_json
                 ) VALUES (?1, ?2, 'active', 1, 0, 0, ?3, '[]', NULL, 0, ?4, 0, 0, ?5, ?5, ?6, ?7, '[]')
                 RETURNING id;",
                db_params![
                    account_id,
                    hero_slug,
                    deck_json,
                    seed,
                    now,
                    effective_run_kind,
                    daily_key
                ],
                |r| r.get(0),
            )?;
            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let summary = tx.query_row(&select_sql, db_params![run_id], row_to_run_summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok((StatusCode::CREATED, Json(summary))),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/draft` (authenticated): commits card bucket + optional relic + optional
/// Campfire action (`trim` remove 1 card OR `forge` upgrade 1 card to Shiny +1/+1).
pub async fn submit_tower_draft_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<SubmitTowerDraftRequest>,
) -> Result<Json<TowerRunSummary>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<TowerRunSummary, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let row: Option<(String, i64, String, String, Option<String>, String)> = tx
                .query_row(
                    "SELECT status, floor, deck_json, relics_json, pending_draft_json, shiny_indices_json
                     FROM tower_runs
                     WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .optional()?;
            let Some((status, floor, deck_json, relics_json, pending_json, shiny_json)) = row
            else {
                return Ok(Err(TowerError::RunNotFound));
            };
            if status != "awaiting_draft" && status != "awaiting_endless_choice" {
                return Ok(Err(TowerError::InvalidRunState(
                    "This run does not have a pending draft.".to_string(),
                )));
            }
            let Some(draft) = pending_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<PendingTowerDraft>(s).ok())
            else {
                return Ok(Err(TowerError::InvalidRunState(
                    "Missing draft choices.".to_string(),
                )));
            };

            let Some(bucket) = draft.card_buckets.get(payload.bucket_index) else {
                return Ok(Err(TowerError::InvalidDraftChoice));
            };

            let mut deck: Vec<String> = serde_json::from_str(&deck_json).unwrap_or_default();
            let mut shiny_indices: Vec<usize> =
                serde_json::from_str(&shiny_json).unwrap_or_default();

            // Apply optional Campfire Strategic Node BEFORE appending the new bucket!
            if let Some(action) = payload.camp_action.as_deref() {
                match action.trim().to_ascii_lowercase().as_str() {
                    "trim" => {
                        if let Some(idx) = payload.camp_card_index {
                            if deck.len() > 8 && idx < deck.len() {
                                deck.remove(idx);
                                shiny_indices.retain(|&s| s != idx);
                                for s in &mut shiny_indices {
                                    if *s > idx {
                                        *s -= 1;
                                    }
                                }
                            }
                        }
                    }
                    "forge" => {
                        if let Some(idx) = payload.camp_card_index {
                            if idx < deck.len() && !shiny_indices.contains(&idx) {
                                shiny_indices.push(idx);
                                shiny_indices.sort_unstable();
                            }
                        }
                    }
                    _ => {}
                }
            }

            deck.extend(bucket.cards.iter().cloned());

            let mut relics: Vec<String> = serde_json::from_str(&relics_json).unwrap_or_default();
            if !draft.relic_choices.is_empty() {
                let Some(relic_idx) = payload.relic_index else {
                    return Ok(Err(TowerError::InvalidDraftChoice));
                };
                let Some(relic) = draft.relic_choices.get(relic_idx) else {
                    return Ok(Err(TowerError::InvalidDraftChoice));
                };
                relics.push(relic.id.clone());
            }

            let new_deck_json = serde_json::to_string(&deck).unwrap_or_else(|_| "[]".to_string());
            let new_relics_json =
                serde_json::to_string(&relics).unwrap_or_else(|_| "[]".to_string());
            let new_shiny_json =
                serde_json::to_string(&shiny_indices).unwrap_or_else(|_| "[]".to_string());
            let next_endless = if status == "awaiting_endless_choice" { 1 } else { 0 };

            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = 'active', floor = ?1,
                     endless_mode = CASE WHEN endless_mode > ?2 THEN endless_mode ELSE ?2 END,
                     deck_json = ?3, relics_json = ?4, shiny_indices_json = ?5,
                     pending_draft_json = NULL, updated_at = ?6
                 WHERE id = ?7 AND account_id = ?8
                   AND status IN ('awaiting_draft', 'awaiting_endless_choice')
                   AND floor = ?9;",
                db_params![
                    floor + 1,
                    next_endless,
                    new_deck_json,
                    new_relics_json,
                    new_shiny_json,
                    now,
                    payload.run_id,
                    account_id,
                    floor
                ],
            )?;
            if updated != 1 {
                return Ok(Err(TowerError::InvalidRunState(
                    "This draft has already been submitted.".to_string(),
                )));
            }

            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let summary = tx.query_row(&select_sql, db_params![payload.run_id], row_to_run_summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok(Json(summary)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/continue-endless` (authenticated): switches a Floor-7-cleared run into
/// Endless Mode so the player can draft and climb Floors 8, 9, 10... infinitely.
pub async fn continue_tower_endless_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<TowerRunActionRequest>,
) -> Result<Json<TowerRunSummary>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<TowerRunSummary, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let status: Option<String> = tx
                .query_row(
                    "SELECT status FROM tower_runs WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(status) = status else {
                return Ok(Err(TowerError::RunNotFound));
            };
            if status != "awaiting_endless_choice" {
                return Ok(Err(TowerError::InvalidRunState(
                    "Clear Floor 7 first to enter Endless Mode.".to_string(),
                )));
            }
            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = 'awaiting_draft', endless_mode = 1, updated_at = ?1
                 WHERE id = ?2 AND account_id = ?3 AND status = 'awaiting_endless_choice';",
                db_params![now, payload.run_id, account_id],
            )?;
            if updated != 1 {
                return Ok(Err(TowerError::InvalidRunState(
                    "Run is no longer awaiting endless mode choice.".to_string(),
                )));
            }
            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let summary = tx.query_row(&select_sql, db_params![payload.run_id], row_to_run_summary)?;
            tx.commit()?;
            Ok(Ok(summary))
        })
        .await;

    match res {
        Ok(Ok(summary)) => Ok(Json(summary)),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}

/// `POST /api/tower/abandon` (authenticated): claims victory (after Floor 7) or abandons
/// an active run and settles Gold + Dust for all floors cleared so far.
pub async fn abandon_tower_run_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<TowerRunActionRequest>,
) -> Result<Json<FinishTowerRunResponse>, TowerError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<FinishTowerRunResponse, TowerError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let row: Option<(String, i64)> = tx
                .query_row(
                    "SELECT status, highest_floor_cleared
                     FROM tower_runs WHERE id = ?1 AND account_id = ?2;",
                    db_params![payload.run_id, account_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((status, highest_cleared)) = row else {
                return Ok(Err(TowerError::RunNotFound));
            };
            if status == "completed" || status == "abandoned" {
                return Ok(Err(TowerError::InvalidRunState(
                    "This Battle Tower run is already finished.".to_string(),
                )));
            }

            let final_status = if highest_cleared >= TOWER_STANDARD_FLOORS {
                "completed"
            } else {
                "abandoned"
            };
            let (bonus_gold, bonus_dust) = tower_run_payout(highest_cleared);

            let updated = tx.execute(
                "UPDATE tower_runs
                 SET status = ?1, pending_draft_json = NULL,
                     reward_gold = ?2, reward_dust = ?3, updated_at = ?4, finished_at = ?4
                 WHERE id = ?5 AND account_id = ?6
                   AND status IN ('active', 'awaiting_draft', 'awaiting_endless_choice');",
                db_params![
                    final_status,
                    bonus_gold,
                    bonus_dust,
                    now,
                    payload.run_id,
                    account_id
                ],
            )?;
            if updated != 1 {
                return Ok(Err(TowerError::InvalidRunState(
                    "This Battle Tower run is already finished.".to_string(),
                )));
            }
            tx.execute(
                "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                db_params![bonus_gold, bonus_dust, account_id],
            )?;
            let (gold_balance, dust_balance): (i64, i64) = tx.query_row(
                "SELECT gold, dust FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let select_sql = format!("SELECT {SELECT_RUN_COLS} FROM tower_runs WHERE id = ?1;");
            let run = tx.query_row(&select_sql, db_params![payload.run_id], row_to_run_summary)?;
            tx.commit()?;
            Ok(Ok(FinishTowerRunResponse {
                run,
                bonus_gold,
                bonus_dust,
                gold_balance,
                dust_balance,
            }))
        })
        .await;

    match res {
        Ok(Ok(resp)) => {
            state.lobby.abandon_active_match(account_id);
            Ok(Json(resp))
        }
        Ok(Err(err)) => Err(err),
        Err(_) => Err(TowerError::Internal),
    }
}
