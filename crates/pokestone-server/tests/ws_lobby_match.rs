//! Integration tests for Todo 14: Axum + Tokio WebSocket lobby, Room Code PvP,
//! Quick Match FIFO pairing, AI match hosting, turn rope warning, auto-end-turn,
//! 2-AFK auto-concede, and strict auth handshake enforcement.

use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use pokestone_core::{all_hero_classes, GameAction, GamePhase, PlayerId};
use pokestone_server::auth::{RateLimitConfig, RegisterResponse};
use pokestone_server::db::Db;
use pokestone_server::decks::DeckResponse;
use pokestone_server::economy::MatchMode;
use pokestone_server::ws::protocol::{MatchEndReason, PartnerEmoteKind, ServerMessage};
use pokestone_server::ws::MatchConfig;
use pokestone_server::{build_app_with_config, AppConfig};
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

impl WsClient {
    async fn next(
        &mut self,
    ) -> Option<Result<WsMessage, tokio_tungstenite::tungstenite::Error>> {
        self.stream.next().await
    }
}

struct TestServer {
    addr: SocketAddr,
    app: axum::Router,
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
    let app = build_app_with_config(db, config);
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

/// Registers a new account, opens all 8 welcome packs, and auto-builds a legal 30-card starter deck.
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

async fn ws_recv_msg(ws: &mut WsClient) -> ServerMessage {
    let frame = tokio::time::timeout(Duration::from_secs(5), ws.stream.next())
        .await
        .expect("timed out waiting for ws frame")
        .expect("ws stream ended unexpectedly")
        .expect("ws frame error");
    match frame {
        WsMessage::Text(txt) => {
            let msg: ServerMessage = serde_json::from_str(&txt)
                .unwrap_or_else(|e| panic!("failed to parse ServerMessage `{txt}`: {e}"));
            match &msg {
                ServerMessage::MatchStarted { state_nonce, .. }
                | ServerMessage::MatchUpdate { state_nonce, .. }
                | ServerMessage::MatchReconnected { state_nonce, .. } => {
                    ws.last_nonce = Some(*state_nonce);
                }
                _ => {}
            }
            msg
        }
        other => panic!("expected Text frame, got {other:?}"),
    }
}

async fn ws_connect_and_auth(addr: SocketAddr, session_token: &str) -> WsClient {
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
        ServerMessage::Authenticated { .. } => ws,
        other => panic!("expected Authenticated, got {other:?}"),
    }
}

fn is_valid_official_board_theme(theme: &str) -> bool {
    all_hero_classes()
        .iter()
        .any(|c| c.board_theme_id == theme)
}

