//! Real-process kill loop for durability checks under `SIGKILL`.

use super::RigError;
use super::cuts::{panic_message, record_first};
use super::record::rig_io;
use crate::model::SplitMix64;
use lotaki_store::Lsn;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

#[cfg(unix)]
fn validate_kill_config(worker_exe: &Path, cfg: KillConfig) -> Result<(), RigError> {
    if cfg.iterations == 0 {
        return Err(RigError::InvalidConfig("iterations must be > 0".to_owned()));
    }
    if cfg.min_delay > cfg.max_delay {
        return Err(RigError::InvalidConfig(
            "min_delay must be <= max_delay".to_owned(),
        ));
    }
    if cfg.kill_wait_timeout.is_zero() {
        return Err(RigError::InvalidConfig(
            "kill_wait_timeout must be > 0".to_owned(),
        ));
    }
    let now = Instant::now();
    let margin = Duration::from_secs(3600);
    if now
        .checked_add(cfg.max_delay.saturating_add(margin))
        .is_none()
    {
        return Err(RigError::InvalidConfig(
            "max_delay overflows Instant".to_owned(),
        ));
    }
    if now
        .checked_add(cfg.kill_wait_timeout.saturating_add(margin))
        .is_none()
    {
        return Err(RigError::InvalidConfig(
            "kill_wait_timeout overflows Instant".to_owned(),
        ));
    }
    let meta = fs::metadata(worker_exe)
        .map_err(|e| RigError::InvalidConfig(format!("worker_exe inaccessible: {e}")))?;
    if !meta.is_file() {
        return Err(RigError::InvalidConfig(
            "worker_exe must be a regular file".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn pick_delay(rng: &mut SplitMix64, min: Duration, max: Duration) -> Duration {
    let span_ns = max.saturating_sub(min).as_nanos();
    let sample = (u128::from(rng.next_u64()) << 64) | u128::from(rng.next_u64());
    let draw = sample % (span_ns + 1);
    let secs = u64::try_from(draw / 1_000_000_000).expect("delay secs fit in u64");
    let nanos = u32::try_from(draw % 1_000_000_000).expect("nanos < 1e9");
    min.saturating_add(Duration::new(secs, nanos))
}

#[cfg(unix)]
fn parse_ack_file(path: &Path) -> Result<KillAck, RigError> {
    let raw = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(KillAck {
                disk_lsns: Vec::new(),
                soon_lsns: Vec::new(),
                max_disk_lsn: Lsn(0),
                max_soon_lsn: Lsn(0),
            });
        }
        Err(err) => return Err(rig_io(err)),
    };

    let mut disk_lsns = Vec::new();
    let mut soon_lsns = Vec::new();
    let mut max_disk_lsn = Lsn(0);
    let mut max_soon_lsn = Lsn(0);
    let mut parts = raw.split(|&b| b == b'\n').peekable();
    while let Some(line) = parts.next() {
        // Ignore the trailing slice after the final '\n' (or an unterminated file).
        if parts.peek().is_none() {
            break;
        }
        let text = std::str::from_utf8(line)
            .map_err(|_| RigError::Io("malformed ack line: invalid utf-8".to_owned()))?;
        let (tag, rest) = text
            .split_once(' ')
            .ok_or_else(|| RigError::Io(format!("malformed ack line: {text:?}")))?;
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return Err(RigError::Io(format!("malformed ack lsn: {text:?}")));
        }
        let lsn = Lsn(rest
            .parse::<u64>()
            .map_err(|_| RigError::Io(format!("invalid ack lsn: {text:?}")))?);
        match tag {
            "D" => {
                disk_lsns.push(lsn);
                max_disk_lsn = max_disk_lsn.max(lsn);
            }
            "S" => {
                soon_lsns.push(lsn);
                max_soon_lsn = max_soon_lsn.max(lsn);
            }
            _ => return Err(RigError::Io(format!("unknown ack tag: {text:?}"))),
        }
    }

    Ok(KillAck {
        disk_lsns,
        soon_lsns,
        max_disk_lsn,
        max_soon_lsn,
    })
}

#[cfg(unix)]
fn wait_or_kill_child(
    child: &mut std::process::Child,
    iter: usize,
    delay: Duration,
    kill_wait_timeout: Duration,
    report: &mut KillReport,
) -> Result<(), RigError> {
    let deadline = Instant::now()
        .checked_add(delay)
        .expect("validated delay fits Instant");
    let mut early_status = None;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("try_wait worker") {
            early_status = Some(status);
            break;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        thread::sleep(rem.min(Duration::from_millis(1)));
    }

    match early_status {
        Some(status) if status.success() => {
            report.early_exits += 1;
            record_first(
                &mut report.first_failure,
                format!("iter {iter}: worker exited early with status 0"),
            );
        }
        Some(status) => {
            report.worker_crashes += 1;
            record_first(
                &mut report.first_failure,
                format!("iter {iter}: worker crashed early with status {status}"),
            );
        }
        None => {
            let _ = child.kill();
            let kill_deadline = Instant::now()
                .checked_add(kill_wait_timeout)
                .expect("validated kill_wait_timeout fits Instant");
            loop {
                if child.try_wait().expect("try_wait worker").is_some() {
                    break;
                }
                if Instant::now() >= kill_deadline {
                    return Err(RigError::Io(format!(
                        "iter {iter}: timed out waiting for killed worker"
                    )));
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn record_verify_result(
    report: &mut KillReport,
    iter: usize,
    ack: &KillAck,
    verify_res: Result<Result<KillVerify, RigError>, Box<dyn std::any::Any + Send>>,
) -> Result<(), RigError> {
    match verify_res {
        Err(payload) => {
            report.panics += 1;
            record_first(
                &mut report.first_failure,
                format!("iter {iter}: verify panicked: {}", panic_message(&*payload)),
            );
        }
        Ok(Err(err)) => return Err(err),
        Ok(Ok(kv)) => {
            report.disk_saves_verified =
                report.disk_saves_verified.saturating_add(kv.disk_verified);
            report.soon_saves_verified =
                report.soon_saves_verified.saturating_add(kv.soon_verified);
            if let Some(msg) = kv.silent_loss {
                report.silent_losses += 1;
                record_first(&mut report.first_failure, format!("iter {iter}: {msg}"));
            } else if kv.disk_verified < ack.disk_lsns.len() {
                report.silent_losses += 1;
                record_first(
                    &mut report.first_failure,
                    format!(
                        "iter {iter}: verified {} of {} disk saves",
                        kv.disk_verified,
                        ack.disk_lsns.len()
                    ),
                );
            } else if kv.soon_verified < ack.soon_lsns.len() {
                report.silent_losses += 1;
                record_first(
                    &mut report.first_failure,
                    format!(
                        "iter {iter}: verified {} of {} soon saves",
                        kv.soon_verified,
                        ack.soon_lsns.len()
                    ),
                );
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn run_kill_loop_unix(
    worker_exe: &Path,
    work_dir: &Path,
    cfg: KillConfig,
    verify: &dyn Fn(&Path, &KillAck) -> Result<KillVerify, RigError>,
) -> Result<KillReport, RigError> {
    static NEXT_RUN: AtomicU64 = AtomicU64::new(0);
    validate_kill_config(worker_exe, cfg)?;

    let mut rng = SplitMix64::new(cfg.seed);
    let mut report = KillReport {
        iterations_run: 0,
        disk_saves_verified: 0,
        soon_saves_verified: 0,
        silent_losses: 0,
        worker_crashes: 0,
        early_exits: 0,
        panics: 0,
        first_failure: None,
    };

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = NEXT_RUN.fetch_add(1, Ordering::Relaxed);
    let run_dir = work_dir.join(format!("run_{}_{stamp}_{seq}", std::process::id()));

    for i in 0..cfg.iterations {
        let iter_seed = rng.next_u64();
        let delay = pick_delay(&mut rng, cfg.min_delay, cfg.max_delay);
        let iter_dir = run_dir.join(format!("iter_{i}"));
        fs::create_dir_all(&iter_dir).map_err(rig_io)?;
        let store_dir = iter_dir.join("store");
        let ack_path = iter_dir.join("ack.log");

        let mut child = Command::new(worker_exe)
            .arg("--dir")
            .arg(&store_dir)
            .arg("--ack-file")
            .arg(&ack_path)
            .arg("--seed")
            .arg(iter_seed.to_string())
            .arg("--include-soon")
            .arg(if cfg.include_soon { "true" } else { "false" })
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(rig_io)?;

        wait_or_kill_child(&mut child, i, delay, cfg.kill_wait_timeout, &mut report)?;

        let ack = parse_ack_file(&ack_path)?;
        report.iterations_run += 1;
        let verify_res = catch_unwind(AssertUnwindSafe(|| verify(&store_dir, &ack)));
        record_verify_result(&mut report, i, &ack, verify_res)?;
    }

    Ok(report)
}

/// Runs `worker_exe` repeatedly, kills it with `SIGKILL` after seeded delays, and verifies acks.
///
/// Each call writes into a fresh `run_*` subdirectory under `work_dir` and retains it for
/// inspection.
pub fn run_kill_loop(
    worker_exe: &Path,
    work_dir: &Path,
    cfg: KillConfig,
    verify: &dyn Fn(&Path, &KillAck) -> Result<KillVerify, RigError>,
) -> Result<KillReport, RigError> {
    #[cfg(not(unix))]
    {
        let _ = (worker_exe, work_dir, cfg, verify);
        Err(RigError::UnsupportedPlatform)
    }
    #[cfg(unix)]
    {
        run_kill_loop_unix(worker_exe, work_dir, cfg, verify)
    }
}
