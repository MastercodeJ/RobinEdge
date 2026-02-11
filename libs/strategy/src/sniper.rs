use async_trait::async_trait;
use ethers::types::U256;
use tracing::debug;

use robinpump_types::*;
use crate::traits::{EventType, LaunchpadStrategy};

/// Snipes newly created tokens on the bonding curve.
pub struct SniperStrategy;

impl SniperStrategy {
    pub fn new() -> Self {
        Self
    }

    fn passes_name_filter(&self, name: &str, symbol: &str, config: &SniperConfig) -> bool {
        let lower_name = name.to_lowercase();
        let lower_symbol = symbol.to_lowercase();

        for blocked in &config.name_blocklist {
            let blocked_lower = blocked.to_lowercase();
            if lower_name.contains(&blocked_lower) || lower_symbol.contains(&blocked_lower) {
                debug!(name, symbol, blocked_word = blocked, "Name blocklist match");
                return false;
            }
        }

        true
    }
}

#[async_trait]
impl LaunchpadStrategy for SniperStrategy {
    fn id(&self) -> &str {
        "sniper"
    }

    fn name(&self) -> &str {
        "New Token Sniper"
    }

    fn description(&self) -> &str {
        "Buys tokens immediately after creation on the bonding curve"
    }

    fn accepts(&self) -> Vec<EventType> {
        vec![EventType::TokenCreated]
    }

    async fn analyze(
        &self,
        event: &LaunchpadEvent,
        config: &BotConfig,
    ) -> Option<TradingSignal> {
        let sniper_config = &config.strategy.sniper;

        if !sniper_config.enabled {
            return None;
        }

        let created = match event {
            LaunchpadEvent::TokenCreated(e) => e,
            _ => return None,
        };

        // Filter by name blocklist.
        if !self.passes_name_filter(&created.name, &created.symbol, sniper_config) {
            return None;
        }

        // Skip tokens without metadata if required.
        if sniper_config.require_metadata && created.uri.is_empty() {
            debug!(
                token = %created.token_address,
                "Skipping: no metadata URI"
            );
            return None;
        }

        // Build the buy signal.
        let amount_wei = (sniper_config.default_buy_amount_eth * 1e18) as u128;

        Some(TradingSignal {
            strategy_id: self.id().to_string(),
            signal_type: SignalType::Snipe,
            token: created.token_address,
            action: Action::Buy,
            amount_eth: U256::from(amount_wei),
            max_price: Some(U256::from(sniper_config.max_entry_price_gwei) * U256::from(1_000_000_000u64)),
            min_eth_out: None,
            urgency: Urgency::Critical,
            confidence: 0.5, // Base confidence — adjusted by risk score later.
            deadline_blocks: sniper_config.deadline_blocks,
            sell_reason: None,
        })
    }
}