#[tokio::test]
async fn room_code_create_join_starts_match_and_progresses_turns() {
    let srv = spawn_test_server(MatchConfig::default()).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Ash", "fire").await;
    let (p2_reg, p2_deck) = create_player_with_starter_deck(&srv.app, "Misty", "water").await;

    let mut ws1 = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let mut ws2 = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    // P1 creates a room; any client-supplied board_theme must be ignored in favor of a random official arena.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "create_room",
            "deck_id": p1_deck.id,
            "board_theme": "cinnabar_volcano"
        }),
    )
    .await;

    let (room_code, room_theme) = match ws_recv_msg(&mut ws1).await {
        ServerMessage::RoomCreated {
            room_code,
            board_theme,
            ..
        } => {
            assert_eq!(room_code.len(), 6);
            assert!(room_code
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()));
            assert!(
                is_valid_official_board_theme(&board_theme),
                "expected official random board theme, got {board_theme:?}"
            );
            assert_ne!(board_theme, "cinnabar_volcano");
            (room_code, board_theme)
        }
        other => panic!("expected RoomCreated, got {other:?}"),
    };

    // P2 attempting to join using P1's deck_id must be rejected with DeckForbidden.
    ws_send_json(
        &mut ws2,
        json!({
            "type": "join_room",
            "room_code": room_code,
            "deck_id": p1_deck.id
        }),
    )
    .await;
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "DeckForbidden"),
        other => panic!("expected DeckForbidden error, got {other:?}"),
    }

    // P2 joins cleanly with its own validated deck.
    ws_send_json(
        &mut ws2,
        json!({
            "type": "join_room",
            "room_code": room_code,
            "deck_id": p2_deck.id
        }),
    )
    .await;

    let (match_id_1, pid_1, theme_1) = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted {
            match_id,
            mode,
            your_player_id,
            board_theme,
            state,
            valid_actions,
            ..
        } => {
            assert_eq!(mode, MatchMode::Pvp);
            assert_eq!(state.phase, GamePhase::Mulligan);
            assert!(!valid_actions.is_empty());
            (match_id, your_player_id, board_theme)
        }
        other => panic!("expected MatchStarted for P1, got {other:?}"),
    };

    let (match_id_2, pid_2, theme_2) = match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchStarted {
            match_id,
            mode,
            your_player_id,
            board_theme,
            state,
            valid_actions,
            ..
        } => {
            assert_eq!(mode, MatchMode::Pvp);
            assert_eq!(state.phase, GamePhase::Mulligan);
            assert!(!valid_actions.is_empty());
            (match_id, your_player_id, board_theme)
        }
        other => panic!("expected MatchStarted for P2, got {other:?}"),
    };

    assert_eq!(match_id_1, match_id_2);
    assert_eq!(pid_1, PlayerId::P1);
    assert_eq!(pid_2, PlayerId::P2);
    assert_eq!(theme_1, room_theme);
    assert_eq!(theme_2, room_theme);

    // Both players submit mulligan.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "game_action",
            "match_id": match_id_1,
            "action": GameAction::Mulligan {
                player: PlayerId::P1,
                replace_indices: vec![]
            }
        }),
    )
    .await;
    let _ = ws_recv_msg(&mut ws1).await;
    let _ = ws_recv_msg(&mut ws2).await;

    ws_send_json(
        &mut ws2,
        json!({
            "type": "game_action",
            "match_id": match_id_1,
            "action": GameAction::Mulligan {
                player: PlayerId::P2,
                replace_indices: vec![0]
            }
        }),
    )
    .await;

    let active_after_mulligan = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, events, .. } => {
            assert_eq!(state.phase, GamePhase::Main);
            assert_eq!(state.turn_number, 1);
            assert!(!events.is_empty());
            state.active_player
        }
        other => panic!("expected MatchUpdate entering Main, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    // Active player ends turn 1; turn_number advances to 2 and active player flips.
    let active_ws = if active_after_mulligan == PlayerId::P1 {
        &mut ws1
    } else {
        &mut ws2
    };
    ws_send_json(
        active_ws,
        json!({
            "type": "game_action",
            "match_id": match_id_1,
            "action": GameAction::EndTurn { player: active_after_mulligan }
        }),
    )
    .await;

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, events, .. } => {
            assert_eq!(state.turn_number, 2);
            assert_eq!(state.active_player, active_after_mulligan.opponent());
            assert!(!events.is_empty());
        }
        other => panic!("expected MatchUpdate on turn 2, got {other:?}"),
    }
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(state.turn_number, 2);
            assert_eq!(state.active_player, active_after_mulligan.opponent());
        }
        other => panic!("expected MatchUpdate for P2 on turn 2, got {other:?}"),
    }
}

