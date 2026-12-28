use std::collections::HashMap;

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use pokestone_core::{
    validate_deck, CardDatabase, CardFinish, DeckArchetype, DeckEntry, DeckError, HeroClass,
    OwnedCollection, Rarity, DECK_SIZE,
};
use pokestone_server::{
    auth::{RateLimitConfig, RegisterResponse},
    build_app_with_config,
    db::Db,
    decks::{
        load_and_validate_deck, ApiCardFinish, AutoBuildDeckResponse, CollectionResponse,
        DeckApiError, DeckCardDto, DeckErrorBody, DeckResponse, DeleteDeckResponse,
        ListDecksResponse,
    },
    gacha::{OpenPackResponse, WELCOME_PACKS_INITIAL},
    AppConfig,
};
use pokestone_server::db::DbQuery;
use pokestone_server::db_params;
use serde_json::{json, Value};
use tower::ServiceExt;

fn relaxed_config() -> AppConfig {
    AppConfig {
        rate_limit: RateLimitConfig {
            register_max: 5000,
            login_max: 5000,
            window_secs: 60,
            ..RateLimitConfig::default()
        },
        session_ttl_secs: 3600,
        ..AppConfig::default()
    }
}

async fn read_json<T: serde::de::DeserializeOwned>(resp: axum::response::Response) -> T {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("parse response JSON")
}

fn authed_request(
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", "198.51.100.77");
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    match body {
        Some(json_val) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json_val.to_string()))
            .expect("build json request"),
        None => builder.body(Body::empty()).expect("build empty request"),
    }
}

async fn register_account(
    app: &axum::Router,
    nickname: &str,
    starter_class: &str,
) -> RegisterResponse {
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/auth/register",
            None,
            Some(json!({ "nickname": nickname, "starter_class": starter_class })),
        ))
        .await
        .expect("register request");
    assert_eq!(resp.status(), StatusCode::CREATED);
    read_json(resp).await
}

async fn open_all_welcome_packs(app: &axum::Router, token: &str) -> Vec<OpenPackResponse> {
    let mut results = Vec::new();
    for i in 0..WELCOME_PACKS_INITIAL {
        let resp = app
            .clone()
            .oneshot(authed_request(
                Method::POST,
                "/api/gacha/open-welcome",
                Some(token),
                Some(json!({ "idempotency_key": format!("welcome-{i}") })),
            ))
            .await
            .expect("open welcome pack");
        assert_eq!(resp.status(), StatusCode::OK);
        results.push(read_json(resp).await);
    }
    results
}

async fn seed_collection(db: &Db, account_id: i64, entries: Vec<(String, i64, i64)>) {
    db.call(move |conn| {
        for (card_id, normal_count, golden_count) in entries {
            conn.execute(
                "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1700000000)
                 ON CONFLICT(account_id, card_id) DO UPDATE SET
                    normal_count = excluded.normal_count,
                    golden_count = excluded.golden_count,
                    updated_at = excluded.updated_at;",
                db_params![account_id, card_id, normal_count, golden_count],
            )?;
        }
        Ok(())
    })
    .await
    .expect("seed collection");
}

/// Builds a deterministic 30-card legal Fire deck (15 distinct Fire/Neutral non-Legendary cards x 2 Normal)
/// and returns both the deck DTOs and the SQLite seed rows.
fn build_seeded_fire_deck() -> (Vec<DeckCardDto>, Vec<(String, i64, i64)>) {
    let card_db = CardDatabase::standard_core();
    let non_leg: Vec<String> = card_db
        .class_cards(HeroClass::Fire)
        .into_iter()
        .chain(card_db.neutral_cards())
        .filter(|c| c.def.rarity != Rarity::Legendary)
        .take(15)
        .map(|c| c.def.id.clone())
        .collect();
    assert_eq!(non_leg.len(), 15);

    let mut deck = Vec::with_capacity(DECK_SIZE);
    let mut seed = Vec::with_capacity(15);
    for id in non_leg {
        deck.push(DeckCardDto {
            card_id: id.clone(),
            finish: ApiCardFinish::Normal,
        });
        deck.push(DeckCardDto {
            card_id: id.clone(),
            finish: ApiCardFinish::Normal,
        });
        seed.push((id, 2, 0));
    }
    (deck, seed)
}

