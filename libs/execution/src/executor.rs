use std::sync::Arc;

use anyhow::Result;
use ethers::types::{Address, U256};
use sha3::{Digest, Keccak256};
use tracing::{info, warn};

use robinpump_types::*;

use crate::gas_optimizer::GasOptimizer;
use crate::rpc::RpcClient;

/// Result of executing a trade.
#[derive(Debug, Clone)]
pub struct ExecutionResult {
    pub tx_hash: String,
    pub success: bool,
    pub gas_used: u64,
    pub block_number: u64,
}

/// Builds, signs (placeholder), and broadcasts transactions via the RobinPumpRouter.
pub struct Executor {
    rpc: Arc<RpcClient>,
    gas_optimizer: GasOptimizer,
    router_address: Address,
    uniswap_router: Address,
    bot_address: Address,
    chain_id: u64,
    dry_run: bool,
}

impl Executor {
    pub fn new(
        rpc_endpoint: String,
        router_address: Address,
        uniswap_router: Address,
        bot_address: Address,
        chain_id: u64,
        gas_priority_multiplier: f64,
        dry_run: bool,
    ) -> Self {
        let rpc = Arc::new(RpcClient::new(rpc_endpoint.clone()));
        let gas_rpc = RpcClient::new(rpc_endpoint);
        Self {
            rpc,
            gas_optimizer: GasOptimizer::new(gas_rpc, gas_priority_multiplier),
            router_address,
            uniswap_router,
            bot_address,
            chain_id,
            dry_run,
        }
    }

    /// Execute a snipe buy via the RobinPumpRouter.
    pub async fn execute_snipe(&self, signal: &TradingSignal) -> Result<ExecutionResult> {
        info!(
            token = %signal.token,
            amount_eth = signal.amount_eth.as_u128() as f64 / 1e18,
            "Executing snipe buy"
        );

        // Encode: snipeBuy(address token, uint256 maxPrice, uint256 deadline)
        let current_block = self.rpc.get_block_number().await?;
        let deadline = U256::from(current_block + signal.deadline_blocks);
        let max_price = signal.max_price.unwrap_or(U256::MAX);

        let calldata = encode_snipe_buy(signal.token, max_price, deadline);

        self.execute_tx(&calldata, signal.amount_eth).await
    }

    /// Execute a guarded sell via the RobinPumpRouter.
    pub async fn execute_sell(&self, signal: &TradingSignal) -> Result<ExecutionResult> {
        info!(
            token = %signal.token,
            "Executing guarded sell"
        );

        let min_eth_out = signal.min_eth_out.unwrap_or(U256::zero());

        // The sell amount is in token units — for now, use amount_eth as a proxy.
        // In production, use the actual token balance from the position.
        let calldata = encode_guarded_sell(signal.token, signal.amount_eth, min_eth_out);

        self.execute_tx(&calldata, U256::zero()).await
    }

    /// Execute a graduation arbitrage via the RobinPumpRouter.
    pub async fn execute_graduation_arb(&self, signal: &TradingSignal) -> Result<ExecutionResult> {
        info!(
            token = %signal.token,
            amount_eth = signal.amount_eth.as_u128() as f64 / 1e18,
            "Executing graduation arbitrage"
        );

        let current_block = self.rpc.get_block_number().await?;
        let deadline = U256::from(current_block + signal.deadline_blocks);
        let min_profit = signal
            .min_eth_out
            .unwrap_or(U256::zero())
            .saturating_sub(signal.amount_eth);

        let calldata = encode_graduation_arb(
            signal.token,
            self.uniswap_router,
            min_profit,
            deadline,
        );

        self.execute_tx(&calldata, signal.amount_eth).await
    }

    /// Core transaction execution.
    async fn execute_tx(&self, calldata: &[u8], value: U256) -> Result<ExecutionResult> {
        if self.dry_run {
            info!(
                calldata_len = calldata.len(),
                value_eth = value.as_u128() as f64 / 1e18,
                "DRY RUN — would send transaction"
            );
            return Ok(ExecutionResult {
                tx_hash: "0xdryrun".to_string(),
                success: true,
                gas_used: 0,
                block_number: 0,
            });
        }

        let _gas_price = self.gas_optimizer.get_gas_price().await?;
        let _nonce = self.rpc.get_nonce(&self.bot_address).await?;

        // Transaction signing is handled by your existing TransactionSigner.
        // For this implementation, we build the raw tx params and defer
        // signing to the integration layer.
        //
        // In production, integrate with:
        //   dex_trading/libs/transaction/src/signer.rs
        //   dex_trading/libs/transaction/src/nonce_manager.rs
        //
        // Placeholder: send via eth_sendRawTransaction.
        // You MUST plug in your TransactionSigner here.
        warn!("Transaction signing not yet integrated — plug in TransactionSigner from dex_trading");

        Ok(ExecutionResult {
            tx_hash: "0xpending_integration".to_string(),
            success: false,
            gas_used: 0,
            block_number: 0,
        })
    }

    pub fn rpc(&self) -> &RpcClient {
        &self.rpc
    }
}

// ────────────────────────────────────────────────────
// ABI Encoding Helpers
// ────────────────────────────────────────────────────

fn selector(sig: &str) -> [u8; 4] {
    let hash = Keccak256::digest(sig.as_bytes());
    [hash[0], hash[1], hash[2], hash[3]]
}

fn encode_address(addr: Address) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf.extend_from_slice(addr.as_bytes());
    buf
}

fn encode_u256(val: U256) -> Vec<u8> {
    let mut buf = [0u8; 32];
    val.to_big_endian(&mut buf);
    buf.to_vec()
}

fn encode_snipe_buy(token: Address, max_price: U256, deadline: U256) -> Vec<u8> {
    let mut data = Vec::with_capacity(100);
    data.extend_from_slice(&selector("snipeBuy(address,uint256,uint256)"));
    data.extend(encode_address(token));
    data.extend(encode_u256(max_price));
    data.extend(encode_u256(deadline));
    data
}

fn encode_guarded_sell(token: Address, amount: U256, min_eth_out: U256) -> Vec<u8> {
    let mut data = Vec::with_capacity(100);
    data.extend_from_slice(&selector("guardedSell(address,uint256,uint256)"));
    data.extend(encode_address(token));
    data.extend(encode_u256(amount));
    data.extend(encode_u256(min_eth_out));
    data
}

fn encode_graduation_arb(
    token: Address,
    uniswap_router: Address,
    min_profit: U256,
    deadline: U256,
) -> Vec<u8> {
    let mut data = Vec::with_capacity(132);
    data.extend_from_slice(&selector(
        "graduationArbitrage(address,address,uint256,uint256)",
    ));
    data.extend(encode_address(token));
    data.extend(encode_address(uniswap_router));
    data.extend(encode_u256(min_profit));
    data.extend(encode_u256(deadline));
    data
}
