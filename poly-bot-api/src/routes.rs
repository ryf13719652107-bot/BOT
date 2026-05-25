use axum::{
    extract::{Path, State, WebSocketUpgrade},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use poly_bot_common::events::IpcEvent;
use poly_bot_common::models::{FollowMode, OrderType, Target};

use crate::state::AppState;

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/status", get(get_status))
        .route("/api/engine/start", post(engine_start))
        .route("/api/engine/pause", post(engine_pause))
        .route("/api/engine/resume", post(engine_resume))
        .route("/api/engine/kill", post(engine_kill))
        .route("/api/targets", get(list_targets).post(add_target))
        .route("/api/targets/{id}", get(get_target).put(update_target).delete(delete_target))
        .route("/api/targets/{id}/toggle", post(toggle_target))
        .route("/api/risk", get(get_risk_config).put(update_risk_config))
        .route("/api/telemetry", get(get_telemetry))
        .route("/api/positions", get(get_positions))
        .route("/api/ws", get(ws_upgrade))
        .with_state(state)
}

async fn get_status(State(state): State<AppState>) -> Json<poly_bot_common::events::EngineStatus> {
    let status = state.engine_status.read().await;
    Json(status.clone())
}

async fn engine_start(State(state): State<AppState>) -> impl IntoResponse {
    publish_ipc(&state, "engine", serde_json::json!({"command": "start"})).await;
    StatusCode::OK
}

async fn engine_pause(State(state): State<AppState>) -> impl IntoResponse {
    publish_ipc(&state, "engine", serde_json::json!({"command": "pause"})).await;
    StatusCode::OK
}

async fn engine_resume(State(state): State<AppState>) -> impl IntoResponse {
    publish_ipc(&state, "engine", serde_json::json!({"command": "resume"})).await;
    StatusCode::OK
}

async fn engine_kill(State(state): State<AppState>) -> impl IntoResponse {
    publish_ipc(&state, "engine", serde_json::json!({"command": "kill"})).await;
    StatusCode::OK
}

async fn list_targets(State(state): State<AppState>) -> Json<Vec<Target>> {
    let targets = state.targets.read().await;
    Json(targets.clone())
}

async fn add_target(
    State(state): State<AppState>,
    Json(payload): Json<AddTargetRequest>,
) -> impl IntoResponse {
    let mode = match payload.mode_type.as_str() {
        "fixed_ratio" => FollowMode::FixedRatio {
            ratio: payload.ratio.unwrap_or(0.02),
        },
        "virtual_equity" => FollowMode::VirtualEquity {
            target_virtual_capital: payload.target_virtual_capital.unwrap_or(50000.0),
            my_capital: payload.my_capital.unwrap_or(5000.0),
            leverage: payload.leverage.unwrap_or(1.0),
        },
        _ => FollowMode::FixedRatio { ratio: 0.02 },
    };

    let order_type = match payload.order_type.as_deref() {
        Some("GTC") => OrderType::GTC,
        Some("FOK") => OrderType::FOK,
        _ => OrderType::IOC,
    };

    let target = Target::new(payload.address, payload.label, mode, order_type);

    publish_ipc(
        &state,
        "target",
        serde_json::json!({"command": "add", "target": target}),
    )
    .await;

    let mut targets = state.targets.write().await;
    targets.push(target.clone());

    (StatusCode::CREATED, Json(target))
}

async fn get_target(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let targets = state.targets.read().await;
    match targets.iter().find(|t| t.id == id) {
        Some(target) => (StatusCode::OK, Json(Some(target.clone()))),
        None => (StatusCode::NOT_FOUND, Json(None)),
    }
}

async fn update_target(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateTargetRequest>,
) -> impl IntoResponse {
    let mut targets = state.targets.write().await;
    if let Some(target) = targets.iter_mut().find(|t| t.id == id) {
        if let Some(label) = payload.label {
            target.label = label;
        }
        if let Some(enabled) = payload.enabled {
            target.enabled = enabled;
        }
        if let Some(mode) = payload.mode {
            target.mode = mode;
        }
        if let Some(order_type) = payload.order_type {
            target.order_type = order_type;
        }
        if let Some(risk) = payload.risk_override {
            target.risk_override = Some(risk);
        }
        publish_ipc(
            &state,
            "target",
            serde_json::json!({"command": "update", "target": target}),
        )
        .await;
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn delete_target(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let mut targets = state.targets.write().await;
    let len_before = targets.len();
    targets.retain(|t| t.id != id);
    if targets.len() < len_before {
        publish_ipc(
            &state,
            "target",
            serde_json::json!({"command": "delete", "target_id": id}),
        )
        .await;
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn toggle_target(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let mut targets = state.targets.write().await;
    if let Some(target) = targets.iter_mut().find(|t| t.id == id) {
        target.enabled = !target.enabled;
        publish_ipc(
            &state,
            "target",
            serde_json::json!({"command": "toggle", "target_id": id, "enabled": target.enabled}),
        )
        .await;
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn get_risk_config(
    State(state): State<AppState>,
) -> Json<poly_bot_common::config::RiskConfig> {
    let config = state.risk_config.read().await;
    Json(config.clone())
}

async fn update_risk_config(
    State(state): State<AppState>,
    Json(payload): Json<poly_bot_common::config::RiskConfig>,
) -> impl IntoResponse {
    let mut config = state.risk_config.write().await;
    *config = payload.clone();
    publish_ipc(
        &state,
        "risk",
        serde_json::json!({"command": "update_config", "config": payload}),
    )
    .await;
    StatusCode::OK
}

async fn get_telemetry(State(state): State<AppState>) -> Json<crate::state::TelemetrySummary> {
    let summary = state.telemetry_summary.read().await;
    Json(summary.clone())
}

async fn get_positions(State(state): State<AppState>) -> impl IntoResponse {
    publish_ipc(&state, "positions", serde_json::json!({"command": "list"})).await;
    Json(Vec::<poly_bot_common::models::Position>::new())
}

async fn ws_upgrade(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(crate::ws_handler::handle_ws)
}

async fn publish_ipc(state: &AppState, channel: &str, payload: serde_json::Value) {
    if let Some(client) = state.redis_client.as_ref() {
        if let Ok(mut conn) = client.get_multiplexed_async_connection().await {
            let event = IpcEvent::new(channel, payload);
            if let Ok(msg) = event.to_redis_message() {
                let _ = redis::cmd("PUBLISH")
                    .arg(format!("poly-bot:{}", channel))
                    .arg(&msg)
                    .query_async::<i64>(&mut conn)
                    .await;
            }
        }
    }
}

#[derive(serde::Deserialize)]
pub struct AddTargetRequest {
    pub address: String,
    pub label: String,
    pub mode_type: String,
    pub ratio: Option<f64>,
    pub target_virtual_capital: Option<f64>,
    pub my_capital: Option<f64>,
    pub leverage: Option<f64>,
    #[serde(default)]
    pub order_type: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct UpdateTargetRequest {
    pub label: Option<String>,
    pub enabled: Option<bool>,
    pub mode: Option<FollowMode>,
    pub order_type: Option<OrderType>,
    pub risk_override: Option<poly_bot_common::models::PerTargetRisk>,
}
