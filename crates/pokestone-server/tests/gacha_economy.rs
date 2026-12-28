use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use pokestone_core::{validate_deck, CardDatabase, CardFinish, Rarity, DECK_SIZE};
use pokestone_server::{
    auth::{RateLimitConfig, RegisterResponse, VALID_STARTER_CLASSES},
    build_app_with_config,
    db::{Db, DbQuery},
    db_params,
    economy::{
        settle_match_reward, EconomyStatusResponse, MatchMode, AI_LOSS_GOLD, AI_WIN_GOLD,
        DAILY_QUEST_REWARD_GOLD, PVP_LOSS_GOLD, PVP_WIN_GOLD,
    },
    gacha::{
        build_legal_starter_deck, duplicate_refund_gold, grant_class_pack_ticket,
        load_owned_collection, open_pack_for_account, starter_class_to_hero_class, GachaError,
        OpenBulkPacksResponse, OpenPackResponse, PackType, BASE_PACK_DUST, CARDS_PER_PACK,
        CLASS_PACK_COST_GOLD, LEGENDARY_PITY_THRESHOLD, MAX_BULK_OPEN_PACKS, PACK_COST_GOLD,
        WELCOME_PACKS_INITIAL,
    },
    AppConfig,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use tokio::sync::Barrier;
use tower::ServiceExt;

fn unique_temp_db_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let pid = std::process::id();
    std::env::temp_dir().join(format!("pokestone_gacha_{label}_{pid}_{nanos}.sqlite3"))
}

struct TempDbGuard {
    path: PathBuf,
}

impl TempDbGuard {
    fn new(label: &str) -> Self {
        Self {
            path: unique_temp_db_path(label),
        }
    }
}

impl Drop for TempDbGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let wal = PathBuf::from(format!("{}-wal", self.path.display()));
        let shm = PathBuf::from(format!("{}-shm", self.path.display()));
        let _ = std::fs::remove_file(wal);
        let _ = std::fs::remove_file(shm);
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

fn post_json(uri: &str, body: Value, bearer: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", "198.51.100.42");
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    builder
        .body(Body::from(body.to_string()))
        .expect("build POST request")
}

fn get_authed(uri: &str, bearer: &str) -> Request<Body> {
    Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .body(Body::empty())
        .expect("build GET request")
}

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

async fn register_account(app: &axum::Router, nickname: &str, starter_class: &str) -> RegisterResponse {
    let resp = app
        .clone()
        .oneshot(post_json(
            "/api/auth/register",
            json!({ "nickname": nickname, "starter_class": starter_class }),
            None,
        ))
        .await
        .expect("register request");
    assert_eq!(resp.status(), StatusCode::CREATED);
    read_json(resp).await
}

