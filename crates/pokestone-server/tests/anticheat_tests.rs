//! Comprehensive 5-layer Anti-Cheat integration test suite for `pokestone-server` + `pokestone-core`.
//!
//! Covers:
//! - Layer 1: Authoritative economy/concurrency fixes (0W-0L Arena abandon = 0 payout,
//!   atomic concurrent abandon/claim double-pay prevention, Tower mid-battle abandon no double-pay
//!   and no resurrection, Daily Seed 2nd attempt saved as `daily_practice` excluded from leaderboard,
//!   Custom mutator mode 0 rewards, daily match gold cap, quest reroll daily cap, deck count cap,
//!   non-sequential deterministic Feistel `EntityId`s).
//! - Layer 2: `state_nonce` enforcement (stale/missing rejected, `Concede` exempt), 16KB WS frame
//!   limit, per-account WS concurrency cap (evicting oldest), WS frame rate limiting, and
//!   stateless SHA-256 Proof-of-Work registration challenge verification.
//! - Layer 3 & 4: `MatchTelemetryTracker` APM burst / inhuman speed / corroborating client meta
//!   signals + deterministic `GameEngine` AI replay agreement analyzer (`analyze_account_replays`)
//!   detecting AI-driven play and post-tab-blur Top-1 spikes.
//! - Layer 5: Ranked unlock gate, same-IP pairing block, win-trade RP/promotion gating,
//!   `shadow_restricted` leaderboard hiding + shadow pool isolation + reward hold, coarsened
//!   lobby presence buckets, and token-gated `/api/admin/anticheat/*` review -> `banned` lifecycle.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use pokestone_core::ai::{choose_action, choose_mulligan};
use pokestone_core::{
    CardDatabase, CardFinish, GameAction, GameEngine, GamePhase, HeroClass, MatchBattleStats,
    MatchModifiers, PlayerId,
};
use pokestone_server::anticheat::{
    analyze_account_replays, evaluate_ranked_integrity, hash_ip_and_subnet, leading_zero_bits,
    record_post_match_anticheat, ActionCheckResult, AdminAccountDetailResponse,
    AdminReviewResponse, AntiCheatConfig, FlaggedAccountRow, MatchPostGameRecord,
    MatchTelemetryTracker, PowChallengeResponse, RecordedMatchAction, TRUST_BANNED,
    TRUST_SHADOW_RESTRICTED,
};
use pokestone_server::arena::{
    settle_arena_battle_with_cap, ArenaRunSummary, FinishArenaResponse,
};
use pokestone_server::auth::{RateLimitConfig, RegisterResponse};
use pokestone_server::db::{Db, DbQuery};
use pokestone_server::decks::DeckResponse;
use pokestone_server::economy::{
    settle_match_rewards_idempotent_with_policy, EconomyStatusResponse, MatchMode,
};
use pokestone_server::ranked::{
    settle_ranked_match_with_verdict, LeaderboardResponse, LobbyPresenceResponse,
};
use pokestone_server::tower::{
    settle_tower_battle, DailyTowerLeaderboardResponse, FinishTowerRunResponse, TowerRunSummary,
};
use pokestone_server::ws::protocol::{ActionClientMeta, MatchEndReason, ServerMessage};
use pokestone_server::ws::MatchConfig;
use pokestone_server::{build_app_with_config, db_params, AppConfig};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tower::ServiceExt;

type WsClient = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

struct TestServer {
    addr: SocketAddr,
    app: axum::Router,
    db: Db,
    _handle: tokio::task::JoinHandle<()>,
}

async fn spawn_test_server(anticheat: AntiCheatConfig, match_config: MatchConfig) -> TestServer {
    let db = Db::open_in_memory().expect("in-memory sqlite db");
    let config = AppConfig {
        rate_limit: RateLimitConfig {
            register_max: 200,
            login_max: 200,
            window_secs: 60,
            ..RateLimitConfig::default()
        },
        match_config,
        anticheat,
        ..AppConfig::default()
    };
    let app = build_app_with_config(db.clone(), config);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local_addr");
    let serve_app = app.clone();
    let handle = tokio::spawn(async move {
        axum::serve(listener, serve_app)
            .await
            .expect("serve test app");
    });
    TestServer {
        addr,
        app,
        db,
        _handle: handle,
    }
}

