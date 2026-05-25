use poly_bot_common::config::RiskConfig;
use poly_bot_common::events::{RiskAlert, RiskAlertType};
use poly_bot_common::models::PerTargetRisk;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn};

pub struct RiskEngine {
    config: Arc<RwLock<RiskConfig>>,
    market_positions: Arc<RwLock<std::collections::HashMap<String, f64>>>,
    daily_pnl: Arc<RwLock<f64>>,
    daily_loss: Arc<RwLock<f64>>,
    circuit_broken: Arc<RwLock<bool>>,
}

impl RiskEngine {
    pub fn new(config: RiskConfig) -> Self {
        Self {
            config: Arc::new(RwLock::new(config)),
            market_positions: Arc::new(RwLock::new(std::collections::HashMap::new())),
            daily_pnl: Arc::new(RwLock::new(0.0)),
            daily_loss: Arc::new(RwLock::new(0.0)),
            circuit_broken: Arc::new(RwLock::new(false)),
        }
    }

    pub async fn check_slippage(
        &self,
        expected_price: f64,
        actual_price: f64,
        target_risk: Option<&PerTargetRisk>,
    ) -> Result<(), RiskAlert> {
        let config = self.config.read().await;
        let max_slippage = target_risk
            .map(|r| r.max_slippage_pct)
            .unwrap_or(config.max_slippage_pct);

        if expected_price <= 0.0 {
            return Err(RiskAlert {
                alert_type: RiskAlertType::SlippageExceeded,
                message: "Invalid expected price".to_string(),
                timestamp_us: chrono::Utc::now().timestamp_micros(),
                details: serde_json::json!({
                    "expected_price": expected_price,
                    "actual_price": actual_price,
                }),
            });
        }

        let slippage_pct = ((actual_price - expected_price).abs() / expected_price) * 100.0;

        if slippage_pct > max_slippage {
            return Err(RiskAlert {
                alert_type: RiskAlertType::SlippageExceeded,
                message: format!(
                    "Slippage {:.2}% exceeds limit {:.2}%",
                    slippage_pct, max_slippage
                ),
                timestamp_us: chrono::Utc::now().timestamp_micros(),
                details: serde_json::json!({
                    "expected_price": expected_price,
                    "actual_price": actual_price,
                    "slippage_pct": slippage_pct,
                    "max_slippage_pct": max_slippage,
                }),
            });
        }

        Ok(())
    }

    pub async fn check_market_position_limit(
        &self,
        market: &str,
        additional_size_usdc: f64,
        target_risk: Option<&PerTargetRisk>,
    ) -> Result<(), RiskAlert> {
        let config = self.config.read().await;
        let limit = target_risk
            .map(|r| r.per_market_position_limit_usdc)
            .unwrap_or(config.per_market_position_limit_usdc);

        let positions = self.market_positions.read().await;
        let current = positions.get(market).copied().unwrap_or(0.0);
        let new_total = current + additional_size_usdc;

        if new_total > limit {
            return Err(RiskAlert {
                alert_type: RiskAlertType::MarketPositionLimit,
                message: format!(
                    "Market {} position ${:.2} would exceed limit ${:.2}",
                    market, new_total, limit
                ),
                timestamp_us: chrono::Utc::now().timestamp_micros(),
                details: serde_json::json!({
                    "market": market,
                    "current_position": current,
                    "additional_size": additional_size_usdc,
                    "new_total": new_total,
                    "limit": limit,
                }),
            });
        }

        Ok(())
    }

    pub async fn check_daily_loss(&self) -> Result<(), RiskAlert> {
        let config = self.config.read().await;
        let daily_loss = self.daily_loss.read().await;

        if *daily_loss > config.daily_loss_limit_usdc {
            return Err(RiskAlert {
                alert_type: RiskAlertType::DailyLossLimit,
                message: format!(
                    "Daily loss ${:.2} exceeds limit ${:.2}",
                    *daily_loss, config.daily_loss_limit_usdc
                ),
                timestamp_us: chrono::Utc::now().timestamp_micros(),
                details: serde_json::json!({
                    "daily_loss": *daily_loss,
                    "limit": config.daily_loss_limit_usdc,
                }),
            });
        }

        Ok(())
    }

    pub async fn check_single_order_limit(
        &self,
        order_size_usdc: f64,
    ) -> Result<(), RiskAlert> {
        let config = self.config.read().await;

        if order_size_usdc > config.single_order_max_usdc {
            return Err(RiskAlert {
                alert_type: RiskAlertType::MarketPositionLimit,
                message: format!(
                    "Order size ${:.2} exceeds single order limit ${:.2}",
                    order_size_usdc, config.single_order_max_usdc
                ),
                timestamp_us: chrono::Utc::now().timestamp_micros(),
                details: serde_json::json!({
                    "order_size": order_size_usdc,
                    "limit": config.single_order_max_usdc,
                }),
            });
        }

        Ok(())
    }

