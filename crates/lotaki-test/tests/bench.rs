//! Behavioral tests for `lotaki_test::bench` (piece 1.5).

use lotaki_test::bench::{
    BenchError, BenchRun, CompareVerdict, Counters, PairConfig, Percentiles, RegressionRule,
    SampleStats, Waiver, aggregate_rounds, compare_with_baseline, compute_percentiles,
    decode_run_json, encode_run_json, run_interleaved, run_lane_reached_pair, run_memory_baseline,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::error::Error;
use std::time::Duration;

fn durations_from_ns(values: &[u64]) -> Vec<Duration> {
    values.iter().copied().map(Duration::from_nanos).collect()
}

fn make_stats(
    p50: (u64, u64, u64),
    p99: (u64, u64, u64),
    p99_9: Option<(u64, u64, u64)>,
    sample_count: usize,
) -> SampleStats {
    SampleStats {
        rounds: 5,
        sample_count,
        p50_min_ns: p50.0,
        p50_median_ns: p50.1,
        p50_max_ns: p50.2,
        p99_min_ns: p99.0,
        p99_median_ns: p99.1,
        p99_max_ns: p99.2,
        p99_9_min_ns: p99_9.map(|v| v.0),
        p99_9_median_ns: p99_9.map(|v| v.1),
        p99_9_max_ns: p99_9.map(|v| v.2),
    }
}

fn make_run(
    workload: &str,
    machine: &str,
    label: &str,
    correct: bool,
    stats: SampleStats,
) -> BenchRun {
    BenchRun {
        workload: workload.to_owned(),
        machine: machine.to_owned(),
        label: label.to_owned(),
        git_rev: Some("deadbeef".to_owned()),
        correct,
        reason: "unit test".to_owned(),
        stats,
        counters: Counters::default(),
    }
}

fn all_some_counters() -> Counters {
    Counters {
        throughput_ops_per_sec: Some(12_345),
        cpu_ns: Some(99_000),
        bytes_written: Some(4_096),
        bytes_read: Some(8_192),
        rss_bytes: Some(1_048_576),
        thread_count: Some(64),
        disk_bytes: Some(16_384),
        open_ns: Some(250_000),
    }
}

fn full_valid_run() -> BenchRun {
    BenchRun {
        workload: "wl-full".to_owned(),
        machine: "linux-box-1".to_owned(),
        label: "baseline".to_owned(),
        git_rev: Some("0123456789abcdef".to_owned()),
        correct: true,
        reason: "baseline capture".to_owned(),
        stats: make_stats(
            (10, 20, 30),
            (100, 200, 300),
            Some((1_000, 2_000, 3_000)),
            10_000,
        ),
        counters: all_some_counters(),
    }
}

const CANONICAL_FULL_JSON: &str = concat!(
    r#"{"correct":true,"counters":{"bytes_read":8192,"bytes_written":4096,"#,
    r#""cpu_ns":99000,"disk_bytes":16384,"open_ns":250000,"rss_bytes":1048576,"#,
    r#""thread_count":64,"throughput_ops_per_sec":12345},"git_rev":"0123456789abcdef","#,
    r#""label":"baseline","machine":"linux-box-1","reason":"baseline capture","#,
    r#""stats":{"p50_max_ns":30,"p50_median_ns":20,"p50_min_ns":10,"p99_9_max_ns":3000,"#,
    r#""p99_9_median_ns":2000,"p99_9_min_ns":1000,"p99_max_ns":300,"p99_median_ns":200,"#,
    r#""p99_min_ns":100,"rounds":5,"sample_count":10000},"workload":"wl-full"}"#,
);

fn assert_malformed(input: &str, context: &str) {
    let result = decode_run_json(input);
    assert!(
        matches!(result, Err(BenchError::MalformedJson(_))),
        "expected MalformedJson for {context}, got {result:?}"
    );
}

fn assert_mutated_malformed(from: &str, to: &str, context: &str) {
    let mutated = CANONICAL_FULL_JSON.replace(from, to);
    assert_ne!(
        mutated, CANONICAL_FULL_JSON,
        "mutation had no effect for {context}"
    );
    assert_malformed(&mutated, context);
}

/// Minimal object-key reader to verify sorted key order without depending on encoder internals.
fn read_json_object_keys(input: &str) -> Vec<(String, String)> {
    let mut chars = input.char_indices().peekable();
    let skip_ws = |it: &mut std::iter::Peekable<std::str::CharIndices<'_>>| {
        while matches!(it.peek(), Some((_, ' ' | '\t' | '\n' | '\r'))) {
            it.next();
        }
    };
    let read_str = |it: &mut std::iter::Peekable<std::str::CharIndices<'_>>| -> String {
        let mut out = String::new();
        assert_eq!(it.next().map(|(_, c)| c), Some('"'));
        while let Some((_, ch)) = it.next() {
            if ch == '\\' {
                out.push('\\');
                if let Some((_, esc)) = it.next() {
                    out.push(esc);
                }
            } else if ch == '"' {
                return out;
            } else {
                out.push(ch);
            }
        }
        panic!("unterminated string in JSON test output");
    };

    skip_ws(&mut chars);
    assert_eq!(chars.next().map(|(_, c)| c), Some('{'));
    let mut entries = Vec::new();
    loop {
        skip_ws(&mut chars);
        if matches!(chars.peek(), Some((_, '}'))) {
            chars.next();
            break;
        }
        let key = read_str(&mut chars);
        skip_ws(&mut chars);
        assert_eq!(chars.next().map(|(_, c)| c), Some(':'));
        skip_ws(&mut chars);
        let start = chars.peek().map_or(input.len(), |&(i, _)| i);
        let mut depth = 0usize;
        let mut in_str = false;
        let mut escaped = false;
        let mut end = input.len();
        while let Some(&(idx, ch)) = chars.peek() {
            if in_str {
                chars.next();
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_str = false;
                }
                continue;
            }
            match ch {
                '"' => {
                    in_str = true;
                    chars.next();
                }
                '{' | '[' => {
                    depth += 1;
                    chars.next();
                }
                '}' | ']' if depth > 0 => {
                    depth -= 1;
                    chars.next();
                }
                ',' | '}' if depth == 0 => {
                    end = idx;
                    break;
                }
                _ => {
                    chars.next();
                }
            }
        }
        let raw_val = input[start..end].to_owned();
        entries.push((key, raw_val));
        skip_ws(&mut chars);
        match chars.next().map(|(_, c)| c) {
            Some(',') => {}
            Some('}') => break,
            other => panic!("unexpected delimiter in test JSON: {other:?}"),
        }
    }
    entries
}

#[test]
fn bench_error_display_and_error_trait() {
    let errors = [
        BenchError::TooFewRounds { given: 3 },
        BenchError::EmptySamples,
        BenchError::CorrectnessFailed {
            workload: "wl-check".to_owned(),
        },
        BenchError::InvalidRule,
        BenchError::MalformedJson("bad token".to_owned()),
        BenchError::MachineMismatch,
        BenchError::WorkloadMismatch,
    ];
    let mut messages = BTreeSet::new();
    for err in &errors {
        let dyn_err: &dyn Error = err;
        let rendered = format!("{err}");
        assert!(
            !rendered.is_empty(),
            "Display must be non-empty for {err:?}"
        );
        assert_eq!(rendered, dyn_err.to_string());
        assert!(
            messages.insert(rendered),
            "expected distinct Display text for {err:?}"
        );
    }
}

#[test]
fn compute_percentiles_rejects_empty_slice() {
    assert_eq!(compute_percentiles(&[]), Err(BenchError::EmptySamples));
}

#[test]
fn compute_percentiles_single_sample() {
    let samples = durations_from_ns(&[42]);
    assert_eq!(
        compute_percentiles(&samples),
        Ok(Percentiles {
            p50_ns: 42,
            p99_ns: 42,
            p99_9_ns: None,
        })
    );
}

