//! Owned collection API, 30-card deck CRUD, auto-starter deck builder, and
//! authoritative server-side ownership validation for `pokestone-server`.
//!
//! Security & integrity invariants:
//! - Every deck save, update, auto-starter build, and pre-match load validates
//!   against BOTH `pokestone_core::validate_deck` AND live SQLite owned Normal/Golden
//!   quantities inside an authoritative DB transaction.
//! - Users can only view, modify, delete, or enter matches with their own decks.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{
    auto_build_deck, validate_deck, AutoBuildError, AutoBuildOptions, AutoDeckSummary,
    CardDatabase, CardFinish, DeckArchetype, DeckEntry, DeckError, EvolutionPair, HeroClass,
};
use crate::db::{DbError, DbQuery, OptionalExt};
use crate::db_params;
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::db::Db;
use crate::economy::{
    ensure_challenge_quests, ensure_daily_quests, list_active_challenge_quests, list_active_quests,
    QuestSummary,
};
use crate::gacha::{
    hero_class_to_starter_slug, list_class_pack_tickets, load_owned_collection,
    starter_class_to_hero_class,
};
use crate::AppState;

/// Canonical API finish representation (`"normal"` | `"golden"`), also accepting
/// PascalCase (`"Normal"` | `"Golden"`) on input for compatibility with `pokestone-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiCardFinish {
    #[default]
    #[serde(alias = "Normal")]
    Normal,
    #[serde(alias = "Golden")]
    Golden,
}

impl From<CardFinish> for ApiCardFinish {
    fn from(value: CardFinish) -> Self {
        match value {
            CardFinish::Normal => Self::Normal,
            CardFinish::Golden => Self::Golden,
        }
    }
}

impl From<ApiCardFinish> for CardFinish {
    fn from(value: ApiCardFinish) -> Self {
        match value {
            ApiCardFinish::Normal => Self::Normal,
            ApiCardFinish::Golden => Self::Golden,
        }
    }
}

/// Single card slot in a REST deck payload.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeckCardDto {
    pub card_id: String,
    #[serde(default)]
    pub finish: ApiCardFinish,
}

impl From<&DeckEntry> for DeckCardDto {
    fn from(entry: &DeckEntry) -> Self {
        Self {
            card_id: entry.card_id.clone(),
            finish: entry.finish.into(),
        }
    }
}

impl From<DeckEntry> for DeckCardDto {
    fn from(entry: DeckEntry) -> Self {
        Self {
            card_id: entry.card_id,
            finish: entry.finish.into(),
        }
    }
}

impl From<&DeckCardDto> for DeckEntry {
    fn from(dto: &DeckCardDto) -> Self {
        Self {
            card_id: dto.card_id.clone(),
            finish: dto.finish.into(),
        }
    }
}

/// Single owned card entry returned by `GET /api/collection`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionCardItem {
    pub card_id: String,
    pub normal_count: usize,
    pub golden_count: usize,
}

/// Single Pokédex completion milestone tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PokedexMilestoneStatus {
    pub id: String,
    pub threshold: usize,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub claimed: bool,
    pub claimable: bool,
}

/// Pokédex collection progress summary attached to `GET /api/collection`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PokedexSummary {
    pub unique_owned: usize,
    pub shiny_unique_owned: usize,
    pub total_collectible: usize,
    pub milestones: Vec<PokedexMilestoneStatus>,
}

/// Request payload for `POST /api/pokedex/claim`.
#[derive(Debug, Clone, Deserialize)]
pub struct ClaimPokedexMilestoneRequest {
    pub milestone_id: String,
}

/// Response payload for `POST /api/pokedex/claim`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimPokedexMilestoneResponse {
    pub milestone_id: String,
    pub reward_gold: i64,
    pub reward_dust: i64,
    pub gold_balance: i64,
    pub dust_balance: i64,
    pub pokedex: PokedexSummary,
}

pub(crate) const POKEDEX_MILESTONES: &[(&str, usize, i64, i64)] = &[
    ("dex_30", 30, 150, 100),
    ("dex_70", 70, 250, 200),
    ("dex_120", 120, 400, 350),
    ("dex_170", 170, 600, 500),
    ("dex_210", 210, 1000, 1200),
    ("dex_240", 240, 1200, 1500),
];

/// Response payload for `GET /api/collection`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionResponse {
    pub cards: Vec<CollectionCardItem>,
    pub gold: i64,
    #[serde(default)]
    pub dust: i64,
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
    pub starter_class: String,
    #[serde(default)]
    pub class_pack_tickets: HashMap<String, i64>,
    pub quests: Vec<QuestSummary>,
    #[serde(default)]
    pub challenge_quests: Vec<QuestSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pokedex: Option<PokedexSummary>,
}

