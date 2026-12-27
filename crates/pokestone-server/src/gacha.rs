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
    CardDatabase, CardEntry, CardFinish, DeckEntry, HeroClass, OwnedCollection, Rarity, DECK_SIZE,
};
use rand::{rngs::OsRng, Rng};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::db::Db;
use crate::AppState;

/// Cost in gameplay-earned coins for one standard gacha pack.
pub const PACK_COST_GOLD: i64 = 100;
/// Number of cards yielded per pack.
pub const CARDS_PER_PACK: usize = 5;
/// Guaranteed Legendary on the 40th pack without a Legendary.
pub const LEGENDARY_PITY_THRESHOLD: i64 = 40;
/// Number of free starter welcome packs granted to new accounts.
pub const WELCOME_PACKS_INITIAL: i64 = 8;

/// Type of gacha pack to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackType {
    Welcome,
    #[default]
    Standard,
}

impl PackType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Standard => "standard",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw {
            "welcome" => Self::Welcome,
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
}

/// Request payload for `POST /api/gacha/open-welcome`.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenWelcomePackRequest {
    pub idempotency_key: String,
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
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

/// HTTP/domain error type for gacha operations.
pub enum GachaError {
    Auth(AuthError),
    InvalidIdempotencyKey,
    InsufficientGold,
    NoWelcomePacksRemaining,
    AccountNotFound,
    InvalidStarterClass,
    Internal,
}

