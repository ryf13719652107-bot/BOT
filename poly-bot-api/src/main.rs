use anyhow::Result;
use poly_bot_common::config::AppConfig;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = AppConfig::load_or_default("config.toml");

    let state = Arc::new(poly_bot_api::state::AppState::new(&config.redis.url));
    state.spawn_subscriber();

    let app = poly_bot_api::routes::build_router((*state).clone());
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3001").await?;
    tracing::info!("API server listening on 0.0.0.0:3001");

    axum::serve(listener, app).await?;

    Ok(())
}
