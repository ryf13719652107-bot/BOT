use futures_util::StreamExt;
use poly_bot_common::events::{EngineState, EngineStatus, IpcEvent};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{error, info, warn};

#[derive(Clone)]
pub struct AppState {
    pub redis_client: Arc<Option<redis::Client>>,
    pub engine_status: Arc<RwLock<EngineStatus>>,
    pub targets: Arc<RwLock<Vec<poly_bot_common::models::Target>>>,
    pub risk_config: Arc<RwLock<poly_bot_common::config::RiskConfig>>,
    pub telemetry_summary: Arc<RwLock<TelemetrySummary>>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct TelemetrySummary {
    pub avg_latency_us: f64,
    pub avg_slippage_pct: f64,
    pub recent_records: Vec<poly_bot_common::events::TelemetryRecord>,
}

impl Default for TelemetrySummary {
    fn default() -> Self {
        Self {
            avg_latency_us: 0.0,
            avg_slippage_pct: 0.0,
            recent_records: Vec::new(),
        }
    }
}

impl AppState {
    pub fn new(redis_url: &str) -> Self {
        let redis_client = redis::Client::open(redis_url).ok();

        Self {
            redis_client: Arc::new(redis_client),
            engine_status: Arc::new(RwLock::new(EngineStatus {
                state: EngineState::Paused,
                uptime_secs: 0,
                active_targets: 0,
                ws_connections: 0,
                orders_today: 0,
                daily_pnl: 0.0,
                last_signal_us: None,
            })),
            targets: Arc::new(RwLock::new(Vec::new())),
            risk_config: Arc::new(RwLock::new(poly_bot_common::config::RiskConfig::default())),
            telemetry_summary: Arc::new(RwLock::new(TelemetrySummary::default())),
        }
    }

    pub fn spawn_subscriber(self: &Arc<Self>) {
        let state = Arc::clone(self);
        let redis_client = self.redis_client.clone();

        tokio::spawn(async move {
            let client = match redis_client.as_ref() {
                Some(c) => c.clone(),
                None => {
                    error!("No Redis client for subscriber");
                    return;
                }
            };

            loop {
                match client.get_async_pubsub().await {
                    Ok(mut pubsub) => {
                        let channels = [
                            "poly-bot:engine",
                            "poly-bot:status",
                            "poly-bot:risk_alert",
                            "poly-bot:order",
                            "poly-bot:target",
                        ];
                        for ch in &channels {
                            if let Err(e) = pubsub.subscribe(*ch).await {
                                error!("Failed to subscribe to {}: {}", ch, e);
                            }
                        }
                        info!("API subscriber connected to Redis channels");

                        let mut stream = pubsub.on_message();
                        while let Some(msg) = stream.next().await {
                            let channel: String = msg.get_channel_name().to_string();
                            let data = msg.get_payload_bytes();
                            let data_str = match std::str::from_utf8(data) {
                                Ok(s) => s,
                                Err(_) => continue,
                            };

                            let ipc = match IpcEvent::from_redis_message(&data_str) {
                                Ok(e) => e,
                                Err(e) => {
                                    warn!("Failed to parse IPC event: {}", e);
                                    continue;
                                }
                            };

                            Self::handle_ipc_event(&state, &channel, &ipc).await;
                        }
                        warn!("Redis subscriber stream ended, reconnecting...");
                    }
                    Err(e) => {
                        error!("Failed to get Redis pubsub: {}", e);
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        });
    }

    async fn handle_ipc_event(state: &Arc<Self>, _channel: &str, ipc: &IpcEvent) {
        match ipc.channel.as_str() {
            "engine" | "status" => {
                if let Ok(new_status) =
                    serde_json::from_value::<EngineStatus>(ipc.payload.clone())
                {
                    let mut status = state.engine_status.write().await;
                    *status = new_status;
                } else if let Some(event) = ipc.payload.get("event").and_then(|v| v.as_str()) {
                    match event {
                        "started" => {
                            let mut status = state.engine_status.write().await;
                            status.state = EngineState::Running;
                        }
                        "paused" => {
                            let mut status = state.engine_status.write().await;
                            status.state = EngineState::Paused;
                        }
                        "resumed" => {
                            let mut status = state.engine_status.write().await;
                            status.state = EngineState::Running;
                        }
                        "killed" => {
                            let mut status = state.engine_status.write().await;
                            status.state = EngineState::Paused;
                        }
                        _ => {}
                    }
                }
            }
            "target" => {
                if let Some(cmd) = ipc.payload.get("command").and_then(|v| v.as_str()) {
                    match cmd {
                        "added" | "updated" | "deleted" => {
                            if let Ok(targets) =
                                serde_json::from_value::<Vec<poly_bot_common::models::Target>>(
                                    ipc.payload["targets"].clone(),
                                )
                            {
                                let mut t = state.targets.write().await;
                                *t = targets;
                            }
                        }
                        _ => {}
                    }
                }
            }
            "risk_alert" => {
                info!("Risk alert received: {:?}", ipc.payload);
            }
            "order" => {
                if let Some(event) = ipc.payload.get("event").and_then(|v| v.as_str()) {
                    match event {
                        "order_placed" => {
                            let record = poly_bot_common::events::TelemetryRecord {
                                order_id: ipc.payload["order_id"].as_str().unwrap_or("").to_string(),
                                target_address: ipc.payload["target_address"].as_str().unwrap_or("").to_string(),
                                market: ipc.payload["market"].as_str().unwrap_or("").to_string(),
                                t1_signal_captured_us: 0,
                                t2_parsed_us: 0,
                                t3_order_sent_us: chrono::Utc::now().timestamp_micros(),
                                t4_filled_us: 0,
                                expected_price: ipc.payload["price"].as_f64().unwrap_or(0.0),
                                actual_price: ipc.payload["price"].as_f64().unwrap_or(0.0),
                                slippage_pct: 0.0,
                            };
                            let mut summary = state.telemetry_summary.write().await;
                            summary.recent_records.push(record);
                            if summary.recent_records.len() > 50 {
                                summary.recent_records.remove(0);
                            }
                            info!("Order recorded in telemetry: {:?}", ipc.payload.get("order_id"));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}