/// Request payload for `POST /api/decks` and `PUT /api/decks/{id}`.
#[derive(Debug, Clone, Deserialize)]
pub struct SaveDeckRequest {
    pub name: String,
    pub hero_class: String,
    pub cards: Vec<DeckCardDto>,
}

/// Optional request payload for `POST /api/decks/auto-starter`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AutoStarterDeckRequest {
    #[serde(default)]
    pub hero_class: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub archetype: Option<String>,
    #[serde(default)]
    pub locked_cards: Vec<DeckCardDto>,
    #[serde(default)]
    pub prefer_golden: Option<bool>,
    #[serde(default)]
    pub seed: Option<u64>,
}

/// Optional request payload for non-destructive `POST /api/decks/auto-build`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AutoBuildDeckRequest {
    #[serde(default)]
    pub hero_class: Option<String>,
    #[serde(default)]
    pub archetype: Option<String>,
    #[serde(default)]
    pub locked_cards: Vec<DeckCardDto>,
    #[serde(default)]
    pub prefer_golden: Option<bool>,
    #[serde(default)]
    pub seed: Option<u64>,
}

/// Quantitative & strategic summary returned by `POST /api/decks/auto-build`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoDeckSummaryDto {
    pub requested_archetype: DeckArchetype,
    pub resolved_archetype: DeckArchetype,
    pub score: u32,
    pub average_cost: f32,
    pub minion_count: usize,
    pub spell_count: usize,
    pub weapon_count: usize,
    pub secret_count: usize,
    pub class_card_count: usize,
    pub neutral_card_count: usize,
    pub evolution_pairs: Vec<EvolutionPair>,
    pub synergy_tags: Vec<String>,
}

impl From<AutoDeckSummary> for AutoDeckSummaryDto {
    fn from(summary: AutoDeckSummary) -> Self {
        Self {
            requested_archetype: summary.requested_archetype,
            resolved_archetype: summary.resolved_archetype,
            score: summary.score,
            average_cost: summary.average_cost,
            minion_count: summary.minion_count,
            spell_count: summary.spell_count,
            weapon_count: summary.weapon_count,
            secret_count: summary.secret_count,
            class_card_count: summary.class_card_count,
            neutral_card_count: summary.neutral_card_count,
            evolution_pairs: summary.evolution_pairs,
            synergy_tags: summary
                .synergy_tags
                .into_iter()
                .map(|tag| tag.label().to_string())
                .collect(),
        }
    }
}

/// Response payload for `POST /api/decks/auto-build` (validated preview, does not persist to DB).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoBuildDeckResponse {
    pub hero_class: String,
    pub cards: Vec<DeckCardDto>,
    pub summary: AutoDeckSummaryDto,
}

/// Saved deck payload returned by deck CRUD endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckResponse {
    pub id: i64,
    pub name: String,
    pub hero_class: String,
    pub cards: Vec<DeckCardDto>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Response payload for `GET /api/decks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListDecksResponse {
    pub decks: Vec<DeckResponse>,
}

/// Response payload for `DELETE /api/decks/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteDeckResponse {
    pub deleted: bool,
    pub id: i64,
}

/// Validated, match-ready deck returned by [`load_and_validate_deck`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedDeck {
    pub id: i64,
    pub account_id: i64,
    pub name: String,
    pub hero_class: HeroClass,
    pub hero_class_slug: String,
    pub cards: Vec<DeckEntry>,
}

/// Structured error body returned by collection and deck endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckErrorBody {
    pub error: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<DeckError>,
}

/// Domain/HTTP error type for collection & deck operations and pre-match validation.
pub enum DeckApiError {
    Auth(AuthError),
    InvalidDeckName,
    InvalidHeroClass,
    InvalidRequestBody(String),
    InsufficientCollection,
    DeckLimitReached(i64),
    DeckNotFound,
    DeckForbidden,
    Validation(DeckError),
    Internal,
}

impl std::fmt::Debug for DeckApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auth(_) => f.write_str("DeckApiError::Auth"),
            Self::InvalidDeckName => f.write_str("DeckApiError::InvalidDeckName"),
            Self::InvalidHeroClass => f.write_str("DeckApiError::InvalidHeroClass"),
            Self::InvalidRequestBody(msg) => f.debug_tuple("InvalidRequestBody").field(msg).finish(),
            Self::InsufficientCollection => f.write_str("DeckApiError::InsufficientCollection"),
            Self::DeckLimitReached(max) => f.debug_tuple("DeckLimitReached").field(max).finish(),
            Self::DeckNotFound => f.write_str("DeckApiError::DeckNotFound"),
            Self::DeckForbidden => f.write_str("DeckApiError::DeckForbidden"),
            Self::Validation(err) => f.debug_tuple("Validation").field(err).finish(),
            Self::Internal => f.write_str("DeckApiError::Internal"),
        }
    }
}

