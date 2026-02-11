use anyhow::Result;
use ethers::types::Address;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tracing::{info, warn};

use robinpump_types::AlphaWalletTxEvent;

use crate::mempool_monitor::{decode_selector, selectors};
use crate::ws;

/// Monitors pending transactions from a set of tracked "alpha" wallets.
pub struct CopyTradeMonitor {
    ws_endpoint: String,
    factory_address: Address,
    wallets: Vec<(Address, String)>, // (address, label)
}

impl CopyTradeMonitor {
    pub fn new(
        ws_endpoint: String,
        factory_address: Address,
        wallets: Vec<(Address, String)>,
    ) -> Self {
        Self {
            ws_endpoint,
            factory_address,
            wallets,
        }
    }

    pub fn start(self) -> (broadcast::Sender<AlphaWalletTxEvent>, JoinHandle<Result<()>>) {
        let (tx, _) = broadcast::channel::<AlphaWalletTxEvent>(128);
        let tx_clone = tx.clone();

        let wallet_set: std::collections::HashMap<Address, String> = self
            .wallets
            .iter()
            .cloned()
            .collect();

        let handle = tokio::spawn(async move {
            info!(
                wallet_count = wallet_set.len(),
                "Starting CopyTradeMonitor"
            );

            let params = serde_json::json!(["newPendingTransactions"]);
            let mut rx = ws::subscribe(&self.ws_endpoint, params).await?;

            while let Some(val) = rx.recv().await {
                // Check if the tx is from one of our tracked wallets.
                let from_str = match val.get("from").and_then(|f| f.as_str()) {
                    Some(s) => s,
                    None => continue,
                };

                let from: Address = match from_str.parse() {
                    Ok(a) => a,
                    Err(_) => continue,
                };

                let label = match wallet_set.get(&from) {
                    Some(l) => l.clone(),
                    None => continue,
                };

                // Check that it targets the factory.
                let to_str = match val.get("to").and_then(|t| t.as_str()) {
                    Some(s) => s,
                    None => continue,
                };

                let to: Address = match to_str.parse() {
                    Ok(a) => a,
                    Err(_) => continue,
                };

                if to != self.factory_address {
                    continue;
                }

                let input = val
                    .get("input")
                    .and_then(|i| i.as_str())
                    .unwrap_or("0x");

                let selector = match decode_selector(input) {
                    Some(s) => s,
                    None => continue,
                };

                let is_buy = selector == selectors::buy_tokens();
                let is_sell = selector == selectors::sell_tokens();

                if !is_buy && !is_sell {
                    continue;
                }

                // Decode the token address from calldata (first param after selector).
                let token = decode_address_param(input).unwrap_or_default();

                let value_str = val
                    .get("value")
                    .and_then(|v| v.as_str())
                    .unwrap_or("0x0");
                let eth_amount = ethers::types::U256::from_str_radix(
                    value_str.trim_start_matches("0x"),
                    16,
                )
                .unwrap_or_default();

                let tx_hash_str = val
                    .get("hash")
                    .and_then(|h| h.as_str())
                    .unwrap_or_default();
                let tx_hash = tx_hash_str.parse().unwrap_or_default();

                let event = AlphaWalletTxEvent {
                    wallet: from,
                    wallet_label: label,
                    token,
                    is_buy,
                    eth_amount,
                    tx_hash,
                    block_number: 0, // Pending — no block yet.
                };

                info!(
                    wallet = %from,
                    action = if is_buy { "BUY" } else { "SELL" },
                    token = %token,
                    "Alpha wallet activity detected"
                );

                let _ = tx_clone.send(event);
            }

            warn!("CopyTradeMonitor stream ended");
            Ok(())
        });

        (tx, handle)
    }
}

/// Decode an address from the first ABI-encoded parameter (bytes 4..36 of calldata).
fn decode_address_param(input: &str) -> Option<Address> {
    let bytes = hex::decode(input.trim_start_matches("0x")).ok()?;
    if bytes.len() < 36 {
        return None;
    }
    // Address is last 20 bytes of the 32-byte word starting at offset 4.
    let addr_bytes = &bytes[16..36]; // 4 (selector) + 12 (padding) .. 36
    Some(Address::from_slice(addr_bytes))
}