#[tokio::test]
async fn unauthenticated_requests_are_rejected_with_401() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db, relaxed_config());

    let endpoints = [
        (Method::GET, "/api/collection", None),
        (Method::GET, "/api/decks", None),
        (Method::GET, "/api/decks/1", None),
        (
            Method::POST,
            "/api/decks",
            Some(json!({ "name": "Test", "hero_class": "fire", "cards": [] })),
        ),
        (
            Method::PUT,
            "/api/decks/1",
            Some(json!({ "name": "Test", "hero_class": "fire", "cards": [] })),
        ),
        (Method::DELETE, "/api/decks/1", None),
        (Method::POST, "/api/decks/auto-build", None),
        (Method::POST, "/api/decks/auto-starter", None),
    ];

    for (method, uri, body) in endpoints {
        let resp = app
            .clone()
            .oneshot(authed_request(method.clone(), uri, None, body))
            .await
            .expect("unauthenticated request");
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "expected 401 for {method} {uri}"
        );
    }
}

#[tokio::test]
async fn get_collection_returns_live_counts_currency_pity_and_quests() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db, relaxed_config());

    let reg = register_account(&app, "Red", "fire").await;

    // Fresh account: empty collection, 8 welcome packs, 0 gold, 0 pity, 2 seeded quests.
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/collection",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("get initial collection");
    assert_eq!(resp.status(), StatusCode::OK);
    let initial: CollectionResponse = read_json(resp).await;
    assert!(initial.cards.is_empty());
    assert_eq!(initial.gold, 0);
    assert_eq!(initial.welcome_packs_remaining, WELCOME_PACKS_INITIAL);
    assert_eq!(initial.pity_counter, 0);
    assert_eq!(initial.starter_class, "fire");
    assert_eq!(initial.quests.len(), 2);

    // Open all 8 welcome packs and verify GET /api/collection reflects every kept card.
    let packs = open_all_welcome_packs(&app, &reg.session_token).await;
    let last_pack = packs.last().expect("at least one pack");

    let mut expected_counts: HashMap<String, (usize, usize)> = HashMap::new();
    for pack in &packs {
        for card in &pack.cards {
            if card.is_duplicate_refund {
                continue;
            }
            let entry = expected_counts.entry(card.card_id.clone()).or_insert((0, 0));
            match card.finish {
                CardFinish::Normal => entry.0 += 1,
                CardFinish::Golden => entry.1 += 1,
            }
        }
    }

    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/collection",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("get post-pack collection");
    assert_eq!(resp.status(), StatusCode::OK);
    let updated: CollectionResponse = read_json(resp).await;
    assert_eq!(updated.welcome_packs_remaining, 0);
    assert_eq!(updated.gold, last_pack.gold_balance);
    assert_eq!(updated.pity_counter, last_pack.pity_counter);
    assert_eq!(updated.starter_class, "fire");
    assert_eq!(updated.quests.len(), 2);

    let actual_counts: HashMap<String, (usize, usize)> = updated
        .cards
        .iter()
        .map(|c| (c.card_id.clone(), (c.normal_count, c.golden_count)))
        .collect();
    assert_eq!(actual_counts, expected_counts);
}

