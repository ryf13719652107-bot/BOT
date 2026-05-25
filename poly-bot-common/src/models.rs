use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target {
    pub id: String,
    pub address: String,
    pub label: String,
    pub enabled: bool,
    pub mode: FollowMode,
    pub order_type: OrderType,
    pub risk_override: Option<PerTargetRisk>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FollowMode {
    FixedRatio { ratio: f64 },
    VirtualEquity {
        target_virtual_capital: f64,
        my_capital: f64,
        leverage: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerTargetRisk {
    pub per_market_position_limit_usdc: f64,
    pub max_slippage_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: String,
    pub target_id: String,
    pub market: String,
    pub asset_id: String,
    pub side: OrderSide,
    pub price: f64,
    pub size: f64,
    pub order_type: OrderType,
    pub status: OrderStatus,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum OrderType {
    GTC,
    GTD,
    FOK,
    IOC,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum OrderStatus {
    Pending,
    Sent,
    Matching,
    Filled,
    PartiallyFilled,
    Cancelled,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub market: String,
    pub asset_id: String,
    pub side: OrderSide,
    pub size: f64,
    pub avg_price: f64,
    pub unrealized_pnl: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyPnl {
    pub date: String,
    pub total_pnl: f64,
    pub trade_count: u32,
    pub win_count: u32,
    pub loss_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiCredentials {
    pub api_key: String,
    pub secret: String,
    pub passphrase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderBookSnapshot {
    pub market: String,
    pub asset_id: String,
    pub bids: Vec<PriceLevel>,
    pub asks: Vec<PriceLevel>,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceLevel {
    pub price: f64,
    pub size: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketInfo {
    pub condition_id: String,
    pub question: String,
    pub tokens: Vec<TokenInfo>,
    pub active: bool,
    pub accepting_orders: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenInfo {
    pub token_id: String,
    pub outcome: String,
    pub price: f64,
}

impl Target {
    pub fn new(address: String, label: String, mode: FollowMode, order_type: OrderType) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            address,
            label,
            enabled: true,
            mode,
            order_type,
            risk_override: None,
        }
    }
}