    pub async fn is_circuit_broken(&self) -> bool {
        *self.circuit_broken.read().await
    }

    pub async fn trigger_circuit_breaker(&self, reason: &str) {
        let mut broken = self.circuit_broken.write().await;
        *broken = true;
        warn!(reason = reason, "Circuit breaker triggered!");
    }

    pub async fn reset_circuit_breaker(&self) {
        let mut broken = self.circuit_broken.write().await;
        *broken = false;
        info!("Circuit breaker reset");
    }

    pub async fn update_market_position(&self, market: &str, size_usdc: f64) {
        let mut positions = self.market_positions.write().await;
        let current = positions.entry(market.to_string()).or_insert(0.0);
        *current += size_usdc;
    }

    pub async fn update_daily_pnl(&self, pnl: f64) {
        let mut daily_pnl = self.daily_pnl.write().await;
        *daily_pnl += pnl;
        if pnl < 0.0 {
            let mut daily_loss = self.daily_loss.write().await;
            *daily_loss += pnl.abs();
        }
    }

    pub async fn update_config(&self, new_config: RiskConfig) {
        let mut config = self.config.write().await;
        *config = new_config;
    }

    pub async fn get_config(&self) -> RiskConfig {
        self.config.read().await.clone()
    }

    pub async fn get_daily_pnl(&self) -> f64 {
        *self.daily_pnl.read().await
    }

    pub async fn get_market_positions(&self) -> std::collections::HashMap<String, f64> {
        self.market_positions.read().await.clone()
    }

    pub async fn full_check(
        &self,
        market: &str,
        order_size_usdc: f64,
        expected_price: f64,
        actual_price: f64,
        target_risk: Option<&PerTargetRisk>,
    ) -> Result<(), Vec<RiskAlert>> {
        let mut alerts = Vec::new();

        if self.is_circuit_broken().await {
            alerts.push(RiskAlert {
                alert_type: RiskAlertType::CircuitBreakerTriggered,
                message: "Circuit breaker is active".to_string(),
                timestamp_us: chrono::Utc::now().timestamp_micros(),
                details: serde_json::json!({}),
            });
        }

        if let Err(alert) = self.check_slippage(expected_price, actual_price, target_risk).await {
            alerts.push(alert);
        }

        if let Err(alert) = self
            .check_market_position_limit(market, order_size_usdc, target_risk)
            .await
        {
            alerts.push(alert);
        }

        if let Err(alert) = self.check_single_order_limit(order_size_usdc).await {
            alerts.push(alert);
        }

        if let Err(alert) = self.check_daily_loss().await {
            alerts.push(alert);
        }

        if alerts.is_empty() {
            Ok(())
        } else {
            Err(alerts)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_config() -> RiskConfig {
        RiskConfig {
            max_slippage_pct: 2.0,
            daily_loss_limit_usdc: 500.0,
            single_order_max_usdc: 100.0,
            per_market_position_limit_usdc: 500.0,
            circuit_breaker_enabled: true,
        }
    }

    #[tokio::test]
    async fn test_slippage_pass() {
        let engine = RiskEngine::new(default_config());
        let result = engine.check_slippage(0.50, 0.505, None).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_slippage_fail() {
        let engine = RiskEngine::new(default_config());
        let result = engine.check_slippage(0.50, 0.55, None).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_market_position_limit_pass() {
        let engine = RiskEngine::new(default_config());
        let result = engine
            .check_market_position_limit("market1", 100.0, None)
            .await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_market_position_limit_fail() {
        let engine = RiskEngine::new(default_config());
        engine
            .update_market_position("market1", 450.0)
            .await;
        let result = engine
            .check_market_position_limit("market1", 100.0, None)
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_daily_loss_limit() {
        let engine = RiskEngine::new(default_config());
        engine.update_daily_pnl(-600.0).await;
        let result = engine.check_daily_loss().await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_circuit_breaker() {
        let engine = RiskEngine::new(default_config());
        assert!(!engine.is_circuit_broken().await);
        engine.trigger_circuit_breaker("test").await;
        assert!(engine.is_circuit_broken().await);
        engine.reset_circuit_breaker().await;
        assert!(!engine.is_circuit_broken().await);
    }

    #[tokio::test]
    async fn test_per_target_risk_override() {
        let engine = RiskEngine::new(default_config());
        let override_risk = PerTargetRisk {
            per_market_position_limit_usdc: 200.0,
            max_slippage_pct: 5.0,
        };
        let result = engine
            .check_market_position_limit("market1", 150.0, Some(&override_risk))
            .await;
        assert!(result.is_ok());

        engine.update_market_position("market1", 150.0).await;

        let result = engine
            .check_market_position_limit("market1", 100.0, Some(&override_risk))
            .await;
        assert!(result.is_err());
    }
}