/// (a) 1,000-account starter fuzz:
/// 100% of 1,000 simulated new accounts across all 9 starter classes opening their 8 welcome packs
/// MUST be able to assemble a legal 30-card deck passing `pokestone_core::validate_deck`.
#[tokio::test]
async fn starter_1000_account_fuzz_guarantees_legal_30_card_deck_across_all_9_classes() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    // First verify both HTTP welcome pack endpoints work end-to-end on a fresh account.
    let http_reg = register_account(&app, "RedHTTP", "fire").await;
    assert_eq!(http_reg.account.welcome_packs_remaining, WELCOME_PACKS_INITIAL);

    let r1 = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open",
            json!({ "pack_type": "welcome", "idempotency_key": "http-welcome-1" }),
            Some(&http_reg.session_token),
        ))
        .await
        .expect("open welcome via /api/gacha/open");
    assert_eq!(r1.status(), StatusCode::OK);
    let p1: OpenPackResponse = read_json(r1).await;
    assert_eq!(p1.pack_type, PackType::Welcome);
    assert_eq!(p1.cards.len(), CARDS_PER_PACK);
    assert_eq!(p1.gold_spent, 0);
    assert_eq!(p1.welcome_packs_remaining, 7);

    let r2 = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-welcome",
            json!({ "idempotency_key": "http-welcome-2" }),
            Some(&http_reg.session_token),
        ))
        .await
        .expect("open welcome via /api/gacha/open-welcome");
    assert_eq!(r2.status(), StatusCode::OK);
    let p2: OpenPackResponse = read_json(r2).await;
    assert_eq!(p2.pack_type, PackType::Welcome);
    assert_eq!(p2.welcome_packs_remaining, 6);

    // Now fuzz 1,000 fresh accounts across all 9 starter classes.
    const TOTAL_ACCOUNTS: usize = 1000;
    let mut verified_accounts = 0usize;

    for i in 0..TOTAL_ACCOUNTS {
        let starter_slug = VALID_STARTER_CLASSES[i % VALID_STARTER_CLASSES.len()];
        let hero_class =
            starter_class_to_hero_class(starter_slug).expect("valid hero class mapping");

        let public_id = format!("{i:012x}");
        let nickname = format!("Trainer{i}");
        let slug_owned = starter_slug.to_string();

        let account_id: i64 = db
            .call(move |conn| {
                conn.query_row(
                    "INSERT INTO accounts (
                        public_id, nickname, starter_class, salt, secret_hash,
                        gold, welcome_packs_remaining, pity_counter, created_at
                    ) VALUES (?1, ?2, ?3, '00', '00', 0, 8, 0, 1700000000)
                    RETURNING id;",
                    db_params![public_id, nickname, slug_owned],
                    |r| r.get::<i64>(0),
                )
            })
            .await
            .expect("insert simulated account");

        for pack_idx in 0..WELCOME_PACKS_INITIAL {
            let res = open_pack_for_account(
                &db,
                account_id,
                PackType::Welcome,
                format!("fuzz-{i}-welcome-{pack_idx}"),
            )
            .await
            .expect("open welcome pack");

            assert_eq!(res.cards.len(), CARDS_PER_PACK);
            assert_eq!(res.gold_spent, 0);
            assert_eq!(
                res.welcome_packs_remaining,
                WELCOME_PACKS_INITIAL - 1 - pack_idx
            );
            // Every pack guarantees at least 1 Rare+.
            assert!(
                res.cards.iter().any(|c| c.rarity != Rarity::Common),
                "welcome pack lacked Rare+ guarantee"
            );
            // Every welcome card must belong to starter class or Neutral.
            for card in &res.cards {
                assert!(
                    card.class.is_none() || card.class == Some(hero_class),
                    "welcome pack pulled cross-class card {:?} for {:?}",
                    card.class,
                    hero_class
                );
            }
        }

        // 9th welcome pack must be rejected.
        let ninth = open_pack_for_account(
            &db,
            account_id,
            PackType::Welcome,
            format!("fuzz-{i}-welcome-extra"),
        )
        .await;
        assert!(matches!(ninth, Err(GachaError::NoWelcomePacksRemaining)));

        // Assemble a 30-card deck from owned collection and verify with pokestone_core::validate_deck.
        let owned = db
            .call(move |conn| load_owned_collection(conn, account_id))
            .await
            .expect("load owned collection");
        let deck = build_legal_starter_deck(hero_class, &owned).unwrap_or_else(|| {
            panic!("account {i} ({starter_slug}) failed to assemble 30 legal cards after 8 welcome packs")
        });
        assert_eq!(deck.len(), DECK_SIZE);
        validate_deck(hero_class, &deck, &owned).unwrap_or_else(|err| {
            panic!("account {i} ({starter_slug}) failed validate_deck: {err}")
        });

        verified_accounts += 1;
    }

    assert_eq!(verified_accounts, TOTAL_ACCOUNTS);
}

