//! Zero-dependency benchmark harness for interleaved A/B measurements and strict comparisons.

use crate::store::{Simple, records};
use lotaki_store::{
    Change, Expect, Kind, Lane, LaneOptions, Lsn, Memory, OsDisk, Save, Store, StoreError, Table,
    Transaction, Value,
};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Barrier,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

const MAX_JSON: usize = 1_048_576;
const MAX_STR: usize = 65_536;
const C_KEYS: &str = "bytes_read,bytes_written,cpu_ns,disk_bytes,open_ns,rss_bytes,thread_count,throughput_ops_per_sec";
const S_KEYS: &str = "p50_max_ns,p50_median_ns,p50_min_ns,p99_9_max_ns,p99_9_median_ns,p99_9_min_ns,p99_max_ns,p99_median_ns,p99_min_ns,rounds,sample_count";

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
        match self {
            Self::TooFewRounds { given } => write!(f, "too few rounds: {given} (min 5)"),
            Self::EmptySamples => f.write_str("no latency samples"),
            Self::CorrectnessFailed { workload } => write!(f, "correctness failed: {workload}"),
            Self::InvalidRule => f.write_str("max_ratio must be finite and >= 1.0"),
            Self::MalformedJson(msg) => write!(f, "malformed json: {msg}"),
            Self::MachineMismatch => f.write_str("machine mismatch"),
            Self::WorkloadMismatch => f.write_str("workload mismatch"),
        }
    }
}
impl Error for BenchError {}

fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}
fn bad(m: &str) -> BenchError {
    BenchError::MalformedJson(m.to_owned())
}
fn set<T>(s: &mut Option<T>, v: T) -> Result<(), BenchError> {
    if s.is_some() {
        return Err(bad("dup"));
    }
    *s = Some(v);
    Ok(())
}
fn req<T>(s: Option<T>) -> Result<T, BenchError> {
    s.ok_or_else(|| bad("missing"))
}
fn check_cfg(c: PairConfig) -> Result<(), BenchError> {
    if c.rounds < 5 {
        return Err(BenchError::TooFewRounds { given: c.rounds });
    }
    if c.measure_ops == 0 {
        return Err(BenchError::EmptySamples);
    }
    Ok(())
}
fn rank(s: &[u64], num: u128, den: u128) -> u64 {
    let i = usize::try_from((s.len() as u128).saturating_mul(num).div_ceil(den))
        .unwrap_or(s.len())
        .saturating_sub(1);
    s.get(i).copied().unwrap_or(0)
}
fn spread(v: &mut [u64]) -> (u64, u64, u64) {
    v.sort_unstable();
    let m = v.len() / 2;
    let hi = v.get(m).copied().unwrap_or(0);
    let med = if v.len() % 2 == 1 {
        hi
    } else {
        let lo = v.get(m.saturating_sub(1)).copied().unwrap_or(0);
        lo.saturating_add(hi.saturating_sub(lo) / 2)
    };
    (
        v.first().copied().unwrap_or(0),
        med,
        v.last().copied().unwrap_or(0),
    )
}

fn percentiles_nonempty(samples: &[Duration]) -> Percentiles {
    let mut s: Vec<u64> = samples.iter().copied().map(nanos).collect();
    s.sort_unstable();
    Percentiles {
        p50_ns: rank(&s, 50, 100),
        p99_ns: rank(&s, 99, 100),
        p99_9_ns: (s.len() >= 10_000).then(|| rank(&s, 999, 1_000)),
    }
}

/// Computes [`Percentiles`] from raw latency samples (sorted copy; no panics on empty input).
pub fn compute_percentiles(samples: &[Duration]) -> Result<Percentiles, BenchError> {
    if samples.is_empty() {
        return Err(BenchError::EmptySamples);
    }
    Ok(percentiles_nonempty(samples))
}

