use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalEvent {
    pub target_address: String,
    pub market: String,
    pub asset_id: String,
    pub side: SignalSide,
    pub price: f64,
    pub size: f64,
    pub order_id: String,
    pub timestamp_us: i64,
    pub source: SignalSource,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum SignalSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum SignalSource {
    ClobWs,
    DataApi,
    Mempool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsMessage {
    pub event_type: String,
    pub asset_id: Option<String>,
    pub market: Option<String>,
    pub side: Option<String>,
    pub price: Option<String>,
    pub size: Option<String>,
    pub order_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryRecord {
    pub order_id: String,
    pub target_address: String,
    pub market: String,
    pub t1_signal_captured_us: i64,
    pub t2_parsed_us: i64,
    pub t3_order_sent_us: i64,
    pub t4_filled_us: i64,
    pub expected_price: f64,
    pub actual_price: f64,
    pub slippage_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub state: EngineState,
    pub uptime_secs: u64,
    pub active_targets: usize,
    pub ws_connections: usize,
    pub orders_today: u32,
    pub daily_pnl: f64,
    pub last_signal_us: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum EngineState {
    Running,
    Paused,
    CircuitBroken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskAlert {
    pub alert_type: RiskAlertType,
    pub message: String,
    pub timestamp_us: i64,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum RiskAlertType {
    SlippageExceeded,
    DailyLossLimit,
    MarketPositionLimit,
    CircuitBreakerTriggered,
    SpoofingDetected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcEvent {
    pub channel: String,
    pub payload: serde_json::Value,
}

impl IpcEvent {
    pub fn new(channel: &str, payload: serde_json::Value) -> Self {
        Self {
            channel: channel.to_string(),
            payload,
        }
    }

    pub fn to_redis_message(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn from_redis_message(msg: &str) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(msg)?)
    }
}
