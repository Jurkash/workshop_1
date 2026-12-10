//! Background jobs — the C# `BackgroundService` + `PeriodicTimer` pattern: run once at startup, then every
//! interval; each run gets fresh per-run state (a new [`EmployeeLookup`](crate::employees::EmployeeLookup));
//! a failed or panicking run is logged and retried on the next tick, never stopping the server.
//!
//! ```ignore
//! pub struct MissingPromotionsJob;
//!
//! #[async_trait]
//! impl BackgroundJob for MissingPromotionsJob {
//!     fn name(&self) -> &'static str { "MissingPromotionsJob" }
//!     async fn run_once(&self, state: &AppState) -> AppResult<()> { … }
//! }
//! ```

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::FutureExt;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::error::AppResult;
use crate::state::AppState;

/// One day — the interval of the promotion jobs.
pub const DAILY: Duration = Duration::from_secs(24 * 60 * 60);

/// A periodic job.
#[async_trait]
pub trait BackgroundJob: Send + Sync + 'static {
    /// Name used in logs.
    fn name(&self) -> &'static str;

    /// Time between runs (default: daily).
    fn interval(&self, _state: &AppState) -> Duration {
        DAILY
    }

    /// Whether the job runs at all (e.g. behind a feature flag). Checked once at startup.
    fn enabled(&self, _state: &AppState) -> bool {
        true
    }

    /// One run. Errors are logged by the runner.
    async fn run_once(&self, state: &AppState) -> AppResult<()>;
}

/// Spawns `job`: runs immediately, then every interval until `shutdown` is cancelled.
pub fn spawn(job: Arc<dyn BackgroundJob>, state: AppState, shutdown: CancellationToken) -> JoinHandle<()> {
    tokio::spawn(async move {
        if !job.enabled(&state) {
            return;
        }
        let mut timer = tokio::time::interval(job.interval(&state));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => return,
                _ = timer.tick() => {}
            }
            let run = AssertUnwindSafe(job.run_once(&state)).catch_unwind();
            let outcome = tokio::select! {
                () = shutdown.cancelled() => return,
                outcome = run => outcome,
            };
            match outcome {
                Ok(Ok(())) => {}
                // Retried on the next tick; a failed run must not stop the server.
                Ok(Err(error)) => tracing::error!(job = job.name(), %error, "background job run failed"),
                Err(_) => tracing::error!(job = job.name(), "background job run panicked"),
            }
        }
    })
}

/// C# `EmployeeCacheRefresher`: with `EmployeeDataCache` on, refreshes the employee list every half cache
/// lifetime so no request waits on a cold fetch.
pub struct EmployeeCacheRefresher;

#[async_trait]
impl BackgroundJob for EmployeeCacheRefresher {
    fn name(&self) -> &'static str {
        "EmployeeCacheRefresher"
    }

    fn interval(&self, state: &AppState) -> Duration {
        Duration::from_secs(state.settings.employee_api.cache_expiration_minutes.max(1) * 30)
    }

    fn enabled(&self, state: &AppState) -> bool {
        state.features.employee_data_cache
    }

    async fn run_once(&self, state: &AppState) -> AppResult<()> {
        if let Err(error) = state.employee_api.refresh_all().await {
            // Requests keep using the current or stale list meanwhile.
            tracing::warn!(%error, "Refreshing the employee cache failed");
        }
        Ok(())
    }
}