fn stats_of(
    rounds: &[Percentiles],
    sample_count: usize,
    p999: (Option<u64>, Option<u64>, Option<u64>),
) -> SampleStats {
    let p50 = spread(&mut rounds.iter().map(|r| r.p50_ns).collect::<Vec<_>>());
    let p99 = spread(&mut rounds.iter().map(|r| r.p99_ns).collect::<Vec<_>>());
    SampleStats {
        rounds: rounds.len(),
        sample_count,
        p50_median_ns: p50.1,
        p50_min_ns: p50.0,
        p50_max_ns: p50.2,
        p99_median_ns: p99.1,
        p99_min_ns: p99.0,
        p99_max_ns: p99.2,
        p99_9_median_ns: p999.0,
        p99_9_min_ns: p999.1,
        p99_9_max_ns: p999.2,
    }
}

fn p999_summary(ps: &[Percentiles], n: usize) -> Option<(Option<u64>, Option<u64>, Option<u64>)> {
    if n < 10_000 {
        return Some((None, None, None));
    }
    let mut xs: Vec<u64> = ps.iter().map(|r| r.p99_9_ns).collect::<Option<_>>()?;
    let (lo, md, hi) = spread(&mut xs);
    Some((Some(md), Some(lo), Some(hi)))
}

/// Aggregates per-round percentiles into median and `min..max` spread (`rounds >= 5`).
pub fn aggregate_rounds(
    rounds: &[Percentiles],
    sample_count: usize,
) -> Result<SampleStats, BenchError> {
    check_cfg(PairConfig {
        rounds: rounds.len(),
        warmup_ops: 0,
        measure_ops: sample_count,
    })?;
    let p999 = p999_summary(rounds, sample_count).ok_or(BenchError::EmptySamples)?;
    Ok(stats_of(rounds, sample_count, p999))
}

fn c_vals(c: &Counters) -> [Option<u64>; 8] {
    [
        c.bytes_read,
        c.bytes_written,
        c.cpu_ns,
        c.disk_bytes,
        c.open_ns,
        c.rss_bytes,
        c.thread_count,
        c.throughput_ops_per_sec,
    ]
}
fn c_from(v: [Option<u64>; 8]) -> Counters {
    Counters {
        bytes_read: v[0],
        bytes_written: v[1],
        cpu_ns: v[2],
        disk_bytes: v[3],
        open_ns: v[4],
        rss_bytes: v[5],
        thread_count: v[6],
        throughput_ops_per_sec: v[7],
    }
}
fn build_run(
    wl: &str,
    m: &str,
    label: &str,
    reason: &str,
    ps: &[Percentiles],
    cs: &[Counters],
    n: usize,
) -> BenchRun {
    let mut vals = [None; 8];
    for (i, dst) in vals.iter_mut().enumerate() {
        let mut xs: Vec<u64> = cs.iter().filter_map(|c| c_vals(c)[i]).collect();
        *dst = (!xs.is_empty()).then(|| spread(&mut xs).1);
    }
    let p999 = p999_summary(ps, n).unwrap_or((None, None, None));
    BenchRun {
        workload: wl.to_owned(),
        machine: m.to_owned(),
        label: label.to_owned(),
        git_rev: None,
        correct: true,
        reason: reason.to_owned(),
        stats: stats_of(ps, n, p999),
        counters: c_from(vals),
    }
}

/// Runs `baseline` and `candidate` taking turns (`A, B, A, B, ...`) for `cfg.rounds` rounds.
/// Returns [`BenchError::CorrectnessFailed`] if any correctness check returns `false`.
pub fn run_interleaved(
    workload: &str,
    machine: &str,
    cfg: PairConfig,
    reason: &str,
    baseline: &mut dyn FnMut() -> Result<(Vec<Duration>, Counters, bool), BenchError>,
    candidate: &mut dyn FnMut() -> Result<(Vec<Duration>, Counters, bool), BenchError>,
) -> Result<BenchPair, BenchError> {
    check_cfg(cfg)?;
    let (mut bp, mut cp, mut bc, mut cc) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let step = |f: &mut dyn FnMut() -> Result<(Vec<Duration>, Counters, bool), BenchError>| {
        let (s, c, ok) = f()?;
        if !ok {
            return Err(BenchError::CorrectnessFailed {
                workload: workload.to_owned(),
            });
        }
        if s.is_empty() {
            return Err(BenchError::EmptySamples);
        }
        if s.len() != cfg.measure_ops {
            return Err(BenchError::InvalidRule);
        }
        Ok((percentiles_nonempty(&s), c))
    };
    for _ in 0..cfg.rounds {
        let (p, c) = step(baseline)?;
        bp.push(p);
        bc.push(c);
        let (p, c) = step(candidate)?;
        cp.push(p);
        cc.push(c);
    }
    let b = build_run(
        workload,
        machine,
        "baseline",
        reason,
        &bp,
        &bc,
        cfg.measure_ops,
    );
    let c = build_run(
        workload,
        machine,
        "candidate",
        reason,
        &cp,
        &cc,
        cfg.measure_ops,
    );
    let (bs, cs) = (&b.stats, &c.stats);
    let p50_verdict = verdict(
        workload,
        "p50",
        (bs.p50_min_ns, bs.p50_median_ns, bs.p50_max_ns),
        (cs.p50_min_ns, cs.p50_median_ns, cs.p50_max_ns),
        1.05,
        &[],
    );
    let p99_verdict = verdict(
        workload,
        "p99",
        (bs.p99_min_ns, bs.p99_median_ns, bs.p99_max_ns),
        (cs.p99_min_ns, cs.p99_median_ns, cs.p99_max_ns),
        1.05,
        &[],
    );
    Ok(BenchPair {
        workload: workload.to_owned(),
        machine: machine.to_owned(),
        baseline: b,
        candidate: c,
        p50_verdict,
        p99_verdict,
    })
}

