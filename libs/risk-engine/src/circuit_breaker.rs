use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use tokio::sync::Mutex;
use tracing::warn;

use robinpump_types::{CircuitBreakerResult, RiskConfig, TradingSignal};

/// Global safety limits that prevent catastrophic losses.
pub struct CircuitBreaker {
    max_open_positions: usize,
    max_total_exposure_eth: f64,
    max_loss_per_hour_eth: f64,
    cooldown_secs: u64,

    current_positions: AtomicUsize,
    total_exposure: Mutex<f64>,
    hourly_losses: Mutex<VecDeque<(Instant, f64)>>,
    last_loss_time: Mutex<Option<Instant>>,
    session_start_balance: Mutex<f64>,
    session_pnl: Mutex<f64>,
}

impl CircuitBreaker {
    pub fn new(config: &RiskConfig) -> Self {
        Self {
            max_open_positions: 10, // Hardcoded safety default.
            max_total_exposure_eth: config.max_total_exposure_eth,
            max_loss_per_hour_eth: config.max_loss_per_hour_eth,
            cooldown_secs: config.cooldown_after_loss_secs,
            current_positions: AtomicUsize::new(0),
            total_exposure: Mutex::new(0.0),
            hourly_losses: Mutex::new(VecDeque::new()),
            last_loss_time: Mutex::new(None),
            session_start_balance: Mutex::new(0.0),
            session_pnl: Mutex::new(0.0),
        }
    }

    /// Check whether a proposed trade should be allowed.
    pub async fn check(&self, signal: &TradingSignal) -> CircuitBreakerResult {
        // 1. Check position count.
        let positions = self.current_positions.load(Ordering::Relaxed);
        if positions >= self.max_open_positions {
            warn!(positions, max = self.max_open_positions, "Circuit breaker: position limit");
            return CircuitBreakerResult::Deny(
                format!("Max positions reached ({}/{})", positions, self.max_open_positions),
            );
        }

        // 2. Check total exposure.
        let trade_eth = signal.amount_eth.as_u128() as f64 / 1e18;
        let exposure = *self.total_exposure.lock().await;
        if exposure + trade_eth > self.max_total_exposure_eth {
            warn!(
                exposure,
                proposed = trade_eth,
                max = self.max_total_exposure_eth,
                "Circuit breaker: exposure limit"
            );
            return CircuitBreakerResult::Deny(format!(
                "Would exceed max exposure ({:.4} + {:.4} > {:.4} ETH)",
                exposure, trade_eth, self.max_total_exposure_eth,
            ));
        }

        // 3. Check hourly loss limit.
        let mut losses = self.hourly_losses.lock().await;
        let now = Instant::now();
        // Prune entries older than 1 hour.
        while losses.front().map_or(false, |(t, _)| now.duration_since(*t).as_secs() > 3600) {
            losses.pop_front();
        }
        let hourly_loss: f64 = losses.iter().map(|(_, l)| l).sum();
        if hourly_loss >= self.max_loss_per_hour_eth {
            warn!(hourly_loss, max = self.max_loss_per_hour_eth, "Circuit breaker: hourly loss limit");
            return CircuitBreakerResult::Deny(format!(
                "Hourly loss limit reached ({:.4} / {:.4} ETH)",
                hourly_loss, self.max_loss_per_hour_eth,
            ));
        }

        // 4. Check cooldown after recent loss.
        if let Some(last_loss) = *self.last_loss_time.lock().await {
            let elapsed = now.duration_since(last_loss).as_secs();
            if elapsed < self.cooldown_secs {
                let remaining = self.cooldown_secs - elapsed;
                return CircuitBreakerResult::Deny(format!(
                    "Cooldown active ({} secs remaining)",
                    remaining,
                ));
            }
        }

        // 5. Kill switch: session drawdown > 20%.
        let session_pnl = *self.session_pnl.lock().await;
        let start_balance = *self.session_start_balance.lock().await;
        if start_balance > 0.0 && session_pnl / start_balance < -0.20 {
            return CircuitBreakerResult::Deny(
                "Kill switch: session drawdown exceeds 20%".to_string(),
            );
        }

        CircuitBreakerResult::Allow
    }

    /// Record a new position opening.
    pub async fn record_open(&self, eth_amount: f64) {
        self.current_positions.fetch_add(1, Ordering::Relaxed);
        *self.total_exposure.lock().await += eth_amount;
    }

    /// Record a position closing.
    pub async fn record_close(&self, eth_amount: f64, pnl_eth: f64) {
        self.current_positions.fetch_sub(1, Ordering::Relaxed);
        *self.total_exposure.lock().await -= eth_amount;
        *self.session_pnl.lock().await += pnl_eth;

        if pnl_eth < 0.0 {
            let mut losses = self.hourly_losses.lock().await;
            losses.push_back((Instant::now(), pnl_eth.abs()));
            *self.last_loss_time.lock().await = Some(Instant::now());
        }
    }

    /// Set the initial session balance for kill-switch calculation.
    pub async fn set_session_balance(&self, balance_eth: f64) {
        *self.session_start_balance.lock().await = balance_eth;
    }

    pub fn positions_count(&self) -> usize {
        self.current_positions.load(Ordering::Relaxed)
    }

    pub async fn total_exposure(&self) -> f64 {
        *self.total_exposure.lock().await
    }
}
