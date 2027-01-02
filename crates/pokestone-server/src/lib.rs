//! Authoritative online multiplayer, auth, gacha, and AI server for Pokestone.

pub mod anticheat;
pub mod arena;
pub mod auth;
pub mod cosmetics;
pub mod db;
pub mod decks;
pub mod economy;
pub mod gacha;
pub mod league;
pub mod quests;
pub mod ranked;
pub mod tower;
pub mod ws;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::{
    extract::{Request, State},
    http::{header, HeaderName, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use pokestone_core::EngineInfo;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowOrigin, CorsLayer},
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::anticheat::{
    admin_account_detail_handler, admin_list_flagged_handler, admin_review_handler,
    pow_challenge_handler, spawn_replay_analyzer_worker, AntiCheatConfig, ReplayAnalysisJob,
};
use crate::arena::{
    abandon_arena_handler, arena_status_handler, pick_arena_draft_handler, start_arena_handler,
};
use crate::auth::{
    extract_client_ip, login_handler, logout_handler, me_handler, register_handler,
    OptionalConnectInfo, RateLimitConfig, SlidingWindowRateLimiter,
};
use crate::cosmetics::{cosmetics_status_handler, equip_cosmetic_handler};
use crate::db::Db;
use crate::decks::{
    auto_build_deck_handler, auto_starter_deck_handler, claim_pokedex_milestone_handler,
    collection_handler, create_deck_handler, delete_deck_handler, get_deck_handler,
    list_decks_handler, update_deck_handler,
};
use crate::economy::{economy_status_handler, reroll_quest_handler};
use crate::gacha::{
    craft_card_handler, open_bulk_packs_handler, open_pack_handler, open_welcome_pack_handler,
};
use crate::league::{league_hall_of_fame_handler, league_status_handler};
use crate::quests::{
    claim_all_quests_handler, claim_quest_handler, quest_hub_handler, reroll_quest_v2_handler,
};
use crate::ranked::{
    claim_season_reward_handler, leaderboard_handler, lobby_presence_handler,
    ranked_status_handler, LeaderboardResponse,
};
use crate::tower::{
    abandon_tower_run_handler, continue_tower_endless_handler, daily_tower_leaderboard_handler,
    reroll_tower_draft_handler, start_tower_run_handler, submit_tower_draft_handler,
    tower_status_handler, upgrade_card_mastery_handler,
};
use crate::ws::{active_match_handler, ws_handler, Lobby, MatchConfig};

/// Server configuration parameters (configurable for tests and production).
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub rate_limit: RateLimitConfig,
    pub session_ttl_secs: u64,
    pub match_config: MatchConfig,
    pub anticheat: AntiCheatConfig,
    pub static_dir: Option<PathBuf>,
    pub cors_allowed_origins: Option<Vec<String>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            rate_limit: RateLimitConfig::default(),
            session_ttl_secs: 60 * 60 * 24 * 30, // 30 days
            match_config: MatchConfig::default(),
            anticheat: AntiCheatConfig::default(),
            static_dir: None,
            cors_allowed_origins: None,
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
    pub replay_tx: Option<mpsc::Sender<ReplayAnalysisJob>>,
    pub leaderboard_cache: Arc<Mutex<Option<(Instant, LeaderboardResponse)>>>,
    pub spent_pow_challenges: Arc<Mutex<std::collections::HashMap<String, i64>>>,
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
    build_app_with_state(db, config).0
}