fn verdict(
    wl: &str,
    metric: &str,
    b: (u64, u64, u64),
    c: (u64, u64, u64),
    ratio: f64,
    waivers: &[Waiver],
) -> CompareVerdict {
    if c.0 <= b.2 && b.0 <= c.2 {
        return CompareVerdict::NoDifference;
    }
    if c.2 < b.0 {
        return CompareVerdict::Faster;
    }
    #[allow(
        clippy::float_cmp,
        reason = "exact integer comparisons for default 1.0 and 1.05 thresholds"
    )]
    let allowed = if ratio == 1.0 {
        c.1 <= b.1
    } else if ratio == 1.05 {
        u128::from(c.1) * 20 <= u128::from(b.1) * 21
    } else {
        #[allow(clippy::cast_precision_loss, reason = "general ratio uses f64")]
        let ok = b.1 != 0 && (c.1 as f64) <= (b.1 as f64) * ratio;
        ok
    };
    if allowed {
        return CompareVerdict::SlowerAllowed;
    }
    if waivers.iter().any(|w| {
        w.workload == wl
            && w.metric == metric
            && !w.reason.trim().is_empty()
            && !w.approved_by.trim().is_empty()
    }) {
        CompareVerdict::Waived
    } else {
        CompareVerdict::SlowerBlocked
    }
}

/// Compares a candidate [`BenchRun`] against a saved baseline using `rule` and optional `waivers`.
/// Overlapping `min..max` ranges always yield [`CompareVerdict::NoDifference`].
pub fn compare_with_baseline(
    baseline: &BenchRun,
    candidate: &BenchRun,
    rule: RegressionRule,
    waivers: &[Waiver],
) -> Result<CompareReport, BenchError> {
    if baseline.workload != candidate.workload {
        return Err(BenchError::WorkloadMismatch);
    }
    if baseline.machine != candidate.machine {
        return Err(BenchError::MachineMismatch);
    }
    if !rule.max_ratio.is_finite() || rule.max_ratio < 1.0 {
        return Err(BenchError::InvalidRule);
    }
    if !valid_stats(&baseline.stats)
        || !valid_stats(&candidate.stats)
        || baseline.stats.sample_count != candidate.stats.sample_count
    {
        return Err(BenchError::InvalidRule);
    }
    let (wl, bs, cs) = (baseline.workload.clone(), &baseline.stats, &candidate.stats);
    let (p50, p99) = if !baseline.correct || !candidate.correct {
        (
            CompareVerdict::InvalidCorrectness,
            CompareVerdict::InvalidCorrectness,
        )
    } else {
        let v = |m, b, c| verdict(&wl, m, b, c, rule.max_ratio, waivers);
        (
            v(
                "p50",
                (bs.p50_min_ns, bs.p50_median_ns, bs.p50_max_ns),
                (cs.p50_min_ns, cs.p50_median_ns, cs.p50_max_ns),
            ),
            v(
                "p99",
                (bs.p99_min_ns, bs.p99_median_ns, bs.p99_max_ns),
                (cs.p99_min_ns, cs.p99_median_ns, cs.p99_max_ns),
            ),
        )
    };
    let blocked = matches!(
        p50,
        CompareVerdict::SlowerBlocked | CompareVerdict::InvalidCorrectness
    ) || matches!(
        p99,
        CompareVerdict::SlowerBlocked | CompareVerdict::InvalidCorrectness
    );
    let summary = format!("{wl}: p50={p50:?} p99={p99:?}");
    Ok(CompareReport {
        workload: wl,
        p50,
        p99,
        blocked,
        summary,
    })
}

