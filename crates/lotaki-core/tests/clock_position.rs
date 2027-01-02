//! Integration tests for piece 1.11a: `CoreError`, `Clock`, `MonotonicClock`, and `Position`.

use lotaki_core::CoreError;
use lotaki_core::clock::{Clock, MonotonicClock, SystemClock, duration_to_us};
use lotaki_core::home::{HomeError, NumberKind, TimelineEntry};
use lotaki_core::position::{Position, validate_position};
use lotaki_core::row::RowError;
use lotaki_store::key::KeyError;
use lotaki_store::{Lsn, StoreError, Table};
use std::collections::HashSet;
use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

struct SequenceClock {
    values: Vec<i64>,
    idx: AtomicI64,
}

impl SequenceClock {
    fn new(values: Vec<i64>) -> Self {
        Self {
            values,
            idx: AtomicI64::new(0),
        }
    }
}

impl Clock for SequenceClock {
    fn now_us(&self) -> i64 {
        let i = usize::try_from(self.idx.fetch_add(1, Ordering::SeqCst)).unwrap_or(0);
        self.values
            .get(i)
            .copied()
            .unwrap_or_else(|| *self.values.last().unwrap_or(&0))
    }
}

struct AlternatingClock {
    base: i64,
    step: AtomicI64,
}

impl Clock for AlternatingClock {
    fn now_us(&self) -> i64 {
        let n = self.step.fetch_add(1, Ordering::SeqCst);
        if n % 2 == 0 {
            self.base - (n % 50) - 1
        } else {
            self.base + n
        }
    }
}

fn assert_display_matches_debug(err: &CoreError) -> String {
    let display = format!("{err}");
    let debug = format!("{err:?}");
    let _: &dyn Error = err;
    assert!(!display.is_empty(), "empty Display for CoreError");
    assert_eq!(display, debug, "Display and Debug must match");
    display
}

#[test]
fn core_error_display_debug_and_privacy() {
    let secret = b"SECRET_KEY_BYTES_999";
    let secret_str = "SECRET_KEY_BYTES_999";

    let variants = [
        CoreError::NotFound,
        CoreError::Conflict,
        CoreError::StaleSchema,
        CoreError::PositionInvalid,
        CoreError::TxTooBig {
            bytes: 70_000_000,
            limit: 67_108_743,
        },
        CoreError::AlreadyExists,
        CoreError::InvalidInput("bad field".to_owned()),
        CoreError::Home(HomeError::MissingTenant),
        CoreError::Row(RowError::NotNfc),
        CoreError::Key(KeyError::BadLsn),
        CoreError::Store(StoreError::Replaced {
            table: Table::Row,
            key: secret.to_vec(),
            there: Some(Lsn(5)),
        }),
        CoreError::Store(StoreError::BadValue {
            table: Table::Unique,
            key: secret.to_vec(),
        }),
        CoreError::Store(StoreError::TwiceInOne {
            table: Table::Index,
            key: secret.to_vec(),
        }),
        CoreError::Stopped("lane stopped".to_owned()),
    ];

    for err in &variants {
        let text = assert_display_matches_debug(err);
        assert!(
            !text.contains(secret_str),
            "error text leaked key bytes: {text}"
        );
    }

    let too_big = assert_display_matches_debug(&CoreError::TxTooBig {
        bytes: 70_000_000,
        limit: 67_108_743,
    });
    assert!(too_big.contains("70000000"), "missing bytes: {too_big}");
    assert!(too_big.contains("67108743"), "missing limit: {too_big}");
    assert!(
        too_big.to_ascii_lowercase().contains("import"),
        "missing import hint: {too_big}"
    );
}

#[test]
fn core_error_from_conversions() {
    assert_eq!(
        CoreError::from(HomeError::TenantNotFound),
        CoreError::NotFound
    );
    assert_eq!(
        CoreError::from(HomeError::DuplicateTenantName),
        CoreError::AlreadyExists
    );

    let passthrough_home = [
        HomeError::MissingTenant,
        HomeError::ReservedTenantName,
        HomeError::InvalidTenantState(9),
        HomeError::InvalidTenant("bad".to_owned()),
        HomeError::InvalidSchema("bad".to_owned()),
        HomeError::SchemaVersionNotNew {
            current: 2,
            given: 1,
        },
        HomeError::MissingRequiredColumn {
            table: 1024,
            column: 3,
        },
        HomeError::InvalidNumberRange(NumberKind::Table),
        HomeError::InvalidTimeline("bad".to_owned()),
        HomeError::InvalidMetaLsn(0),
        HomeError::InvalidMetaKeys("bad".to_owned()),
        HomeError::InvalidMetaErasure("bad".to_owned()),
        HomeError::UnexpectedExpectAny,
        HomeError::RangeExhausted(NumberKind::Lane),
        HomeError::TrailingBytes,
        HomeError::Truncated,
        HomeError::Key(KeyError::BadLsn),
        HomeError::Row(RowError::Truncated),
        HomeError::Store(StoreError::BadRecords),
    ];
    for err in passthrough_home {
        assert_eq!(CoreError::from(err.clone()), CoreError::Home(err));
    }

    assert_eq!(
        CoreError::from(RowError::BadRowVersion),
        CoreError::Row(RowError::BadRowVersion)
    );
    assert_eq!(
        CoreError::from(KeyError::ReservedTenant),
        CoreError::Key(KeyError::ReservedTenant)
    );
    assert_eq!(
        CoreError::from(StoreError::TooBig),
        CoreError::Store(StoreError::TooBig)
    );
}

