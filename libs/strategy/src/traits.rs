use async_trait::async_trait;
use robinpump_types::{LaunchpadEvent, TradingSignal, BotConfig};

/// Which event types a strategy can process.
#[derive(Debug, Clone, PartialEq)]
pub enum EventType {
    TokenCreated,
    Trade,
    Graduation,
    AlphaWalletTx,
}

/// Core trait for launchpad trading strategies.
#[async_trait]
pub trait LaunchpadStrategy: Send + Sync {
    /// Unique strategy identifier, e.g. "sniper", "graduation", "copy_trade".
    fn id(&self) -> &str;

    fn name(&self) -> &str;

    fn description(&self) -> &str;

    /// Which event types this strategy processes.
    fn accepts(&self) -> Vec<EventType>;

    /// Analyze an event and optionally produce a trading signal.
    /// Returns `None` if the event is not actionable.
    async fn analyze(
        &self,
        event: &LaunchpadEvent,
        config: &BotConfig,
    ) -> Option<TradingSignal>;
}
