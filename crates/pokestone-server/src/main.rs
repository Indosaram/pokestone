use std::net::SocketAddr;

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

    let port: u16 = std::env::var("POKESTONE_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8787);

    let db_path = std::env::var("POKESTONE_DB_PATH")
        .unwrap_or_else(|_| "data/pokestone.sqlite3".to_string());
    let db = Db::open_file(&db_path).expect("failed to initialize SQLite WAL database");

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr)
        .await
        .expect("failed to bind pokestone-server TCP listener");

    tracing::info!(%addr, %db_path, "pokestone-server listening");
    axum::serve(listener, build_app_with_config(db, AppConfig::default()))
        .await
        .expect("pokestone-server exited with error");
}
