use anyhow::Result;
use ethers::types::U256;
use tracing::debug;

use crate::rpc::RpcClient;

/// Dynamic gas pricing with priority multiplier.
pub struct GasOptimizer {
    rpc: RpcClient,
    priority_multiplier: f64,
}

impl GasOptimizer {
    pub fn new(rpc: RpcClient, priority_multiplier: f64) -> Self {
        Self {
            rpc,
            priority_multiplier,
        }
    }

    /// Get the gas price with priority multiplier applied.
    pub async fn get_gas_price(&self) -> Result<U256> {
        let base_price = self.rpc.get_gas_price().await?;
        let multiplied = (base_price.as_u128() as f64 * self.priority_multiplier) as u128;
        let result = U256::from(multiplied);

        debug!(
            base_gwei = base_price.as_u128() as f64 / 1e9,
            priority_gwei = result.as_u128() as f64 / 1e9,
            multiplier = self.priority_multiplier,
            "Gas price calculated"
        );

        Ok(result)
    }
}
