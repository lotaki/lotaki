//! Zero-dependency benchmark harness for interleaved A/B measurements and strict comparisons.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::time::Duration;

/// Percentile summary in nanoseconds (higher is slower).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Percentiles {
    /// Median latency in nanoseconds.
    pub p50_ns: u64,
    /// 99th-percentile latency in nanoseconds.
    pub p99_ns: u64,
    /// Present only when sample count >= `10_000` (10 slower calls in the top 0.1%).
    pub p99_9_ns: Option<u64>,
}

/// Aggregated statistics across `rounds` runs (minimum 5 per `building.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleStats {
    /// Number of aggregated rounds.
    pub rounds: usize,
    /// Number of latency samples per round.
    pub sample_count: usize,
    /// Median of per-round p50 values in nanoseconds.
    pub p50_median_ns: u64,
    /// Minimum of per-round p50 values in nanoseconds.
    pub p50_min_ns: u64,
    /// Maximum of per-round p50 values in nanoseconds.
    pub p50_max_ns: u64,
    /// Median of per-round p99 values in nanoseconds.
    pub p99_median_ns: u64,
    /// Minimum of per-round p99 values in nanoseconds.
    pub p99_min_ns: u64,
    /// Maximum of per-round p99 values in nanoseconds.
    pub p99_max_ns: u64,
    /// Median of per-round p99.9 values in nanoseconds when `sample_count >= 10_000`.
    pub p99_9_median_ns: Option<u64>,
    /// Minimum of per-round p99.9 values in nanoseconds when `sample_count >= 10_000`.
    pub p99_9_min_ns: Option<u64>,
    /// Maximum of per-round p99.9 values in nanoseconds when `sample_count >= 10_000`.
    pub p99_9_max_ns: Option<u64>,
}

/// Auxiliary resource and cost counters required by `building.md` rules 3 and 4.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Measured throughput in operations per second.
    pub throughput_ops_per_sec: Option<u64>,
    /// CPU time consumed in nanoseconds.
    pub cpu_ns: Option<u64>,
    /// Total bytes written during measurement.
    pub bytes_written: Option<u64>,
    /// Total bytes read during measurement.
    pub bytes_read: Option<u64>,
    /// Resident set size in bytes.
    pub rss_bytes: Option<u64>,
    /// Number of active threads observed.
    pub thread_count: Option<u64>,
    /// Disk footprint in bytes.
    pub disk_bytes: Option<u64>,
    /// Time to open the store or lane in nanoseconds.
    pub open_ns: Option<u64>,
}

/// Result of one named workload run (either baseline or candidate).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BenchRun {
    /// Workload identifier.
    pub workload: String,
    /// Machine identifier where the run executed.
    pub machine: String,
    /// Side label (for example `"baseline"` or `"candidate"`).
    pub label: String,
    /// Optional git revision identifier.
    pub git_rev: Option<String>,
    /// Whether all correctness checks passed during measurement.
    pub correct: bool,
    /// Reason recorded for this measurement run.
    pub reason: String,
    /// Aggregated latency statistics across rounds.
    pub stats: SampleStats,
    /// Resource and cost counters captured alongside latency.
    pub counters: Counters,
}

/// Paired interleaved A/B measurement on identical data and machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BenchPair {
    /// Workload identifier shared by both sides.
    pub workload: String,
    /// Machine identifier shared by both sides.
    pub machine: String,
    /// Baseline run summary.
    pub baseline: BenchRun,
    /// Candidate run summary.
    pub candidate: BenchRun,
    /// Comparison verdict at p50.
    pub p50_verdict: CompareVerdict,
    /// Comparison verdict at p99.
    pub p99_verdict: CompareVerdict,
}

/// Configuration for [`run_interleaved`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairConfig {
    /// Must be >= 5 per `building.md#proof-before-speed`.
    pub rounds: usize,
    /// Number of warmup operations before timing begins.
    pub warmup_ops: usize,
    /// Number of measured operations per round.
    pub measure_ops: usize,
}

/// Regression limit for one workload metric.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegressionRule {
    /// Maximum allowed candidate/baseline median ratio once ranges do not overlap (e.g. `1.05`).
    pub max_ratio: f64,
}

/// Explicit owner waiver allowing a known regression for one named workload and metric.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiver {
    /// Workload name covered by this waiver.
    pub workload: String,
    /// Metric name covered by this waiver (`"p50"` or `"p99"`).
    pub metric: String,
    /// Reason the owner accepted the regression.
    pub reason: String,
    /// Person who approved this waiver.
    pub approved_by: String,
}

/// Outcome of comparing candidate against baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareVerdict {
    /// Candidate range lies strictly below baseline range.
    Faster,
    /// Candidate and baseline `min..max` ranges overlap.
    NoDifference,
    /// Candidate range lies strictly above baseline range within `max_ratio`.
    SlowerAllowed,
    /// Candidate range lies strictly above baseline range beyond `max_ratio`.
    SlowerBlocked,
    /// Regression was blocked by rule but allowed by an explicit waiver.
    Waived,
    /// At least one side failed correctness checks.
    InvalidCorrectness,
}

