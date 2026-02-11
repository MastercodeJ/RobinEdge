use std::sync::Arc;

use anyhow::Result;
use chrono::Utc;
use dashmap::DashMap;
use ethers::types::{Address, U256};
use tracing::{info, warn};
use uuid::Uuid;

use db::MongoDb;
use db::collections::PositionDoc;
use robinpump_types::*;

use crate::executor::Executor;

/// Manages the lifecycle of all open positions: opening, price tracking,
/// take-profit / stop-loss triggers, and closing.
pub struct PositionManager {
    positions: DashMap<Address, BotPosition>,
    executor: Arc<Executor>,
    db: MongoDb,
    config: PositionConfig,
}

impl PositionManager {
    pub fn new(executor: Arc<Executor>, db: MongoDb, config: PositionConfig) -> Self {
        Self {
            positions: DashMap::new(),
            executor,
            db,
            config,
        }
    }

    /// Open a new position after a successful buy.
    pub async fn open_position(
        &self,
        token: Address,
        strategy_id: &str,
        entry_amount_eth: U256,
        token_amount: U256,
        entry_price: f64,
        tx_hash: &str,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();

        let position = BotPosition {
            id: id.clone(),
            token,
            strategy_id: strategy_id.to_string(),
            entry_price_eth: entry_price,
            entry_amount_eth,
            token_amount,
            current_price_eth: entry_price,
            status: PositionStatus::Active,
            take_profit_percent: self.config.default_take_profit_percent,
            stop_loss_percent: self.config.default_stop_loss_percent,
            pnl: PnL::new(),
            tx_hash_buy: tx_hash.to_string(),
            tx_hash_sell: None,
            created_at: Utc::now(),
            closed_at: None,
        };

        // Persist to DB.
        let doc = PositionDoc {
            id: id.clone(),
            token: format!("{:?}", token),
            strategy_id: strategy_id.to_string(),
            entry_price_eth: entry_price,
            entry_amount_eth: entry_amount_eth.to_string(),
            token_amount: token_amount.to_string(),
            exit_price_eth: None,
            status: "active".to_string(),
            take_profit_percent: self.config.default_take_profit_percent,
            stop_loss_percent: self.config.default_stop_loss_percent,
            pnl_realized: 0.0,
            pnl_unrealized: 0.0,
            gas_spent: 0.0,
            net_pnl: 0.0,
            tx_hash_buy: tx_hash.to_string(),
            tx_hash_sell: None,
            created_at: Utc::now(),
            closed_at: None,
        };
        self.db.insert_position(&doc).await?;

        self.positions.insert(token, position);

        info!(
            token = %token,
            id = %id,
            entry_price = entry_price,
            tp = self.config.default_take_profit_percent,
            sl = self.config.default_stop_loss_percent,
            "Position opened"
        );

        Ok(id)
    }

    /// Update the current price for a token and recompute PnL.
    pub fn update_price(&self, token: &Address, new_price: f64) {
        if let Some(mut pos) = self.positions.get_mut(token) {
            pos.current_price_eth = new_price;
            let entry_eth = pos.entry_amount_eth.as_u128() as f64 / 1e18;
            let current_value = (pos.token_amount.as_u128() as f64 / 1e18) * new_price;
            pos.pnl.update_unrealized(entry_eth, current_value);
        }
    }

    /// Check all positions for TP/SL/stale triggers. Returns sell signals.
    pub fn check_positions(&self) -> Vec<TradingSignal> {
        let mut signals = Vec::new();

        for entry in self.positions.iter() {
            let pos = entry.value();
            if pos.status != PositionStatus::Active {
                continue;
            }

            // Take profit.
            if pos.should_take_profit() {
                info!(
                    token = %pos.token,
                    pnl_percent = format!("{:.1}%", pos.pnl_percent()),
                    "Take profit triggered"
                );
                signals.push(self.build_sell_signal(pos, SellReason::TakeProfit));
                continue;
            }

            // Stop loss.
            if pos.should_stop_loss() {
                warn!(
                    token = %pos.token,
                    pnl_percent = format!("{:.1}%", pos.pnl_percent()),
                    "Stop loss triggered"
                );
                signals.push(self.build_sell_signal(pos, SellReason::StopLoss));
                continue;
            }

            // Stale position timeout.
            if pos.age_secs() > self.config.stale_position_timeout_secs as i64 {
                warn!(
                    token = %pos.token,
                    age_secs = pos.age_secs(),
                    "Stale position — auto-closing"
                );
                signals.push(self.build_sell_signal(pos, SellReason::StalePosition));
            }
        }

        signals
    }

    /// Mark a position as closed after a successful sell.
    pub async fn close_position(
        &self,
        token: &Address,
        exit_price: f64,
        sell_tx_hash: &str,
        reason: &SellReason,
    ) -> Result<()> {
        if let Some(mut pos) = self.positions.get_mut(token) {
            let entry_eth = pos.entry_amount_eth.as_u128() as f64 / 1e18;
            let exit_value = (pos.token_amount.as_u128() as f64 / 1e18) * exit_price;
            pos.pnl.realize(exit_value, entry_eth);
            pos.status = match reason {
                SellReason::TakeProfit => PositionStatus::TakeProfit,
                SellReason::StopLoss => PositionStatus::StopLoss,
                _ => PositionStatus::Closed,
            };
            pos.tx_hash_sell = Some(sell_tx_hash.to_string());
            pos.closed_at = Some(Utc::now());

            // Update DB.
            let status_str = match &pos.status {
                PositionStatus::TakeProfit => "take_profit",
                PositionStatus::StopLoss => "stop_loss",
                PositionStatus::Closed => "closed",
                _ => "closed",
            };

            self.db
                .update_position_closed(
                    &pos.id,
                    status_str,
                    exit_price,
                    pos.pnl.realized_pnl_eth,
                    pos.pnl.net_pnl_eth,
                    sell_tx_hash,
                )
                .await?;

            info!(
                token = %pos.token,
                pnl = format!("{:.4} ETH", pos.pnl.net_pnl_eth),
                reason = ?reason,
                "Position closed"
            );
        }

        // Remove from active tracking.
        self.positions.remove(token);
        Ok(())
    }

    pub fn open_count(&self) -> usize {
        self.positions.len()
    }

    pub fn has_position(&self, token: &Address) -> bool {
        self.positions.contains_key(token)
    }

    fn build_sell_signal(&self, pos: &BotPosition, reason: SellReason) -> TradingSignal {
        TradingSignal {
            strategy_id: pos.strategy_id.clone(),
            signal_type: SignalType::TakeProfitStopLoss,
            token: pos.token,
            action: Action::Sell,
            amount_eth: pos.token_amount,
            max_price: None,
            min_eth_out: None,
            urgency: match &reason {
                SellReason::StopLoss => Urgency::Critical,
                SellReason::TakeProfit => Urgency::High,
                _ => Urgency::Medium,
            },
            confidence: 1.0,
            deadline_blocks: 5,
            sell_reason: Some(reason),
        }
    }
}
