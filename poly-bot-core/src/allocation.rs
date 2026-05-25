use poly_bot_common::events::SignalSide;
use poly_bot_common::models::{FollowMode, OrderSide};

pub struct AllocationEngine;

impl AllocationEngine {
    pub fn calculate_order_size(
        mode: &FollowMode,
        _signal_side: SignalSide,
        _signal_price: f64,
        signal_size: f64,
    ) -> Option<f64> {
        match mode {
            FollowMode::FixedRatio { ratio } => {
                let order_size = signal_size * ratio;
                if order_size <= 0.0 {
                    return None;
                }
                Some(order_size)
            }
            FollowMode::VirtualEquity {
                target_virtual_capital,
                my_capital,
                leverage,
            } => {
                if *target_virtual_capital <= 0.0 || *my_capital <= 0.0 {
                    return None;
                }
                let target_ratio = signal_size / *target_virtual_capital;
                let order_size = my_capital * target_ratio * leverage;
                if order_size <= 0.0 {
                    return None;
                }
                Some(order_size)
            }
        }
    }

    pub fn signal_side_to_order_side(side: SignalSide) -> OrderSide {
        match side {
            SignalSide::Buy => OrderSide::Buy,
            SignalSide::Sell => OrderSide::Sell,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fixed_ratio() {
        let mode = FollowMode::FixedRatio { ratio: 0.02 };
        let size = AllocationEngine::calculate_order_size(&mode, SignalSide::Buy, 0.55, 1000.0);
        assert!((size.unwrap() - 20.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_virtual_equity() {
        let mode = FollowMode::VirtualEquity {
            target_virtual_capital: 50000.0,
            my_capital: 5000.0,
            leverage: 1.0,
        };
        let size = AllocationEngine::calculate_order_size(&mode, SignalSide::Buy, 0.55, 1000.0);
        let expected = 5000.0 * (1000.0 / 50000.0) * 1.0;
        assert!((size.unwrap() - expected).abs() < f64::EPSILON);
    }

    #[test]
    fn test_virtual_equity_with_leverage() {
        let mode = FollowMode::VirtualEquity {
            target_virtual_capital: 50000.0,
            my_capital: 5000.0,
            leverage: 2.0,
        };
        let size = AllocationEngine::calculate_order_size(&mode, SignalSide::Buy, 0.55, 1000.0);
        let expected = 5000.0 * (1000.0 / 50000.0) * 2.0;
        assert!((size.unwrap() - expected).abs() < f64::EPSILON);
    }

    #[test]
    fn test_zero_ratio_returns_none() {
        let mode = FollowMode::FixedRatio { ratio: 0.0 };
        let size = AllocationEngine::calculate_order_size(&mode, SignalSide::Buy, 0.55, 1000.0);
        assert!(size.is_none());
    }

    #[test]
    fn test_zero_capital_returns_none() {
        let mode = FollowMode::VirtualEquity {
            target_virtual_capital: 0.0,
            my_capital: 5000.0,
            leverage: 1.0,
        };
        let size = AllocationEngine::calculate_order_size(&mode, SignalSide::Buy, 0.55, 1000.0);
        assert!(size.is_none());
    }
}
