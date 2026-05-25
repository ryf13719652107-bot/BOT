use poly_bot_common::events::SignalEvent;
use poly_bot_common::models::Target;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info};

pub struct SignalRouter {
    targets: Arc<RwLock<HashMap<String, Target>>>,
    target_address_map: Arc<RwLock<HashMap<String, String>>>,
}

impl SignalRouter {
    pub fn new() -> Self {
        Self {
            targets: Arc::new(RwLock::new(HashMap::new())),
            target_address_map: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn add_target(&self, target: Target) {
        let addr = target.address.clone().to_lowercase();
        let id = target.id.clone();
        self.targets.write().await.insert(id.clone(), target);
        self.target_address_map.write().await.insert(addr.clone(), id);
        info!(address = %addr, "Target added to signal router");
    }

    pub async fn remove_target(&self, target_id: &str) {
        if let Some(target) = self.targets.write().await.remove(target_id) {
            let addr = target.address.to_lowercase();
            self.target_address_map
                .write()
                .await
                .remove(&addr);
            info!(target_id = %target_id, "Target removed from signal router");
        }
    }

    pub async fn toggle_target(&self, target_id: &str, enabled: bool) {
        let mut targets = self.targets.write().await;
        if let Some(target) = targets.get_mut(target_id) {
            target.enabled = enabled;
            info!(target_id = %target_id, enabled = enabled, "Target toggled");
        }
    }

    pub async fn get_target(&self, target_id: &str) -> Option<Target> {
        let targets = self.targets.read().await;
        targets.get(target_id).cloned()
    }

    pub async fn route_signal(&self, signal: &mut SignalEvent) -> Option<RoutedSignal> {
        let targets = self.targets.read().await;
        let addr_map = self.target_address_map.read().await;

        let lookup_key = signal.target_address.to_lowercase();
        let target_id = addr_map.get(&lookup_key)?;

        let target = targets.get(target_id)?;

        if !target.enabled {
            debug!(target_id = %target_id, "Target disabled, skipping signal");
            return None;
        }

        let parsed_us = chrono::Utc::now().timestamp_micros();

        Some(RoutedSignal {
            signal: signal.clone(),
            target: target.clone(),
            parsed_at_us: parsed_us,
        })
    }

    pub async fn list_targets(&self) -> Vec<Target> {
        self.targets.read().await.values().cloned().collect()
    }

    pub async fn update_target(&self, target: Target) {
        let addr = target.address.clone().to_lowercase();
        let id = target.id.clone();
        self.targets.write().await.insert(id.clone(), target);
        self.target_address_map.write().await.insert(addr, id);
    }
}

#[derive(Debug, Clone)]
pub struct RoutedSignal {
    pub signal: SignalEvent,
    pub target: Target,
    pub parsed_at_us: i64,
}