#[tokio::test]
async fn auto_starter_requires_owned_cards_and_builds_legal_deck_after_welcome_packs() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "Misty", "water").await;

    // Before opening welcome packs -> 400 InsufficientCollection.
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-starter",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("auto-starter empty collection");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "InsufficientCollection");

    // Open all 8 welcome packs -> guaranteed >= 30 legal slots for water.
    open_all_welcome_packs(&app, &reg.session_token).await;

    // Empty body auto-starter uses account's starter_class.
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-starter",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("auto-starter after packs");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let deck: DeckResponse = read_json(resp).await;
    assert_eq!(deck.hero_class, "water");
    assert_eq!(deck.name, "Water Starter Deck");
    assert_eq!(deck.cards.len(), DECK_SIZE);

    // Verify deck passes pokestone_core::validate_deck against live GET /api/collection.
    let coll_resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/collection",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("fetch collection");
    let coll: CollectionResponse = read_json(coll_resp).await;
    let mut owned = OwnedCollection::new();
    for c in &coll.cards {
        if c.normal_count > 0 {
            owned.set(c.card_id.clone(), CardFinish::Normal, c.normal_count);
        }
        if c.golden_count > 0 {
            owned.set(c.card_id.clone(), CardFinish::Golden, c.golden_count);
        }
    }
    let core_entries: Vec<DeckEntry> = deck.cards.iter().map(DeckEntry::from).collect();
    validate_deck(HeroClass::Water, &core_entries, &owned)
        .expect("auto-starter deck must be 100% legal");

    // Also test explicit custom name & hero_class payload.
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-starter",
            Some(&reg.session_token),
            Some(json!({ "hero_class": "water", "name": "Cerulean Wave" })),
        ))
        .await
        .expect("custom auto-starter");
    assert_eq!(resp.status(), StatusCode::CREATED);
    let custom_deck: DeckResponse = read_json(resp).await;
    assert_eq!(custom_deck.name, "Cerulean Wave");
    assert_eq!(custom_deck.cards.len(), DECK_SIZE);

    // Both decks should appear in GET /api/decks.
    let list_resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/decks",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("list decks");
    assert_eq!(list_resp.status(), StatusCode::OK);
    let listed: ListDecksResponse = read_json(list_resp).await;
    assert_eq!(listed.decks.len(), 2);
}