fn valid_stats(s: &SampleStats) -> bool {
    s.rounds >= 5
        && s.sample_count > 0
        && s.p50_min_ns <= s.p50_median_ns
        && s.p50_median_ns <= s.p50_max_ns
        && s.p99_min_ns <= s.p99_median_ns
        && s.p99_median_ns <= s.p99_max_ns
        && match (
            s.sample_count >= 10_000,
            s.p99_9_min_ns,
            s.p99_9_median_ns,
            s.p99_9_max_ns,
        ) {
            (true, Some(lo), Some(md), Some(hi)) => lo <= md && md <= hi,
            (false, None, None, None) => true,
            _ => false,
        }
}

fn push_str(out: &mut String, text: &str) -> Result<(), BenchError> {
    out.push('"');
    let (mut raw, mut buf) = (0usize, [0u8; 4]);
    for ch in text.chars() {
        let ctrl;
        let part = match ch {
            '"' => "\\\"",
            '\\' => "\\\\",
            '\x08' => "\\b",
            '\x0c' => "\\f",
            '\n' => "\\n",
            '\r' => "\\r",
            '\t' => "\\t",
            c if (c as u32) < 0x20 => {
                ctrl = format!("\\u{:04x}", c as u32);
                ctrl.as_str()
            }
            c => c.encode_utf8(&mut buf),
        };
        raw = raw.saturating_add(part.len());
        if raw > MAX_STR {
            return Err(bad("long str"));
        }
        out.push_str(part);
    }
    out.push('"');
    Ok(())
}

fn push_map(out: &mut String, keys: &str, vals: &[Option<u64>]) {
    out.push('{');
    for (i, (k, v)) in keys.split(',').zip(vals).enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "\"{k}\":{}",
            v.map_or_else(|| "null".to_owned(), |n| n.to_string())
        ));
    }
    out.push('}');
}

