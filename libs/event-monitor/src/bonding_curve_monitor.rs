use anyhow::Result;
use ethers::types::{Address, H256, U256};
use serde_json::Value;
use sha3::{Digest, Keccak256};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tracing::{info, warn};

use robinpump_types::{GraduationEvent, TradeEvent};

use crate::ws;

/// Events emitted by the bonding curve monitor.
#[derive(Debug, Clone)]
pub enum BondingCurveEvent {
    Trade(TradeEvent),
    Graduation(GraduationEvent),
}

/// Monitors buy/sell trades and graduation events on the RobinPump factory.
pub struct BondingCurveMonitor {
    ws_endpoint: String,
    factory_address: Address,
    trade_topic: H256,
    graduation_topic: H256,
}

impl BondingCurveMonitor {
    pub fn new(ws_endpoint: String, factory_address: Address) -> Self {
        let trade_sig = "TokenTraded(address,address,bool,uint256,uint256,uint256,uint256)";
        let grad_sig = "TokenGraduated(address,address,uint256,uint256,uint256)";

        Self {
            ws_endpoint,
            factory_address,
            trade_topic: H256::from_slice(&Keccak256::digest(trade_sig.as_bytes())),
            graduation_topic: H256::from_slice(&Keccak256::digest(grad_sig.as_bytes())),
        }
    }

    pub fn start(self) -> (broadcast::Sender<BondingCurveEvent>, JoinHandle<Result<()>>) {
        let (tx, _) = broadcast::channel::<BondingCurveEvent>(512);
        let tx_clone = tx.clone();

        let handle = tokio::spawn(async move {
            info!(
                factory = %self.factory_address,
                "Starting BondingCurveMonitor"
            );

            let params = serde_json::json!([
                "logs",
                {
                    "address": format!("{:?}", self.factory_address),
                    "topics": [[
                        format!("{:?}", self.trade_topic),
                        format!("{:?}", self.graduation_topic),
                    ]]
                }
            ]);

            let mut rx = ws::subscribe(&self.ws_endpoint, params).await?;

            while let Some(log) = rx.recv().await {
                let topics = match log.get("topics").and_then(|t| t.as_array()) {
                    Some(t) => t,
                    None => continue,
                };

                let topic0 = topics
                    .first()
                    .and_then(|t| t.as_str())
                    .unwrap_or("");

                if topic0 == format!("{:?}", self.trade_topic) {
                    match Self::parse_trade(&log) {
                        Ok(trade) => {
                            let _ = tx_clone.send(BondingCurveEvent::Trade(trade));
                        }
                        Err(e) => warn!("Failed to parse trade: {}", e),
                    }
                } else if topic0 == format!("{:?}", self.graduation_topic) {
                    match Self::parse_graduation(&log) {
                        Ok(grad) => {
                            info!(token = %grad.token, pair = %grad.dex_pair, "Token graduated!");
                            let _ = tx_clone.send(BondingCurveEvent::Graduation(grad));
                        }
                        Err(e) => warn!("Failed to parse graduation: {}", e),
                    }
                }
            }

            warn!("BondingCurveMonitor stream ended");
            Ok(())
        });

        (tx, handle)
    }

    fn parse_trade(log: &Value) -> Result<TradeEvent> {
        let topics = log
            .get("topics")
            .and_then(|t| t.as_array())
            .ok_or_else(|| anyhow::anyhow!("Missing topics"))?;

        let token = parse_address_topic(topics.get(1))?;
        let trader = parse_address_topic(topics.get(2))?;

        let data = log
            .get("data")
            .and_then(|d| d.as_str())
            .unwrap_or("0x");

        let bytes = hex::decode(data.trim_start_matches("0x")).unwrap_or_default();

        // data layout: bool(32) | ethAmount(32) | tokenAmount(32) | newPrice(32) | timestamp(32)
        let is_buy = if bytes.len() >= 32 {
            bytes[31] != 0
        } else {
            false
        };

        let eth_amount = read_u256(&bytes, 1);
        let token_amount = read_u256(&bytes, 2);
        let new_price = read_u256(&bytes, 3);

        let block_hex = log
            .get("blockNumber")
            .and_then(|b| b.as_str())
            .unwrap_or("0x0");
        let block_number =
            u64::from_str_radix(block_hex.trim_start_matches("0x"), 16).unwrap_or(0);

        let tx_hash: H256 = log
            .get("transactionHash")
            .and_then(|h| h.as_str())
            .unwrap_or_default()
            .parse()
            .unwrap_or_default();

        Ok(TradeEvent {
            token,
            trader,
            is_buy,
            eth_amount,
            token_amount,
            new_price,
            block_number,
            tx_hash,
        })
    }

    fn parse_graduation(log: &Value) -> Result<GraduationEvent> {
        let topics = log
            .get("topics")
            .and_then(|t| t.as_array())
            .ok_or_else(|| anyhow::anyhow!("Missing topics"))?;

        let token = parse_address_topic(topics.get(1))?;
        let dex_pair = parse_address_topic(topics.get(2))?;

        let data = log
            .get("data")
            .and_then(|d| d.as_str())
            .unwrap_or("0x");
        let bytes = hex::decode(data.trim_start_matches("0x")).unwrap_or_default();

        let eth_liquidity = read_u256(&bytes, 0);
        let token_liquidity = read_u256(&bytes, 1);

        let block_number = log
            .get("blockNumber")
            .and_then(|b| b.as_str())
            .map(|h| u64::from_str_radix(h.trim_start_matches("0x"), 16).unwrap_or(0))
            .unwrap_or(0);

        let tx_hash: H256 = log
            .get("transactionHash")
            .and_then(|h| h.as_str())
            .unwrap_or_default()
            .parse()
            .unwrap_or_default();

        Ok(GraduationEvent {
            token,
            dex_pair,
            eth_liquidity,
            token_liquidity,
            block_number,
            tx_hash,
        })
    }
}

fn parse_address_topic(topic: Option<&Value>) -> Result<Address> {
    let s = topic
        .and_then(|t| t.as_str())
        .ok_or_else(|| anyhow::anyhow!("Missing topic"))?;
    let addr_hex = if s.len() >= 42 {
        &s[s.len() - 40..]
    } else {
        s.trim_start_matches("0x")
    };
    format!("0x{}", addr_hex)
        .parse::<Address>()
        .map_err(|e| anyhow::anyhow!("Invalid address: {}", e))
}

fn read_u256(data: &[u8], slot: usize) -> U256 {
    let start = slot * 32;
    if start + 32 > data.len() {
        return U256::zero();
    }
    U256::from_big_endian(&data[start..start + 32])
}
