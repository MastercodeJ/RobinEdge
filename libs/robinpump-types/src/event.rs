use ethers::types::{Address, U256, H256};
use serde::{Deserialize, Serialize};

/// All events the bot monitors from on-chain.
#[derive(Debug, Clone)]
pub enum LaunchpadEvent {
    TokenCreated(TokenCreatedEvent),
    Trade(TradeEvent),
    Graduation(GraduationEvent),
    AlphaWalletTx(AlphaWalletTxEvent),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenCreatedEvent {
    pub token_address: Address,
    pub creator: Address,
    pub name: String,
    pub symbol: String,
    pub uri: String,
    pub block_number: u64,
    pub tx_hash: H256,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeEvent {
    pub token: Address,
    pub trader: Address,
    pub is_buy: bool,
    pub eth_amount: U256,
    pub token_amount: U256,
    pub new_price: U256,
    pub block_number: u64,
    pub tx_hash: H256,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraduationEvent {
    pub token: Address,
    pub dex_pair: Address,
    pub eth_liquidity: U256,
    pub token_liquidity: U256,
    pub block_number: u64,
    pub tx_hash: H256,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlphaWalletTxEvent {
    pub wallet: Address,
    pub wallet_label: String,
    pub token: Address,
    pub is_buy: bool,
    pub eth_amount: U256,
    pub tx_hash: H256,
    pub block_number: u64,
}