/// (b) 10-way Concurrency test:
/// 10 concurrent tokio tasks firing `POST /api/gacha/open` (standard, 10 different idempotency keys)
/// against a 100G account result in exact 1 debit + 9 insufficient-funds rejections,
/// net debit == 100, and total packs opened == 1.
#[tokio::test]
async fn ten_way_concurrent_standard_pack_open_allows_exact_one_debit_and_nine_rejections() {
    let guard = TempDbGuard::new("concurrency_10way");
    let db = Db::open_file(&guard.path).expect("open file-backed WAL db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "ConcurrentRed", "electric").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Fund account with exact 100 gold.
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET gold = 100 WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .expect("fund 100 gold");

    let barrier = Arc::new(Barrier::new(10));
    let mut handles = Vec::with_capacity(10);

    for idx in 0..10 {
        let app_clone = app.clone();
        let token_clone = token.clone();
        let barrier_clone = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            barrier_clone.wait().await;
            let resp = app_clone
                .oneshot(post_json(
                    "/api/gacha/open",
                    json!({
                        "pack_type": "standard",
                        "idempotency_key": format!("concurrent-key-{idx}")
                    }),
                    Some(&token_clone),
                ))
                .await
                .expect("execute concurrent pack open");
            let status = resp.status();
            let body_bytes = resp
                .into_body()
                .collect()
                .await
                .expect("read body")
                .to_bytes();
            let body: Value = serde_json::from_slice(&body_bytes).expect("parse json");
            (status, body)
        }));
    }

    let mut successes = Vec::new();
    let mut rejections = Vec::new();

    for handle in handles {
        let (status, body) = handle.await.expect("join task");
        if status == StatusCode::OK {
            let parsed: OpenPackResponse =
                serde_json::from_value(body).expect("parse OpenPackResponse");
            successes.push(parsed);
        } else {
            rejections.push((status, body));
        }
    }

    assert_eq!(successes.len(), 1, "expected exact 1 successful pack open");
    assert_eq!(rejections.len(), 9, "expected exact 9 insufficient-gold rejections");

    for (status, body) in &rejections {
        assert_eq!(*status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "insufficient_gold");
    }

    let winner = &successes[0];
    assert_eq!(winner.gold_spent, PACK_COST_GOLD);
    assert_eq!(winner.cards.len(), CARDS_PER_PACK);
    assert!(!winner.idempotent_replay);

    // Verify DB state directly via raw connection: exact 1 pack opened and exact net debit == 100.
    let raw = Connection::open(&guard.path).expect("open raw sqlite connection");
    let packs_opened: i64 = raw
        .query_row(
            "SELECT COUNT(*) FROM pack_openings WHERE account_id = ?1;",
            params![account_id],
            |row| row.get(0),
        )
        .expect("count pack_openings");
    assert_eq!(packs_opened, 1);

    let final_gold: i64 = raw
        .query_row(
            "SELECT gold FROM accounts WHERE id = ?1;",
            params![account_id],
            |row| row.get(0),
        )
        .expect("query final gold");
    // Final gold equals 0 plus any rare intra-pack excess duplicate refund (net debit == 100).
    assert_eq!(final_gold, winner.gold_refunded);
    assert_eq!(100 - final_gold + winner.gold_refunded, PACK_COST_GOLD);
}

/// (c) Duplicate `idempotency_key` replays cached pack with zero second debit.
#[tokio::test]
async fn duplicate_idempotency_key_replays_cached_pack_without_second_debit() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "IdemTrainer", "water").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET gold = 250 WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .expect("fund 250 gold");

    // First standard open.
    let r1 = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open",
            json!({ "pack_type": "standard", "idempotency_key": "same-key-001" }),
            Some(&token),
        ))
        .await
        .expect("first open");
    assert_eq!(r1.status(), StatusCode::OK);
    let p1: OpenPackResponse = read_json(r1).await;
    assert!(!p1.idempotent_replay);
    assert_eq!(p1.gold_spent, 100);
    assert_eq!(p1.gold_balance, 150 + p1.gold_refunded);

    // Duplicate standard open with same key -> exact replay, zero second debit.
    let r2 = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open",
            json!({ "pack_type": "standard", "idempotency_key": "same-key-001" }),
            Some(&token),
        ))
        .await
        .expect("second open with same key");
    assert_eq!(r2.status(), StatusCode::OK);
    let p2: OpenPackResponse = read_json(r2).await;
    assert!(p2.idempotent_replay);
    assert_eq!(p2.cards, p1.cards);
    assert_eq!(p2.gold_spent, p1.gold_spent);
    assert_eq!(p2.gold_refunded, p1.gold_refunded);
    assert_eq!(p2.gold_balance, p1.gold_balance);
    assert_eq!(p2.pity_counter, p1.pity_counter);

    // Also verify welcome pack idempotency does not decrement welcome_packs_remaining twice.
    let w1 = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-welcome",
            json!({ "idempotency_key": "welcome-idem-001" }),
            Some(&token),
        ))
        .await
        .expect("first welcome open");
    assert_eq!(w1.status(), StatusCode::OK);
    let wp1: OpenPackResponse = read_json(w1).await;
    assert!(!wp1.idempotent_replay);
    assert_eq!(wp1.welcome_packs_remaining, 7);

    let w2 = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-welcome",
            json!({ "idempotency_key": "welcome-idem-001" }),
            Some(&token),
        ))
        .await
        .expect("replay welcome open");
    assert_eq!(w2.status(), StatusCode::OK);
    let wp2: OpenPackResponse = read_json(w2).await;
    assert!(wp2.idempotent_replay);
    assert_eq!(wp2.cards, wp1.cards);
    assert_eq!(wp2.welcome_packs_remaining, 7);
}