#[tokio::test]
async fn full_deck_crud_lifecycle_and_golden_finish_support() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "Blaine", "fire").await;
    let (mut deck_cards, mut seed_rows) = build_seeded_fire_deck();

    // Give the user 1 Golden copy of the first card so we can test mixed Normal + Golden.
    let first_card_id = deck_cards[0].card_id.clone();
    seed_rows[0] = (first_card_id.clone(), 1, 1);
    seed_collection(&db, reg.account.id, seed_rows).await;

    deck_cards[0].finish = ApiCardFinish::Golden;
    deck_cards[1].finish = ApiCardFinish::Normal;

    // 1. CREATE
    let create_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({
                "name": "Cinnabar Aggro",
                "hero_class": "fire",
                "cards": deck_cards
            })),
        ))
        .await
        .expect("create deck");
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created: DeckResponse = read_json(create_resp).await;
    assert_eq!(created.name, "Cinnabar Aggro");
    assert_eq!(created.hero_class, "fire");
    assert_eq!(created.cards.len(), DECK_SIZE);
    assert_eq!(created.cards[0].finish, ApiCardFinish::Golden);
    assert_eq!(created.cards[1].finish, ApiCardFinish::Normal);

    // 2. LIST & GET
    let list_resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/decks",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("list decks");
    assert_eq!(list_resp.status(), StatusCode::OK);
    let listed: ListDecksResponse = read_json(list_resp).await;
    assert_eq!(listed.decks.len(), 1);
    assert_eq!(listed.decks[0].id, created.id);

    let get_resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            &format!("/api/decks/{}", created.id),
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("get deck");
    assert_eq!(get_resp.status(), StatusCode::OK);
    let fetched: DeckResponse = read_json(get_resp).await;
    assert_eq!(fetched, created);

    // 3. UPDATE (swap order and rename, also verify PascalCase finish alias works)
    let mut updated_cards_json: Vec<Value> = deck_cards
        .iter()
        .map(|c| {
            json!({
                "card_id": c.card_id,
                "finish": match c.finish {
                    ApiCardFinish::Normal => "Normal",
                    ApiCardFinish::Golden => "Golden",
                }
            })
        })
        .collect();
    updated_cards_json.reverse();

    let update_resp = app
        .clone()
        .oneshot(authed_request(
            Method::PUT,
            &format!("/api/decks/{}", created.id),
            Some(&reg.session_token),
            Some(json!({
                "name": "Cinnabar Burn v2",
                "hero_class": "Fire",
                "cards": updated_cards_json
            })),
        ))
        .await
        .expect("update deck");
    assert_eq!(update_resp.status(), StatusCode::OK);
    let updated: DeckResponse = read_json(update_resp).await;
    assert_eq!(updated.id, created.id);
    assert_eq!(updated.name, "Cinnabar Burn v2");
    assert_eq!(updated.hero_class, "fire");
    assert_eq!(updated.cards.len(), DECK_SIZE);
    assert_eq!(updated.cards.last().unwrap().card_id, first_card_id);
    assert_eq!(updated.cards.last().unwrap().finish, ApiCardFinish::Golden);

    // 4. DELETE
    let del_resp = app
        .clone()
        .oneshot(authed_request(
            Method::DELETE,
            &format!("/api/decks/{}", created.id),
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("delete deck");
    assert_eq!(del_resp.status(), StatusCode::OK);
    let deleted: DeleteDeckResponse = read_json(del_resp).await;
    assert!(deleted.deleted);
    assert_eq!(deleted.id, created.id);

    // 5. Verify deleted deck returns 404 and is absent from list
    let after_get = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            &format!("/api/decks/{}", created.id),
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("get deleted deck");
    assert_eq!(after_get.status(), StatusCode::NOT_FOUND);
    let not_found: DeckErrorBody = read_json(after_get).await;
    assert_eq!(not_found.error, "DeckNotFound");

    let after_list = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/decks",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("list decks after delete");
    let listed_after: ListDecksResponse = read_json(after_list).await;
    assert!(listed_after.decks.is_empty());
}

#[tokio::test]
async fn rejects_unowned_card_and_unowned_golden_finish_with_exact_error_codes() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "Brock", "fire").await;
    let (base_deck, seed_rows) = build_seeded_fire_deck();
    // User owns 2 Normal and 0 Golden of all 15 cards in `base_deck`.
    seed_collection(&db, reg.account.id, seed_rows).await;

    // Case 1: UnownedCardFinish — user owns 2 Normal, 0 Golden, but submits 1 Golden copy!
    let mut golden_cheat_deck = base_deck.clone();
    let cheated_card_id = golden_cheat_deck[0].card_id.clone();
    golden_cheat_deck[0].finish = ApiCardFinish::Golden;

    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({
                "name": "Fake Shiny Deck",
                "hero_class": "fire",
                "cards": golden_cheat_deck
            })),
        ))
        .await
        .expect("post unowned golden finish");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "UnownedCardFinish");
    assert_eq!(
        err.detail,
        Some(DeckError::UnownedCardFinish {
            card_id: cheated_card_id,
            finish: CardFinish::Golden,
            needed: 1,
            owned: 0,
        })
    );

    // Case 2: UnownedCard — submit a Fire/Neutral card not owned at all (0 Normal, 0 Golden).
    let card_db = CardDatabase::standard_core();
    let owned_ids: std::collections::HashSet<&str> =
        base_deck.iter().map(|c| c.card_id.as_str()).collect();
    let unowned_card_id = card_db
        .neutral_cards()
        .into_iter()
        .find(|c| !owned_ids.contains(c.def.id.as_str()))
        .expect("an unowned neutral card")
        .def
        .id
        .clone();

    let mut unowned_deck = base_deck.clone();
    unowned_deck[0] = DeckCardDto {
        card_id: unowned_card_id.clone(),
        finish: ApiCardFinish::Normal,
    };

    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({
                "name": "Unowned Card Deck",
                "hero_class": "fire",
                "cards": unowned_deck
            })),
        ))
        .await
        .expect("post unowned card");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "UnownedCard");
    assert_eq!(
        err.detail,
        Some(DeckError::UnownedCard {
            card_id: unowned_card_id
        })
    );

    // Case 3: PUT update with UnownedCardFinish rejects and preserves existing valid deck!
    let create_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({
                "name": "Legit Fire",
                "hero_class": "fire",
                "cards": base_deck
            })),
        ))
        .await
        .expect("create legit deck");
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let saved: DeckResponse = read_json(create_resp).await;

    let bad_put = app
        .clone()
        .oneshot(authed_request(
            Method::PUT,
            &format!("/api/decks/{}", saved.id),
            Some(&reg.session_token),
            Some(json!({
                "name": "Tampered Fire",
                "hero_class": "fire",
                "cards": golden_cheat_deck
            })),
        ))
        .await
        .expect("put unowned golden finish");
    assert_eq!(bad_put.status(), StatusCode::BAD_REQUEST);
    let put_err: DeckErrorBody = read_json(bad_put).await;
    assert_eq!(put_err.error, "UnownedCardFinish");

    // Original deck must be completely unchanged.
    let check_resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            &format!("/api/decks/{}", saved.id),
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("verify deck unchanged");
    let unchanged: DeckResponse = read_json(check_resp).await;
    assert_eq!(unchanged.name, "Legit Fire");
    assert_eq!(unchanged.cards, base_deck);
}

