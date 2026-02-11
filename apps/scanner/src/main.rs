use anyhow::Result;
use clap::Parser;
use figment::{Figment, providers::{Format, Toml}};
use tracing::info;

use robinpump_types::*;
use event_monitor::{
    FactoryMonitor,
    BondingCurveMonitor,
    bonding_curve_monitor::BondingCurveEvent,
};
use risk_engine::RiskScorer;
use db::MongoDb;

/// Passive scanner — monitors events and scores tokens without trading.
#[derive(Parser)]
#[command(name = "robinpump-scanner", about = "RobinPump.fun Passive Scanner")]
struct Cli {
    #[arg(short, long, default_value = "configs/default.toml")]
    config: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    let config: BotConfig = Figment::new()
        .merge(Toml::file(&cli.config))
        .extract()?;

    tracing_subscriber::fmt()
        .with_env_filter(&config.global.log_level)
        .init();

    info!("Starting RobinPump Scanner (passive mode)");

    let db = MongoDb::connect(&config.db.connection_string, &config.db.database).await?;

    let risk_weights = RiskWeights {
        token_contract: config.risk.weight_token_contract,
        creator_reputation: config.risk.weight_creator_reputation,
        liquidity: config.risk.weight_liquidity,
        holder_distribution: config.risk.weight_holder_distribution,
    };

    let risk_scorer = RiskScorer::new(
        config.rpc.http_endpoint.clone(),
        db.clone(),
        config.robinpump.factory_address,
        risk_weights,
        config.risk.min_composite_score,
    );

    // Start monitors.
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

    info!("Scanner active. Monitoring events...");

    loop {
        tokio::select! {
            Ok(event) = factory_rx.recv() => {
                info!(
                    token = %event.token_address,
                    name = %event.name,
                    symbol = %event.symbol,
                    creator = %event.creator,
                    block = event.block_number,
                    "NEW TOKEN"
                );

                // Score it.
                match risk_scorer.score(&event.token_address, &event.creator).await {
                    Ok(risk) => {
                        info!(
                            token = %event.token_address,
                            score = risk.composite,
                            should_trade = risk.should_trade,
                            flags = ?risk.flags,
                            "RISK SCORE"
                        );
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "Risk scoring failed");
                    }
                }
            }

            Ok(event) = curve_rx.recv() => {
                match event {
                    BondingCurveEvent::Trade(trade) => {
                        let action = if trade.is_buy { "BUY" } else { "SELL" };
                        let eth = trade.eth_amount.as_u128() as f64 / 1e18;
                        info!(
                            token = %trade.token,
                            action,
                            eth = format!("{:.4}", eth),
                            price = %trade.new_price,
                            "TRADE"
                        );
                    }
                    BondingCurveEvent::Graduation(grad) => {
                        info!(
                            token = %grad.token,
                            pair = %grad.dex_pair,
                            "GRADUATED"
                        );
                    }
                }
            }
        }
    }
}
