use anyhow::Result;
use ethers::types::{Address, U256};
use tracing::debug;

use db::MongoDb;
use robinpump_types::RiskFlag;

/// Analyzes the creator wallet's on-chain history and reputation.
pub struct CreatorAnalyzer {
    rpc_endpoint: String,
    client: reqwest::Client,
    db: MongoDb,
}

#[derive(Debug, Clone)]
pub struct CreatorAnalysis {
    pub tokens_created: u32,
    pub tokens_graduated: u32,
    pub tokens_rugged: u32,
    pub wallet_age_days: u32,
    pub eth_balance: U256,
    pub flags: Vec<RiskFlag>,
    pub score: u8,
}

impl CreatorAnalyzer {
    pub fn new(rpc_endpoint: String, db: MongoDb) -> Self {
        Self {
            rpc_endpoint,
            client: reqwest::Client::new(),
            db,
        }
    }

    pub async fn analyze(&self, creator: &Address) -> Result<CreatorAnalysis> {
        let addr_str = format!("{:?}", creator);
        let mut flags = Vec::new();
        let mut score: u8 = 100;

        // Query DB for past tokens by this creator.
        let tokens_created = self.db.count_tokens_by_creator(&addr_str).await? as u32;
        let tokens_rugged = self.db.count_rugged_by_creator(&addr_str).await? as u32;
        let tokens_graduated = tokens_created.saturating_sub(tokens_rugged);

        // If creator has rugged before, major penalty.
        if tokens_rugged > 0 {
            flags.push(RiskFlag::CreatorRugHistory);
            let rug_rate = tokens_rugged as f64 / tokens_created.max(1) as f64;
            let penalty = (rug_rate * 60.0) as u8;
            score = score.saturating_sub(penalty);
        }

        // Check wallet ETH balance.
        let eth_balance = self.get_balance(creator).await.unwrap_or(U256::zero());
        let balance_eth = eth_balance.as_u128() as f64 / 1e18;

        if balance_eth < 0.01 {
            flags.push(RiskFlag::LowBalance);
            score = score.saturating_sub(15);
        }

        // Check wallet age (approximation via transaction count).
        let tx_count = self.get_tx_count(creator).await.unwrap_or(0);
        let wallet_age_days = if tx_count == 0 {
            0
        } else {
            // Rough heuristic: assume ~2 txs/day average
            (tx_count / 2).min(365) as u32
        };

        if tx_count < 5 {
            flags.push(RiskFlag::NewWallet);
            score = score.saturating_sub(20);
        }

        let analysis = CreatorAnalysis {
            tokens_created,
            tokens_graduated,
            tokens_rugged,
            wallet_age_days,
            eth_balance,
            flags,
            score,
        };

        debug!(
            creator = %creator,
            score = analysis.score,
            tokens_created,
            tokens_rugged,
            "Creator analysis complete"
        );

        Ok(analysis)
    }

    async fn get_balance(&self, address: &Address) -> Result<U256> {
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_getBalance",
            "params": [format!("{:?}", address), "latest"]
        });

        let resp: serde_json::Value = self
            .client
            .post(&self.rpc_endpoint)
            .json(&body)
            .send()
            .await?
            .json()
            .await?;

        let hex = resp
            .get("result")
            .and_then(|r| r.as_str())
            .unwrap_or("0x0");

        Ok(U256::from_str_radix(hex.trim_start_matches("0x"), 16)?)
    }

    async fn get_tx_count(&self, address: &Address) -> Result<u64> {
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_getTransactionCount",
            "params": [format!("{:?}", address), "latest"]
        });

        let resp: serde_json::Value = self
            .client
            .post(&self.rpc_endpoint)
            .json(&body)
            .send()
            .await?
            .json()
            .await?;

        let hex = resp
            .get("result")
            .and_then(|r| r.as_str())
            .unwrap_or("0x0");

        Ok(u64::from_str_radix(hex.trim_start_matches("0x"), 16)?)
    }
}