#[tokio::test]
async fn rejects_copy_limit_exceeded_wrong_size_cross_class_and_invalid_cards() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "Lance", "fire").await;
    let (base_deck, mut seed_rows) = build_seeded_fire_deck();

    let card_db = CardDatabase::standard_core();
    let fire_legendary = card_db
        .class_cards(HeroClass::Fire)
        .into_iter()
        .find(|c| c.def.rarity == Rarity::Legendary)
        .expect("fire legendary")
        .def
        .id
        .clone();
    let water_card = card_db
        .class_cards(HeroClass::Water)
        .into_iter()
        .next()
        .expect("water card")
        .def
        .id
        .clone();

    // Own 2 Normal + 2 Golden of card[0], 1 Normal + 1 Golden of fire_legendary, and 2 Normal of water_card.
    seed_rows[0].2 = 2;
    seed_rows.push((fire_legendary.clone(), 1, 1));
    seed_rows.push((water_card.clone(), 2, 0));
    seed_collection(&db, reg.account.id, seed_rows).await;

    // 1. CopyLimitExceeded: 2 Normal + 1 Golden of a non-Legendary card (total 3 > 2).
    let mut three_copies = base_deck.clone();
    three_copies[2] = DeckCardDto {
        card_id: base_deck[0].card_id.clone(),
        finish: ApiCardFinish::Golden,
    };
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "Too Many Copies", "hero_class": "fire", "cards": three_copies })),
        ))
        .await
        .expect("post 3 copies");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "CopyLimitExceeded");

    // 2. CopyLimitExceeded: 1 Normal + 1 Golden of a Legendary card (total 2 > 1).
    let mut two_legendaries = base_deck.clone();
    two_legendaries[0] = DeckCardDto {
        card_id: fire_legendary.clone(),
        finish: ApiCardFinish::Normal,
    };
    two_legendaries[1] = DeckCardDto {
        card_id: fire_legendary.clone(),
        finish: ApiCardFinish::Golden,
    };
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "Double Legendary", "hero_class": "fire", "cards": two_legendaries })),
        ))
        .await
        .expect("post 2 legendaries");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "CopyLimitExceeded");

    // 3. WrongDeckSize (29 cards).
    let short_deck = base_deck[..29].to_vec();
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "Short Deck", "hero_class": "fire", "cards": short_deck })),
        ))
        .await
        .expect("post 29 cards");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "WrongDeckSize");

    // 4. CrossClassCard (Water card in Fire deck, even though owned).
    let mut cross_class = base_deck.clone();
    cross_class[0] = DeckCardDto {
        card_id: water_card,
        finish: ApiCardFinish::Normal,
    };
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "Cross Class", "hero_class": "fire", "cards": cross_class })),
        ))
        .await
        .expect("post cross class");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "CrossClassCard");

    // 5. UnknownCard.
    let mut unknown = base_deck.clone();
    unknown[0] = DeckCardDto {
        card_id: "missingno_999".to_string(),
        finish: ApiCardFinish::Normal,
    };
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "Unknown", "hero_class": "fire", "cards": unknown })),
        ))
        .await
        .expect("post unknown card");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "UnknownCard");

    // 6. NonCollectibleCard (token card).
    let token_id = card_db
        .token_cards()
        .next()
        .expect("at least one token card")
        .def
        .id
        .clone();
    let mut token_deck = base_deck.clone();
    token_deck[0] = DeckCardDto {
        card_id: token_id,
        finish: ApiCardFinish::Normal,
    };
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "Token Deck", "hero_class": "fire", "cards": token_deck })),
        ))
        .await
        .expect("post token card");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "NonCollectibleCard");

    // 7. InvalidHeroClass and InvalidDeckName.
    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "Bad Class", "hero_class": "dragon", "cards": base_deck })),
        ))
        .await
        .expect("post invalid class");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "InvalidHeroClass");

    let resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&reg.session_token),
            Some(json!({ "name": "   ", "hero_class": "fire", "cards": base_deck })),
        ))
        .await
        .expect("post blank name");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(resp).await;
    assert_eq!(err.error, "InvalidDeckName");
}