#[test]
fn compute_percentiles_unsorted_matches_sorted_and_nearest_rank_small() {
    let unsorted_5 = durations_from_ns(&[50, 10, 40, 20, 30]);
    let sorted_5 = durations_from_ns(&[10, 20, 30, 40, 50]);
    let expected_5 = Percentiles {
        p50_ns: 30,
        p99_ns: 50,
        p99_9_ns: None,
    };
    assert_eq!(compute_percentiles(&unsorted_5), Ok(expected_5));
    assert_eq!(compute_percentiles(&sorted_5), Ok(expected_5));

    let unsorted_4 = durations_from_ns(&[40, 10, 30, 20]);
    assert_eq!(
        compute_percentiles(&unsorted_4),
        Ok(Percentiles {
            p50_ns: 20,
            p99_ns: 40,
            p99_9_ns: None,
        })
    );
}

#[test]
fn compute_percentiles_n_100_and_101() {
    let mut s100: Vec<Duration> = (1..=100).map(Duration::from_nanos).collect();
    s100.reverse();
    assert_eq!(
        compute_percentiles(&s100),
        Ok(Percentiles {
            p50_ns: 50,
            p99_ns: 99,
            p99_9_ns: None,
        })
    );

    let mut s101: Vec<Duration> = (1..=101).map(Duration::from_nanos).collect();
    s101.reverse();
    assert_eq!(
        compute_percentiles(&s101),
        Ok(Percentiles {
            p50_ns: 51,
            p99_ns: 100,
            p99_9_ns: None,
        })
    );
}

#[test]
fn compute_percentiles_p99_9_threshold() {
    let mut s9999: Vec<Duration> = (1..=9_999).map(Duration::from_nanos).collect();
    s9999.reverse();
    assert_eq!(
        compute_percentiles(&s9999),
        Ok(Percentiles {
            p50_ns: 5_000,
            p99_ns: 9_900,
            p99_9_ns: None,
        })
    );

    let mut s10000: Vec<Duration> = (1..=10_000).map(Duration::from_nanos).collect();
    s10000.reverse();
    let p10000 = compute_percentiles(&s10000);
    assert_eq!(
        p10000,
        Ok(Percentiles {
            p50_ns: 5_000,
            p99_ns: 9_900,
            p99_9_ns: Some(9_990),
        })
    );

    let mut s10001: Vec<Duration> = (1..=10_001).map(Duration::from_nanos).collect();
    s10001.reverse();
    assert_eq!(
        compute_percentiles(&s10001),
        Ok(Percentiles {
            p50_ns: 5_001,
            p99_ns: 9_901,
            p99_9_ns: Some(9_991),
        })
    );
}

#[test]
fn compute_percentiles_saturates_duration_above_u64_max() {
    let just_over = Duration::from_secs(u64::MAX / 1_000_000_000 + 2);
    assert_eq!(
        compute_percentiles(&[just_over, Duration::MAX]),
        Ok(Percentiles {
            p50_ns: u64::MAX,
            p99_ns: u64::MAX,
            p99_9_ns: None,
        })
    );
    assert_eq!(
        compute_percentiles(&[Duration::MAX, Duration::from_nanos(10)]),
        Ok(Percentiles {
            p50_ns: 10,
            p99_ns: u64::MAX,
            p99_9_ns: None,
        })
    );
}

#[test]
fn aggregate_rounds_rejects_fewer_than_five_rounds_and_zero_samples() {
    let one = Percentiles {
        p50_ns: 10,
        p99_ns: 20,
        p99_9_ns: None,
    };
    assert_eq!(
        aggregate_rounds(&[], 10),
        Err(BenchError::TooFewRounds { given: 0 })
    );
    assert_eq!(
        aggregate_rounds(&[one; 4], 10),
        Err(BenchError::TooFewRounds { given: 4 })
    );
    assert_eq!(
        aggregate_rounds(&[one; 5], 0),
        Err(BenchError::EmptySamples)
    );
}

#[test]
fn aggregate_rounds_odd_count_unsorted_and_drops_p99_9_below_10000() {
    let rounds = [
        Percentiles {
            p50_ns: 50,
            p99_ns: 200,
            p99_9_ns: Some(900),
        },
        Percentiles {
            p50_ns: 10,
            p99_ns: 500,
            p99_9_ns: Some(800),
        },
        Percentiles {
            p50_ns: 40,
            p99_ns: 100,
            p99_9_ns: Some(700),
        },
        Percentiles {
            p50_ns: 20,
            p99_ns: 400,
            p99_9_ns: Some(600),
        },
        Percentiles {
            p50_ns: 30,
            p99_ns: 300,
            p99_9_ns: Some(500),
        },
    ];
    assert_eq!(
        aggregate_rounds(&rounds, 9_999),
        Ok(SampleStats {
            rounds: 5,
            sample_count: 9_999,
            p50_median_ns: 30,
            p50_min_ns: 10,
            p50_max_ns: 50,
            p99_median_ns: 300,
            p99_min_ns: 100,
            p99_max_ns: 500,
            p99_9_median_ns: None,
            p99_9_min_ns: None,
            p99_9_max_ns: None,
        })
    );
}

#[test]
fn aggregate_rounds_even_count_floor_median_and_no_overflow() {
    let rounds = [
        Percentiles {
            p50_ns: 60,
            p99_ns: 100,
            p99_9_ns: None,
        },
        Percentiles {
            p50_ns: 10,
            p99_ns: 1,
            p99_9_ns: None,
        },
        Percentiles {
            p50_ns: 50,
            p99_ns: 11,
            p99_9_ns: None,
        },
        Percentiles {
            p50_ns: 20,
            p99_ns: 10,
            p99_9_ns: None,
        },
        Percentiles {
            p50_ns: 40,
            p99_ns: 2,
            p99_9_ns: None,
        },
        Percentiles {
            p50_ns: 30,
            p99_ns: 99,
            p99_9_ns: None,
        },
    ];
    assert_eq!(
        aggregate_rounds(&rounds, 64),
        Ok(SampleStats {
            rounds: 6,
            sample_count: 64,
            p50_median_ns: 35,
            p50_min_ns: 10,
            p50_max_ns: 60,
            p99_median_ns: 10,
            p99_min_ns: 1,
            p99_max_ns: 100,
            p99_9_median_ns: None,
            p99_9_min_ns: None,
            p99_9_max_ns: None,
        })
    );

    let hi = u64::MAX;
    let hi_rounds = [
        Percentiles {
            p50_ns: hi,
            p99_ns: hi,
            p99_9_ns: Some(hi),
        },
        Percentiles {
            p50_ns: hi - 4,
            p99_ns: hi - 4,
            p99_9_ns: Some(hi - 4),
        },
        Percentiles {
            p50_ns: hi - 2,
            p99_ns: hi - 2,
            p99_9_ns: Some(hi - 2),
        },
        Percentiles {
            p50_ns: hi - 6,
            p99_ns: hi - 3,
            p99_9_ns: Some(hi - 1),
        },
        Percentiles {
            p50_ns: hi - 4,
            p99_ns: hi - 1,
            p99_9_ns: Some(hi),
        },
        Percentiles {
            p50_ns: hi,
            p99_ns: hi,
            p99_9_ns: Some(hi),
        },
    ];
    assert_eq!(
        aggregate_rounds(&hi_rounds, 10_000),
        Ok(SampleStats {
            rounds: 6,
            sample_count: 10_000,
            p50_median_ns: hi - 3,
            p50_min_ns: hi - 6,
            p50_max_ns: hi,
            p99_median_ns: hi - 2,
            p99_min_ns: hi - 4,
            p99_max_ns: hi,
            p99_9_median_ns: Some(hi - 1),
            p99_9_min_ns: Some(hi - 4),
            p99_9_max_ns: Some(hi),
        })
    );
}

