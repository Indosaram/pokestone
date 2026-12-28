//! End-to-end smoke test against a live PostgreSQL database (e.g., Neon).
//!
//! Runs when `TEST_DATABASE_URL` is set; otherwise exits early so offline `cargo test`
//! remains self-contained. Cleans up its synthetic test account on completion.

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use pokestone_core::{CardFinish, MatchModifiers};
use pokestone_server::{
    anticheat::{
        record_post_match_anticheat, MatchPostGameRecord, TRUST_WATCH,
    },
    auth::{LoginResponse, RegisterResponse},
    build_app_with_config,
    db::{Db, DbQuery},
    db_params,
    decks::DeckResponse,
    economy::{EconomyStatusResponse, MatchMode},
    gacha::OpenPackResponse,
    ws::protocol::MatchEndReason,
    AppConfig,
};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn json_req(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    let req = if let Some(b) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, val)
}

#[tokio::test]
async fn postgres_end_to_end_smoke() {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        return;
    };
    if url.trim().is_empty() {
        return;
    }

    let db = Db::open_postgres(&url)
        .await
        .expect("connect to live PostgreSQL (Neon)");
    assert_eq!(db.backend_name(), "postgres");

    let mut cfg = AppConfig::default();
    cfg.rate_limit.register_max = 100;
    cfg.rate_limit.login_max = 100;
    cfg.anticheat.admin_token = Some("pg_smoke_admin_token".to_string());
    let app = build_app_with_config(db.clone(), cfg);

    // 1. Register + Login + /api/auth/me
    let (st, reg_val) = json_req(
        &app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({ "nickname": "NeonSmoke", "starter_class": "fire" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "register failed: {reg_val}");
    let reg: RegisterResponse = serde_json::from_value(reg_val).unwrap();
    let account_id = reg.account.id;
    let token = reg.session_token.clone();

    let (st, login_val) = json_req(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "secret_key": reg.secret_key })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "login failed: {login_val}");
    let _login: LoginResponse = serde_json::from_value(login_val).unwrap();

    // 2. Open all 8 welcome packs + auto-build starter deck
    for i in 0..8 {
        let (st, pack_val) = json_req(
            &app,
            Method::POST,
            "/api/gacha/open-welcome",
            Some(&token),
            Some(json!({ "idempotency_key": format!("neon-smoke-welcome-{account_id}-{i}") })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "welcome pack {i} failed: {pack_val}");
        let pack: OpenPackResponse = serde_json::from_value(pack_val).unwrap();
        assert_eq!(pack.cards.len(), 5);
    }

    let (st, deck_val) = json_req(
        &app,
        Method::POST,
        "/api/decks/auto-starter",
        Some(&token),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "auto-starter failed: {deck_val}");
    let _deck: DeckResponse = serde_json::from_value(deck_val).unwrap();

    // 3. Exercise every read/write progression endpoint on Postgres
    for endpoint in [
        "/api/collection",
        "/api/economy/status",
        "/api/league/status",
        "/api/tower/status",
        "/api/tower/daily-leaderboard",
        "/api/arena/status",
        "/api/ranked/status",
        "/api/cosmetics",
        "/api/leaderboard",
        "/api/decks",
    ] {
        let (st, body) = json_req(&app, Method::GET, endpoint, Some(&token), None).await;
        assert_eq!(st, StatusCode::OK, "GET {endpoint} failed: {body}");
    }

    // 4. Start & abandon Tower run + Arena run + equip cosmetic (tests RETURNING id & ON CONFLICT)
    let (st, tower_val) = json_req(
        &app,
        Method::POST,
        "/api/tower/start",
        Some(&token),
        Some(json!({ "hero_class": "fire", "run_kind": "daily" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "tower start failed: {tower_val}");
    let tower_id = tower_val["id"].as_i64().unwrap();
    let (st, _) = json_req(
        &app,
        Method::POST,
        "/api/tower/abandon",
        Some(&token),
        Some(json!({ "run_id": tower_id })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, arena_val) = json_req(
        &app,
        Method::POST,
        "/api/arena/start",
        Some(&token),
        Some(json!({ "hero_class": "water" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "arena start failed: {arena_val}");
    let arena_id = arena_val["id"].as_i64().unwrap();
    let (st, _) = json_req(
        &app,
        Method::POST,
        "/api/arena/abandon",
        Some(&token),
        Some(json!({ "run_id": arena_id })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, cos_val) = json_req(
        &app,
        Method::POST,
        "/api/cosmetics/equip",
        Some(&token),
        Some(json!({ "title": "rookie_trainer", "card_back": "classic" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "cosmetics equip failed: {cos_val}");

    // 4b. Exercise 5-layer anti-cheat Postgres tables, pg_advisory_xact_lock, and admin endpoints
    let (st, pow_val) = json_req(&app, Method::GET, "/api/auth/challenge", None, None).await;
    assert_eq!(st, StatusCode::OK, "auth challenge failed: {pow_val}");

    let (st, pres_val) = json_req(&app, Method::GET, "/api/lobby/presence", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK, "lobby presence failed: {pres_val}");
    assert_eq!(pres_val["ranked_queue_activity"].as_str(), Some("quiet"));

    let (_, econ_val) = json_req(&app, Method::GET, "/api/economy/status", Some(&token), None).await;
    let econ: EconomyStatusResponse = serde_json::from_value(econ_val).unwrap();
    if let Some(q) = econ.challenge_quests.first() {
        let (st, rr_val) = json_req(
            &app,
            Method::POST,
            "/api/economy/quests/reroll",
            Some(&token),
            Some(json!({ "quest_id": q.id })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "quest reroll on Postgres failed: {rr_val}");
    }

    let (st, qhub_val) = json_req(&app, Method::GET, "/api/quests", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK, "GET /api/quests on Postgres failed: {qhub_val}");
    assert_eq!(qhub_val["weekly_quests"].as_array().map(Vec::len), Some(3));
    if let Some(wq_id) = qhub_val["weekly_quests"][0]["id"].as_i64() {
        let (st, wrr_val) = json_req(
            &app,
            Method::POST,
            "/api/quests/reroll",
            Some(&token),
            Some(json!({ "category": "weekly", "quest_id": wq_id })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "weekly quest reroll on Postgres failed: {wrr_val}");
    }
    let (st, claim_all_val) = json_req(
        &app,
        Method::POST,
        "/api/quests/claim-all",
        Some(&token),
        Some(json!({ "category": "all" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "POST /api/quests/claim-all on Postgres failed: {claim_all_val}");

    let smoke_match_id = format!("pg_smoke_ac_{account_id}");
    record_post_match_anticheat(
        &db,
        MatchPostGameRecord {
            match_id: smoke_match_id.clone(),
            mode: MatchMode::Ranked,
            seed: 12345,
            p1_account_id: Some(account_id),
            p2_account_id: None,
            winner_account_id: Some(account_id),
            end_reason: MatchEndReason::Normal,
            turns: 5,
            duration_secs: 90,
            p1_class: "fire".to_string(),
            p2_class: "water".to_string(),
            p1_deck: vec![("fire_01".to_string(), CardFinish::Normal); 30],
            p2_deck: vec![("water_01".to_string(), CardFinish::Normal); 30],
            modifiers: MatchModifiers::default(),
            p1_ip_hash: "pg_ip_1".to_string(),
            p2_ip_hash: String::new(),
            p1_subnet_hash: "pg_sub_1".to_string(),
            p2_subnet_hash: String::new(),
            p1_actions: 6,
            p2_actions: 0,
            actions: vec![],
            p1_signals: vec![("inhuman_speed_burst".to_string(), 55, json!({ "fast": 6 }))],
            p2_signals: vec![],
        },
        None,
    )
    .await;

    let (st, flagged_val) = json_req(
        &app,
        Method::GET,
        "/api/admin/anticheat/flagged",
        Some("pg_smoke_admin_token"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "admin flagged failed: {flagged_val}");
    assert!(flagged_val
        .as_array()
        .is_some_and(|arr| arr.iter().any(|r| r["account_id"].as_i64() == Some(account_id))));

    let (st, detail_val) = json_req(
        &app,
        Method::GET,
        &format!("/api/admin/anticheat/account/{account_id}"),
        Some("pg_smoke_admin_token"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "admin detail failed: {detail_val}");
    assert_eq!(detail_val["replay_count"].as_i64(), Some(1));

    let (st, rev_val) = json_req(
        &app,
        Method::POST,
        "/api/admin/anticheat/review",
        Some("pg_smoke_admin_token"),
        Some(json!({
            "account_id": account_id,
            "trust_state": TRUST_WATCH,
            "reason": "pg_smoke_check",
            "run_replay_analysis": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "admin review failed: {rev_val}");

    // 5. Clean up synthetic smoke rows (ON DELETE CASCADE removes child rows on account delete)
    let cleanup_mid = smoke_match_id.clone();
    db.call(move |conn| {
        conn.execute("DELETE FROM match_replays WHERE match_id = ?1;", db_params![cleanup_mid])?;
        conn.execute("DELETE FROM match_audit WHERE match_id = ?1;", db_params![smoke_match_id])?;
        conn.execute("DELETE FROM accounts WHERE id = ?1;", db_params![account_id])?;
        Ok(())
    })
    .await
    .expect("cleanup smoke test account");
}