/// Encodes [`BenchRun`] in deterministic canonical JSON (no external crates).
pub fn encode_run_json(run: &BenchRun) -> Result<String, BenchError> {
    if !valid_stats(&run.stats) {
        return Err(bad("stats"));
    }
    let s = &run.stats;
    let ss = [
        Some(s.p50_max_ns),
        Some(s.p50_median_ns),
        Some(s.p50_min_ns),
        s.p99_9_max_ns,
        s.p99_9_median_ns,
        s.p99_9_min_ns,
        Some(s.p99_max_ns),
        Some(s.p99_median_ns),
        Some(s.p99_min_ns),
        Some(s.rounds as u64),
        Some(s.sample_count as u64),
    ];
    let mut out = format!("{{\"correct\":{},\"counters\":", run.correct);
    push_map(&mut out, C_KEYS, &c_vals(&run.counters));
    out.push_str(",\"git_rev\":");
    match &run.git_rev {
        Some(r) => push_str(&mut out, r)?,
        None => out.push_str("null"),
    }
    for (k, v) in [
        ("label", &run.label),
        ("machine", &run.machine),
        ("reason", &run.reason),
    ] {
        out.push_str(&format!(",\"{k}\":"));
        push_str(&mut out, v)?;
    }
    out.push_str(",\"stats\":");
    push_map(&mut out, S_KEYS, &ss);
    out.push_str(",\"workload\":");
    push_str(&mut out, &run.workload)?;
    out.push('}');
    Ok(out)
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}
impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn next(&mut self) -> Result<u8, BenchError> {
        let b = self.peek().ok_or_else(|| bad("eof"))?;
        self.pos = self.pos.saturating_add(1);
        Ok(b)
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos = self.pos.saturating_add(1);
        }
    }
    fn eat(&mut self, lit: &[u8]) -> bool {
        let ok = self.bytes.get(self.pos..).unwrap_or(&[]).starts_with(lit);
        if ok {
            self.pos = self.pos.saturating_add(lit.len());
        }
        ok
    }
    fn expect(&mut self, want: u8) -> Result<(), BenchError> {
        (self.next()? == want)
            .then_some(())
            .ok_or_else(|| bad("tok"))
    }
    fn hex4(&mut self) -> Result<u16, BenchError> {
        (0..4).try_fold(0u16, |v, _| {
            let d = match self.next().unwrap_or(0) {
                b @ b'0'..=b'9' => u16::from(b - b'0'),
                b @ b'a'..=b'f' => u16::from(b - b'a') + 10,
                b @ b'A'..=b'F' => u16::from(b - b'A') + 10,
                _ => return Err(bad("hex")),
            };
            Ok((v << 4) | d)
        })
    }
    fn esc(&mut self) -> Result<char, BenchError> {
        Ok(match self.next().unwrap_or(0) {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\x08',
            b'f' => '\x0c',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let c = self.hex4()?;
                let sc = match c {
                    0xD800..=0xDBFF if self.eat(b"\\u") => {
                        let lo = self.hex4().unwrap_or(0);
                        if !(0xDC00..=0xDFFF).contains(&lo) {
                            return Err(bad("low"));
                        }
                        0x1_0000 + (u32::from(c - 0xD800) << 10) + u32::from(lo - 0xDC00)
                    }
                    0xD800..=0xDFFF => return Err(bad("surr")),
                    _ => u32::from(c),
                };
                // Non-surrogate BMP values and paired surrogates always form valid Unicode scalars.
                char::from_u32(sc).unwrap_or(char::REPLACEMENT_CHARACTER)
            }
            _ => return Err(bad("esc")),
        })
    }
    fn str(&mut self) -> Result<String, BenchError> {
        self.expect(b'"')?;
        let (start, mut out) = (self.pos, String::new());
        loop {
            let ch = match self.peek().unwrap_or(0) {
                b'"' => {
                    self.pos = self.pos.saturating_add(1);
                    return Ok(out);
                }
                b'\\' => {
                    self.pos = self.pos.saturating_add(1);
                    self.esc()?
                }
                0..=0x1F => return Err(bad("ctrl")),
                _ => {
                    // `self.src` is valid UTF-8 and `self.pos < self.bytes.len()` on a char boundary.
                    let c = self
                        .src
                        .get(self.pos..)
                        .and_then(|s| s.chars().next())
                        .unwrap_or('\0');
                    self.pos = self.pos.saturating_add(c.len_utf8());
                    c
                }
            };
            // Decoded UTF-8 length never exceeds raw JSON length (escapes shrink or preserve bytes).
            if self.pos.saturating_sub(start) > MAX_STR {
                return Err(bad("long str"));
            }
            out.push(ch);
        }
    }
    fn u64(&mut self) -> Result<u64, BenchError> {
        let f = self.next().unwrap_or(0);
        if !f.is_ascii_digit() || (f == b'0' && self.peek().is_some_and(|b| b.is_ascii_digit())) {
            return Err(bad("u64"));
        }
        let mut v = u64::from(f - b'0');
        while let Some(b) = self.peek().filter(u8::is_ascii_digit) {
            self.pos = self.pos.saturating_add(1);
            v = v
                .checked_mul(10)
                .and_then(|x| x.checked_add(u64::from(b - b'0')))
                .ok_or_else(|| bad("ovf"))?;
        }
        (!matches!(self.peek(), Some(b'.' | b'e' | b'E')))
            .then_some(v)
            .ok_or_else(|| bad("num"))
    }
    fn obj(
        &mut self,
        mut kv: impl FnMut(&mut Self, &str) -> Result<(), BenchError>,
    ) -> Result<(), BenchError> {
        let mut need = b'{';
        let mut key = String::new();
        loop {
            self.ws();
            if need == b',' && self.eat(b"}") {
                return Ok(());
            }
            self.expect(need)?;
            self.ws();
            if need == b':' {
                kv(self, &key)?;
                need = b',';
            } else {
                key = self.str()?;
                need = b':';
            }
        }
    }
    #[allow(
        clippy::option_option,
        reason = "outer Option tracks presence; inner holds nullable field"
    )]
    fn fields<const N: usize>(
        &mut self,
        keys: &str,
        nul: fn(usize) -> bool,
    ) -> Result<[Option<u64>; N], BenchError> {
        let mut seen: [Option<Option<u64>>; N] = [None; N];
        self.obj(|p, k| {
            let i = keys
                .split(',')
                .position(|x| x == k)
                .ok_or_else(|| bad("key"))?;
            let v = if nul(i) && p.eat(b"null") {
                None
            } else {
                Some(p.u64()?)
            };
            set(&mut seen[i], v)
        })?;
        let mut out = [None; N];
        for (d, s) in out.iter_mut().zip(seen) {
            *d = req(s)?;
        }
        Ok(out)
    }
}