#[tokio::test]
async fn quick_match_fifo_pairs_two_clients_and_supports_cancel_queue() {
    let srv = spawn_test_server(MatchConfig::default()).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Red", "electric").await;
    let (p2_reg, p2_deck) = create_player_with_starter_deck(&srv.app, "Blue", "grass").await;

    let mut ws1 = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let mut ws2 = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    // P1 queues, cancels, and re-queues cleanly.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "queue_quick_match",
            "deck_id": p1_deck.id,
            "board_theme": "viridian_forest"
        }),
    )
    .await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::QueueJoined { position } => assert_eq!(position, 1),
        other => panic!("expected QueueJoined, got {other:?}"),
    }

    ws_send_json(&mut ws1, json!({ "type": "cancel_queue" })).await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::QueueCanceled => {}
        other => panic!("expected QueueCanceled, got {other:?}"),
    }

    // Re-queue P1 then P2 -> immediate FIFO match!
    ws_send_json(
        &mut ws1,
        json!({
            "type": "queue_quick_match",
            "deck_id": p1_deck.id,
            "board_theme": "random"
        }),
    )
    .await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::QueueJoined { position } => assert_eq!(position, 1),
        other => panic!("expected QueueJoined, got {other:?}"),
    }

    ws_send_json(
        &mut ws2,
        json!({
            "type": "queue_quick_match",
            "deck_id": p2_deck.id,
            "board_theme": "indigo_plateau"
        }),
    )
    .await;

    let (m1, pid1, theme_1) = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted {
            match_id,
            mode,
            your_player_id,
            board_theme,
            ..
        } => {
            assert_eq!(mode, MatchMode::Pvp);
            assert!(
                is_valid_official_board_theme(&board_theme),
                "expected official random board theme, got {board_theme:?}"
            );
            assert_ne!(board_theme, "indigo_plateau");
            (match_id, your_player_id, board_theme)
        }
        other => panic!("expected MatchStarted for P1, got {other:?}"),
    };

    let (m2, pid2, theme_2) = match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchStarted {
            match_id,
            mode,
            your_player_id,
            board_theme,
            ..
        } => {
            assert_eq!(mode, MatchMode::Pvp);
            assert!(
                is_valid_official_board_theme(&board_theme),
                "expected official random board theme, got {board_theme:?}"
            );
            (match_id, your_player_id, board_theme)
        }
        other => panic!("expected MatchStarted for P2, got {other:?}"),
    };

    assert_eq!(m1, m2);
    assert_eq!(pid1, PlayerId::P1);
    assert_eq!(pid2, PlayerId::P2);
    assert_eq!(theme_1, theme_2);
}

#[tokio::test]
async fn ai_match_completes_mulligan_and_multi_turn_progression() {
    let srv = spawn_test_server(MatchConfig {
        ai_step_delay: Duration::ZERO,
        ..MatchConfig::default()
    })
    .await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Lance", "esper").await;
    let mut ws = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;

    ws_send_json(
        &mut ws,
        json!({
            "type": "start_ai_match",
            "deck_id": p1_deck.id,
            "board_theme": "cerulean_gym",
            "ai_class": "water"
        }),
    )
    .await;

    let match_id = match ws_recv_msg(&mut ws).await {
        ServerMessage::MatchStarted {
            match_id,
            mode,
            your_player_id,
            opponent_class,
            state,
            ..
        } => {
            assert_eq!(mode, MatchMode::Ai);
            assert_eq!(your_player_id, PlayerId::P1);
            assert_eq!(opponent_class, "water");
            assert_eq!(state.phase, GamePhase::Mulligan);
            match_id
        }
        other => panic!("expected MatchStarted for AI match, got {other:?}"),
    };

    // AI immediately submits its mulligan; drain that MatchUpdate.
    match ws_recv_msg(&mut ws).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert!(state.player(PlayerId::P2).mulligan_done);
        }
        other => panic!("expected AI mulligan MatchUpdate, got {other:?}"),
    }

    // Human submits mulligan.
    ws_send_json(
        &mut ws,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan {
                player: PlayerId::P1,
                replace_indices: vec![]
            }
        }),
    )
    .await;

    // Wait until it's P1's turn in Main phase (AI may go first if it won the coin flip).
    let mut latest_turn = 0_u32;
    let mut human_turns_played = 0_u32;

    loop {
        match ws_recv_msg(&mut ws).await {
            ServerMessage::MatchUpdate {
                state,
                valid_actions,
                ..
            } => {
                latest_turn = state.turn_number;
                if matches!(state.phase, GamePhase::GameOver { .. }) {
                    break;
                }
                if state.phase == GamePhase::Main && state.active_player == PlayerId::P1 {
                    if human_turns_played >= 3 {
                        break;
                    }
                    // Pick a legal non-concede action if available, or end turn.
                    // Always resolve pending Discover choices first before playing cards or ending turn.
                    let chosen = valid_actions
                        .iter()
                        .find(|va| matches!(va.action, GameAction::ChooseDiscover { .. }))
                        .or_else(|| {
                            valid_actions.iter().find(|va| {
                                matches!(
                                    va.action,
                                    GameAction::PlayCard { .. } | GameAction::UseHeroPower { .. }
                                )
                            })
                        })
                        .map(|va| va.action.clone())
                        .unwrap_or(GameAction::EndTurn {
                            player: PlayerId::P1,
                        });

                    let ended_turn = matches!(chosen, GameAction::EndTurn { .. });
                    ws_send_json(
                        &mut ws,
                        json!({
                            "type": "game_action",
                            "match_id": match_id,
                            "action": chosen
                        }),
                    )
                    .await;
                    if ended_turn {
                        human_turns_played += 1;
                    }
                }
            }
            ServerMessage::MatchEnded { .. } => break,
            other => panic!("unexpected server message during AI match: {other:?}"),
        }
    }

    assert!(
        latest_turn >= 5,
        "expected multi-turn AI match progression (turn >= 5), reached turn {latest_turn}"
    );
}

