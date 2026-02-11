use mongodb::Collection;
use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

use crate::MongoDb;

/// Stored representation of a launched token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenDoc {
    #[serde(rename = "_id")]
    pub address: String,
    pub name: String,
    pub symbol: String,
    pub creator: String,
    pub created_at: DateTime<Utc>,
    pub block_number: u64,
    pub graduated: bool,
    pub graduation_block: Option<u64>,
    pub dex_pair: Option<String>,
    pub risk_score: Option<u8>,
    pub risk_flags: Vec<String>,
    pub final_status: String,
}

/// Stored representation of a bot position.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDoc {
    #[serde(rename = "_id")]
    pub id: String,
    pub token: String,
    pub strategy_id: String,
    pub entry_price_eth: f64,
    pub entry_amount_eth: String,
    pub token_amount: String,
    pub exit_price_eth: Option<f64>,
    pub status: String,
    pub take_profit_percent: f64,
    pub stop_loss_percent: f64,
    pub pnl_realized: f64,
    pub pnl_unrealized: f64,
    pub gas_spent: f64,
    pub net_pnl: f64,
    pub tx_hash_buy: String,
    pub tx_hash_sell: Option<String>,
    pub created_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}

/// Stored representation of a trade.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeDoc {
    #[serde(rename = "_id")]
    pub id: String,
    pub position_id: String,
    pub token: String,
    pub action: String,
    pub amount_eth: String,
    pub token_amount: String,
    pub price_eth: f64,
    pub gas_used: u64,
    pub gas_price_gwei: f64,
    pub tx_hash: String,
    pub block_number: u64,
    pub timestamp: DateTime<Utc>,
    pub strategy_id: String,
}

/// Stored representation of a wallet reputation entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletReputationDoc {
    #[serde(rename = "_id")]
    pub address: String,
    pub label: String,
    pub wallet_type: String,
    pub total_trades: u32,
    pub winning_trades: u32,
    pub losing_trades: u32,
    pub win_rate: f64,
    pub total_pnl_eth: f64,
    pub avg_hold_time_secs: u64,
    pub tokens_created: u32,
    pub tokens_rugged: u32,
    pub score: u8,
    pub last_updated: DateTime<Utc>,
}

/// Circuit breaker log entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircuitBreakerLogDoc {
    pub timestamp: DateTime<Utc>,
    pub action: String,
    pub reason: String,
    pub open_positions: usize,
    pub total_exposure_eth: f64,
    pub hourly_loss_eth: f64,
}

impl MongoDb {
    pub fn tokens(&self) -> Collection<TokenDoc> {
        self.database().collection("tokens")
    }

    pub fn positions(&self) -> Collection<PositionDoc> {
        self.database().collection("positions")
    }

    pub fn trades(&self) -> Collection<TradeDoc> {
        self.database().collection("trades")
    }

    pub fn wallet_reputation(&self) -> Collection<WalletReputationDoc> {
        self.database().collection("wallet_reputation")
    }

    pub fn circuit_breaker_log(&self) -> Collection<CircuitBreakerLogDoc> {
        self.database().collection("circuit_breaker_log")
    }
}