#[test]
fn system_clock_and_duration_to_us_boundaries() {
    let now = SystemClock.now_us();
    // Must be after 2020-01-01T00:00:00Z in microseconds.
    assert!(now > 1_577_836_800_000_000, "unexpected SystemClock: {now}");

    assert_eq!(duration_to_us(Ok(Duration::ZERO)), 0);
    assert_eq!(duration_to_us(Ok(Duration::from_micros(42))), 42);
    assert_eq!(
        duration_to_us(Ok(Duration::from_micros(i64::MAX.cast_unsigned()))),
        i64::MAX
    );
    assert_eq!(
        duration_to_us(Ok(Duration::from_micros(i64::MAX.cast_unsigned() + 1))),
        i64::MAX
    );
    assert_eq!(duration_to_us(Ok(Duration::from_secs(u64::MAX))), i64::MAX);

    let pre_1970 = (UNIX_EPOCH - Duration::from_micros(1234)).duration_since(UNIX_EPOCH);
    assert!(pre_1970.is_err());
    assert_eq!(duration_to_us(pre_1970), -1234);

    let far_past = UNIX_EPOCH
        .checked_sub(Duration::from_micros(i64::MAX.cast_unsigned() + 10))
        .expect("platform supports pre-1970 far_past SystemTime");
    let err = far_past.duration_since(UNIX_EPOCH);
    assert!(err.is_err());
    assert_eq!(duration_to_us(err), -i64::MAX);
}

// covers: The clock jumps backwards
#[test]
fn monotonic_clock_handles_backward_jumps_restarts_and_concurrency() {
    let seq = Arc::new(SequenceClock::new(vec![
        500, 1_000, 1_250, 900, 1_250, 2_000,
    ]));
    let mono = MonotonicClock::new(seq, 1_000);
    assert_eq!(mono.last_time_us(), 1_000);
    assert_eq!(mono.next_us(), 1_000);
    assert_eq!(mono.last_time_us(), 1_000);
    assert_eq!(mono.next_us(), 1_000);
    assert_eq!(mono.next_us(), 1_250);
    assert_eq!(mono.last_time_us(), 1_250);
    assert_eq!(mono.next_us(), 1_250);
    assert_eq!(mono.next_us(), 1_250);
    assert_eq!(mono.next_us(), 2_000);

    // Negative initial timestamp still advances monotonically.
    let neg_clock = Arc::new(SequenceClock::new(vec![-1_000, -500, -200]));
    let neg_mono = MonotonicClock::new(neg_clock, -500);
    assert_eq!(neg_mono.next_us(), -500);
    assert_eq!(neg_mono.next_us(), -500);
    assert_eq!(neg_mono.next_us(), -200);

    // Simulated restart: inner wall clock jumped behind the saved last timestamp.
    let saved_last = mono.last_time_us();
    let jumped_back = Arc::new(SequenceClock::new(vec![1_000, 1_999, 2_001]));
    let restarted = MonotonicClock::new(jumped_back, saved_last);
    assert_eq!(restarted.last_time_us(), 2_000);
    assert_eq!(restarted.next_us(), 2_000);
    assert_eq!(restarted.next_us(), 2_000);
    assert_eq!(restarted.next_us(), 2_001);

    // Concurrent calls remain non-decreasing.
    let shared = Arc::new(MonotonicClock::new(
        Arc::new(AlternatingClock {
            base: 10_000,
            step: AtomicI64::new(0),
        }),
        10_000,
    ));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let clock = Arc::clone(&shared);
        handles.push(thread::spawn(move || {
            let mut seen = Vec::with_capacity(500);
            for _ in 0..500 {
                seen.push(clock.next_us());
            }
            seen
        }));
    }
    let mut global_max = 10_000_i64;
    for h in handles {
        let seen = h.join().unwrap();
        assert!(seen[0] >= 10_000);
        for pair in seen.windows(2) {
            assert!(pair[1] >= pair[0], "timestamp went backwards: {pair:?}");
        }
        global_max = global_max.max(*seen.last().unwrap());
    }
    assert_eq!(shared.last_time_us(), global_max);
}

