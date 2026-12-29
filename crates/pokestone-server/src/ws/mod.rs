//! WebSocket endpoint (`GET /ws`) with mandatory first-frame session-token auth handshake,
//! bounded outbound backpressure channels, 16KB frame limits, per-connection rate limiting,
//! per-account concurrency caps, automatic active-match reconnect resume, and `GET /api/matches/active`.
//!
//! Security invariants:
//! - Credentials (`session_token`, `secret_key`, `token`, `pkst_`) are NEVER accepted in URL query strings.
//! - The first WebSocket frame MUST be `{"type": "auth", "session_token": "..."}`.
//! - Any unauthenticated frame or invalid/expired token receives a structured `error` frame
//!   followed by a clean WebSocket close.

pub mod lobby;
pub mod match_actor;
pub mod protocol;
pub mod redaction;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

use crate::anticheat::hash_ip_and_subnet;
use crate::auth::{
    authenticate_bearer, authenticate_session_token, extract_client_ip, AuthError,
    OptionalConnectInfo,
};
use crate::ws::protocol::{ClientMessage, ServerMessage};
use crate::AppState;

pub use lobby::Lobby;
pub use match_actor::MatchConfig;

/// Bounded outbound WebSocket channel sender preventing OOM from stalled clients.
pub type WsOutTx = mpsc::Sender<ServerMessage>;

/// Maximum queued outbound frames per WebSocket connection before dropping/closing slow readers.
pub const WS_OUTBOUND_CHANNEL_CAPACITY: usize = 256;

/// Non-blocking bounded send helper for WebSocket server messages.
pub(crate) fn send_ws(tx: &WsOutTx, msg: ServerMessage) -> bool {
    tx.try_send(msg).is_ok()
}

#[derive(Debug, Serialize)]
struct QueryAuthErrorBody {
    error: &'static str,
    message: &'static str,
}

/// Response payload for `GET /api/matches/active`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveMatchResponse {
    pub active_match_id: Option<String>,
}

/// `GET /api/matches/active` (authenticated): returns the caller's active match ID, if any.
pub async fn active_match_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ActiveMatchResponse>, AuthError> {
    let account = authenticate_bearer(&state, &headers).await?;
    let active_match_id = state.lobby.active_match_for_account(account.id);
    Ok(Json(ActiveMatchResponse { active_match_id }))
}

/// Checks if a URL query string attempts to pass credentials in the query string.
fn has_forbidden_query_auth(uri: &Uri) -> bool {
    let Some(query) = uri.query() else {
        return false;
    };
    let lower = query.to_ascii_lowercase();
    lower.contains("session_token")
        || lower.contains("secret_key")
        || lower.contains("token=")
        || lower.contains("pkst_")
        || lower.contains("pksess_")
}

/// `GET /ws` WebSocket upgrade handler.
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    OptionalConnectInfo(peer_addr): OptionalConnectInfo,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if has_forbidden_query_auth(&uri) {
        return (
            StatusCode::BAD_REQUEST,
            Json(QueryAuthErrorBody {
                error: "query_auth_forbidden",
                message: "Credentials must be sent in the first WebSocket auth frame, never in the URL query string.",
            }),
        )
            .into_response();
    }

    let client_ip = extract_client_ip(&headers, peer_addr);
    let upgrade_limit = state.config.rate_limit.login_max.max(60);
    if !state.rate_limiter.check_and_record(
        &format!("ws:upgrade:{client_ip}"),
        upgrade_limit,
        Duration::from_secs(60),
    ) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(QueryAuthErrorBody {
                error: "rate_limited",
                message: "Too many WebSocket connection attempts; please try again shortly.",
            }),
        )
            .into_response();
    }

    let max_bytes = state.config.anticheat.ws_max_message_bytes;
    ws.max_message_size(max_bytes)
        .max_frame_size(max_bytes)
        .on_upgrade(move |socket| handle_socket(socket, state, client_ip))
}

async fn send_error_and_close(
    ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    code: &str,
    message: &str,
) {
    let err_msg = ServerMessage::error(code, message);
    if let Ok(json) = serde_json::to_string(&err_msg) {
        let _ = ws_tx.send(Message::Text(json.into())).await;
    }
    let _ = ws_tx.send(Message::Close(None)).await;
    let _ = ws_tx.close().await;
}

fn check_window_limit(queue: &mut VecDeque<Instant>, max_count: usize, window: Duration) -> bool {
    if max_count == 0 {
        return true;
    }
    let now = Instant::now();
    while let Some(&oldest) = queue.front() {
        if now.saturating_duration_since(oldest) >= window {
            queue.pop_front();
        } else {
            break;
        }
    }
    if queue.len() >= max_count {
        return false;
    }
    queue.push_back(now);
    true
}

