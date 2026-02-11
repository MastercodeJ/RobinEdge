use ethers::types::{Address, U256};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BondingCurveState {
    pub token: Address,
    pub current_price: U256,
    pub total_supply: U256,
    pub reserve_eth: U256,
    pub market_cap: U256,
    pub graduated: bool,
}

impl BondingCurveState {
    /// Calculate the percentage progress toward graduation.
    pub fn graduation_progress(&self, threshold: U256) -> f64 {
        if threshold.is_zero() {
            return 100.0;
        }
        let market_cap_f64 = self.market_cap.as_u128() as f64;
        let threshold_f64 = threshold.as_u128() as f64;
        (market_cap_f64 / threshold_f64) * 100.0
    }

    /// Estimate the price after buying `eth_amount` on a linear bonding curve.
    /// This is a simplified model — actual curve may differ.
    pub fn estimate_price_after_buy(&self, eth_amount: U256) -> U256 {
        if self.total_supply.is_zero() {
            return self.current_price;
        }
        let new_reserve = self.reserve_eth + eth_amount;
        // Linear model: price = reserve / supply (simplified)
        // Real implementation should match RobinPump's actual curve formula
        new_reserve * U256::from(10u64.pow(18)) / self.total_supply
    }
}