#[tokio::test]
async fn turn_timer_emits_rope_warning_auto_ends_turn_and_auto_concedes_after_two_afks() {
    let fast_config = MatchConfig {
        turn_duration: Duration::from_millis(220),
        rope_warning_before_end: Duration::from_millis(80),
        max_consecutive_afk_turns: 2,
        ai_step_delay: Duration::ZERO,
        auth_handshake_timeout: Duration::from_secs(5),
        ..MatchConfig::default()
    };
    let srv = spawn_test_server(fast_config).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Brock", "steel_rock").await;
    let (p2_reg, p2_deck) = create_player_with_starter_deck(&srv.app, "Erika", "grass").await;

    let mut ws1 = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let mut ws2 = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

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

    // Both players complete mulligan.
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

    let afk_player = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(state.phase, GamePhase::Main);
            state.active_player
        }
        other => panic!("expected MatchUpdate entering Main, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;
    let active_responder = afk_player.opponent();

    // AFK Turn #1: afk_player does nothing -> expect RopeWarning, TurnTimedOut(afk=1, auto_conceded=false), MatchUpdate(turn flipped).
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::RopeWarning {
            player,
            remaining_ms,
            ..
        } => {
            assert_eq!(player, afk_player);
            assert_eq!(remaining_ms, 80);
        }
        other => panic!("expected RopeWarning #1, got {other:?}"),
    }
    let _ = ws_recv_msg(&mut ws2).await;

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::TurnTimedOut {
            player,
            consecutive_afk_turns,
            auto_conceded,
            ..
        } => {
            assert_eq!(player, afk_player);
            assert_eq!(consecutive_afk_turns, 1);
            assert!(!auto_conceded);
        }
        other => panic!("expected TurnTimedOut #1, got {other:?}"),
    }
    let _ = ws_recv_msg(&mut ws2).await;

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(state.active_player, active_responder);
            assert_eq!(state.turn_number, 2);
        }
        other => panic!("expected MatchUpdate after auto-end-turn, got {other:?}"),
    }
    let _ = ws_recv_msg(&mut ws2).await;

    // Active responder promptly ends their turn so control returns to afk_player.
    let responder_ws = if active_responder == PlayerId::P1 {
        &mut ws1
    } else {
        &mut ws2
    };
    ws_send_json(
        responder_ws,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::EndTurn { player: active_responder }
        }),
    )
    .await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(state.active_player, afk_player);
            assert_eq!(state.turn_number, 3);
        }
        other => panic!("expected MatchUpdate returning to afk_player, got {other:?}"),
    }
    let _ = ws_recv_msg(&mut ws2).await;

    // AFK Turn #2: afk_player again does nothing -> RopeWarning, TurnTimedOut(afk=2, auto_conceded=true), MatchUpdate(GameOver), MatchEnded(AfkAutoConcede).
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::RopeWarning { player, .. } => assert_eq!(player, afk_player),
        other => panic!("expected RopeWarning #2, got {other:?}"),
    }
    let _ = ws_recv_msg(&mut ws2).await;

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::TurnTimedOut {
            player,
            consecutive_afk_turns,
            auto_conceded,
            ..
        } => {
            assert_eq!(player, afk_player);
            assert_eq!(consecutive_afk_turns, 2);
            assert!(auto_conceded);
        }
        other => panic!("expected TurnTimedOut #2 with auto_conceded=true, got {other:?}"),
    }
    let _ = ws_recv_msg(&mut ws2).await;

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert_eq!(
                state.phase,
                GamePhase::GameOver {
                    winner: Some(active_responder)
                }
            );
        }
        other => panic!("expected GameOver MatchUpdate, got {other:?}"),
    }
    let _ = ws_recv_msg(&mut ws2).await;

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchEnded { winner, reason, .. } => {
            assert_eq!(winner, Some(active_responder));
            assert_eq!(reason, MatchEndReason::AfkAutoConcede);
        }
        other => panic!("expected MatchEnded(AfkAutoConcede), got {other:?}"),
    }
}

