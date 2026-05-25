use anyhow::{Context, Result};
use poly_bot_common::config::AppConfig;
use poly_bot_common::events::{EngineState, EngineStatus, IpcEvent, RiskAlertType};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;
use tracing::{error, info, warn};

use crate::allocation::AllocationEngine;
use crate::auth::Authenticator;
use crate::executor::ExecutionEngine;
use crate::poller::TradePoller;
use crate::risk::RiskEngine;
use crate::signal::SignalRouter;
use crate::spoofing::SpoofingFilter;
use crate::telemetry::TelemetryStore;

pub struct Engine {
    config: Arc<RwLock<AppConfig>>,
    state: Arc<RwLock<EngineState>>,
    started_at: Arc<RwLock<Instant>>,
    authenticator: Arc<RwLock<Authenticator>>,
    signal_router: Arc<SignalRouter>,
    risk_engine: Arc<RiskEngine>,
    spoofing_filter: Arc<SpoofingFilter>,
    execution_engine: Arc<RwLock<Option<ExecutionEngine>>>,
    trade_poller: Arc<RwLock<Option<Arc<TradePoller>>>>,
    telemetry: Arc<TelemetryStore>,
    redis_client: Arc<RwLock<Option<redis::Client>>>,
    orders_today: Arc<RwLock<u32>>,
    signal_tx: Arc<RwLock<Option<tokio::sync::mpsc::Sender<poly_bot_common::events::SignalEvent>>>>,
}

impl Engine {
    pub async fn new(config: AppConfig) -> Result<Self> {
        let telemetry = TelemetryStore::new(&config.telemetry.db_path)
            .context("Failed to initialize telemetry store")?;

        let authenticator = Authenticator::new(config.polymarket.clone())
            .context("Failed to create authenticator")?;

        let risk_engine = RiskEngine::new(config.risk.clone());

        let redis_client = redis::Client::open(config.redis.url.clone())
            .ok()
            .map(|c| c);

        Ok(Self {
            config: Arc::new(RwLock::new(config)),
            state: Arc::new(RwLock::new(EngineState::Paused)),
            started_at: Arc::new(RwLock::new(Instant::now())),
            authenticator: Arc::new(RwLock::new(authenticator)),
            signal_router: Arc::new(SignalRouter::new()),
            risk_engine: Arc::new(risk_engine),
            spoofing_filter: Arc::new(SpoofingFilter::new()),
            execution_engine: Arc::new(RwLock::new(None)),
            trade_poller: Arc::new(RwLock::new(None)),
            telemetry: Arc::new(telemetry),
            redis_client: Arc::new(RwLock::new(redis_client)),
            orders_today: Arc::new(RwLock::new(0)),
            signal_tx: Arc::new(RwLock::new(None)),
        })
    }