impl From<AuthError> for DeckApiError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl From<DeckError> for DeckApiError {
    fn from(err: DeckError) -> Self {
        Self::Validation(err)
    }
}

/// Maps a [`DeckError`] to its exact canonical API error code string.
pub const fn deck_error_code(err: &DeckError) -> &'static str {
    match err {
        DeckError::WrongDeckSize { .. } => "WrongDeckSize",
        DeckError::UnknownCard { .. } => "UnknownCard",
        DeckError::NonCollectibleCard { .. } => "NonCollectibleCard",
        DeckError::CrossClassCard { .. } => "CrossClassCard",
        DeckError::CopyLimitExceeded { .. } => "CopyLimitExceeded",
        DeckError::UnownedCard { .. } => "UnownedCard",
        DeckError::UnownedCardFinish { .. } => "UnownedCardFinish",
    }
}

impl IntoResponse for DeckApiError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(err) => err.into_response(),
            Self::InvalidDeckName => (
                StatusCode::BAD_REQUEST,
                Json(DeckErrorBody {
                    error: "InvalidDeckName".to_string(),
                    message: "Deck name must be 1 to 48 characters with no control characters."
                        .to_string(),
                    detail: None,
                }),
            )
                .into_response(),
            Self::InvalidHeroClass => (
                StatusCode::BAD_REQUEST,
                Json(DeckErrorBody {
                    error: "InvalidHeroClass".to_string(),
                    message: "Hero class must be one of the 9 playable Pokemon classes."
                        .to_string(),
                    detail: None,
                }),
            )
                .into_response(),
            Self::InvalidRequestBody(msg) => (
                StatusCode::BAD_REQUEST,
                Json(DeckErrorBody {
                    error: "InvalidRequestBody".to_string(),
                    message: msg,
                    detail: None,
                }),
            )
                .into_response(),
            Self::InsufficientCollection => (
                StatusCode::BAD_REQUEST,
                Json(DeckErrorBody {
                    error: "InsufficientCollection".to_string(),
                    message:
                        "You need 30 cards for a deck. Class and Neutral cards both count, so open more packs."
                            .to_string(),
                    detail: None,
                }),
            )
                .into_response(),
            Self::DeckLimitReached(max) => (
                StatusCode::BAD_REQUEST,
                Json(DeckErrorBody {
                    error: "DeckLimitReached".to_string(),
                    message: format!("You can save at most {max} decks per account."),
                    detail: None,
                }),
            )
                .into_response(),
            Self::DeckNotFound => (
                StatusCode::NOT_FOUND,
                Json(DeckErrorBody {
                    error: "DeckNotFound".to_string(),
                    message: "Deck not found.".to_string(),
                    detail: None,
                }),
            )
                .into_response(),
            Self::DeckForbidden => (
                StatusCode::FORBIDDEN,
                Json(DeckErrorBody {
                    error: "DeckForbidden".to_string(),
                    message: "You do not have permission to access this deck.".to_string(),
                    detail: None,
                }),
            )
                .into_response(),
            Self::Validation(err) => (
                StatusCode::BAD_REQUEST,
                Json(DeckErrorBody {
                    error: deck_error_code(&err).to_string(),
                    message: err.to_string(),
                    detail: Some(err),
                }),
            )
                .into_response(),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(DeckErrorBody {
                    error: "InternalError".to_string(),
                    message: "Internal server error.".to_string(),
                    detail: None,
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

/// Validates a deck name (1..=48 trimmed characters, no control chars).
pub fn validate_deck_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if !(1..=48).contains(&count) || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(trimmed.to_string())
}

/// Parses a hero class from either canonical snake_case slug (`"steel_rock"`, `"fire"`, ...)
/// or PascalCase `HeroClass` name (`"SteelRock"`, `"Fire"`, ...).
pub fn parse_hero_class(raw: &str) -> Option<HeroClass> {
    if let Some(hc) = starter_class_to_hero_class(raw) {
        return Some(hc);
    }
    match raw.trim() {
        "Esper" => Some(HeroClass::Esper),
        "SteelRock" => Some(HeroClass::SteelRock),
        "Fire" => Some(HeroClass::Fire),
        "Electric" => Some(HeroClass::Electric),
        "Fairy" => Some(HeroClass::Fairy),
        "DarkPoison" => Some(HeroClass::DarkPoison),
        "Water" => Some(HeroClass::Water),
        "Ghost" => Some(HeroClass::Ghost),
        "Grass" => Some(HeroClass::Grass),
        _ => None,
    }
}

const fn hero_class_display_name(class: HeroClass) -> &'static str {
    match class {
        HeroClass::Esper => "Esper",
        HeroClass::SteelRock => "Steel/Rock",
        HeroClass::Fire => "Fire",
        HeroClass::Electric => "Electric",
        HeroClass::Fairy => "Fairy",
        HeroClass::DarkPoison => "Dark/Poison",
        HeroClass::Water => "Water",
        HeroClass::Ghost => "Ghost",
        HeroClass::Grass => "Grass",
    }
}

