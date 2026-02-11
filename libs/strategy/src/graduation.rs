use async_trait::async_trait;
use dashmap::DashMap;
use ethers::types::{Address, U256};
use tracing::{debug, info};

use robinpump_types::*;
use crate::traits::{EventType, LaunchpadStrategy};

/// Tracks tokens approaching graduation and captures the arbitrage
/// between bonding curve price and DEX listing price.
pub struct GraduationStrategy {
    /// Tokens we're tracking as they approach graduation.
    /// Key: token address, Value: last known market cap.
    near_graduation: DashMap<Address, U256>,
}

impl GraduationStrategy {
    pub fn new() -> Self {
        Self {
            near_graduation: DashMap::new(),
        }
    }
}

#[async_trait]
impl LaunchpadStrategy for GraduationStrategy {
    fn id(&self) -> &str {
        "graduation"
    }

    fn name(&self) -> &str {
        "Graduation Arbitrage"
    }

    fn description(&self) -> &str {
        "Buys tokens about to graduate and sells on DEX for arbitrage profit"
    }

    fn accepts(&self) -> Vec<EventType> {
        vec![EventType::Trade]
    }

    async fn analyze(
        &self,
        event: &LaunchpadEvent,
        config: &BotConfig,
    ) -> Option<TradingSignal> {
        let grad_config = &config.strategy.graduation;

        if !grad_config.enabled {
            return None;
        }

        let trade = match event {
            LaunchpadEvent::Trade(t) if t.is_buy => t,
            _ => return None,
        };

        // Calculate graduation progress.
        let threshold_wei = (config.robinpump.graduation_threshold_eth * 1e18) as u128;
        let threshold = U256::from(threshold_wei);

        // Estimate current market cap from the trade's new price.
        // market_cap ≈ new_price * some_total_supply
        // For simplicity, track via the new_price directly against threshold.
        // In production, call getBondingCurveInfo for accurate data.
        let new_price = trade.new_price;

        // Update tracking.
        self.near_graduation.insert(trade.token, new_price);

        // Calculate proximity as price / threshold (simplified).
        // Real implementation should use actual market cap.
        let price_f64 = new_price.as_u128() as f64;
        let threshold_f64 = threshold.as_u128() as f64;

        if threshold_f64 == 0.0 {
            return None;
        }

        // This is a simplified proximity check.
        // In production, fetch the actual market cap from the bonding curve contract.
        let proximity = (price_f64 / threshold_f64) * 100.0;

        if proximity < grad_config.trigger_percent {
            debug!(
                token = %trade.token,
                proximity = format!("{:.1}%", proximity),
                "Token tracked but not yet near graduation"
            );
            return None;
        }

        info!(
            token = %trade.token,
            proximity = format!("{:.1}%", proximity),
            "Token approaching graduation — generating arb signal"
        );

        let amount_wei = (grad_config.buy_amount_eth * 1e18) as u128;

        // Minimum profit = buy_amount * min_profit_bps / 10000
        let min_profit = U256::from(amount_wei) * U256::from(grad_config.min_profit_bps)
            / U256::from(10_000u32);

        Some(TradingSignal {
            strategy_id: self.id().to_string(),
            signal_type: SignalType::GraduationArbitrage,
            token: trade.token,
            action: Action::Buy,
            amount_eth: U256::from(amount_wei),
            max_price: None, // Graduation arb doesn't use max price — uses min profit instead.
            min_eth_out: Some(U256::from(amount_wei) + min_profit),
            urgency: Urgency::High,
            confidence: proximity / 100.0,
            deadline_blocks: 3,
            sell_reason: None,
        })
    }
}
