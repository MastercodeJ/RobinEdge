use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskScore {
    pub composite: u8,
    pub token_contract: u8,
    pub creator_reputation: u8,
    pub liquidity: u8,
    pub holder_distribution: u8,
    pub flags: Vec<RiskFlag>,
    pub should_trade: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RiskFlag {
    HiddenMint,
    Honeypot,
    Blacklist,
    Proxy,
    Unverified,
    CreatorRugHistory,
    NewWallet,
    LowBalance,
    HighConcentration,
    NoMetadata,
    TransferRestrictions,
}

impl RiskFlag {
    pub fn severity(&self) -> u8 {
        match self {
            RiskFlag::HiddenMint => 100,
            RiskFlag::Honeypot => 100,
            RiskFlag::CreatorRugHistory => 90,
            RiskFlag::Blacklist => 80,
            RiskFlag::TransferRestrictions => 80,
            RiskFlag::Proxy => 60,
            RiskFlag::HighConcentration => 50,
            RiskFlag::NewWallet => 40,
            RiskFlag::Unverified => 30,
            RiskFlag::LowBalance => 20,
            RiskFlag::NoMetadata => 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskWeights {
    pub token_contract: f64,
    pub creator_reputation: f64,
    pub liquidity: f64,
    pub holder_distribution: f64,
}

impl Default for RiskWeights {
    fn default() -> Self {
        Self {
            token_contract: 0.30,
            creator_reputation: 0.25,
            liquidity: 0.20,
            holder_distribution: 0.25,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CircuitBreakerResult {
    Allow,
    Deny(String),
}
