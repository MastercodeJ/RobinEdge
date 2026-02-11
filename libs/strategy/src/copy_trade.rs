use async_trait::async_trait;
use ethers::types::U256;
use tracing::{debug, info};

use robinpump_types::*;
use crate::traits::{EventType, LaunchpadStrategy};

/// Mirrors trades from tracked "alpha" wallets.
pub struct CopyTradeStrategy;

impl CopyTradeStrategy {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl LaunchpadStrategy for CopyTradeStrategy {
    fn id(&self) -> &str {
        "copy_trade"
    }

    fn name(&self) -> &str {
        "Copy Trading"
    }

    fn description(&self) -> &str {
        "Mirrors buy/sell actions from tracked high-performing wallets"
    }

    fn accepts(&self) -> Vec<EventType> {
        vec![EventType::AlphaWalletTx]
    }

    async fn analyze(
        &self,
        event: &LaunchpadEvent,
        config: &BotConfig,
    ) -> Option<TradingSignal> {
        let ct_config = &config.strategy.copy_trade_strategy;

        if !ct_config.enabled {
            return None;
        }

        let alpha_tx = match event {
            LaunchpadEvent::AlphaWalletTx(tx) => tx,
            _ => return None,
        };

        // Find the wallet config for per-wallet limits.
        let wallet_config = config
            .copy_trade
            .wallets
            .iter()
            .find(|w| w.address == alpha_tx.wallet);

        let max_amount = wallet_config
            .map(|w| w.max_copy_amount_eth)
            .unwrap_or(ct_config.max_buy_amount_eth);

        // Determine action and amount.
        let action = if alpha_tx.is_buy {
            Action::Buy
        } else {
            Action::Sell
        };

        // Scale amount: use the alpha's amount but cap at our max.
        let alpha_eth = alpha_tx.eth_amount.as_u128() as f64 / 1e18;
        let our_amount = alpha_eth.min(max_amount);
        let amount_wei = (our_amount * 1e18) as u128;

        if amount_wei == 0 {
            return None;
        }

        info!(
            wallet = %alpha_tx.wallet,
            label = %alpha_tx.wallet_label,
            action = ?action,
            token = %alpha_tx.token,
            our_amount_eth = format!("{:.4}", our_amount),
            "Generating copy trade signal"
        );

        Some(TradingSignal {
            strategy_id: self.id().to_string(),
            signal_type: SignalType::CopyTrade,
            token: alpha_tx.token,
            action,
            amount_eth: U256::from(amount_wei),
            max_price: None,
            min_eth_out: None,
            urgency: Urgency::High,
            confidence: 0.6,
            deadline_blocks: 5,
            sell_reason: None,
        })
    }
}
