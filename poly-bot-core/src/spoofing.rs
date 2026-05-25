use poly_bot_common::events::SignalEvent;
use std::collections::HashMap;
use std::time::Instant;
use tokio::sync::RwLock;
use tracing::{debug, warn};

const SPOOF_WINDOW_SECS: u64 = 5;
const MAX_CANCEL_RATE: f64 = 0.7;

struct TargetActivity {
    orders_placed: u64,
    orders_cancelled: u64,
    last_order_time: Instant,
    recent_actions: Vec<(Instant, ActionType)>,
}

#[derive(Clone, Copy)]
enum ActionType {
    Place,
    Cancel,
}

pub struct SpoofingFilter {
    targets: RwLock<HashMap<String, TargetActivity>>,
    spoof_window_secs: u64,
    max_cancel_rate: f64,
}

impl SpoofingFilter {
    pub fn new() -> Self {
        Self {
            targets: RwLock::new(HashMap::new()),
            spoof_window_secs: SPOOF_WINDOW_SECS,
            max_cancel_rate: MAX_CANCEL_RATE,
        }
    }

    pub async fn record_order_placed(&self, target_address: &str) {
        let mut targets = self.targets.write().await;
        let activity = targets
            .entry(target_address.to_string())
            .or_insert_with(|| TargetActivity {
                orders_placed: 0,
                orders_cancelled: 0,
                last_order_time: Instant::now(),
                recent_actions: Vec::new(),
            });

        activity.orders_placed += 1;
        activity.last_order_time = Instant::now();
        activity.recent_actions.push((Instant::now(), ActionType::Place));
        self.prune_old_actions(&mut activity.recent_actions);
    }

    pub async fn record_order_cancelled(&self, target_address: &str) {
        let mut targets = self.targets.write().await;
        let activity = targets
            .entry(target_address.to_string())
            .or_insert_with(|| TargetActivity {
                orders_placed: 0,
                orders_cancelled: 0,
                last_order_time: Instant::now(),
                recent_actions: Vec::new(),
            });

        activity.orders_cancelled += 1;
        activity.recent_actions
            .push((Instant::now(), ActionType::Cancel));
        self.prune_old_actions(&mut activity.recent_actions);
    }

    pub async fn is_spoofing(&self, target_address: &str) -> bool {
        let targets = self.targets.read().await;
        if let Some(activity) = targets.get(target_address) {
            let mut recent = activity.recent_actions.clone();
            self.prune_old_actions(&mut recent);

            if recent.len() < 3 {
                return false;
            }

            let places = recent
                .iter()
                .filter(|(_, a)| matches!(a, ActionType::Place))
                .count();
            let cancels = recent
                .iter()
                .filter(|(_, a)| matches!(a, ActionType::Cancel))
                .count();

            let cancel_rate = cancels as f64 / (places + cancels).max(1) as f64;

            if cancel_rate > self.max_cancel_rate {
                warn!(
                    target = %target_address,
                    cancel_rate = cancel_rate,
                    "Spoofing detected: high cancel rate"
                );
                return true;
            }
        }
        false
    }

    pub async fn should_follow_signal(&self, signal: &SignalEvent) -> bool {
        if self.is_spoofing(&signal.target_address).await {
            debug!(
                target = %signal.target_address,
                "Signal blocked by spoofing filter"
            );
            return false;
        }
        true
    }

    fn prune_old_actions(&self, actions: &mut Vec<(Instant, ActionType)>) {
        let cutoff = Instant::now() - std::time::Duration::from_secs(self.spoof_window_secs);
        actions.retain(|(time, _)| *time > cutoff);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use poly_bot_common::events::{SignalSide, SignalSource};

    fn make_signal(target: &str) -> SignalEvent {
        SignalEvent {
            target_address: target.to_string(),
            market: "test_market".to_string(),
            asset_id: "test_asset".to_string(),
            side: SignalSide::Buy,
            price: 0.5,
            size: 100.0,
            order_id: "order1".to_string(),
            timestamp_us: 0,
            source: SignalSource::ClobWs,
        }
    }

    #[tokio::test]
    async fn test_normal_activity_not_spoofing() {
        let filter = SpoofingFilter::new();
        filter.record_order_placed("addr1").await;
        filter.record_order_placed("addr1").await;
        filter.record_order_placed("addr1").await;

        let signal = make_signal("addr1");
        assert!(filter.should_follow_signal(&signal).await);
    }

    #[tokio::test]
    async fn test_high_cancel_rate_is_spoofing() {
        let filter = SpoofingFilter::new();
        filter.record_order_placed("addr1").await;
        filter.record_order_cancelled("addr1").await;
        filter.record_order_cancelled("addr1").await;
        filter.record_order_cancelled("addr1").await;

        assert!(filter.is_spoofing("addr1").await);
    }

    #[tokio::test]
    async fn test_unknown_target_not_spoofing() {
        let filter = SpoofingFilter::new();
        assert!(!filter.is_spoofing("unknown").await);
    }
}
