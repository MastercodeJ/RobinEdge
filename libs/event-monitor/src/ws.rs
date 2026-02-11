use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{error, info, warn};

/// Open a WebSocket connection, send an `eth_subscribe` request, and return
/// a stream of subscription results.
///
/// The caller provides the JSON-RPC params for `eth_subscribe`.
/// Returns a receiver that yields each `params.result` object from the
/// subscription.
pub async fn subscribe(
    ws_endpoint: &str,
    subscribe_params: Value,
) -> Result<tokio::sync::mpsc::Receiver<Value>> {
    let (ws_stream, _) = connect_async(ws_endpoint)
        .await
        .context("WebSocket connection failed")?;

    let (mut write, mut read) = ws_stream.split();
    let (tx, rx) = tokio::sync::mpsc::channel::<Value>(512);

    // Send the subscribe request.
    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "eth_subscribe",
        "params": subscribe_params,
    });

    write
        .send(Message::Text(request.to_string()))
        .await
        .context("Failed to send subscribe request")?;

    // Read the subscription confirmation.
    if let Some(Ok(msg)) = read.next().await {
        let text = msg.to_text().unwrap_or("");
        let resp: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        if let Some(sub_id) = resp.get("result") {
            info!(subscription_id = %sub_id, "WebSocket subscription active");
        } else if let Some(err) = resp.get("error") {
            anyhow::bail!("Subscription error: {}", err);
        }
    }

    // Spawn a task to forward subscription messages.
    tokio::spawn(async move {
        while let Some(msg_result) = read.next().await {
            match msg_result {
                Ok(Message::Text(text)) => {
                    match serde_json::from_str::<Value>(&text) {
                        Ok(val) => {
                            if let Some(result) = val
                                .get("params")
                                .and_then(|p| p.get("result"))
                            {
                                if tx.send(result.clone()).await.is_err() {
                                    break; // Receiver dropped.
                                }
                            }
                        }
                        Err(e) => warn!("Failed to parse WS message: {}", e),
                    }
                }
                Ok(Message::Close(_)) => {
                    info!("WebSocket closed by server");
                    break;
                }
                Err(e) => {
                    error!("WebSocket error: {}", e);
                    break;
                }
                _ => {}
            }
        }
    });

    Ok(rx)
}

/// Convert an HTTP endpoint to its WebSocket equivalent.
pub fn http_to_ws(endpoint: &str) -> String {
    endpoint
        .replace("https://", "wss://")
        .replace("http://", "ws://")
}
