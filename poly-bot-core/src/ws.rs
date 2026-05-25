use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use poly_bot_common::config::CoreConfig;
use poly_bot_common::events::{SignalEvent, SignalSide, SignalSource, WsMessage};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, error, info, warn};

const PING_INTERVAL_MS: u64 = 10000;
const PONG_TIMEOUT_MS: u64 = 30000;

struct WsLink {
    id: usize,
    url: String,
    target_addresses: Vec<String>,
    _running: Arc<AtomicBool>,
    last_pong_us: Arc<AtomicI64>,
    signal_tx: mpsc::Sender<SignalEvent>,
    dedup_set: Arc<dashmap::DashSet<String>>,
    _core_config: CoreConfig,
}

impl WsLink {
    async fn run(&self) {
        while self._running.load(Ordering::Relaxed) {
            match self.connect_and_listen().await {
                Ok(()) => {
                    warn!(link_id = self.id, "WebSocket disconnected, reconnecting...");
                }
                Err(e) => {
                    error!(link_id = self.id, error = %e, "WebSocket error, reconnecting...");
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn connect_and_listen(&self) -> Result<()> {
        let (ws_stream, _) = tokio_tungstenite::connect_async(&self.url)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to connect WebSocket: {}", e))?;

        info!(link_id = self.id, "WebSocket connected");
        let (mut write_mut, mut read) = ws_stream.split();

        let subscribe_msg = self.build_subscribe_message();
        write_mut
            .send(Message::Text(subscribe_msg))
            .await
            .context("Failed to send subscribe message")?;

        let now_us = chrono::Utc::now().timestamp_micros();
        self.last_pong_us.store(now_us, Ordering::Relaxed);

        let ping_interval = Duration::from_millis(PING_INTERVAL_MS);
        let pong_timeout = Duration::from_millis(PONG_TIMEOUT_MS);
        let mut ping_ticker = time::interval(ping_interval);
        ping_ticker.tick().await;

        loop {
            tokio::select! {
                msg = read.next() => {
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            if text == "PONG" {
                                let now_us = chrono::Utc::now().timestamp_micros();
                                self.last_pong_us.store(now_us, Ordering::Relaxed);
                                debug!(link_id = self.id, "Received PONG");
                            } else {
                                self.handle_text_message(&text).await;
                            }
                        }
                        Some(Ok(Message::Ping(data))) => {
                            let _ = write_mut.send(Message::Pong(data)).await;
                        }
                        Some(Ok(Message::Pong(_))) => {
                            let now_us = chrono::Utc::now().timestamp_micros();
                            self.last_pong_us.store(now_us, Ordering::Relaxed);
                        }
                        Some(Err(e)) => {
                            return Err(anyhow::anyhow!("WS read error: {}", e));
                        }
                        None => {
                            return Err(anyhow::anyhow!("WS stream ended"));
                        }
                        _ => {}
                    }
                }
                _ = ping_ticker.tick() => {
                    let _ = write_mut.send(Message::Text("PING".into())).await;

                    let last = self.last_pong_us.load(Ordering::Relaxed);
                    let now = chrono::Utc::now().timestamp_micros();
                    if (now - last) > (pong_timeout.as_micros() as i64) {
                        warn!(link_id = self.id, "Pong timeout, triggering reconnect");
                        return Err(anyhow::anyhow!("Pong timeout"));
                    }
                }
            }
        }
    }

    fn build_subscribe_message(&self) -> String {
        let assets_ids: Vec<serde_json::Value> = self
            .target_addresses
            .iter()
            .map(|addr| serde_json::json!(addr))
            .collect();

        if assets_ids.is_empty() {
            let msg = serde_json::json!({
                "type": "market",
                "assets_ids": [],
            });
            return serde_json::to_string(&msg).unwrap_or_default();
        }

        let msg = serde_json::json!({
            "type": "market",
            "assets_ids": assets_ids,
        });

        serde_json::to_string(&msg).unwrap_or_default()
    }

    async fn handle_text_message(&self, text: &str) {
        let ws_msg: WsMessage = match unsafe { simd_json::from_str(&mut text.to_owned()) } {
            Ok(m) => m,
            Err(_) => match serde_json::from_str(text) {
                Ok(m) => m,
                Err(e) => {
                    debug!(link_id = self.id, error = %e, "Failed to parse WS message");
                    return;
                }
            },
        };

        if let Some(order_id) = &ws_msg.order_id {
            if !self.dedup_set.insert(order_id.clone()) {
                debug!(order_id = %order_id, "Duplicate signal, skipping");
                return;
            }
        }

        let side = match ws_msg.side.as_deref() {
            Some("BUY") => Some(SignalSide::Buy),
            Some("SELL") => Some(SignalSide::Sell),
            _ => None,
        };

        let price = ws_msg.price.as_ref().and_then(|p| p.parse::<f64>().ok());
        let size = ws_msg.size.as_ref().and_then(|s| s.parse::<f64>().ok());

        if let (Some(side), Some(price), Some(size), Some(market), Some(asset_id)) =
            (side, price, size, &ws_msg.market, &ws_msg.asset_id)
        {
            let signal = SignalEvent {
                target_address: String::new(),
                market: market.clone(),
                asset_id: asset_id.clone(),
                side,
                price,
                size,
                order_id: ws_msg.order_id.clone().unwrap_or_default(),
                timestamp_us: chrono::Utc::now().timestamp_micros(),
                source: SignalSource::ClobWs,
            };

            if self.signal_tx.send(signal).await.is_err() {
                warn!(link_id = self.id, "Signal channel closed");
            }
        }
    }
}

pub struct WsManager {
    links: Vec<WsLinkHandle>,
    signal_rx: mpsc::Receiver<SignalEvent>,
    running: Arc<AtomicBool>,
}

struct WsLinkHandle {
    _running: Arc<AtomicBool>,
    last_pong_us: Arc<AtomicI64>,
    join_handle: tokio::task::JoinHandle<()>,
}

impl WsManager {
    pub fn new(
        core_config: CoreConfig,
        ws_url: &str,
        target_addresses: Vec<String>,
    ) -> (Self, mpsc::Sender<SignalEvent>) {
        let (signal_tx, signal_rx) = mpsc::channel(1024);
        let running = Arc::new(AtomicBool::new(true));
        let dedup_set = Arc::new(dashmap::DashSet::new());

        let redundancy = core_config.ws_redundancy_count.max(1);
        let mut links = Vec::with_capacity(redundancy);

        for i in 0..redundancy {
            let link = WsLink {
                id: i,
                url: ws_url.to_string(),
                target_addresses: target_addresses.clone(),
                _running: running.clone(),
                last_pong_us: Arc::new(AtomicI64::new(0)),
                signal_tx: signal_tx.clone(),
                dedup_set: dedup_set.clone(),
                _core_config: core_config.clone(),
            };

            let link_running = link._running.clone();
            let link_last_pong = link.last_pong_us.clone();

            let handle = tokio::spawn(async move {
                link.run().await;
            });

            links.push(WsLinkHandle {
                _running: link_running,
                last_pong_us: link_last_pong,
                join_handle: handle,
            });
        }

        (
            Self {
                links,
                signal_rx,
                running,
            },
            signal_tx,
        )
    }

    pub fn take_signal_rx(&mut self) -> mpsc::Receiver<SignalEvent> {
        let (tx, rx) = mpsc::channel(1024);
        let old_rx = std::mem::replace(&mut self.signal_rx, rx);
        drop(tx);
        old_rx
    }

    pub fn latency_ms(&self) -> Vec<u64> {
        let now = chrono::Utc::now().timestamp_micros();
        self.links
            .iter()
            .map(|link| {
                let last = link.last_pong_us.load(Ordering::Relaxed);
                if now > last {
                    ((now - last) / 1000) as u64
                } else {
                    0
                }
            })
            .collect()
    }

    pub fn active_connections(&self) -> usize {
        self.links.len()
    }

    pub async fn shutdown(&self) {
        self.running.store(false, Ordering::Relaxed);
        for link in &self.links {
            link.join_handle.abort();
        }
        info!("WsManager shutdown complete");
    }
}
