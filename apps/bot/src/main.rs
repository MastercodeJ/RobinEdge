use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use figment::{Figment, providers::{Format, Toml}};
use tokio::sync::broadcast;
use tracing::{error, info, warn};

use robinpump_types::*;
use event_monitor::{
    FactoryMonitor,
    BondingCurveMonitor,
    CopyTradeMonitor,
    bonding_curve_monitor::BondingCurveEvent,
};
use strategy::{StrategyEngine, LaunchpadStrategy};
use strategy::sniper::SniperStrategy;
use strategy::graduation::GraduationStrategy;
use strategy::copy_trade::CopyTradeStrategy;
use risk_engine::{RiskScorer, CircuitBreaker};
use execution::{Executor, PositionManager};
use db::MongoDb;

#[derive(Parser)]
#[command(name = "robinpump-bot", about = "RobinPump.fun Smart Trading Bot")]
struct Cli {
    /// Path to config file.
    #[arg(short, long, default_value = "configs/default.toml")]
    config: String,

    /// Override dry-run mode.
    #[arg(long)]
    dry_run: Option<bool>,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Parse CLI args.
    let cli = Cli::parse();

    // Load config.
    let config: BotConfig = Figment::new()
        .merge(Toml::file(&cli.config))
        .extract()?;

    let dry_run = cli.dry_run.unwrap_or(config.global.dry_run);

    // Init tracing.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| config.global.log_level.clone().into()),
        )
        .init();

    info!("Starting RobinPump Bot");
    info!(chain_id = config.global.chain_id, dry_run, "Configuration loaded");

    // Connect to MongoDB.
    let db = MongoDb::connect(&config.db.connection_string, &config.db.database).await?;

    // Create risk scorer.
    let risk_weights = RiskWeights {
        token_contract: config.risk.weight_token_contract,
        creator_reputation: config.risk.weight_creator_reputation,
        liquidity: config.risk.weight_liquidity,
        holder_distribution: config.risk.weight_holder_distribution,
    };
    let risk_scorer = Arc::new(RiskScorer::new(
        config.rpc.http_endpoint.clone(),
        db.clone(),
        config.robinpump.factory_address,
        risk_weights,
        config.risk.min_composite_score,
    ));

    // Create circuit breaker.
    let circuit_breaker = Arc::new(CircuitBreaker::new(&config.risk));

    // Create executor.
    let executor = Arc::new(Executor::new(
        config.rpc.http_endpoint.clone(),
        config.contracts.router_address,
        config.contracts.uniswap_router,
        config.contracts.router_address, // Bot address = router owner. Update as needed.
        config.global.chain_id,
        config.strategy.sniper.gas_priority_multiplier,
        dry_run,
    ));

    // Create position manager.
    let position_manager = Arc::new(PositionManager::new(
        executor.clone(),
        db.clone(),
        config.position.clone(),
    ));

    // Register strategies.
    let mut strategies: Vec<Arc<dyn LaunchpadStrategy>> = Vec::new();

    if config.strategy.sniper.enabled {
        strategies.push(Arc::new(SniperStrategy::new()));
        info!("Sniper strategy enabled");
    }
    if config.strategy.graduation.enabled {
        strategies.push(Arc::new(GraduationStrategy::new()));
        info!("Graduation arbitrage strategy enabled");
    }
    if config.strategy.copy_trade_strategy.enabled {
        strategies.push(Arc::new(CopyTradeStrategy::new()));
        info!("Copy trade strategy enabled");
    }

    // Create strategy engine.
    let (engine, mut signal_rx) = StrategyEngine::new(
        strategies,
        risk_scorer,
        circuit_breaker.clone(),
        config.clone(),
    );
    let engine = Arc::new(engine);

    // Start event monitors.
    let factory_monitor = FactoryMonitor::new(
        config.rpc.ws_endpoint.clone(),
        config.robinpump.factory_address,
    ).0;
    let (factory_tx, _) = factory_monitor.start();
    let mut factory_rx = factory_tx.subscribe();

    let curve_monitor = BondingCurveMonitor::new(
        config.rpc.ws_endpoint.clone(),
        config.robinpump.factory_address,
    );
    let (curve_tx, _) = curve_monitor.start();
    let mut curve_rx = curve_tx.subscribe();

    // Copy trade monitor (only if wallets configured).
    let copy_trade_wallets: Vec<(ethers::types::Address, String)> = config
        .copy_trade
        .wallets
        .iter()
        .map(|w| (w.address, w.label.clone()))
        .collect();

    let mut copy_rx_opt: Option<broadcast::Receiver<AlphaWalletTxEvent>> = None;
    if !copy_trade_wallets.is_empty() {
        let copy_monitor = CopyTradeMonitor::new(
            config.rpc.ws_endpoint.clone(),
            config.robinpump.factory_address,
            copy_trade_wallets,
        );
        let (copy_tx, _) = copy_monitor.start();
        copy_rx_opt = Some(copy_tx.subscribe());
    }

    info!("All monitors started. Entering main event loop.");

    // Position check interval.
    let mut position_interval = tokio::time::interval(std::time::Duration::from_secs(5));

    // Main event loop.
    loop {
        tokio::select! {
            // New token created.
            Ok(event) = factory_rx.recv() => {
                let engine = engine.clone();
                tokio::spawn(async move {
                    engine.process_event(&LaunchpadEvent::TokenCreated(event)).await;
                });
            }

            // Bonding curve trade or graduation.
            Ok(event) = curve_rx.recv() => {
                match event {
                    BondingCurveEvent::Trade(trade) => {
                        // Update position prices.
                        let price_f64 = trade.new_price.as_u128() as f64 / 1e18;
                        position_manager.update_price(&trade.token, price_f64);

                        // Run strategies.
                        let engine = engine.clone();
                        tokio::spawn(async move {
                            engine.process_event(&LaunchpadEvent::Trade(trade)).await;
                        });
                    }
                    BondingCurveEvent::Graduation(grad) => {
                        info!(token = %grad.token, pair = %grad.dex_pair, "Graduation detected");
                    }
                }
            }

            // Approved trading signals.
            Ok(signal) = signal_rx.recv() => {
                let executor = executor.clone();
                let position_manager = position_manager.clone();
                let circuit_breaker = circuit_breaker.clone();

                tokio::spawn(async move {
                    handle_signal(signal, executor, position_manager, circuit_breaker).await;
                });
            }

            // Periodic position checks.
            _ = position_interval.tick() => {
                let sell_signals = position_manager.check_positions();
                for signal in sell_signals {
                    let executor = executor.clone();
                    let position_manager = position_manager.clone();
                    let circuit_breaker = circuit_breaker.clone();

                    tokio::spawn(async move {
                        handle_signal(signal, executor, position_manager, circuit_breaker).await;
                    });
                }
            }
        }
    }
}