/// Decodes [`BenchRun`] from strict canonical JSON (no external crates).
pub fn decode_run_json(json: &str) -> Result<BenchRun, BenchError> {
    if json.len() > MAX_JSON {
        return Err(bad("len"));
    }
    let mut p = Parser {
        src: json,
        bytes: json.as_bytes(),
        pos: 0,
    };
    let (mut correct, mut counters, mut git_rev, mut stats) = (None, None, None, None);
    let mut strs: [Option<String>; 4] = [None, None, None, None];
    p.obj(|p, k| match k {
        "correct" => {
            let v = if p.eat(b"true") {
                true
            } else if p.eat(b"false") {
                false
            } else {
                return Err(bad("bool"));
            };
            set(&mut correct, v)
        }
        "counters" => {
            let v = c_from(p.fields(C_KEYS, |_| true)?);
            set(&mut counters, v)
        }
        "stats" => {
            let f = p.fields::<11>(S_KEYS, |i| (3..6).contains(&i))?;
            let s = SampleStats {
                p50_max_ns: f[0].unwrap_or(0),
                p50_median_ns: f[1].unwrap_or(0),
                p50_min_ns: f[2].unwrap_or(0),
                p99_9_max_ns: f[3],
                p99_9_median_ns: f[4],
                p99_9_min_ns: f[5],
                p99_max_ns: f[6].unwrap_or(0),
                p99_median_ns: f[7].unwrap_or(0),
                p99_min_ns: f[8].unwrap_or(0),
                rounds: usize::try_from(f[9].unwrap_or(0)).unwrap_or(usize::MAX),
                sample_count: usize::try_from(f[10].unwrap_or(0)).unwrap_or(usize::MAX),
            };
            if !valid_stats(&s) {
                return Err(bad("stats"));
            }
            set(&mut stats, s)
        }
        _ => {
            if k == "git_rev" && p.eat(b"null") {
                set(&mut git_rev, None)
            } else {
                let i = ["git_rev", "label", "machine", "reason", "workload"]
                    .iter()
                    .position(|&x| x == k)
                    .ok_or_else(|| bad("key"))?;
                let v = p.str()?;
                if i == 0 {
                    set(&mut git_rev, Some(v))
                } else {
                    set(&mut strs[i - 1], v)
                }
            }
        }
    })?;
    p.ws();
    if p.pos != p.bytes.len() {
        return Err(bad("trail"));
    }
    let [label, machine, reason, workload] = strs;
    Ok(BenchRun {
        correct: req(correct)?,
        counters: req(counters)?,
        git_rev: req(git_rev)?,
        label: req(label)?,
        machine: req(machine)?,
        reason: req(reason)?,
        stats: req(stats)?,
        workload: req(workload)?,
    })
}

fn make_tx(lsn: Lsn, key: &[u8], payload: &[u8]) -> (Transaction, u64) {
    let changes = vec![Change::Put {
        table: Table::Row,
        key: key.to_vec(),
        expect: Expect::Absent,
        value: Value {
            kind: Kind::Ordinary,
            lsn,
            older: None,
            contents: payload.to_vec(),
        },
    }];
    let recs = records(&[1], &changes);
    let bytes = (key.len() as u64).saturating_add(recs.len() as u64);
    (
        Transaction {
            lsn,
            tenants: vec![1],
            records: recs,
            changes,
        },
        bytes,
    )
}

