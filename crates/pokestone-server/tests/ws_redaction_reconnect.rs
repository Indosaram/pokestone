//! Integration tests for Todo 15:
//! 1. Strict WS hidden-info redaction (zero leak of opponent hand, decks, or unrevealed Secrets).
//! 2. 60s disconnect grace window & reconnect snapshot recovery.
//! 3. Grace window expiry forfeit + reward settlement.
//! 4. Atomic idempotent match reward settlement for PvP and AI matches.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use pokestone_core::{
    all_hero_classes, CardDatabase, CardKind, GameAction, GameEvent, GamePhase, HeroClass,
    PlayerId, DECK_SIZE,
};
use pokestone_server::auth::{RateLimitConfig, RegisterResponse};
use pokestone_server::db::Db;
use pokestone_server::decks::DeckResponse;
use pokestone_server::economy::{
    settle_match_rewards_idempotent, EconomyStatusResponse, MatchMode, AI_LOSS_GOLD,
    PVP_LOSS_GOLD, PVP_WIN_GOLD,
};
use pokestone_server::ws::protocol::{MatchEndReason, ServerMessage};
use pokestone_server::ws::{ActiveMatchResponse, MatchConfig};
use pokestone_server::{build_app_with_config, AppConfig};
use pokestone_server::db::DbQuery;
use pokestone_server::db_params;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tower::ServiceExt;

type RawWsClient = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

struct WsClient {
    stream: RawWsClient,
    last_nonce: Option<u64>,
}

struct TestServer {
    addr: SocketAddr,
    app: axum::Router,
    db: Db,
    _handle: tokio::task::JoinHandle<()>,
}