#[test]
fn aggregate_rounds_with_10000_samples_computes_p99_9_and_rejects_missing() {
    let rounds = [
        Percentiles {
            p50_ns: 10,
            p99_ns: 100,
            p99_9_ns: Some(500),
        },
        Percentiles {
            p50_ns: 50,
            p99_ns: 200,
            p99_9_ns: Some(100),
        },
        Percentiles {
            p50_ns: 30,
            p99_ns: 500,
            p99_9_ns: Some(400),
        },
        Percentiles {
            p50_ns: 40,
            p99_ns: 400,
            p99_9_ns: Some(200),
        },
        Percentiles {
            p50_ns: 20,
            p99_ns: 300,
            p99_9_ns: Some(300),
        },
    ];
    assert_eq!(
        aggregate_rounds(&rounds, 10_000),
        Ok(SampleStats {
            rounds: 5,
            sample_count: 10_000,
            p50_median_ns: 30,
            p50_min_ns: 10,
            p50_max_ns: 50,
            p99_median_ns: 300,
            p99_min_ns: 100,
            p99_max_ns: 500,
            p99_9_median_ns: Some(300),
            p99_9_min_ns: Some(100),
            p99_9_max_ns: Some(500),
        })
    );

    let mut incomplete = rounds;
    incomplete[2].p99_9_ns = None;
    assert_eq!(
        aggregate_rounds(&incomplete, 10_000),
        Err(BenchError::EmptySamples)
    );
}

#[test]
fn run_interleaved_validates_config_without_calling_closures() {
    let calls = RefCell::new(0usize);
    let mut base = || {
        *calls.borrow_mut() += 1;
        Ok((durations_from_ns(&[10]), Counters::default(), true))
    };
    let mut cand = || {
        *calls.borrow_mut() += 1;
        Ok((durations_from_ns(&[10]), Counters::default(), true))
    };

    for given in [0, 4] {
        let cfg = PairConfig {
            rounds: given,
            warmup_ops: 0,
            measure_ops: 1,
        };
        assert_eq!(
            run_interleaved("wl", "host", cfg, "reason", &mut base, &mut cand),
            Err(BenchError::TooFewRounds { given })
        );
    }

    let zero_ops = PairConfig {
        rounds: 5,
        warmup_ops: 0,
        measure_ops: 0,
    };
    assert_eq!(
        run_interleaved("wl", "host", zero_ops, "reason", &mut base, &mut cand),
        Err(BenchError::EmptySamples)
    );
    assert_eq!(*calls.borrow(), 0);
}

#[test]
fn run_interleaved_alternates_and_populates_pair() {
    let cfg = PairConfig {
        rounds: 5,
        warmup_ops: 1,
        measure_ops: 5,
    };
    let base_counters = Counters {
        throughput_ops_per_sec: Some(1_000),
        cpu_ns: None,
        bytes_written: Some(512),
        bytes_read: None,
        rss_bytes: Some(4_096),
        thread_count: Some(1),
        disk_bytes: None,
        open_ns: Some(25),
    };
    let cand_counters = Counters {
        throughput_ops_per_sec: Some(800),
        cpu_ns: Some(50),
        bytes_written: None,
        bytes_read: Some(256),
        rss_bytes: None,
        thread_count: Some(2),
        disk_bytes: Some(1_024),
        open_ns: None,
    };

    let order = RefCell::new(Vec::new());
    let mut base = || {
        order.borrow_mut().push("B");
        Ok((
            durations_from_ns(&[100, 100, 100, 100, 100]),
            base_counters.clone(),
            true,
        ))
    };
    let mut cand = || {
        order.borrow_mut().push("C");
        Ok((
            durations_from_ns(&[106, 106, 106, 106, 106]),
            cand_counters.clone(),
            true,
        ))
    };

    let pair = run_interleaved("wl-ab", "host-a", cfg, "check order", &mut base, &mut cand)
        .expect("valid interleaved run");
    assert_eq!(
        *order.borrow(),
        vec!["B", "C", "B", "C", "B", "C", "B", "C", "B", "C"]
    );
    assert_eq!(pair.workload, "wl-ab");
    assert_eq!(pair.machine, "host-a");
    assert_eq!(pair.baseline.workload, "wl-ab");
    assert_eq!(pair.baseline.machine, "host-a");
    assert_eq!(pair.baseline.label, "baseline");
    assert_eq!(pair.baseline.reason, "check order");
    assert!(pair.baseline.correct);
    assert_eq!(pair.baseline.counters, base_counters);
    assert_eq!(
        pair.baseline.stats,
        make_stats((100, 100, 100), (100, 100, 100), None, 5)
    );
    assert_eq!(pair.candidate.workload, "wl-ab");
    assert_eq!(pair.candidate.machine, "host-a");
    assert_eq!(pair.candidate.label, "candidate");
    assert_eq!(pair.candidate.reason, "check order");
    assert!(pair.candidate.correct);
    assert_eq!(pair.candidate.counters, cand_counters);
    assert_eq!(
        pair.candidate.stats,
        make_stats((106, 106, 106), (106, 106, 106), None, 5)
    );
    assert_eq!(pair.p50_verdict, CompareVerdict::SlowerBlocked);
    assert_eq!(pair.p99_verdict, CompareVerdict::SlowerBlocked);

    let mut base_allowed = || {
        Ok((
            durations_from_ns(&[100, 100, 100, 100, 100]),
            Counters::default(),
            true,
        ))
    };
    let mut cand_allowed = || {
        Ok((
            durations_from_ns(&[105, 105, 105, 105, 105]),
            Counters::default(),
            true,
        ))
    };
    let allowed = run_interleaved(
        "wl-ab",
        "host-a",
        cfg,
        "boundary ratio",
        &mut base_allowed,
        &mut cand_allowed,
    )
    .expect("valid boundary run");
    assert_eq!(allowed.p50_verdict, CompareVerdict::SlowerAllowed);
    assert_eq!(allowed.p99_verdict, CompareVerdict::SlowerAllowed);
}

#[test]
fn run_interleaved_propagates_errors_empty_samples_and_failed_correctness() {
    let cfg = PairConfig {
        rounds: 5,
        warmup_ops: 0,
        measure_ops: 1,
    };
    let ok_sample = || Ok((durations_from_ns(&[10]), Counters::default(), true));

    let mut base_err = || Err(BenchError::InvalidRule);
    let mut cand_ok = ok_sample;
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_err, &mut cand_ok),
        Err(BenchError::InvalidRule)
    );

    let mut base_ok = ok_sample;
    let mut cand_err = || Err(BenchError::WorkloadMismatch);
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_ok, &mut cand_err),
        Err(BenchError::WorkloadMismatch)
    );

    let mut base_empty = || Ok((Vec::new(), Counters::default(), true));
    let mut cand_ok = ok_sample;
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_empty, &mut cand_ok),
        Err(BenchError::EmptySamples)
    );

    let mut base_ok = ok_sample;
    let mut cand_empty = || Ok((Vec::new(), Counters::default(), true));
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_ok, &mut cand_empty),
        Err(BenchError::EmptySamples)
    );

    let mut base_bad = || Ok((durations_from_ns(&[10]), Counters::default(), false));
    let mut cand_ok = ok_sample;
    assert_eq!(
        run_interleaved("wl-base", "host", cfg, "r", &mut base_bad, &mut cand_ok),
        Err(BenchError::CorrectnessFailed {
            workload: "wl-base".to_owned(),
        })
    );

    let mut base_ok = ok_sample;
    let mut cand_bad = || Ok((durations_from_ns(&[10]), Counters::default(), false));
    assert_eq!(
        run_interleaved("wl-cand", "host", cfg, "r", &mut base_ok, &mut cand_bad),
        Err(BenchError::CorrectnessFailed {
            workload: "wl-cand".to_owned(),
        })
    );
}

