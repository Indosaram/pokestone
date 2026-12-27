//! Authoritative online multiplayer, auth, gacha, and AI server for Pokestone.

pub mod auth;
pub mod db;
pub mod decks;
pub mod economy;
pub mod gacha;
pub mod ws;

use std::path::PathBuf;

use axum::{
    routing::{get, post},
    Json, Router,
};
use pokestone_core::EngineInfo;
use serde::{Deserialize, Serialize};
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::auth::{login_handler, me_handler, register_handler, RateLimitConfig, SlidingWindowRateLimiter};
use crate::db::Db;
use crate::decks::{
    auto_starter_deck_handler, collection_handler, create_deck_handler, delete_deck_handler,
    get_deck_handler, list_decks_handler, update_deck_handler,
};
use crate::economy::economy_status_handler;
use crate::gacha::{open_pack_handler, open_welcome_pack_handler};
use crate::ws::{active_match_handler, ws_handler, Lobby, MatchConfig};

/// Server configuration parameters (configurable for tests and production).
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub rate_limit: RateLimitConfig,
    pub session_ttl_secs: u64,
    pub match_config: MatchConfig,
    pub static_dir: Option<PathBuf>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            rate_limit: RateLimitConfig::default(),
            session_ttl_secs: 60 * 60 * 24, // 24 hours
            match_config: MatchConfig::default(),
            static_dir: None,
        }
    }
}

/// Shared Axum application state.
#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: AppConfig,
    pub rate_limiter: SlidingWindowRateLimiter,
    pub lobby: Lobby,
}

/// Response payload for `GET /health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
    pub engine: EngineInfo,
}

/// Builds the Axum HTTP/WebSocket application router backed by an in-memory SQLite database.
pub fn build_app() -> Router {
    let db = Db::open_in_memory().expect("initialize in-memory sqlite db");
    build_app_with_config(db, AppConfig::default())
}

/// Builds the Axum HTTP/WebSocket application router with explicit DB and configuration.
pub fn build_app_with_config(db: Db, config: AppConfig) -> Router {
    let static_dir = config.static_dir.clone();
    let state = AppState {
        db,
        config,
        rate_limiter: SlidingWindowRateLimiter::new(),
        lobby: Lobby::new(),
    };

    let mut router = Router::new()
        .route("/health", get(health_handler))
        .route("/ws", get(ws_handler))
        .route("/api/matches/active", get(active_match_handler))
        .route("/api/auth/register", post(register_handler))
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/me", get(me_handler))
        .route("/api/gacha/open", post(open_pack_handler))
        .route("/api/gacha/open-welcome", post(open_welcome_pack_handler))
        .route("/api/economy/status", get(economy_status_handler))
        .route("/api/collection", get(collection_handler))
        .route("/api/decks", get(list_decks_handler).post(create_deck_handler))
        .route("/api/decks/auto-starter", post(auto_starter_deck_handler))
        .route(
            "/api/decks/{id}",
            get(get_deck_handler)
                .put(update_deck_handler)
                .delete(delete_deck_handler),
        )
        .with_state(state);

    if let Some(dir) = static_dir.filter(|p| p.exists()) {
        let index_file = dir.join("index.html");
        router = router.fallback_service(
            ServeDir::new(dir).not_found_service(ServeFile::new(index_file)),
        );
    }

    router
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
}

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        service: "pokestone-server".to_string(),
        engine: EngineInfo::current(),
    })
}
