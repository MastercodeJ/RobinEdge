use anyhow::Result;
use ethers::types::Address;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::ws;

/// A pending transaction targeting the RobinPump factory.
#[derive(Debug, Clone)]
pub struct PendingTx {
    pub tx_hash: String,
    pub from: Address,
    pub to: Address,
    pub value: String,
    pub input: String,
}

/// Monitors the mempool for pending transactions to the RobinPump factory.
/// Useful for detecting incoming buys before they confirm (front-running detection,
/// graduation anticipation).
pub struct MempoolMonitor {
    ws_endpoint: String,
    factory_address: Address,
}

impl MempoolMonitor {
    pub fn new(ws_endpoint: String, factory_address: Address) -> Self {
        Self {
            ws_endpoint,
            factory_address,
        }
    }

    pub fn start(self) -> (broadcast::Sender<PendingTx>, JoinHandle<Result<()>>) {
        let (tx, _) = broadcast::channel::<PendingTx>(256);
        let tx_clone = tx.clone();

        let handle = tokio::spawn(async move {
            info!("Starting MempoolMonitor");

            // Subscribe to full pending transactions.
            // Note: Many RPC providers do not support `alchemy_pendingTransactions`
            // or `newPendingTransactions` with full tx bodies. You may need
            // Alchemy's `alchemy_pendingTransactions` filter, or subscribe to
            // `newPendingTransactions` and then fetch each tx via `eth_getTransactionByHash`.
            let params = serde_json::json!(["newPendingTransactions"]);
            let mut rx = ws::subscribe(&self.ws_endpoint, params).await?;

            while let Some(val) = rx.recv().await {
                // `newPendingTransactions` typically returns just the tx hash (string).
                // We need to fetch the full tx to inspect `to` and `input`.
                // For providers that return full objects, we can check directly.
                if let Some(to_str) = val.get("to").and_then(|t| t.as_str()) {
                    let to: Address = match to_str.parse() {
                        Ok(a) => a,
                        Err(_) => continue,
                    };

                    if to != self.factory_address {
                        continue;
                    }

                    let from: Address = val
                        .get("from")
                        .and_then(|f| f.as_str())
                        .and_then(|s| s.parse().ok())
                        .unwrap_or_default();

                    let pending = PendingTx {
                        tx_hash: val
                            .get("hash")
                            .and_then(|h| h.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        from,
                        to,
                        value: val
                            .get("value")
                            .and_then(|v| v.as_str())
                            .unwrap_or("0x0")
                            .to_string(),
                        input: val
                            .get("input")
                            .and_then(|i| i.as_str())
                            .unwrap_or("0x")
                            .to_string(),
                    };

                    let _ = tx_clone.send(pending);
                }
            }

            warn!("MempoolMonitor stream ended");
            Ok(())
        });

        (tx, handle)
    }
}

/// Decode the first 4 bytes of calldata to a function selector.
pub fn decode_selector(input: &str) -> Option<[u8; 4]> {
    let bytes = hex::decode(input.trim_start_matches("0x")).ok()?;
    if bytes.len() < 4 {
        return None;
    }
    let mut sel = [0u8; 4];
    sel.copy_from_slice(&bytes[..4]);
    Some(sel)
}

/// Known RobinPump function selectors (compute via keccak256).
pub mod selectors {
    use sha3::{Digest, Keccak256};

    pub fn buy_tokens() -> [u8; 4] {
        let hash = Keccak256::digest(b"buyTokens(address)");
        [hash[0], hash[1], hash[2], hash[3]]
    }

    pub fn sell_tokens() -> [u8; 4] {
        let hash = Keccak256::digest(b"sellTokens(address,uint256)");
        [hash[0], hash[1], hash[2], hash[3]]
    }

    pub fn create_token() -> [u8; 4] {
        let hash = Keccak256::digest(b"createToken(string,string,string)");
        [hash[0], hash[1], hash[2], hash[3]]
    }
}
