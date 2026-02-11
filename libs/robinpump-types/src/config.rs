use ethers::types::{Address, U256};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotConfig {
    pub global: GlobalConfig,
    pub rpc: RpcConfig,
    pub robinpump: RobinPumpConfig,
    pub contracts: ContractsConfig,
    pub db: DbConfig,
    pub strategy: StrategyConfig,
    pub position: PositionConfig,
    pub risk: RiskConfig,
    pub copy_trade: CopyTradeConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalConfig {
    pub log_level: String,
    pub chain_id: u64,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcConfig {
    pub http_endpoint: String,
    pub ws_endpoint: String,
    pub fallback_http: Vec<String>,
    pub private_rpc: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobinPumpConfig {
    pub factory_address: Address,
    pub token_created_topic: String,
    pub token_traded_topic: String,
    pub token_graduated_topic: String,
    pub graduation_threshold_eth: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractsConfig {
    pub router_address: Address,
    pub uniswap_router: Address,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbConfig {
    pub connection_string: String,
    pub database: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyConfig {
    pub sniper: SniperConfig,
    pub graduation: GraduationConfig,
    pub copy_trade_strategy: CopyTradeStrategyConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SniperConfig {
    pub enabled: bool,
    pub default_buy_amount_eth: f64,
    pub max_entry_price_gwei: u64,
    pub deadline_blocks: u64,
    pub min_risk_score: u8,
    pub gas_priority_multiplier: f64,
    pub name_blocklist: Vec<String>,
    pub require_metadata: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraduationConfig {
    pub enabled: bool,
    pub trigger_percent: f64,
    pub buy_amount_eth: f64,
    pub min_profit_bps: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyTradeStrategyConfig {
    pub enabled: bool,
    pub max_buy_amount_eth: f64,
    pub min_wallet_win_rate: f64,
    pub min_wallet_trades: u32,
    pub scale_by_reputation: bool,
    pub copy_delay_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionConfig {
    pub default_take_profit_percent: f64,
    pub default_stop_loss_percent: f64,
    pub trailing_stop_enabled: bool,
    pub trailing_stop_percent: f64,
    pub stale_position_timeout_secs: u64,
    pub max_open_positions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskConfig {
    pub max_total_exposure_eth: f64,
    pub max_loss_per_hour_eth: f64,
    pub cooldown_after_loss_secs: u64,
    pub weight_token_contract: f64,
    pub weight_creator_reputation: f64,
    pub weight_liquidity: f64,
    pub weight_holder_distribution: f64,
    pub min_composite_score: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyTradeConfig {
    pub wallets: Vec<AlphaWalletConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlphaWalletConfig {
    pub address: Address,
    pub label: String,
    pub max_copy_amount_eth: f64,
}
