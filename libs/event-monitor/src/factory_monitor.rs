use anyhow::Result;
use ethers::types::{Address, H256};
use serde_json::Value;
use sha3::{Digest, Keccak256};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tracing::{info, warn};

use robinpump_types::TokenCreatedEvent;

use crate::ws;

/// Monitors the RobinPump factory contract for `TokenCreated` events.
pub struct FactoryMonitor {
    ws_endpoint: String,
    factory_address: Address,
    topic0: H256,
}

impl FactoryMonitor {
    pub fn new(
        ws_endpoint: String,
        factory_address: Address,
    ) -> (Self, broadcast::Receiver<TokenCreatedEvent>) {
        // TokenCreated(address,address,string,string,string,uint256)
        let sig = "TokenCreated(address,address,string,string,string,uint256)";
        let topic0 = H256::from_slice(&Keccak256::digest(sig.as_bytes()));

        let monitor = Self {
            ws_endpoint,
            factory_address,
            topic0,
        };

        // We return a receiver; the sender lives inside the spawned task.
        // Use a dummy channel here — `start()` creates the real one.
        let (_, rx) = broadcast::channel(256);
        (monitor, rx)
    }

    /// Start monitoring in a background task. Returns the broadcast sender
    /// (for creating more receivers) and a join handle.
    pub fn start(self) -> (broadcast::Sender<TokenCreatedEvent>, JoinHandle<Result<()>>) {
        let (tx, _) = broadcast::channel::<TokenCreatedEvent>(256);
        let tx_clone = tx.clone();

        let handle = tokio::spawn(async move {
            info!(
                factory = %self.factory_address,
                "Starting FactoryMonitor"
            );

            let params = serde_json::json!([
                "logs",
                {
                    "address": format!("{:?}", self.factory_address),
                    "topics": [format!("{:?}", self.topic0)]
                }
            ]);

            let mut rx = ws::subscribe(&self.ws_endpoint, params).await?;

            while let Some(log) = rx.recv().await {
                match Self::parse_token_created(&log) {
                    Ok(event) => {
                        info!(
                            token = %event.token_address,
                            name = %event.name,
                            symbol = %event.symbol,
                            creator = %event.creator,
                            "New token created"
                        );
                        let _ = tx_clone.send(event);
                    }
                    Err(e) => {
                        warn!("Failed to parse TokenCreated log: {}", e);
                    }
                }
            }

            warn!("FactoryMonitor stream ended");
            Ok(())
        });

        (tx, handle)
    }

    /// Parse a raw log JSON into a `TokenCreatedEvent`.
    fn parse_token_created(log: &Value) -> Result<TokenCreatedEvent> {
        let topics = log
            .get("topics")
            .and_then(|t| t.as_array())
            .ok_or_else(|| anyhow::anyhow!("Missing topics"))?;

        // topic[1] = indexed token address, topic[2] = indexed creator
        let token_address = parse_address_topic(topics.get(1))?;
        let creator = parse_address_topic(topics.get(2))?;

        // Non-indexed params are ABI-encoded in `data`.
        // For now we extract what we can; full ABI decoding would use ethers-rs.
        let data = log
            .get("data")
            .and_then(|d| d.as_str())
            .unwrap_or("0x");

        let block_hex = log
            .get("blockNumber")
            .and_then(|b| b.as_str())
            .unwrap_or("0x0");
        let block_number = u64::from_str_radix(block_hex.trim_start_matches("0x"), 16)
            .unwrap_or(0);

        let tx_hash_str = log
            .get("transactionHash")
            .and_then(|h| h.as_str())
            .unwrap_or("0x0000000000000000000000000000000000000000000000000000000000000000");
        let tx_hash: H256 = tx_hash_str.parse().unwrap_or_default();

        // Decode name, symbol, uri from the data field.
        // These are ABI-encoded dynamic strings — simplified extraction.
        let (name, symbol, uri) = decode_string_params(data);

        Ok(TokenCreatedEvent {
            token_address,
            creator,
            name,
            symbol,
            uri,
            block_number,
            tx_hash,
            timestamp: 0, // Will be filled from block header if needed.
        })
    }
}

fn parse_address_topic(topic: Option<&Value>) -> Result<Address> {
    let s = topic
        .and_then(|t| t.as_str())
        .ok_or_else(|| anyhow::anyhow!("Missing topic"))?;
    // Address is the last 20 bytes of the 32-byte topic.
    let addr_hex = if s.len() >= 42 {
        // 0x + 24 zero chars + 40 addr chars = 66 chars total
        &s[s.len() - 40..]
    } else {
        s.trim_start_matches("0x")
    };
    let full = format!("0x{}", addr_hex);
    full.parse::<Address>()
        .map_err(|e| anyhow::anyhow!("Invalid address: {}", e))
}

/// Best-effort ABI decoding for three consecutive dynamic string parameters.
/// Falls back to empty strings on failure.
fn decode_string_params(data: &str) -> (String, String, String) {
    let bytes = match hex::decode(data.trim_start_matches("0x")) {
        Ok(b) => b,
        Err(_) => return (String::new(), String::new(), String::new()),
    };

    let read_string = |offset_slot: usize| -> String {
        if offset_slot * 32 + 32 > bytes.len() {
            return String::new();
        }
        // Read the offset (big-endian u256, but we only need last 8 bytes).
        let offset_bytes = &bytes[offset_slot * 32..(offset_slot + 1) * 32];
        let offset = u64::from_be_bytes(
            offset_bytes[24..32].try_into().unwrap_or([0u8; 8]),
        ) as usize;

        if offset + 64 > bytes.len() {
            return String::new();
        }

        // Read length at the offset.
        let len_bytes = &bytes[offset..offset + 32];
        let len = u64::from_be_bytes(
            len_bytes[24..32].try_into().unwrap_or([0u8; 8]),
        ) as usize;

        if offset + 32 + len > bytes.len() {
            return String::new();
        }

        String::from_utf8_lossy(&bytes[offset + 32..offset + 32 + len]).to_string()
    };

    // Slots 0, 1, 2 contain offsets to name, symbol, uri.
    (read_string(0), read_string(1), read_string(2))
}
