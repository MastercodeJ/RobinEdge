use anyhow::Result;
use mongodb::bson::doc;
use chrono::Utc;

use crate::collections::*;
use crate::MongoDb;

impl MongoDb {
    // ── Tokens ───────────────────────────────────────

    pub async fn upsert_token(&self, token: &TokenDoc) -> Result<()> {
        self.tokens()
            .replace_one(
                doc! { "_id": &token.address },
                token,
                mongodb::options::ReplaceOptions::builder()
                    .upsert(true)
                    .build(),
            )
            .await?;
        Ok(())
    }

    pub async fn get_token(&self, address: &str) -> Result<Option<TokenDoc>> {
        Ok(self.tokens().find_one(doc! { "_id": address }, None).await?)
    }

    pub async fn mark_token_graduated(&self, address: &str, block: u64, pair: &str) -> Result<()> {
        self.tokens()
            .update_one(
                doc! { "_id": address },
                doc! { "$set": {
                    "graduated": true,
                    "graduation_block": block as i64,
                    "dex_pair": pair,
                    "final_status": "graduated",
                }},
                None,
            )
            .await?;
        Ok(())
    }

    // ── Positions ────────────────────────────────────

    pub async fn insert_position(&self, pos: &PositionDoc) -> Result<()> {
        self.positions().insert_one(pos, None).await?;
        Ok(())
    }

    pub async fn update_position_closed(
        &self,
        id: &str,
        status: &str,
        exit_price: f64,
        pnl_realized: f64,
        net_pnl: f64,
        tx_hash_sell: &str,
    ) -> Result<()> {
        self.positions()
            .update_one(
                doc! { "_id": id },
                doc! { "$set": {
                    "status": status,
                    "exit_price_eth": exit_price,
                    "pnl_realized": pnl_realized,
                    "net_pnl": net_pnl,
                    "tx_hash_sell": tx_hash_sell,
                    "closed_at": Utc::now().to_rfc3339(),
                }},
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn count_open_positions(&self) -> Result<u64> {
        Ok(self
            .positions()
            .count_documents(doc! { "status": "active" }, None)
            .await?)
    }

    // ── Trades ───────────────────────────────────────

    pub async fn insert_trade(&self, trade: &TradeDoc) -> Result<()> {
        self.trades().insert_one(trade, None).await?;
        Ok(())
    }

    // ── Wallet Reputation ────────────────────────────

    pub async fn upsert_wallet_reputation(&self, wallet: &WalletReputationDoc) -> Result<()> {
        self.wallet_reputation()
            .replace_one(
                doc! { "_id": &wallet.address },
                wallet,
                mongodb::options::ReplaceOptions::builder()
                    .upsert(true)
                    .build(),
            )
            .await?;
        Ok(())
    }

    pub async fn get_wallet_reputation(&self, address: &str) -> Result<Option<WalletReputationDoc>> {
        Ok(self
            .wallet_reputation()
            .find_one(doc! { "_id": address }, None)
            .await?)
    }

    /// Get tokens created by a specific wallet.
    pub async fn count_tokens_by_creator(&self, creator: &str) -> Result<u64> {
        Ok(self
            .tokens()
            .count_documents(doc! { "creator": creator }, None)
            .await?)
    }

    /// Count rugged tokens by a creator.
    pub async fn count_rugged_by_creator(&self, creator: &str) -> Result<u64> {
        Ok(self
            .tokens()
            .count_documents(
                doc! { "creator": creator, "final_status": "rugged" },
                None,
            )
            .await?)
    }

    // ── Circuit Breaker ──────────────────────────────

    pub async fn log_circuit_breaker(&self, entry: &CircuitBreakerLogDoc) -> Result<()> {
        self.circuit_breaker_log().insert_one(entry, None).await?;
        Ok(())
    }
}
