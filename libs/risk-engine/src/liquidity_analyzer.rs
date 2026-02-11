use anyhow::Result;
use ethers::types::{Address, U256};
use sha3::Digest;
use tracing::debug;

use robinpump_types::RiskFlag;

/// Analyzes the liquidity health of a token on the bonding curve.
pub struct LiquidityAnalyzer {
    rpc_endpoint: String,
    client: reqwest::Client,
}

#[derive(Debug, Clone)]
pub struct LiquidityAnalysis {
    pub reserve_eth: U256,
    pub total_supply: U256,
    pub reserve_ratio: f64,
    pub flags: Vec<RiskFlag>,
    pub score: u8,
}

impl LiquidityAnalyzer {
    pub fn new(rpc_endpoint: String) -> Self {
        Self {
            rpc_endpoint,
            client: reqwest::Client::new(),
        }
    }

    pub async fn analyze(
        &self,
        token: &Address,
        factory: &Address,
    ) -> Result<LiquidityAnalysis> {
        let curve_info = self.get_bonding_curve_info(token, factory).await?;

        let flags = Vec::new();
        let mut score: u8 = 100;

        let reserve_eth = curve_info.0;
        let total_supply = curve_info.1;

        // Calculate reserve ratio.
        let reserve_f64 = reserve_eth.as_u128() as f64 / 1e18;
        let supply_f64 = total_supply.as_u128() as f64 / 1e18;

        let reserve_ratio = if supply_f64 > 0.0 {
            reserve_f64 / supply_f64
        } else {
            0.0
        };

        // Very low reserves indicate thin liquidity — easy to manipulate.
        if reserve_f64 < 0.01 {
            score = score.saturating_sub(20);
        } else if reserve_f64 < 0.1 {
            score = score.saturating_sub(10);
        }

        let analysis = LiquidityAnalysis {
            reserve_eth,
            total_supply,
            reserve_ratio,
            flags,
            score,
        };

        debug!(
            token = %token,
            reserve_eth = reserve_f64,
            score = analysis.score,
            "Liquidity analysis complete"
        );

        Ok(analysis)
    }

    /// Call `getBondingCurveInfo(address)` on the factory.
    async fn get_bonding_curve_info(
        &self,
        token: &Address,
        factory: &Address,
    ) -> Result<(U256, U256, U256, U256, bool)> {
        // Function selector for getBondingCurveInfo(address)
        let selector = &sha3::Keccak256::digest(b"getBondingCurveInfo(address)")[..4];
        let mut calldata = Vec::with_capacity(36);
        calldata.extend_from_slice(selector);
        // Pad address to 32 bytes.
        calldata.extend_from_slice(&[0u8; 12]);
        calldata.extend_from_slice(token.as_bytes());

        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_call",
            "params": [{
                "to": format!("{:?}", factory),
                "data": format!("0x{}", hex::encode(&calldata)),
            }, "latest"]
        });

        let resp: serde_json::Value = self
            .client
            .post(&self.rpc_endpoint)
            .json(&body)
            .send()
            .await?
            .json()
            .await?;

        let result_hex = resp
            .get("result")
            .and_then(|r| r.as_str())
            .unwrap_or("0x");
        let bytes = hex::decode(result_hex.trim_start_matches("0x")).unwrap_or_default();

        if bytes.len() < 160 {
            anyhow::bail!("Unexpected return data length: {}", bytes.len());
        }

        let current_price = U256::from_big_endian(&bytes[0..32]);
        let total_supply = U256::from_big_endian(&bytes[32..64]);
        let reserve_eth = U256::from_big_endian(&bytes[64..96]);
        let market_cap = U256::from_big_endian(&bytes[96..128]);
        let graduated = bytes[159] != 0; // Last byte of the bool slot.

        Ok((current_price, total_supply, reserve_eth, market_cap, graduated))
    }
}
