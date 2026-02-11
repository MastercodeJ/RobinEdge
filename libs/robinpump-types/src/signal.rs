use ethers::types::{Address, U256};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingSignal {
    pub strategy_id: String,
    pub signal_type: SignalType,
    pub token: Address,
    pub action: Action,
    pub amount_eth: U256,
    pub max_price: Option<U256>,
    pub min_eth_out: Option<U256>,
    pub urgency: Urgency,
    pub confidence: f64,
    pub deadline_blocks: u64,
    pub sell_reason: Option<SellReason>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SignalType {
    Snipe,
    GraduationArbitrage,
    CopyTrade,
    TakeProfitStopLoss,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SellReason {
    TakeProfit,
    StopLoss,
    TrailingStop,
    StalePosition,
    Manual,
}