#[test]
fn position_traits_and_fields() {
    let p1 = Position {
        timeline: 7,
        lsn: Lsn(42),
        inside: 0,
    };
    let p2 = p1;
    assert_eq!(p1, p2);
    assert_eq!(p1.timeline, 7);
    assert_eq!(p1.lsn, Lsn(42));
    assert_eq!(p1.inside, 0);
    assert_ne!(format!("{p1:?}"), "");

    let mut set = HashSet::new();
    assert!(set.insert(p1));
    assert!(!set.insert(p2));
}

fn entry(timeline: u64, first: u64, last: Option<u64>, lane: u32) -> TimelineEntry {
    TimelineEntry {
        timeline,
        first: Lsn(first),
        last: last.map(Lsn),
        lane,
    }
}

fn pos(timeline: u64, lsn: u64, inside: u32) -> Position {
    Position {
        timeline,
        lsn: Lsn(lsn),
        inside,
    }
}

// covers: Saving a form that was opened weeks ago, after restarts
#[test]
fn validate_position_accepts_valid_timelines_across_restarts() {
    let open = [entry(1, 1, None, 1)];
    assert_eq!(validate_position(pos(1, 1, 0), &open, Lsn(10)), Ok(()));
    assert_eq!(validate_position(pos(1, 5, 0), &open, Lsn(10)), Ok(()));
    assert_eq!(validate_position(pos(1, 10, 0), &open, Lsn(10)), Ok(()));

    // Closed final timeline ignores current_lsn.
    let closed_final = [entry(1, 1, Some(10), 1)];
    assert_eq!(
        validate_position(pos(1, 1, 0), &closed_final, Lsn(5)),
        Ok(())
    );
    assert_eq!(
        validate_position(pos(1, 10, 0), &closed_final, Lsn(5)),
        Ok(())
    );

    // Single-LSN closed timelines (first == last) are valid.
    let single_closed = [entry(1, 10, Some(10), 1)];
    assert_eq!(
        validate_position(pos(1, 10, 0), &single_closed, Lsn(10)),
        Ok(())
    );
    let single_then_open = [entry(1, 10, Some(10), 1), entry(2, 11, None, 1)];
    assert_eq!(
        validate_position(pos(1, 10, 0), &single_then_open, Lsn(11)),
        Ok(())
    );
    assert_eq!(
        validate_position(pos(2, 11, 0), &single_then_open, Lsn(11)),
        Ok(())
    );

    // Multi-timeline list simulating restarts: form opened on timeline 1 stays valid.
    let restarted = [
        entry(1, 1, Some(50), 1),
        entry(2, 51, Some(100), 1),
        entry(3, 101, None, 1),
    ];
    for lsn in [1, 12, 50] {
        assert_eq!(
            validate_position(pos(1, lsn, 0), &restarted, Lsn(150)),
            Ok(())
        );
    }
    for lsn in [51, 100] {
        assert_eq!(
            validate_position(pos(2, lsn, 0), &restarted, Lsn(150)),
            Ok(())
        );
    }
    for lsn in [101, 150] {
        assert_eq!(
            validate_position(pos(3, lsn, 0), &restarted, Lsn(150)),
            Ok(())
        );
    }
}

#[test]
fn validate_position_rejects_bad_lsn_inside_and_timeline_ids() {
    let normal = [entry(1, 10, Some(20), 1), entry(2, 21, None, 1)];
    let cases: &[(&str, Position, &[TimelineEntry], Lsn)] = &[
        ("empty timelines", pos(1, 1, 0), &[], Lsn(10)),
        ("lsn zero", pos(1, 0, 0), &normal, Lsn(30)),
        (
            "lsn at limit",
            pos(2, Lsn::LIMIT, 0),
            &normal,
            Lsn(Lsn::LIMIT),
        ),
        (
            "lsn above limit",
            pos(2, Lsn::LIMIT + 1, 0),
            &normal,
            Lsn(Lsn::LIMIT),
        ),
        ("inside 1", pos(1, 15, 1), &normal, Lsn(30)),
        ("inside max", pos(1, 15, u32::MAX), &normal, Lsn(30)),
        (
            "timeline id 0 matching pos",
            pos(0, 15, 0),
            &[entry(0, 10, None, 1)],
            Lsn(20),
        ),
        (
            "timeline id 0 in another entry",
            pos(2, 25, 0),
            &[entry(0, 10, Some(20), 1), entry(2, 21, None, 1)],
            Lsn(30),
        ),
        (
            "duplicate timeline matching pos",
            pos(1, 15, 0),
            &[entry(1, 10, Some(20), 1), entry(1, 21, None, 1)],
            Lsn(30),
        ),
        (
            "duplicate timeline not matching pos",
            pos(3, 35, 0),
            &[
                entry(1, 10, Some(15), 1),
                entry(1, 16, Some(20), 1),
                entry(3, 21, None, 1),
            ],
            Lsn(40),
        ),
        ("unknown timeline", pos(99, 15, 0), &normal, Lsn(30)),
    ];
    for &(label, p, tls, cur) in cases {
        assert_eq!(
            validate_position(p, tls, cur),
            Err(CoreError::PositionInvalid),
            "expected PositionInvalid for case: {label}"
        );
    }
}