#[tokio::test]
async fn rejects_unauthenticated_frames_query_auth_invalid_token_and_invalid_room_code() {
    let srv = spawn_test_server(MatchConfig::default()).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Sabrina", "ghost").await;

    // 1. Query-string credentials MUST be rejected before WebSocket upgrade.
    let bad_query_url = format!("ws://{}/ws?session_token={}", srv.addr, p1_reg.session_token);
    let err = connect_async(&bad_query_url)
        .await
        .expect_err("query-string session_token must be rejected");
    let err_str = err.to_string();
    assert!(
        err_str.contains("400"),
        "expected HTTP 400 rejecting query-string auth, got: {err_str}"
    );

    let bad_secret_url = format!("ws://{}/ws?secret_key={}", srv.addr, p1_reg.secret_key);
    let err2 = connect_async(&bad_secret_url)
        .await
        .expect_err("query-string secret_key must be rejected");
    assert!(
        err2.to_string().contains("400"),
        "expected HTTP 400 rejecting query-string secret_key, got: {err2}"
    );

    // 2. Sending an unauthenticated frame first returns structured error + clean socket close.
    let mut ws_unauth = ws_connect(srv.addr).await;
    ws_send_json(
        &mut ws_unauth,
        json!({ "type": "create_room", "deck_id": p1_deck.id }),
    )
    .await;
    match ws_recv_msg(&mut ws_unauth).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "unauthenticated"),
        other => panic!("expected unauthenticated error frame, got {other:?}"),
    }
    let next_after_err = tokio::time::timeout(Duration::from_secs(2), ws_unauth.next())
        .await
        .expect("socket should close promptly");
    assert!(
        matches!(next_after_err, None | Some(Ok(WsMessage::Close(_)))),
        "expected clean close after unauthenticated frame, got {next_after_err:?}"
    );

    // 3. Invalid session token in auth frame returns invalid_session error + clean socket close.
    let mut ws_bad_tok = ws_connect(srv.addr).await;
    ws_send_json(
        &mut ws_bad_tok,
        json!({ "type": "auth", "session_token": "pksess_definitely_invalid" }),
    )
    .await;
    match ws_recv_msg(&mut ws_bad_tok).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "invalid_session"),
        other => panic!("expected invalid_session error frame, got {other:?}"),
    }
    let next_after_bad = tokio::time::timeout(Duration::from_secs(2), ws_bad_tok.next())
        .await
        .expect("socket should close promptly");
    assert!(
        matches!(next_after_bad, None | Some(Ok(WsMessage::Close(_)))),
        "expected clean close after invalid_session, got {next_after_bad:?}"
    );

    // 4. Valid auth + non-existent room code returns structured room_not_found error.
    let mut ws_ok = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    ws_send_json(
        &mut ws_ok,
        json!({
            "type": "join_room",
            "room_code": "ZZZZZZ",
            "deck_id": p1_deck.id
        }),
    )
    .await;
    match ws_recv_msg(&mut ws_ok).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, "room_not_found"),
        other => panic!("expected room_not_found error frame, got {other:?}"),
    }
}