#[tokio::test]
async fn cross_user_deck_access_is_rejected_with_403_and_isolated() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let alice = register_account(&app, "Alice", "fire").await;
    let bob = register_account(&app, "Bob", "fire").await;

    let (deck_cards, seed_rows) = build_seeded_fire_deck();
    seed_collection(&db, alice.account.id, seed_rows.clone()).await;
    seed_collection(&db, bob.account.id, seed_rows).await;

    let create_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&alice.session_token),
            Some(json!({ "name": "Alice Private Deck", "hero_class": "fire", "cards": deck_cards })),
        ))
        .await
        .expect("alice create deck");
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let alice_deck: DeckResponse = read_json(create_resp).await;

    // Bob's GET /api/decks does NOT include Alice's deck.
    let bob_list = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/decks",
            Some(&bob.session_token),
            None,
        ))
        .await
        .expect("bob list decks");
    assert_eq!(bob_list.status(), StatusCode::OK);
    let bob_decks: ListDecksResponse = read_json(bob_list).await;
    assert!(bob_decks.decks.is_empty());

    // Bob GET /api/decks/{alice_id} -> 403 DeckForbidden.
    let bob_get = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            &format!("/api/decks/{}", alice_deck.id),
            Some(&bob.session_token),
            None,
        ))
        .await
        .expect("bob get alice deck");
    assert_eq!(bob_get.status(), StatusCode::FORBIDDEN);
    let err: DeckErrorBody = read_json(bob_get).await;
    assert_eq!(err.error, "DeckForbidden");

    // Bob PUT /api/decks/{alice_id} -> 403 DeckForbidden.
    let bob_put = app
        .clone()
        .oneshot(authed_request(
            Method::PUT,
            &format!("/api/decks/{}", alice_deck.id),
            Some(&bob.session_token),
            Some(json!({ "name": "Hijacked", "hero_class": "fire", "cards": deck_cards })),
        ))
        .await
        .expect("bob put alice deck");
    assert_eq!(bob_put.status(), StatusCode::FORBIDDEN);
    let err: DeckErrorBody = read_json(bob_put).await;
    assert_eq!(err.error, "DeckForbidden");

    // Bob DELETE /api/decks/{alice_id} -> 403 DeckForbidden.
    let bob_del = app
        .clone()
        .oneshot(authed_request(
            Method::DELETE,
            &format!("/api/decks/{}", alice_deck.id),
            Some(&bob.session_token),
            None,
        ))
        .await
        .expect("bob delete alice deck");
    assert_eq!(bob_del.status(), StatusCode::FORBIDDEN);
    let err: DeckErrorBody = read_json(bob_del).await;
    assert_eq!(err.error, "DeckForbidden");

    // Alice's deck is still intact.
    let alice_get = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            &format!("/api/decks/{}", alice_deck.id),
            Some(&alice.session_token),
            None,
        ))
        .await
        .expect("alice get own deck");
    assert_eq!(alice_get.status(), StatusCode::OK);
    let intact: DeckResponse = read_json(alice_get).await;
    assert_eq!(intact.name, "Alice Private Deck");
}

