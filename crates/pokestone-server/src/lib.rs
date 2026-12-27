//! Authoritative online multiplayer, auth, gacha, and AI server for Pokestone.

use axum::{routing::get, Json, Router};
use pokestone_core::EngineInfo;
use serde::{Deserialize, Serialize};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

/// Response payload for `GET /health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
    pub engine: EngineInfo,
}

/// Builds the Axum HTTP/WebSocket application router.
pub fn build_app() -> Router {
    Router::new()
        .route("/health", get(health_handler))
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