#[tokio::test]
async fn ai_match_rearms_turn_timer_and_tracks_afk_after_ai_turn() {
    let fast_config = MatchConfig {
        turn_duration: Duration::from_millis(220),
        rope_warning_before_end: Duration::from_millis(80),
        max_consecutive_afk_turns: 2,
        ai_step_delay: Duration::ZERO,
        auth_handshake_timeout: Duration::from_secs(5),
        ..MatchConfig::default()
    };
    let srv = spawn_test_server(fast_config).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Gary", "fire").await;
    let mut ws = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;

    ws_send_json(
        &mut ws,
        json!({
            "type": "start_ai_match",
            "deck_id": p1_deck.id,
            "board_theme": "cerulean_gym",
            "ai_class": "water"
        }),
    )
    .await;

    let match_id = match ws_recv_msg(&mut ws).await {
        ServerMessage::MatchStarted { match_id, .. } => match_id,
        other => panic!("expected MatchStarted for AI match, got {other:?}"),
    };

    // Drain AI mulligan update.
    match ws_recv_msg(&mut ws).await {
        ServerMessage::MatchUpdate { state, .. } => {
            assert!(state.player(PlayerId::P2).mulligan_done);
        }
        other => panic!("expected AI mulligan MatchUpdate, got {other:?}"),
    }

    // Human submits mulligan.
    ws_send_json(
        &mut ws,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::Mulligan {
                player: PlayerId::P1,
                replace_indices: vec![]
            }
        }),
    )
    .await;

    // Wait for the human's first Main-phase turn (AI may have gone first).
    let first_human_turn = loop {
        match ws_recv_msg(&mut ws).await {
            ServerMessage::MatchUpdate { state, .. }
                if state.phase == GamePhase::Main && state.active_player == PlayerId::P1 =>
            {
                break state.turn_number;
            }
            ServerMessage::MatchUpdate { .. } => {}
            other => panic!("unexpected message before first human turn: {other:?}"),
        }
    };

    // Human promptly ends turn 1; AI completes its turn and returns control to P1.
    ws_send_json(
        &mut ws,
        json!({
            "type": "game_action",
            "match_id": match_id,
            "action": GameAction::EndTurn {
                player: PlayerId::P1
            }
        }),
    )
    .await;

    // Wait for the human's second Main-phase turn after the AI finishes.
    let second_human_turn = loop {
        match ws_recv_msg(&mut ws).await {
            ServerMessage::MatchUpdate { state, .. }
                if state.phase == GamePhase::Main
                    && state.active_player == PlayerId::P1
                    && state.turn_number > first_human_turn =>
            {
                break state.turn_number;
            }
            ServerMessage::MatchUpdate { .. } => {}
            other => panic!("unexpected message waiting for second human turn: {other:?}"),
        }
    };

    // Human now goes AFK on turn 2: rope warning and AFK turn timeout MUST fire.
    match ws_recv_msg(&mut ws).await {
        ServerMessage::RopeWarning {
            player,
            turn_number,
            remaining_ms,
            ..
        } => {
            assert_eq!(player, PlayerId::P1);
            assert_eq!(turn_number, second_human_turn);
            assert_eq!(remaining_ms, 80);
        }
        other => panic!("expected RopeWarning on human's second turn in AI match, got {other:?}"),
    }

    match ws_recv_msg(&mut ws).await {
        ServerMessage::TurnTimedOut {
            player,
            turn_number,
            consecutive_afk_turns,
            auto_conceded,
            ..
        } => {
            assert_eq!(player, PlayerId::P1);
            assert_eq!(turn_number, second_human_turn);
            assert_eq!(consecutive_afk_turns, 1);
            assert!(!auto_conceded);
        }
        other => panic!("expected TurnTimedOut on human's second turn in AI match, got {other:?}"),
    }
}

