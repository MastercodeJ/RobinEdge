use anyhow::Result;
use ethers::types::Address;
use tracing::{info, warn};

use db::MongoDb;
use robinpump_types::{RiskScore, RiskWeights};

use crate::creator_analyzer::CreatorAnalyzer;
use crate::holder_analyzer::HolderAnalyzer;
use crate::liquidity_analyzer::LiquidityAnalyzer;
use crate::token_analyzer::TokenAnalyzer;

/// Composite risk scorer — runs all analyzers and produces a weighted score.
pub struct RiskScorer {
    token_analyzer: TokenAnalyzer,
    creator_analyzer: CreatorAnalyzer,
    liquidity_analyzer: LiquidityAnalyzer,
    holder_analyzer: HolderAnalyzer,
    factory_address: Address,
    weights: RiskWeights,
    min_score: u8,
}

impl RiskScorer {
    pub fn new(
        rpc_endpoint: String,
        db: MongoDb,
        factory_address: Address,
        weights: RiskWeights,
        min_score: u8,
    ) -> Self {
        Self {
            token_analyzer: TokenAnalyzer::new(rpc_endpoint.clone()),
            creator_analyzer: CreatorAnalyzer::new(rpc_endpoint.clone(), db),
            liquidity_analyzer: LiquidityAnalyzer::new(rpc_endpoint.clone()),
            holder_analyzer: HolderAnalyzer::new(rpc_endpoint),
            factory_address,
            weights,
            min_score,
        }
    }

    /// Score a token. Returns the composite score and whether the bot should trade.
    pub async fn score(&self, token: &Address, creator: &Address) -> Result<RiskScore> {
        // Run all analyzers concurrently.
        let (token_res, creator_res, liquidity_res, holder_res) = tokio::join!(
            self.token_analyzer.analyze(token),
            self.creator_analyzer.analyze(creator),
            self.liquidity_analyzer.analyze(token, &self.factory_address),
            self.holder_analyzer.analyze(token, creator),
        );

        let token_score = token_res.as_ref().map(|a| a.score).unwrap_or(50);
        let creator_score = creator_res.as_ref().map(|a| a.score).unwrap_or(50);
        let liquidity_score = liquidity_res.as_ref().map(|a| a.score).unwrap_or(50);
        let holder_score = holder_res.as_ref().map(|a| a.score).unwrap_or(50);

        if let Err(e) = &token_res {
            warn!(error = %e, "Token analysis failed, using default score");
        }
        if let Err(e) = &creator_res {
            warn!(error = %e, "Creator analysis failed, using default score");
        }

        let composite = (token_score as f64 * self.weights.token_contract
            + creator_score as f64 * self.weights.creator_reputation
            + liquidity_score as f64 * self.weights.liquidity
            + holder_score as f64 * self.weights.holder_distribution)
            as u8;

        // Merge all flags.
        let mut flags = Vec::new();
        if let Ok(a) = &token_res {
            flags.extend(a.flags.clone());
        }
        if let Ok(a) = &creator_res {
            flags.extend(a.flags.clone());
        }
        if let Ok(a) = &liquidity_res {
            flags.extend(a.flags.clone());
        }
        if let Ok(a) = &holder_res {
            flags.extend(a.flags.clone());
        }

        // Any critical flag immediately disqualifies.
        let has_critical = flags
            .iter()
            .any(|f| f.severity() >= 90);

        let should_trade = composite >= self.min_score && !has_critical;

        let result = RiskScore {
            composite,
            token_contract: token_score,
            creator_reputation: creator_score,
            liquidity: liquidity_score,
            holder_distribution: holder_score,
            flags,
            should_trade,
        };

        info!(
            token = %token,
            composite = result.composite,
            should_trade = result.should_trade,
            flags = ?result.flags,
            "Risk assessment complete"
        );

        Ok(result)
    }
}