/// (d) 40th pack without a Legendary guarantees a Legendary and resets `pity_counter` to 0.
#[tokio::test]
async fn fortieth_pack_without_legendary_guarantees_legendary_and_resets_pity_counter() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "PityTrainer", "esper").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Set pity_counter = 39 (39 consecutive packs without Legendary) and fund 100 gold.
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET gold = 100, pity_counter = 39 WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .expect("set pity_counter=39");

    let resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open",
            json!({ "pack_type": "standard", "idempotency_key": "pity-40th-pack" }),
            Some(&token),
        ))
        .await
        .expect("open 40th pack");
    assert_eq!(resp.status(), StatusCode::OK);
    let pack: OpenPackResponse = read_json(resp).await;

    assert!(
        pack.cards.iter().any(|c| c.rarity == Rarity::Legendary),
        "40th pack MUST contain at least 1 Legendary card"
    );
    assert_eq!(
        pack.pity_counter, 0,
        "pity_counter MUST reset to 0 after pulling a Legendary"
    );

    // Also verify sequential progression over 40 packs from pity=0 never exceeds threshold.
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET gold = 4000, pity_counter = 0 WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .expect("fund 4000 gold");

    let mut saw_legendary = false;
    for i in 0..LEGENDARY_PITY_THRESHOLD {
        let opened = open_pack_for_account(
            &db,
            account_id,
            PackType::Standard,
            format!("seq-pity-{i}"),
        )
        .await
        .expect("open sequential pack");
        assert!(
            opened.pity_counter < LEGENDARY_PITY_THRESHOLD,
            "pity_counter must never reach 40"
        );
        if opened.cards.iter().any(|c| c.rarity == Rarity::Legendary) {
            assert_eq!(opened.pity_counter, 0);
            saw_legendary = true;
        }
    }
    assert!(
        saw_legendary,
        "opening 40 sequential packs must yield at least 1 Legendary"
    );
}

