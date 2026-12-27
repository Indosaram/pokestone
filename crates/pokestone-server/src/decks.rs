//! Owned collection API, 30-card deck CRUD, auto-starter deck builder, and
//! authoritative server-side ownership validation for `pokestone-server`.
//!
//! Security & integrity invariants:
//! - Every deck save, update, auto-starter build, and pre-match load validates
//!   against BOTH `pokestone_core::validate_deck` AND live SQLite owned Normal/Golden
//!   quantities inside an authoritative DB transaction.
//! - Users can only view, modify, delete, or enter matches with their own decks.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use pokestone_core::{validate_deck, CardFinish, DeckEntry, DeckError, HeroClass};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::auth::{authenticate_bearer, AuthError};
use crate::db::Db;
use crate::economy::{ensure_daily_quests, list_active_quests, QuestSummary};
use crate::gacha::{
    build_legal_starter_deck, hero_class_to_starter_slug, load_owned_collection,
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

/// Response payload for `GET /api/collection`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionResponse {
    pub cards: Vec<CollectionCardItem>,
    pub gold: i64,
    pub welcome_packs_remaining: i64,
    pub pity_counter: i64,
    pub starter_class: String,
    pub quests: Vec<QuestSummary>,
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
                        "Owned collection does not have 30 legal cards for this hero class yet."
                            .to_string(),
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

fn load_collection_items(
    conn: &Connection,
    account_id: i64,
) -> Result<Vec<CollectionCardItem>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT card_id, normal_count, golden_count
         FROM collection
         WHERE account_id = ?1 AND (normal_count > 0 OR golden_count > 0)
         ORDER BY card_id ASC;",
    )?;
    let rows = stmt.query_map(params![account_id], |row| {
        Ok(CollectionCardItem {
            card_id: row.get(0)?,
            normal_count: row.get::<_, i64>(1)?.max(0) as usize,
            golden_count: row.get::<_, i64>(2)?.max(0) as usize,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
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
                    params![deck_id],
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
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            ensure_daily_quests(&tx, account_id, now)?;

            let (gold, welcome_packs_remaining, pity_counter, starter_class): (
                i64,
                i64,
                i64,
                String,
            ) = tx.query_row(
                "SELECT gold, welcome_packs_remaining, pity_counter, starter_class
                 FROM accounts
                 WHERE id = ?1;",
                params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
            let cards = load_collection_items(&tx, account_id)?;
            let quests = list_active_quests(&tx, account_id)?;
            tx.commit()?;

            Ok(CollectionResponse {
                cards,
                gold,
                welcome_packs_remaining,
                pity_counter,
                starter_class,
                quests,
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
            let mut stmt = conn.prepare(
                "SELECT id, name, hero_class, cards_json, created_at, updated_at
                 FROM decks
                 WHERE account_id = ?1
                 ORDER BY updated_at DESC, id DESC;",
            )?;
            let rows = stmt.query_map(params![account_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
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
                    params![deck_id],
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

    let outcome = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let owned = load_owned_collection(&tx, account_id)?;
            if let Err(err) = validate_deck(hero_class, &deck_entries, &owned) {
                tx.commit()?;
                return Ok(Err(DeckApiError::Validation(err)));
            }

            tx.execute(
                "INSERT INTO decks (account_id, name, hero_class, cards_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5);",
                params![account_id, name, hero_class_slug, cards_json, now],
            )?;
            let deck_id = tx.last_insert_rowid();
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
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

            let existing: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT account_id, created_at FROM decks WHERE id = ?1;",
                    params![deck_id],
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
                params![name, hero_class_slug, cards_json, now, deck_id, account_id],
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
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

            let owner_id: Option<i64> = tx
                .query_row(
                    "SELECT account_id FROM decks WHERE id = ?1;",
                    params![deck_id],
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
                params![deck_id, account_id],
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

    let name = match req.name {
        Some(raw) => validate_deck_name(&raw).ok_or(DeckApiError::InvalidDeckName)?,
        None => format!("{} Starter Deck", hero_class_display_name(hero_class)),
    };
    let now = unix_now_secs();

    let outcome = state
        .db
        .call(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let owned = load_owned_collection(&tx, account_id)?;

            let Some(deck_entries) = build_legal_starter_deck(hero_class, &owned) else {
                tx.commit()?;
                return Ok(Err(DeckApiError::InsufficientCollection));
            };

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

            tx.execute(
                "INSERT INTO decks (account_id, name, hero_class, cards_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5);",
                params![account_id, name, hero_class_slug, cards_json, now],
            )?;
            let deck_id = tx.last_insert_rowid();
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
