use ethers::types::{Address, U256};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotPosition {
    pub id: String,
    pub token: Address,
    pub strategy_id: String,
    pub entry_price_eth: f64,
    pub entry_amount_eth: U256,
    pub token_amount: U256,
    pub current_price_eth: f64,
    pub status: PositionStatus,
    pub take_profit_percent: f64,
    pub stop_loss_percent: f64,
    pub pnl: PnL,
    pub tx_hash_buy: String,
    pub tx_hash_sell: Option<String>,
    pub created_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PositionStatus {
    Active,
    TakeProfit,
    StopLoss,
    Closed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PnL {
    pub realized_pnl_eth: f64,
    pub unrealized_pnl_eth: f64,
    pub gas_spent_eth: f64,
    pub net_pnl_eth: f64,
}

impl PnL {
    pub fn new() -> Self {
        Self {
            realized_pnl_eth: 0.0,
            unrealized_pnl_eth: 0.0,
            gas_spent_eth: 0.0,
            net_pnl_eth: 0.0,
        }
    }

    pub fn update_unrealized(&mut self, entry_amount_eth: f64, current_value_eth: f64) {
        self.unrealized_pnl_eth = current_value_eth - entry_amount_eth;
        self.net_pnl_eth = self.realized_pnl_eth + self.unrealized_pnl_eth - self.gas_spent_eth;
    }

    pub fn realize(&mut self, sell_amount_eth: f64, entry_amount_eth: f64) {
        self.realized_pnl_eth = sell_amount_eth - entry_amount_eth;
        self.unrealized_pnl_eth = 0.0;
        self.net_pnl_eth = self.realized_pnl_eth - self.gas_spent_eth;
    }

    pub fn add_gas(&mut self, gas_eth: f64) {
        self.gas_spent_eth += gas_eth;
        self.net_pnl_eth = self.realized_pnl_eth + self.unrealized_pnl_eth - self.gas_spent_eth;
    }
}

impl BotPosition {
    pub fn pnl_percent(&self) -> f64 {
        if self.entry_price_eth == 0.0 {
            return 0.0;
        }
        ((self.current_price_eth - self.entry_price_eth) / self.entry_price_eth) * 100.0
    }

    pub fn should_take_profit(&self) -> bool {
        self.pnl_percent() >= self.take_profit_percent
    }

    pub fn should_stop_loss(&self) -> bool {
        self.pnl_percent() <= -self.stop_loss_percent
    }

    pub fn age_secs(&self) -> i64 {
        Utc::now().signed_duration_since(self.created_at).num_seconds()
    }
}