/// Builds the Axum HTTP/WebSocket application router and returns the shared [`AppState`]
/// so the server binary can coordinate graceful settlement draining on shutdown.
pub fn build_app_with_state(db: Db, config: AppConfig) -> (Router, AppState) {
    let static_dir = config.static_dir.clone();
    let cors_layer = build_cors_layer(&config);
    let replay_tx = spawn_replay_analyzer_worker(db.clone());
    let state = AppState {
        db,
        config,
        rate_limiter: SlidingWindowRateLimiter::new(),
        lobby: Lobby::new(),
        replay_tx,
        leaderboard_cache: Arc::new(Mutex::new(None)),
        spent_pow_challenges: Arc::new(Mutex::new(std::collections::HashMap::new())),
    };
    let returned_state = state.clone();

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let sweep_state = state.clone();
        handle.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                interval.tick().await;
                sweep_state.lobby.sweep_ranked_queue(&sweep_state).await;
            }
        });
    }

    let mut router = Router::new()
        .route("/health", get(health_handler))
        .route("/ws", get(ws_handler))
        .route("/api/matches/active", get(active_match_handler))
        .route("/api/auth/challenge", get(pow_challenge_handler))
        .route("/api/auth/register", post(register_handler))
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/logout", post(logout_handler))
        .route("/api/auth/me", get(me_handler))
        .route("/api/admin/anticheat/flagged", get(admin_list_flagged_handler))
        .route(
            "/api/admin/anticheat/account/{id}",
            get(admin_account_detail_handler),
        )
        .route("/api/admin/anticheat/review", post(admin_review_handler))
        .route("/api/gacha/open", post(open_pack_handler))
        .route("/api/gacha/open-bulk", post(open_bulk_packs_handler))
        .route("/api/gacha/open-welcome", post(open_welcome_pack_handler))
        .route("/api/economy/status", get(economy_status_handler))
        .route("/api/economy/quests/reroll", post(reroll_quest_handler))
        .route("/api/quests", get(quest_hub_handler))
        .route("/api/quests/claim", post(claim_quest_handler))
        .route("/api/quests/claim-all", post(claim_all_quests_handler))
        .route("/api/quests/reroll", post(reroll_quest_v2_handler))
        .route("/api/collection", get(collection_handler))
        .route("/api/collection/craft", post(craft_card_handler))
        .route("/api/pokedex/claim", post(claim_pokedex_milestone_handler))
        .route("/api/league/status", get(league_status_handler))
        .route("/api/league/hall-of-fame", get(league_hall_of_fame_handler))
        .route("/api/tower/status", get(tower_status_handler))
        .route("/api/tower/daily-leaderboard", get(daily_tower_leaderboard_handler))
        .route("/api/tower/start", post(start_tower_run_handler))
        .route("/api/tower/draft", post(submit_tower_draft_handler))
        .route("/api/tower/reroll", post(reroll_tower_draft_handler))
        .route("/api/tower/mastery/upgrade", post(upgrade_card_mastery_handler))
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
        .route("/api/decks/auto-build", post(auto_build_deck_handler))
        .route("/api/decks/auto-starter", post(auto_starter_deck_handler))
        .route(
            "/api/decks/{id}",
            get(get_deck_handler)
                .put(update_deck_handler)
                .delete(delete_deck_handler),
        )
        .route("/api/{*rest}", axum::routing::any(api_not_found_handler))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            api_rate_limit_middleware,
        ))
        .with_state(state);

    if let Some(dir) = static_dir.filter(|p| p.exists()) {
        for sub in ["assets", "ui", "boards", "draco", "scenes"] {
            let sub_dir = dir.join(sub);
            if sub_dir.exists() {
                router = router.nest_service(&format!("/{sub}"), ServeDir::new(sub_dir));
            }
        }
        let index_file = dir.join("index.html");
        router = router.fallback_service(
            ServeDir::new(dir).not_found_service(ServeFile::new(index_file)),
        );
    }

    let router = router
        .layer(middleware::from_fn(security_and_cache_headers))
        .layer(CompressionLayer::new())
        .layer(cors_layer)
        .layer(TraceLayer::new_for_http());

    (router, returned_state)
}

const DEFAULT_DEV_CORS_ORIGINS: &[&str] = &[
    "http://localhost:5173",
    "http://127.0.0.1:5173",
    "http://localhost:4173",
    "http://127.0.0.1:4173",
];

const APP_CSP: &str = "default-src 'self'; \
    script-src 'self' 'wasm-unsafe-eval'; \
    worker-src 'self' blob:; \
    style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; \
    font-src 'self' https://fonts.gstatic.com data:; \
    img-src 'self' data: blob:; \
    media-src 'self' data: blob:; \
    connect-src 'self' ws: wss:; \
    object-src 'none'; \
    base-uri 'self'; \
    frame-ancestors 'none'";