#[tokio::test]
async fn load_and_validate_deck_revalidates_live_ownership_for_match_entry() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let alice = register_account(&app, "Cynthia", "fire").await;
    let bob = register_account(&app, "Steven", "fire").await;

    let (mut deck_cards, mut seed_rows) = build_seeded_fire_deck();
    let golden_card_id = deck_cards[0].card_id.clone();
    seed_rows[0] = (golden_card_id.clone(), 1, 1);
    seed_collection(&db, alice.account.id, seed_rows).await;

    deck_cards[0].finish = ApiCardFinish::Golden;
    deck_cards[1].finish = ApiCardFinish::Normal;

    let create_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks",
            Some(&alice.session_token),
            Some(json!({ "name": "Champion Fire", "hero_class": "fire", "cards": deck_cards })),
        ))
        .await
        .expect("create champion deck");
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created: DeckResponse = read_json(create_resp).await;

    // 1. Valid match entry succeeds.
    let validated = load_and_validate_deck(&db, alice.account.id, created.id)
        .await
        .expect("valid owned deck passes match entry");
    assert_eq!(validated.id, created.id);
    assert_eq!(validated.hero_class, HeroClass::Fire);
    assert_eq!(validated.cards.len(), DECK_SIZE);
    assert_eq!(validated.cards[0].finish, CardFinish::Golden);

    // 2. Another account cannot enter a match with Alice's deck.
    let forbidden = load_and_validate_deck(&db, bob.account.id, created.id).await;
    assert!(matches!(forbidden, Err(DeckApiError::DeckForbidden)));

    // 3. Nonexistent deck ID returns DeckNotFound.
    let missing = load_and_validate_deck(&db, alice.account.id, 999_999).await;
    assert!(matches!(missing, Err(DeckApiError::DeckNotFound)));

    // 4. Live SQLite re-validation: revoke Alice's Golden copy in DB and verify match entry rejects!
    let revoked_id = golden_card_id.clone();
    let alice_id = alice.account.id;
    db.call(move |conn| {
        conn.execute(
            "UPDATE collection SET golden_count = 0 WHERE account_id = ?1 AND card_id = ?2;",
            db_params![alice_id, revoked_id],
        )?;
        Ok(())
    })
    .await
    .expect("revoke golden copy");

    let revoked = load_and_validate_deck(&db, alice.account.id, created.id).await;
    assert!(
        matches!(
            revoked,
            Err(DeckApiError::Validation(DeckError::UnownedCardFinish {
                ref card_id,
                finish: CardFinish::Golden,
                needed: 1,
                owned: 0,
            })) if card_id == &golden_card_id
        ),
        "expected UnownedCardFinish after live ownership revocation, got {revoked:?}"
    );
}