#[test]
fn compare_with_baseline_rejects_mismatches_and_invalid_rules() {
    let base = make_run(
        "wl",
        "host-a",
        "baseline",
        true,
        make_stats((10, 10, 10), (20, 20, 20), None, 5),
    );
    let diff_workload = make_run(
        "wl-other",
        "host-a",
        "candidate",
        true,
        make_stats((10, 10, 10), (20, 20, 20), None, 5),
    );
    let diff_machine = make_run(
        "wl",
        "host-b",
        "candidate",
        true,
        make_stats((10, 10, 10), (20, 20, 20), None, 5),
    );
    let rule = RegressionRule { max_ratio: 1.05 };

    assert_eq!(
        compare_with_baseline(&base, &diff_workload, rule, &[]),
        Err(BenchError::WorkloadMismatch)
    );
    assert_eq!(
        compare_with_baseline(&base, &diff_machine, rule, &[]),
        Err(BenchError::MachineMismatch)
    );

    let same = make_run(
        "wl",
        "host-a",
        "candidate",
        true,
        make_stats((10, 10, 10), (20, 20, 20), None, 5),
    );
    for bad_ratio in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0, 0.99] {
        assert_eq!(
            compare_with_baseline(
                &base,
                &same,
                RegressionRule {
                    max_ratio: bad_ratio
                },
                &[]
            ),
            Err(BenchError::InvalidRule),
            "ratio {bad_ratio}"
        );
    }

    let exact_one = compare_with_baseline(&base, &same, RegressionRule { max_ratio: 1.0 }, &[])
        .expect("max_ratio 1.0 is valid");
    assert_eq!(exact_one.p50, CompareVerdict::NoDifference);
    assert_eq!(exact_one.p99, CompareVerdict::NoDifference);
    assert!(!exact_one.blocked);
}

#[test]
fn compare_with_baseline_correctness_failure_blocks() {
    let ok_stats = make_stats((100, 100, 100), (200, 200, 200), None, 5);
    let rule = RegressionRule { max_ratio: 1.05 };
    for (base_ok, cand_ok) in [(false, true), (true, false), (false, false)] {
        let base = make_run("wl-c", "host", "baseline", base_ok, ok_stats.clone());
        let cand = make_run("wl-c", "host", "candidate", cand_ok, ok_stats.clone());
        let report = compare_with_baseline(&base, &cand, rule, &[]).expect("returns report");
        assert_eq!(report.workload, "wl-c");
        assert_eq!(report.p50, CompareVerdict::InvalidCorrectness);
        assert_eq!(report.p99, CompareVerdict::InvalidCorrectness);
        assert!(report.blocked);
        assert_ne!(report.summary, "");
    }
}

#[test]
fn compare_with_baseline_overlapping_ranges_yield_no_difference() {
    let rule = RegressionRule { max_ratio: 1.05 };

    let wide_base = make_run(
        "wl-o",
        "host",
        "baseline",
        true,
        make_stats((10, 10, 1_000), (100, 100, 1_000), None, 5),
    );
    let wide_cand = make_run(
        "wl-o",
        "host",
        "candidate",
        true,
        make_stats((900, 900, 1_000), (950, 950, 1_000), None, 5),
    );
    let wide = compare_with_baseline(&wide_base, &wide_cand, rule, &[]).expect("wide overlap");
    assert_eq!(wide.workload, "wl-o");
    assert_eq!(wide.p50, CompareVerdict::NoDifference);
    assert_eq!(wide.p99, CompareVerdict::NoDifference);
    assert!(!wide.blocked);
    assert_ne!(wide.summary, "");

    let touch_base = make_run(
        "wl-o",
        "host",
        "baseline",
        true,
        make_stats((100, 100, 200), (200, 200, 300), None, 5),
    );
    let touch_cand = make_run(
        "wl-o",
        "host",
        "candidate",
        true,
        make_stats((200, 300, 300), (100, 100, 200), None, 5),
    );
    let touch = compare_with_baseline(&touch_base, &touch_cand, rule, &[]).expect("edge touch");
    assert_eq!(touch.p50, CompareVerdict::NoDifference);
    assert_eq!(touch.p99, CompareVerdict::NoDifference);
    assert!(!touch.blocked);
}

#[test]
fn compare_with_baseline_non_overlapping_verdicts_and_zero_median() {
    let rule = RegressionRule { max_ratio: 1.05 };

    let base = make_run(
        "wl-v",
        "host",
        "baseline",
        true,
        make_stats((95, 100, 100), (195, 200, 200), None, 5),
    );
    let faster = make_run(
        "wl-v",
        "host",
        "candidate",
        true,
        make_stats((50, 60, 94), (100, 120, 194), None, 5),
    );
    let report = compare_with_baseline(&base, &faster, rule, &[]).expect("faster");
    assert_eq!(report.p50, CompareVerdict::Faster);
    assert_eq!(report.p99, CompareVerdict::Faster);
    assert!(!report.blocked);

    let allowed = make_run(
        "wl-v",
        "host",
        "candidate",
        true,
        make_stats((101, 105, 106), (201, 210, 212), None, 5),
    );
    let report = compare_with_baseline(&base, &allowed, rule, &[]).expect("allowed");
    assert_eq!(report.p50, CompareVerdict::SlowerAllowed);
    assert_eq!(report.p99, CompareVerdict::SlowerAllowed);
    assert!(!report.blocked);

    let blocked = make_run(
        "wl-v",
        "host",
        "candidate",
        true,
        make_stats((101, 106, 107), (201, 211, 212), None, 5),
    );
    let report = compare_with_baseline(&base, &blocked, rule, &[]).expect("blocked");
    assert_eq!(report.p50, CompareVerdict::SlowerBlocked);
    assert_eq!(report.p99, CompareVerdict::SlowerBlocked);
    assert!(report.blocked);

    let zero_base = make_run(
        "wl-z",
        "host",
        "baseline",
        true,
        make_stats((0, 0, 0), (0, 0, 0), None, 5),
    );
    let pos_cand = make_run(
        "wl-z",
        "host",
        "candidate",
        true,
        make_stats((1, 1, 2), (1, 1, 2), None, 5),
    );
    let report = compare_with_baseline(&zero_base, &pos_cand, rule, &[]).expect("zero median");
    assert_eq!(report.p50, CompareVerdict::SlowerBlocked);
    assert_eq!(report.p99, CompareVerdict::SlowerBlocked);
    assert!(report.blocked);

    let mixed_blocked = make_run(
        "wl-v",
        "host",
        "candidate",
        true,
        make_stats((50, 60, 94), (201, 250, 260), None, 5),
    );
    let report = compare_with_baseline(&base, &mixed_blocked, rule, &[]).expect("mixed blocked");
    assert_eq!(report.p50, CompareVerdict::Faster);
    assert_eq!(report.p99, CompareVerdict::SlowerBlocked);
    assert!(report.blocked);

    let mixed_ok = make_run(
        "wl-v",
        "host",
        "candidate",
        true,
        make_stats((101, 105, 106), (195, 200, 200), None, 5),
    );
    let report = compare_with_baseline(&base, &mixed_ok, rule, &[]).expect("mixed ok");
    assert_eq!(report.p50, CompareVerdict::SlowerAllowed);
    assert_eq!(report.p99, CompareVerdict::NoDifference);
    assert!(!report.blocked);
}

