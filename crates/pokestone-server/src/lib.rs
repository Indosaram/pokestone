//! Authoritative online multiplayer, auth, gacha, and AI server for Pokestone.

pub mod auth;
pub mod db;
pub mod economy;
pub mod gacha;

use axum::{
    routing::{get, post},
    Json, Router,
};
use pokestone_core::EngineInfo;
use serde::{Deserialize, Serialize};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::auth::{login_handler, me_handler, register_handler, RateLimitConfig, SlidingWindowRateLimiter};
use crate::db::Db;
use crate::economy::economy_status_handler;
use crate::gacha::{open_pack_handler, open_welcome_pack_handler};

/// Server configuration parameters (configurable for tests and production).
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub rate_limit: RateLimitConfig,
    pub session_ttl_secs: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            rate_limit: RateLimitConfig::default(),
            session_ttl_secs: 60 * 60 * 24, // 24 hours
        }
    }
}

/// Shared Axum application state.
#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: AppConfig,
    pub rate_limiter: SlidingWindowRateLimiter,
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
    let state = AppState {
        db,
        config,
        rate_limiter: SlidingWindowRateLimiter::new(),
    };

    Router::new()
        .route("/health", get(health_handler))
        .route("/api/auth/register", post(register_handler))
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/me", get(me_handler))
        .route("/api/gacha/open", post(open_pack_handler))
        .route("/api/gacha/open-welcome", post(open_welcome_pack_handler))
        .route("/api/economy/status", get(economy_status_handler))
        .with_state(state)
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