async fn http_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", "198.51.100.42");
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let req = if let Some(b) = body {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        builder
            .body(Body::from(serde_json::to_vec(&b).unwrap()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let parsed = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, parsed)
}

async fn register_user(app: &axum::Router, nickname: &str, starter_class: &str) -> RegisterResponse {
    let (status, val) = http_json(
        app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({
            "nickname": nickname,
            "starter_class": starter_class
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register failed: {val}");
    serde_json::from_value(val).unwrap()
}

async fn register_with_starter_deck(
    app: &axum::Router,
    nickname: &str,
    starter_class: &str,
) -> (RegisterResponse, DeckResponse) {
    let reg = register_user(app, nickname, starter_class).await;
    for i in 0..8 {
        let (st, body) = http_json(
            app,
            Method::POST,
            "/api/gacha/open-welcome",
            Some(&reg.session_token),
            Some(json!({ "idempotency_key": format!("w-{nickname}-{i}") })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "welcome pack {i} failed: {body}");
    }
    let (st, deck_val) = http_json(
        app,
        Method::POST,
        "/api/decks/auto-starter",
        Some(&reg.session_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "auto-starter failed: {deck_val}");
    let deck: DeckResponse = serde_json::from_value(deck_val).unwrap();
    (reg, deck)
}

async fn ws_connect(addr: SocketAddr) -> WsClient {
    let url = format!("ws://{addr}/ws");
    let (ws, _) = connect_async(&url).await.expect("connect ws");
    ws
}

async fn ws_send_json(ws: &mut WsClient, payload: Value) {
    ws.send(WsMessage::Text(payload.to_string().into()))
        .await
        .expect("send ws text");
}

async fn ws_recv_msg(ws: &mut WsClient) -> ServerMessage {
    let frame = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("timed out waiting for ws frame")
        .expect("ws stream ended unexpectedly")
        .expect("ws frame error");
    match frame {
        WsMessage::Text(txt) => serde_json::from_str(&txt)
            .unwrap_or_else(|e| panic!("failed to parse ServerMessage `{txt}`: {e}")),
        other => panic!("expected Text frame, got {other:?}"),
    }
}

async fn ws_connect_and_auth(addr: SocketAddr, session_token: &str) -> WsClient {
    let mut ws = ws_connect(addr).await;
    ws_send_json(
        &mut ws,
        json!({ "type": "auth", "session_token": session_token }),
    )
    .await;
    match ws_recv_msg(&mut ws).await {
        ServerMessage::Authenticated { .. } => ws,
        other => panic!("expected Authenticated, got {other:?}"),
    }
}

fn solve_pow(challenge: &str, difficulty_bits: u8) -> String {
    for nonce in 0_u64..1_000_000 {
        let mut h = Sha256::new();
        h.update(challenge.as_bytes());
        h.update(b":");
        h.update(nonce.to_string().as_bytes());
        let digest = h.finalize();
        if leading_zero_bits(&digest) >= difficulty_bits {
            return nonce.to_string();
        }
    }
    panic!("failed to solve PoW in 1M iterations");
}

fn build_legal_deck_for_class(hero_class: HeroClass) -> Vec<(String, CardFinish)> {
    let db = CardDatabase::standard_core();
    let mut out = Vec::with_capacity(30);
    let mut class_cards = db.class_cards(hero_class);
    class_cards.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));
    for entry in class_cards {
        let cap = entry.def.rarity.max_copies_in_deck();
        for _ in 0..cap {
            if out.len() >= 30 {
                break;
            }
            out.push((entry.def.id.clone(), CardFinish::Normal));
        }
    }
    let mut neutral = db.neutral_cards();
    neutral.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));
    for entry in neutral {
        let cap = entry.def.rarity.max_copies_in_deck();
        for _ in 0..cap {
            if out.len() >= 30 {
                break;
            }
            out.push((entry.def.id.clone(), CardFinish::Normal));
        }
    }
    assert_eq!(out.len(), 30);
    out
}

// ============================================================================
// Layer 1 Tests: Economy, Concurrency, Tower, Daily Seed, EntityId, Redaction
// ============================================================================

#[tokio::test]
async fn layer1_arena_zero_win_abandon_and_concurrent_double_claim_blocked() {
    let srv = spawn_test_server(AntiCheatConfig::default(), MatchConfig::default()).await;
    let reg = register_user(&srv.app, "ArenaGuard", "fire").await;
    let gold_start = reg.account.gold;

    // 1. Start a free Draft Arena run and immediately abandon at 0W-0L -> 0G / 0D / 0 packs.
    let (st, run_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/arena/start",
        Some(&reg.session_token),
        Some(json!({ "hero_class": "fire" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let run0: ArenaRunSummary = serde_json::from_value(run_val).unwrap();

    let (st, ab_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/arena/abandon",
        Some(&reg.session_token),
        Some(json!({ "run_id": run0.id })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "abandon failed: {ab_val}");
    let ab0: FinishArenaResponse = serde_json::from_value(ab_val).unwrap();
    assert_eq!(ab0.bonus_gold, 0, "0W-0L Arena abandon must pay 0 gold");
    assert_eq!(ab0.bonus_dust, 0, "0W-0L Arena abandon must pay 0 dust");
    assert_eq!(ab0.class_packs_awarded, 0);
    assert_eq!(ab0.gold_balance, gold_start);

    // 2. Start a second run, draft 10 rounds, win 1 battle, then fire 8 concurrent abandons.
    let (st, run_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/arena/start",
        Some(&reg.session_token),
        Some(json!({ "hero_class": "fire" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let mut run1: ArenaRunSummary = serde_json::from_value(run_val).unwrap();
    for step in 0..10 {
        let (st, v) = http_json(
            &srv.app,
            Method::POST,
            "/api/arena/pick",
            Some(&reg.session_token),
            Some(json!({ "run_id": run1.id, "option_index": step % 3 })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        run1 = serde_json::from_value(v).unwrap();
    }
    let outcome = settle_arena_battle_with_cap(&srv.db, reg.account.id, run1.id, true, 5)
        .await
        .unwrap();
    assert_eq!(outcome.wins, 1);

    let mut handles = Vec::new();
    for _ in 0..8 {
        let app = srv.app.clone();
        let tok = reg.session_token.clone();
        let rid = run1.id;
        handles.push(tokio::spawn(async move {
            http_json(
                &app,
                Method::POST,
                "/api/arena/abandon",
                Some(&tok),
                Some(json!({ "run_id": rid })),
            )
            .await
        }));
    }
    let mut successes = Vec::new();
    for h in handles {
        let (st, val) = h.await.unwrap();
        if st == StatusCode::OK {
            let parsed: FinishArenaResponse = serde_json::from_value(val).unwrap();
            successes.push(parsed);
        }
    }
    assert_eq!(
        successes.len(),
        1,
        "concurrent Arena abandon must succeed exactly once"
    );
    assert!(successes[0].bonus_gold > 0);
    assert_eq!(successes[0].gold_balance, gold_start + successes[0].bonus_gold);

    // 3. Concurrent Ranked season reward claim -> pays exactly once.
    let aid = reg.account.id;
    srv.db
        .call(move |conn| {
            conn.execute(
                "INSERT INTO ranked_season_history (
                    account_id, season_id, final_rp, peak_rp, final_tier_id,
                    wins, losses, reward_claimed, archived_at
                 ) VALUES (?1, '2026-10', 1500, 1550, 'ultra_ball', 10, 4, 0, 1000);",
                db_params![aid],
            )?;
            Ok(())
        })
        .await
        .unwrap();

    let gold_before_season = successes[0].gold_balance;
    let mut claim_handles = Vec::new();
    for _ in 0..8 {
        let app = srv.app.clone();
        let tok = reg.session_token.clone();
        claim_handles.push(tokio::spawn(async move {
            http_json(
                &app,
                Method::POST,
                "/api/ranked/claim-season",
                Some(&tok),
                Some(json!({ "season_id": "2026-10" })),
            )
            .await
        }));
    }
    let mut claim_ok = 0;
    for h in claim_handles {
        let (st, _) = h.await.unwrap();
        if st == StatusCode::OK {
            claim_ok += 1;
        }
    }
    assert_eq!(claim_ok, 1, "concurrent season claim must pay exactly once");
    let (_, econ_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/economy/status",
        Some(&reg.session_token),
        None,
    )
    .await;
    let econ: EconomyStatusResponse = serde_json::from_value(econ_val).unwrap();
    assert_eq!(econ.gold, gold_before_season + 300); // Ultra Ball = 300G
}

#[tokio::test]
async fn layer1_tower_mid_battle_abandon_cannot_double_pay_or_resurrect_and_daily_practice_excluded() {
    let srv = spawn_test_server(AntiCheatConfig::default(), MatchConfig::default()).await;
    let reg = register_user(&srv.app, "TowerGuard", "water").await;

    // 1. Normal Tower run: clear floor 1, draft into floor 2, then abandon mid-battle.
    let (st, run_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/tower/start",
        Some(&reg.session_token),
        Some(json!({ "hero_class": "water", "run_kind": "normal" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let run: TowerRunSummary = serde_json::from_value(run_val).unwrap();

    settle_tower_battle(&srv.db, reg.account.id, run.id, 1, true)
        .await
        .unwrap();
    let (st, _) = http_json(
        &srv.app,
        Method::POST,
        "/api/tower/draft",
        Some(&reg.session_token),
        Some(json!({ "run_id": run.id, "bucket_index": 0, "relic_index": 0 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, fin_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/tower/abandon",
        Some(&reg.session_token),
        Some(json!({ "run_id": run.id })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let fin: FinishTowerRunResponse = serde_json::from_value(fin_val).unwrap();
    assert_eq!(fin.run.status, "abandoned");
    let gold_after_abandon = fin.gold_balance;

    // In-flight battle settling as LOSS after abandon MUST NOT double-pay!
    let late_loss = settle_tower_battle(&srv.db, reg.account.id, run.id, 2, false)
        .await
        .unwrap();
    assert_eq!(late_loss.run_bonus_gold, 0);
    assert_eq!(late_loss.run_bonus_dust, 0);

    // In-flight battle settling as WIN after abandon MUST NOT resurrect run!
    let late_win = settle_tower_battle(&srv.db, reg.account.id, run.id, 2, true)
        .await
        .unwrap();
    assert_eq!(late_win.run_bonus_gold, 0);
    assert!(late_win.pending_draft.is_none());

    let (_, tower_st_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/tower/status",
        Some(&reg.session_token),
        None,
    )
    .await;
    assert!(tower_st_val["active_run"].is_null());
    assert_eq!(tower_st_val["best_floor"].as_i64(), Some(1));

    let (_, econ_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/economy/status",
        Some(&reg.session_token),
        None,
    )
    .await;
    let econ: EconomyStatusResponse = serde_json::from_value(econ_val).unwrap();
    assert_eq!(econ.gold, gold_after_abandon);

    // 2. Daily Seed Tower: 1st attempt is official (`daily`), 2nd attempt same day is `daily_practice`
    // and MUST NOT overwrite or inflate the official Daily Leaderboard!
    let (st, d1_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/tower/start",
        Some(&reg.session_token),
        Some(json!({ "hero_class": "water", "run_kind": "daily" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let d1: TowerRunSummary = serde_json::from_value(d1_val).unwrap();
    assert_eq!(d1.run_kind, "daily");
    settle_tower_battle(&srv.db, reg.account.id, d1.id, 1, true)
        .await
        .unwrap();
    let (st, _) = http_json(
        &srv.app,
        Method::POST,
        "/api/tower/abandon",
        Some(&reg.session_token),
        Some(json!({ "run_id": d1.id })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Second Daily attempt today -> downgraded to `daily_practice`.
    let (st, d2_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/tower/start",
        Some(&reg.session_token),
        Some(json!({ "hero_class": "water", "run_kind": "daily" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let d2: TowerRunSummary = serde_json::from_value(d2_val).unwrap();
    assert_eq!(d2.run_kind, "daily_practice");

    for floor in 1..=3 {
        settle_tower_battle(&srv.db, reg.account.id, d2.id, floor, true)
            .await
            .unwrap();
        let (st, _) = http_json(
            &srv.app,
            Method::POST,
            "/api/tower/draft",
            Some(&reg.session_token),
            Some(json!({ "run_id": d2.id, "bucket_index": 0, "relic_index": 0 })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }

    let (_, lb_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/tower/daily-leaderboard",
        Some(&reg.session_token),
        None,
    )
    .await;
    let lb: DailyTowerLeaderboardResponse = serde_json::from_value(lb_val).unwrap();
    assert_eq!(lb.entries.len(), 1);
    assert_eq!(
        lb.entries[0].highest_floor, 1,
        "daily_practice run must never affect official daily leaderboard"
    );
}

#[tokio::test]
async fn layer1_economy_custom_zero_reward_reroll_cap_daily_gold_cap_and_deck_limit() {
    let ac = AntiCheatConfig {
        daily_match_gold_cap: 70,
        daily_quest_reroll_cap: 2,
        min_meaningful_actions_for_reward: 2,
        max_decks_per_account: 2,
        ..AntiCheatConfig::default()
    };
    let srv = spawn_test_server(ac.clone(), MatchConfig::default()).await;
    let (p1, deck1) = register_with_starter_deck(&srv.app, "EconOne", "fire").await;
    let p2 = register_user(&srv.app, "EconTwo", "water").await;

    // 1. Custom mutator match awards 0 gold & 0 quest progress.
    let custom = settle_match_rewards_idempotent_with_policy(
        &srv.db,
        "m_custom_1",
        MatchMode::Custom,
        "random",
        p1.account.id,
        Some(p2.account.id),
        Some(p1.account.id),
        8,
        120,
        MatchBattleStats::default(),
        MatchBattleStats::default(),
        10,
        10,
        &ac,
    )
    .await
    .unwrap();
    assert!(!custom[&p1.account.id].eligible);
    assert_eq!(custom[&p1.account.id].total_gold_awarded, 0);
    assert!(custom[&p1.account.id].quest_updates.is_empty());

    // 2. AFK / 0-action farming match blocked even at turn 5.
    let afk = settle_match_rewards_idempotent_with_policy(
        &srv.db,
        "m_afk_farm",
        MatchMode::Pvp,
        "random",
        p1.account.id,
        Some(p2.account.id),
        Some(p1.account.id),
        5,
        90,
        MatchBattleStats::default(),
        MatchBattleStats::default(),
        0,
        0,
        &ac,
    )
    .await
    .unwrap();
    assert!(!afk[&p1.account.id].eligible);
    assert!(afk[&p1.account.id].anti_farm_blocked);
    assert_eq!(afk[&p1.account.id].match_gold, 0);

    // 3. Daily match gold cap (70G): PvP win #1 pays 50G, #2 clamped to 20G, #3 pays 0G.
    let w1 = settle_match_rewards_idempotent_with_policy(
        &srv.db,
        "m_cap_1",
        MatchMode::Pvp,
        "random",
        p1.account.id,
        Some(p2.account.id),
        Some(p1.account.id),
        6,
        90,
        MatchBattleStats::default(),
        MatchBattleStats::default(),
        4,
        4,
        &ac,
    )
    .await
    .unwrap();
    assert_eq!(w1[&p1.account.id].match_gold, 50);

    let w2 = settle_match_rewards_idempotent_with_policy(
        &srv.db,
        "m_cap_2",
        MatchMode::Pvp,
        "random",
        p1.account.id,
        Some(p2.account.id),
        Some(p1.account.id),
        6,
        90,
        MatchBattleStats::default(),
        MatchBattleStats::default(),
        4,
        4,
        &ac,
    )
    .await
    .unwrap();
    assert_eq!(w2[&p1.account.id].match_gold, 20);

    let w3 = settle_match_rewards_idempotent_with_policy(
        &srv.db,
        "m_cap_3",
        MatchMode::Pvp,
        "random",
        p1.account.id,
        Some(p2.account.id),
        Some(p1.account.id),
        6,
        90,
        MatchBattleStats::default(),
        MatchBattleStats::default(),
        4,
        4,
        &ac,
    )
    .await
    .unwrap();
    assert_eq!(w3[&p1.account.id].match_gold, 0);

    // 4. Challenge quest reroll daily cap (2/day): 3rd reroll returns 429 TOO_MANY_REQUESTS.
    let (_, econ_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/economy/status",
        Some(&p1.session_token),
        None,
    )
    .await;
    let econ: EconomyStatusResponse = serde_json::from_value(econ_val).unwrap();
    let mut quest_id = econ.challenge_quests[0].id;
    for attempt in 0..3 {
        let (st, val) = http_json(
            &srv.app,
            Method::POST,
            "/api/economy/quests/reroll",
            Some(&p1.session_token),
            Some(json!({ "quest_id": quest_id })),
        )
        .await;
        if attempt < 2 {
            assert_eq!(st, StatusCode::OK, "reroll #{attempt} failed: {val}");
            quest_id = val["challenge_quests"][0]["id"].as_i64().unwrap();
        } else {
            assert_eq!(st, StatusCode::TOO_MANY_REQUESTS, "3rd reroll must be capped: {val}");
        }
    }

    // 5. Deck count limit (2): P1 already has 1 starter deck; 2nd succeeds, 3rd returns DeckLimitReached.
    let deck_cards: Vec<Value> = deck1
        .cards
        .iter()
        .map(|c| json!({ "card_id": c.card_id, "finish": c.finish }))
        .collect();
    let (st2, v2) = http_json(
        &srv.app,
        Method::POST,
        "/api/decks",
        Some(&p1.session_token),
        Some(json!({ "name": "Deck Two", "hero_class": "fire", "cards": deck_cards })),
    )
    .await;
    assert_eq!(st2, StatusCode::CREATED, "2nd deck should succeed: {v2}");

    let (st3, v3) = http_json(
        &srv.app,
        Method::POST,
        "/api/decks",
        Some(&p1.session_token),
        Some(json!({ "name": "Deck Three", "hero_class": "fire", "cards": deck_cards })),
    )
    .await;
    assert_eq!(st3, StatusCode::BAD_REQUEST);
    assert_eq!(v3["error"].as_str(), Some("DeckLimitReached"));
}

#[test]
fn layer1_entity_ids_are_non_sequential_unique_and_deterministic() {
    let all_defs: Vec<_> = CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|e| e.def.clone())
        .collect();
    let d1 = build_legal_deck_for_class(HeroClass::Fire);
    let d2 = build_legal_deck_for_class(HeroClass::Water);

    let e_a = GameEngine::new_match(
        42_4242,
        HeroClass::Fire,
        HeroClass::Water,
        d1.clone(),
        d2.clone(),
        all_defs.clone(),
    )
    .unwrap();
    let e_b = GameEngine::new_match(
        42_4242,
        HeroClass::Fire,
        HeroClass::Water,
        d1.clone(),
        d2.clone(),
        all_defs.clone(),
    )
    .unwrap();
    let e_other = GameEngine::new_match(
        99_9999,
        HeroClass::Fire,
        HeroClass::Water,
        d1,
        d2,
        all_defs,
    )
    .unwrap();

    let ids_a: Vec<u64> = e_a.state.players[0]
        .hand
        .iter()
        .chain(e_a.state.players[0].deck.iter())
        .map(|c| c.entity_id.0)
        .collect();
    let ids_b: Vec<u64> = e_b.state.players[0]
        .hand
        .iter()
        .chain(e_b.state.players[0].deck.iter())
        .map(|c| c.entity_id.0)
        .collect();
    let ids_other: Vec<u64> = e_other.state.players[0]
        .hand
        .iter()
        .chain(e_other.state.players[0].deck.iter())
        .map(|c| c.entity_id.0)
        .collect();

    assert_eq!(ids_a, ids_b, "EntityIds must be deterministic for same seed");
    assert_ne!(ids_a, ids_other, "Different seeds must yield distinct EntityId permutations");
    assert!(ids_a.iter().all(|&id| id > 0), "EntityId(0) must stay reserved");
    let uniq: HashSet<u64> = ids_a.iter().copied().collect();
    assert_eq!(uniq.len(), ids_a.len(), "All EntityIds must be collision-free");

    // Must not be monotonically increasing 1, 2, 3, ...
    let sequential_steps = ids_a
        .windows(2)
        .filter(|w| w[1] == w[0].saturating_add(1))
        .count();
    assert!(
        sequential_steps < 3,
        "EntityIds must not leak monotonic allocation order (sequential_steps={sequential_steps})"
    );
}

// ============================================================================
// Layer 2 Tests: State Nonce, WS Size/Conn/Rate Caps, Registration PoW
// ============================================================================

#[tokio::test]
async fn layer2_ws_state_nonce_frame_limits_conn_cap_and_pow_registration() {
    let ac = AntiCheatConfig {
        require_state_nonce: true,
        ws_max_message_bytes: 16 * 1024,
        max_ws_conns_per_account: 2,
        ws_max_frames_per_2s: 5,
        register_pow_bits: 8,
        ..AntiCheatConfig::default()
    };
    let srv = spawn_test_server(
        ac,
        MatchConfig {
            ai_step_delay: Duration::ZERO,
            ..MatchConfig::default()
        },
    )
    .await;

    // 1. PoW challenge endpoint + register enforcement.
    let (st, ch_val) = http_json(&srv.app, Method::GET, "/api/auth/challenge", None, None).await;
    assert_eq!(st, StatusCode::OK);
    let ch: PowChallengeResponse = serde_json::from_value(ch_val).unwrap();
    assert_eq!(ch.difficulty_bits, 8);

    // Missing PoW rejected.
    let (st_no_pow, val_no_pow) = http_json(
        &srv.app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({ "nickname": "BotNoPow", "starter_class": "fire" })),
    )
    .await;
    assert_eq!(st_no_pow, StatusCode::BAD_REQUEST);
    assert_eq!(val_no_pow["error"].as_str(), Some("invalid_pow_challenge"));

    // Solved PoW succeeds!
    let solved_nonce = solve_pow(&ch.challenge, ch.difficulty_bits);
    let (st_ok, reg_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({
            "nickname": "HumanPow",
            "starter_class": "fire",
            "pow_challenge": ch.challenge,
            "pow_nonce": solved_nonce
        })),
    )
    .await;
    assert_eq!(st_ok, StatusCode::CREATED, "valid PoW failed: {reg_val}");
    let reg: RegisterResponse = serde_json::from_value(reg_val).unwrap();

    // Build starter deck for WS tests.
    for i in 0..8 {
        let (st, _) = http_json(
            &srv.app,
            Method::POST,
            "/api/gacha/open-welcome",
            Some(&reg.session_token),
            Some(json!({ "idempotency_key": format!("pow-w-{i}") })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }
    let (st, deck_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/decks/auto-starter",
        Some(&reg.session_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let deck: DeckResponse = serde_json::from_value(deck_val).unwrap();

    // 2. State nonce enforcement: missing/wrong nonce rejected, Concede exempt!
    let mut ws = ws_connect_and_auth(srv.addr, &reg.session_token).await;
    ws_send_json(
        &mut ws,
        json!({ "type": "start_ai_match", "deck_id": deck.id, "ai_class": "water" }),
    )
    .await;
    let match_id = match ws_recv_msg(&mut ws).await {
        ServerMessage::MatchStarted { match_id, .. } => match_id,
        other => panic!("expected MatchStarted, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws).await; // AI mulligan MatchUpdate

    // Missing state_nonce -> stale_state_nonce
    ws_send_json(
        &mut ws,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan { player: PlayerId::P1, replace_indices: vec![] }
        }),
    )
    .await;
    match ws_recv_msg(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "stale_state_nonce"),
        other => panic!("expected stale_state_nonce for missing nonce, got {other:?}"),
    }

    // Wrong state_nonce -> stale_state_nonce
    ws_send_json(
        &mut ws,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "state_nonce": 9999,
            "action": GameAction::Mulligan { player: PlayerId::P1, replace_indices: vec![] }
        }),
    )
    .await;
    match ws_recv_msg(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "stale_state_nonce"),
        other => panic!("expected stale_state_nonce for wrong nonce, got {other:?}"),
    }

    // Concede without nonce is always allowed!
    ws_send_json(
        &mut ws,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Concede { player: PlayerId::P1 }
        }),
    )
    .await;
    loop {
        match ws_recv_msg(&mut ws).await {
            ServerMessage::MatchEnded { reason, .. } => {
                assert_eq!(reason, MatchEndReason::Concede);
                break;
            }
            ServerMessage::MatchUpdate { .. } => {}
            other => panic!("expected MatchEnded after Concede, got {other:?}"),
        }
    }

    // 3. Per-account WS concurrency cap (2): opening a 3rd evicts the oldest (`ws`).
    let mut ws2 = ws_connect_and_auth(srv.addr, &reg.session_token).await;
    let mut ws3 = ws_connect_and_auth(srv.addr, &reg.session_token).await;
    match ws_recv_msg(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "connection_replaced"),
        other => panic!("expected connection_replaced on evicted oldest socket, got {other:?}"),
    }
    drop(ws);

    // 4. WS frame rate limiting (>5 frames in 2s on `ws2`).
    for _ in 0..7 {
        ws_send_json(&mut ws2, json!({ "type": "ping" })).await;
    }
    let mut saw_rate_limit = false;
    for _ in 0..7 {
        match ws_recv_msg(&mut ws2).await {
            ServerMessage::Error { code, .. } if code == "ws_rate_limited" => {
                saw_rate_limit = true;
                break;
            }
            ServerMessage::Pong => {}
            other => panic!("unexpected frame during rate limit test: {other:?}"),
        }
    }
    assert!(saw_rate_limit, "expected ws_rate_limited error on frame burst");

    // 5. Oversized WS frame (>16KB) rejected/closed on `ws3`.
    let huge_payload = "A".repeat(24 * 1024);
    let _ = ws3
        .send(WsMessage::Text(
            json!({ "type": "ping", "pad": huge_payload }).to_string().into(),
        ))
        .await;
    let next_res = tokio::time::timeout(Duration::from_secs(3), ws3.next())
        .await
        .expect("oversized frame should close connection promptly");
    assert!(
        matches!(next_res, None | Some(Ok(WsMessage::Close(_))) | Some(Err(_))),
        "expected socket close/error after >16KB frame, got {next_res:?}"
    );
}

// ============================================================================
// Layer 3 & 4 Tests: Telemetry Tracker + Deterministic AI Replay Analyzer
// ============================================================================

#[tokio::test]
async fn layer3_and_layer4_telemetry_signals_and_deterministic_ai_replay_agreement() {
    // Part A: Layer 3 MatchTelemetryTracker checks
    let ac = AntiCheatConfig {
        require_state_nonce: true,
        max_actions_per_sec: 3,
        inhuman_interval_ms: 500, // generous threshold so immediate loop triggers inhuman_speed_burst
        ..AntiCheatConfig::default()
    };
    let mut tracker = MatchTelemetryTracker::new(ac);
    tracker.set_initial_prompts([5, 5]);

    let sample_action = GameAction::EndTurn { player: PlayerId::P1 };
    let n = tracker.current_nonce();
    assert_eq!(
        tracker.check_human_action(PlayerId::P1, &sample_action, Some(n)),
        ActionCheckResult::Allowed
    );
    assert_eq!(
        tracker.check_human_action(PlayerId::P1, &sample_action, Some(n)),
        ActionCheckResult::Allowed
    );
    assert_eq!(
        tracker.check_human_action(PlayerId::P1, &sample_action, Some(n)),
        ActionCheckResult::Allowed
    );
    assert_eq!(
        tracker.check_human_action(PlayerId::P1, &sample_action, Some(n)),
        ActionCheckResult::ApmRateLimited
    );
    // Second burst hit so `inhuman_apm_burst` signal triggers
    assert_eq!(
        tracker.check_human_action(PlayerId::P1, &sample_action, Some(n)),
        ActionCheckResult::ApmRateLimited
    );

    // Record 6 fast untrusted/impossible-drag actions on Ranked mode.
    for t in 1..=6 {
        tracker.record_applied_action(
            PlayerId::P1,
            t,
            &sample_action,
            false,
            Some(ActionClientMeta {
                input_mode: "drag".to_string(),
                gesture_ms: Some(0),
                pointer_samples: Some(0),
                is_trusted: Some(false),
                tab_blur_count: Some(1),
                ms_since_focus: Some(2_000),
            }),
        );
    }
    let sigs = tracker.collect_seat_signals(PlayerId::P1, MatchMode::Ranked);
    let sig_names: HashSet<&str> = sigs.iter().map(|(s, _, _)| s.as_str()).collect();
    assert!(sig_names.contains("inhuman_apm_burst"));
    assert!(sig_names.contains("inhuman_speed_burst"));
    assert!(sig_names.contains("untrusted_dom_events"));
    assert!(sig_names.contains("impossible_drag_meta"));

    // Part B: Layer 4 deterministic AI replay agreement analyzer
    let srv = spawn_test_server(AntiCheatConfig::default(), MatchConfig::default()).await;
    let bot_user = register_user(&srv.app, "AiCloneBot", "fire").await;
    let opp_user = register_user(&srv.app, "HumanVictim", "water").await;

    let all_defs: Vec<_> = CardDatabase::standard_core()
        .all_cards()
        .iter()
        .map(|e| e.def.clone())
        .collect();
    let p1_deck = build_legal_deck_for_class(HeroClass::Fire);
    let p2_deck = build_legal_deck_for_class(HeroClass::Water);

    // Simulate 3 full Ranked matches where P1 plays identically to `pokestone_core::ai::choose_action`
    // (and simulates tab-blur before each action) so complex_decisions >= 10 is guaranteed.
    for seed_idx in 0_u64..3 {
        let seed = 10_000 + seed_idx * 777;
        let mut engine = GameEngine::new_match(
            seed,
            HeroClass::Fire,
            HeroClass::Water,
            p1_deck.clone(),
            p2_deck.clone(),
            all_defs.clone(),
        )
        .unwrap();

        let mut recorded = Vec::new();
        let mut seq = 1_u32;

        // Mulligans
        for pid in [PlayerId::P1, PlayerId::P2] {
            let m = choose_mulligan(&engine, pid);
            engine.apply_action(m.clone()).unwrap();
            let _ = engine.state.event_queue.drain_all();
            recorded.push(RecordedMatchAction {
                seq,
                player: pid,
                turn: 0,
                server_elapsed_ms: 500,
                valid_action_count: 1,
                system_generated: pid == PlayerId::P2,
                action: m,
                client_meta: None,
            });
            seq += 1;
        }

        // Play out up to 160 actions or GameOver.
        for _ in 0..160 {
            if matches!(engine.state.phase, GamePhase::GameOver { .. }) {
                break;
            }
            let active = engine.state.active_player;
            let turn = engine.state.turn_number;
            let action = choose_action(&engine, active);
            let is_p1 = active == PlayerId::P1;
            engine.apply_action(action.clone()).unwrap();
            let _ = engine.state.event_queue.drain_all();

            recorded.push(RecordedMatchAction {
                seq,
                player: active,
                turn,
                server_elapsed_ms: 1_500,
                valid_action_count: 8,
                system_generated: !is_p1,
                action,
                client_meta: if is_p1 {
                    Some(ActionClientMeta {
                        input_mode: "click".to_string(),
                        gesture_ms: Some(120),
                        pointer_samples: Some(3),
                        is_trusted: Some(true),
                        tab_blur_count: Some(1),
                        ms_since_focus: Some(3_000),
                    })
                } else {
                    None
                },
            });
            seq += 1;
        }

        record_post_match_anticheat(
            &srv.db,
            MatchPostGameRecord {
                match_id: format!("replay_bot_match_{seed_idx}"),
                mode: MatchMode::Ranked,
                seed,
                p1_account_id: Some(bot_user.account.id),
                p2_account_id: Some(opp_user.account.id),
                winner_account_id: Some(bot_user.account.id),
                end_reason: MatchEndReason::Normal,
                turns: engine.state.turn_number,
                duration_secs: 180,
                p1_class: "fire".to_string(),
                p2_class: "water".to_string(),
                p1_deck: p1_deck.clone(),
                p2_deck: p2_deck.clone(),
                modifiers: MatchModifiers::default(),
                p1_ip_hash: "ip_a".to_string(),
                p2_ip_hash: "ip_b".to_string(),
                p1_subnet_hash: "sub_a".to_string(),
                p2_subnet_hash: "sub_b".to_string(),
                p1_actions: 20,
                p2_actions: 20,
                actions: recorded,
                p1_signals: vec![],
                p2_signals: vec![],
            },
            None,
        )
        .await;
    }

    let report = analyze_account_replays(&srv.db, bot_user.account.id)
        .await
        .expect("replay analysis succeeds");
    assert_eq!(report.replays_analyzed, 3);
    assert!(
        report.complex_decisions >= 10,
        "expected >= 10 complex decisions across 3 matches, got {}",
        report.complex_decisions
    );
    assert_eq!(
        report.top1_matches, report.complex_decisions,
        "exact AI clone should achieve 100% Top-1 agreement"
    );
    assert!(report.z_score > 2.5, "expected high Z-score, got {}", report.z_score);
    assert!(report.blur_complex_decisions >= 5);

    // Verify `ai_replay_agreement` and `blur_top1_spike` signals were recorded in DB.
    let bot_id = bot_user.account.id;
    let signals: Vec<String> = srv
        .db
        .call(move |conn| {
            conn.query_map(
                "SELECT signal_type FROM anticheat_signals WHERE account_id = ?1;",
                db_params![bot_id],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert!(signals.iter().any(|s| s == "ai_replay_agreement"));
    assert!(signals.iter().any(|s| s == "blur_top1_spike"));
}

// ============================================================================
// Layer 5 Tests: Win-Trading, Shadow Pool, Presence Buckets, Admin Review & Ban
// ============================================================================

#[tokio::test]
async fn layer5_ranked_gates_wintrade_shadow_pool_presence_and_admin_ban_lifecycle() {
    // First check admin routes return 404 when admin_token is NOT configured.
    let srv_no_admin = spawn_test_server(AntiCheatConfig::default(), MatchConfig::default()).await;
    let (st_404, _) = http_json(
        &srv_no_admin.app,
        Method::GET,
        "/api/admin/anticheat/flagged",
        Some("any-token"),
        None,
    )
    .await;
    assert_eq!(st_404, StatusCode::NOT_FOUND);

    // Main Layer 5 test server with admin token + strict Ranked protections.
    let admin_tok = "pk_admin_test_secret_999";
    let ac = AntiCheatConfig {
        min_matches_for_ranked: 2,
        block_same_ip_ranked: true,
        admin_token: Some(admin_tok.to_string()),
        ..AntiCheatConfig::default()
    };
    let srv = spawn_test_server(ac.clone(), MatchConfig::default()).await;
    let (p1, p1_deck) = register_with_starter_deck(&srv.app, "ShadowPlayer", "fire").await;
    let (p2, p2_deck) = register_with_starter_deck(&srv.app, "CleanPlayer", "water").await;

    // 1. Admin auth enforcement: missing/wrong token -> 401.
    let (st_unauth, _) = http_json(
        &srv.app,
        Method::GET,
        "/api/admin/anticheat/flagged",
        Some("wrong-token"),
        None,
    )
    .await;
    assert_eq!(st_unauth, StatusCode::UNAUTHORIZED);

    // 2. Ranked unlock gate: fresh account with 0 legit matches gets `ranked_locked`.
    let mut ws1 = ws_connect_and_auth(srv.addr, &p1.session_token).await;
    ws_send_json(
        &mut ws1,
        json!({ "type": "queue_ranked_match", "deck_id": p1_deck.id }),
    )
    .await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "ranked_locked"),
        other => panic!("expected ranked_locked for brand new account, got {other:?}"),
    }

    // Grant 2 eligible settled matches to both P1 and P2 so Ranked queue unlocks.
    let p1_id = p1.account.id;
    let p2_id = p2.account.id;
    srv.db
        .call(move |conn| {
            for (aid, tag) in [(p1_id, "a"), (p1_id, "b"), (p2_id, "a"), (p2_id, "b")] {
                conn.execute(
                    "INSERT INTO match_reward_settlements (
                        match_id, account_id, mode, won, turns_played, duration_secs,
                        eligible, match_gold, quest_gold, total_gold_awarded,
                        new_gold_balance, settlement_json, settled_at
                     ) VALUES (?1, ?2, 'pvp', 1, 6, 120, 1, 50, 0, 50, 150, '{}', 1000);",
                    db_params![format!("seed_{aid}_{tag}"), aid],
                )?;
            }
            // Archive a season for P1 to verify shadow_restricted reward hold.
            conn.execute(
                "INSERT INTO ranked_season_history (
                    account_id, season_id, final_rp, peak_rp, final_tier_id,
                    wins, losses, reward_claimed, archived_at
                 ) VALUES (?1, '2026-09', 1400, 1400, 'great_ball', 8, 2, 0, 1000);",
                db_params![p1_id],
            )?;
            Ok(())
        })
        .await
        .unwrap();

    // 3. Same-IP Ranked pairing block + coarsened presence bucket!
    let mut ws2 = ws_connect_and_auth(srv.addr, &p2.session_token).await;
    ws_send_json(
        &mut ws1,
        json!({ "type": "queue_ranked_match", "deck_id": p1_deck.id }),
    )
    .await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::QueueJoined { .. } => {}
        other => panic!("expected QueueJoined for P1, got {other:?}"),
    }

    // With 1 player in Ranked queue, `/api/lobby/presence` must report coarsened bucket `"quiet"` / `0`!
    let (st_pres, pres_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/lobby/presence",
        Some(&p1.session_token),
        None,
    )
    .await;
    assert_eq!(st_pres, StatusCode::OK);
    let pres: LobbyPresenceResponse = serde_json::from_value(pres_val).unwrap();
    assert_eq!(pres.ranked_queue_activity, "quiet");
    assert_eq!(pres.ranked_queue_size, 0);

    // P2 connects from same 127.0.0.1 -> must NOT match against P1 when `block_same_ip_ranked = true`.
    ws_send_json(
        &mut ws2,
        json!({ "type": "queue_ranked_match", "deck_id": p2_deck.id }),
    )
    .await;
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::QueueJoined { .. } => {}
        other => panic!("expected P2 to wait in queue (not pair same IP), got {other:?}"),
    }

    ws_send_json(&mut ws1, json!({ "type": "cancel_queue" })).await;
    let _ = ws_recv_msg(&mut ws1).await;
    ws_send_json(&mut ws2, json!({ "type": "cancel_queue" })).await;
    let _ = ws_recv_msg(&mut ws2).await;

    // 4. Ranked integrity check blocks RP & promotion on same-IP match.
    let (same_ip_hash, _) = hash_ip_and_subnet(&ac.hmac_secret, "203.0.113.10");
    let verdict = evaluate_ranked_integrity(
        &srv.db,
        p1_id,
        p2_id,
        MatchEndReason::Concede,
        1,
        10,
        0,
        0,
        &same_ip_hash,
        &same_ip_hash,
        &ac,
    )
    .await;
    assert!(!verdict.rp_allowed);
    assert!(!verdict.promotion_allowed);
    assert!(verdict.suspected_wintrade);

    let rp_out = settle_ranked_match_with_verdict(&srv.db, p1_id, p2_id, Some(p1_id), verdict)
        .await
        .unwrap();
    assert_eq!(rp_out[&p1_id].rp_delta, 0);
    assert_eq!(rp_out[&p1_id].promotion_gold, 0);

    // 5. Admin review -> `shadow_restricted` hides P1 from leaderboard & holds season reward!
    let (st_rev, rev_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/admin/anticheat/review",
        Some(admin_tok),
        Some(json!({
            "account_id": p1_id,
            "trust_state": TRUST_SHADOW_RESTRICTED,
            "reason": "suspected_wintrade_test"
        })),
    )
    .await;
    assert_eq!(st_rev, StatusCode::OK, "admin review failed: {rev_val}");
    let rev: AdminReviewResponse = serde_json::from_value(rev_val).unwrap();
    assert_eq!(rev.trust_state, TRUST_SHADOW_RESTRICTED);

    // Flagged list & detail endpoints report P1.
    let (st_fl, fl_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/admin/anticheat/flagged",
        Some(admin_tok),
        None,
    )
    .await;
    assert_eq!(st_fl, StatusCode::OK);
    let flagged: Vec<FlaggedAccountRow> = serde_json::from_value(fl_val).unwrap();
    assert!(flagged.iter().any(|r| r.account_id == p1_id && r.trust_state == TRUST_SHADOW_RESTRICTED));

    let (st_det, det_val) = http_json(
        &srv.app,
        Method::GET,
        &format!("/api/admin/anticheat/account/{p1_id}"),
        Some(admin_tok),
        None,
    )
    .await;
    assert_eq!(st_det, StatusCode::OK);
    let detail: AdminAccountDetailResponse = serde_json::from_value(det_val).unwrap();
    assert_eq!(detail.account.account_id, p1_id);

    // Leaderboard excludes shadow_restricted P1 while keeping clean P2.
    let (st_lb, lb_val) = http_json(
        &srv.app,
        Method::GET,
        "/api/leaderboard",
        Some(&p2.session_token),
        None,
    )
    .await;
    assert_eq!(st_lb, StatusCode::OK);
    let lb: LeaderboardResponse = serde_json::from_value(lb_val).unwrap();
    assert!(!lb.pvp_ranked.iter().any(|r| r.nickname == "ShadowPlayer"));
    assert!(lb.pvp_ranked.iter().any(|r| r.nickname == "CleanPlayer"));

    // Shadow pool matchmaking isolation: even with same-IP blocking disabled, a shadow_restricted
    // account must NOT pair against a clean account in Ranked queue.
    let srv_iso = spawn_test_server(
        AntiCheatConfig {
            block_same_ip_ranked: false,
            min_matches_for_ranked: 0,
            admin_token: Some(admin_tok.to_string()),
            ..AntiCheatConfig::default()
        },
        MatchConfig::default(),
    )
    .await;
    let (iso_shadow, iso_s_deck) = register_with_starter_deck(&srv_iso.app, "IsoShadow", "fire").await;
    let (iso_clean, iso_c_deck) = register_with_starter_deck(&srv_iso.app, "IsoClean", "water").await;
    let (st_iso_rev, _) = http_json(
        &srv_iso.app,
        Method::POST,
        "/api/admin/anticheat/review",
        Some(admin_tok),
        Some(json!({
            "account_id": iso_shadow.account.id,
            "trust_state": TRUST_SHADOW_RESTRICTED,
            "reason": "shadow_pool_isolation_test"
        })),
    )
    .await;
    assert_eq!(st_iso_rev, StatusCode::OK);

    let mut ws_iso_s = ws_connect_and_auth(srv_iso.addr, &iso_shadow.session_token).await;
    let mut ws_iso_c = ws_connect_and_auth(srv_iso.addr, &iso_clean.session_token).await;
    ws_send_json(
        &mut ws_iso_s,
        json!({ "type": "queue_ranked_match", "deck_id": iso_s_deck.id }),
    )
    .await;
    match ws_recv_msg(&mut ws_iso_s).await {
        ServerMessage::QueueJoined { .. } => {}
        other => panic!("expected QueueJoined for shadow account, got {other:?}"),
    }
    ws_send_json(
        &mut ws_iso_c,
        json!({ "type": "queue_ranked_match", "deck_id": iso_c_deck.id }),
    )
    .await;
    match ws_recv_msg(&mut ws_iso_c).await {
        ServerMessage::QueueJoined { .. } => {}
        other => panic!("clean account must not match shadow_restricted opponent, got {other:?}"),
    }
    drop(ws_iso_s);
    drop(ws_iso_c);

    // Season reward claim is held while shadow_restricted.
    let (st_hold, hold_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/ranked/claim-season",
        Some(&p1.session_token),
        Some(json!({ "season_id": "2026-09" })),
    )
    .await;
    assert_eq!(st_hold, StatusCode::BAD_REQUEST);
    assert_eq!(hold_val["error"].as_str(), Some("season_reward_unavailable"));

    // 6. Admin review -> `banned` invalidates active sessions and blocks future logins!
    let (st_ban, _) = http_json(
        &srv.app,
        Method::POST,
        "/api/admin/anticheat/review",
        Some(admin_tok),
        Some(json!({
            "account_id": p1_id,
            "trust_state": TRUST_BANNED,
            "reason": "confirmed_bot_wave"
        })),
    )
    .await;
    assert_eq!(st_ban, StatusCode::OK);

    let (st_me, _) = http_json(
        &srv.app,
        Method::GET,
        "/api/auth/me",
        Some(&p1.session_token),
        None,
    )
    .await;
    assert_eq!(st_me, StatusCode::UNAUTHORIZED);

    let (st_login, login_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "secret_key": p1.secret_key })),
    )
    .await;
    assert_eq!(st_login, StatusCode::FORBIDDEN);
    assert_eq!(login_val["error"].as_str(), Some("account_suspended"));
}

#[tokio::test]
async fn review_regressions_mulligan_nonce_pow_replay_and_api_404() {
    // 1. Concurrent PvP Mulligan must accept a client_state_nonce >= 1 && <= current_nonce
    //    even after the opponent's Mulligan already incremented server state_nonce from 1 -> 2.
    let mut tracker = MatchTelemetryTracker::new(AntiCheatConfig::production());
    tracker.set_initial_prompts([1, 1]);
    assert_eq!(tracker.current_nonce(), 1);
    let p1_mulligan = GameAction::Mulligan {
        player: PlayerId::P1,
        replace_indices: vec![],
    };
    assert_eq!(
        tracker.check_human_action(PlayerId::P1, &p1_mulligan, Some(1)),
        ActionCheckResult::Allowed
    );
    assert_eq!(tracker.on_state_broadcast([0, 1]), 2);
    let p2_mulligan = GameAction::Mulligan {
        player: PlayerId::P2,
        replace_indices: vec![0],
    };
    assert_eq!(
        tracker.check_human_action(PlayerId::P2, &p2_mulligan, Some(1)),
        ActionCheckResult::Allowed,
        "P2 Mulligan submitted with initial nonce=1 after P1 advanced nonce->2 must be allowed"
    );

    // 2. PoW challenge replay must be rejected on second registration attempt,
    //    admin review on nonexistent account returns 404 (not 500), and unknown /api/* returns 404 JSON.
    let mut ac = AntiCheatConfig::production();
    ac.register_pow_bits = 8;
    ac.admin_token = Some("review-admin-secret".to_string());
    let srv = spawn_test_server(ac, MatchConfig::default()).await;

    let (st_ch, ch_val) = http_json(&srv.app, Method::GET, "/api/auth/challenge", None, None).await;
    assert_eq!(st_ch, StatusCode::OK);
    let ch: PowChallengeResponse = serde_json::from_value(ch_val).unwrap();
    let nonce = solve_pow(&ch.challenge, ch.difficulty_bits);

    let (st1, _) = http_json(
        &srv.app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({
            "nickname": "PowFirst",
            "starter_class": "fire",
            "pow_challenge": ch.challenge,
            "pow_nonce": nonce
        })),
    )
    .await;
    assert_eq!(st1, StatusCode::CREATED);

    let (st2, val2) = http_json(
        &srv.app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({
            "nickname": "PowReplay",
            "starter_class": "water",
            "pow_challenge": ch.challenge,
            "pow_nonce": nonce
        })),
    )
    .await;
    assert_eq!(st2, StatusCode::BAD_REQUEST);
    assert_eq!(val2["error"].as_str(), Some("invalid_pow_challenge"));

    let (st_missing, _) = http_json(
        &srv.app,
        Method::POST,
        "/api/admin/anticheat/review",
        Some("review-admin-secret"),
        Some(json!({
            "account_id": 999999,
            "trust_state": TRUST_SHADOW_RESTRICTED,
            "reason": "nonexistent_check"
        })),
    )
    .await;
    assert_eq!(st_missing, StatusCode::NOT_FOUND);

    let (st_404, val_404) = http_json(&srv.app, Method::GET, "/api/does-not-exist", None, None).await;
    assert_eq!(st_404, StatusCode::NOT_FOUND);
    assert_eq!(val_404["error"].as_str(), Some("not_found"));
}
