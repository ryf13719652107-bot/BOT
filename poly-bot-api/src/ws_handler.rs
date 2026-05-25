use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use tracing::{debug, info};

pub async fn handle_ws(socket: WebSocket) {
    let (mut sender, mut receiver) = socket.split();

    info!("Frontend WebSocket client connected");

    let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));

    loop {
        tokio::select! {
            msg = receiver.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        debug!(msg = %text, "Received WS message from frontend");
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        info!("Frontend WebSocket client disconnected");
                        break;
                    }
                    _ => {}
                }
            }
            _ = interval.tick() => {
                let heartbeat = serde_json::json!({
                    "type": "heartbeat",
                    "timestamp": chrono::Utc::now().to_rfc3339(),
                });
                if sender
                    .send(Message::Text(serde_json::to_string(&heartbeat).unwrap_or_default().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }
    }
}