#[test]
fn compare_with_baseline_waiver_matching() {
    let rule = RegressionRule { max_ratio: 1.05 };
    let base = make_run(
        "wl-w",
        "host",
        "baseline",
        true,
        make_stats((95, 100, 100), (195, 200, 200), None, 5),
    );
    let cand = make_run(
        "wl-w",
        "host",
        "candidate",
        true,
        make_stats((101, 120, 130), (201, 240, 260), None, 5),
    );

    let p50_waiver = Waiver {
        workload: "wl-w".to_owned(),
        metric: "p50".to_owned(),
        reason: "expected allocation".to_owned(),
        approved_by: "owner".to_owned(),
    };
    let p99_waiver = Waiver {
        workload: "wl-w".to_owned(),
        metric: "p99".to_owned(),
        reason: "expected tail".to_owned(),
        approved_by: "owner".to_owned(),
    };

    let partial = compare_with_baseline(&base, &cand, rule, std::slice::from_ref(&p50_waiver))
        .expect("partial waiver");
    assert_eq!(partial.p50, CompareVerdict::Waived);
    assert_eq!(partial.p99, CompareVerdict::SlowerBlocked);
    assert!(partial.blocked);

    let both =
        compare_with_baseline(&base, &cand, rule, &[p50_waiver, p99_waiver]).expect("full waiver");
    assert_eq!(both.p50, CompareVerdict::Waived);
    assert_eq!(both.p99, CompareVerdict::Waived);
    assert!(!both.blocked);

    let bad_waivers = [
        Waiver {
            workload: "other".to_owned(),
            metric: "p50".to_owned(),
            reason: "wrong workload".to_owned(),
            approved_by: "owner".to_owned(),
        },
        Waiver {
            workload: "wl-w".to_owned(),
            metric: "p99_9".to_owned(),
            reason: "wrong metric".to_owned(),
            approved_by: "owner".to_owned(),
        },
        Waiver {
            workload: "wl-w".to_owned(),
            metric: "p50".to_owned(),
            reason: String::new(),
            approved_by: "owner".to_owned(),
        },
        Waiver {
            workload: "wl-w".to_owned(),
            metric: "p99".to_owned(),
            reason: "missing approver".to_owned(),
            approved_by: String::new(),
        },
    ];
    let ignored = compare_with_baseline(&base, &cand, rule, &bad_waivers).expect("ignored waivers");
    assert_eq!(ignored.p50, CompareVerdict::SlowerBlocked);
    assert_eq!(ignored.p99, CompareVerdict::SlowerBlocked);
    assert!(ignored.blocked);
}

#[test]
fn json_round_trip_canonical_sorted_keys_and_escaping() {
    let full = full_valid_run();
    let encoded_full = encode_run_json(&full).expect("encode full run");
    assert_eq!(encoded_full, CANONICAL_FULL_JSON);
    assert_eq!(encode_run_json(&full), Ok(encoded_full.clone()));

    let root_entries = read_json_object_keys(&encoded_full);
    let root_keys: Vec<&str> = root_entries.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        root_keys,
        vec![
            "correct", "counters", "git_rev", "label", "machine", "reason", "stats", "workload"
        ]
    );
    let counters_keys: Vec<String> = read_json_object_keys(&root_entries[1].1)
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    assert_eq!(
        counters_keys,
        vec![
            "bytes_read",
            "bytes_written",
            "cpu_ns",
            "disk_bytes",
            "open_ns",
            "rss_bytes",
            "thread_count",
            "throughput_ops_per_sec",
        ]
    );
    let stats_keys: Vec<String> = read_json_object_keys(&root_entries[6].1)
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    assert_eq!(
        stats_keys,
        vec![
            "p50_max_ns",
            "p50_median_ns",
            "p50_min_ns",
            "p99_9_max_ns",
            "p99_9_median_ns",
            "p99_9_min_ns",
            "p99_max_ns",
            "p99_median_ns",
            "p99_min_ns",
            "rounds",
            "sample_count",
        ]
    );
    let decoded_full = decode_run_json(&encoded_full).expect("decode full run");
    assert_eq!(decoded_full, full);
    assert_eq!(encode_run_json(&decoded_full), Ok(encoded_full));

    let minimal = BenchRun {
        workload: "wl-min".to_owned(),
        machine: "host".to_owned(),
        label: "candidate".to_owned(),
        git_rev: None,
        correct: false,
        reason: "minimal".to_owned(),
        stats: make_stats((1, 2, 3), (4, 5, 6), None, 50),
        counters: Counters::default(),
    };
    let encoded_min = encode_run_json(&minimal).expect("encode minimal run");
    assert_eq!(decode_run_json(&encoded_min), Ok(minimal));

    let special = BenchRun {
        workload: "q\"b\\n\n\r\t\x08\x0c\x00\x1f".to_owned(),
        machine: "café".to_owned(),
        label: "candidate".to_owned(),
        git_rev: Some("emoji-\u{1F600}".to_owned()),
        correct: true,
        reason: "slash/and\\quote\"here".to_owned(),
        stats: make_stats((1, 1, 1), (2, 2, 2), None, 10),
        counters: Counters::default(),
    };
    let encoded_special = encode_run_json(&special).expect("encode escaped run");
    assert!(
        !encoded_special.bytes().any(|b| b < 0x20),
        "canonical JSON must escape control bytes"
    );
    let decoded_special = decode_run_json(&encoded_special).expect("decode escaped run");
    assert_eq!(decoded_special, special);
    assert_eq!(encode_run_json(&decoded_special), Ok(encoded_special));

    let with_ws_and_escapes = concat!(
        "  {\n\t\"correct\" : true , ",
        "\"counters\" : { \"bytes_read\":null, \"bytes_written\":null, \"cpu_ns\":null, ",
        "\"disk_bytes\":null, \"open_ns\":null, \"rss_bytes\":null, \"thread_count\":null, ",
        "\"throughput_ops_per_sec\":null }, ",
        "\"git_rev\" : \"\\u0041\\/\\uD83D\\uDE00\", ",
        "\"label\" : \"baseline\", \"machine\" : \"m\", \"reason\" : \"r\", ",
        "\"stats\" : { \"p50_max_ns\":1, \"p50_median_ns\":1, \"p50_min_ns\":1, ",
        "\"p99_9_max_ns\":null, \"p99_9_median_ns\":null, \"p99_9_min_ns\":null, ",
        "\"p99_max_ns\":2, \"p99_median_ns\":2, \"p99_min_ns\":2, ",
        "\"rounds\":5, \"sample_count\":10 }, \"workload\" : \"w\" }\r\n",
    );
    let parsed_ws = decode_run_json(with_ws_and_escapes).expect("valid whitespace and escapes");
    assert_eq!(parsed_ws.git_rev.as_deref(), Some("A/\u{1F600}"));
}