pub(crate) fn load_collection_items<C: DbQuery>(
    conn: &C,
    account_id: i64,
) -> Result<Vec<CollectionCardItem>, DbError> {
    conn.query_map(
        "SELECT card_id, normal_count, golden_count
         FROM collection
         WHERE account_id = ?1 AND (normal_count > 0 OR golden_count > 0)
         ORDER BY card_id ASC;",
        db_params![account_id],
        |row| {
            Ok(CollectionCardItem {
                card_id: row.get(0)?,
                normal_count: row.get::<i64>(1)?.max(0) as usize,
                golden_count: row.get::<i64>(2)?.max(0) as usize,
            })
        },
    )
}

fn parse_deck_row(
    id: i64,
    name: String,
    hero_class: String,
    cards_json: &str,
    created_at: i64,
    updated_at: i64,
) -> Result<DeckResponse, DeckApiError> {
    let cards: Vec<DeckCardDto> =
        serde_json::from_str(cards_json).map_err(|_| DeckApiError::Internal)?;
    Ok(DeckResponse {
        id,
        name,
        hero_class,
        cards,
        created_at,
        updated_at,
    })
}

/// Authoritatively loads a saved deck for `account_id` and re-validates it against
/// `pokestone_core::validate_deck` and the account's live SQLite owned collection.
///
/// Designed for reuse by WebSocket matchmaking / match start (Todo 14) so a player can
/// never enter a match with an unowned, tampered, or cross-account deck.
pub async fn load_and_validate_deck(
    db: &Db,
    account_id: i64,
    deck_id: i64,
) -> Result<ValidatedDeck, DeckApiError> {
    let outcome = db
        .call(move |conn| {
            let row: Option<(i64, String, String, String)> = conn
                .query_row(
                    "SELECT account_id, name, hero_class, cards_json
                     FROM decks
                     WHERE id = ?1;",
                    db_params![deck_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;

            let Some((owner_id, name, hero_class_raw, cards_json)) = row else {
                return Ok(Err(DeckApiError::DeckNotFound));
            };

            if owner_id != account_id {
                return Ok(Err(DeckApiError::DeckForbidden));
            }

            let Some(hero_class) = parse_hero_class(&hero_class_raw) else {
                return Ok(Err(DeckApiError::InvalidHeroClass));
            };

            let cards_dto: Vec<DeckCardDto> = match serde_json::from_str(&cards_json) {
                Ok(c) => c,
                Err(_) => return Ok(Err(DeckApiError::Internal)),
            };
            let deck_entries: Vec<DeckEntry> = cards_dto.iter().map(DeckEntry::from).collect();

            let owned = load_owned_collection(conn, account_id)?;
            if let Err(validation_err) = validate_deck(hero_class, &deck_entries, &owned) {
                return Ok(Err(DeckApiError::Validation(validation_err)));
            }

            Ok(Ok(ValidatedDeck {
                id: deck_id,
                account_id,
                name,
                hero_class,
                hero_class_slug: hero_class_to_starter_slug(hero_class).to_string(),
                cards: deck_entries,
            }))
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    outcome
}

/// Computes live Pokédex progress and milestone eligibility for `account_id`.
pub fn compute_pokedex_summary<C: DbQuery>(
    conn: &C,
    account_id: i64,
    cards: &[CollectionCardItem],
) -> Result<PokedexSummary, DbError> {
    let collectible_ids: HashSet<&str> = CardDatabase::standard_core()
        .collectible_cards()
        .map(|c| c.def.id.as_str())
        .collect();
    let total_collectible = collectible_ids.len();

    let mut unique_owned = 0usize;
    let mut shiny_unique_owned = 0usize;
    for item in cards {
        if !collectible_ids.contains(item.card_id.as_str()) {
            continue;
        }
        if item.normal_count + item.golden_count > 0 {
            unique_owned += 1;
        }
        if item.golden_count > 0 {
            shiny_unique_owned += 1;
        }
    }

    let claimed_set: HashSet<String> = conn
        .query_map(
            "SELECT milestone_id FROM pokedex_claims WHERE account_id = ?1;",
            db_params![account_id],
            |row| row.get::<String>(0),
        )?
        .into_iter()
        .collect();

    let milestones = POKEDEX_MILESTONES
        .iter()
        .map(|(id, threshold, reward_gold, reward_dust)| {
            let claimed = claimed_set.contains(*id);
            PokedexMilestoneStatus {
                id: (*id).to_string(),
                threshold: *threshold,
                reward_gold: *reward_gold,
                reward_dust: *reward_dust,
                claimed,
                claimable: !claimed && unique_owned >= *threshold,
            }
        })
        .collect();

    Ok(PokedexSummary {
        unique_owned,
        shiny_unique_owned,
        total_collectible,
        milestones,
    })
}

/// `POST /api/pokedex/claim` (authenticated): claims an unlocked Pokédex milestone reward.
pub async fn claim_pokedex_milestone_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ClaimPokedexMilestoneRequest>,
) -> Result<Json<ClaimPokedexMilestoneResponse>, DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let milestone = POKEDEX_MILESTONES
        .iter()
        .find(|(id, _, _, _)| *id == payload.milestone_id.trim())
        .copied()
        .ok_or_else(|| {
            DeckApiError::InvalidRequestBody("Unknown Pokédex milestone.".to_string())
        })?;
    let account_id = account.id;
    let now = unix_now_secs();

    let res: Result<Result<ClaimPokedexMilestoneResponse, DeckApiError>, _> = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            let cards = load_collection_items(&tx, account_id)?;
            let summary = compute_pokedex_summary(&tx, account_id, &cards)?;
            if summary.unique_owned < milestone.1 {
                return Ok(Err(DeckApiError::InvalidRequestBody(
                    "Pokédex milestone threshold not reached yet.".to_string(),
                )));
            }
            let already_claimed: bool = tx
                .query_row(
                    "SELECT 1 FROM pokedex_claims WHERE account_id = ?1 AND milestone_id = ?2;",
                    db_params![account_id, milestone.0],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if already_claimed {
                return Ok(Err(DeckApiError::InvalidRequestBody(
                    "Pokédex milestone already claimed.".to_string(),
                )));
            }

            tx.execute(
                "INSERT INTO pokedex_claims (account_id, milestone_id, claimed_at)
                 VALUES (?1, ?2, ?3);",
                db_params![account_id, milestone.0, now],
            )?;
            tx.execute(
                "UPDATE accounts SET gold = gold + ?1, dust = dust + ?2 WHERE id = ?3;",
                db_params![milestone.2, milestone.3, account_id],
            )?;
            let (gold_balance, dust_balance): (i64, i64) = tx.query_row(
                "SELECT gold, dust FROM accounts WHERE id = ?1;",
                db_params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let pokedex = compute_pokedex_summary(&tx, account_id, &cards)?;
            tx.commit()?;
            Ok(Ok(ClaimPokedexMilestoneResponse {
                milestone_id: milestone.0.to_string(),
                reward_gold: milestone.2,
                reward_dust: milestone.3,
                gold_balance,
                dust_balance,
                pokedex,
            }))
        })
        .await;

    match res {
        Ok(inner) => Ok(Json(inner?)),
        Err(_) => Err(DeckApiError::Internal),
    }
}

/// `GET /api/collection` (authenticated)
pub async fn collection_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CollectionResponse>, DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;
    let now = unix_now_secs();

    let response = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            ensure_daily_quests(&tx, account_id, now)?;
            ensure_challenge_quests(&tx, account_id, now)?;

            let (gold, dust, welcome_packs_remaining, pity_counter, starter_class): (
                i64,
                i64,
                i64,
                i64,
                String,
            ) = tx.query_row(
                "SELECT gold, dust, welcome_packs_remaining, pity_counter, starter_class
                 FROM accounts
                 WHERE id = ?1;",
                db_params![account_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )?;
            let cards = load_collection_items(&tx, account_id)?;
            let quests = list_active_quests(&tx, account_id)?;
            let challenge_quests = list_active_challenge_quests(&tx, account_id)?;
            let class_pack_tickets = list_class_pack_tickets(&tx, account_id)?;
            let pokedex = compute_pokedex_summary(&tx, account_id, &cards)?;
            tx.commit()?;

            Ok(CollectionResponse {
                cards,
                gold,
                dust,
                welcome_packs_remaining,
                pity_counter,
                starter_class,
                class_pack_tickets,
                quests,
                challenge_quests,
                pokedex: Some(pokedex),
            })
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    Ok(Json(response))
}

/// `GET /api/decks` (authenticated)
pub async fn list_decks_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ListDecksResponse>, DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let raw_rows = state
        .db
        .call(move |conn| {
            conn.query_map(
                "SELECT id, name, hero_class, cards_json, created_at, updated_at
                 FROM decks
                 WHERE account_id = ?1
                 ORDER BY updated_at DESC, id DESC;",
                db_params![account_id],
                |row| {
                    Ok((
                        row.get::<i64>(0)?,
                        row.get::<String>(1)?,
                        row.get::<String>(2)?,
                        row.get::<String>(3)?,
                        row.get::<i64>(4)?,
                        row.get::<i64>(5)?,
                    ))
                },
            )
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    let mut decks = Vec::with_capacity(raw_rows.len());
    for (id, name, hero_class, cards_json, created_at, updated_at) in raw_rows {
        decks.push(parse_deck_row(
            id,
            name,
            hero_class,
            &cards_json,
            created_at,
            updated_at,
        )?);
    }

    Ok(Json(ListDecksResponse { decks }))
}

/// `GET /api/decks/{id}` (authenticated)
pub async fn get_deck_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(deck_id): Path<i64>,
) -> Result<Json<DeckResponse>, DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let outcome = state
        .db
        .call(move |conn| {
            let row: Option<(i64, String, String, String, i64, i64)> = conn
                .query_row(
                    "SELECT account_id, name, hero_class, cards_json, created_at, updated_at
                     FROM decks
                     WHERE id = ?1;",
                    db_params![deck_id],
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

            let Some((owner_id, name, hero_class, cards_json, created_at, updated_at)) = row else {
                return Ok(Err(DeckApiError::DeckNotFound));
            };
            if owner_id != account_id {
                return Ok(Err(DeckApiError::DeckForbidden));
            }
            Ok(parse_deck_row(
                deck_id,
                name,
                hero_class,
                &cards_json,
                created_at,
                updated_at,
            ))
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    Ok(Json(outcome?))
}

/// `POST /api/decks` (authenticated)
pub async fn create_deck_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<SaveDeckRequest>,
) -> Result<(StatusCode, Json<DeckResponse>), DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let name = validate_deck_name(&payload.name).ok_or(DeckApiError::InvalidDeckName)?;
    let hero_class =
        parse_hero_class(&payload.hero_class).ok_or(DeckApiError::InvalidHeroClass)?;
    let hero_class_slug = hero_class_to_starter_slug(hero_class).to_string();
    let cards_dto = payload.cards;
    let deck_entries: Vec<DeckEntry> = cards_dto.iter().map(DeckEntry::from).collect();
    let cards_json = serde_json::to_string(&cards_dto).map_err(|_| DeckApiError::Internal)?;
    let now = unix_now_secs();
    let max_decks = state.config.anticheat.max_decks_per_account;

    let outcome = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            if max_decks > 0 {
                let current_count: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM decks WHERE account_id = ?1;",
                    db_params![account_id],
                    |r| r.get(0),
                )?;
                if current_count >= max_decks {
                    tx.commit()?;
                    return Ok(Err(DeckApiError::DeckLimitReached(max_decks)));
                }
            }
            let owned = load_owned_collection(&tx, account_id)?;
            if let Err(err) = validate_deck(hero_class, &deck_entries, &owned) {
                tx.commit()?;
                return Ok(Err(DeckApiError::Validation(err)));
            }

            // Record career stat BEFORE inserting so first-deck backfill does not double-count.
            crate::quests::record_deck_created_in_tx(&tx, account_id, now)?;
            let deck_id: i64 = tx.query_row(
                "INSERT INTO decks (account_id, name, hero_class, cards_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 RETURNING id;",
                db_params![account_id, name, hero_class_slug, cards_json, now],
                |r| r.get(0),
            )?;
            tx.commit()?;

            Ok(Ok(DeckResponse {
                id: deck_id,
                name,
                hero_class: hero_class_slug,
                cards: cards_dto,
                created_at: now,
                updated_at: now,
            }))
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    Ok((StatusCode::CREATED, Json(outcome?)))
}

/// `PUT /api/decks/{id}` (authenticated)
pub async fn update_deck_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(deck_id): Path<i64>,
    Json(payload): Json<SaveDeckRequest>,
) -> Result<Json<DeckResponse>, DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let name = validate_deck_name(&payload.name).ok_or(DeckApiError::InvalidDeckName)?;
    let hero_class =
        parse_hero_class(&payload.hero_class).ok_or(DeckApiError::InvalidHeroClass)?;
    let hero_class_slug = hero_class_to_starter_slug(hero_class).to_string();
    let cards_dto = payload.cards;
    let deck_entries: Vec<DeckEntry> = cards_dto.iter().map(DeckEntry::from).collect();
    let cards_json = serde_json::to_string(&cards_dto).map_err(|_| DeckApiError::Internal)?;
    let now = unix_now_secs();

    let outcome = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;

            let existing: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT account_id, created_at FROM decks WHERE id = ?1;",
                    db_params![deck_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;

            let Some((owner_id, created_at)) = existing else {
                tx.commit()?;
                return Ok(Err(DeckApiError::DeckNotFound));
            };
            if owner_id != account_id {
                tx.commit()?;
                return Ok(Err(DeckApiError::DeckForbidden));
            }

            let owned = load_owned_collection(&tx, account_id)?;
            if let Err(err) = validate_deck(hero_class, &deck_entries, &owned) {
                tx.commit()?;
                return Ok(Err(DeckApiError::Validation(err)));
            }

            tx.execute(
                "UPDATE decks
                 SET name = ?1, hero_class = ?2, cards_json = ?3, updated_at = ?4
                 WHERE id = ?5 AND account_id = ?6;",
                db_params![name, hero_class_slug, cards_json, now, deck_id, account_id],
            )?;
            tx.commit()?;

            Ok(Ok(DeckResponse {
                id: deck_id,
                name,
                hero_class: hero_class_slug,
                cards: cards_dto,
                created_at,
                updated_at: now,
            }))
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    Ok(Json(outcome?))
}