/// An opponent who never answers the mulligan cannot hold the match: the timer keeps both hands.
#[tokio::test]
async fn unanswered_mulligan_keeps_the_hand_and_starts_the_match() {
    let srv = spawn_test_server(MatchConfig {
        turn_duration: Duration::from_millis(220),
        rope_warning_before_end: Duration::from_millis(80),
        ..MatchConfig::default()
    })
    .await;
    let (reg, deck) = create_player_with_starter_deck(&srv.app, "Brock", "steel_rock").await;
    let mut ws = ws_connect_and_auth(srv.addr, &reg.session_token).await;

    ws_send_json(&mut ws, json!({ "type": "start_ai_match", "deck_id": deck.id })).await;
    let opening_hand = match ws_recv_msg(&mut ws).await {
        ServerMessage::MatchStarted { state, .. } => state.viewer_state().hand.clone(),
        other => panic!("expected MatchStarted, got {other:?}"),
    };

    loop {
        match ws_recv_msg(&mut ws).await {
            ServerMessage::MatchUpdate { state, .. } if state.phase == GamePhase::Main => {
                assert!(state.viewer_state().mulligan_done);
                assert!(state.viewer_state().hand.starts_with(&opening_hand));
                break;
            }
            ServerMessage::MatchUpdate { .. } => {}
            other => panic!("expected the mulligan to time out, got {other:?}"),
        }
    }
}

/// Starting a new match gives up the old one, so its opponent is not left waiting.
#[tokio::test]
async fn starting_another_match_concedes_the_previous_one() {
    let srv = spawn_test_server(MatchConfig::default()).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Brock", "steel_rock").await;
    let (p2_reg, p2_deck) = create_player_with_starter_deck(&srv.app, "Erika", "grass").await;
    let mut ws1 = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let mut ws2 = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    ws_send_json(&mut ws1, json!({ "type": "create_room", "deck_id": p1_deck.id })).await;
    let room_code = match ws_recv_msg(&mut ws1).await {
        ServerMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };
    ws_send_json(
        &mut ws2,
        json!({ "type": "join_room", "room_code": room_code, "deck_id": p2_deck.id }),
    )
    .await;
    let first_match = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted { match_id, .. } => match_id,
        other => panic!("expected MatchStarted, got {other:?}"),
    };
    let _ = ws_recv_msg(&mut ws2).await;

    ws_send_json(&mut ws1, json!({ "type": "start_ai_match", "deck_id": p1_deck.id })).await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted { match_id, .. } => assert_ne!(match_id, first_match),
        other => panic!("expected the AI match to start, got {other:?}"),
    }

    loop {
        match ws_recv_msg(&mut ws2).await {
            ServerMessage::MatchEnded {
                match_id, winner, ..
            } => {
                assert_eq!(match_id, first_match);
                assert_eq!(winner, Some(PlayerId::P2));
                break;
            }
            ServerMessage::MatchUpdate { .. } => {}
            other => panic!("expected the first match to end, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn ranked_match_ignores_client_board_theme_and_assigns_shared_valid_random_theme() {
    let srv = spawn_test_server(MatchConfig::default()).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Cynthia", "esper").await;
    let (p2_reg, p2_deck) = create_player_with_starter_deck(&srv.app, "Steven", "steel_rock").await;

    let mut ws1 = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let mut ws2 = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

    ws_send_json(
        &mut ws1,
        json!({
            "type": "queue_ranked_match",
            "deck_id": p1_deck.id,
            "board_theme": "custom_override_attempt"
        }),
    )
    .await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::QueueJoined { position } => assert_eq!(position, 1),
        other => panic!("expected QueueJoined, got {other:?}"),
    }

    ws_send_json(
        &mut ws2,
        json!({
            "type": "queue_ranked_match",
            "deck_id": p2_deck.id,
            "board_theme": "another_override_attempt"
        }),
    )
    .await;

    let (m1, theme_1) = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted {
            match_id,
            mode,
            board_theme,
            ..
        } => {
            assert_eq!(mode, MatchMode::Ranked);
            assert!(
                is_valid_official_board_theme(&board_theme),
                "expected official random board theme, got {board_theme:?}"
            );
            assert_ne!(board_theme, "custom_override_attempt");
            assert_ne!(board_theme, "another_override_attempt");
            (match_id, board_theme)
        }
        other => panic!("expected MatchStarted for P1, got {other:?}"),
    };

    let (m2, theme_2) = match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchStarted {
            match_id,
            mode,
            board_theme,
            ..
        } => {
            assert_eq!(mode, MatchMode::Ranked);
            assert!(
                is_valid_official_board_theme(&board_theme),
                "expected official random board theme, got {board_theme:?}"
            );
            (match_id, board_theme)
        }
        other => panic!("expected MatchStarted for P2, got {other:?}"),
    };

    assert_eq!(m1, m2);
    assert_eq!(theme_1, theme_2);
}

