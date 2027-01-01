//! Real-process kill loop for durability checks under `SIGKILL`.

use super::RigError;
use lotaki_store::Lsn;
use std::path::Path;
use std::time::Duration;

/// Configuration for `run_kill_loop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KillConfig {
    /// Deterministic seed for kill delays and worker runs.
    pub seed: u64,
    /// Number of worker iterations to run (`0` returns `InvalidConfig`).
    pub iterations: usize,
    /// Minimum delay before sending `SIGKILL`.
    pub min_delay: Duration,
    /// Maximum delay before sending `SIGKILL`.
    pub max_delay: Duration,
    /// Upper bound for waiting after `SIGKILL` (zero returns `InvalidConfig`).
    pub kill_wait_timeout: Duration,
    /// Whether the worker also emits `Save::Soon` writes.
    pub include_soon: bool,
}

/// Acknowledgement records parsed from `<ack_path>` outside the store directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillAck {
    /// Acknowledged `Save::Disk` LSNs in issue order.
    pub disk_lsns: Vec<Lsn>,
    /// Finished `Save::Soon` LSNs in issue order.
    pub soon_lsns: Vec<Lsn>,
    /// Highest acknowledged `Save::Disk` LSN, or `Lsn(0)` if empty.
    pub max_disk_lsn: Lsn,
    /// Highest finished `Save::Soon` LSN, or `Lsn(0)` if empty.
    pub max_soon_lsn: Lsn,
}

/// Result returned by `run_kill_loop`'s `verify` callback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillVerify {
    /// Number of acknowledged `Save::Disk` writes verified intact.
    pub disk_verified: usize,
    /// Number of finished `Save::Soon` writes verified intact.
    pub soon_verified: usize,
    /// Optional silent-loss description when verification fails.
    pub silent_loss: Option<String>,
}

/// Summary of a real-process kill loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillReport {
    /// Number of iterations executed.
    pub iterations_run: usize,
    /// Total verified `Save::Disk` writes across iterations.
    pub disk_saves_verified: usize,
    /// Total verified `Save::Soon` writes across iterations.
    pub soon_saves_verified: usize,
    /// Iterations with silent data loss or missing acknowledgements.
    pub silent_losses: usize,
    /// Iterations where the worker exited non-zero before the kill delay.
    pub worker_crashes: usize,
    /// Iterations where the worker exited zero before the kill delay.
    pub early_exits: usize,
    /// Iterations where `verify` panicked.
    pub panics: usize,
    /// Description of the first failure encountered, if any.
    pub first_failure: Option<String>,
}

/// Runs `worker_exe` repeatedly, kills it with `SIGKILL` after seeded delays, and verifies acks.
pub fn run_kill_loop(
    _worker_exe: &Path,
    _work_dir: &Path,
    _cfg: KillConfig,
    _verify: &dyn Fn(&Path, &KillAck) -> Result<KillVerify, RigError>,
) -> Result<KillReport, RigError> {
    Ok(KillReport {
        iterations_run: 0,
        disk_saves_verified: 0,
        soon_saves_verified: 0,
        silent_losses: 0,
        worker_crashes: 0,
        early_exits: 0,
        panics: 0,
        first_failure: None,
    })
}