async fn spawn_test_server(match_config: MatchConfig) -> TestServer {
    let db = Db::open_in_memory().expect("in-memory sqlite db");
    let config = AppConfig {
        rate_limit: RateLimitConfig {
            register_max: 100,
            ..RateLimitConfig::default()
        },
        match_config,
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
    let mut builder = Request::builder().method(method).uri(uri);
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

async fn create_player_with_starter_deck(
    app: &axum::Router,
    nickname: &str,
    starter_class: &str,
) -> (RegisterResponse, DeckResponse) {
    let (status, reg_val) = http_json(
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
    assert_eq!(status, StatusCode::CREATED, "register failed: {reg_val}");
    let reg: RegisterResponse = serde_json::from_value(reg_val).unwrap();

    for i in 0..8 {
        let (st, body) = http_json(
            app,
            Method::POST,
            "/api/gacha/open-welcome",
            Some(&reg.session_token),
            Some(json!({ "idempotency_key": format!("welcome-{nickname}-{i}") })),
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

/// Grants all cards of `hero_class` + neutral cards (2 copies each) and builds a legal 30-card
/// deck guaranteed to include 2 copies of `priority_card_id` (e.g. a 1-cost Secret).
async fn create_player_with_custom_secret_deck(
    srv: &TestServer,
    nickname: &str,
    starter_class: &str,
    hero_class: HeroClass,
    priority_card_id: &str,
) -> (RegisterResponse, DeckResponse) {
    let (status, reg_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({
            "nickname": nickname,
            "starter_class": starter_class
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register failed: {reg_val}");
    let reg: RegisterResponse = serde_json::from_value(reg_val).unwrap();

    let db_cards = CardDatabase::standard_core();
    let mut deck_entries: Vec<Value> = Vec::with_capacity(DECK_SIZE);
    let mut card_counts: Vec<(String, i64)> = Vec::new();

    // Put 2 copies of the priority secret card first.
    deck_entries.push(json!({ "card_id": priority_card_id, "finish": "Normal" }));
    deck_entries.push(json!({ "card_id": priority_card_id, "finish": "Normal" }));
    card_counts.push((priority_card_id.to_string(), 2));

    let mut class_cards = db_cards.class_cards(hero_class);
    class_cards.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));
    for entry in class_cards {
        if entry.def.id == priority_card_id {
            continue;
        }
        let max_copies = entry.def.rarity.max_copies_in_deck();
        let mut added = 0;
        for _ in 0..max_copies {
            if deck_entries.len() >= DECK_SIZE {
                break;
            }
            deck_entries.push(json!({ "card_id": entry.def.id, "finish": "Normal" }));
            added += 1;
        }
        if added > 0 {
            card_counts.push((entry.def.id.clone(), added));
        }
        if deck_entries.len() >= DECK_SIZE {
            break;
        }
    }

    let mut neutral_cards = db_cards.neutral_cards();
    neutral_cards.sort_by_key(|c| (c.def.cost, c.def.id.as_str()));
    for entry in neutral_cards {
        if deck_entries.len() >= DECK_SIZE {
            break;
        }
        let max_copies = entry.def.rarity.max_copies_in_deck();
        let mut added = 0;
        for _ in 0..max_copies {
            if deck_entries.len() >= DECK_SIZE {
                break;
            }
            deck_entries.push(json!({ "card_id": entry.def.id, "finish": "Normal" }));
            added += 1;
        }
        if added > 0 {
            card_counts.push((entry.def.id.clone(), added));
        }
    }

    assert_eq!(deck_entries.len(), DECK_SIZE);

    let acct_id = reg.account.id;
    srv.db
        .call(move |conn| {
            for (cid, qty) in card_counts {
                conn.execute(
                    "INSERT INTO collection (account_id, card_id, normal_count, golden_count, updated_at)
                     VALUES (?1, ?2, ?3, 0, 1)
                     ON CONFLICT(account_id, card_id) DO UPDATE SET
                        normal_count = CASE WHEN collection.normal_count > excluded.normal_count THEN collection.normal_count ELSE excluded.normal_count END;",
                    db_params![acct_id, cid, qty],
                )?;
            }
            Ok(())
        })
        .await
        .expect("grant cards to collection");

    let (st, deck_val) = http_json(
        &srv.app,
        Method::POST,
        "/api/decks",
        Some(&reg.session_token),
        Some(json!({
            "name": "Secret Test Deck",
            "hero_class": starter_class,
            "cards": deck_entries
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create deck failed: {deck_val}");
    let deck: DeckResponse = serde_json::from_value(deck_val).unwrap();
    (reg, deck)
}

async fn ws_connect(addr: SocketAddr) -> WsClient {
    let url = format!("ws://{addr}/ws");
    let (stream, _) = connect_async(&url).await.expect("connect ws");
    WsClient {
        stream,
        last_nonce: None,
    }
}

async fn ws_send_json(ws: &mut WsClient, mut payload: Value) {
    if payload.get("type").and_then(|v| v.as_str()) == Some("game_action")
        && payload.get("state_nonce").is_none()
    {
        if let Some(nonce) = ws.last_nonce {
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("state_nonce".to_string(), json!(nonce));
            }
        }
    }
    ws.stream
        .send(WsMessage::Text(payload.to_string().into()))
        .await
        .expect("send ws text");
}

async fn ws_recv_raw_and_msg(ws: &mut WsClient) -> (String, ServerMessage) {
    let frame = tokio::time::timeout(Duration::from_secs(5), ws.stream.next())
        .await
        .expect("timed out waiting for ws frame")
        .expect("ws stream ended unexpectedly")
        .expect("ws frame error");
    match frame {
        WsMessage::Text(txt) => {
            let raw = txt.to_string();
            let msg: ServerMessage = serde_json::from_str(&raw)
                .unwrap_or_else(|e| panic!("failed to parse ServerMessage `{raw}`: {e}"));
            match &msg {
                ServerMessage::MatchStarted { state_nonce, .. }
                | ServerMessage::MatchUpdate { state_nonce, .. }
                | ServerMessage::MatchReconnected { state_nonce, .. } => {
                    ws.last_nonce = Some(*state_nonce);
                }
                _ => {}
            }
            (raw, msg)
        }
        other => panic!("expected Text frame, got {other:?}"),
    }
}

async fn ws_recv_msg(ws: &mut WsClient) -> ServerMessage {
    ws_recv_raw_and_msg(ws).await.1
}

async fn ws_connect_and_auth(addr: SocketAddr, session_token: &str) -> (WsClient, Option<String>) {
    let mut ws = ws_connect(addr).await;
    ws_send_json(
        &mut ws,
        json!({
            "type": "auth",
            "session_token": session_token
        }),
    )
    .await;
    match ws_recv_msg(&mut ws).await {
        ServerMessage::Authenticated {
            active_match_id, ..
        } => (ws, active_match_id),
        other => panic!("expected Authenticated, got {other:?}"),
    }
}

async fn get_economy_status(app: &axum::Router, token: &str) -> EconomyStatusResponse {
    let (st, val) = http_json(app, Method::GET, "/api/economy/status", Some(token), None).await;
    assert_eq!(st, StatusCode::OK, "economy status failed: {val}");
    serde_json::from_value(val).unwrap()
}

async fn get_active_match(app: &axum::Router, token: &str) -> ActiveMatchResponse {
    let (st, val) = http_json(app, Method::GET, "/api/matches/active", Some(token), None).await;
    assert_eq!(st, StatusCode::OK, "active match failed: {val}");
    serde_json::from_value(val).unwrap()
}

/// Test 1: Zero Hidden-Info Leak across mulligan, draws, plays, and opponent Secret play.
#[tokio::test]
async fn zero_hidden_info_leak_across_mulligan_draws_plays_and_opponent_secret() {
    let srv = spawn_test_server(MatchConfig::default()).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "RedLeak", "fire").await;
    let (p2_reg, p2_deck) = create_player_with_custom_secret_deck(
        &srv,
        "BlueSecret",
        "electric",
        HeroClass::Electric,
        "electric_09",
    )
    .await;

    let (mut ws1, _) = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let (mut ws2, _) = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    // The deal is random, so play matches until one of them reaches the Secret.
    for _ in 0..12 {
        if play_until_secret_and_scan_frames(&mut ws1, &mut ws2, p1_deck.id, p2_deck.id).await {
            return;
        }
    }
    panic!("P2 never drew and played Secret `electric_09` in 12 matches");
}

/// Plays one match. Returns `false` if it ended before P2 could play `electric_09`.
async fn play_until_secret_and_scan_frames(
    ws1: &mut WsClient,
    ws2: &mut WsClient,
    p1_deck_id: i64,
    p2_deck_id: i64,
) -> bool {
    ws_send_json(
        ws1,
        json!({ "type": "create_room", "deck_id": p1_deck_id, "board_theme": "power_plant" }),
    )
    .await;
    let room_code = match ws_recv_msg(ws1).await {
        ServerMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };

    ws_send_json(
        ws2,
        json!({ "type": "join_room", "room_code": room_code, "deck_id": p2_deck_id }),
    )
    .await;

    let mut p1_raw_frames: Vec<String> = Vec::new();
    let (raw1, msg1) = ws_recv_raw_and_msg(ws1).await;
    p1_raw_frames.push(raw1);
    let (_, msg2) = ws_recv_raw_and_msg(ws2).await;

    let (match_id, p1_start_state) = match msg1 {
        ServerMessage::MatchStarted {
            match_id, state, ..
        } => (match_id, state),
        other => panic!("expected MatchStarted for P1, got {other:?}"),
    };
    let mut p2_state = match msg2 {
        ServerMessage::MatchStarted { state, .. } => state,
        other => panic!("expected MatchStarted for P2, got {other:?}"),
    };

    // P1 must see opponent hand count only (hand Vec empty), deck count only, and zero P2 class card_ids.
    assert!(p1_start_state.opponent_state().hand.is_empty());
    assert_eq!(
        p1_start_state.opponent_hand_count,
        p2_state.viewer_state().hand.len()
    );
    assert_eq!(
        p1_start_state.opponent_deck_count,
        p2_state.viewer_state().deck_count
    );

    // Track every P2 electric_* card currently hidden in P2's hand (never played by P1 since P1 is Fire).
    let mut p2_hidden_class_cards: HashSet<String> = HashSet::new();
    for c in &p2_state.viewer_state().hand {
        if c.card_id.starts_with("electric_") {
            p2_hidden_class_cards.insert(c.card_id.clone());
        }
    }
    assert!(
        !p2_hidden_class_cards.is_empty(),
        "expected P2 to hold at least one electric class card in opening hand"
    );
    for hidden_id in &p2_hidden_class_cards {
        assert!(
            !p1_raw_frames.last().unwrap().contains(hidden_id),
            "LEAK in MatchStarted: P1 frame contained opponent hand card_id `{hidden_id}`"
        );
    }

    // Complete mulligan for both players.
    ws_send_json(
        ws1,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan { player: PlayerId::P1, replace_indices: vec![] }
        }),
    )
    .await;
    let (raw, _) = ws_recv_raw_and_msg(ws1).await;
    p1_raw_frames.push(raw);
    let _ = ws_recv_msg(ws2).await;

    ws_send_json(
        ws2,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan { player: PlayerId::P2, replace_indices: vec![] }
        }),
    )
    .await;
    let (raw, msg1) = ws_recv_raw_and_msg(ws1).await;
    p1_raw_frames.push(raw);
    let (_, msg2) = ws_recv_raw_and_msg(ws2).await;

    let mut p1_state = match msg1 {
        ServerMessage::MatchUpdate {
            state,
            valid_actions,
            ..
        } => {
            if state.active_player != PlayerId::P1 {
                assert!(
                    valid_actions.is_empty(),
                    "non-active seat must receive empty valid_actions"
                );
            }
            state
        }
        other => panic!("expected MatchUpdate for P1, got {other:?}"),
    };
    p2_state = match msg2 {
        ServerMessage::MatchUpdate {
            state,
            valid_actions,
            ..
        } => {
            if state.active_player != PlayerId::P2 {
                assert!(
                    valid_actions.is_empty(),
                    "non-active seat must receive empty valid_actions"
                );
            }
            state
        }
        other => panic!("expected MatchUpdate for P2, got {other:?}"),
    };

    // Advance turns until P2 draws and plays the 1-cost Secret `electric_09` face-down.
    // P2 also plays affordable non-secret cards to keep hand below MAX_HAND_SIZE (preventing overdraw burn)
    // and to exercise live card plays in the redaction scan.
    let mut secret_played = false;
    let mut p2_played_public_cards: HashSet<String> = HashSet::new();
    let mut p2_valid: Vec<pokestone_core::ValidAction> = Vec::new();

    for _ in 0..80 {
        if matches!(p1_state.phase, GamePhase::GameOver { .. }) {
            break;
        }

        // Record any newly drawn electric_* cards in P2's hand that have not been played publicly.
        for c in &p2_state.viewer_state().hand {
            if c.card_id.starts_with("electric_") && !p2_played_public_cards.contains(&c.card_id) {
                p2_hidden_class_cards.insert(c.card_id.clone());
            }
        }

        if p1_state.active_player == PlayerId::P2 {
            // A pending Discover must be answered before any other card can be played.
            let discover_pending = p2_valid
                .iter()
                .any(|va| matches!(va.action, GameAction::ChooseDiscover { .. }));
            if let Some(secret_idx) = p2_state
                .viewer_state()
                .hand
                .iter()
                .position(|c| c.card_id == "electric_09" && c.cost <= p2_state.viewer_state().mana)
                .filter(|_| !discover_pending)
            {
                ws_send_json(
                    ws2,
                    json!({
                        "type": "game_action",
                        "match_id": match_id,
                        "action": GameAction::PlayCard {
                            player: PlayerId::P2,
                            hand_index: secret_idx,
                            target: None,
                            position: None,
                            choose_one_index: None,
                            apply_type_effectiveness: false,
                        }
                    }),
                )
                .await;
                let (raw, m1) = ws_recv_raw_and_msg(ws1).await;
                p1_raw_frames.push(raw);
                let (_, m2) = ws_recv_raw_and_msg(ws2).await;

                let mut p1_secret_events = Vec::new();
                if let ServerMessage::MatchUpdate { state, events, .. } = m1 {
                    p1_state = state;
                    p1_secret_events = events;
                }
                if let ServerMessage::MatchUpdate { state, .. } = m2 {
                    p2_state = state;
                }

                // Verify P2 sees its own secret while P1 sees ONLY count + opaque marker (no type, no cost_paid), NEVER `electric_09`!
                assert_eq!(p2_state.viewer_state().secrets.len(), 1);
                assert_eq!(p2_state.viewer_state().secrets[0].card_id, "electric_09");
                assert_eq!(p1_state.opponent_secret_count, 1);
                assert!(p1_state.opponent_state().secrets.is_empty());
                assert_eq!(p1_state.opponent_state().secret_markers.len(), 1);
                assert_eq!(
                    p1_state.opponent_state().secret_markers[0].pokemon_type,
                    None
                );
                let secret_play_event = p1_secret_events.iter().find(|e| {
                    matches!(
                        e,
                        GameEvent::CardPlayed {
                            player: PlayerId::P2,
                            ..
                        }
                    )
                });
                if let Some(GameEvent::CardPlayed {
                    card_id,
                    cost_paid,
                    type_burst_used,
                    ..
                }) = secret_play_event
                {
                    assert_eq!(card_id, "redacted");
                    assert_eq!(*cost_paid, 0);
                    assert!(!*type_burst_used);
                }
                secret_played = true;
                break;
            }

            // Keep hand space open (avoid burning `electric_09`) by playing a legal non-secret card when hand >= 6.
            let chosen_action = if let Some(va) = p2_valid
                .iter()
                .find(|va| matches!(va.action, GameAction::ChooseDiscover { .. }))
            {
                va.action.clone()
            } else if p2_state.viewer_state().hand.len() >= 6 {
                if let Some(va) = p2_valid.iter().find(|va| match &va.action {
                    GameAction::PlayCard { hand_index, .. } => p2_state
                        .viewer_state()
                        .hand
                        .get(*hand_index)
                        .is_some_and(|c| {
                            !CardDatabase::standard_core()
                                .get(&c.card_id)
                                .is_some_and(|e| e.def.kind == CardKind::Secret)
                        }),
                    _ => false,
                }) {
                    if let GameAction::PlayCard { hand_index, .. } = &va.action {
                        if let Some(c) = p2_state.viewer_state().hand.get(*hand_index) {
                            p2_played_public_cards.insert(c.card_id.clone());
                            p2_hidden_class_cards.remove(&c.card_id);
                        }
                    }
                    va.action.clone()
                } else {
                    GameAction::EndTurn {
                        player: PlayerId::P2,
                    }
                }
            } else {
                GameAction::EndTurn {
                    player: PlayerId::P2,
                }
            };

            ws_send_json(
                ws2,
                json!({
                    "type": "game_action",
                    "match_id": match_id,
                    "action": chosen_action
                }),
            )
            .await;
        } else {
            // P1 ends turn without attacking so P2's Secret will not trigger.
            ws_send_json(
                ws1,
                json!({
                    "type": "game_action",
                    "match_id": match_id,
                    "action": GameAction::EndTurn { player: PlayerId::P1 }
                }),
            )
            .await;
        }

        let (raw, m1) = ws_recv_raw_and_msg(ws1).await;
        p1_raw_frames.push(raw);
        let (_, m2) = ws_recv_raw_and_msg(ws2).await;

        if let ServerMessage::MatchUpdate {
            state,
            valid_actions,
            ..
        } = m1
        {
            if state.active_player != PlayerId::P1 {
                assert!(valid_actions.is_empty());
            }
            p1_state = state;
        }
        if let ServerMessage::MatchUpdate {
            state,
            valid_actions,
            ..
        } = m2
        {
            if state.active_player != PlayerId::P2 {
                assert!(valid_actions.is_empty());
            }
            p2_valid = valid_actions;
            p2_state = state;
        }

        for m in &p2_state.viewer_state().board {
            p2_played_public_cards.insert(m.card_id.clone());
            p2_hidden_class_cards.remove(&m.card_id);
        }
    }

    if !secret_played {
        // The Secret was burned from a full hand, or P1 was defeated before it was drawn.
        if !matches!(p1_state.phase, GamePhase::GameOver { .. }) {
            ws_send_json(
                ws2,
                json!({
                    "type": "game_action",
                    "match_id": match_id,
                    "action": GameAction::Concede { player: PlayerId::P2 }
                }),
            )
            .await;
        }
        for ws in [ws1, ws2] {
            while !matches!(ws_recv_msg(ws).await, ServerMessage::MatchEnded { .. }) {}
        }
        return false;
    }

    // Exhaustively scan ALL raw JSON text frames ever received by P1:
    // ZERO occurrences of any of P2's hidden hand card_ids, ZERO occurrences of `electric_09`,
    // and ZERO occurrences of `"seed"` or `"rng"`.
    for (idx, frame) in p1_raw_frames.iter().enumerate() {
        assert!(
            !frame.contains("electric_09"),
            "LEAK in P1 frame #{idx}: unrevealed opponent Secret `electric_09` appeared in `{frame}`"
        );
        for hidden_id in &p2_hidden_class_cards {
            assert!(
                !frame.contains(hidden_id),
                "LEAK in P1 frame #{idx}: opponent hidden hand card `{hidden_id}` appeared in `{frame}`"
            );
        }
        assert!(
            !frame.contains("\"seed\"") && !frame.contains("\"rng\""),
            "LEAK in P1 frame #{idx}: internal RNG/seed appeared in `{frame}`"
        );
    }
    true
}

/// Test 2: Reconnect within grace window restores exact redacted snapshot + valid_actions and continues match.
#[tokio::test]
async fn reconnect_within_grace_window_restores_exact_redacted_snapshot_and_continues() {
    let config = MatchConfig {
        turn_duration: Duration::from_secs(30),
        rope_warning_before_end: Duration::from_secs(10),
        reconnect_grace: Duration::from_secs(5),
        ai_step_delay: Duration::ZERO,
        ..MatchConfig::default()
    };
    let srv = spawn_test_server(config).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "AshRec", "fire").await;
    let (p2_reg, p2_deck) = create_player_with_starter_deck(&srv.app, "MistyRec", "water").await;

    let (mut ws1, _) = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let (mut ws2, _) = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    ws_send_json(
        &mut ws1,
        json!({ "type": "create_room", "deck_id": p1_deck.id, "board_theme": "cinnabar_volcano" }),
    )
    .await;
    let room_code = match ws_recv_msg(&mut ws1).await {
        ServerMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };

    ws_send_json(
        &mut ws2,
        json!({ "type": "join_room", "room_code": room_code, "deck_id": p2_deck.id }),
    )
    .await;

    let (match_id, started_board_theme) = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted {
            match_id,
            board_theme,
            ..
        } => {
            assert!(
                all_hero_classes()
                    .iter()
                    .any(|c| c.board_theme_id == board_theme),
                "expected official random board theme, got {board_theme:?}"
            );
            assert_ne!(board_theme, "cinnabar_volcano");
            (match_id, board_theme)
        }
        other => panic!("expected MatchStarted for P1, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    // Complete mulligan for both players.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan { player: PlayerId::P1, replace_indices: vec![] }
        }),
    )
    .await;
    let _ = ws_recv_msg(&mut ws1).await;
    let _ = ws_recv_msg(&mut ws2).await;

    ws_send_json(
        &mut ws2,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan { player: PlayerId::P2, replace_indices: vec![] }
        }),
    )
    .await;

    let (mut p1_state, mut p1_valid) = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate {
            state,
            valid_actions,
            ..
        } => (state, valid_actions),
        other => panic!("expected MatchUpdate for P1, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    // Advance until it is P1's turn with at least 2 mana so we can mutate state (e.g. play a card or hero power).
    while p1_state.active_player != PlayerId::P1 || p1_state.viewer_state().mana < 2 {
        let active = p1_state.active_player;
        let active_ws = if active == PlayerId::P1 {
            &mut ws1
        } else {
            &mut ws2
        };
        ws_send_json(
            active_ws,
            json!({
                "type": "game_action",
                "match_id": match_id,
                "action": GameAction::EndTurn { player: active }
            }),
        )
        .await;
        if let ServerMessage::MatchUpdate {
            state,
            valid_actions,
            ..
        } = ws_recv_msg(&mut ws1).await
        {
            p1_state = state;
            p1_valid = valid_actions;
        }
        let _ = ws_recv_msg(&mut ws2).await;
    }

    // Use the hero power to change health and mana. A random card could leave a Discover pending.
    if let Some(va) = p1_valid
        .iter()
        .find(|va| matches!(va.action, GameAction::UseHeroPower { .. }))
    {
        ws_send_json(
            &mut ws1,
            json!({
                "type": "game_action",
                "match_id": match_id,
                "action": va.action
            }),
        )
        .await;
        if let ServerMessage::MatchUpdate {
            state,
            valid_actions,
            ..
        } = ws_recv_msg(&mut ws1).await
        {
            p1_state = state;
            p1_valid = valid_actions;
        }
        let _ = ws_recv_msg(&mut ws2).await;
    }

    // Drop P1's WS socket mid-match!
    drop(ws1);

    // P2 must be notified that P1 disconnected with grace window metadata.
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::OpponentDisconnected {
            match_id: mid,
            player,
            grace_seconds,
            ..
        } => {
            assert_eq!(mid, match_id);
            assert_eq!(player, PlayerId::P1);
            assert_eq!(grace_seconds, 5);
        }
        other => panic!("expected OpponentDisconnected for P2, got {other:?}"),
    }

    // Verify GET /api/matches/active reports P1's active match.
    let active_resp = get_active_match(&srv.app, &p1_reg.session_token).await;
    assert_eq!(active_resp.active_match_id.as_deref(), Some(match_id.as_str()));

    // P1 reconnects within grace window using the same session token.
    let (mut ws1_reconnected, auth_active_id) =
        ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    assert_eq!(auth_active_id.as_deref(), Some(match_id.as_str()));

    // P1 immediately receives MatchReconnected with exact redacted snapshot + valid_actions + timers.
    match ws_recv_msg(&mut ws1_reconnected).await {
        ServerMessage::MatchReconnected {
            match_id: rec_mid,
            your_player_id,
            seat,
            board_theme,
            state: rec_state,
            valid_actions: rec_valid,
            turn_remaining_ms,
            rope_remaining_ms,
            ..
        } => {
            assert_eq!(rec_mid, match_id);
            assert_eq!(your_player_id, PlayerId::P1);
            assert_eq!(seat, PlayerId::P1);
            assert_eq!(board_theme, started_board_theme);
            assert_eq!(rec_state, p1_state);
            assert_eq!(
                rec_state.viewer_state().hero.type_burst_charges,
                p1_state.viewer_state().hero.type_burst_charges
            );
            assert_eq!(rec_state.viewer_state().mana, p1_state.viewer_state().mana);
            assert_eq!(rec_state.viewer_state().hand, p1_state.viewer_state().hand);
            assert_eq!(rec_state.viewer_state().board, p1_state.viewer_state().board);
            assert!(rec_state.opponent_state().hand.is_empty());
            assert_eq!(rec_valid, p1_valid);
            assert!(turn_remaining_ms > 0 && turn_remaining_ms <= 30_000);
            assert!(rope_remaining_ms.is_some());
        }
        other => panic!("expected MatchReconnected for P1, got {other:?}"),
    }

    // P2 receives OpponentReconnected.
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::OpponentReconnected {
            match_id: mid,
            player,
        } => {
            assert_eq!(mid, match_id);
            assert_eq!(player, PlayerId::P1);
        }
        other => panic!("expected OpponentReconnected for P2, got {other:?}"),
    }

    // Match continues cleanly on the reconnected socket!
    let prev_turn = p1_state.turn_number;
    ws_send_json(
        &mut ws1_reconnected,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::EndTurn { player: PlayerId::P1 }
        }),
    )
    .await;

    match ws_recv_msg(&mut ws1_reconnected).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(state.turn_number, prev_turn + 1);
            assert_eq!(state.active_player, PlayerId::P2);
        }
        other => panic!("expected MatchUpdate on reconnected P1 socket, got {other:?}"),
    }
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(state.turn_number, prev_turn + 1);
            assert_eq!(state.active_player, PlayerId::P2);
        }
        other => panic!("expected MatchUpdate on P2 socket after P1 reconnect, got {other:?}"),
    }
}