#[test]
fn json_rejects_syntax_escapes_and_structure() {
    assert!(
        decode_run_json(CANONICAL_FULL_JSON).is_ok(),
        "base fixture must decode cleanly"
    );

    for (input, label) in [
        ("", "empty"),
        ("   \n\t", "whitespace only"),
        ("{", "unclosed brace"),
        (r#"{"correct":true"#, "truncated"),
        ("[]", "root array"),
        ("null", "root null"),
    ] {
        assert_malformed(input, label);
    }

    for bad_escape in [
        r"\x41",
        r"\u123",
        r"\uZZZZ",
        r"\uD83D",
        r"\uDE00",
        r"\uD83D\u0041",
        "\n",
        "\t",
        "\x00",
        "\x1f",
    ] {
        assert_mutated_malformed(
            "baseline capture",
            bad_escape,
            "bad string escape or control char",
        );
    }

    assert_malformed(&format!("{CANONICAL_FULL_JSON} garbage"), "trailing token");
    assert_malformed(&format!("{CANONICAL_FULL_JSON}{{}}"), "trailing object");
    assert_mutated_malformed(
        r#""workload":"wl-full"}"#,
        r#""workload":"wl-full",}"#,
        "root trailing comma",
    );
    assert_mutated_malformed(
        r#""sample_count":10000}"#,
        r#""sample_count":10000,}"#,
        "stats trailing comma",
    );
    assert_mutated_malformed(
        r#""throughput_ops_per_sec":12345}"#,
        r#""throughput_ops_per_sec":12345,}"#,
        "counters trailing comma",
    );
    assert_mutated_malformed(
        r#""workload":"wl-full"}"#,
        r#""workload":"wl-full","extra":1}"#,
        "extra root field",
    );
    assert_mutated_malformed(
        r#""sample_count":10000}"#,
        r#""sample_count":10000,"extra":1}"#,
        "extra stats field",
    );
    assert_mutated_malformed(
        r#""throughput_ops_per_sec":12345}"#,
        r#""throughput_ops_per_sec":12345,"extra":1}"#,
        "extra counters field",
    );
    assert_mutated_malformed(
        r#""correct":true,"#,
        r#""correct":true,"correct":true,"#,
        "duplicate root field",
    );
    assert_mutated_malformed(
        r#""rounds":5,"#,
        r#""rounds":5,"rounds":5,"#,
        "duplicate stats field",
    );
    assert_mutated_malformed(
        r#""cpu_ns":99000,"#,
        r#""cpu_ns":99000,"cpu_ns":99000,"#,
        "duplicate counters field",
    );
}

#[test]
fn json_rejects_missing_fields() {
    for (needle, label) in [
        (r#""correct":true,"#, "missing correct"),
        (
            r#""counters":{"bytes_read":8192,"bytes_written":4096,"cpu_ns":99000,"disk_bytes":16384,"open_ns":250000,"rss_bytes":1048576,"thread_count":64,"throughput_ops_per_sec":12345},"#,
            "missing counters",
        ),
        (r#""git_rev":"0123456789abcdef","#, "missing git_rev"),
        (r#""label":"baseline","#, "missing label"),
        (r#""machine":"linux-box-1","#, "missing machine"),
        (r#""reason":"baseline capture","#, "missing reason"),
        (
            r#""stats":{"p50_max_ns":30,"p50_median_ns":20,"p50_min_ns":10,"p99_9_max_ns":3000,"p99_9_median_ns":2000,"p99_9_min_ns":1000,"p99_max_ns":300,"p99_median_ns":200,"p99_min_ns":100,"rounds":5,"sample_count":10000},"#,
            "missing stats",
        ),
        (r#","workload":"wl-full""#, "missing workload"),
        (r#""bytes_read":8192,"#, "missing bytes_read"),
        (r#""bytes_written":4096,"#, "missing bytes_written"),
        (r#""cpu_ns":99000,"#, "missing cpu_ns"),
        (r#""disk_bytes":16384,"#, "missing disk_bytes"),
        (r#""open_ns":250000,"#, "missing open_ns"),
        (r#""rss_bytes":1048576,"#, "missing rss_bytes"),
        (r#""thread_count":64,"#, "missing thread_count"),
        (r#","throughput_ops_per_sec":12345"#, "missing throughput"),
        (r#""p50_max_ns":30,"#, "missing p50_max_ns"),
        (r#""p50_median_ns":20,"#, "missing p50_median_ns"),
        (r#""p50_min_ns":10,"#, "missing p50_min_ns"),
        (r#""p99_9_max_ns":3000,"#, "missing p99_9_max_ns"),
        (r#""p99_9_median_ns":2000,"#, "missing p99_9_median_ns"),
        (r#""p99_9_min_ns":1000,"#, "missing p99_9_min_ns"),
        (r#""p99_max_ns":300,"#, "missing p99_max_ns"),
        (r#""p99_median_ns":200,"#, "missing p99_median_ns"),
        (r#""p99_min_ns":100,"#, "missing p99_min_ns"),
        (r#""rounds":5,"#, "missing rounds"),
        (r#","sample_count":10000"#, "missing sample_count"),
    ] {
        assert_mutated_malformed(needle, "", label);
    }
}

#[test]
fn json_rejects_bad_types_numbers_and_invariants() {
    for (from, to, label) in [
        (r#""correct":true"#, r#""correct":1"#, "number for bool"),
        (
            r#""label":"baseline""#,
            r#""label":true"#,
            "bool for string",
        ),
        (
            r#""workload":"wl-full""#,
            r#""workload":null"#,
            "null for string",
        ),
        (r#""cpu_ns":99000"#, r#""cpu_ns":"99000""#, "string for u64"),
        (
            r#""p50_min_ns":10"#,
            r#""p50_min_ns":null"#,
            "null for required u64",
        ),
        (r#""cpu_ns":99000"#, r#""cpu_ns":NaN"#, "NaN"),
        (r#""cpu_ns":99000"#, r#""cpu_ns":Infinity"#, "Infinity"),
        (r#""cpu_ns":99000"#, r#""cpu_ns":-Infinity"#, "-Infinity"),
        (r#""cpu_ns":99000"#, r#""cpu_ns":1e999"#, "1e999"),
        (
            r#""cpu_ns":99000"#,
            r#""cpu_ns":1e2"#,
            "scientific notation",
        ),
        (r#""cpu_ns":99000"#, r#""cpu_ns":1.5"#, "float"),
        (r#""cpu_ns":99000"#, r#""cpu_ns":01"#, "leading zero"),
        (r#""cpu_ns":99000"#, r#""cpu_ns":+1"#, "plus sign"),
        (r#""cpu_ns":99000"#, r#""cpu_ns":-0"#, "negative zero"),
        (r#""cpu_ns":99000"#, r#""cpu_ns":-1"#, "negative counter"),
        (r#""rounds":5"#, r#""rounds":-5"#, "negative rounds"),
        (
            r#""cpu_ns":99000"#,
            r#""cpu_ns":18446744073709551616"#,
            "u64 overflow",
        ),
        (r#""rounds":5"#, r#""rounds":4"#, "rounds < 5"),
        (r#""rounds":5"#, r#""rounds":0"#, "rounds == 0"),
        (
            r#""sample_count":10000"#,
            r#""sample_count":0"#,
            "sample_count == 0",
        ),
        (
            r#""p50_min_ns":10"#,
            r#""p50_min_ns":25"#,
            "p50 min > median",
        ),
        (
            r#""p50_max_ns":30"#,
            r#""p50_max_ns":15"#,
            "p50 median > max",
        ),
        (
            r#""p99_min_ns":100"#,
            r#""p99_min_ns":250"#,
            "p99 min > median",
        ),
        (
            r#""p99_max_ns":300"#,
            r#""p99_max_ns":150"#,
            "p99 median > max",
        ),
        (
            r#""p99_9_min_ns":1000"#,
            r#""p99_9_min_ns":2500"#,
            "p99_9 min > median",
        ),
        (
            r#""p99_9_max_ns":3000"#,
            r#""p99_9_max_ns":1500"#,
            "p99_9 median > max",
        ),
        (
            r#""p99_9_min_ns":1000"#,
            r#""p99_9_min_ns":null"#,
            "partial p99_9",
        ),
        (
            r#""sample_count":10000"#,
            r#""sample_count":9999"#,
            "p99_9 present below 10000",
        ),
    ] {
        assert_mutated_malformed(from, to, label);
    }

    let missing_p99_9_at_10k = CANONICAL_FULL_JSON
        .replace(r#""p99_9_max_ns":3000"#, r#""p99_9_max_ns":null"#)
        .replace(r#""p99_9_median_ns":2000"#, r#""p99_9_median_ns":null"#)
        .replace(r#""p99_9_min_ns":1000"#, r#""p99_9_min_ns":null"#);
    assert_malformed(&missing_p99_9_at_10k, "p99_9 absent at 10000");
}

#[test]
fn json_rejects_oversized_inputs() {
    let oversized_payload = format!("{}{CANONICAL_FULL_JSON}", " ".repeat(1_048_576));
    assert_malformed(&oversized_payload, "payload > 1 MiB");

    assert_mutated_malformed("baseline capture", &"a".repeat(65_537), "string > 64 KiB");

    let oversized_array = format!("[{}]", vec!["1"; 10_000].join(","));
    assert_malformed(&oversized_array, "oversized array");
    assert_mutated_malformed(
        "8192",
        &format!("[{}]", vec!["1"; 10_000].join(",")),
        "unexpected oversized array field",
    );
}

#[test]
fn run_memory_baseline_validates_and_measures() {
    assert_eq!(
        run_memory_baseline(
            PairConfig {
                rounds: 4,
                warmup_ops: 0,
                measure_ops: 1,
            },
            "test-host",
        ),
        Err(BenchError::TooFewRounds { given: 4 })
    );
    assert_eq!(
        run_memory_baseline(
            PairConfig {
                rounds: 5,
                warmup_ops: 0,
                measure_ops: 0,
            },
            "test-host",
        ),
        Err(BenchError::EmptySamples)
    );

    let run = run_memory_baseline(
        PairConfig {
            rounds: 5,
            warmup_ops: 2,
            measure_ops: 4,
        },
        "test-host",
    )
    .expect("memory baseline run");
    assert!(run.correct);
    assert_ne!(run.workload, "");
    assert_eq!(run.machine, "test-host");
    assert_eq!(run.stats.rounds, 5);
    assert!(run.stats.sample_count > 0);
    assert!(run.stats.p50_min_ns <= run.stats.p50_median_ns);
    assert!(run.stats.p50_median_ns <= run.stats.p50_max_ns);
    assert!(run.stats.p99_min_ns <= run.stats.p99_median_ns);
    assert!(run.stats.p99_median_ns <= run.stats.p99_max_ns);
    assert!(run.counters.bytes_written.is_some());
    assert!(run.counters.bytes_read.is_some());
    assert!(run.counters.open_ns.is_some());
    let ops = run.counters.throughput_ops_per_sec.expect("throughput");
    assert!(ops > 0);
    assert!(
        ops <= 1_000_000_000 / run.stats.p50_min_ns.max(1) + 1,
        "implausible throughput {ops} for p50_min_ns {}",
        run.stats.p50_min_ns
    );

    let encoded = encode_run_json(&run).expect("encode memory run");
    assert_eq!(decode_run_json(&encoded), Ok(run));
}

#[test]
fn run_lane_reached_pair_validates_and_measures() {
    assert_eq!(
        run_lane_reached_pair(
            PairConfig {
                rounds: 4,
                warmup_ops: 0,
                measure_ops: 1,
            },
            "test-host",
        ),
        Err(BenchError::TooFewRounds { given: 4 })
    );
    assert_eq!(
        run_lane_reached_pair(
            PairConfig {
                rounds: 5,
                warmup_ops: 0,
                measure_ops: 0,
            },
            "test-host",
        ),
        Err(BenchError::EmptySamples)
    );

    let pair = run_lane_reached_pair(
        PairConfig {
            rounds: 5,
            warmup_ops: 1,
            measure_ops: 2,
        },
        "test-host",
    )
    .expect("lane reached pair");
    assert_ne!(pair.workload, "");
    assert_eq!(pair.machine, "test-host");
    for side in [&pair.baseline, &pair.candidate] {
        assert!(side.correct);
        assert_eq!(side.workload, pair.workload);
        assert_eq!(side.machine, "test-host");
        assert_eq!(side.stats.rounds, 5);
        assert!(side.stats.sample_count > 0);
        assert!(side.stats.p50_min_ns <= side.stats.p50_median_ns);
        assert!(side.stats.p50_median_ns <= side.stats.p50_max_ns);
        assert!(side.stats.p99_min_ns <= side.stats.p99_median_ns);
        assert!(side.stats.p99_median_ns <= side.stats.p99_max_ns);
        assert!(side.counters.bytes_written.is_some());
        assert!(side.counters.bytes_read.is_some());
        let disk = side.counters.disk_bytes.expect("disk_bytes");
        assert!(
            (64 * 4_096..64 * 1024 * 1024).contains(&disk),
            "unexpected 64-lane disk_bytes {disk} (expected spare_bytes=0 footprint)"
        );
        assert!(side.counters.open_ns.is_some());
        assert_eq!(side.counters.thread_count, Some(64));

        let encoded = encode_run_json(side).expect("encode lane side");
        assert_eq!(decode_run_json(&encoded), Ok(side.clone()));
    }
}

#[test]
fn run_interleaved_rejects_mismatched_sample_counts() {
    let cfg = PairConfig {
        rounds: 5,
        warmup_ops: 0,
        measure_ops: 4,
    };

    let mut base_five = || Ok((durations_from_ns(&[10; 5]), Counters::default(), true));
    let mut cand_four = || Ok((durations_from_ns(&[10; 4]), Counters::default(), true));
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_five, &mut cand_four),
        Err(BenchError::InvalidRule)
    );

    let round = RefCell::new(0usize);
    let mut base_drift = || {
        let mut r = round.borrow_mut();
        *r += 1;
        let len = if *r == 1 { 4 } else { 3 };
        Ok((durations_from_ns(&vec![10; len]), Counters::default(), true))
    };
    let mut cand_four = || Ok((durations_from_ns(&[10; 4]), Counters::default(), true));
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_drift, &mut cand_four),
        Err(BenchError::InvalidRule)
    );

    let mut base_four = || Ok((durations_from_ns(&[10; 4]), Counters::default(), true));
    let mut cand_two = || Ok((durations_from_ns(&[10; 2]), Counters::default(), true));
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_four, &mut cand_two),
        Err(BenchError::InvalidRule)
    );

    let mut base_empty = || Ok((Vec::new(), Counters::default(), true));
    let mut cand_four = || Ok((durations_from_ns(&[10; 4]), Counters::default(), true));
    assert_eq!(
        run_interleaved("wl", "host", cfg, "r", &mut base_empty, &mut cand_four),
        Err(BenchError::EmptySamples)
    );
}

#[test]
fn compare_with_baseline_exact_ratio_boundaries_and_general_ratio() {
    let exact_run = |wl: &str, label: &str, v: u64| {
        make_run(
            wl,
            "host",
            label,
            true,
            make_stats((v, v, v), (v, v, v), None, 5),
        )
    };
    let b = 9_007_199_254_740_992_u64;
    let hi_base = exact_run("wl-hi", "baseline", b);

    let report = compare_with_baseline(
        &hi_base,
        &exact_run("wl-hi", "candidate", b + 1),
        RegressionRule { max_ratio: 1.0 },
        &[],
    )
    .expect("exact 1.0 comparison");
    assert_eq!(report.p50, CompareVerdict::SlowerBlocked);
    assert_eq!(report.p99, CompareVerdict::SlowerBlocked);
    assert!(report.blocked);

    let rule_105 = RegressionRule { max_ratio: 1.05 };
    let report = compare_with_baseline(
        &hi_base,
        &exact_run("wl-hi", "candidate", 9_457_559_217_478_042),
        rule_105,
        &[],
    )
    .expect("exact 1.05 over comparison");
    assert_eq!(report.p50, CompareVerdict::SlowerBlocked);
    assert_eq!(report.p99, CompareVerdict::SlowerBlocked);
    assert!(report.blocked);

    let report = compare_with_baseline(
        &hi_base,
        &exact_run("wl-hi", "candidate", 9_457_559_217_478_041),
        rule_105,
        &[],
    )
    .expect("exact 1.05 allowed comparison");
    assert_eq!(report.p50, CompareVerdict::SlowerAllowed);
    assert_eq!(report.p99, CompareVerdict::SlowerAllowed);
    assert!(!report.blocked);

    let rule_120 = RegressionRule { max_ratio: 1.20 };
    let base = make_run(
        "wl-g",
        "host",
        "baseline",
        true,
        make_stats((95, 100, 100), (95, 100, 100), None, 5),
    );
    let cand_ok = make_run(
        "wl-g",
        "host",
        "candidate",
        true,
        make_stats((101, 120, 125), (101, 120, 125), None, 5),
    );
    let report = compare_with_baseline(&base, &cand_ok, rule_120, &[]).expect("1.20 allowed");
    assert_eq!(report.p50, CompareVerdict::SlowerAllowed);
    assert_eq!(report.p99, CompareVerdict::SlowerAllowed);
    assert!(!report.blocked);

    let cand_bad = make_run(
        "wl-g",
        "host",
        "candidate",
        true,
        make_stats((101, 121, 125), (101, 121, 125), None, 5),
    );
    let report = compare_with_baseline(&base, &cand_bad, rule_120, &[]).expect("1.20 blocked");
    assert_eq!(report.p50, CompareVerdict::SlowerBlocked);
    assert_eq!(report.p99, CompareVerdict::SlowerBlocked);
    assert!(report.blocked);
}

#[test]
fn compare_with_baseline_rejects_whitespace_only_waivers() {
    let rule = RegressionRule { max_ratio: 1.05 };
    let base = make_run(
        "wl-ws",
        "host",
        "baseline",
        true,
        make_stats((95, 100, 100), (195, 200, 200), None, 5),
    );
    let cand = make_run(
        "wl-ws",
        "host",
        "candidate",
        true,
        make_stats((101, 120, 130), (201, 240, 260), None, 5),
    );
    let waivers = [
        Waiver {
            workload: "wl-ws".to_owned(),
            metric: "p50".to_owned(),
            reason: "   \t".to_owned(),
            approved_by: "owner".to_owned(),
        },
        Waiver {
            workload: "wl-ws".to_owned(),
            metric: "p99".to_owned(),
            reason: "valid".to_owned(),
            approved_by: "\n ".to_owned(),
        },
    ];
    let report = compare_with_baseline(&base, &cand, rule, &waivers).expect("whitespace waivers");
    assert_eq!(report.p50, CompareVerdict::SlowerBlocked);
    assert_eq!(report.p99, CompareVerdict::SlowerBlocked);
    assert!(report.blocked);
}

fn invalid_stats_cases() -> Vec<(&'static str, SampleStats)> {
    let mut base = full_valid_run().stats;
    base.rounds = 4;
    let mut zero_samples = full_valid_run().stats;
    zero_samples.sample_count = 0;
    let zero_samples_no_p99_9 = make_stats((10, 20, 30), (100, 200, 300), None, 0);
    let mut p50_lo = full_valid_run().stats;
    p50_lo.p50_min_ns = 25;
    let mut p50_hi = full_valid_run().stats;
    p50_hi.p50_max_ns = 15;
    let mut p99_lo = full_valid_run().stats;
    p99_lo.p99_min_ns = 250;
    let mut p99_hi = full_valid_run().stats;
    p99_hi.p99_max_ns = 150;
    let mut partial_p99_9 = full_valid_run().stats;
    partial_p99_9.p99_9_min_ns = None;
    let mut p99_9_too_early = full_valid_run().stats;
    p99_9_too_early.sample_count = 9_999;
    let mut p99_9_missing = full_valid_run().stats;
    p99_9_missing.p99_9_min_ns = None;
    p99_9_missing.p99_9_median_ns = None;
    p99_9_missing.p99_9_max_ns = None;
    let mut p99_9_lo = full_valid_run().stats;
    p99_9_lo.p99_9_min_ns = Some(2_500);
    let mut p99_9_hi = full_valid_run().stats;
    p99_9_hi.p99_9_max_ns = Some(1_500);

    vec![
        ("rounds < 5", base),
        ("sample_count == 0", zero_samples),
        ("sample_count == 0 without p99_9", zero_samples_no_p99_9),
        ("p50_min > p50_median", p50_lo),
        ("p50_median > p50_max", p50_hi),
        ("p99_min > p99_median", p99_lo),
        ("p99_median > p99_max", p99_hi),
        ("partial p99_9", partial_p99_9),
        ("p99_9 present with sample_count < 10_000", p99_9_too_early),
        ("p99_9 absent with sample_count >= 10_000", p99_9_missing),
        ("p99_9_min > p99_9_median", p99_9_lo),
        ("p99_9_median > p99_9_max", p99_9_hi),
    ]
}

#[test]
fn encode_run_json_validates_invariants_and_escaped_string_limits() {
    for (label, stats) in invalid_stats_cases() {
        let mut run = full_valid_run();
        run.stats = stats;
        let result = encode_run_json(&run);
        assert!(
            matches!(result, Err(BenchError::MalformedJson(_))),
            "expected MalformedJson for {label}, got {result:?}"
        );
    }

    for (label, value) in [
        ("raw > 65536 bytes", "a".repeat(65_537)),
        ("control escape > 65536 raw bytes", "\x00".repeat(10_923)),
    ] {
        for field in 0..5 {
            let mut run = full_valid_run();
            match field {
                0 => run.workload.clone_from(&value),
                1 => run.machine.clone_from(&value),
                2 => run.label.clone_from(&value),
                3 => run.git_rev = Some(value.clone()),
                _ => run.reason.clone_from(&value),
            }
            let result = encode_run_json(&run);
            assert!(
                matches!(result, Err(BenchError::MalformedJson(_))),
                "expected MalformedJson for field {field} ({label}), got {result:?}"
            );
        }
    }

    let zero_without_p99_9 = CANONICAL_FULL_JSON
        .replace(r#""sample_count":10000"#, r#""sample_count":0"#)
        .replace(r#""p99_9_max_ns":3000"#, r#""p99_9_max_ns":null"#)
        .replace(r#""p99_9_median_ns":2000"#, r#""p99_9_median_ns":null"#)
        .replace(r#""p99_9_min_ns":1000"#, r#""p99_9_min_ns":null"#);
    assert_malformed(&zero_without_p99_9, "sample_count == 0 without p99_9");
}

#[test]
fn compare_with_baseline_validates_stats_and_sample_count() {
    let rule = RegressionRule { max_ratio: 1.05 };
    let valid_base = full_valid_run();
    let mut valid_cand = full_valid_run();
    valid_cand.label = "candidate".to_owned();

    for (label, stats) in invalid_stats_cases() {
        let mut bad_base = valid_base.clone();
        bad_base.stats = stats.clone();
        assert_eq!(
            compare_with_baseline(&bad_base, &valid_cand, rule, &[]),
            Err(BenchError::InvalidRule),
            "baseline {label}"
        );

        let mut bad_cand = valid_cand.clone();
        bad_cand.stats = stats;
        assert_eq!(
            compare_with_baseline(&valid_base, &bad_cand, rule, &[]),
            Err(BenchError::InvalidRule),
            "candidate {label}"
        );
    }

    let base_five = make_run(
        "wl-sc",
        "host",
        "baseline",
        true,
        make_stats((10, 10, 10), (20, 20, 20), None, 5),
    );
    let cand_ten = make_run(
        "wl-sc",
        "host",
        "candidate",
        true,
        make_stats((10, 10, 10), (20, 20, 20), None, 10),
    );
    assert_eq!(
        compare_with_baseline(&base_five, &cand_ten, rule, &[]),
        Err(BenchError::InvalidRule)
    );
}

#[test]
fn run_lane_reached_pair_reports_honest_counter_scope() {
    let pair = run_lane_reached_pair(
        PairConfig {
            rounds: 5,
            warmup_ops: 1,
            measure_ops: 2,
        },
        "test-host",
    )
    .expect("lane reached pair");
    for side in [&pair.baseline, &pair.candidate] {
        assert!(
            side.reason.contains("Lane::open"),
            "expected Lane::open in reason, got {:?}",
            side.reason
        );
        assert!(
            side.reason.contains("64"),
            "expected 64 in reason, got {:?}",
            side.reason
        );
        assert!(side.counters.open_ns.is_some_and(|v| v > 0));
        assert!(side.counters.disk_bytes.is_some_and(|v| v > 0));
        assert!(side.counters.bytes_written.is_some_and(|v| v > 0));
        assert!(side.counters.bytes_read.is_some_and(|v| v > 0));
    }
}

#[test]
fn json_accepts_exact_boundary_values_and_rejects_65538_string() {
    let mut one_sample = full_valid_run();
    one_sample.stats = make_stats((10, 20, 30), (100, 200, 300), None, 1);
    let encoded_one = encode_run_json(&one_sample).expect("encode sample_count == 1");
    assert_eq!(decode_run_json(&encoded_one), Ok(one_sample));

    let mut max_str_run = full_valid_run();
    max_str_run.reason = "a".repeat(65_536);
    let encoded_str = encode_run_json(&max_str_run).expect("encode 65536-byte string");
    assert_eq!(decode_run_json(&encoded_str), Ok(max_str_run));

    assert_mutated_malformed(
        "baseline capture",
        &"a".repeat(65_538),
        "string 65538 bytes",
    );

    let max_payload = format!(
        "{}{CANONICAL_FULL_JSON}",
        " ".repeat(1_048_576 - CANONICAL_FULL_JSON.len())
    );
    assert_eq!(max_payload.len(), 1_048_576);
    assert_eq!(decode_run_json(&max_payload), Ok(full_valid_run()));
}