#[tokio::test]
async fn auto_build_supports_archetypes_locked_cards_seed_variations_and_does_not_persist() {
    let db = Db::open_in_memory().expect("in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "Sabrina", "esper").await;

    // 1. Empty collection -> 400 InsufficientCollection
    let empty_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-build",
            Some(&reg.session_token),
            Some(json!({ "hero_class": "esper", "archetype": "auto" })),
        ))
        .await
        .expect("auto-build empty");
    assert_eq!(empty_resp.status(), StatusCode::BAD_REQUEST);
    let err: DeckErrorBody = read_json(empty_resp).await;
    assert_eq!(err.error, "InsufficientCollection");

    // Seed full Esper + Neutral playset with Golden Mew & Golden Alakazam.
    let card_db = CardDatabase::standard_core();
    let mut seed_rows = Vec::new();
    let mut owned = OwnedCollection::new();
    for card in card_db
        .class_cards(HeroClass::Esper)
        .into_iter()
        .chain(card_db.neutral_cards())
    {
        let cap = card.def.rarity.max_copies_in_deck();
        let (n, g) = if card.def.id == "esper_14" {
            (0usize, 1usize) // 1 Golden Mew
        } else if card.def.id == "esper_11" {
            (1usize, 1usize) // 1 Normal + 1 Golden Alakazam
        } else {
            (cap, 0usize)
        };
        if n > 0 {
            owned.set(card.def.id.clone(), CardFinish::Normal, n);
        }
        if g > 0 {
            owned.set(card.def.id.clone(), CardFinish::Golden, g);
        }
        seed_rows.push((card.def.id.clone(), n as i64, g as i64));
    }
    seed_collection(&db, reg.account.id, seed_rows).await;

    // 2. Preview Aggro vs Control: both legal, Control avg cost > Aggro avg cost, ZERO DB rows created!
    let aggro_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-build",
            Some(&reg.session_token),
            Some(json!({ "hero_class": "esper", "archetype": "aggro" })),
        ))
        .await
        .expect("auto-build aggro");
    assert_eq!(aggro_resp.status(), StatusCode::OK);
    let aggro: AutoBuildDeckResponse = read_json(aggro_resp).await;
    assert_eq!(aggro.hero_class, "esper");
    assert_eq!(aggro.cards.len(), DECK_SIZE);
    assert_eq!(aggro.summary.resolved_archetype, DeckArchetype::Aggro);
    let aggro_entries: Vec<DeckEntry> = aggro.cards.iter().map(DeckEntry::from).collect();
    validate_deck(HeroClass::Esper, &aggro_entries, &owned).expect("aggro legal");

    let ctrl_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-build",
            Some(&reg.session_token),
            Some(json!({ "hero_class": "esper", "archetype": "control" })),
        ))
        .await
        .expect("auto-build control");
    assert_eq!(ctrl_resp.status(), StatusCode::OK);
    let ctrl: AutoBuildDeckResponse = read_json(ctrl_resp).await;
    assert_eq!(ctrl.summary.resolved_archetype, DeckArchetype::Control);
    assert!(
        ctrl.summary.average_cost > aggro.summary.average_cost,
        "control avg cost ({}) should exceed aggro ({})",
        ctrl.summary.average_cost,
        aggro.summary.average_cost
    );

    // Non-destructive preview invariant: GET /api/decks must still be empty!
    let list_resp = app
        .clone()
        .oneshot(authed_request(
            Method::GET,
            "/api/decks",
            Some(&reg.session_token),
            None,
        ))
        .await
        .expect("list decks");
    let listed: ListDecksResponse = read_json(list_resp).await;
    assert!(
        listed.decks.is_empty(),
        "auto-build preview must not persist decks automatically"
    );

    // 3. Partial deck completion with locked_cards preserves exact finishes & cards
    let locked = vec![
        DeckCardDto {
            card_id: "esper_14".to_string(),
            finish: ApiCardFinish::Golden,
        },
        DeckCardDto {
            card_id: "esper_11".to_string(),
            finish: ApiCardFinish::Golden,
        },
        DeckCardDto {
            card_id: "esper_01".to_string(),
            finish: ApiCardFinish::Normal,
        },
    ];
    let fill_resp = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-build",
            Some(&reg.session_token),
            Some(json!({
                "hero_class": "esper",
                "archetype": "auto",
                "locked_cards": locked,
                "seed": 3
            })),
        ))
        .await
        .expect("auto-build locked fill");
    assert_eq!(fill_resp.status(), StatusCode::OK);
    let filled: AutoBuildDeckResponse = read_json(fill_resp).await;
    assert_eq!(filled.cards.len(), DECK_SIZE);
    for req_card in &locked {
        assert!(
            filled.cards.contains(req_card),
            "locked card {req_card:?} must remain in completed deck"
        );
    }
    let filled_entries: Vec<DeckEntry> = filled.cards.iter().map(DeckEntry::from).collect();
    validate_deck(HeroClass::Esper, &filled_entries, &owned).expect("completed deck legal");

    // 4. Invalid locked card (cross-class) -> 400 CrossClassCard
    let bad_locked = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-build",
            Some(&reg.session_token),
            Some(json!({
                "hero_class": "esper",
                "locked_cards": [{ "card_id": "fire_01", "finish": "normal" }]
            })),
        ))
        .await
        .expect("auto-build cross-class locked");
    assert_eq!(bad_locked.status(), StatusCode::BAD_REQUEST);
    let bad_err: DeckErrorBody = read_json(bad_locked).await;
    assert_eq!(bad_err.error, "CrossClassCard");

    // 5. Invalid archetype string -> 400 InvalidRequestBody
    let bad_arch = app
        .clone()
        .oneshot(authed_request(
            Method::POST,
            "/api/decks/auto-build",
            Some(&reg.session_token),
            Some(json!({ "hero_class": "esper", "archetype": "combo_wombo" })),
        ))
        .await
        .expect("auto-build invalid archetype");
    assert_eq!(bad_arch.status(), StatusCode::BAD_REQUEST);
    let arch_err: DeckErrorBody = read_json(bad_arch).await;
    assert_eq!(arch_err.error, "InvalidRequestBody");
}
