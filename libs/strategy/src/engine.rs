use std::sync::Arc;

use anyhow::Result;
use tokio::sync::broadcast;
use tracing::{info, warn, error};

use robinpump_types::*;
use risk_engine::{CircuitBreaker, RiskScorer};

use crate::traits::LaunchpadStrategy;

/// Orchestrates all strategies, risk checks, and signal dispatch.
pub struct StrategyEngine {
    strategies: Vec<Arc<dyn LaunchpadStrategy>>,
    risk_scorer: Arc<RiskScorer>,
    circuit_breaker: Arc<CircuitBreaker>,
    config: BotConfig,
    signal_tx: broadcast::Sender<TradingSignal>,
}

impl StrategyEngine {
    pub fn new(
        strategies: Vec<Arc<dyn LaunchpadStrategy>>,
        risk_scorer: Arc<RiskScorer>,
        circuit_breaker: Arc<CircuitBreaker>,
        config: BotConfig,
    ) -> (Self, broadcast::Receiver<TradingSignal>) {
        let (signal_tx, signal_rx) = broadcast::channel(128);

        let engine = Self {
            strategies,
            risk_scorer,
            circuit_breaker,
            config,
            signal_tx,
        };

        (engine, signal_rx)
    }

    /// Process a single launchpad event through all strategies.
    pub async fn process_event(&self, event: &LaunchpadEvent) {
        for strategy in &self.strategies {
            let signal = match strategy.analyze(event, &self.config).await {
                Some(s) => s,
                None => continue,
            };

            info!(
                strategy = strategy.id(),
                signal_type = ?signal.signal_type,
                token = %signal.token,
                action = ?signal.action,
                "Strategy generated signal"
            );

            // Run risk assessment for buy signals.
            if signal.action == Action::Buy {
                let creator = match event {
                    LaunchpadEvent::TokenCreated(e) => e.creator,
                    LaunchpadEvent::Trade(e) => e.trader,
                    LaunchpadEvent::AlphaWalletTx(e) => e.wallet,
                    _ => ethers::types::Address::zero(),
                };

                match self.risk_scorer.score(&signal.token, &creator).await {
                    Ok(risk) => {
                        if !risk.should_trade {
                            warn!(
                                token = %signal.token,
                                score = risk.composite,
                                flags = ?risk.flags,
                                "Risk check failed — skipping trade"
                            );
                            continue;
                        }
                        info!(
                            token = %signal.token,
                            risk_score = risk.composite,
                            "Risk check passed"
                        );
                    }
                    Err(e) => {
                        warn!(error = %e, "Risk assessment failed — skipping trade");
                        continue;
                    }
                }
            }

            // Check circuit breaker.
            let cb_result = self.circuit_breaker.check(&signal).await;
            if let CircuitBreakerResult::Deny(reason) = cb_result {
                warn!(reason, "Circuit breaker denied trade");
                continue;
            }

            // Emit the approved signal.
            if self.signal_tx.send(signal).is_err() {
                error!("No signal receivers — signals are being dropped");
            }
        }
    }
}