    pub async fn start(&self) -> Result<()> {
        {
            let state = self.state.read().await;
            if *state == EngineState::Running {
                info!("Engine already running, skipping start");
                return Ok(());
            }
        }

        info!("Starting PolyBot engine...");

        {
            let mut auth = self.authenticator.write().await;
            auth.derive_api_key().await.context("Failed to derive API key")?;
        }

        let exec_config = {
            let config = self.config.read().await;
            config.polymarket.clone()
        };

        let execution_engine = ExecutionEngine::new(exec_config, self.authenticator.clone())?;

        {
            let mut exec = self.execution_engine.write().await;
            *exec = Some(execution_engine);
        }

        let (signal_tx, mut signal_rx) = tokio::sync::mpsc::channel(1024);

        {
            let mut tx = self.signal_tx.write().await;
            *tx = Some(signal_tx.clone());
        }

        let poller_config = {
            let config = self.config.read().await;
            config.polymarket.clone()
        };

        let poller = Arc::new(TradePoller::new(&poller_config, signal_tx)?);
        {
            let mut p = self.trade_poller.write().await;
            *p = Some(poller.clone());
        }

        let poll_interval = {
            let config = self.config.read().await;
            config.core.poll_interval_ms
        };

        let targets = self.signal_router.list_targets().await;
        for target in &targets {
            poller.add_target(target.address.clone(), target.id.clone());
        }
        let poller_for_task = poller.clone();
        tokio::spawn(async move {
            poller_for_task.run(poll_interval).await;
        });

        let state = self.state.clone();
        let spoofing_filter = self.spoofing_filter.clone();
        let signal_router = self.signal_router.clone();
        let risk_engine = self.risk_engine.clone();
        let execution_engine = self.execution_engine.clone();
        let telemetry = self.telemetry.clone();
        let orders_today = self.orders_today.clone();

        let redis_client = self.redis_client.clone();
        let config = self.config.clone();

        tokio::spawn(async move {
            while let Some(signal) = signal_rx.recv().await {
                let current_state = state.read().await;
                if *current_state != EngineState::Running {
                    continue;
                }
                drop(current_state);

                if !spoofing_filter.should_follow_signal(&signal).await {
                    continue;
                }

                let mut sig = signal;
                let routed = match signal_router.route_signal(&mut sig).await {
                    Some(r) => r,
                    None => continue,
                };

                let order_size = match AllocationEngine::calculate_order_size(
                    &routed.target.mode,
                    routed.signal.side,
                    routed.signal.price,
                    routed.signal.size,
                ) {
                    Some(s) => s,
                    None => {
                        warn!("Allocation returned zero size, skipping");
                        continue;
                    }
                };

                let order_size_usdc = order_size * routed.signal.price;
                let target_risk = routed.target.risk_override.as_ref();

                if let Err(alerts) = risk_engine
                    .full_check(
                        &routed.signal.market,
                        order_size_usdc,
                        routed.signal.price,
                        routed.signal.price,
                        target_risk,
                    )
                    .await
                {
                    for alert in &alerts {
                        warn!(alert_type = ?alert.alert_type, msg = %alert.message, "Risk check failed");
                        if alert.alert_type == RiskAlertType::CircuitBreakerTriggered
                            || alert.alert_type == RiskAlertType::DailyLossLimit
                        {
                            let mut s = state.write().await;
                            *s = EngineState::CircuitBroken;
                        }
                    }
                    continue;
                }

                let order_side = AllocationEngine::signal_side_to_order_side(routed.signal.side);

                let exec = execution_engine.read().await;
                if let Some(executor) = exec.as_ref() {
                    match executor
                        .place_order(
                            &routed.signal.market,
                            &routed.signal.asset_id,
                            order_side,
                            routed.signal.price,
                            order_size,
                            routed.target.order_type,
                        )
                        .await
                    {
                        Ok(order) => {
                            risk_engine
                                .update_market_position(&routed.signal.market, order_size_usdc)
                                .await;

                            let mut count = orders_today.write().await;
                            *count += 1;

                            let t3_us = chrono::Utc::now().timestamp_micros();
                            let record = poly_bot_common::events::TelemetryRecord {
                                order_id: order.id.clone(),
                                target_address: routed.signal.target_address.clone(),
                                market: routed.signal.market.clone(),
                                t1_signal_captured_us: routed.signal.timestamp_us,
                                t2_parsed_us: routed.parsed_at_us,
                                t3_order_sent_us: t3_us,
                                t4_filled_us: 0,
                                expected_price: routed.signal.price,
                                actual_price: routed.signal.price,
                                slippage_pct: 0.0,
                            };
                            telemetry.enqueue(record.clone());

                            let order_event = serde_json::json!({
                                "event": "order_placed",
                                "order_id": order.id,
                                "target_address": routed.signal.target_address,
                                "market": routed.signal.market,
                                "side": format!("{:?}", order.side),
                                "price": routed.signal.price,
                                "size": order_size,
                            });
                            Self::publish_ipc_inner(&redis_client, &config, "order", order_event).await;
                        }
                        Err(e) => {
                            error!(error = %e, "Failed to place order");
                        }
                    }
                }
            }
        });

        {
            let mut state = self.state.write().await;
            *state = EngineState::Running;
        }
        {
            let mut started = self.started_at.write().await;
            *started = Instant::now();
        }

        info!("PolyBot engine started successfully");

        self.publish_ipc("engine", serde_json::json!({"event": "started"}))
            .await;

        Ok(())
    }

    pub async fn pause(&self) {
        {
            let mut state = self.state.write().await;
            *state = EngineState::Paused;
        }
        info!("Engine paused");
        self.publish_ipc("engine", serde_json::json!({"event": "paused"}))
            .await;
    }

    pub async fn resume(&self) {
        {
            let mut state = self.state.write().await;
            *state = EngineState::Running;
        }
        self.risk_engine.reset_circuit_breaker().await;
        info!("Engine resumed");
        self.publish_ipc("engine", serde_json::json!({"event": "resumed"}))
            .await;
    }

