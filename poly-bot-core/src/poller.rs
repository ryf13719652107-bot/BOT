use anyhow::Result;
use dashmap::DashMap;
use poly_bot_common::config::PolymarketConfig;
use poly_bot_common::events::{SignalEvent, SignalSide, SignalSource};
use reqwest::Client;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

#[derive(Debug, Clone, Deserialize)]
struct TradeRecord {
    #[serde(rename = "proxyWallet")]
    proxy_wallet: String,
    side: String,
    asset: String,
    #[serde(rename = "conditionId")]
    condition_id: String,
    size: f64,
    price: f64,
    timestamp: i64,
    #[serde(rename = "transactionHash")]
    transaction_hash: Option<String>,
}

pub struct TradePoller {
    http: Client,
    data_api_url: String,
    signal_tx: mpsc::Sender<SignalEvent>,
    last_seen: Arc<DashMap<String, i64>>,
    targets: Arc<DashMap<String, String>>,
    running: Arc<std::sync::atomic::AtomicBool>,
}

impl TradePoller {
    pub fn new(
        config: &PolymarketConfig,
        signal_tx: mpsc::Sender<SignalEvent>,
    ) -> Result<Self> {
        let http = Client::builder()
            .use_rustls_tls()
            .timeout(Duration::from_secs(10))
            .build()?;

        Ok(Self {
            http,
            data_api_url: config.data_api_url.clone(),
            signal_tx,
            last_seen: Arc::new(DashMap::new()),
            targets: Arc::new(DashMap::new()),
            running: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        })
    }

    pub fn add_target(&self, address: String, target_id: String) {
        let key = address.to_lowercase();
        if !self.last_seen.contains_key(&key) {
            self.last_seen.insert(key.clone(), 0);
        }
        self.targets.insert(key, target_id);
        info!(address = %address, "Target added to trade poller");
    }

    pub fn remove_target(&self, address: &str) {
        let key = address.to_lowercase();
        self.targets.remove(&key);
        self.last_seen.remove(&key);
        info!(address = %address, "Target removed from trade poller");
    }

    pub fn stop(&self) {
        self.running.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    pub async fn run(&self, poll_interval_ms: u64) {
        let mut interval = tokio::time::interval(Duration::from_millis(poll_interval_ms));
        interval.tick().await;

        info!(poll_interval_ms = poll_interval_ms, "Trade poller started");

        while self.running.load(std::sync::atomic::Ordering::Relaxed) {
            interval.tick().await;

            let addresses: Vec<String> = self.targets.iter().map(|e| e.key().clone()).collect();

            for address in &addresses {
                if let Err(e) = self.poll_address(address).await {
                    debug!(address = %address, error = %e, "Poll failed for address");
                }
            }
        }

        info!("Trade poller stopped");
    }

    async fn poll_address(&self, address: &str) -> Result<()> {
        let url = format!(
            "{}/trades?user={}&limit=10",
            self.data_api_url, address
        );

        let resp = self.http.get(&url).send().await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            error!(address = %address, status = %status, body = %body, "Data API request failed");
            anyhow::bail!("Data API returned status {}", status);
        }

        let trades: Vec<TradeRecord> = resp.json().await?;

        let last_seen_ts = self
            .last_seen
            .get(address)
            .map(|g| *g.value())
            .unwrap_or(0);

        let mut newest_ts = last_seen_ts;
        let mut new_signals = Vec::new();

        for trade in &trades {
            if trade.timestamp <= last_seen_ts {
                continue;
            }

            if trade.timestamp > newest_ts {
                newest_ts = trade.timestamp;
            }

            if last_seen_ts == 0 {
                continue;
            }

            let side = match trade.side.to_uppercase().as_str() {
                "BUY" => SignalSide::Buy,
                "SELL" => SignalSide::Sell,
                _ => continue,
            };

            let signal = SignalEvent {
                target_address: trade.proxy_wallet.clone(),
                market: trade.condition_id.clone(),
                asset_id: trade.asset.clone(),
                side,
                price: trade.price,
                size: trade.size,
                order_id: trade
                    .transaction_hash
                    .clone()
                    .unwrap_or_else(|| format!("data-{}", trade.timestamp)),
                timestamp_us: trade.timestamp * 1_000_000,
                source: SignalSource::DataApi,
            };

            new_signals.push(signal);
        }

        if newest_ts > last_seen_ts {
            if let Some(mut entry) = self.last_seen.get_mut(address) {
                *entry.value_mut() = newest_ts;
            }
        }

        for signal in new_signals {
            debug!(
                address = %signal.target_address,
                side = ?signal.side,
                price = signal.price,
                size = signal.size,
                market = %signal.market,
                "New trade detected for target"
            );

            if self.signal_tx.send(signal).await.is_err() {
                warn!("Signal channel closed, stopping poller");
                self.stop();
                return Ok(());
            }
        }

        Ok(())
    }
}
