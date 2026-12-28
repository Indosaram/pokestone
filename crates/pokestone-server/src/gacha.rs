//! 100% gameplay-currency gacha pack opening engine for `pokestone-server`.
//!
//! Guarantees:
//! - Starter Welcome Packs (8 free per new account) draw from `selected_starter_class + Neutral`
//!   with smart duplicate protection until `>= 30` legal deck cards exist (100% viability).
//! - Standard Packs cost 100 in-game coins inside a `BEGIN IMMEDIATE` SQLite transaction
//!   (`UPDATE accounts SET gold = gold - 100 WHERE id = ? AND gold >= 100`).
//! - Idempotency: duplicate `(account_id, idempotency_key)` replays the exact stored pack result
//!   with zero second debit.
//! - Hearthstone rarity rules: 5 cards per pack, >= 1 Rare+, 40-pack Legendary pity timer persisted
//!   per account, independent per-card Golden/Shiny probability.
//! - Every rolled rarity gives a card still below its deck cap while one exists.
//! - Excess copies beyond deck cap per finish (non-Legendary > 2, Legendary > 1) auto-refund coins
//!   (Common 5, Rare 15, Epic 40, Legendary 100; Golden 2x) atomically.
//! - Zero IAP, zero monetization, zero direct card-buy endpoints.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{
    CardDatabase, CardEntry, CardFinish, CardKind, DeckEntry, HeroClass, OwnedCollection, Rarity,
    DECK_SIZE,
};
use rand::{rngs::OsRng, Rng};
use crate::db::{DbError, DbQuery, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::db::Db;
use crate::tower::{credit_card_candy, pack_pull_candy_reward, CandyAward};
use crate::AppState;

/// Cost in gameplay-earned coins for one standard gacha pack.
pub const PACK_COST_GOLD: i64 = 100;
/// Cost in gameplay-earned coins for one class-focused gacha pack.
pub const CLASS_PACK_COST_GOLD: i64 = 120;
/// Base Pocket Dust granted by every opened pack (in addition to duplicate bonus dust).
pub const BASE_PACK_DUST: i64 = 15;
/// Number of cards yielded per pack.
pub const CARDS_PER_PACK: usize = 5;
/// Guaranteed Legendary on the 40th pack without a Legendary.
pub const LEGENDARY_PITY_THRESHOLD: i64 = 40;
/// Number of free starter welcome packs granted to new accounts.
pub const WELCOME_PACKS_INITIAL: i64 = 8;
/// Maximum number of packs allowed in a single atomic bulk-opening request.
pub const MAX_BULK_OPEN_PACKS: usize = 40;

/// Type of gacha pack to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackType {
    Welcome,
    #[default]
    Standard,
    Class,
}

impl PackType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Standard => "standard",
            Self::Class => "class",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw {
            "welcome" => Self::Welcome,
            "class" => Self::Class,
            _ => Self::Standard,
        }
    }
}

/// Request payload for `POST /api/gacha/open`.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenPackRequest {
    #[serde(default)]
    pub pack_type: PackType,
    pub idempotency_key: String,
    #[serde(default)]
    pub hero_class: Option<String>,
}

/// Request payload for `POST /api/gacha/open-welcome`.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenWelcomePackRequest {
    pub idempotency_key: String,
}

/// Request payload for `POST /api/gacha/open-bulk`.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenBulkPacksRequest {
    #[serde(default)]
    pub pack_type: PackType,
    pub count: usize,
    pub idempotency_key: String,
    #[serde(default)]
    pub hero_class: Option<String>,
}

/// Single card yielded by opening a gacha pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PulledCard {
    pub card_id: String,
    pub name: String,
    pub rarity: Rarity,
    pub finish: CardFinish,
    pub class: Option<HeroClass>,
    pub is_duplicate_refund: bool,
    pub refunded_gold: i64,
}

/// Response payload for `POST /api/gacha/open` and `POST /api/gacha/open-welcome`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenPackResponse {
    pub pack_type: PackType,
    pub idempotency_key: String,
    pub idempotent_replay: bool,
    pub cards: Vec<PulledCard>,
    pub gold_spent: i64,
    pub gold_refunded: i64,
    pub gold_balance: i64,
    #[serde(default)]
    pub dust_earned: i64,
    #[serde(default)]
    pub dust_balance: i64,
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_class: Option<String>,
    #[serde(default)]
    pub free_class_pack_used: bool,
    #[serde(default)]
    pub candy_earned: Vec<CandyAward>,
}

/// Response payload for `POST /api/gacha/open-bulk`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenBulkPacksResponse {
    pub pack_type: PackType,
    pub packs_opened: usize,
    pub idempotency_key: String,
    pub idempotent_replay: bool,
    pub cards: Vec<PulledCard>,
    pub gold_spent: i64,
    pub gold_refunded: i64,
    pub gold_balance: i64,
    #[serde(default)]
    pub dust_earned: i64,
    #[serde(default)]
    pub dust_balance: i64,
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_class: Option<String>,
    #[serde(default)]
    pub free_class_packs_used: i64,
    #[serde(default)]
    pub class_pack_tickets: HashMap<String, i64>,
    #[serde(default)]
    pub candy_earned: Vec<CandyAward>,
}

/// Request payload for `POST /api/collection/craft` (gameplay-earned Pocket Dust crafting).
#[derive(Debug, Clone, Deserialize)]
pub struct CraftCardRequest {
    pub card_id: String,
    #[serde(default)]
    pub finish: String,
}

/// Response payload for `POST /api/collection/craft`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftCardResponse {
    pub card_id: String,
    pub finish: String,
    pub dust_spent: i64,
    pub dust_balance: i64,
    pub normal_count: usize,
    pub golden_count: usize,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

/// HTTP/domain error type for gacha and crafting operations.
pub enum GachaError {
    Auth(AuthError),
    InvalidIdempotencyKey,
    InvalidPackCount,
    InsufficientGold,
    InsufficientDust,
    NoWelcomePacksRemaining,
    InsufficientWelcomePacks,
    AccountNotFound,
    InvalidStarterClass,
    InvalidHeroClass,
    CardNotCraftable,
    CopyCapReached,
    Internal,
}