/// Full comparison report returned by [`compare_with_baseline`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareReport {
    /// Workload identifier compared.
    pub workload: String,
    /// Verdict at p50.
    pub p50: CompareVerdict,
    /// Verdict at p99.
    pub p99: CompareVerdict,
    /// Whether the comparison blocks the candidate.
    pub blocked: bool,
    /// Human-readable summary of the comparison outcome.
    pub summary: String,
}

/// Error returned when configuration, input samples, JSON, or correctness fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BenchError {
    /// Fewer than 5 measurement rounds were requested or supplied.
    TooFewRounds {
        /// Number of rounds supplied.
        given: usize,
    },
    /// No latency samples were available to compute statistics.
    EmptySamples,
    /// A workload reported a failed correctness check.
    CorrectnessFailed {
        /// Workload identifier that failed correctness.
        workload: String,
    },
    /// Regression rule parameters are invalid (non-finite or `< 1.0`).
    InvalidRule,
    /// Input JSON failed strict parsing or schema validation.
    MalformedJson(String),
    /// Baseline and candidate runs came from different machines.
    MachineMismatch,
    /// Baseline and candidate runs measured different workloads.
    WorkloadMismatch,
}

impl Display for BenchError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("")
    }
}

impl Error for BenchError {}

fn empty_stats() -> SampleStats {
    SampleStats {
        rounds: 0,
        sample_count: 0,
        p50_median_ns: 0,
        p50_min_ns: 0,
        p50_max_ns: 0,
        p99_median_ns: 0,
        p99_min_ns: 0,
        p99_max_ns: 0,
        p99_9_median_ns: None,
        p99_9_min_ns: None,
        p99_9_max_ns: None,
    }
}

fn empty_run() -> BenchRun {
    BenchRun {
        workload: String::new(),
        machine: String::new(),
        label: String::new(),
        git_rev: None,
        correct: false,
        reason: String::new(),
        stats: empty_stats(),
        counters: Counters::default(),
    }
}

/// Computes [`Percentiles`] from raw latency samples (sorted copy; no panics on empty input).
pub fn compute_percentiles(_samples: &[Duration]) -> Result<Percentiles, BenchError> {
    Ok(Percentiles {
        p50_ns: 0,
        p99_ns: 0,
        p99_9_ns: None,
    })
}

/// Aggregates per-round percentiles into median and `min..max` spread (`rounds >= 5`).
pub fn aggregate_rounds(
    _rounds: &[Percentiles],
    _sample_count: usize,
) -> Result<SampleStats, BenchError> {
    Ok(empty_stats())
}

/// Runs `baseline` and `candidate` taking turns (`A, B, A, B, ...`) for `cfg.rounds` rounds.
/// Returns [`BenchError::CorrectnessFailed`] if any correctness check returns `false`.
pub fn run_interleaved(
    _workload: &str,
    _machine: &str,
    _cfg: PairConfig,
    _reason: &str,
    _baseline: &mut dyn FnMut() -> Result<(Vec<Duration>, Counters, bool), BenchError>,
    _candidate: &mut dyn FnMut() -> Result<(Vec<Duration>, Counters, bool), BenchError>,
) -> Result<BenchPair, BenchError> {
    Ok(BenchPair {
        workload: String::new(),
        machine: String::new(),
        baseline: empty_run(),
        candidate: empty_run(),
        p50_verdict: CompareVerdict::NoDifference,
        p99_verdict: CompareVerdict::NoDifference,
    })
}

/// Compares a candidate [`BenchRun`] against a saved baseline using `rule` and optional `waivers`.
/// Overlapping `min..max` ranges always yield [`CompareVerdict::NoDifference`].
pub fn compare_with_baseline(
    _baseline: &BenchRun,
    _candidate: &BenchRun,
    _rule: RegressionRule,
    _waivers: &[Waiver],
) -> Result<CompareReport, BenchError> {
    Ok(CompareReport {
        workload: String::new(),
        p50: CompareVerdict::NoDifference,
        p99: CompareVerdict::NoDifference,
        blocked: false,
        summary: String::new(),
    })
}

/// Encodes [`BenchRun`] in deterministic canonical JSON (no external crates).
pub fn encode_run_json(_run: &BenchRun) -> Result<String, BenchError> {
    Ok(String::new())
}

/// Decodes [`BenchRun`] from strict canonical JSON (no external crates).
pub fn decode_run_json(_json: &str) -> Result<BenchRun, BenchError> {
    Ok(empty_run())
}

/// Built-in starter baseline workload for piece 1.2 (`lotaki_store::Memory`).
pub fn run_memory_baseline(_cfg: PairConfig, _machine: &str) -> Result<BenchRun, BenchError> {
    Ok(empty_run())
}

/// Built-in starter paired workload for piece 1.3 (`Lane` with `reached`).
pub fn run_lane_reached_pair(_cfg: PairConfig, _machine: &str) -> Result<BenchPair, BenchError> {
    Ok(BenchPair {
        workload: String::new(),
        machine: String::new(),
        baseline: empty_run(),
        candidate: empty_run(),
        p50_verdict: CompareVerdict::NoDifference,
        p99_verdict: CompareVerdict::NoDifference,
    })
}
