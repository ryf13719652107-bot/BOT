use anyhow::Result;
use futures_util::StreamExt;
use poly_bot_common::config::AppConfig;
use poly_bot_common::events::IpcEvent;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("Failed to install rustls crypto provider");

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .json()
        .init();

    let config = AppConfig::load_or_default("config.toml");

    let engine = Arc::new(poly_bot_core::engine::Engine::new(config).await?);

    engine.start().await?;

    let status = engine.get_status().await;
    tracing::info!(?status, "Engine status");

    spawn_command_subscriber(engine.clone());

    let mut status_ticker = tokio::time::interval(std::time::Duration::from_secs(5));
    status_ticker.tick().await;

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("Received shutdown signal");
                engine.shutdown().await;
                break;
            }
            _ = status_ticker.tick() => {
                let status = engine.get_status().await;
                engine.publish_status(&status).await;
            }
        }
    }

    Ok(())
}

fn spawn_command_subscriber(engine: Arc<poly_bot_core::engine::Engine>) {
    tokio::spawn(async move {
        let redis_url = {
            let config = engine.config_read().await;
            config.redis.url.clone()
        };

        let client = match redis::Client::open(redis_url) {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("Failed to create Redis client for commands: {}", e);
                return;
            }
        };

        loop {
            match client.get_async_pubsub().await {
                Ok(mut pubsub) => {
                    let channels = ["poly-bot:engine", "poly-bot:target", "poly-bot:risk"];
                    for ch in &channels {
                        if let Err(e) = pubsub.subscribe(*ch).await {
                            tracing::error!("Failed to subscribe to {}: {}", ch, e);
                        }
                    }
                    tracing::info!("Core engine subscribed to Redis command channels");

                    let mut stream = pubsub.on_message();
                    while let Some(msg) = stream.next().await {
                        let data = msg.get_payload_bytes();
                        let data_str = match std::str::from_utf8(data) {
                            Ok(s) => s,
                            Err(_) => continue,
                        };

                        let ipc = match IpcEvent::from_redis_message(data_str) {
                            Ok(e) => e,
                            Err(_) => continue,
                        };

                        handle_command(&engine, &ipc).await;
                    }
                    tracing::warn!("Redis command subscriber stream ended, reconnecting...");
                }
                Err(e) => {
                    tracing::error!("Failed to get Redis pubsub: {}", e);
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
}

async fn handle_command(engine: &Arc<poly_bot_core::engine::Engine>, ipc: &IpcEvent) {
    match ipc.channel.as_str() {
        "engine" => {
            if let Some(cmd) = ipc.payload.get("command").and_then(|v| v.as_str()) {
                match cmd {
                    "start" => {
                        if let Err(e) = engine.start().await {
                            tracing::error!("Failed to start engine via command: {}", e);
                        }
                    }
                    "pause" => {
                        engine.pause().await;
                    }
                    "resume" => {
                        engine.resume().await;
                    }
                    "kill" => {
                        engine.kill_switch().await;
                    }
                    _ => {}
                }
            }
        }
        "risk" => {
            if let Some(cmd) = ipc.payload.get("command").and_then(|v| v.as_str()) {
                if cmd == "update_config" {
                    if let Ok(config) = serde_json::from_value::<poly_bot_common::config::RiskConfig>(
                        ipc.payload["config"].clone(),
                    ) {
                        engine.update_risk_config(config).await;
                        tracing::info!("Risk config updated via Redis command");
                    }
                }
            }
        }
        "target" => {
            if let Some(cmd) = ipc.payload.get("command").and_then(|v| v.as_str()) {
                match cmd {
                    "add" => {
                        if let Ok(target) = serde_json::from_value::<poly_bot_common::models::Target>(
                            ipc.payload["target"].clone(),
                        ) {
                            let addr = target.address.clone();
                            let id = target.id.clone();
                            engine.signal_router().add_target(target).await;
                            engine.add_target_to_poller(addr, id).await;
                            tracing::info!("Target added via Redis command");
                        }
                    }
                    "delete" => {
                        if let Some(id) = ipc.payload.get("target_id").and_then(|v| v.as_str()) {
                            let target = engine.signal_router().get_target(id).await;
                            if let Some(t) = target {
                                engine.remove_target_from_poller(&t.address).await;
                            }
                            engine.signal_router().remove_target(id).await;
                            tracing::info!(id = id, "Target deleted via Redis command");
                        }
                    }
                    "toggle" => {
                        if let Some(id) = ipc.payload.get("target_id").and_then(|v| v.as_str()) {
                            let enabled = ipc.payload.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                            engine.signal_router().toggle_target(id, enabled).await;
                        }
                    }
                    "update" => {
                        if let Ok(target) = serde_json::from_value::<poly_bot_common::models::Target>(
                            ipc.payload["target"].clone(),
                        ) {
                            engine.signal_router().update_target(target).await;
                            tracing::info!("Target updated via Redis command");
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}