/// Test 3: Grace window expiry awards opponent victory by forfeit and settles rewards cleanly.
#[tokio::test]
async fn grace_window_expiry_forfeits_match_and_settles_rewards() {
    let config = MatchConfig {
        turn_duration: Duration::from_secs(30),
        rope_warning_before_end: Duration::from_secs(10),
        reconnect_grace: Duration::from_millis(250),
        ai_step_delay: Duration::ZERO,
        ..MatchConfig::default()
    };
    let srv = spawn_test_server(config).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "AshForfeit", "fire").await;
    let (p2_reg, p2_deck) =
        create_player_with_starter_deck(&srv.app, "MistyForfeit", "water").await;
    let p1_gold_before = get_economy_status(&srv.app, &p1_reg.session_token).await.gold;
    let p2_gold_before = get_economy_status(&srv.app, &p2_reg.session_token).await.gold;

    let (mut ws1, _) = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let (mut ws2, _) = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    ws_send_json(
        &mut ws1,
        json!({ "type": "create_room", "deck_id": p1_deck.id }),
    )
    .await;
    let room_code = match ws_recv_msg(&mut ws1).await {
        ServerMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };

    ws_send_json(
        &mut ws2,
        json!({ "type": "join_room", "room_code": room_code, "deck_id": p2_deck.id }),
    )
    .await;
    let match_id = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted { match_id, .. } => match_id,
        other => panic!("expected MatchStarted, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    // Complete mulligan.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan { player: PlayerId::P1, replace_indices: vec![] }
        }),
    )
    .await;
    let _ = ws_recv_msg(&mut ws1).await;
    let _ = ws_recv_msg(&mut ws2).await;

    ws_send_json(
        &mut ws2,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan { player: PlayerId::P2, replace_indices: vec![] }
        }),
    )
    .await;

    let mut cur_state = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, .. } => state,
        other => panic!("expected MatchUpdate, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    // Advance to turn 4 so anti-farm floor is satisfied when P1 forfeits by disconnect.
    while cur_state.turn_number < 4 {
        let active = cur_state.active_player;
        let active_ws = if active == PlayerId::P1 {
            &mut ws1
        } else {
            &mut ws2
        };
        ws_send_json(
            active_ws,
            json!({
                "type": "game_action",
                "match_id": match_id,
                "action": GameAction::EndTurn { player: active }
            }),
        )
        .await;
        if let ServerMessage::MatchUpdate { state, .. } = ws_recv_msg(&mut ws1).await {
            cur_state = state;
        }
        let _ = ws_recv_msg(&mut ws2).await;
    }

    // Drop P1's socket and let the 250ms grace window expire.
    drop(ws1);

    match ws_recv_msg(&mut ws2).await {
        ServerMessage::OpponentDisconnected {
            player, grace_ms, ..
        } => {
            assert_eq!(player, PlayerId::P1);
            assert_eq!(grace_ms, 250);
        }
        other => panic!("expected OpponentDisconnected, got {other:?}"),
    }

    // Wait for forfeit GameOver update and MatchEnded.
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(
                state.phase,
                GamePhase::GameOver {
                    winner: Some(PlayerId::P2)
                }
            );
        }
        other => panic!("expected GameOver MatchUpdate on forfeit, got {other:?}"),
    }

    match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchEnded {
            match_id: mid,
            winner,
            reason,
            turns_played,
            reward,
            ..
        } => {
            assert_eq!(mid, match_id);
            assert_eq!(winner, Some(PlayerId::P2));
            assert_eq!(reason, MatchEndReason::DisconnectForfeit);
            assert!(turns_played >= 4);
            let r = reward.expect("expected reward breakdown in MatchEnded");
            assert!(r.eligible);
            assert!(!r.anti_farm_blocked);
            assert_eq!(r.gold_earned, PVP_WIN_GOLD);
            assert_eq!(r.new_gold_balance, p2_gold_before + PVP_WIN_GOLD);
            assert!(!r.quest_updates.is_empty());
        }
        other => panic!("expected MatchEnded(DisconnectForfeit), got {other:?}"),
    }

    // Verify SQLite balances for both winner (P2) and forfeited loser (P1).
    let p2_econ = get_economy_status(&srv.app, &p2_reg.session_token).await;
    let p1_econ = get_economy_status(&srv.app, &p1_reg.session_token).await;
    assert_eq!(p2_econ.gold, p2_gold_before + PVP_WIN_GOLD);
    assert_eq!(p1_econ.gold, p1_gold_before + PVP_LOSS_GOLD);

    // Active match should be cleaned up.
    assert_eq!(
        get_active_match(&srv.app, &p2_reg.session_token)
            .await
            .active_match_id,
        None
    );
}

