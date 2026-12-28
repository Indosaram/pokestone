//! WebSocket endpoint (`GET /ws`) with mandatory first-frame session-token auth handshake,
//! automatic active-match reconnect resume, and `GET /api/matches/active`.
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

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::auth::{authenticate_bearer, authenticate_session_token, AuthError};
use crate::ws::protocol::{ClientMessage, ServerMessage};
use crate::AppState;

pub use lobby::Lobby;
pub use match_actor::MatchConfig;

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

    ws.on_upgrade(move |socket| handle_socket(socket, state))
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

async fn handle_socket(socket: WebSocket, state: AppState) {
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

    // Step 2: Set up outbound writer task and send Authenticated ack (with any active_match_id).
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<ServerMessage>();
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

    let conn_id = state.lobby.alloc_conn_id();
    state.lobby.register_connection(conn_id, account.id);
    let active_match_id = state.lobby.active_match_for_account(account.id);

    let _ = out_tx.send(ServerMessage::Authenticated {
        account: account.clone(),
        active_match_id: active_match_id.clone(),
    });

    // Automatically re-attach to an active match if this account has one in progress.
    if let Some(ref mid) = active_match_id {
        state
            .lobby
            .reconnect_match(conn_id, account.id, Some(mid.as_str()), &out_tx);
    }

    // Step 3: Authenticated command loop.
    while let Some(next_item) = ws_rx.next().await {
        let msg = match next_item {
            Ok(m) => m,
            Err(_) => break,
        };

        match msg {
            Message::Text(raw) => {
                let parsed: ClientMessage = match serde_json::from_str(&raw) {
                    Ok(m) => m,
                    Err(err) => {
                        let _ = out_tx.send(ServerMessage::error(
                            "invalid_message",
                            format!("Invalid JSON frame: {err}"),
                        ));
                        continue;
                    }
                };

                match parsed {
                    ClientMessage::Auth { .. } => {
                        let _ = out_tx.send(ServerMessage::error(
                            "already_authenticated",
                            "Connection is already authenticated.",
                        ));
                    }
                    ClientMessage::Reconnect { match_id } => {
                        state.lobby.reconnect_match(
                            conn_id,
                            account.id,
                            match_id.as_deref(),
                            &out_tx,
                        );
                    }
                    ClientMessage::CreateRoom {
                        deck_id,
                        board_theme,
                        mutators,
                    } => {
                        state
                            .lobby
                            .create_room(
                                &state,
                                conn_id,
                                &account,
                                deck_id,
                                board_theme,
                                mutators,
                                &out_tx,
                            )
                            .await;
                    }
                    ClientMessage::JoinRoom { room_code, deck_id } => {
                        state
                            .lobby
                            .join_room(&state, conn_id, &account, &room_code, deck_id, &out_tx)
                            .await;
                    }
                    ClientMessage::CancelRoom { room_code } => {
                        state.lobby.cancel_room(conn_id, &room_code, &out_tx);
                    }
                    ClientMessage::QueueQuickMatch {
                        deck_id,
                        board_theme,
                    } => {
                        state
                            .lobby
                            .queue_quick_match(
                                &state,
                                conn_id,
                                &account,
                                deck_id,
                                board_theme,
                                &out_tx,
                            )
                            .await;
                    }
                    ClientMessage::QueueRankedMatch {
                        deck_id,
                        board_theme,
                    } => {
                        state
                            .lobby
                            .queue_ranked_match(
                                &state,
                                conn_id,
                                &account,
                                deck_id,
                                board_theme,
                                &out_tx,
                            )
                            .await;
                    }
                    ClientMessage::CancelQueue => {
                        state.lobby.cancel_queue(account.id, &out_tx);
                    }
                    ClientMessage::StartAiMatch {
                        deck_id,
                        board_theme,
                        ai_class,
                    } => {
                        state
                            .lobby
                            .start_ai_match(
                                &state,
                                conn_id,
                                &account,
                                deck_id,
                                board_theme,
                                ai_class,
                                &out_tx,
                            )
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
                    ClientMessage::GameAction { match_id, action } => {
                        state
                            .lobby
                            .forward_game_action(account.id, &match_id, action, &out_tx);
                    }
                    ClientMessage::Ping => {
                        let _ = out_tx.send(ServerMessage::Pong);
                    }
                }
            }
            Message::Close(_) => break,
            Message::Ping(_) | Message::Pong(_) => {}
            Message::Binary(_) => {
                let _ = out_tx.send(ServerMessage::error(
                    "unsupported_frame",
                    "Binary WebSocket frames are not supported; send JSON text frames.",
                ));
            }
        }
    }

    state.lobby.handle_disconnect(conn_id, account.id);
    drop(out_tx);
    let _ = writer_task.await;
}