impl std::fmt::Debug for GachaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auth(_) => f.write_str("GachaError::Auth"),
            Self::InvalidIdempotencyKey => f.write_str("GachaError::InvalidIdempotencyKey"),
            Self::InvalidPackCount => f.write_str("GachaError::InvalidPackCount"),
            Self::InsufficientGold => f.write_str("GachaError::InsufficientGold"),
            Self::InsufficientDust => f.write_str("GachaError::InsufficientDust"),
            Self::NoWelcomePacksRemaining => f.write_str("GachaError::NoWelcomePacksRemaining"),
            Self::InsufficientWelcomePacks => f.write_str("GachaError::InsufficientWelcomePacks"),
            Self::AccountNotFound => f.write_str("GachaError::AccountNotFound"),
            Self::InvalidStarterClass => f.write_str("GachaError::InvalidStarterClass"),
            Self::InvalidHeroClass => f.write_str("GachaError::InvalidHeroClass"),
            Self::CardNotCraftable => f.write_str("GachaError::CardNotCraftable"),
            Self::CopyCapReached => f.write_str("GachaError::CopyCapReached"),
            Self::Internal => f.write_str("GachaError::Internal"),
        }
    }
}

impl From<AuthError> for GachaError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl IntoResponse for GachaError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::InvalidIdempotencyKey => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_idempotency_key",
                    message: "idempotency_key must be a non-empty string (1..=128 chars)."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::InvalidPackCount => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_pack_count",
                    message: format!("Pack count must be between 1 and {MAX_BULK_OPEN_PACKS}."),
                }),
            )
                .into_response(),
            Self::InsufficientGold => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "insufficient_gold",
                    message: format!("At least {PACK_COST_GOLD} coins are required to open a pack."),
                }),
            )
                .into_response(),
            Self::InsufficientDust => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "insufficient_dust",
                    message: "Not enough Pocket Dust to craft this card.".to_string(),
                }),
            )
                .into_response(),
            Self::NoWelcomePacksRemaining => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "no_welcome_packs_remaining",
                    message: "No starter welcome packs remaining for this account.".to_string(),
                }),
            )
                .into_response(),
            Self::InsufficientWelcomePacks => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "insufficient_welcome_packs",
                    message: "Not enough starter welcome packs remaining for this account."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::AccountNotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "account_not_found",
                    message: "Account not found.".to_string(),
                }),
            )
                .into_response(),
            Self::InvalidHeroClass => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "invalid_hero_class",
                    message: "Hero class must be one of the 9 playable Pokemon classes."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::CardNotCraftable => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "card_not_craftable",
                    message: "Only collectible cards can be crafted.".to_string(),
                }),
            )
                .into_response(),
            Self::CopyCapReached => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "copy_cap_reached",
                    message: "You already own the maximum playable copies of this card finish."
                        .to_string(),
                }),
            )
                .into_response(),
            Self::InvalidStarterClass | Self::Internal => (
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

/// Converts a canonical starter class slug (`"esper"`, `"steel_rock"`, etc.) to [`HeroClass`].
pub fn starter_class_to_hero_class(slug: &str) -> Option<HeroClass> {
    match slug.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "esper" => Some(HeroClass::Esper),
        "steel_rock" => Some(HeroClass::SteelRock),
        "fire" => Some(HeroClass::Fire),
        "electric" => Some(HeroClass::Electric),
        "fairy" => Some(HeroClass::Fairy),
        "dark_poison" => Some(HeroClass::DarkPoison),
        "water" => Some(HeroClass::Water),
        "ghost" => Some(HeroClass::Ghost),
        "grass" => Some(HeroClass::Grass),
        _ => None,
    }
}

/// Converts a [`HeroClass`] to its canonical starter class slug.
pub const fn hero_class_to_starter_slug(class: HeroClass) -> &'static str {
    match class {
        HeroClass::Esper => "esper",
        HeroClass::SteelRock => "steel_rock",
        HeroClass::Fire => "fire",
        HeroClass::Electric => "electric",
        HeroClass::Fairy => "fairy",
        HeroClass::DarkPoison => "dark_poison",
        HeroClass::Water => "water",
        HeroClass::Ghost => "ghost",
        HeroClass::Grass => "grass",
    }
}

/// Returns the automatic coin refund for an excess duplicate copy beyond the per-finish deck cap:
/// Common 5, Rare 15, Epic 40, Legendary 100; Golden 2x.
pub const fn duplicate_refund_gold(rarity: Rarity, finish: CardFinish) -> i64 {
    let base = match rarity {
        Rarity::Common => 5,
        Rarity::Rare => 15,
        Rarity::Epic => 40,
        Rarity::Legendary => 100,
    };
    match finish {
        CardFinish::Normal => base,
        CardFinish::Golden => base * 2,
    }
}

/// Returns bonus Pocket Dust granted alongside coin refunds when pulling an excess duplicate copy.
pub const fn duplicate_bonus_dust(rarity: Rarity, finish: CardFinish) -> i64 {
    let base = match rarity {
        Rarity::Common => 10,
        Rarity::Rare => 25,
        Rarity::Epic => 80,
        Rarity::Legendary => 250,
    };
    match finish {
        CardFinish::Normal => base,
        CardFinish::Golden => base * 2,
    }
}

/// Returns the Pocket Dust crafting cost for a collectible card finish.
pub const fn craft_cost_dust(rarity: Rarity, finish: CardFinish) -> i64 {
    match (rarity, finish) {
        (Rarity::Common, CardFinish::Normal) => 40,
        (Rarity::Rare, CardFinish::Normal) => 100,
        (Rarity::Epic, CardFinish::Normal) => 300,
        (Rarity::Legendary, CardFinish::Normal) => 800,
        (Rarity::Common, CardFinish::Golden) => 160,
        (Rarity::Rare, CardFinish::Golden) => 400,
        (Rarity::Epic, CardFinish::Golden) => 1200,
        (Rarity::Legendary, CardFinish::Golden) => 2400,
    }
}