async fn handle_signal(
    signal: TradingSignal,
    executor: Arc<Executor>,
    position_manager: Arc<PositionManager>,
    circuit_breaker: Arc<CircuitBreaker>,
) {
    info!(
        signal_type = ?signal.signal_type,
        action = ?signal.action,
        token = %signal.token,
        amount_eth = signal.amount_eth.as_u128() as f64 / 1e18,
        "Processing signal"
    );

    match signal.action {
        Action::Buy => {
            // Don't open duplicate positions.
            if position_manager.has_position(&signal.token) {
                warn!(token = %signal.token, "Already have position — skipping");
                return;
            }

            let result = match signal.signal_type {
                SignalType::Snipe | SignalType::CopyTrade => {
                    executor.execute_snipe(&signal).await
                }
                SignalType::GraduationArbitrage => {
                    executor.execute_graduation_arb(&signal).await
                }
                _ => return,
            };

            match result {
                Ok(exec) if exec.success => {
                    let eth_amount = signal.amount_eth.as_u128() as f64 / 1e18;
                    circuit_breaker.record_open(eth_amount).await;

                    if let Err(e) = position_manager
                        .open_position(
                            signal.token,
                            &signal.strategy_id,
                            signal.amount_eth,
                            signal.amount_eth, // token_amount placeholder
                            eth_amount,
                            &exec.tx_hash,
                        )
                        .await
                    {
                        error!(error = %e, "Failed to record position");
                    }
                }
                Ok(_) => warn!(token = %signal.token, "Trade execution returned non-success"),
                Err(e) => error!(error = %e, "Trade execution failed"),
            }
        }
        Action::Sell => {
            let result = executor.execute_sell(&signal).await;
            match result {
                Ok(exec) if exec.success => {
                    let eth_amount = signal.amount_eth.as_u128() as f64 / 1e18;
                    let reason = signal.sell_reason.unwrap_or(SellReason::Manual);

                    // Placeholder PnL — real implementation reads from receipt.
                    circuit_breaker.record_close(eth_amount, 0.0).await;

                    if let Err(e) = position_manager
                        .close_position(&signal.token, 0.0, &exec.tx_hash, &reason)
                        .await
                    {
                        error!(error = %e, "Failed to close position");
                    }
                }
                Ok(_) => warn!(token = %signal.token, "Sell execution returned non-success"),
                Err(e) => error!(error = %e, "Sell execution failed"),
            }
        }
    }
}
