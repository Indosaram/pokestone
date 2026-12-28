//! Authoritative online multiplayer, auth, gacha, and AI server for Pokestone.

pub mod arena;
pub mod auth;
pub mod cosmetics;
pub mod db;
pub mod decks;
pub mod economy;
pub mod gacha;
pub mod league;
pub mod ranked;
pub mod tower;
pub mod ws;

use std::path::PathBuf;

use axum::{
    extract::Request,
    http::{header, HeaderValue},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use pokestone_core::EngineInfo;
use serde::{Deserialize, Serialize};
use tower_http::{
    compression::CompressionLayer,
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::arena::{
    abandon_arena_handler, arena_status_handler, pick_arena_draft_handler, start_arena_handler,
};
use crate::auth::{login_handler, me_handler, register_handler, RateLimitConfig, SlidingWindowRateLimiter};
use crate::cosmetics::{cosmetics_status_handler, equip_cosmetic_handler};
use crate::db::Db;
use crate::decks::{
    auto_starter_deck_handler, claim_pokedex_milestone_handler, collection_handler,
    create_deck_handler, delete_deck_handler, get_deck_handler, list_decks_handler,
    update_deck_handler,
};
use crate::economy::{economy_status_handler, reroll_quest_handler};
use crate::gacha::{
    craft_card_handler, open_bulk_packs_handler, open_pack_handler, open_welcome_pack_handler,
};
use crate::league::{league_hall_of_fame_handler, league_status_handler};
use crate::ranked::{
    claim_season_reward_handler, leaderboard_handler, lobby_presence_handler, ranked_status_handler,
};
use crate::tower::{
    abandon_tower_run_handler, continue_tower_endless_handler, daily_tower_leaderboard_handler,
    start_tower_run_handler, submit_tower_draft_handler, tower_status_handler,
};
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
            session_ttl_secs: 60 * 60 * 24 * 30, // 30 days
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
        .route("/api/gacha/open-bulk", post(open_bulk_packs_handler))
        .route("/api/gacha/open-welcome", post(open_welcome_pack_handler))
        .route("/api/economy/status", get(economy_status_handler))
        .route("/api/economy/quests/reroll", post(reroll_quest_handler))
        .route("/api/collection", get(collection_handler))
        .route("/api/collection/craft", post(craft_card_handler))
        .route("/api/pokedex/claim", post(claim_pokedex_milestone_handler))
        .route("/api/league/status", get(league_status_handler))
        .route("/api/league/hall-of-fame", get(league_hall_of_fame_handler))
        .route("/api/tower/status", get(tower_status_handler))
        .route("/api/tower/daily-leaderboard", get(daily_tower_leaderboard_handler))
        .route("/api/tower/start", post(start_tower_run_handler))
        .route("/api/tower/draft", post(submit_tower_draft_handler))
        .route("/api/tower/continue-endless", post(continue_tower_endless_handler))
        .route("/api/tower/abandon", post(abandon_tower_run_handler))
        .route("/api/arena/status", get(arena_status_handler))
        .route("/api/arena/start", post(start_arena_handler))
        .route("/api/arena/pick", post(pick_arena_draft_handler))
        .route("/api/arena/abandon", post(abandon_arena_handler))
        .route("/api/ranked/status", get(ranked_status_handler))
        .route("/api/ranked/claim-season", post(claim_season_reward_handler))
        .route("/api/cosmetics", get(cosmetics_status_handler))
        .route("/api/cosmetics/equip", post(equip_cosmetic_handler))
        .route("/api/lobby/presence", get(lobby_presence_handler))
        .route("/api/leaderboard", get(leaderboard_handler))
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
        .layer(middleware::from_fn(static_cache_headers))
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
}

async fn static_cache_headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let mut res = next.run(req).await;
    if res.status().is_success() && !res.headers().contains_key(header::CACHE_CONTROL) {
        if path.starts_with("/assets/") {
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
        } else if path.starts_with("/boards/")
            || path.starts_with("/ui/")
            || path.starts_with("/draco/")
            || path.starts_with("/scenes/")
        {
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=86400"),
            );
        } else if !path.starts_with("/api/") && !path.starts_with("/ws") && path != "/health" {
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache"),
            );
        }
    }
    res
}

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        service: "pokestone-server".to_string(),
        engine: EngineInfo::current(),
    })
}