async fn handle_socket(socket: WebSocket, state: AppState, client_ip: String) {
    let (mut ws_tx, mut ws_rx) = socket.split();

    // Step 1: Mandatory first-frame auth handshake.
    let handshake_timeout = state.config.match_config.auth_handshake_timeout;
    let first_frame = match tokio::time::timeout(handshake_timeout, ws_rx.next()).await {
        Ok(Some(Ok(frame))) => frame,
        Ok(Some(Err(_))) | Ok(None) => return,
        Err(_) => {
            send_error_and_close(
                &mut ws_tx,
                "auth_timeout",
                "Timed out waiting for initial auth handshake frame.",
            )
            .await;
            return;
        }
    };

    let text = match first_frame {
        Message::Text(t) => t,
        Message::Close(_) => return,
        _ => {
            send_error_and_close(
                &mut ws_tx,
                "unauthenticated",
                "First WebSocket frame must be a JSON auth handshake message.",
            )
            .await;
            return;
        }
    };

    let parsed: ClientMessage = match serde_json::from_str(&text) {
        Ok(msg) => msg,
        Err(_) => {
            send_error_and_close(
                &mut ws_tx,
                "unauthenticated",
                "First WebSocket frame must be {\"type\":\"auth\",\"session_token\":\"...\"}.",
            )
            .await;
            return;
        }
    };

    let session_token = match parsed {
        ClientMessage::Auth { session_token } => session_token,
        _ => {
            send_error_and_close(
                &mut ws_tx,
                "unauthenticated",
                "Authentication required: first frame must be {\"type\":\"auth\",\"session_token\":\"...\"}.",
            )
            .await;
            return;
        }
    };

    let account = match authenticate_session_token(&state, &session_token).await {
        Ok(acct) => acct,
        Err(_) => {
            send_error_and_close(
                &mut ws_tx,
                "invalid_session",
                "Invalid or expired session token.",
            )
            .await;
            return;
        }
    };

    // Step 2: Set up bounded outbound writer task and enforce per-account connection cap.
    let (out_tx, mut out_rx) = mpsc::channel::<ServerMessage>(WS_OUTBOUND_CHANNEL_CAPACITY);
    let writer_task = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            let Ok(json) = serde_json::to_string(&msg) else {
                continue;
            };
            if ws_tx.send(Message::Text(json.into())).await.is_err() {
                break;
            }
        }
        let _ = ws_tx.send(Message::Close(None)).await;
    });

    let (ip_hash, subnet_hash) =
        hash_ip_and_subnet(&state.config.anticheat.hmac_secret, &client_ip);
    let (kick_tx, mut kick_rx) = oneshot::channel::<()>();
    let conn_id = state.lobby.alloc_conn_id();
    state.lobby.register_connection(
        conn_id,
        account.id,
        ip_hash,
        subnet_hash,
        kick_tx,
        state.config.anticheat.max_ws_conns_per_account,
    );
    let active_match_id = state.lobby.active_match_for_account(account.id);

    let _ = send_ws(
        &out_tx,
        ServerMessage::Authenticated {
            account: account.clone(),
            active_match_id: active_match_id.clone(),
        },
    );

    // Automatically re-attach to an active match ONLY when this is the sole live connection
    // for the account (prevents opening a second browser tab from silently hijacking Tab 1's socket).
    if let Some(ref mid) = active_match_id {
        if state.lobby.count_connections(account.id) == 1 {
            state
                .lobby
                .reconnect_match(conn_id, account.id, Some(mid.as_str()), &out_tx);
        }
    }

    let mut frame_window: VecDeque<Instant> = VecDeque::new();
    let mut join_room_window: VecDeque<Instant> = VecDeque::new();
    let max_frames_2s = state.config.anticheat.ws_max_frames_per_2s;
    let max_bytes = state.config.anticheat.ws_max_message_bytes;

    // Step 3: Authenticated command loop with eviction and sliding-window frame rate limits.
    loop {
        let next_item = tokio::select! {
            _ = &mut kick_rx => {
                let _ = send_ws(
                    &out_tx,
                    ServerMessage::error(
                        "connection_replaced",
                        "Disconnected because too many simultaneous sessions were opened.",
                    ),
                );
                break;
            }
            item = ws_rx.next() => match item {
                Some(v) => v,
                None => break,
            }
        };

        let msg = match next_item {
            Ok(m) => m,
            Err(_) => break,
        };

        match msg {
            Message::Text(raw) => {
                if raw.len() > max_bytes {
                    let _ = send_ws(
                        &out_tx,
                        ServerMessage::error("frame_too_large", "WebSocket frame exceeds 16KB limit."),
                    );
                    break;
                }
                if !check_window_limit(&mut frame_window, max_frames_2s, Duration::from_secs(2)) {
                    let _ = send_ws(
                        &out_tx,
                        ServerMessage::error(
                            "ws_rate_limited",
                            "Too many WebSocket messages; slow down.",
                        ),
                    );
                    continue;
                }

                let parsed: ClientMessage = match serde_json::from_str(&raw) {
                    Ok(m) => m,
                    Err(err) => {
                        let _ = send_ws(
                            &out_tx,
                            ServerMessage::error(
                                "invalid_message",
                                format!("Invalid JSON frame: {err}"),
                            ),
                        );
                        continue;
                    }
                };

                match parsed {
                    ClientMessage::Auth { .. } => {
                        let _ = send_ws(
                            &out_tx,
                            ServerMessage::error(
                                "already_authenticated",
                                "Connection is already authenticated.",
                            ),
                        );
                    }
                    ClientMessage::Reconnect { match_id } => {
                        state.lobby.reconnect_match(
                            conn_id,
                            account.id,
                            match_id.as_deref(),
                            &out_tx,
                        );
                    }
                    ClientMessage::CreateRoom { deck_id, mutators } => {
                        state
                            .lobby
                            .create_room(&state, conn_id, &account, deck_id, mutators, &out_tx)
                            .await;
                    }
                    ClientMessage::JoinRoom { room_code, deck_id } => {
                        if !check_window_limit(
                            &mut join_room_window,
                            20,
                            Duration::from_secs(60),
                        ) {
                            let _ = send_ws(
                                &out_tx,
                                ServerMessage::error(
                                    "ws_rate_limited",
                                    "Too many room join attempts; please wait.",
                                ),
                            );
                            continue;
                        }
                        state
                            .lobby
                            .join_room(&state, conn_id, &account, &room_code, deck_id, &out_tx)
                            .await;
                    }
                    ClientMessage::CancelRoom { room_code } => {
                        state.lobby.cancel_room(conn_id, &room_code, &out_tx);
                    }
                    ClientMessage::QueueQuickMatch { deck_id } => {
                        state
                            .lobby
                            .queue_quick_match(&state, conn_id, &account, deck_id, &out_tx)
                            .await;
                    }
                    ClientMessage::QueueRankedMatch { deck_id } => {
                        state
                            .lobby
                            .queue_ranked_match(&state, conn_id, &account, deck_id, &out_tx)
                            .await;
                    }
                    ClientMessage::CancelQueue => {
                        state.lobby.cancel_queue(account.id, &out_tx);
                    }
                    ClientMessage::StartAiMatch { deck_id, ai_class } => {
                        state
                            .lobby
                            .start_ai_match(&state, conn_id, &account, deck_id, ai_class, &out_tx)
                            .await;
                    }
                    ClientMessage::StartLeagueMatch {
                        deck_id,
                        boss_id,
                        difficulty,
                    } => {
                        state
                            .lobby
                            .start_league_match(
                                &state,
                                conn_id,
                                &account,
                                deck_id,
                                &boss_id,
                                difficulty,
                                &out_tx,
                            )
                            .await;
                    }
                    ClientMessage::StartTowerMatch { run_id } => {
                        state
                            .lobby
                            .start_tower_match(&state, conn_id, &account, run_id, &out_tx)
                            .await;
                    }
                    ClientMessage::StartArenaAiMatch { run_id } => {
                        state
                            .lobby
                            .start_arena_ai_match(&state, conn_id, &account, run_id, &out_tx)
                            .await;
                    }
                    ClientMessage::QueueArenaMatch { run_id } => {
                        state
                            .lobby
                            .queue_arena_match(&state, conn_id, &account, run_id, &out_tx)
                            .await;
                    }
                    ClientMessage::GameAction {
                        match_id,
                        action,
                        state_nonce,
                        client_meta,
                    } => {
                        state.lobby.forward_game_action(
                            account.id,
                            &match_id,
                            action,
                            state_nonce,
                            client_meta,
                            &out_tx,
                        );
                    }
                    ClientMessage::PartnerEmote { match_id, emote } => {
                        state
                            .lobby
                            .forward_partner_emote(account.id, &match_id, emote, &out_tx);
                    }
                    ClientMessage::Ping => {
                        let _ = send_ws(&out_tx, ServerMessage::Pong);
                    }
                }
            }
            Message::Close(_) => break,
            Message::Ping(_) | Message::Pong(_) => {}
            Message::Binary(_) => {
                let _ = send_ws(
                    &out_tx,
                    ServerMessage::error(
                        "unsupported_frame",
                        "Binary WebSocket frames are not supported; send JSON text frames.",
                    ),
                );
            }
        }
    }

    state.lobby.handle_disconnect(conn_id, account.id);
    drop(out_tx);
    let _ = writer_task.await;
}
