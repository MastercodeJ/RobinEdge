use ethers::types::{Address, U256};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchpadToken {
    pub address: Address,
    pub name: String,
    pub symbol: String,
    pub creator: Address,
    pub uri: String,
    pub created_at_block: u64,
    pub graduated: bool,
    pub graduation_block: Option<u64>,
    pub dex_pair: Option<Address>,
    pub risk_score: Option<u8>,
    pub risk_flags: Vec<String>,
    pub final_status: TokenStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TokenStatus {
    Active,
    Graduated,
    Rugged,
    Dead,
}

impl Default for TokenStatus {
    fn default() -> Self {
        Self::Active
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenMetadata {
    pub name: String,
    pub symbol: String,
    pub description: Option<String>,
    pub image: Option<String>,
    pub website: Option<String>,
    pub twitter: Option<String>,
    pub telegram: Option<String>,
}