fn build_cors_layer(config: &AppConfig) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT]);

    if let Some(ref origins) = config.cors_allowed_origins {
        if origins.iter().any(|o| o.trim() == "*") {
            return base.allow_origin(AllowOrigin::any());
        }
        let parsed: Vec<HeaderValue> = origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o.trim()).ok())
            .collect();
        return base.allow_origin(AllowOrigin::list(parsed));
    }

    if config.static_dir.is_some() {
        // Production single-origin deployment: block cross-origin browser requests by default.
        base
    } else {
        let dev_origins: Vec<HeaderValue> = DEFAULT_DEV_CORS_ORIGINS
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        base.allow_origin(AllowOrigin::list(dev_origins))
    }
}

async fn security_and_cache_headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let mut res = next.run(req).await;
    let headers = res.headers_mut();

    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );

    if path.starts_with("/api/auth/") {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(
            HeaderName::from_static("pragma"),
            HeaderValue::from_static("no-cache"),
        );
        return res;
    }

    let is_static_asset = path.starts_with("/assets/")
        || path.starts_with("/boards/")
        || path.starts_with("/ui/")
        || path.starts_with("/draco/")
        || path.starts_with("/scenes/");

    if !path.starts_with("/api/") && !path.starts_with("/ws") && path != "/health" && !is_static_asset {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(APP_CSP),
        );
    }

    let cacheable_status =
        res.status().is_success() || res.status() == StatusCode::NOT_MODIFIED;
    let is_html = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().contains("text/html"));

    if cacheable_status && !res.headers().contains_key(header::CACHE_CONTROL) {
        if path.starts_with("/assets/") && !is_html {
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
        } else if path.starts_with("/ui/") && !is_html {
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, no-cache"),
            );
        } else if (path.starts_with("/boards/")
            || path.starts_with("/draco/")
            || path.starts_with("/scenes/"))
            && !is_html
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

async fn api_not_found_handler() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({
            "error": "not_found",
            "message": "API endpoint not found."
        })),
    )
        .into_response()
}

async fn api_rate_limit_middleware(
    State(state): State<AppState>,
    OptionalConnectInfo(peer_addr): OptionalConnectInfo,
    req: Request,
    next: Next,
) -> Response {
    let max_per_min = state.config.anticheat.api_max_requests_per_min;
    let path = req.uri().path();
    let is_admin = path.starts_with("/api/admin/");
    let guarded = max_per_min > 0
        && (is_admin
            || path.starts_with("/api/gacha/")
            || path.starts_with("/api/decks")
            || path.starts_with("/api/arena/")
            || path.starts_with("/api/tower/")
            || path == "/api/leaderboard"
            || path == "/api/cosmetics"
            || path == "/api/cosmetics/equip"
            || path == "/api/collection"
            || path == "/api/collection/craft"
            || path == "/api/economy/status"
            || path == "/api/economy/quests/reroll"
            || path == "/api/quests"
            || path == "/api/quests/claim"
            || path == "/api/quests/claim-all"
            || path == "/api/quests/reroll"
            || path == "/api/pokedex/claim"
            || path == "/api/ranked/claim-season");

    if guarded {
        let client_ip = extract_client_ip(req.headers(), peer_addr);
        let (bucket_key, limit) = if is_admin {
            (format!("admin:ip:{client_ip}"), max_per_min.min(20).max(1))
        } else {
            (format!("api:ip:{client_ip}"), max_per_min)
        };
        if !state
            .rate_limiter
            .check_and_record(&bucket_key, limit, Duration::from_secs(60))
        {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(serde_json::json!({
                    "error": "rate_limited",
                    "message": "Too many API requests; please wait a moment."
                })),
            )
                .into_response();
        }
    }
    next.run(req).await
}

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        service: "pokestone-server".to_string(),
        engine: EngineInfo::current(),
    })
}