/// Test 4: Atomic reward settlement & idempotency (no double-credit) for both PvP and AI matches.
#[tokio::test]
async fn atomic_reward_settlement_and_idempotency_for_pvp_and_ai() {
    let srv = spawn_test_server(MatchConfig {
        ai_step_delay: Duration::ZERO,
        ..MatchConfig::default()
    })
    .await;

    // --- Part A: PvP Match (>= 4 turns -> Concede) ---
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "AshSettle", "fire").await;
    let (p2_reg, p2_deck) =
        create_player_with_starter_deck(&srv.app, "MistySettle", "water").await;
    let p1_gold_before = get_economy_status(&srv.app, &p1_reg.session_token).await.gold;
    let p2_gold_before = get_economy_status(&srv.app, &p2_reg.session_token).await.gold;

    let (mut ws1, _) = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let (mut ws2, _) = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    ws_send_json(
        &mut ws1,
        json!({ "type": "create_room", "deck_id": p1_deck.id }),
    )
    .await;
    let room_code = match ws_recv_msg(&mut ws1).await {
        ServerMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };
    ws_send_json(
        &mut ws2,
        json!({ "type": "join_room", "room_code": room_code, "deck_id": p2_deck.id }),
    )
    .await;
    let pvp_match_id = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted { match_id, .. } => match_id,
        other => panic!("expected MatchStarted, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    // Mulligan both.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "game_action",
            "match_id": pvp_match_id,
            "action": GameAction::Mulligan { player: PlayerId::P1, replace_indices: vec![] }
        }),
    )
    .await;
    let _ = ws_recv_msg(&mut ws1).await;
    let _ = ws_recv_msg(&mut ws2).await;

    ws_send_json(
        &mut ws2,
        json!({
            "type": "game_action",
            "match_id": pvp_match_id,
            "action": GameAction::Mulligan { player: PlayerId::P2, replace_indices: vec![] }
        }),
    )
    .await;
    let mut state = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, .. } => state,
        other => panic!("expected MatchUpdate, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    // Play to turn 4.
    while state.turn_number < 4 {
        let active = state.active_player;
        let active_ws = if active == PlayerId::P1 {
            &mut ws1
        } else {
            &mut ws2
        };
        ws_send_json(
            active_ws,
            json!({
                "type": "game_action",
                "match_id": pvp_match_id,
                "action": GameAction::EndTurn { player: active }
            }),
        )
        .await;
        if let ServerMessage::MatchUpdate { state: s, .. } = ws_recv_msg(&mut ws1).await {
            state = s;
        }
        let _ = ws_recv_msg(&mut ws2).await;
    }

    // P2 concedes on turn 4 -> P1 wins PvP match!
    ws_send_json(
        &mut ws2,
        json!({
            "type": "game_action",
            "match_id": pvp_match_id,
            "action": GameAction::Concede { player: PlayerId::P2 }
        }),
    )
    .await;

    let _ = ws_recv_msg(&mut ws1).await; // MatchUpdate(GameOver)
    let _ = ws_recv_msg(&mut ws2).await; // MatchUpdate(GameOver)

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchEnded {
            winner,
            reason,
            reward,
            ..
        } => {
            assert_eq!(winner, Some(PlayerId::P1));
            assert_eq!(reason, MatchEndReason::Concede);
            let r = reward.expect("P1 reward summary");
            assert!(r.eligible);
            assert_eq!(r.gold_earned, PVP_WIN_GOLD);
            assert_eq!(r.new_gold_balance, p1_gold_before + PVP_WIN_GOLD);
            assert!(
                r.quest_updates
                    .iter()
                    .any(|q| q.quest_type == "play_matches" && q.progress == 1),
                "expected play_matches progress update, got {:?}",
                r.quest_updates
            );
            assert!(
                r.quest_updates
                    .iter()
                    .any(|q| q.quest_type == "win_matches" && q.progress == 1),
                "expected win_matches progress update, got {:?}",
                r.quest_updates
            );
        }
        other => panic!("expected MatchEnded for P1, got {other:?}"),
    }

    match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchEnded {
            winner,
            reason,
            reward,
            ..
        } => {
            assert_eq!(winner, Some(PlayerId::P1));
            assert_eq!(reason, MatchEndReason::Concede);
            let r = reward.expect("P2 reward summary");
            assert!(r.eligible);
            assert_eq!(r.gold_earned, PVP_LOSS_GOLD);
            assert_eq!(r.new_gold_balance, p2_gold_before + PVP_LOSS_GOLD);
            assert!(
                r.quest_updates
                    .iter()
                    .any(|q| q.quest_type == "play_matches" && q.progress == 1),
                "expected play_matches progress update for loser, got {:?}",
                r.quest_updates
            );
            assert!(
                !r.quest_updates.iter().any(|q| q.quest_type == "win_matches"),
                "loser must not get win_matches progress, got {:?}",
                r.quest_updates
            );
        }
        other => panic!("expected MatchEnded for P2, got {other:?}"),
    }

    // Verify exact SQLite balances.
    assert_eq!(
        get_economy_status(&srv.app, &p1_reg.session_token)
            .await
            .gold,
        p1_gold_before + PVP_WIN_GOLD
    );
    assert_eq!(
        get_economy_status(&srv.app, &p2_reg.session_token)
            .await
            .gold,
        p2_gold_before + PVP_LOSS_GOLD
    );

    // Idempotency check: re-invoking settlement with the same match_id MUST NOT double-credit!
    let replay = settle_match_rewards_idempotent(
        &srv.db,
        &pvp_match_id,
        MatchMode::Pvp,
        "random",
        p1_reg.account.id,
        Some(p2_reg.account.id),
        Some(p1_reg.account.id),
        4,
        10,
    )
    .await
    .expect("idempotent replay settlement");
    assert_eq!(
        replay.get(&p1_reg.account.id).unwrap().new_gold_balance,
        p1_gold_before + PVP_WIN_GOLD
    );
    assert_eq!(
        replay.get(&p2_reg.account.id).unwrap().new_gold_balance,
        p2_gold_before + PVP_LOSS_GOLD
    );
    assert_eq!(
        get_economy_status(&srv.app, &p1_reg.session_token)
            .await
            .gold,
        p1_gold_before + PVP_WIN_GOLD,
        "idempotent settlement must never double-credit winner"
    );
    assert_eq!(
        get_economy_status(&srv.app, &p2_reg.session_token)
            .await
            .gold,
        p2_gold_before + PVP_LOSS_GOLD,
        "idempotent settlement must never double-credit loser"
    );

    // --- Part B: AI Match (>= 4 turns -> Concede) ---
    let (p3_reg, p3_deck) = create_player_with_starter_deck(&srv.app, "LanceAi", "esper").await;
    let p3_gold_before = get_economy_status(&srv.app, &p3_reg.session_token).await.gold;
    let (mut ws3, _) = ws_connect_and_auth(srv.addr, &p3_reg.session_token).await;

    ws_send_json(
        &mut ws3,
        json!({
            "type": "start_ai_match",
            "deck_id": p3_deck.id,
            "ai_class": "water"
        }),
    )
    .await;

    let ai_match_id = match ws_recv_msg(&mut ws3).await {
        ServerMessage::MatchStarted { match_id, .. } => match_id,
        other => panic!("expected MatchStarted for AI match, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws3).await; // AI mulligan

    ws_send_json(
        &mut ws3,
        json!({
            "type": "game_action",
            "match_id": ai_match_id,
            "action": GameAction::Mulligan { player: PlayerId::P1, replace_indices: vec![] }
        }),
    )
    .await;

    let mut conceded = false;
    let ai_ended_reward = loop {
        match ws_recv_msg(&mut ws3).await {
            ServerMessage::MatchUpdate { state, .. } => {
                if !conceded
                    && state.phase == GamePhase::Main
                    && state.active_player == PlayerId::P1
                {
                    if state.turn_number >= 4 {
                        conceded = true;
                        ws_send_json(
                            &mut ws3,
                            json!({
                                "type": "game_action",
                                "match_id": ai_match_id,
                                "action": GameAction::Concede { player: PlayerId::P1 }
                            }),
                        )
                        .await;
                    } else {
                        ws_send_json(
                            &mut ws3,
                            json!({
                                "type": "game_action",
                                "match_id": ai_match_id,
                                "action": GameAction::EndTurn { player: PlayerId::P1 }
                            }),
                        )
                        .await;
                    }
                }
            }
            ServerMessage::MatchEnded { reward, .. } => break reward,
            other => panic!("unexpected msg in AI settlement test: {other:?}"),
        }
    };

    let r3 = ai_ended_reward.expect("expected reward summary in AI MatchEnded");
    assert!(r3.eligible);
    assert_eq!(r3.gold_earned, AI_LOSS_GOLD);
    assert_eq!(r3.new_gold_balance, p3_gold_before + AI_LOSS_GOLD);
    assert_eq!(
        get_economy_status(&srv.app, &p3_reg.session_token)
            .await
            .gold,
        p3_gold_before + AI_LOSS_GOLD
    );
}
