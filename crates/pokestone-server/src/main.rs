use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use pokestone_server::{
    anticheat::AntiCheatConfig, build_app_with_state, db::Db, AppConfig,
};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "pokestone_server=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let host: IpAddr = std::env::var("POKESTONE_HOST")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| IpAddr::from([127, 0, 0, 1]));

    let port: u16 = std::env::var("POKESTONE_PORT")
        .or_else(|_| std::env::var("PORT"))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8787);

    let database_url = std::env::var("DATABASE_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let db_path = std::env::var("POKESTONE_DB_PATH")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let static_dir = std::env::var("POKESTONE_STATIC_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);
    let cors_allowed_origins = std::env::var("POKESTONE_CORS_ORIGINS")
        .ok()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|list| !list.is_empty());

    let db = if let Some(ref url) = database_url {
        Db::open_postgres(url)
            .await
            .expect("failed to initialize PostgreSQL database")
    } else if let Some(ref path) = db_path {
        Db::open_file(path).expect("failed to initialize SQLite WAL database")
    } else {
        eprintln!(
            "DATABASE_URL is not set and POKESTONE_DB_PATH is not set. \
             Refusing to start with ephemeral storage: all player data would be lost on redeploy. \
             Set DATABASE_URL for production, or POKESTONE_DB_PATH for local SQLite development."
        );
        std::process::exit(1);
    };

    let addr = SocketAddr::from((host, port));
    let listener = TcpListener::bind(addr)
        .await
        .expect("failed to bind pokestone-server TCP listener");

    let mut anticheat = AntiCheatConfig::production();
    if let Ok(token) = std::env::var("POKESTONE_ADMIN_TOKEN") {
        let trimmed = token.trim().to_string();
        if !trimmed.is_empty() {
            anticheat.admin_token = Some(trimmed);
        }
    }
    if let Some(pow_bits) = std::env::var("POKESTONE_REGISTER_POW_BITS")
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
    {
        anticheat.register_pow_bits = pow_bits.min(24);
    }
    if let Some(min_ranked) = std::env::var("POKESTONE_MIN_RANKED_MATCHES")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
    {
        anticheat.min_matches_for_ranked = min_ranked.max(0);
    }
    if let Ok(strict_ip) = std::env::var("POKESTONE_STRICT_IP_MATCHING") {
        let lower = strict_ip.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "0" | "false" | "off") {
            anticheat.block_same_ip_ranked = false;
        }
    }
    if let Ok(secret) = std::env::var("POKESTONE_HMAC_SECRET") {
        let trimmed = secret.trim();
        if !trimmed.is_empty() {
            let digest = Sha256::digest(trimmed.as_bytes());
            anticheat.hmac_secret.copy_from_slice(&digest);
        }
    }
    if let Some(cooldown) = std::env::var("POKESTONE_QUEST_REROLL_COOLDOWN_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        anticheat.quest_reroll_cooldown_secs = cooldown;
    }
    if let Some(api_rpm) = std::env::var("POKESTONE_API_MAX_REQUESTS_PER_MIN")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        anticheat.api_max_requests_per_min = api_rpm;
    }

    let mut config = AppConfig {
        static_dir: static_dir.clone(),
        cors_allowed_origins,
        anticheat,
        ..AppConfig::default()
    };
    if let Some(register_max) = std::env::var("POKESTONE_REGISTER_MAX")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
    {
        config.rate_limit.register_max = register_max;
    }

    tracing::info!(
        %addr,
        backend = db.backend_name(),
        ?static_dir,
        "pokestone-server listening"
    );
    let (app, state) = build_app_with_state(db, config);
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .expect("pokestone-server exited with error");

    state.lobby.wait_for_settlements(Duration::from_secs(10)).await;
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(_) => {
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received, draining pokestone-server");
}