/// (e) Concede on turn 1 (duration 5s) awards 0 coins; legitimate match (>=4 turns or >=60s)
/// awards exact coins, advances daily quests (100 coins), and reflects in `GET /api/economy/status`.
#[tokio::test]
async fn anti_farm_concede_awards_zero_and_legitimate_matches_award_exact_coins_and_quests() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "FairPlay", "grass").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Instant concede on turn 1, 5s -> 0 coins (AI & PvP).
    let instant_ai = settle_match_reward(&db, account_id, MatchMode::Ai, false, 1, 5)
        .await
        .expect("settle instant ai concede");
    assert!(!instant_ai.eligible);
    assert!(instant_ai.anti_farm_blocked);
    assert_eq!(instant_ai.match_gold, 0);
    assert_eq!(instant_ai.quest_gold, 0);
    assert_eq!(instant_ai.total_gold_awarded, 0);
    assert_eq!(instant_ai.new_gold_balance, 0);

    let instant_pvp = settle_match_reward(&db, account_id, MatchMode::Pvp, true, 3, 59)
        .await
        .expect("settle turn 3 59s concede");
    assert!(!instant_pvp.eligible);
    assert!(instant_pvp.anti_farm_blocked);
    assert_eq!(instant_pvp.total_gold_awarded, 0);
    assert_eq!(instant_pvp.new_gold_balance, 0);

    // Legitimate AI win (4 turns, 30s) -> 30 coins. Quests: play_matches 1/3, win_matches 1/2.
    let ai_win = settle_match_reward(&db, account_id, MatchMode::Ai, true, 4, 30)
        .await
        .expect("settle ai win");
    assert!(ai_win.eligible);
    assert!(!ai_win.anti_farm_blocked);
    assert_eq!(ai_win.match_gold, AI_WIN_GOLD);
    assert_eq!(ai_win.quest_gold, 0);
    assert_eq!(ai_win.new_gold_balance, 30);

    // Legitimate AI loss via duration floor (2 turns, 60s) -> 10 coins. Quests: play_matches 2/3, win_matches 1/2.
    let ai_loss = settle_match_reward(&db, account_id, MatchMode::Ai, false, 2, 60)
        .await
        .expect("settle ai loss");
    assert!(ai_loss.eligible);
    assert_eq!(ai_loss.match_gold, AI_LOSS_GOLD);
    assert_eq!(ai_loss.quest_gold, 0);
    assert_eq!(ai_loss.new_gold_balance, 40);

    // Legitimate PvP win (6 turns, 120s) -> 50 coins + completes BOTH play_matches (3/3) and win_matches (2/2) = +200 quest gold!
    let pvp_win = settle_match_reward(&db, account_id, MatchMode::Pvp, true, 6, 120)
        .await
        .expect("settle pvp win");
    assert!(pvp_win.eligible);
    assert_eq!(pvp_win.match_gold, PVP_WIN_GOLD);
    assert_eq!(pvp_win.quest_gold, DAILY_QUEST_REWARD_GOLD * 2);
    assert_eq!(pvp_win.completed_quests.len(), 2);
    assert_eq!(pvp_win.new_gold_balance, 40 + 50 + 200);

    // Legitimate PvP loss (5 turns, 90s) -> 15 coins.
    let pvp_loss = settle_match_reward(&db, account_id, MatchMode::Pvp, false, 5, 90)
        .await
        .expect("settle pvp loss");
    assert!(pvp_loss.eligible);
    assert_eq!(pvp_loss.match_gold, PVP_LOSS_GOLD);
    assert_eq!(pvp_loss.quest_gold, 0);
    assert_eq!(pvp_loss.new_gold_balance, 290 + 15);

    // Verify GET /api/economy/status reflects live gold, welcome packs, pity counter, and re-seeded quests.
    let status_resp = app
        .clone()
        .oneshot(get_authed("/api/economy/status", &token))
        .await
        .expect("GET /api/economy/status");
    assert_eq!(status_resp.status(), StatusCode::OK);
    let status: EconomyStatusResponse = read_json(status_resp).await;
    assert_eq!(status.gold, 305);
    assert_eq!(status.welcome_packs_remaining, WELCOME_PACKS_INITIAL);
    assert_eq!(status.pity_counter, 0);
    assert_eq!(status.pity_threshold, LEGENDARY_PITY_THRESHOLD);
    assert_eq!(status.pack_cost_gold, PACK_COST_GOLD);
    assert_eq!(status.quests.len(), 2);
    let play_q = status
        .quests
        .iter()
        .find(|q| q.quest_type == "play_matches")
        .expect("play_matches quest re-seeded");
    assert_eq!(play_q.progress, 1); // advanced by pvp_loss after re-seed
    assert_eq!(play_q.reward_gold, DAILY_QUEST_REWARD_GOLD);
}

