use ethers::types::Address;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletReputation {
    pub address: Address,
    pub label: String,
    pub wallet_type: WalletType,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WalletType {
    Alpha,
    Creator,
    Blacklisted,
    Unknown,
}

impl WalletReputation {
    pub fn new(address: Address, label: String) -> Self {
        Self {
            address,
            label,
            wallet_type: WalletType::Unknown,
            total_trades: 0,
            winning_trades: 0,
            losing_trades: 0,
            win_rate: 0.0,
            total_pnl_eth: 0.0,
            avg_hold_time_secs: 0,
            tokens_created: 0,
            tokens_rugged: 0,
            score: 50,
            last_updated: Utc::now(),
        }
    }

    pub fn update_win_rate(&mut self) {
        if self.total_trades > 0 {
            self.win_rate = self.winning_trades as f64 / self.total_trades as f64;
        }
    }

    pub fn rug_rate(&self) -> f64 {
        if self.tokens_created == 0 {
            return 0.0;
        }
        self.tokens_rugged as f64 / self.tokens_created as f64
    }
}