    pub async fn kill_switch(&self) {
        {
            let mut state = self.state.write().await;
            *state = EngineState::CircuitBroken;
        }
        self.risk_engine
            .trigger_circuit_breaker("Manual kill switch")
            .await;
        info!("Kill switch activated");
        self.publish_ipc("engine", serde_json::json!({"event": "killed"}))
            .await;
    }

    pub async fn get_status(&self) -> EngineStatus {
        let state = self.state.read().await;
        let started = self.started_at.read().await;
        let targets = self.signal_router.list_targets().await;
        let orders = self.orders_today.read().await;
        let daily_pnl = self.risk_engine.get_daily_pnl().await;
        let poller_active = self.trade_poller.read().await.is_some();

        EngineStatus {
            state: *state,
            uptime_secs: started.elapsed().as_secs(),
            active_targets: targets.len(),
            ws_connections: if poller_active { 1 } else { 0 },
            orders_today: *orders,
            daily_pnl,
            last_signal_us: None,
        }
    }

    pub fn signal_router(&self) -> &SignalRouter {
        &self.signal_router
    }

    pub async fn add_target_to_poller(&self, address: String, target_id: String) {
        let p = self.trade_poller.read().await;
        if let Some(poller) = p.as_ref() {
            poller.add_target(address, target_id);
        }
    }

    pub async fn remove_target_from_poller(&self, address: &str) {
        let p = self.trade_poller.read().await;
        if let Some(poller) = p.as_ref() {
            poller.remove_target(address);
        }
    }

    pub fn risk_engine(&self) -> &RiskEngine {
        &self.risk_engine
    }

    pub fn telemetry(&self) -> &TelemetryStore {
        &self.telemetry
    }

    pub async fn config_read(&self) -> tokio::sync::RwLockReadGuard<'_, AppConfig> {
        self.config.read().await
    }

    pub async fn update_risk_config(&self, config: poly_bot_common::config::RiskConfig) {
        self.risk_engine.update_config(config.clone()).await;
        let mut app_config = self.config.write().await;
        app_config.risk = config;
    }

    pub async fn publish_status(&self, status: &EngineStatus) {
        let payload = serde_json::to_value(status)
            .unwrap_or_else(|_| serde_json::json!({"event": "status_update"}));
        self.publish_ipc("status", payload).await;
    }

    async fn publish_ipc(&self, channel: &str, payload: serde_json::Value) {
        let (client, full_channel) = {
            let redis = self.redis_client.read().await;
            let config = self.config.read().await;
            let client = redis.as_ref().map(|c| c.clone());
            let full_channel = format!("{}:{}", config.redis.channel_prefix, channel);
            (client, full_channel)
        };

        if let Some(client) = client {
            if let Ok(mut conn) = client.get_multiplexed_async_connection().await {
                let event = IpcEvent::new(channel, payload);
                if let Ok(msg) = event.to_redis_message() {
                    let _ = redis::cmd("PUBLISH")
                        .arg(&full_channel)
                        .arg(&msg)
                        .query_async::<i64>(&mut conn)
                        .await;
                }
            }
        }
    }

    async fn publish_ipc_inner(
        redis_client: &Arc<RwLock<Option<redis::Client>>>,
        config: &Arc<RwLock<AppConfig>>,
        channel: &str,
        payload: serde_json::Value,
    ) {
        let (client, full_channel) = {
            let redis = redis_client.read().await;
            let config = config.read().await;
            let client = redis.as_ref().map(|c| c.clone());
            let full_channel = format!("{}:{}", config.redis.channel_prefix, channel);
            (client, full_channel)
        };

        if let Some(client) = client {
            if let Ok(mut conn) = client.get_multiplexed_async_connection().await {
                let event = IpcEvent::new(channel, payload);
                if let Ok(msg) = event.to_redis_message() {
                    let _ = redis::cmd("PUBLISH")
                        .arg(&full_channel)
                        .arg(&msg)
                        .query_async::<i64>(&mut conn)
                        .await;
                }
            }
        }
    }

    pub async fn shutdown(&self) {
        info!("Shutting down engine...");
        {
            let mut state = self.state.write().await;
            *state = EngineState::Paused;
        }
        {
            let p = self.trade_poller.read().await;
            if let Some(poller) = p.as_ref() {
                poller.stop();
            }
        }
        self.telemetry.flush().await;
        info!("Engine shutdown complete");
    }
}