/// `DELETE /api/decks/{id}` (authenticated)
pub async fn delete_deck_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(deck_id): Path<i64>,
) -> Result<Json<DeleteDeckResponse>, DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let outcome = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;

            let owner_id: Option<i64> = tx
                .query_row(
                    "SELECT account_id FROM decks WHERE id = ?1;",
                    db_params![deck_id],
                    |row| row.get(0),
                )
                .optional()?;

            let Some(owner_id) = owner_id else {
                tx.commit()?;
                return Ok(Err(DeckApiError::DeckNotFound));
            };
            if owner_id != account_id {
                tx.commit()?;
                return Ok(Err(DeckApiError::DeckForbidden));
            }

            tx.execute(
                "DELETE FROM decks WHERE id = ?1 AND account_id = ?2;",
                db_params![deck_id, account_id],
            )?;
            tx.commit()?;

            Ok(Ok(DeleteDeckResponse {
                deleted: true,
                id: deck_id,
            }))
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    Ok(Json(outcome?))
}

impl From<AutoBuildError> for DeckApiError {
    fn from(err: AutoBuildError) -> Self {
        match err {
            AutoBuildError::InsufficientCollection { .. } => Self::InsufficientCollection,
            AutoBuildError::InvalidLockedCards(deck_err) => Self::Validation(deck_err),
            AutoBuildError::TooManyLockedCards { actual, max } => {
                Self::Validation(DeckError::WrongDeckSize {
                    expected: max,
                    actual,
                })
            }
        }
    }
}