fn run_ops(
    store: &dyn Store,
    cfg: PairConfig,
    scan: bool,
    open_ns: u64,
    disk_bytes: u64,
) -> (Vec<Duration>, Counters, bool) {
    let payload = [0x5Au8; 64];
    let step = |idx: usize, do_scan: bool| {
        let key = format!("k{idx:08}").into_bytes();
        let (tx, w) = make_tx(store.next(), &key, &payload);
        store.write(&[tx], Save::Disk).expect("bench write");
        let view = store.view().expect("bench view");
        let got = view.get(Table::Row, &key).expect("bench get");
        let (mut ok, mut r) = (
            got.as_ref().is_some_and(|v| v.contents == payload),
            got.map_or(0, |v| v.contents.len() as u64),
        );
        if do_scan {
            let mut seen = 0usize;
            view.scan(Table::Row, &key, None, false, &mut |k, v| {
                r = r.saturating_add(v.contents.len() as u64);
                ok &= k == key.as_slice();
                seen += 1;
                ControlFlow::Break(())
            })
            .expect("bench scan");
            ok &= seen == 1;
        }
        (w, r, ok)
    };
    for i in 0..cfg.warmup_ops {
        let _ = step(i, false);
    }
    let (mut samples, mut bw, mut br, mut ok, t0) = (
        Vec::with_capacity(cfg.measure_ops),
        0u64,
        0u64,
        true,
        Instant::now(),
    );
    for i in 0..cfg.measure_ops {
        let s0 = Instant::now();
        let (w, r, s_ok) = step(cfg.warmup_ops.saturating_add(i), scan);
        samples.push(s0.elapsed());
        bw = bw.saturating_add(w);
        br = br.saturating_add(r);
        ok &= s_ok;
    }
    let ops = u64::try_from(
        (cfg.measure_ops as u128).saturating_mul(1_000_000_000) / t0.elapsed().as_nanos().max(1),
    )
    .unwrap_or(u64::MAX);
    (
        samples,
        Counters {
            throughput_ops_per_sec: Some(ops),
            cpu_ns: None,
            bytes_written: Some(bw),
            bytes_read: Some(br),
            rss_bytes: None,
            thread_count: Some(1),
            disk_bytes: Some(disk_bytes),
            open_ns: Some(open_ns),
        },
        ok,
    )
}