#[tokio::test]
async fn pvp_match_syncs_partner_pokemon_and_relays_partner_emotes_with_cooldown() {
    let srv = spawn_test_server(MatchConfig::default()).await;
    let (p1_reg, p1_deck) = create_player_with_starter_deck(&srv.app, "Ash", "fire").await;
    let (p2_reg, p2_deck) = create_player_with_starter_deck(&srv.app, "Misty", "water").await;

    let mut ws1 = ws_connect_and_auth(srv.addr, &p1_reg.session_token).await;
    let mut ws2 = ws_connect_and_auth(srv.addr, &p2_reg.session_token).await;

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

    let (match_id, p1_pid) = match ws_recv_msg(&mut ws1).await {
        ServerMessage::MatchStarted {
            match_id,
            your_player_id,
            your_partner,
            opponent_partner,
            ..
        } => {
            assert_eq!(your_partner.dex_id, 6); // Fire starter Charizard
            assert_eq!(opponent_partner.dex_id, 130); // Water starter Gyarados
            (match_id, your_player_id)
        }
        other => panic!("expected MatchStarted for P1, got {other:?}"),
    };
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::MatchStarted {
            your_partner,
            opponent_partner,
            ..
        } => {
            assert_eq!(your_partner.dex_id, 130);
            assert_eq!(opponent_partner.dex_id, 6);
        }
        other => panic!("expected MatchStarted for P2, got {other:?}"),
    }

    // P1 sends Greet emote -> both P1 and P2 receive PartnerEmote.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "partner_emote",
            "match_id": match_id,
            "emote": "greet"
        }),
    )
    .await;

    match ws_recv_msg(&mut ws1).await {
        ServerMessage::PartnerEmote { player, emote, .. } => {
            assert_eq!(player, p1_pid);
            assert_eq!(emote, PartnerEmoteKind::Greet);
        }
        other => panic!("expected PartnerEmote echo for P1, got {other:?}"),
    }
    match ws_recv_msg(&mut ws2).await {
        ServerMessage::PartnerEmote { player, emote, .. } => {
            assert_eq!(player, p1_pid);
            assert_eq!(emote, PartnerEmoteKind::Greet);
        }
        other => panic!("expected PartnerEmote relay for P2, got {other:?}"),
    }

    // Immediate second emote from P1 is throttled by the 3s server cooldown; subsequent Ping returns Pong first.
    ws_send_json(
        &mut ws1,
        json!({
            "type": "partner_emote",
            "match_id": match_id,
            "emote": "cheer"
        }),
    )
    .await;
    ws_send_json(&mut ws1, json!({ "type": "ping" })).await;
    match ws_recv_msg(&mut ws1).await {
        ServerMessage::Pong => {}
        other => panic!("expected Pong (throttled emote dropped), got {other:?}"),
    }
}
