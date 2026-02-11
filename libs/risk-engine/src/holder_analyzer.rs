use anyhow::Result;
use ethers::types::Address;
use tracing::debug;

use robinpump_types::RiskFlag;

/// Analyzes the holder distribution of a token.
/// High concentration = higher rug risk.
pub struct HolderAnalyzer {
    rpc_endpoint: String,
    client: reqwest::Client,
}

#[derive(Debug, Clone)]
pub struct HolderAnalysis {
    pub top_holder_percent: f64,
    pub unique_holders_estimate: u32,
    pub flags: Vec<RiskFlag>,
    pub score: u8,
}

impl HolderAnalyzer {
    pub fn new(rpc_endpoint: String) -> Self {
        Self {
            rpc_endpoint,
            client: reqwest::Client::new(),
        }
    }

    pub async fn analyze(&self, token: &Address, creator: &Address) -> Result<HolderAnalysis> {
        let mut flags = Vec::new();
        let mut score: u8 = 100;

        // Check the creator's token balance vs total supply.
        let creator_balance = self.get_token_balance(token, creator).await?;
        let total_supply = self.get_total_supply(token).await?;

        let top_holder_percent = if total_supply > 0 {
            (creator_balance as f64 / total_supply as f64) * 100.0
        } else {
            0.0
        };

        if top_holder_percent > 50.0 {
            flags.push(RiskFlag::HighConcentration);
            score = score.saturating_sub(40);
        } else if top_holder_percent > 30.0 {
            flags.push(RiskFlag::HighConcentration);
            score = score.saturating_sub(20);
        } else if top_holder_percent > 15.0 {
            score = score.saturating_sub(10);
        }

        // We can't easily count unique holders without indexing Transfer events.
        // Use a placeholder estimate based on total supply and creator balance.
        let unique_holders_estimate = if top_holder_percent > 80.0 {
            1
        } else if top_holder_percent > 50.0 {
            5
        } else {
            20
        };

        let analysis = HolderAnalysis {
            top_holder_percent,
            unique_holders_estimate,
            flags,
            score,
        };

        debug!(
            token = %token,
            top_holder_percent = format!("{:.1}%", top_holder_percent),
            score = analysis.score,
            "Holder analysis complete"
        );

        Ok(analysis)
    }

    async fn get_token_balance(&self, token: &Address, holder: &Address) -> Result<u128> {
        // balanceOf(address) selector = 0x70a08231
        let mut calldata = Vec::with_capacity(36);
        calldata.extend_from_slice(&[0x70, 0xa0, 0x82, 0x31]);
        calldata.extend_from_slice(&[0u8; 12]);
        calldata.extend_from_slice(holder.as_bytes());

        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_call",
            "params": [{
                "to": format!("{:?}", token),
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

        let hex_str = resp
            .get("result")
            .and_then(|r| r.as_str())
            .unwrap_or("0x0");

        Ok(u128::from_str_radix(
            hex_str.trim_start_matches("0x").trim_start_matches('0'),
            16,
        )
        .unwrap_or(0))
    }

    async fn get_total_supply(&self, token: &Address) -> Result<u128> {
        // totalSupply() selector = 0x18160ddd
        let calldata = [0x18, 0x16, 0x0d, 0xdd];

        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_call",
            "params": [{
                "to": format!("{:?}", token),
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

        let hex_str = resp
            .get("result")
            .and_then(|r| r.as_str())
            .unwrap_or("0x0");

        Ok(u128::from_str_radix(
            hex_str.trim_start_matches("0x").trim_start_matches('0'),
            16,
        )
        .unwrap_or(0))
    }
}