/// (f) Excess duplicate copies beyond per-finish deck cap auto-refund exact coins atomically,
/// and zero IAP / direct card-buy endpoints exist.
#[tokio::test]
async fn excess_duplicates_auto_refund_exact_coins_and_zero_iap_or_direct_buy_routes_exist() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "Collector", "ghost").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Pre-populate full playset in BOTH Normal and Golden finishes so every pulled card is an excess duplicate.
    db.call(move |conn| {
        let tx = conn.transaction()?;
        for card in CardDatabase::standard_core().collectible_cards() {
            let cap = card.def.rarity.max_copies_in_deck() as i64;
            tx.execute(
                "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                 VALUES (?1, ?2, ?3, ?3, 1700000000);",
                db_params![account_id, card.def.id, cap],
            )?;
        }
        tx.execute(
            "UPDATE accounts SET gold = 100 WHERE id = ?1;",
            db_params![account_id],
        )?;
        tx.commit()?;
        Ok(())
    })
    .await
    .expect("seed complete collection");

    let resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open",
            json!({ "pack_type": "standard", "idempotency_key": "all-dup-pack" }),
            Some(&token),
        ))
        .await
        .expect("open pack with complete collection");
    assert_eq!(resp.status(), StatusCode::OK);
    let pack: OpenPackResponse = read_json(resp).await;

    let mut expected_refund = 0_i64;
    for card in &pack.cards {
        assert!(card.is_duplicate_refund);
        let expected_card_refund = duplicate_refund_gold(card.rarity, card.finish);
        assert_eq!(card.refunded_gold, expected_card_refund);
        expected_refund += expected_card_refund;
    }
    assert_eq!(pack.gold_refunded, expected_refund);
    assert!(pack.gold_refunded > 0);
    assert_eq!(pack.gold_balance, expected_refund);

    // Verify refund constants explicitly.
    assert_eq!(duplicate_refund_gold(Rarity::Common, CardFinish::Normal), 5);
    assert_eq!(duplicate_refund_gold(Rarity::Rare, CardFinish::Normal), 15);
    assert_eq!(duplicate_refund_gold(Rarity::Epic, CardFinish::Normal), 40);
    assert_eq!(duplicate_refund_gold(Rarity::Legendary, CardFinish::Normal), 100);
    assert_eq!(duplicate_refund_gold(Rarity::Common, CardFinish::Golden), 10);
    assert_eq!(duplicate_refund_gold(Rarity::Rare, CardFinish::Golden), 30);
    assert_eq!(duplicate_refund_gold(Rarity::Epic, CardFinish::Golden), 80);
    assert_eq!(duplicate_refund_gold(Rarity::Legendary, CardFinish::Golden), 200);

    // Verify strict ban: zero IAP or direct card-buy endpoints exist.
    for banned_route in [
        "/api/iap/purchase",
        "/api/shop/buy-gold",
        "/api/shop/buy-card",
        "/api/cards/buy",
        "/api/payments/checkout",
    ] {
        let resp = app
            .clone()
            .oneshot(post_json(banned_route, json!({}), Some(&token)))
            .await
            .expect("probe banned route");
        assert_eq!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "banned route {banned_route} must not exist"
        );
    }
}