/// Grants `count` free class-pack tickets to `account_id` inside an active transaction.
pub fn grant_class_pack_ticket<C: DbQuery>(
    conn: &C,
    account_id: i64,
    hero_class_slug: &str,
    count: i64,
    now: i64,
) -> Result<(), DbError> {
    if count <= 0 {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO account_class_packs (account_id, hero_class, count, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(account_id, hero_class) DO UPDATE SET
            count = account_class_packs.count + excluded.count,
            updated_at = excluded.updated_at;",
        db_params![account_id, hero_class_slug, count, now],
    )?;
    Ok(())
}

/// Lists all positive free class-pack ticket balances for `account_id`.
pub fn list_class_pack_tickets<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<HashMap<String, i64>, DbError> {
    let rows = conn.query_map(
        "SELECT hero_class, count
         FROM account_class_packs
         WHERE account_id = ?1 AND count > 0;",
        db_params![account_id],
        |row| Ok((row.get::<String>(0)?, row.get::<i64>(1)?)),
    )?;
    let mut map = HashMap::new();
    for (slug, count) in rows {
        map.insert(slug, count);
    }
    Ok(map)
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn validate_idempotency_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 || trimmed.chars().any(|c| c.is_control()) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Rolls a single card rarity using Hearthstone-style distribution:
/// Common 71.6%, Rare 22.8%, Epic 4.5%, Legendary 1.1%.
fn roll_rarity<R: Rng>(rng: &mut R) -> Rarity {
    let roll: u32 = rng.gen_range(0..1000);
    if roll < 11 {
        Rarity::Legendary
    } else if roll < 56 {
        Rarity::Epic
    } else if roll < 284 {
        Rarity::Rare
    } else {
        Rarity::Common
    }
}

/// Rolls independent per-card Golden/Shiny finish probability.
fn roll_finish<R: Rng>(rng: &mut R, rarity: Rarity) -> CardFinish {
    let roll: u32 = rng.gen_range(0..1000);
    let golden_threshold = match rarity {
        Rarity::Common => 20,    // 2.0%
        Rarity::Rare => 50,      // 5.0%
        Rarity::Epic => 50,      // 5.0%
        Rarity::Legendary => 50, // 5.0%
    };
    if roll < golden_threshold {
        CardFinish::Golden
    } else {
        CardFinish::Normal
    }
}

fn count_legal_deck_slots(
    starter_pool: &[&CardEntry],
    owned: &HashMap<String, (usize, usize)>,
) -> usize {
    starter_pool
        .iter()
        .map(|entry| {
            let (n, g) = owned.get(&entry.def.id).copied().unwrap_or((0, 0));
            (n + g).min(entry.def.rarity.max_copies_in_deck())
        })
        .sum()
}

/// Loads an account's owned Normal and Golden counts into [`OwnedCollection`].
pub fn load_owned_collection<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<OwnedCollection, DbError> {
    let rows = conn.query_map(
        "SELECT card_id, normal_count, golden_count
         FROM collection
         WHERE account_id = ?1;",
        db_params![account_id],
        |row| {
            Ok((
                row.get::<String>(0)?,
                row.get::<i64>(1)?,
                row.get::<i64>(2)?,
            ))
        },
    )?;
    let mut collection = OwnedCollection::new();
    for (card_id, normal_count, golden_count) in rows {
        if normal_count > 0 {
            collection.set(card_id.clone(), CardFinish::Normal, normal_count as usize);
        }
        if golden_count > 0 {
            collection.set(card_id, CardFinish::Golden, golden_count as usize);
        }
    }
    Ok(collection)
}

/// Greedily builds a legal 30-card deck for `hero_class` from `owned`, preferring Golden copies
/// while respecting combined Normal + Golden copy caps. Returns `None` if fewer than 30 legal
/// deck slots are owned.
pub fn build_legal_starter_deck(
    hero_class: HeroClass,
    owned: &OwnedCollection,
) -> Option<Vec<DeckEntry>> {
    let db = CardDatabase::standard_core();
    let mut deck = Vec::with_capacity(DECK_SIZE);

    // Prefer class cards first, then neutral cards.
    let eligible_cards = db
        .class_cards(hero_class)
        .into_iter()
        .chain(db.neutral_cards());

    for card in eligible_cards {
        if deck.len() >= DECK_SIZE {
            break;
        }
        let max_copies = card.def.rarity.max_copies_in_deck();
        let golden_owned = owned.count(&card.def.id, CardFinish::Golden);
        let normal_owned = owned.count(&card.def.id, CardFinish::Normal);

        let mut remaining_for_card = max_copies.min(DECK_SIZE - deck.len());
        let golden_take = golden_owned.min(remaining_for_card);
        for _ in 0..golden_take {
            deck.push(DeckEntry::golden(card.def.id.clone()));
        }
        remaining_for_card -= golden_take;

        let normal_take = normal_owned.min(remaining_for_card);
        for _ in 0..normal_take {
            deck.push(DeckEntry::normal(card.def.id.clone()));
        }
    }

    if deck.len() == DECK_SIZE {
        Some(deck)
    } else {
        None
    }
}

fn roll_pack_cards<R: Rng>(
    rng: &mut R,
    pack_type: PackType,
    focus_class: HeroClass,
    pity_counter: i64,
    owned: &mut HashMap<String, (usize, usize)>,
) -> (Vec<PulledCard>, i64, i64, i64) {
    let card_db = CardDatabase::standard_core();

    let class_pool: Vec<&CardEntry> = card_db
        .collectible_cards()
        .filter(|c| c.def.class == Some(focus_class) || c.def.class.is_none())
        .collect();

    let pool: Vec<&CardEntry> = match pack_type {
        PackType::Welcome | PackType::Class => class_pool.clone(),
        PackType::Standard => card_db.collectible_cards().collect(),
    };

    // 1. Roll base rarities for 5 cards.
    let mut rarities = [Rarity::Common; CARDS_PER_PACK];
    for slot in &mut rarities {
        *slot = roll_rarity(rng);
    }

    // 2. Guarantee at least 1 Rare+.
    if rarities.iter().all(|&r| r == Rarity::Common) {
        let upgrade_idx = rng.gen_range(0..CARDS_PER_PACK);
        rarities[upgrade_idx] = Rarity::Rare;
    }

    // 3. Enforce 40-pack Legendary pity timer.
    if pity_counter + 1 >= LEGENDARY_PITY_THRESHOLD
        && !rarities.contains(&Rarity::Legendary)
    {
        let target_idx = rarities
            .iter()
            .position(|&r| r == Rarity::Common)
            .unwrap_or(0);
        rarities[target_idx] = Rarity::Legendary;
    }

    let mut legal_deck_slots = if pack_type == PackType::Welcome {
        count_legal_deck_slots(&class_pool, owned)
    } else {
        DECK_SIZE
    };

    let mut pulled_cards = Vec::with_capacity(CARDS_PER_PACK);
    let mut total_refund = 0_i64;
    let mut total_dust = BASE_PACK_DUST;
    let mut pulled_legendary = false;

    for (slot_idx, desired_rarity) in rarities.into_iter().enumerate() {
        let needs_starter_protection =
            pack_type == PackType::Welcome && legal_deck_slots < DECK_SIZE;

        // Check whether this slot is the only Rare+ remaining so we preserve the Rare+ guarantee.
        let already_has_rare_plus = pulled_cards
            .iter()
            .any(|c: &PulledCard| c.rarity != Rarity::Common);
        let future_has_rare_plus = rarities[(slot_idx + 1)..]
            .iter()
            .any(|&r| r != Rarity::Common);
        let must_be_rare_plus = !already_has_rare_plus && !future_has_rare_plus;

        let chosen: &CardEntry = if needs_starter_protection {
            // Candidates that strictly increase legal deck slots (combined Normal+Golden < cap).
            let exact_eligible: Vec<&CardEntry> = pool
                .iter()
                .copied()
                .filter(|c| {
                    c.def.rarity == desired_rarity && {
                        let (n, g) = owned.get(&c.def.id).copied().unwrap_or((0, 0));
                        n + g < c.def.rarity.max_copies_in_deck()
                    }
                })
                .collect();

            if !exact_eligible.is_empty() {
                exact_eligible[rng.gen_range(0..exact_eligible.len())]
            } else {
                // Fallback: any Rare+ eligible if required, else any eligible in starter_class + Neutral.
                let fallback_eligible: Vec<&CardEntry> = pool
                    .iter()
                    .copied()
                    .filter(|c| {
                        (!must_be_rare_plus || c.def.rarity != Rarity::Common) && {
                            let (n, g) = owned.get(&c.def.id).copied().unwrap_or((0, 0));
                            n + g < c.def.rarity.max_copies_in_deck()
                        }
                    })
                    .collect();

                if !fallback_eligible.is_empty() {
                    fallback_eligible[rng.gen_range(0..fallback_eligible.len())]
                } else {
                    let any_eligible: Vec<&CardEntry> = pool
                        .iter()
                        .copied()
                        .filter(|c| {
                            let (n, g) = owned.get(&c.def.id).copied().unwrap_or((0, 0));
                            n + g < c.def.rarity.max_copies_in_deck()
                        })
                        .collect();
                    if !any_eligible.is_empty() {
                        any_eligible[rng.gen_range(0..any_eligible.len())]
                    } else {
                        pool[rng.gen_range(0..pool.len())]
                    }
                }
            }
        } else {
            let by_rarity: Vec<&CardEntry> = pool
                .iter()
                .copied()
                .filter(|c| c.def.rarity == desired_rarity)
                .collect();
            // Cards the account cannot yet put in a deck at full copies come before duplicates.
            let still_missing: Vec<&CardEntry> = by_rarity
                .iter()
                .copied()
                .filter(|c| {
                    let (n, g) = owned.get(&c.def.id).copied().unwrap_or((0, 0));
                    n + g < c.def.rarity.max_copies_in_deck()
                })
                .collect();
            if !still_missing.is_empty() {
                still_missing[rng.gen_range(0..still_missing.len())]
            } else if !by_rarity.is_empty() {
                by_rarity[rng.gen_range(0..by_rarity.len())]
            } else {
                pool[rng.gen_range(0..pool.len())]
            }
        };

        let actual_rarity = chosen.def.rarity;
        if actual_rarity == Rarity::Legendary {
            pulled_legendary = true;
        }
        let finish = roll_finish(rng, actual_rarity);
        let cap = actual_rarity.max_copies_in_deck();

        let entry = owned.entry(chosen.def.id.clone()).or_insert((0, 0));
        let prev_total = entry.0 + entry.1;
        let finish_count = match finish {
            CardFinish::Normal => &mut entry.0,
            CardFinish::Golden => &mut entry.1,
        };

        let (is_duplicate_refund, refunded_gold) = if *finish_count < cap {
            *finish_count += 1;
            if pack_type == PackType::Welcome && prev_total < cap {
                legal_deck_slots += 1;
            }
            (false, 0)
        } else {
            let refund = duplicate_refund_gold(actual_rarity, finish);
            total_refund += refund;
            total_dust += duplicate_bonus_dust(actual_rarity, finish);
            (true, refund)
        };

        pulled_cards.push(PulledCard {
            card_id: chosen.def.id.clone(),
            name: chosen.def.name.clone(),
            rarity: actual_rarity,
            finish,
            class: chosen.def.class,
            is_duplicate_refund,
            refunded_gold,
        });
    }

    let new_pity_counter = if pulled_legendary {
        0
    } else {
        pity_counter + 1
    };

    (pulled_cards, total_refund, total_dust, new_pity_counter)
}

/// Atomically opens a gacha pack (`Welcome` or `Standard`) for `account_id` inside a
/// `BEGIN IMMEDIATE` SQLite transaction with full idempotency and duplicate auto-refunds.
pub async fn open_pack_for_account(
    db: &Db,
    account_id: i64,
    pack_type: PackType,
    idempotency_key: String,
) -> Result<OpenPackResponse, GachaError> {
    open_pack_for_account_with_class(db, account_id, pack_type, None, idempotency_key).await
}

fn compute_pack_candy(cards: &[PulledCard]) -> Vec<CandyAward> {
    let db = CardDatabase::standard_core();
    let mut totals: HashMap<String, (String, i64)> = HashMap::new();
    for card in cards {
        let Some(entry) = db.get(&card.card_id) else {
            continue;
        };
        if !entry.def.collectible || entry.def.kind != CardKind::Minion {
            continue;
        }
        let delta = pack_pull_candy_reward(card.finish, card.is_duplicate_refund);
        totals
            .entry(card.card_id.clone())
            .and_modify(|(_, amt)| *amt += delta)
            .or_insert_with(|| (entry.def.name.clone(), delta));
    }
    let mut out: Vec<CandyAward> = totals
        .into_iter()
        .map(|(card_id, (name, amount))| CandyAward {
            card_id,
            name,
            amount,
        })
        .collect();
    out.sort_by(|a, b| b.amount.cmp(&a.amount).then_with(|| a.card_id.cmp(&b.card_id)));
    out
}

/// Atomically opens a gacha pack (`Welcome`, `Standard`, or `Class`) for `account_id` inside a
/// `BEGIN IMMEDIATE` SQLite transaction with full idempotency, free class-pack ticket priority,
/// Pocket Dust credit, and duplicate auto-refunds.
pub async fn open_pack_for_account_with_class(
    db: &Db,
    account_id: i64,
    pack_type: PackType,
    hero_class_raw: Option<String>,
    idempotency_key: String,
) -> Result<OpenPackResponse, GachaError> {
    let key = validate_idempotency_key(&idempotency_key).ok_or(GachaError::InvalidIdempotencyKey)?;
    let requested_class = match pack_type {
        PackType::Class => {
            let slug = hero_class_raw
                .as_deref()
                .ok_or(GachaError::InvalidHeroClass)?;
            let hc = starter_class_to_hero_class(slug).ok_or(GachaError::InvalidHeroClass)?;
            Some(hc)
        }
        _ => None,
    };
    let now = unix_now_secs();

    let result: Result<Result<OpenPackResponse, GachaError>, _> = db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;

            // 1. Check idempotency cache first (replays stored pack result with zero second debit).
            let cached: Option<(String, i64, i64, String)> = tx
                .query_row(
                    "SELECT pack_type, gold_spent, gold_refunded, cards_json
                     FROM pack_openings
                     WHERE account_id = ?1 AND idempotency_key = ?2;",
                    db_params![account_id, key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;

            if let Some((stored_pack_type, gold_spent, gold_refunded, cards_json)) = cached {
                let cards: Vec<PulledCard> = match serde_json::from_str(&cards_json) {
                    Ok(c) => c,
                    Err(_) => return Ok(Err(GachaError::Internal)),
                };
                let balances: Option<(i64, i64, i64, i64)> = tx
                    .query_row(
                        "SELECT gold, dust, welcome_packs_remaining, pity_counter
                         FROM accounts
                         WHERE id = ?1;",
                        db_params![account_id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                    )
                    .optional()?;
                let Some((gold_balance, dust_balance, welcome_packs_remaining, pity_counter)) =
                    balances
                else {
                    return Ok(Err(GachaError::AccountNotFound));
                };
                let replay_dust = BASE_PACK_DUST
                    + cards
                        .iter()
                        .filter(|c| c.is_duplicate_refund)
                        .map(|c| duplicate_bonus_dust(c.rarity, c.finish))
                        .sum::<i64>();
                let parsed_type = PackType::from_db_str(&stored_pack_type);
                let target_class = requested_class.map(|hc| hero_class_to_starter_slug(hc).to_string());
                let free_class_pack_used = parsed_type == PackType::Class && gold_spent == 0;
                let candy_earned = compute_pack_candy(&cards);
                tx.commit()?;
                return Ok(Ok(OpenPackResponse {
                    pack_type: parsed_type,
                    idempotency_key: key,
                    idempotent_replay: true,
                    cards,
                    gold_spent,
                    gold_refunded,
                    gold_balance,
                    dust_earned: replay_dust,
                    dust_balance,
                    welcome_packs_remaining,
                    pity_counter,
                    target_class,
                    free_class_pack_used,
                    candy_earned,
                }));
            }

            // 2. Atomic debit inside authoritative transaction.
            let mut free_class_pack_used = false;
            let gold_spent = match pack_type {
                PackType::Standard => {
                    let updated = tx.execute(
                        "UPDATE accounts
                         SET gold = gold - ?1
                         WHERE id = ?2 AND gold >= ?1;",
                        db_params![PACK_COST_GOLD, account_id],
                    )?;
                    if updated == 0 {
                        let exists: bool = tx
                            .query_row(
                                "SELECT 1 FROM accounts WHERE id = ?1;",
                                db_params![account_id],
                                |_| Ok(true),
                            )
                            .optional()?
                            .unwrap_or(false);
                        if !exists {
                            return Ok(Err(GachaError::AccountNotFound));
                        }
                        return Ok(Err(GachaError::InsufficientGold));
                    }
                    PACK_COST_GOLD
                }
                PackType::Welcome => {
                    let updated = tx.execute(
                        "UPDATE accounts
                         SET welcome_packs_remaining = welcome_packs_remaining - 1
                         WHERE id = ?1 AND welcome_packs_remaining >= 1;",
                        db_params![account_id],
                    )?;
                    if updated == 0 {
                        let exists: bool = tx
                            .query_row(
                                "SELECT 1 FROM accounts WHERE id = ?1;",
                                db_params![account_id],
                                |_| Ok(true),
                            )
                            .optional()?
                            .unwrap_or(false);
                        if !exists {
                            return Ok(Err(GachaError::AccountNotFound));
                        }
                        return Ok(Err(GachaError::NoWelcomePacksRemaining));
                    }
                    0
                }
                PackType::Class => {
                    let slug = hero_class_to_starter_slug(requested_class.expect("validated class"));
                    let ticket_used = tx.execute(
                        "UPDATE account_class_packs
                         SET count = count - 1, updated_at = ?3
                         WHERE account_id = ?1 AND hero_class = ?2 AND count >= 1;",
                        db_params![account_id, slug, now],
                    )?;
                    if ticket_used > 0 {
                        free_class_pack_used = true;
                        0
                    } else {
                        let updated = tx.execute(
                            "UPDATE accounts
                             SET gold = gold - ?1
                             WHERE id = ?2 AND gold >= ?1;",
                            db_params![CLASS_PACK_COST_GOLD, account_id],
                        )?;
                        if updated == 0 {
                            let exists: bool = tx
                                .query_row(
                                    "SELECT 1 FROM accounts WHERE id = ?1;",
                                    db_params![account_id],
                                    |_| Ok(true),
                                )
                                .optional()?
                                .unwrap_or(false);
                            if !exists {
                                return Ok(Err(GachaError::AccountNotFound));
                            }
                            return Ok(Err(GachaError::InsufficientGold));
                        }
                        CLASS_PACK_COST_GOLD
                    }
                }
            };

            // 3. Load account starter class and pity counter.
            let (starter_slug, pity_counter): (String, i64) = tx.query_row(
                "SELECT starter_class, pity_counter FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let Some(starter_class) = starter_class_to_hero_class(&starter_slug) else {
                return Ok(Err(GachaError::InvalidStarterClass));
            };
            let focus_class = requested_class.unwrap_or(starter_class);

            // 4. Load current owned collection counts.
            let mut owned_map: HashMap<String, (usize, usize)> = HashMap::new();
            let coll_rows = tx.query_map(
                "SELECT card_id, normal_count, golden_count
                 FROM collection
                 WHERE account_id = ?1;",
                db_params![account_id],
                |row| {
                    Ok((
                        row.get::<String>(0)?,
                        row.get::<i64>(1)? as usize,
                        row.get::<i64>(2)? as usize,
                    ))
                },
            )?;
            for (card_id, n, g) in coll_rows {
                owned_map.insert(card_id, (n, g));
            }

            // 5. Roll 5 cards with HS rarity rules, pity timer, Pocket Dust, and duplicate protection/refunds.
            let mut rng = OsRng;
            let (pulled_cards, gold_refunded, dust_earned, new_pity_counter) =
                roll_pack_cards(&mut rng, pack_type, focus_class, pity_counter, &mut owned_map);

            // 6. Persist newly acquired non-refunded cards into collection.
            for card in &pulled_cards {
                if !card.is_duplicate_refund {
                    let (n_delta, g_delta) = match card.finish {
                        CardFinish::Normal => (1_i64, 0_i64),
                        CardFinish::Golden => (0_i64, 1_i64),
                    };
                    tx.execute(
                        "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(account_id, card_id) DO UPDATE SET
                             normal_count = collection.normal_count + excluded.normal_count,
                             golden_count = collection.golden_count + excluded.golden_count,
                             updated_at = excluded.updated_at;",
                        db_params![account_id, card.card_id, n_delta, g_delta, now],
                    )?;
                }
            }

            // 6b. Award Species Candy for every pulled collectible Minion (normal, duplicate, or shiny).
            let candy_earned = compute_pack_candy(&pulled_cards);
            for award in &candy_earned {
                credit_card_candy(&tx, account_id, &award.card_id, award.amount, now)?;
            }

            // 7. Credit any duplicate auto-refund + Pocket Dust and update pity_counter atomically.
            tx.execute(
                "UPDATE accounts
                 SET gold = gold + ?1, dust = dust + ?2, pity_counter = ?3
                 WHERE id = ?4;",
                db_params![gold_refunded, dust_earned, new_pity_counter, account_id],
            )?;

            // 8. Record pack opening for idempotency and audit trail.
            let cards_json = match serde_json::to_string(&pulled_cards) {
                Ok(s) => s,
                Err(_) => return Ok(Err(GachaError::Internal)),
            };
            tx.execute(
                "INSERT INTO pack_openings (
                    account_id, idempotency_key, pack_type, gold_spent, gold_refunded, cards_json, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7);",
                db_params![
                    account_id,
                    key,
                    pack_type.as_str(),
                    gold_spent,
                    gold_refunded,
                    cards_json,
                    now
                ],
            )?;

            let (gold_balance, dust_balance, welcome_packs_remaining, final_pity): (i64, i64, i64, i64) = tx.query_row(
                "SELECT gold, dust, welcome_packs_remaining, pity_counter
                 FROM accounts
                 WHERE id = ?1;",
                db_params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
            crate::quests::record_pack_opened_in_tx(&tx, account_id, 1, now)?;

            tx.commit()?;

            Ok(Ok(OpenPackResponse {
                pack_type,
                idempotency_key: key,
                idempotent_replay: false,
                cards: pulled_cards,
                gold_spent,
                gold_refunded,
                gold_balance,
                dust_earned,
                dust_balance,
                welcome_packs_remaining,
                pity_counter: final_pity,
                target_class: requested_class.map(|hc| hero_class_to_starter_slug(hc).to_string()),
                free_class_pack_used,
                candy_earned,
            }))
        })
        .await;

    match result {
        Ok(inner) => inner,
        Err(_) => Err(GachaError::Internal),
    }
}

/// Atomically opens `count` gacha packs (`1..=MAX_BULK_OPEN_PACKS`) of the same [`PackType`]
/// for `account_id` inside a single `BEGIN IMMEDIATE` transaction with full idempotency,
/// sequential duplicate protection and 40-pack Legendary pity progression, free class-pack ticket
/// priority, Pocket Dust credit, and automatic excess-duplicate gold refunds.
pub async fn open_bulk_packs_for_account(
    db: &Db,
    account_id: i64,
    pack_type: PackType,
    count: usize,
    hero_class_raw: Option<String>,
    idempotency_key: String,
) -> Result<OpenBulkPacksResponse, GachaError> {
    let key = validate_idempotency_key(&idempotency_key).ok_or(GachaError::InvalidIdempotencyKey)?;
    if count == 0 || count > MAX_BULK_OPEN_PACKS {
        return Err(GachaError::InvalidPackCount);
    }
    let requested_class = match pack_type {
        PackType::Class => {
            let slug = hero_class_raw
                .as_deref()
                .ok_or(GachaError::InvalidHeroClass)?;
            let hc = starter_class_to_hero_class(slug).ok_or(GachaError::InvalidHeroClass)?;
            Some(hc)
        }
        _ => None,
    };
    let count_i64 = count as i64;
    let now = unix_now_secs();

    let result: Result<Result<OpenBulkPacksResponse, GachaError>, _> = db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;

            // 1. Check idempotency cache first (replays stored bulk pack result with zero second debit).
            let cached: Option<(String, i64, i64, String)> = tx
                .query_row(
                    "SELECT pack_type, gold_spent, gold_refunded, cards_json
                     FROM pack_openings
                     WHERE account_id = ?1 AND idempotency_key = ?2;",
                    db_params![account_id, key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;

            if let Some((stored_pack_type, gold_spent, gold_refunded, cards_json)) = cached {
                let cards: Vec<PulledCard> = match serde_json::from_str(&cards_json) {
                    Ok(c) => c,
                    Err(_) => return Ok(Err(GachaError::Internal)),
                };
                let balances: Option<(i64, i64, i64, i64)> = tx
                    .query_row(
                        "SELECT gold, dust, welcome_packs_remaining, pity_counter
                         FROM accounts
                         WHERE id = ?1;",
                        db_params![account_id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                    )
                    .optional()?;
                let Some((gold_balance, dust_balance, welcome_packs_remaining, pity_counter)) =
                    balances
                else {
                    return Ok(Err(GachaError::AccountNotFound));
                };
                let class_pack_tickets = list_class_pack_tickets(&tx, account_id)?;
                let parsed_type = PackType::from_db_str(&stored_pack_type);
                let packs_opened = (cards.len() / CARDS_PER_PACK).max(1);
                let replay_dust = (packs_opened as i64) * BASE_PACK_DUST
                    + cards
                        .iter()
                        .filter(|c| c.is_duplicate_refund)
                        .map(|c| duplicate_bonus_dust(c.rarity, c.finish))
                        .sum::<i64>();
                let free_class_packs_used = if parsed_type == PackType::Class {
                    let paid_packs = gold_spent / CLASS_PACK_COST_GOLD;
                    (packs_opened as i64 - paid_packs).max(0)
                } else {
                    0
                };
                let target_class =
                    requested_class.map(|hc| hero_class_to_starter_slug(hc).to_string());
                let candy_earned = compute_pack_candy(&cards);
                tx.commit()?;
                return Ok(Ok(OpenBulkPacksResponse {
                    pack_type: parsed_type,
                    packs_opened,
                    idempotency_key: key,
                    idempotent_replay: true,
                    cards,
                    gold_spent,
                    gold_refunded,
                    gold_balance,
                    dust_earned: replay_dust,
                    dust_balance,
                    welcome_packs_remaining,
                    pity_counter,
                    target_class,
                    free_class_packs_used,
                    class_pack_tickets,
                    candy_earned,
                }));
            }

            // 2. Atomic upfront debit for all requested packs inside the transaction.
            let mut free_class_packs_used = 0_i64;
            let gold_spent = match pack_type {
                PackType::Standard => {
                    let total_cost = count_i64 * PACK_COST_GOLD;
                    let updated = tx.execute(
                        "UPDATE accounts
                         SET gold = gold - ?1
                         WHERE id = ?2 AND gold >= ?1;",
                        db_params![total_cost, account_id],
                    )?;
                    if updated == 0 {
                        let exists: bool = tx
                            .query_row(
                                "SELECT 1 FROM accounts WHERE id = ?1;",
                                db_params![account_id],
                                |_| Ok(true),
                            )
                            .optional()?
                            .unwrap_or(false);
                        if !exists {
                            return Ok(Err(GachaError::AccountNotFound));
                        }
                        return Ok(Err(GachaError::InsufficientGold));
                    }
                    total_cost
                }
                PackType::Welcome => {
                    let updated = tx.execute(
                        "UPDATE accounts
                         SET welcome_packs_remaining = welcome_packs_remaining - ?1
                         WHERE id = ?2 AND welcome_packs_remaining >= ?1;",
                        db_params![count_i64, account_id],
                    )?;
                    if updated == 0 {
                        let remaining: Option<i64> = tx
                            .query_row(
                                "SELECT welcome_packs_remaining FROM accounts WHERE id = ?1;",
                                db_params![account_id],
                                |row| row.get::<i64>(0),
                            )
                            .optional()?;
                        return match remaining {
                            None => Ok(Err(GachaError::AccountNotFound)),
                            Some(0) => Ok(Err(GachaError::NoWelcomePacksRemaining)),
                            Some(_) => Ok(Err(GachaError::InsufficientWelcomePacks)),
                        };
                    }
                    0
                }
                PackType::Class => {
                    let slug = hero_class_to_starter_slug(requested_class.expect("validated class"));
                    let available_tickets: i64 = tx
                        .query_row(
                            "SELECT count FROM account_class_packs
                             WHERE account_id = ?1 AND hero_class = ?2;",
                            db_params![account_id, slug],
                            |row| row.get::<i64>(0),
                        )
                        .optional()?
                        .unwrap_or(0)
                        .max(0);
                    let tickets_to_use = available_tickets.min(count_i64);
                    let paid_packs = count_i64 - tickets_to_use;
                    let gold_needed = paid_packs * CLASS_PACK_COST_GOLD;

                    if tickets_to_use > 0 {
                        let ticket_updated = tx.execute(
                            "UPDATE account_class_packs
                             SET count = count - ?1, updated_at = ?4
                             WHERE account_id = ?2 AND hero_class = ?3 AND count >= ?1;",
                            db_params![tickets_to_use, account_id, slug, now],
                        )?;
                        if ticket_updated == 0 {
                            return Ok(Err(GachaError::InsufficientGold));
                        }
                        free_class_packs_used = tickets_to_use;
                    }

                    if gold_needed > 0 {
                        let updated = tx.execute(
                            "UPDATE accounts
                             SET gold = gold - ?1
                             WHERE id = ?2 AND gold >= ?1;",
                            db_params![gold_needed, account_id],
                        )?;
                        if updated == 0 {
                            let exists: bool = tx
                                .query_row(
                                    "SELECT 1 FROM accounts WHERE id = ?1;",
                                    db_params![account_id],
                                    |_| Ok(true),
                                )
                                .optional()?
                                .unwrap_or(false);
                            if !exists {
                                return Ok(Err(GachaError::AccountNotFound));
                            }
                            return Ok(Err(GachaError::InsufficientGold));
                        }
                    } else {
                        let exists: bool = tx
                            .query_row(
                                "SELECT 1 FROM accounts WHERE id = ?1;",
                                db_params![account_id],
                                |_| Ok(true),
                            )
                            .optional()?
                            .unwrap_or(false);
                        if !exists {
                            return Ok(Err(GachaError::AccountNotFound));
                        }
                    }

                    gold_needed
                }
            };

            // 3. Load account starter class and pity counter.
            let (starter_slug, pity_counter): (String, i64) = tx.query_row(
                "SELECT starter_class, pity_counter FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let Some(starter_class) = starter_class_to_hero_class(&starter_slug) else {
                return Ok(Err(GachaError::InvalidStarterClass));
            };
            let focus_class = requested_class.unwrap_or(starter_class);

            // 4. Load current owned collection counts.
            let mut owned_map: HashMap<String, (usize, usize)> = HashMap::new();
            let coll_rows = tx.query_map(
                "SELECT card_id, normal_count, golden_count
                 FROM collection
                 WHERE account_id = ?1;",
                db_params![account_id],
                |row| {
                    Ok((
                        row.get::<String>(0)?,
                        row.get::<i64>(1)? as usize,
                        row.get::<i64>(2)? as usize,
                    ))
                },
            )?;
            for (card_id, n, g) in coll_rows {
                owned_map.insert(card_id, (n, g));
            }

            // 5. Roll all packs sequentially so duplicate protection, pity timer, and refunds stay exact.
            let mut rng = OsRng;
            let mut all_pulled = Vec::with_capacity(count * CARDS_PER_PACK);
            let mut total_gold_refunded = 0_i64;
            let mut total_dust_earned = 0_i64;
            let mut current_pity = pity_counter;

            for _ in 0..count {
                let (pack_cards, pack_refund, pack_dust, next_pity) =
                    roll_pack_cards(&mut rng, pack_type, focus_class, current_pity, &mut owned_map);
                total_gold_refunded += pack_refund;
                total_dust_earned += pack_dust;
                current_pity = next_pity;
                all_pulled.extend(pack_cards);
            }

            // 6. Aggregate and persist newly acquired non-refunded cards into collection.
            let mut collection_deltas: HashMap<&str, (i64, i64)> = HashMap::new();
            for card in &all_pulled {
                if !card.is_duplicate_refund {
                    let entry = collection_deltas
                        .entry(card.card_id.as_str())
                        .or_insert((0, 0));
                    match card.finish {
                        CardFinish::Normal => entry.0 += 1,
                        CardFinish::Golden => entry.1 += 1,
                    }
                }
            }
            for (card_id, (n_delta, g_delta)) in collection_deltas {
                tx.execute(
                    "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(account_id, card_id) DO UPDATE SET
                         normal_count = collection.normal_count + excluded.normal_count,
                         golden_count = collection.golden_count + excluded.golden_count,
                         updated_at = excluded.updated_at;",
                    db_params![account_id, card_id, n_delta, g_delta, now],
                )?;
            }

            // 6b. Award aggregated Species Candy for all pulled collectible Minions.
            let candy_earned = compute_pack_candy(&all_pulled);
            for award in &candy_earned {
                credit_card_candy(&tx, account_id, &award.card_id, award.amount, now)?;
            }

            // 7. Credit duplicate auto-refund + Pocket Dust and update pity_counter atomically.
            tx.execute(
                "UPDATE accounts
                 SET gold = gold + ?1, dust = dust + ?2, pity_counter = ?3
                 WHERE id = ?4;",
                db_params![total_gold_refunded, total_dust_earned, current_pity, account_id],
            )?;

            // 8. Record bulk pack opening for idempotency and audit trail.
            let cards_json = match serde_json::to_string(&all_pulled) {
                Ok(s) => s,
                Err(_) => return Ok(Err(GachaError::Internal)),
            };
            tx.execute(
                "INSERT INTO pack_openings (
                    account_id, idempotency_key, pack_type, gold_spent, gold_refunded, cards_json, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7);",
                db_params![
                    account_id,
                    key,
                    pack_type.as_str(),
                    gold_spent,
                    total_gold_refunded,
                    cards_json,
                    now
                ],
            )?;

            let (gold_balance, dust_balance, welcome_packs_remaining, final_pity): (i64, i64, i64, i64) = tx.query_row(
                "SELECT gold, dust, welcome_packs_remaining, pity_counter
                 FROM accounts
                 WHERE id = ?1;",
                db_params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
            let class_pack_tickets = list_class_pack_tickets(&tx, account_id)?;
            crate::quests::record_pack_opened_in_tx(&tx, account_id, count_i64, now)?;

            tx.commit()?;

            Ok(Ok(OpenBulkPacksResponse {
                pack_type,
                packs_opened: count,
                idempotency_key: key,
                idempotent_replay: false,
                cards: all_pulled,
                gold_spent,
                gold_refunded: total_gold_refunded,
                gold_balance,
                dust_earned: total_dust_earned,
                dust_balance,
                welcome_packs_remaining,
                pity_counter: final_pity,
                target_class: requested_class.map(|hc| hero_class_to_starter_slug(hc).to_string()),
                free_class_packs_used,
                class_pack_tickets,
                candy_earned,
            }))
        })
        .await;

    match result {
        Ok(inner) => inner,
        Err(_) => Err(GachaError::Internal),
    }
}

/// `POST /api/gacha/open` (authenticated)
pub async fn open_pack_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<OpenPackRequest>,
) -> Result<Json<OpenPackResponse>, GachaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let resp = open_pack_for_account_with_class(
        &state.db,
        account.id,
        payload.pack_type,
        payload.hero_class,
        payload.idempotency_key,
    )
    .await?;
    Ok(Json(resp))
}

/// `POST /api/gacha/open-bulk` (authenticated)
pub async fn open_bulk_packs_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<OpenBulkPacksRequest>,
) -> Result<Json<OpenBulkPacksResponse>, GachaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let resp = open_bulk_packs_for_account(
        &state.db,
        account.id,
        payload.pack_type,
        payload.count,
        payload.hero_class,
        payload.idempotency_key,
    )
    .await?;
    Ok(Json(resp))
}

