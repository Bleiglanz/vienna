//! `vienna-vrp`: the single-binary demo server.

use std::net::SocketAddr;

use tracing_subscriber::EnvFilter;
use vienna_server::config::Config;
use vienna_server::{build_router, spawn_sweeper, startup};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")),
        )
        .init();
    let cfg = Config::from_env();
    let bind = cfg.bind;
    let app = startup(cfg).await?;
    spawn_sweeper(app.clone());
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("listening on http://{bind}");
    axum::serve(
        listener,
        build_router(app).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