fn parse_deck_archetype(raw: Option<&str>) -> Result<DeckArchetype, DeckApiError> {
    match raw {
        None => Ok(DeckArchetype::Auto),
        Some(s) => DeckArchetype::from_str_opt(s).ok_or_else(|| {
            DeckApiError::InvalidRequestBody(
                "Archetype must be one of: auto, aggro, midrange, control.".to_string(),
            )
        }),
    }
}

/// `POST /api/decks/auto-build` (authenticated)
///
/// Builds and validates an intelligent 30-card deck from the authenticated user's owned cards
/// (optionally preserving `locked_cards` and targeting a specific `archetype`) WITHOUT
/// persisting a duplicate deck row to SQLite/Postgres.
pub async fn auto_build_deck_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<AutoBuildDeckResponse>, DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let req: AutoBuildDeckRequest = if body.is_empty() {
        AutoBuildDeckRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|err| DeckApiError::InvalidRequestBody(format!("Invalid JSON body: {err}")))?
    };

    let target_class_raw = req
        .hero_class
        .as_deref()
        .unwrap_or(account.starter_class.as_str());
    let hero_class = parse_hero_class(target_class_raw).ok_or(DeckApiError::InvalidHeroClass)?;
    let hero_class_slug = hero_class_to_starter_slug(hero_class).to_string();
    let archetype = parse_deck_archetype(req.archetype.as_deref())?;
    let options = AutoBuildOptions {
        archetype,
        locked_cards: req.locked_cards.iter().map(DeckEntry::from).collect(),
        prefer_golden: req.prefer_golden.unwrap_or(true),
        seed: req.seed,
    };

    let outcome = state
        .db
        .call(move |conn| {
            let owned = load_owned_collection(conn, account_id)?;
            let built = match auto_build_deck(hero_class, &owned, &options) {
                Ok(res) => res,
                Err(err) => return Ok(Err(DeckApiError::from(err))),
            };
            if let Err(err) = validate_deck(hero_class, &built.cards, &owned) {
                return Ok(Err(DeckApiError::Validation(err)));
            }
            let cards_dto: Vec<DeckCardDto> = built.cards.iter().map(DeckCardDto::from).collect();
            Ok(Ok(AutoBuildDeckResponse {
                hero_class: hero_class_slug,
                cards: cards_dto,
                summary: built.summary.into(),
            }))
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    Ok(Json(outcome?))
}

/// `POST /api/decks/auto-starter` (authenticated)
///
/// Auto-builds and saves a legal 30-card deck from the authenticated user's owned cards
/// for their `starter_class` (or an optional requested `hero_class`).
pub async fn auto_starter_deck_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<DeckResponse>), DeckApiError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let account_id = account.id;

    let req: AutoStarterDeckRequest = if body.is_empty() {
        AutoStarterDeckRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|err| DeckApiError::InvalidRequestBody(format!("Invalid JSON body: {err}")))?
    };

    let target_class_raw = req
        .hero_class
        .as_deref()
        .unwrap_or(account.starter_class.as_str());
    let hero_class = parse_hero_class(target_class_raw).ok_or(DeckApiError::InvalidHeroClass)?;
    let hero_class_slug = hero_class_to_starter_slug(hero_class).to_string();
    let archetype = parse_deck_archetype(req.archetype.as_deref())?;
    let options = AutoBuildOptions {
        archetype,
        locked_cards: req.locked_cards.iter().map(DeckEntry::from).collect(),
        prefer_golden: req.prefer_golden.unwrap_or(true),
        seed: req.seed,
    };

    let name = match req.name {
        Some(raw) => validate_deck_name(&raw).ok_or(DeckApiError::InvalidDeckName)?,
        None => format!("{} Starter Deck", hero_class_display_name(hero_class)),
    };
    let now = unix_now_secs();
    let max_decks = state.config.anticheat.max_decks_per_account;

    let outcome = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_immediate()?;
            tx.lock_account(account_id)?;
            if max_decks > 0 {
                let current_count: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM decks WHERE account_id = ?1;",
                    db_params![account_id],
                    |r| r.get(0),
                )?;
                if current_count >= max_decks {
                    tx.commit()?;
                    return Ok(Err(DeckApiError::DeckLimitReached(max_decks)));
                }
            }
            let owned = load_owned_collection(&tx, account_id)?;

            let built = match auto_build_deck(hero_class, &owned, &options) {
                Ok(res) => res,
                Err(err) => {
                    tx.commit()?;
                    return Ok(Err(DeckApiError::from(err)));
                }
            };
            let deck_entries = built.cards;

            if let Err(err) = validate_deck(hero_class, &deck_entries, &owned) {
                tx.commit()?;
                return Ok(Err(DeckApiError::Validation(err)));
            }

            let cards_dto: Vec<DeckCardDto> =
                deck_entries.iter().map(DeckCardDto::from).collect();
            let cards_json = match serde_json::to_string(&cards_dto) {
                Ok(s) => s,
                Err(_) => return Ok(Err(DeckApiError::Internal)),
            };

            // Record career stat BEFORE inserting so first-deck backfill does not double-count.
            crate::quests::record_deck_created_in_tx(&tx, account_id, now)?;
            let deck_id: i64 = tx.query_row(
                "INSERT INTO decks (account_id, name, hero_class, cards_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 RETURNING id;",
                db_params![account_id, name, hero_class_slug, cards_json, now],
                |r| r.get(0),
            )?;
            tx.commit()?;

            Ok(Ok(DeckResponse {
                id: deck_id,
                name,
                hero_class: hero_class_slug,
                cards: cards_dto,
                created_at: now,
                updated_at: now,
            }))
        })
        .await
        .map_err(|_| DeckApiError::Internal)?;

    Ok((StatusCode::CREATED, Json(outcome?)))
}