/// `POST /api/gacha/open-welcome` (authenticated)
pub async fn open_welcome_pack_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<OpenWelcomePackRequest>,
) -> Result<Json<OpenPackResponse>, GachaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let resp = open_pack_for_account(
        &state.db,
        account.id,
        PackType::Welcome,
        payload.idempotency_key,
    )
    .await?;
    Ok(Json(resp))
}

/// `POST /api/collection/craft` (authenticated): crafts one copy of any collectible card
/// using 100% gameplay-earned Pocket Dust.
pub async fn craft_card_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CraftCardRequest>,
) -> Result<Json<CraftCardResponse>, GachaError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let finish = match payload.finish.trim().to_ascii_lowercase().as_str() {
        "" | "normal" => CardFinish::Normal,
        "golden" => CardFinish::Golden,
        _ => return Err(GachaError::CardNotCraftable),
    };
    let card_entry = CardDatabase::standard_core()
        .get(payload.card_id.trim())
        .filter(|e| e.def.collectible)
        .ok_or(GachaError::CardNotCraftable)?;

    let card_id = card_entry.def.id.clone();
    let cap = card_entry.def.rarity.max_copies_in_deck();
    let cost = craft_cost_dust(card_entry.def.rarity, finish);
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<CraftCardResponse, GachaError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let existing: (i64, i64) = tx
                .query_row(
                    "SELECT normal_count, golden_count
                     FROM collection
                     WHERE account_id = ?1 AND card_id = ?2;",
                    db_params![account_id, card_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
                .unwrap_or((0, 0));

            let current_finish_count = match finish {
                CardFinish::Normal => existing.0 as usize,
                CardFinish::Golden => existing.1 as usize,
            };
            if current_finish_count >= cap {
                return Ok(Err(GachaError::CopyCapReached));
            }

            let debited = tx.execute(
                "UPDATE accounts
                 SET dust = dust - ?1
                 WHERE id = ?2 AND dust >= ?1;",
                db_params![cost, account_id],
            )?;
            if debited == 0 {
                return Ok(Err(GachaError::InsufficientDust));
            }

            let (n_delta, g_delta) = match finish {
                CardFinish::Normal => (1_i64, 0_i64),
                CardFinish::Golden => (0_i64, 1_i64),
            };
            tx.execute(
                "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(account_id, card_id) DO UPDATE SET
                    normal_count = collection.normal_count + excluded.normal_count,
                    golden_count = collection.golden_count + excluded.golden_count,
                    updated_at = excluded.updated_at;",
                db_params![account_id, card_id, n_delta, g_delta, now],
            )?;

            let dust_balance: i64 = tx.query_row(
                "SELECT dust FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |row| row.get(0),
            )?;
            let (normal_count, golden_count): (i64, i64) = tx.query_row(
                "SELECT normal_count, golden_count
                 FROM collection
                 WHERE account_id = ?1 AND card_id = ?2;",
                db_params![account_id, card_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            crate::quests::record_card_crafted_in_tx(&tx, account_id, now)?;
            tx.commit()?;

            Ok(Ok(CraftCardResponse {
                card_id,
                finish: match finish {
                    CardFinish::Normal => "normal".to_string(),
                    CardFinish::Golden => "golden".to_string(),
                },
                dust_spent: cost,
                dust_balance,
                normal_count: normal_count as usize,
                golden_count: golden_count as usize,
            }))
        })
        .await;

    match res {
        Ok(inner) => Ok(Json(inner?)),
        Err(_) => Err(GachaError::Internal),
    }
}