/// (g) A rolled rarity gives a card the account still needs while one exists: with every other
/// Legendary owned, the pity Legendary must be the missing one.
#[tokio::test]
async fn pity_legendary_is_the_one_legendary_the_account_is_missing() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());
    let account_id = register_account(&app, "Completionist", "fire").await.account.id;

    let legendaries: Vec<String> = CardDatabase::standard_core()
        .collectible_cards()
        .filter(|c| c.def.rarity == Rarity::Legendary)
        .map(|c| c.def.id.clone())
        .collect();
    let (missing, owned) = legendaries.split_first().expect("standard core has Legendaries");
    let owned = owned.to_vec();
    db.call(move |conn| {
        for card_id in &owned {
            conn.execute(
                "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                 VALUES (?1, ?2, 1, 0, 1700000000);",
                db_params![account_id, card_id],
            )?;
        }
        conn.execute(
            "UPDATE accounts SET gold = 100, pity_counter = 39 WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .expect("seed Legendaries");

    let pack = open_pack_for_account(&db, account_id, PackType::Standard, "missing".to_string())
        .await
        .expect("open pity pack");
    let first_legendary = pack
        .cards
        .iter()
        .find(|c| c.rarity == Rarity::Legendary)
        .expect("pity Legendary");
    assert_eq!(&first_legendary.card_id, missing);
    assert!(!first_legendary.is_duplicate_refund);
}

/// (h) Bulk pack opening (`POST /api/gacha/open-bulk`):
/// - Opening all 8 Welcome Packs in one atomic call yields 40 cards, guarantees a legal 30-card deck,
///   replays idempotently with zero second debit, and rejects counts outside 1..=40 or above remaining.
/// - Opening Standard Packs in bulk enforces atomic upfront gold debit, advances & resets the 40-pack
///   pity timer across the batch, and rejects insufficient gold with zero debit.
/// - Opening Class Packs in bulk consumes free class-pack tickets first and charges 120G only for
///   the remainder.
#[tokio::test]
async fn bulk_pack_opening_welcome_standard_and_class_is_atomic_and_idempotent() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let app = build_app_with_config(db.clone(), relaxed_config());

    let reg = register_account(&app, "BulkMaster", "fire").await;
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    // Reject invalid counts (0 and > MAX_BULK_OPEN_PACKS).
    for invalid_count in [0_usize, MAX_BULK_OPEN_PACKS + 1] {
        let resp = app
            .clone()
            .oneshot(post_json(
                "/api/gacha/open-bulk",
                json!({
                    "pack_type": "welcome",
                    "count": invalid_count,
                    "idempotency_key": format!("invalid-count-{invalid_count}")
                }),
                Some(&token),
            ))
            .await
            .expect("invalid count request");
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let err: Value = read_json(resp).await;
        assert_eq!(err["error"], "invalid_pack_count");
    }

    // Requesting 9 welcome packs when only 8 remain fails with zero debit.
    let too_many = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-bulk",
            json!({
                "pack_type": "welcome",
                "count": 9,
                "idempotency_key": "welcome-too-many"
            }),
            Some(&token),
        ))
        .await
        .expect("welcome too many");
    assert_eq!(too_many.status(), StatusCode::BAD_REQUEST);
    let err: Value = read_json(too_many).await;
    assert_eq!(err["error"], "insufficient_welcome_packs");

    // Open all 8 Welcome Packs in one atomic bulk call.
    let w_resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-bulk",
            json!({
                "pack_type": "welcome",
                "count": WELCOME_PACKS_INITIAL,
                "idempotency_key": "bulk-welcome-all-8"
            }),
            Some(&token),
        ))
        .await
        .expect("bulk open 8 welcome packs");
    assert_eq!(w_resp.status(), StatusCode::OK);
    let w_bulk: OpenBulkPacksResponse = read_json(w_resp).await;
    assert_eq!(w_bulk.pack_type, PackType::Welcome);
    assert_eq!(w_bulk.packs_opened, WELCOME_PACKS_INITIAL as usize);
    assert_eq!(w_bulk.cards.len(), (WELCOME_PACKS_INITIAL as usize) * CARDS_PER_PACK);
    assert!(!w_bulk.idempotent_replay);
    assert_eq!(w_bulk.gold_spent, 0);
    assert_eq!(w_bulk.welcome_packs_remaining, 0);
    assert!(w_bulk.dust_earned >= WELCOME_PACKS_INITIAL * BASE_PACK_DUST);

    // Every 5-card chunk inside the batch must still contain at least one Rare+.
    for chunk in w_bulk.cards.chunks_exact(CARDS_PER_PACK) {
        assert!(chunk.iter().any(|c| c.rarity != Rarity::Common));
    }

    // Account MUST be able to build a legal 30-card Fire deck after bulk opening all 8 welcome packs.
    let hero_class = starter_class_to_hero_class("fire").expect("fire class");
    let owned = db
        .call(move |conn| load_owned_collection(conn, account_id))
        .await
        .expect("load owned collection");
    let deck = build_legal_starter_deck(hero_class, &owned)
        .expect("legal 30-card starter deck after bulk welcome open");
    assert_eq!(deck.len(), DECK_SIZE);
    validate_deck(hero_class, &deck, &owned).expect("validate_deck after bulk welcome open");

    // Idempotent replay with same key returns exact same 40 cards without second debit.
    let w_replay_resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-bulk",
            json!({
                "pack_type": "welcome",
                "count": WELCOME_PACKS_INITIAL,
                "idempotency_key": "bulk-welcome-all-8"
            }),
            Some(&token),
        ))
        .await
        .expect("replay bulk welcome");
    assert_eq!(w_replay_resp.status(), StatusCode::OK);
    let w_replay: OpenBulkPacksResponse = read_json(w_replay_resp).await;
    assert!(w_replay.idempotent_replay);
    assert_eq!(w_replay.packs_opened, w_bulk.packs_opened);
    assert_eq!(w_replay.cards, w_bulk.cards);
    assert_eq!(w_replay.gold_refunded, w_bulk.gold_refunded);
    assert_eq!(w_replay.dust_earned, w_bulk.dust_earned);

    // Standard bulk open with pity_counter = 36 and count = 5 MUST hit Legendary pity inside batch.
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET gold = 500, pity_counter = 36 WHERE id = ?1;",
            db_params![account_id],
        )?;
        Ok(())
    })
    .await
    .expect("seed 500 gold and pity 36");

    // Trying to buy 6 packs with 500G fails atomically.
    let low_gold = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-bulk",
            json!({
                "pack_type": "standard",
                "count": 6,
                "idempotency_key": "std-bulk-too-expensive"
            }),
            Some(&token),
        ))
        .await
        .expect("standard bulk insufficient gold");
    assert_eq!(low_gold.status(), StatusCode::BAD_REQUEST);
    let low_err: Value = read_json(low_gold).await;
    assert_eq!(low_err["error"], "insufficient_gold");

    // Buying 5 packs succeeds, guarantees >= 1 Legendary (pity threshold 40 crossed), and debits 500G.
    let std_resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-bulk",
            json!({
                "pack_type": "standard",
                "count": 5,
                "idempotency_key": "std-bulk-5"
            }),
            Some(&token),
        ))
        .await
        .expect("standard bulk 5");
    assert_eq!(std_resp.status(), StatusCode::OK);
    let std_bulk: OpenBulkPacksResponse = read_json(std_resp).await;
    assert_eq!(std_bulk.packs_opened, 5);
    assert_eq!(std_bulk.cards.len(), 25);
    assert_eq!(std_bulk.gold_spent, 5 * PACK_COST_GOLD);
    assert_eq!(std_bulk.gold_balance, std_bulk.gold_refunded);
    assert!(
        std_bulk.cards.iter().any(|c| c.rarity == Rarity::Legendary),
        "5-pack batch starting at pity 36 must trigger the 40-pack Legendary pity"
    );
    assert!(std_bulk.pity_counter < 5);

    // Class bulk open mixing 2 free tickets + 3 paid packs (3 * 120 = 360G).
    db.call(move |conn| {
        conn.execute(
            "UPDATE accounts SET gold = 400 WHERE id = ?1;",
            db_params![account_id],
        )?;
        grant_class_pack_ticket(conn, account_id, "water", 2, 1700000000)?;
        Ok(())
    })
    .await
    .expect("seed 400 gold and 2 water class pack tickets");

    let cls_resp = app
        .clone()
        .oneshot(post_json(
            "/api/gacha/open-bulk",
            json!({
                "pack_type": "class",
                "count": 5,
                "hero_class": "water",
                "idempotency_key": "class-bulk-mixed-5"
            }),
            Some(&token),
        ))
        .await
        .expect("class bulk mixed 5");
    assert_eq!(cls_resp.status(), StatusCode::OK);
    let cls_bulk: OpenBulkPacksResponse = read_json(cls_resp).await;
    assert_eq!(cls_bulk.pack_type, PackType::Class);
    assert_eq!(cls_bulk.packs_opened, 5);
    assert_eq!(cls_bulk.cards.len(), 25);
    assert_eq!(cls_bulk.free_class_packs_used, 2);
    assert_eq!(cls_bulk.gold_spent, 3 * CLASS_PACK_COST_GOLD);
    assert_eq!(cls_bulk.gold_balance, 400 - 3 * CLASS_PACK_COST_GOLD + cls_bulk.gold_refunded);
    assert_eq!(cls_bulk.target_class.as_deref(), Some("water"));
    assert_eq!(cls_bulk.class_pack_tickets.get("water").copied().unwrap_or(0), 0);

    let water_class = starter_class_to_hero_class("water").expect("water class");
    for card in &cls_bulk.cards {
        assert!(card.class.is_none() || card.class == Some(water_class));
    }
}
