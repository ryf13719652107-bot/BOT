use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub core: CoreConfig,
    pub polymarket: PolymarketConfig,
    pub redis: RedisConfig,
    pub risk: RiskConfig,
    pub telemetry: TelemetryConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreConfig {
    pub heartbeat_interval_ms: u64,
    pub reconnect_timeout_ms: u64,
    pub ws_redundancy_count: usize,
    pub max_targets: usize,
    pub poll_interval_ms: u64,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            heartbeat_interval_ms: 10000,
            reconnect_timeout_ms: 30000,
            ws_redundancy_count: 2,
            max_targets: 10,
            poll_interval_ms: 5000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolymarketConfig {
    pub clob_api_url: String,
    pub data_api_url: String,
    pub ws_url: String,
    pub chain_id: u64,
    pub private_key: String,
    pub signature_type: u8,
    pub funder_address: String,
    #[serde(default)]
    pub clob_proxy_url: String,
}

impl Default for PolymarketConfig {
    fn default() -> Self {
        Self {
            clob_api_url: "https://clob.polymarket.com".to_string(),
            data_api_url: "https://data-api.polymarket.com".to_string(),
            ws_url: "wss://ws-subscriptions-clob.polymarket.com/ws/market".to_string(),
            chain_id: 137,
            private_key: String::new(),
            signature_type: 1,
            funder_address: String::new(),
            clob_proxy_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedisConfig {
    pub url: String,
    pub channel_prefix: String,
}

impl Default for RedisConfig {
    fn default() -> Self {
        Self {
            url: "redis://127.0.0.1:6379".to_string(),
            channel_prefix: "poly-bot".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskConfig {
    pub max_slippage_pct: f64,
    pub daily_loss_limit_usdc: f64,
    pub single_order_max_usdc: f64,
    pub per_market_position_limit_usdc: f64,
    pub circuit_breaker_enabled: bool,
}

impl Default for RiskConfig {
    fn default() -> Self {
        Self {
            max_slippage_pct: 2.0,
            daily_loss_limit_usdc: 500.0,
            single_order_max_usdc: 100.0,
            per_market_position_limit_usdc: 500.0,
            circuit_breaker_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryConfig {
    pub db_path: String,
    pub async_flush_interval_ms: u64,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            db_path: "/tmp/poly-bot-telemetry.db".to_string(),
            async_flush_interval_ms: 100,
        }
    }
}

impl AppConfig {
    pub fn load_from_toml(path: &str) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let mut config: AppConfig = toml::from_str(&content)?;
        Self::apply_env_overrides(&mut config);
        Ok(config)
    }

    pub fn load_or_default(path: &str) -> Self {
        let mut config = Self::load_from_toml(path).unwrap_or_else(|e| {
            tracing::warn!("Failed to load config from {}: {}, using defaults", path, e);
            Self::default()
        });
        Self::apply_env_overrides(&mut config);
        config
    }

    fn apply_env_overrides(config: &mut AppConfig) {
        if let Ok(key) = std::env::var("POLY_PRIVATE_KEY") {
            if !key.is_empty() {
                config.polymarket.private_key = key;
                tracing::info!("Polymarket private key loaded from POLY_PRIVATE_KEY env");
            }
        }
        if let Ok(addr) = std::env::var("POLY_FUNDER_ADDRESS") {
            if !addr.is_empty() {
                config.polymarket.funder_address = addr;
                tracing::info!("Funder address loaded from POLY_FUNDER_ADDRESS env");
            }
        }
        if let Ok(url) = std::env::var("REDIS_URL") {
            if !url.is_empty() {
                config.redis.url = url;
            }
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            core: CoreConfig::default(),
            polymarket: PolymarketConfig::default(),
            redis: RedisConfig::default(),
            risk: RiskConfig::default(),
            telemetry: TelemetryConfig::default(),
        }
    }
}