#[test]
fn validate_position_rejects_bad_timeline_ranges() {
    let cases: &[(&str, Position, &[TimelineEntry], Lsn)] = &[
        (
            "entry first is 0",
            pos(1, 5, 0),
            &[entry(1, 0, None, 1)],
            Lsn(10),
        ),
        (
            "entry first at limit",
            pos(1, 5, 0),
            &[entry(1, Lsn::LIMIT, None, 1)],
            Lsn(Lsn::LIMIT),
        ),
        (
            "non-final entry open",
            pos(2, 25, 0),
            &[entry(1, 10, None, 1), entry(2, 21, None, 1)],
            Lsn(30),
        ),
        (
            "non-final entry last is 0",
            pos(2, 25, 0),
            &[entry(1, 10, Some(0), 1), entry(2, 21, None, 1)],
            Lsn(30),
        ),
        (
            "final entry last is 0",
            pos(1, 10, 0),
            &[entry(1, 10, Some(0), 1)],
            Lsn(30),
        ),
        (
            "non-final last at limit",
            pos(2, 25, 0),
            &[entry(1, 10, Some(Lsn::LIMIT), 1), entry(2, 21, None, 1)],
            Lsn(30),
        ),
        (
            "final last at limit",
            pos(1, 15, 0),
            &[entry(1, 10, Some(Lsn::LIMIT), 1)],
            Lsn(30),
        ),
        (
            "non-final last below first",
            pos(2, 25, 0),
            &[entry(1, 15, Some(14), 1), entry(2, 21, None, 1)],
            Lsn(30),
        ),
        (
            "final last below first",
            pos(1, 15, 0),
            &[entry(1, 15, Some(14), 1)],
            Lsn(30),
        ),
        (
            "touching prev_last == first",
            pos(2, 25, 0),
            &[entry(1, 10, Some(20), 1), entry(2, 20, None, 1)],
            Lsn(30),
        ),
        (
            "overlapping prev_last > first",
            pos(2, 25, 0),
            &[entry(1, 10, Some(22), 1), entry(2, 20, None, 1)],
            Lsn(30),
        ),
    ];
    for &(label, p, tls, cur) in cases {
        assert_eq!(
            validate_position(p, tls, cur),
            Err(CoreError::PositionInvalid),
            "expected PositionInvalid for case: {label}"
        );
    }
}

#[test]
fn validate_position_rejects_bad_timeline_bounds() {
    let normal = [entry(1, 10, Some(20), 1), entry(2, 21, None, 1)];
    let closed_final = [entry(1, 10, Some(20), 1)];
    let cases: &[(&str, Position, &[TimelineEntry], Lsn)] = &[
        ("lsn before entry first", pos(1, 9, 0), &normal, Lsn(30)),
        (
            "lsn after earlier closed last",
            pos(1, 21, 0),
            &normal,
            Lsn(30),
        ),
        (
            "lsn after final closed last",
            pos(1, 21, 0),
            &closed_final,
            Lsn(30),
        ),
        (
            "lsn after current on open final",
            pos(2, 31, 0),
            &normal,
            Lsn(30),
        ),
        (
            "current below open final first",
            pos(2, 21, 0),
            &normal,
            Lsn(20),
        ),
        ("current zero on open final", pos(2, 21, 0), &normal, Lsn(0)),
        (
            "current zero with closed pos and open final",
            pos(1, 15, 0),
            &normal,
            Lsn(0),
        ),
        (
            "current at limit with open pos and open final",
            pos(2, 21, 0),
            &normal,
            Lsn(Lsn::LIMIT),
        ),
        (
            "current max with open pos and open final",
            pos(2, 21, 0),
            &normal,
            Lsn(u64::MAX),
        ),
        (
            "current at limit with closed pos and open final",
            pos(1, 15, 0),
            &normal,
            Lsn(Lsn::LIMIT),
        ),
        (
            "current max with closed pos and open final",
            pos(1, 15, 0),
            &normal,
            Lsn(u64::MAX),
        ),
    ];
    for &(label, p, tls, cur) in cases {
        assert_eq!(
            validate_position(p, tls, cur),
            Err(CoreError::PositionInvalid),
            "expected PositionInvalid for case: {label}"
        );
    }
}
