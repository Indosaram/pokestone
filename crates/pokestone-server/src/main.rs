use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use pokestone_server::{build_app_with_config, db::Db, AppConfig};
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
        .unwrap_or_else(|_| "data/pokestone.sqlite3".to_string());
    let static_dir = std::env::var("POKESTONE_STATIC_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);

    let db = if let Some(ref url) = database_url {
        Db::open_postgres(url)
            .await
            .expect("failed to initialize PostgreSQL database")
    } else {
        Db::open_file(&db_path).expect("failed to initialize SQLite WAL database")
    };

    let addr = SocketAddr::from((host, port));
    let listener = TcpListener::bind(addr)
        .await
        .expect("failed to bind pokestone-server TCP listener");

    let mut config = AppConfig {
        static_dir: static_dir.clone(),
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
    axum::serve(listener, build_app_with_config(db, config))
        .await
        .expect("pokestone-server exited with error");
}