/// Built-in starter baseline workload for piece 1.2 (`lotaki_store::Memory`).
pub fn run_memory_baseline(cfg: PairConfig, machine: &str) -> Result<BenchRun, BenchError> {
    check_cfg(cfg)?;
    let (mut pcts, mut cnts) = (
        Vec::with_capacity(cfg.rounds),
        Vec::with_capacity(cfg.rounds),
    );
    for _ in 0..cfg.rounds {
        let t0 = Instant::now();
        let store = Memory::new();
        let (s, c, ok) = run_ops(&store, cfg, true, nanos(t0.elapsed()), 0);
        assert!(ok, "memory baseline correctness failed");
        pcts.push(percentiles_nonempty(&s));
        cnts.push(c);
    }
    Ok(build_run(
        "memory_write_scan",
        machine,
        "baseline",
        "piece 1.2 Memory write and scan baseline",
        &pcts,
        &cnts,
        cfg.measure_ops,
    ))
}

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = env::temp_dir().join(format!(
            "lotaki-bench-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dir_bytes(path: &Path) -> u64 {
    fs::read_dir(path)
        .expect("read dir")
        .map(|e| {
            let e = e.expect("dir entry");
            let m = e.metadata().expect("entry meta");
            if m.is_dir() {
                dir_bytes(&e.path())
            } else {
                m.len()
            }
        })
        .fold(0u64, u64::saturating_add)
}

fn lane_opts(lane_id: u32, reach_interval: Duration) -> LaneOptions {
    LaneOptions {
        db_id: [0x15; 16],
        lane_id,
        reach_interval,
        spare_bytes: 0,
        ..LaneOptions::default()
    }
}

fn create_lane(path: PathBuf, lane_id: u32, reach_interval: Duration) -> Arc<Lane> {
    let opts = lane_opts(lane_id, reach_interval);
    Lane::create(path, opts, Arc::new(OsDisk::new()), Arc::new(Simple)).expect("create lane")
}

fn par_lanes(base: &Path, interval: Duration, open: bool) -> Vec<Arc<Lane>> {
    let groups: Vec<Vec<Arc<Lane>>> = thread::scope(|scope| {
        let handles: Vec<_> = (0..8u32)
            .map(|group| {
                scope.spawn(move || {
                    (0..8u32)
                        .map(|offset| {
                            let id = group * 8 + offset;
                            let path = base.join(format!("l{id:02}"));
                            if open {
                                Lane::open(
                                    path,
                                    lane_opts(id, interval),
                                    Arc::new(OsDisk::new()),
                                    Arc::new(Simple),
                                )
                                .expect("open lane")
                            } else {
                                create_lane(path, id, interval)
                            }
                        })
                        .collect()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("join lane worker"))
            .collect()
    });
    groups.into_iter().flatten().collect()
}

fn close_lanes(mut lanes: Vec<Arc<Lane>>) {
    let mut chunks = Vec::with_capacity(8);
    while !lanes.is_empty() {
        let at = lanes.len().saturating_sub(8);
        chunks.push(lanes.split_off(at));
    }
    thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|batch| {
                scope.spawn(move || {
                    for lane in batch {
                        lane.close().expect("close open lane");
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().expect("join close worker");
        }
    });
}

fn measure_64_side(tag: &str, interval: Duration, dst: &mut Counters) {
    let dir = TempDir::new(tag);
    let lane = create_lane(dir.0.join("w64"), 0, interval);
    let barrier = Arc::new(Barrier::new(64));
    let handles: Vec<_> = (0..64usize)
        .map(|tid| {
            let lane = Arc::clone(&lane);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                let (key, payload) = (format!("t{tid:04}").into_bytes(), [0x3Cu8; 32]);
                barrier.wait();
                loop {
                    let (tx, w) = make_tx(lane.next(), &key, &payload);
                    match lane.write(&[tx], Save::Disk) {
                        Ok(()) => return w,
                        Err(e) => assert!(
                            matches!(e, StoreError::OutOfOrder { .. }),
                            "64-writer failed: {e}"
                        ),
                    }
                }
            })
        })
        .collect();
    let written = handles
        .into_iter()
        .map(|h| h.join().expect("join writer"))
        .fold(0u64, u64::saturating_add);
    lane.close().expect("close w64");
    let lanes_dir = dir.0.join("lanes");
    fs::create_dir_all(&lanes_dir).expect("create lanes dir");
    close_lanes(par_lanes(&lanes_dir, interval, false));
    let t0 = Instant::now();
    let reopened = par_lanes(&lanes_dir, interval, true);
    let open_ns = nanos(t0.elapsed());
    close_lanes(reopened);
    dst.bytes_written = Some(written);
    dst.disk_bytes = Some(dir_bytes(&lanes_dir));
    dst.open_ns = Some(open_ns);
    dst.thread_count = Some(64);
}

/// Built-in starter paired workload for piece 1.3 (`Lane` with `reached`).
pub fn run_lane_reached_pair(cfg: PairConfig, machine: &str) -> Result<BenchPair, BenchError> {
    let (bi, ci) = (Duration::from_secs(3600), Duration::from_secs(1));
    let side = |tag, interval| {
        let dir = TempDir::new(tag);
        let t0 = Instant::now();
        let lane = create_lane(dir.0.join("lane"), 0, interval);
        let (s, mut c, ok) = run_ops(lane.as_ref(), cfg, false, nanos(t0.elapsed()), 0);
        lane.close().expect("close lane");
        c.disk_bytes = Some(dir_bytes(&dir.0));
        Ok((s, c, ok))
    };
    let mut pair = run_interleaved(
        "lane_reached_1s",
        machine,
        cfg,
        "1w interleaved stats/throughput/bytes_read; 64w logical bytes_written; 64-lane Lane::open open_ns/disk_bytes/thread_count=64; reached 3600s vs 1s; cpu/rss unmeasured",
        &mut || side("base", bi),
        &mut || side("cand", ci),
    )?;
    measure_64_side("base64", bi, &mut pair.baseline.counters);
    measure_64_side("cand64", ci, &mut pair.candidate.counters);
    Ok(pair)
}