impl std::fmt::Debug for GachaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auth(_) => f.write_str("GachaError::Auth"),
            Self::InvalidIdempotencyKey => f.write_str("GachaError::InvalidIdempotencyKey"),
            Self::InsufficientGold => f.write_str("GachaError::InsufficientGold"),
            Self::NoWelcomePacksRemaining => f.write_str("GachaError::NoWelcomePacksRemaining"),
            Self::AccountNotFound => f.write_str("GachaError::AccountNotFound"),
            Self::InvalidStarterClass => f.write_str("GachaError::InvalidStarterClass"),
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
            Self::InsufficientGold => (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: "insufficient_gold",
                    message: format!("At least {PACK_COST_GOLD} coins are required to open a pack."),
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
            Self::AccountNotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorBody {
                    error: "account_not_found",
                    message: "Account not found.".to_string(),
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
pub fn load_owned_collection(
    conn: &Connection,
    account_id: i64,
) -> Result<OwnedCollection, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT card_id, normal_count, golden_count
         FROM collection
         WHERE account_id = ?1;",
    )?;
    let rows = stmt.query_map(params![account_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    let mut collection = OwnedCollection::new();
    for row in rows {
        let (card_id, normal_count, golden_count) = row?;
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
    starter_class: HeroClass,
    pity_counter: i64,
    owned: &mut HashMap<String, (usize, usize)>,
) -> (Vec<PulledCard>, i64, i64) {
    let card_db = CardDatabase::standard_core();

    let starter_pool: Vec<&CardEntry> = card_db
        .collectible_cards()
        .filter(|c| c.def.class == Some(starter_class) || c.def.class.is_none())
        .collect();

    let pool: Vec<&CardEntry> = match pack_type {
        PackType::Welcome => starter_pool.clone(),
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
        count_legal_deck_slots(&starter_pool, owned)
    } else {
        DECK_SIZE
    };

    let mut pulled_cards = Vec::with_capacity(CARDS_PER_PACK);
    let mut total_refund = 0_i64;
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
            if !by_rarity.is_empty() {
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

    (pulled_cards, total_refund, new_pity_counter)
}

/// Atomically opens a gacha pack (`Welcome` or `Standard`) for `account_id` inside a
/// `BEGIN IMMEDIATE` SQLite transaction with full idempotency and duplicate auto-refunds.
pub async fn open_pack_for_account(
    db: &Db,
    account_id: i64,
    pack_type: PackType,
    idempotency_key: String,
) -> Result<OpenPackResponse, GachaError> {
    let key = validate_idempotency_key(&idempotency_key).ok_or(GachaError::InvalidIdempotencyKey)?;
    let now = unix_now_secs();

    let result: Result<Result<OpenPackResponse, GachaError>, _> = db
        .call(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

            // 1. Check idempotency cache first (replays stored pack result with zero second debit).
            let cached: Option<(String, i64, i64, String)> = tx
                .query_row(
                    "SELECT pack_type, gold_spent, gold_refunded, cards_json
                     FROM pack_openings
                     WHERE account_id = ?1 AND idempotency_key = ?2;",
                    params![account_id, key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;

            if let Some((stored_pack_type, gold_spent, gold_refunded, cards_json)) = cached {
                let cards: Vec<PulledCard> = match serde_json::from_str(&cards_json) {
                    Ok(c) => c,
                    Err(_) => return Ok(Err(GachaError::Internal)),
                };
                let balances: Option<(i64, i64, i64)> = tx
                    .query_row(
                        "SELECT gold, welcome_packs_remaining, pity_counter
                         FROM accounts
                         WHERE id = ?1;",
                        params![account_id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()?;
                let Some((gold_balance, welcome_packs_remaining, pity_counter)) = balances else {
                    return Ok(Err(GachaError::AccountNotFound));
                };
                tx.commit()?;
                return Ok(Ok(OpenPackResponse {
                    pack_type: PackType::from_db_str(&stored_pack_type),
                    idempotency_key: key,
                    idempotent_replay: true,
                    cards,
                    gold_spent,
                    gold_refunded,
                    gold_balance,
                    welcome_packs_remaining,
                    pity_counter,
                }));
            }

            // 2. Atomic debit inside BEGIN IMMEDIATE.
            let gold_spent = match pack_type {
                PackType::Standard => {
                    let updated = tx.execute(
                        "UPDATE accounts
                         SET gold = gold - ?1
                         WHERE id = ?2 AND gold >= ?1;",
                        params![PACK_COST_GOLD, account_id],
                    )?;
                    if updated == 0 {
                        let exists: bool = tx
                            .query_row(
                                "SELECT 1 FROM accounts WHERE id = ?1;",
                                params![account_id],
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
                        params![account_id],
                    )?;
                    if updated == 0 {
                        let exists: bool = tx
                            .query_row(
                                "SELECT 1 FROM accounts WHERE id = ?1;",
                                params![account_id],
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
            };

            // 3. Load account starter class and pity counter.
            let (starter_slug, pity_counter): (String, i64) = tx.query_row(
                "SELECT starter_class, pity_counter FROM accounts WHERE id = ?1;",
                params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let Some(starter_class) = starter_class_to_hero_class(&starter_slug) else {
                return Ok(Err(GachaError::InvalidStarterClass));
            };

            // 4. Load current owned collection counts.
            let mut owned_map: HashMap<String, (usize, usize)> = HashMap::new();
            {
                let mut stmt = tx.prepare(
                    "SELECT card_id, normal_count, golden_count
                     FROM collection
                     WHERE account_id = ?1;",
                )?;
                let rows = stmt.query_map(params![account_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)? as usize,
                        row.get::<_, i64>(2)? as usize,
                    ))
                })?;
                for row in rows {
                    let (card_id, n, g) = row?;
                    owned_map.insert(card_id, (n, g));
                }
            }

            // 5. Roll 5 cards with HS rarity rules, pity timer, and duplicate protection/refunds.
            let mut rng = OsRng;
            let (pulled_cards, gold_refunded, new_pity_counter) =
                roll_pack_cards(&mut rng, pack_type, starter_class, pity_counter, &mut owned_map);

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
                             normal_count = normal_count + excluded.normal_count,
                             golden_count = golden_count + excluded.golden_count,
                             updated_at = excluded.updated_at;",
                        params![account_id, card.card_id, n_delta, g_delta, now],
                    )?;
                }
            }

            // 7. Credit any duplicate auto-refund and update pity_counter atomically.
            tx.execute(
                "UPDATE accounts
                 SET gold = gold + ?1, pity_counter = ?2
                 WHERE id = ?3;",
                params![gold_refunded, new_pity_counter, account_id],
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
                params![
                    account_id,
                    key,
                    pack_type.as_str(),
                    gold_spent,
                    gold_refunded,
                    cards_json,
                    now
                ],
            )?;

            let (gold_balance, welcome_packs_remaining, final_pity): (i64, i64, i64) = tx.query_row(
                "SELECT gold, welcome_packs_remaining, pity_counter
                 FROM accounts
                 WHERE id = ?1;",
                params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;

            tx.commit()?;

            Ok(Ok(OpenPackResponse {
                pack_type,
                idempotency_key: key,
                idempotent_replay: false,
                cards: pulled_cards,
                gold_spent,
                gold_refunded,
                gold_balance,
                welcome_packs_remaining,
                pity_counter: final_pity,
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
    let resp = open_pack_for_account(
        &state.db,
        account.id,
        payload.pack_type,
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
