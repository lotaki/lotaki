//! Integration tests for `lotaki-schema` core types, arithmetic, time zones, traits, and errors.

use lotaki_core::home::HomeError;
use lotaki_core::row::{ColumnType, RowError, ScalarType};
use lotaki_schema::{
    AddPeopleFlag, AppColumn, AppColumnType, AppIndex, AppLink, AppSchema, AppTable, Choice,
    ChoiceDef, Column, ColumnProtection, Date, DateRangeError, Decimal, DurationRangeError,
    DurationSpan, False, Guarded, Id, IdAssigner, InApp, Link, LinksInApp, MeaningSpec, MergeMode,
    NamedSpec, NoPeople, OnePeople, PersonTable, Scale, SchemaError, SourceFile, Table, Time, True,
    UnroundedDecimal, ValidScale, Zone, check_person_table, days, hours, minutes, people_ok,
    seconds, try_days, try_hours, try_minutes, try_seconds,
};
use lotaki_store::key::{Decimal as CoreDecimal, KeyError};
use std::collections::{BTreeSet, HashSet};
use std::error::Error;
use std::fmt::{Debug, Display};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind};
use std::panic::catch_unwind;
use std::str::FromStr;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TEN_POW_38_MINUS_1: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;
const TEN_POW_38: i128 = 100_000_000_000_000_000_000_000_000_000_000_000_000;
const TEN_POW_37: i128 = 10_000_000_000_000_000_000_000_000_000_000_000_000;
const FACTOR_FOR_10_POW_76_MINUS_1: i128 = 990_099_009_900_990_099_009_900_990_099_009_901;
const FACTOR_FOR_HALF_CARRY_38: i128 = 11_764_705_882_352_941_176_470_588_235_294_117_647;

const MIN_DATE_DAYS: i32 = -719_162;
const MAX_DATE_DAYS: i32 = 2_932_896;

const CONST_DATE_MIN: Result<Date, DateRangeError> = Date::from_days_since_epoch(MIN_DATE_DAYS);
const CONST_DATE_MAX: Result<Date, DateRangeError> = Date::from_days_since_epoch(MAX_DATE_DAYS);
const CONST_DATE_LOW: Result<Date, DateRangeError> = Date::from_days_since_epoch(MIN_DATE_DAYS - 1);
const CONST_DATE_HIGH: Result<Date, DateRangeError> =
    Date::from_days_since_epoch(MAX_DATE_DAYS + 1);

const MAX_SEC: i64 = i64::MAX / 1_000_000;
const MIN_SEC: i64 = i64::MIN / 1_000_000;
const MAX_MIN: i64 = i64::MAX / 60_000_000;
const MIN_MIN: i64 = i64::MIN / 60_000_000;
const MAX_HOUR: i64 = i64::MAX / 3_600_000_000;
const MIN_HOUR: i64 = i64::MIN / 3_600_000_000;
const MAX_DAY: i64 = i64::MAX / 86_400_000_000;
const MIN_DAY: i64 = i64::MIN / 86_400_000_000;

const CONST_TRY_SEC_MAX: Result<DurationSpan, DurationRangeError> = try_seconds(MAX_SEC);
const CONST_TRY_SEC_MIN: Result<DurationSpan, DurationRangeError> = try_seconds(MIN_SEC);
const CONST_TRY_SEC_OVER: Result<DurationSpan, DurationRangeError> = try_seconds(MAX_SEC + 1);
const CONST_TRY_SEC_UNDER: Result<DurationSpan, DurationRangeError> = try_seconds(MIN_SEC - 1);
const CONST_TRY_MIN_MAX: Result<DurationSpan, DurationRangeError> = try_minutes(MAX_MIN);
const CONST_TRY_MIN_MIN: Result<DurationSpan, DurationRangeError> = try_minutes(MIN_MIN);
const CONST_TRY_MIN_OVER: Result<DurationSpan, DurationRangeError> = try_minutes(MAX_MIN + 1);
const CONST_TRY_MIN_UNDER: Result<DurationSpan, DurationRangeError> = try_minutes(MIN_MIN - 1);
const CONST_TRY_HOUR_MAX: Result<DurationSpan, DurationRangeError> = try_hours(MAX_HOUR);
const CONST_TRY_HOUR_MIN: Result<DurationSpan, DurationRangeError> = try_hours(MIN_HOUR);
const CONST_TRY_HOUR_OVER: Result<DurationSpan, DurationRangeError> = try_hours(MAX_HOUR + 1);
const CONST_TRY_HOUR_UNDER: Result<DurationSpan, DurationRangeError> = try_hours(MIN_HOUR - 1);
const CONST_TRY_DAY_MAX: Result<DurationSpan, DurationRangeError> = try_days(MAX_DAY);
const CONST_TRY_DAY_MIN: Result<DurationSpan, DurationRangeError> = try_days(MIN_DAY);
const CONST_TRY_DAY_OVER: Result<DurationSpan, DurationRangeError> = try_days(MAX_DAY + 1);
const CONST_TRY_DAY_UNDER: Result<DurationSpan, DurationRangeError> = try_days(MIN_DAY - 1);

#[track_caller]
fn must_ok<T: Debug, E: Debug>(res: Result<T, E>, label: &str) -> T {
    res.unwrap_or_else(|err| panic!("{label}: expected Ok, got {err:?}"))
}

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn dec<const S: u8>(unscaled: i128) -> Decimal<S>
where
    Scale<S>: ValidScale,
{
    must_ok(
        Decimal::<S>::from_unscaled(unscaled),
        "Decimal::from_unscaled",
    )
}

fn parse_dec<const S: u8>(text: &str) -> Decimal<S>
where
    Scale<S>: ValidScale,
{
    must_ok(Decimal::<S>::from_str(text), text)
}

fn assert_panics<F: FnOnce() + std::panic::UnwindSafe>(label: &str, f: F) {
    assert!(
        catch_unwind(f).is_err(),
        "{label}: expected panic on overflow"
    );
}

struct CircularA {
    _b: Link<CircularB>,
}

struct CircularB {
    _a: Link<CircularA>,
}

struct NonCopyTable;

fn clone_via_trait<T: Clone>(value: &T) -> T {
    value.clone()
}
fn assert_id_traits<T: Clone + Copy + Eq + Ord + Hash + Debug + Display + Default + FromStr>() {}
fn assert_link_traits<T: Clone + Copy + Eq + Ord + Hash + Debug + Display + FromStr>() {}
fn assert_error_traits<T: Error + Display + Debug>(err: &T) -> String {
    let disp = err.to_string();
    assert_ne!(disp, "");
    disp
}

#[test]
fn id_new_uniqueness_v7_bits_and_monotonic_order() {
    let count = 5_000_usize;
    let mut ids = Vec::with_capacity(count);
    let mut hash_set = HashSet::with_capacity(count);
    let mut btree_set = BTreeSet::new();
    let mut rand_set: HashSet<[u8; 8]> = HashSet::with_capacity(200);

    for i in 0..count {
        let id = Id::<CircularA>::new();
        let bytes = id.as_bytes();
        assert_eq!(bytes[6] >> 4, 7, "UUID version nibble must be 7");
        assert_eq!(bytes[8] >> 6, 2, "UUID variant top bits must be 10");
        if i < 200 {
            let rand_bytes = [
                bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14],
                bytes[15],
            ];
            let tail_bytes = [
                bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
            ];
            assert_ne!(tail_bytes, [0_u8; 7], "random bytes must not be all 0");
            assert_ne!(tail_bytes, [1_u8; 7], "random bytes must not be all 1");
            rand_set.insert(rand_bytes);
        }
        ids.push(id);
        assert!(hash_set.insert(id), "Id::new produced duplicate in HashSet");
        assert!(
            btree_set.insert(id),
            "Id::new produced duplicate in BTreeSet"
        );
    }

    assert_eq!(rand_set.len(), 200);
    assert_eq!(hash_set.len(), count);
    assert_eq!(btree_set.len(), count);
    for pair in ids.windows(2) {
        assert!(
            pair[0] < pair[1],
            "sequential Id::new values must strictly increase"
        );
    }
}

fn unix_ms_from_id<T>(id: Id<T>) -> u64 {
    let bytes = id.as_bytes();
    u64::from_be_bytes([
        0, 0, bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5],
    ])
}

fn now_unix_ms() -> u64 {
    let since_epoch = must_ok(
        SystemTime::now().duration_since(UNIX_EPOCH),
        "system clock before unix epoch",
    );
    must_ok(u64::try_from(since_epoch.as_millis()), "unix ms fits u64")
}

#[test]
fn id_new_no_permanent_drift_after_burst() {
    let mut prev = Id::<CircularA>::new();
    let bytes = prev.as_bytes();
    assert_eq!(bytes[6] >> 4, 7, "UUID version nibble must be 7");
    assert_eq!(bytes[8] >> 6, 2, "UUID variant top bits must be 10");

    for _ in 1..20_000_usize {
        let id = Id::<CircularA>::new();
        let bytes = id.as_bytes();
        assert_eq!(bytes[6] >> 4, 7, "UUID version nibble must be 7");
        assert_eq!(bytes[8] >> 6, 2, "UUID variant top bits must be 10");
        assert!(prev < id, "burst Id::new values must strictly increase");
        prev = id;
    }

    thread::sleep(Duration::from_millis(60));
    let wall_before = now_unix_ms();
    let id_after = Id::<CircularA>::new();
    let wall_after = now_unix_ms();

    let after_bytes = id_after.as_bytes();
    assert_eq!(after_bytes[6] >> 4, 7, "UUID version nibble must be 7");
    assert_eq!(after_bytes[8] >> 6, 2, "UUID variant top bits must be 10");
    assert!(prev < id_after, "post-sleep Id::new must sort after burst");

    let id_ms = unix_ms_from_id(id_after);
    assert!(
        (wall_before..=wall_after).contains(&id_ms),
        "expected id_ms ({id_ms}) within wall clock [{wall_before}, {wall_after}]"
    );
}

#[test]
fn id_new_advances_timestamp_after_sleep() {
    let id1 = Id::<CircularA>::new();
    thread::sleep(Duration::from_millis(60));
    let id2 = Id::<CircularA>::new();

    for id in [id1, id2] {
        let bytes = id.as_bytes();
        assert_eq!(bytes[6] >> 4, 7, "UUID version nibble must be 7");
        assert_eq!(bytes[8] >> 6, 2, "UUID variant top bits must be 10");
    }

    let ms1 = unix_ms_from_id(id1);
    let ms2 = unix_ms_from_id(id2);
    assert!(
        ms2 >= ms1 + 40,
        "expected ms2 ({ms2}) >= ms1 + 40 ({})",
        ms1 + 40
    );
    assert!(id1 < id2, "later Id::new value must sort after earlier one");
}

#[test]
fn id_new_multithread_uniqueness() {
    let threads = 8_usize;
    let per_thread = 500_usize;
    let mut handles = Vec::with_capacity(threads);

    for _ in 0..threads {
        handles.push(thread::spawn(move || {
            let mut batch = Vec::with_capacity(per_thread);
            for _ in 0..per_thread {
                batch.push(Id::<CircularA>::new());
            }
            batch
        }));
    }

    let mut seen = HashSet::with_capacity(threads * per_thread);
    for handle in handles {
        let batch = must_ok(handle.join(), "join id generator thread");
        for id in batch {
            let bytes = id.as_bytes();
            assert_eq!(bytes[6] >> 4, 7, "UUID version nibble must be 7");
            assert_eq!(bytes[8] >> 6, 2, "UUID variant top bits must be 10");
            assert!(seen.insert(id), "concurrent Id::new produced duplicate");
        }
    }
    assert_eq!(seen.len(), threads * per_thread);
}

#[test]
fn id_default_produces_valid_unique_v7_ids() {
    let mut prev = Id::<CircularA>::default();
    let mut seen = HashSet::new();
    let bytes0 = prev.as_bytes();
    assert_eq!(bytes0[6] >> 4, 7);
    assert_eq!(bytes0[8] >> 6, 2);
    seen.insert(prev);

    for _ in 0..16 {
        let next = Id::<CircularA>::default();
        let bytes = next.as_bytes();
        assert_eq!(bytes[6] >> 4, 7);
        assert_eq!(bytes[8] >> 6, 2);
        assert!(prev < next);
        assert!(seen.insert(next));
        prev = next;
    }
}

#[test]
fn id_and_link_bytes_display_debug_and_ord() {
    assert_id_traits::<Id<CircularA>>();
    assert_id_traits::<Id<CircularB>>();
    assert_link_traits::<Link<CircularA>>();
    assert_link_traits::<Link<CircularB>>();

    let sample = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0x7c, 0xde, 0x8f, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
        0xcd,
    ];
    let expected = "01234567-89ab-7cde-8f01-23456789abcd";
    let id = Id::<CircularA>::from_bytes(sample);
    let copied = id;
    let cloned = clone_via_trait(&id);
    assert_eq!(id.as_bytes(), &sample);
    assert_eq!(copied, id);
    assert_eq!(cloned, id);
    assert_eq!(id.to_string(), expected);
    assert_eq!(format!("{id:?}"), format!("Id({expected})"));

    let zero = Id::<CircularA>::from_bytes([0; 16]);
    let all_ff = Id::<CircularA>::from_bytes([0xff; 16]);
    assert_eq!(zero.to_string(), "00000000-0000-0000-0000-000000000000");
    assert_eq!(all_ff.to_string(), "ffffffff-ffff-ffff-ffff-ffffffffffff");
    assert_eq!(zero.to_string().len(), 36);

    let link = Link::from(id);
    let link_copy = link;
    let link_clone = clone_via_trait(&link);
    assert_eq!(link.id(), id);
    assert_eq!(link_copy, link);
    assert_eq!(link_clone, link);
    assert_eq!(link.to_string(), expected);
    assert_eq!(format!("{link:?}"), format!("Link({expected})"));

    let first_lo =
        Id::<CircularA>::from_bytes([0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff]);
    let first_hi =
        Id::<CircularA>::from_bytes([0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00]);
    let first_7f = Id::<CircularA>::from_bytes([0x7f; 16]);
    let first_80 = Id::<CircularA>::from_bytes([0x80; 16]);
    let last_lo =
        Id::<CircularA>::from_bytes([0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x7f]);
    let last_hi =
        Id::<CircularA>::from_bytes([0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80]);

    assert!(first_lo < first_hi);
    assert!(first_7f < first_80);
    assert!(last_lo < last_hi);
    assert!(Link::from(first_lo) < Link::from(first_hi));
    assert!(Link::from(last_lo) < Link::from(last_hi));
    assert_eq!(hash_of(&id), hash_of(&copied));
    assert_ne!(hash_of(&first_lo), hash_of(&first_hi));
    assert_ne!(Link::from(first_lo), Link::from(first_hi));
    assert_eq!(hash_of(&link), hash_of(&link_copy));
    assert_ne!(
        hash_of(&Link::from(first_lo)),
        hash_of(&Link::from(first_hi))
    );

    let mut btree = BTreeSet::new();
    btree.insert(Link::from(first_hi));
    btree.insert(Link::from(first_lo));
    assert_eq!(btree.iter().next().copied(), Some(Link::from(first_lo)));

    let mut hash_set = HashSet::new();
    assert!(hash_set.insert(Link::from(last_lo)));
    assert!(hash_set.insert(Link::from(last_hi)));
    assert!(!hash_set.insert(Link::from(last_lo)));
}

#[test]
fn id_and_link_from_str_valid_and_invalid() {
    let expected_bytes = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0x7c, 0xde, 0x8f, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
        0xcd,
    ];
    for text in [
        "01234567-89ab-7cde-8f01-23456789abcd",
        "01234567-89AB-7CDE-8F01-23456789ABCD",
        "01234567-89aB-7CdE-8f01-23456789AbCd",
    ] {
        let parsed = must_ok(Id::<CircularB>::from_str(text), text);
        assert_eq!(parsed.as_bytes(), &expected_bytes);
        let parsed_link = must_ok(Link::<CircularB>::from_str(text), text);
        assert_eq!(parsed_link.id(), parsed);
    }

    assert_eq!(
        must_ok(
            Id::<CircularA>::from_str("00000000-0000-0000-0000-000000000000"),
            "zeros"
        )
        .as_bytes(),
        &[0x00; 16]
    );
    assert_eq!(
        must_ok(
            Id::<CircularA>::from_str("99999999-9999-9999-9999-999999999999"),
            "nines"
        )
        .as_bytes(),
        &[0x99; 16]
    );
    assert_eq!(
        must_ok(
            Id::<CircularA>::from_str("ffffffff-ffff-ffff-ffff-ffffffffffff"),
            "lower f"
        )
        .as_bytes(),
        &[0xff; 16]
    );
    assert_eq!(
        must_ok(
            Id::<CircularA>::from_str("FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF"),
            "upper f"
        )
        .as_bytes(),
        &[0xff; 16]
    );

    let invalid_cases = [
        "",
        "01234567-89ab-7cde-8f01-23456789abc",
        "01234567-89ab-7cde-8f01-23456789abcde",
        "0123456789ab7cde8f0123456789abcd",
        "0123456-789ab-7cde-8f01-23456789abcd",
        "01234567-89a-b7cde-8f01-23456789abcd",
        "01234567-89ab-7cd-e8f01-23456789abcd",
        "01234567-89ab-7cde-8f0-123456789abcd",
        "01234567_89ab-7cde-8f01-23456789abcd",
        "01234567089ab-7cde-8f01-23456789abcd",
        "01234567-89ab-7cde-8f01-23456789abcg",
        "01234567-89ab-7cde-8f01-23456789abcG",
        "01234567-89ab-7cde-8f01-23456789abcz",
        "01234567-89ab-7cde-8f01-23456789abc/",
        "01234567-89ab-7cde-8f01-23456789abc:",
        "01234567-89ab-7cde-8f01-23456789abc`",
        "01234567-89ab-7cde-8f01-23456789abc@",
        "01234567-89ab-7cde-8f01-23456789ab\u{00e9}",
        "01234567-89ab-7cde-8f01-23456789abc\u{00e9}",
        " 01234567-89ab-7cde-8f01-23456789abcd",
        "01234567-89ab-7cde-8f01-23456789abcd ",
        "01234567-89ab-7cde-8f01-23456789abcd\n",
    ];
    for bad in invalid_cases {
        assert_eq!(
            Id::<CircularA>::from_str(bad),
            Err(SchemaError::InvalidId),
            "id {bad:?}"
        );
        assert_eq!(
            Link::<CircularA>::from_str(bad),
            Err(SchemaError::InvalidId),
            "link {bad:?}"
        );
    }
}

#[test]
fn guarded_variants_and_traits() {
    let shown = Guarded::Shown(42_i64);
    assert_eq!(shown.shown(), Some(&42));
    assert!(!shown.is_hidden());
    assert!(!shown.is_erased());
    assert_eq!(shown.into_shown(), Some(42));

    let hidden = Guarded::<i64>::Hidden;
    assert_eq!(hidden.shown(), None);
    assert!(hidden.is_hidden());
    assert!(!hidden.is_erased());
    assert_eq!(hidden.into_shown(), None);

    let erased = Guarded::<i64>::Erased;
    assert_eq!(erased.shown(), None);
    assert!(!erased.is_hidden());
    assert!(erased.is_erased());
    assert_eq!(erased.into_shown(), None);

    let opt_some = Guarded::Shown(Some(7_i64));
    let opt_none = Guarded::<Option<i64>>::Shown(None);
    let opt_hidden = Guarded::<Option<i64>>::Hidden;
    let opt_erased = Guarded::<Option<i64>>::Erased;

    assert_eq!(opt_some.shown(), Some(&Some(7)));
    assert_eq!(opt_none.shown(), Some(&None));
    assert_eq!(opt_hidden.shown(), None);
    assert_eq!(opt_erased.shown(), None);
    assert!(!opt_none.is_hidden());
    assert!(!opt_none.is_erased());
    assert!(opt_hidden.is_hidden());
    assert!(!opt_hidden.is_erased());
    assert!(!opt_erased.is_hidden());
    assert!(opt_erased.is_erased());
    assert_eq!(opt_some.clone(), opt_some);
    assert_ne!(opt_some, opt_none);
    assert_ne!(opt_hidden, opt_erased);
    assert_ne!(format!("{opt_some:?}"), "");

    let mut set = HashSet::new();
    set.insert(opt_some.clone());
    set.insert(opt_none.clone());
    set.insert(opt_hidden.clone());
    set.insert(opt_erased.clone());
    assert_eq!(set.len(), 4);
    assert_eq!(opt_some.into_shown(), Some(Some(7)));
    assert_eq!(opt_none.into_shown(), Some(None));
    assert_eq!(opt_hidden.into_shown(), None);
    assert_eq!(opt_erased.into_shown(), None);
}

#[test]
fn decimal_scale_bounds_and_core_round_trip() {
    assert_eq!(Decimal::<0>::SCALE, 0);
    assert_eq!(Decimal::<2>::SCALE, 2);
    assert_eq!(Decimal::<6>::SCALE, 6);
    assert_eq!(Decimal::<38>::SCALE, 38);

    for val in [0_i128, 1, -1, TEN_POW_38_MINUS_1, -TEN_POW_38_MINUS_1] {
        let d0 = must_ok(Decimal::<0>::from_unscaled(val), "scale 0");
        assert_eq!(d0.unscaled(), val);
        assert_eq!(must_ok(Decimal::<0>::from_core(d0.to_core()), "core 0"), d0);

        let d2 = must_ok(Decimal::<2>::from_unscaled(val), "scale 2");
        assert_eq!(d2.unscaled(), val);
        assert_eq!(must_ok(Decimal::<2>::from_core(d2.to_core()), "core 2"), d2);

        let d6 = must_ok(Decimal::<6>::from_unscaled(val), "scale 6");
        assert_eq!(d6.unscaled(), val);
        assert_eq!(must_ok(Decimal::<6>::from_core(d6.to_core()), "core 6"), d6);

        let d38 = must_ok(Decimal::<38>::from_unscaled(val), "scale 38");
        assert_eq!(d38.unscaled(), val);
        assert_eq!(
            must_ok(Decimal::<38>::from_core(d38.to_core()), "core 38"),
            d38
        );
    }

    assert_eq!(
        Decimal::<0>::from_unscaled(TEN_POW_38),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Decimal::<0>::from_unscaled(-TEN_POW_38),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Decimal::<38>::from_unscaled(TEN_POW_38),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Decimal::<38>::from_unscaled(-TEN_POW_38),
        Err(SchemaError::Overflow)
    );

    let core_s3 = must_ok(CoreDecimal::new(1234, 3), "core s3");
    assert_eq!(
        Decimal::<2>::from_core(core_s3),
        Err(SchemaError::ScaleMismatch {
            expected: 2,
            found: 3
        })
    );
    let core_s0 = must_ok(CoreDecimal::new(42, 0), "core s0");
    assert_eq!(
        Decimal::<38>::from_core(core_s0),
        Err(SchemaError::ScaleMismatch {
            expected: 38,
            found: 0
        })
    );
    let core_s1 = must_ok(CoreDecimal::new(1, 1), "core s1");
    assert_eq!(
        Decimal::<0>::from_core(core_s1),
        Err(SchemaError::ScaleMismatch {
            expected: 0,
            found: 1
        })
    );
}

#[test]
fn decimal_checked_arithmetic_and_operators() {
    let max = dec::<2>(TEN_POW_38_MINUS_1);
    let min = dec::<2>(-TEN_POW_38_MINUS_1);
    let zero = dec::<2>(0);
    let one = dec::<2>(1);
    let neg_one = dec::<2>(-1);

    assert_eq!(max.checked_add(zero), Ok(max));
    assert_eq!(min.checked_add(zero), Ok(min));
    assert_eq!(dec::<2>(1999).checked_add(dec::<2>(-5)), Ok(dec::<2>(1994)));
    assert_eq!(max.checked_add(one), Err(SchemaError::Overflow));
    assert_eq!(min.checked_add(neg_one), Err(SchemaError::Overflow));

    assert_eq!(max.checked_sub(zero), Ok(max));
    assert_eq!(min.checked_sub(zero), Ok(min));
    assert_eq!(dec::<2>(1999).checked_sub(dec::<2>(2004)), Ok(dec::<2>(-5)));
    assert_eq!(min.checked_sub(one), Err(SchemaError::Overflow));
    assert_eq!(max.checked_sub(neg_one), Err(SchemaError::Overflow));

    assert_eq!(zero.checked_neg(), Ok(zero));
    assert_eq!(one.checked_neg(), Ok(neg_one));
    assert_eq!(neg_one.checked_neg(), Ok(one));
    assert_eq!(max.checked_neg(), Ok(min));
    assert_eq!(min.checked_neg(), Ok(max));

    assert_eq!(dec::<2>(1999).checked_mul_int(3), Ok(dec::<2>(5997)));
    assert_eq!(dec::<2>(1999).checked_mul_int(-3), Ok(dec::<2>(-5997)));
    assert_eq!(max.checked_mul_int(0), Ok(zero));
    assert_eq!(max.checked_mul_int(1), Ok(max));
    assert_eq!(max.checked_mul_int(-1), Ok(min));
    assert_eq!(
        one.checked_mul_int(i64::MAX),
        Ok(dec::<2>(i128::from(i64::MAX)))
    );
    assert_eq!(
        one.checked_mul_int(i64::MIN),
        Ok(dec::<2>(i128::from(i64::MIN)))
    );
    assert_eq!(max.checked_mul_int(2), Err(SchemaError::Overflow));
    assert_eq!(min.checked_mul_int(2), Err(SchemaError::Overflow));
    assert_eq!(max.checked_mul_int(i64::MAX), Err(SchemaError::Overflow));
    assert_eq!(max.checked_mul_int(i64::MIN), Err(SchemaError::Overflow));
    assert_eq!(min.checked_mul_int(i64::MIN), Err(SchemaError::Overflow));

    assert_eq!(dec::<2>(1999) + dec::<2>(5), dec::<2>(2004));
    assert_eq!(dec::<2>(1999) - dec::<2>(2004), dec::<2>(-5));
    assert_eq!(-max, min);
    assert_eq!(-min, max);
    assert_eq!(-zero, zero);
    assert_eq!(dec::<2>(1999) * 3, dec::<2>(5997));
    assert_eq!(one * i64::MIN, dec::<2>(i128::from(i64::MIN)));

    assert_panics("Decimal add overflow", move || {
        let _ = max + one;
    });
    assert_panics("Decimal add underflow", move || {
        let _ = min + neg_one;
    });
    assert_panics("Decimal sub underflow", move || {
        let _ = min - one;
    });
    assert_panics("Decimal sub overflow", move || {
        let _ = max - neg_one;
    });
    assert_panics("Decimal mul overflow", move || {
        let _ = max * 2;
    });
    assert_panics("Decimal mul i64::MIN overflow", move || {
        let _ = min * i64::MIN;
    });
    assert_panics("Decimal mul i64::MAX overflow", move || {
        let _ = max * i64::MAX;
    });
}

#[test]
fn decimal_ordering_and_hashing() {
    let vals = [-TEN_POW_38_MINUS_1, -100, -1, 0, 1, 100, TEN_POW_38_MINUS_1];
    let mut btree2 = BTreeSet::new();
    let mut hash2 = HashSet::new();
    for v in vals {
        let d = dec::<2>(v);
        btree2.insert(d);
        hash2.insert(d);
    }
    let ordered: Vec<i128> = btree2.iter().map(|d| d.unscaled()).collect();
    assert_eq!(ordered, vals);
    assert_eq!(hash2.len(), vals.len());
    assert!(dec::<0>(-5) < dec::<0>(0));
    assert!(dec::<6>(0) < dec::<6>(1));
    assert!(dec::<38>(-1) < dec::<38>(1));
    assert_eq!(
        dec::<2>(50).partial_cmp(&dec::<2>(50)),
        Some(std::cmp::Ordering::Equal)
    );
    assert_eq!(hash_of(&dec::<2>(50)), hash_of(&dec::<2>(50)));
}

#[test]
fn decimal_display_and_from_str() {
    assert_eq!(dec::<2>(1999).to_string(), "19.99");
    assert_eq!(dec::<2>(-5).to_string(), "-0.05");
    assert_eq!(dec::<2>(5).to_string(), "0.05");
    assert_eq!(dec::<2>(0).to_string(), "0.00");
    assert_eq!(dec::<0>(0).to_string(), "0");
    assert_eq!(dec::<0>(42).to_string(), "42");
    assert_eq!(dec::<0>(-7).to_string(), "-7");
    assert_eq!(dec::<6>(1_234_567).to_string(), "1.234567");
    assert_eq!(dec::<6>(-1).to_string(), "-0.000001");
    assert_eq!(dec::<38>(1).to_string(), format!("0.{}1", "0".repeat(37)));
    assert_eq!(dec::<38>(-1).to_string(), format!("-0.{}1", "0".repeat(37)));
    assert_eq!(
        dec::<38>(TEN_POW_38_MINUS_1).to_string(),
        format!("0.{}", "9".repeat(38))
    );
    assert_eq!(
        dec::<38>(-TEN_POW_38_MINUS_1).to_string(),
        format!("-0.{}", "9".repeat(38))
    );

    assert_eq!(parse_dec::<2>("19"), dec::<2>(1900));
    assert_eq!(parse_dec::<2>("-19"), dec::<2>(-1900));
    assert_eq!(parse_dec::<2>("19.99"), dec::<2>(1999));
    assert_eq!(parse_dec::<2>("19.9"), dec::<2>(1990));
    assert_eq!(parse_dec::<2>("-0.05"), dec::<2>(-5));
    let neg_zero_2 = parse_dec::<2>("-0.00");
    assert_eq!(neg_zero_2.unscaled(), 0);
    assert_eq!(neg_zero_2.to_string(), "0.00");
    assert_eq!(parse_dec::<0>("-0").unscaled(), 0);
    assert_eq!(parse_dec::<0>("0"), dec::<0>(0));
    assert_eq!(
        parse_dec::<0>(&"9".repeat(38)),
        dec::<0>(TEN_POW_38_MINUS_1)
    );
    assert_eq!(
        parse_dec::<2>(&format!("{}.99", "9".repeat(36))),
        dec::<2>(TEN_POW_38_MINUS_1)
    );
    assert_eq!(
        parse_dec::<38>(&format!("0.{}", "9".repeat(38))),
        dec::<38>(TEN_POW_38_MINUS_1)
    );
    assert_eq!(
        parse_dec::<38>(&format!("-0.{}1", "0".repeat(37))),
        dec::<38>(-1)
    );

    for bad in [
        "19.990",
        "+1",
        "+1.00",
        "00.5",
        "05",
        "-05",
        "19.",
        ".5",
        "1e2",
        "1E2",
        "-",
        "",
        "19.9 ",
        " 19.9",
        "1_000.00",
        "\u{0661}\u{0662}.\u{0663}\u{0664}",
        "12.\u{0663}4",
    ] {
        assert_eq!(
            Decimal::<2>::from_str(bad),
            Err(SchemaError::InvalidDecimal),
            "{bad:?}"
        );
    }
    assert_eq!(
        Decimal::<0>::from_str("19.0"),
        Err(SchemaError::InvalidDecimal)
    );

    let over_39 = format!("1{}", "0".repeat(38));
    assert_eq!(Decimal::<0>::from_str(&over_39), Err(SchemaError::Overflow));
    assert_eq!(
        Decimal::<0>::from_str(&format!("-{over_39}")),
        Err(SchemaError::Overflow)
    );
    let over_s2 = format!("1{}", "0".repeat(37));
    assert_eq!(Decimal::<2>::from_str(&over_s2), Err(SchemaError::Overflow));
    assert_eq!(Decimal::<38>::from_str("1"), Err(SchemaError::Overflow));
}

#[test]
fn unrounded_decimal_exact_product_display_and_zero_norm() {
    let max38 = dec::<38>(TEN_POW_38_MINUS_1);
    let max0 = dec::<0>(TEN_POW_38_MINUS_1);
    let expected_sq_digits = format!("{}8{}1", "9".repeat(37), "0".repeat(37));

    let prod_s76: UnroundedDecimal = max38.times(max38);
    assert_eq!(prod_s76.scale(), 76);
    assert_eq!(prod_s76.to_string(), format!("0.{expected_sq_digits}"));

    let prod_s0 = max0.times(max0);
    assert_eq!(prod_s0.scale(), 0);
    assert_eq!(prod_s0.to_string(), expected_sq_digits);

    let neg_prod = dec::<38>(-1).times(dec::<38>(1));
    assert_eq!(neg_prod.scale(), 76);
    assert_eq!(neg_prod.to_string(), format!("-0.{}1", "0".repeat(75)));
    let pos_prod = dec::<38>(-1).times(dec::<38>(-1));
    assert_eq!(pos_prod.to_string(), format!("0.{}1", "0".repeat(75)));
    assert_ne!(neg_prod, pos_prod);

    let neg_zero = dec::<1>(-15).times(dec::<1>(0));
    let pos_zero = dec::<1>(15).times(dec::<1>(0));
    let pure_zero = dec::<1>(0).times(dec::<1>(0));
    assert_eq!(neg_zero, pure_zero);
    assert_eq!(pos_zero, pure_zero);
    assert_eq!(hash_of(&neg_zero), hash_of(&pure_zero));
    assert_eq!(neg_zero.to_string(), "0.00");
    assert_eq!(dec::<0>(0).times(dec::<0>(0)).to_string(), "0");

    let one_fifty_s2 = dec::<2>(150).times(dec::<0>(1));
    let one_fifty_s1 = dec::<1>(15).times(dec::<0>(1));
    assert_ne!(one_fifty_s2, one_fifty_s1);
    assert_ne!(
        dec::<2>(0).times(dec::<0>(0)),
        dec::<1>(0).times(dec::<0>(0))
    );
}

#[test]
fn unrounded_decimal_checked_mul_boundaries_and_overflow() {
    let chained = must_ok(
        dec::<1>(15).times(dec::<1>(20)).checked_mul(dec::<2>(300)),
        "chained mul",
    );
    assert_eq!(chained.scale(), 4);
    assert_eq!(chained.to_string(), "9.0000");

    let max_76_minus_1 = must_ok(
        dec::<0>(TEN_POW_38_MINUS_1)
            .times(dec::<0>(FACTOR_FOR_10_POW_76_MINUS_1))
            .checked_mul(dec::<0>(101)),
        "exact 10^76 - 1",
    );
    assert_eq!(max_76_minus_1.to_string(), "9".repeat(76));

    let exact_10_pow_76 = dec::<0>(TEN_POW_37)
        .times(dec::<0>(TEN_POW_37))
        .checked_mul(dec::<0>(100));
    assert_eq!(exact_10_pow_76, Err(SchemaError::Overflow));
    assert_eq!(
        dec::<0>(TEN_POW_37)
            .times(dec::<0>(21_359_870_359_209_100_823_951))
            .checked_mul(dec::<0>(TEN_POW_37)),
        Err(SchemaError::Overflow)
    );

    let ok_99_pow_74 = must_ok(
        dec::<0>(TEN_POW_37)
            .times(dec::<0>(TEN_POW_37))
            .checked_mul(dec::<0>(99)),
        "99 * 10^74",
    );
    assert_eq!(ok_99_pow_74.to_string(), format!("99{}", "0".repeat(74)));

    let sq = dec::<0>(TEN_POW_38_MINUS_1).times(dec::<0>(TEN_POW_38_MINUS_1));
    assert_eq!(sq.checked_mul(dec::<0>(10)), Err(SchemaError::Overflow));
    assert_eq!(
        sq.checked_mul(dec::<0>(TEN_POW_38_MINUS_1)),
        Err(SchemaError::Overflow)
    );

    assert_eq!(
        dec::<38>(0).times(dec::<38>(1)).checked_mul(dec::<1>(0)),
        Err(SchemaError::Overflow)
    );

    let zero_s76 = must_ok(
        dec::<38>(1).times(dec::<38>(1)).checked_mul(dec::<0>(0)),
        "zero at scale 76",
    );
    assert_eq!(zero_s76.scale(), 76);
    assert_eq!(zero_s76.to_string(), format!("0.{}", "0".repeat(76)));
}

#[test]
fn unrounded_decimal_rounding_modes_and_overflow() {
    let neg_half = dec::<3>(-5).times(dec::<0>(1));
    assert_eq!(neg_half.round_half_up::<2>(), Ok(dec::<2>(0)));
    assert_eq!(neg_half.round_half_away_from_zero::<2>(), Ok(dec::<2>(-1)));

    let pos_half = dec::<3>(5).times(dec::<0>(1));
    assert_eq!(pos_half.round_half_up::<2>(), Ok(dec::<2>(1)));
    assert_eq!(pos_half.round_half_away_from_zero::<2>(), Ok(dec::<2>(1)));

    let neg_six = dec::<3>(-6).times(dec::<0>(1));
    assert_eq!(neg_six.round_half_up::<2>(), Ok(dec::<2>(-1)));
    assert_eq!(neg_six.round_half_away_from_zero::<2>(), Ok(dec::<2>(-1)));

    for small in [
        dec::<3>(4).times(dec::<0>(1)),
        dec::<3>(-4).times(dec::<0>(1)),
    ] {
        let up = must_ok(small.round_half_up::<2>(), "small up");
        let away = must_ok(small.round_half_away_from_zero::<2>(), "small away");
        assert_eq!(up.unscaled(), 0);
        assert_eq!(up.to_string(), "0.00");
        assert_eq!(away.unscaled(), 0);
        assert_eq!(away.to_string(), "0.00");
    }

    let neg_half_tail = dec::<8>(-500_001).times(dec::<0>(1));
    assert_eq!(neg_half_tail.round_half_up::<2>(), Ok(dec::<2>(-1)));
    assert_eq!(
        neg_half_tail.round_half_away_from_zero::<2>(),
        Ok(dec::<2>(-1))
    );

    let neg_half_zeros = dec::<8>(-500_000).times(dec::<0>(1));
    assert_eq!(neg_half_zeros.round_half_up::<2>(), Ok(dec::<2>(0)));
    assert_eq!(
        neg_half_zeros.round_half_away_from_zero::<2>(),
        Ok(dec::<2>(-1))
    );

    let exact_scale = dec::<1>(15).times(dec::<1>(20));
    assert_eq!(exact_scale.round_half_up::<2>(), Ok(dec::<2>(300)));
    assert_eq!(
        exact_scale.round_half_away_from_zero::<2>(),
        Ok(dec::<2>(300))
    );

    let neg_one_and_half = dec::<3>(-1005).times(dec::<0>(1));
    assert_eq!(neg_one_and_half.round_half_up::<2>(), Ok(dec::<2>(-100)));
    assert_eq!(
        neg_one_and_half.round_half_away_from_zero::<2>(),
        Ok(dec::<2>(-101))
    );

    let up_scale = dec::<1>(15).times(dec::<0>(1));
    assert_eq!(up_scale.round_half_up::<3>(), Ok(dec::<3>(1500)));
    assert_eq!(
        up_scale.round_half_away_from_zero::<3>(),
        Ok(dec::<3>(1500))
    );
    assert_eq!(
        dec::<0>(TEN_POW_38_MINUS_1)
            .times(dec::<0>(1))
            .round_half_up::<1>(),
        Err(SchemaError::Overflow)
    );
}

#[test]
fn unrounded_decimal_rounding_scale_76_and_overflow() {
    let half_76 = must_ok(
        dec::<37>(5 * TEN_POW_37)
            .times(dec::<38>(TEN_POW_37))
            .checked_mul(dec::<1>(10)),
        "0.5 at scale 76",
    );
    let neg_half_76 = must_ok(
        dec::<37>(-5 * TEN_POW_37)
            .times(dec::<38>(TEN_POW_37))
            .checked_mul(dec::<1>(10)),
        "-0.5 at scale 76",
    );
    let tail_76 = must_ok(
        dec::<37>(5 * TEN_POW_37)
            .times(dec::<38>(TEN_POW_37 + 1))
            .checked_mul(dec::<1>(10)),
        "0.5 + tail at scale 76",
    );
    let below_76 = must_ok(
        dec::<37>(5 * TEN_POW_37 - 1)
            .times(dec::<38>(TEN_POW_37))
            .checked_mul(dec::<1>(10)),
        "below 0.5 at scale 76",
    );
    assert_eq!(half_76.scale(), 76);
    assert_eq!(half_76.round_half_up::<0>(), Ok(dec::<0>(1)));
    assert_eq!(half_76.round_half_away_from_zero::<0>(), Ok(dec::<0>(1)));
    assert_eq!(neg_half_76.round_half_up::<0>(), Ok(dec::<0>(0)));
    assert_eq!(
        neg_half_76.round_half_away_from_zero::<0>(),
        Ok(dec::<0>(-1))
    );
    assert_eq!(tail_76.round_half_up::<0>(), Ok(dec::<0>(1)));
    assert_eq!(tail_76.round_half_away_from_zero::<0>(), Ok(dec::<0>(1)));
    assert_eq!(below_76.round_half_up::<0>(), Ok(dec::<0>(0)));
    assert_eq!(below_76.round_half_away_from_zero::<0>(), Ok(dec::<0>(0)));

    let carry_pos = dec::<0>(5 * FACTOR_FOR_HALF_CARRY_38).times(dec::<1>(17));
    assert_eq!(carry_pos.round_half_up::<0>(), Err(SchemaError::Overflow));
    assert_eq!(
        carry_pos.round_half_away_from_zero::<0>(),
        Err(SchemaError::Overflow)
    );

    let carry_neg = dec::<0>(-5 * FACTOR_FOR_HALF_CARRY_38).times(dec::<1>(17));
    assert_eq!(
        carry_neg.round_half_up::<0>(),
        Ok(dec::<0>(-TEN_POW_38_MINUS_1))
    );
    assert_eq!(
        carry_neg.round_half_away_from_zero::<0>(),
        Err(SchemaError::Overflow)
    );

    let quotient_over = dec::<0>(TEN_POW_38_MINUS_1).times(dec::<0>(2));
    assert_eq!(
        quotient_over.round_half_up::<0>(),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        quotient_over.round_half_away_from_zero::<0>(),
        Err(SchemaError::Overflow)
    );
}

#[test]
fn date_bounds_leap_years_const_display_and_from_str() {
    let min_date = must_ok(CONST_DATE_MIN, "const min date");
    let max_date = must_ok(CONST_DATE_MAX, "const max date");
    assert_eq!(min_date.days_since_epoch(), MIN_DATE_DAYS);
    assert_eq!(min_date.ymd(), (1, 1, 1));
    assert_eq!(min_date.to_string(), "0001-01-01");
    assert_eq!(max_date.days_since_epoch(), MAX_DATE_DAYS);
    assert_eq!(max_date.ymd(), (9999, 12, 31));
    assert_eq!(max_date.to_string(), "9999-12-31");
    assert_eq!(CONST_DATE_LOW, Err(DateRangeError));
    assert_eq!(CONST_DATE_HIGH, Err(DateRangeError));

    let range_err = DateRangeError;
    let range_err_copy = range_err;
    assert_eq!(range_err, range_err_copy);
    assert_error_traits(&range_err);
    assert_eq!(SchemaError::from(range_err), SchemaError::DateOutOfRange);

    let unchecked = Date::from_days_since_epoch_unchecked(19_782);
    assert_eq!(unchecked.days_since_epoch(), 19_782);
    assert_eq!(unchecked.ymd(), (2024, 2, 29));
    assert_eq!(unchecked.to_string(), "2024-02-29");

    for (y, m, d, expected_days, text) in [
        (1, 1, 1, MIN_DATE_DAYS, "0001-01-01"),
        (4, 2, 29, -718_008, "0004-02-29"),
        (1900, 1, 1, -25_567, "1900-01-01"),
        (1970, 1, 1, 0, "1970-01-01"),
        (2000, 2, 29, 11_016, "2000-02-29"),
        (2024, 2, 29, 19_782, "2024-02-29"),
        (2027, 2, 28, 20_877, "2027-02-28"),
        (2400, 2, 29, 157_113, "2400-02-29"),
        (9999, 12, 31, MAX_DATE_DAYS, "9999-12-31"),
    ] {
        let dt = must_ok(Date::from_ymd(y, m, d), text);
        assert_eq!(dt.days_since_epoch(), expected_days);
        assert_eq!(dt.ymd(), (y, m, d));
        assert_eq!(dt.to_string(), text);
        assert_eq!(must_ok(Date::from_str(text), text), dt);
    }

    for y in [0, -1, 10_000] {
        assert_eq!(Date::from_ymd(y, 1, 1), Err(SchemaError::DateOutOfRange));
    }
    for (y, m, d) in [
        (2027, 0, 1),
        (2027, 13, 1),
        (2027, 1, 0),
        (2027, 1, 32),
        (2027, 4, 31),
        (1, 2, 29),
        (1900, 2, 29),
        (2027, 2, 29),
        (2100, 2, 29),
        (9999, 2, 29),
    ] {
        assert_eq!(Date::from_ymd(y, m, d), Err(SchemaError::InvalidDate));
    }

    assert_eq!(
        Date::from_str("0000-01-01"),
        Err(SchemaError::DateOutOfRange)
    );
    for bad in [
        "2027-1-8",
        "2027-01-8",
        "2027-02-29",
        "2027/01/01",
        "2027-01/15",
        "2027/01-15",
        "10000-01-01",
        "-001-01-01",
        "2027-01-15 ",
        " 2027-01-15",
        "",
        "2027-01-1a",
        "2027-00-01",
        "2027-13-01",
        "2027-01-00",
        "2027-01-32",
    ] {
        assert_eq!(
            Date::from_str(bad),
            Err(SchemaError::InvalidDate),
            "{bad:?}"
        );
    }
}

const END_OF_DAY_CASES: &[(&str, (i32, u8, u8), &str)] = &[
    ("UTC", (2027, 1, 15), "2027-01-15T23:59:59.999999Z"),
    ("Etc/UTC", (2027, 1, 15), "2027-01-15T23:59:59.999999Z"),
    ("Africa/Lagos", (2027, 1, 15), "2027-01-15T22:59:59.999999Z"),
    ("Asia/Tokyo", (2027, 1, 15), "2027-01-15T14:59:59.999999Z"),
    ("Asia/Kolkata", (2027, 1, 15), "2027-01-15T18:29:59.999999Z"),
    (
        "Asia/Calcutta",
        (2027, 1, 15),
        "2027-01-15T18:29:59.999999Z",
    ),
    ("Etc/GMT+12", (9999, 12, 31), "10000-01-01T11:59:59.999999Z"),
    (
        "America/New_York",
        (9999, 12, 31),
        "10000-01-01T04:59:59.999999Z",
    ),
    ("Etc/GMT-14", (1, 1, 1), "0001-01-01T09:59:59.999999Z"),
    ("Australia/Sydney", (1, 1, 1), "0001-01-01T12:59:59.999999Z"),
    (
        "America/New_York",
        (2027, 3, 13),
        "2027-03-14T04:59:59.999999Z",
    ),
    (
        "America/New_York",
        (2027, 3, 14),
        "2027-03-15T03:59:59.999999Z",
    ),
    (
        "America/New_York",
        (2027, 11, 6),
        "2027-11-07T03:59:59.999999Z",
    ),
    (
        "America/New_York",
        (2027, 11, 7),
        "2027-11-08T04:59:59.999999Z",
    ),
    (
        "America/Chicago",
        (2027, 1, 15),
        "2027-01-16T05:59:59.999999Z",
    ),
    (
        "America/Chicago",
        (2027, 7, 15),
        "2027-07-16T04:59:59.999999Z",
    ),
    (
        "America/Los_Angeles",
        (2027, 1, 15),
        "2027-01-16T07:59:59.999999Z",
    ),
    (
        "America/Los_Angeles",
        (2027, 7, 15),
        "2027-07-16T06:59:59.999999Z",
    ),
    (
        "Europe/London",
        (2027, 3, 27),
        "2027-03-27T23:59:59.999999Z",
    ),
    (
        "Europe/London",
        (2027, 3, 28),
        "2027-03-28T22:59:59.999999Z",
    ),
    (
        "Europe/London",
        (2027, 10, 30),
        "2027-10-30T22:59:59.999999Z",
    ),
    (
        "Europe/London",
        (2027, 10, 31),
        "2027-10-31T23:59:59.999999Z",
    ),
    (
        "Europe/Berlin",
        (2027, 3, 27),
        "2027-03-27T22:59:59.999999Z",
    ),
    (
        "Europe/Berlin",
        (2027, 3, 28),
        "2027-03-28T21:59:59.999999Z",
    ),
    (
        "Europe/Berlin",
        (2027, 10, 30),
        "2027-10-30T21:59:59.999999Z",
    ),
    (
        "Europe/Berlin",
        (2027, 10, 31),
        "2027-10-31T22:59:59.999999Z",
    ),
    ("Europe/Paris", (2027, 3, 27), "2027-03-27T22:59:59.999999Z"),
    ("Europe/Paris", (2027, 3, 28), "2027-03-28T21:59:59.999999Z"),
    (
        "Europe/Paris",
        (2027, 10, 30),
        "2027-10-30T21:59:59.999999Z",
    ),
    (
        "Europe/Paris",
        (2027, 10, 31),
        "2027-10-31T22:59:59.999999Z",
    ),
    (
        "Australia/Sydney",
        (2027, 1, 1),
        "2027-01-01T12:59:59.999999Z",
    ),
    (
        "Australia/Sydney",
        (2027, 4, 3),
        "2027-04-03T12:59:59.999999Z",
    ),
    (
        "Australia/Sydney",
        (2027, 4, 4),
        "2027-04-04T13:59:59.999999Z",
    ),
    (
        "Australia/Sydney",
        (2027, 10, 2),
        "2027-10-02T13:59:59.999999Z",
    ),
    (
        "Australia/Sydney",
        (2027, 10, 3),
        "2027-10-03T12:59:59.999999Z",
    ),
    (
        "Australia/Sydney",
        (2027, 12, 31),
        "2027-12-31T12:59:59.999999Z",
    ),
];

#[test]
fn date_end_of_day_across_zones_and_dst_transitions() {
    for &(zone_name, (y, m, d), expected) in END_OF_DAY_CASES {
        let zone = must_ok(Zone::parse(zone_name), zone_name);
        let date = must_ok(Date::from_ymd(y, m, d), expected);
        let ts = must_ok(date.end_of_day(zone), expected);
        assert_eq!(ts.to_string(), expected, "{zone_name} {y:04}-{m:02}-{d:02}");
    }
}

#[test]
fn time_display_parse_and_round_trip() {
    let past_9999_micros = (i64::from(MAX_DATE_DAYS) + 1) * 86_400_000_000
        + (11 * 3600 + 59 * 60 + 59) * 1_000_000
        + 999_999;
    let display_cases = [
        (0_i64, "1970-01-01T00:00:00Z"),
        (100_000, "1970-01-01T00:00:00.1Z"),
        (10_000, "1970-01-01T00:00:00.01Z"),
        (123_456, "1970-01-01T00:00:00.123456Z"),
        (-1, "1969-12-31T23:59:59.999999Z"),
        (-62_135_647_200_000_001, "0000-12-31T09:59:59.999999Z"),
        (1, "1970-01-01T00:00:00.000001Z"),
        (past_9999_micros, "10000-01-01T11:59:59.999999Z"),
        (i64::MIN, "-290308-12-21T19:59:05.224192Z"),
        (i64::MAX, "294247-01-10T04:00:54.775807Z"),
    ];
    for (micros, text) in display_cases {
        let ts = Time::from_unix_micros(micros);
        assert_eq!(ts.unix_micros(), micros);
        assert_eq!(ts.to_string(), text);
        assert_eq!(must_ok(Time::from_str(text), text), ts);
    }

    let valid_offsets = [
        ("1970-01-01T00:00:00Z", 0_i64),
        ("1970-01-01T05:30:00+05:30", 0),
        ("1969-12-31T20:00:00-04:00", 0),
        ("1970-01-01T00:00:00-00:00", 0),
        ("1970-01-01T00:00:00+00:00", 0),
        ("1970-01-01T23:59:00+23:59", 0),
        ("1969-12-31T00:01:00-23:59", 0),
        ("1970-01-01T00:00:00.1Z", 100_000),
        ("1970-01-01T00:00:00.12Z", 120_000),
        ("1970-01-01T00:00:00.123Z", 123_000),
        ("1970-01-01T00:00:00.1234Z", 123_400),
        ("1970-01-01T00:00:00.12345Z", 123_450),
        ("1970-01-01T00:00:00.123456Z", 123_456),
        ("0000-12-31T09:59:59.999999Z", -62_135_647_200_000_001),
        ("-0001-12-31T23:59:59Z", -62_167_219_201_000_000),
    ];
    for (text, micros) in valid_offsets {
        assert_eq!(
            must_ok(Time::from_str(text), text).unix_micros(),
            micros,
            "{text}"
        );
    }

    for bad in [
        "1970-01-01 00:00:00Z",
        "1970-01-01t00:00:00Z",
        "1970-01-01T00:00:00z",
        "1970-01-01T23:59:60Z",
        "1970-01-01T00:00:00.1234567Z",
        "1970-01-01T00:00:00.Z",
        "1970-01-01T00:00:00+24:00",
        "1970-01-01T00:00:00-24:00",
        "1970-01-01T00:00:00+00:60",
        "1970-01-01T00:00:00-00:60",
        "2027-02-29T00:00:00Z",
        "1970-01-01T24:00:00Z",
        "1970-01-01T00:60:00Z",
        "970-01-01T00:00:00Z",
        "-970-01-01T00:00:00Z",
        "+2027-01-01T00:00:00Z",
        "02027-01-01T00:00:00Z",
        "-0000-01-01T00:00:00Z",
        "1970-01-01T00:00:00",
        "",
    ] {
        assert_eq!(
            Time::from_str(bad),
            Err(SchemaError::InvalidTime),
            "{bad:?}"
        );
    }

    assert_eq!(
        Time::from_str("294247-01-10T04:00:54.775808Z"),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Time::from_str("-290308-12-21T19:59:05.224191Z"),
        Err(SchemaError::Overflow)
    );
}

#[test]
fn time_parse_overflow_and_offset_bounds() {
    for over in [
        "50505469855533200-01-01T00:00:00Z",
        "50505469855532800-01-01T00:00:00Z",
        "-50505469855533200-01-01T00:00:00Z",
        "-50505469855532800-01-01T00:00:00Z",
        "294248-01-01T00:00:00Z",
        "294248-bad",
        "-290309-01-01T00:00:00Z",
        "-290309-02-29T00:00:00Z",
        "9223372036854775807-01-01T00:00:00Z",
        "9223372036854775808-02-29T00:00:00Z",
        "-9223372036854775808-02-29T00:00:00Z",
        "9999999999999999999999996-02-29T00:00:00Z",
        "-9999999999999999999999996-02-29T00:00:00Z",
    ] {
        assert_eq!(Time::from_str(over), Err(SchemaError::Overflow), "{over:?}");
    }

    assert_eq!(
        Time::from_str("294247-01-10T05:00:54.775807+01:00"),
        Ok(Time::from_unix_micros(i64::MAX))
    );
    assert_eq!(
        Time::from_str("294247-01-10T04:00:54.775807-00:01"),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Time::from_str("-290308-12-21T18:59:05.224192-01:00"),
        Ok(Time::from_unix_micros(i64::MIN))
    );
    assert_eq!(
        Time::from_str("-290308-12-21T19:59:05.224192+00:01"),
        Err(SchemaError::Overflow)
    );
}

#[test]
fn time_checked_and_operator_arithmetic() {
    let base = Time::from_unix_micros(1_000_000);
    let step = DurationSpan::from_micros(500_000);
    assert_eq!(step.as_micros(), 500_000);
    assert_eq!(
        base.checked_add(step),
        Ok(Time::from_unix_micros(1_500_000))
    );
    assert_eq!(base.checked_sub(step), Ok(Time::from_unix_micros(500_000)));
    assert_eq!(
        base.checked_since(Time::from_unix_micros(250_000)),
        Ok(DurationSpan::from_micros(750_000))
    );
    assert_eq!(
        Time::from_unix_micros(i64::MAX).checked_add(DurationSpan::from_micros(1)),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Time::from_unix_micros(i64::MIN).checked_sub(DurationSpan::from_micros(1)),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Time::from_unix_micros(i64::MAX).checked_since(Time::from_unix_micros(-1)),
        Err(SchemaError::Overflow)
    );
    assert_eq!(
        Time::from_unix_micros(i64::MIN).checked_since(Time::from_unix_micros(1)),
        Err(SchemaError::Overflow)
    );

    assert_eq!(base + step, Time::from_unix_micros(1_500_000));
    assert_eq!(base - step, Time::from_unix_micros(500_000));
    assert_eq!(
        base - Time::from_unix_micros(250_000),
        DurationSpan::from_micros(750_000)
    );
    assert_panics("Time + DurationSpan overflow", || {
        let _ = Time::from_unix_micros(i64::MAX) + DurationSpan::from_micros(1);
    });
    assert_panics("Time - DurationSpan underflow", || {
        let _ = Time::from_unix_micros(i64::MIN) - DurationSpan::from_micros(1);
    });
    assert_panics("Time - Time overflow", || {
        let _ = Time::from_unix_micros(i64::MAX) - Time::from_unix_micros(-1);
    });
}

#[test]
fn duration_span_const_and_helpers() {
    assert_eq!(
        CONST_TRY_SEC_MAX,
        Ok(DurationSpan::from_micros(MAX_SEC * 1_000_000))
    );
    assert_eq!(
        CONST_TRY_SEC_MIN,
        Ok(DurationSpan::from_micros(MIN_SEC * 1_000_000))
    );
    assert_eq!(CONST_TRY_SEC_OVER, Err(DurationRangeError));
    assert_eq!(CONST_TRY_SEC_UNDER, Err(DurationRangeError));
    assert_eq!(
        CONST_TRY_MIN_MAX,
        Ok(DurationSpan::from_micros(MAX_MIN * 60_000_000))
    );
    assert_eq!(
        CONST_TRY_MIN_MIN,
        Ok(DurationSpan::from_micros(MIN_MIN * 60_000_000))
    );
    assert_eq!(CONST_TRY_MIN_OVER, Err(DurationRangeError));
    assert_eq!(CONST_TRY_MIN_UNDER, Err(DurationRangeError));
    assert_eq!(
        CONST_TRY_HOUR_MAX,
        Ok(DurationSpan::from_micros(MAX_HOUR * 3_600_000_000))
    );
    assert_eq!(
        CONST_TRY_HOUR_MIN,
        Ok(DurationSpan::from_micros(MIN_HOUR * 3_600_000_000))
    );
    assert_eq!(CONST_TRY_HOUR_OVER, Err(DurationRangeError));
    assert_eq!(CONST_TRY_HOUR_UNDER, Err(DurationRangeError));
    assert_eq!(
        CONST_TRY_DAY_MAX,
        Ok(DurationSpan::from_micros(MAX_DAY * 86_400_000_000))
    );
    assert_eq!(
        CONST_TRY_DAY_MIN,
        Ok(DurationSpan::from_micros(MIN_DAY * 86_400_000_000))
    );
    assert_eq!(CONST_TRY_DAY_OVER, Err(DurationRangeError));
    assert_eq!(CONST_TRY_DAY_UNDER, Err(DurationRangeError));

    let dur_err = DurationRangeError;
    let dur_err_copy = dur_err;
    assert_eq!(dur_err, dur_err_copy);
    assert_error_traits(&dur_err);
    assert_eq!(SchemaError::from(dur_err), SchemaError::DurationOutOfRange);

    assert_eq!(seconds(-2).as_micros(), -2_000_000);
    assert_eq!(minutes(-3).as_micros(), -180_000_000);
    assert_eq!(hours(2).as_micros(), 7_200_000_000);
    assert_eq!(days(1).as_micros(), 86_400_000_000);
    assert_panics("days overflow", || {
        let _ = days(MAX_DAY + 1);
    });
    assert_panics("days underflow", || {
        let _ = days(MIN_DAY - 1);
    });
    assert_panics("hours overflow", || {
        let _ = hours(MAX_HOUR + 1);
    });
    assert_panics("minutes overflow", || {
        let _ = minutes(MAX_MIN + 1);
    });
    assert_panics("seconds overflow", || {
        let _ = seconds(MAX_SEC + 1);
    });
}

#[test]
fn zone_supported_names_aliases_version_and_unknowns() {
    let supported = [
        "UTC",
        "Etc/UTC",
        "Etc/GMT+12",
        "Etc/GMT+1",
        "Etc/GMT-1",
        "Etc/GMT-14",
        "Africa/Lagos",
        "America/New_York",
        "America/Los_Angeles",
        "America/Chicago",
        "Europe/London",
        "Europe/Berlin",
        "Europe/Paris",
        "Asia/Tokyo",
        "Asia/Kolkata",
        "Asia/Calcutta",
        "Australia/Sydney",
    ];
    for name in supported {
        let z = must_ok(Zone::parse(name), name);
        assert!(!z.name().is_empty(), "empty canonical name for {name}");
    }

    let utc = must_ok(Zone::parse("UTC"), "UTC");
    let etc_utc = must_ok(Zone::parse("Etc/UTC"), "Etc/UTC");
    assert_eq!(utc, etc_utc);
    assert_eq!(utc.name(), etc_utc.name());
    assert_eq!(hash_of(&utc), hash_of(&etc_utc));

    let sample_date = must_ok(Date::from_ymd(2027, 1, 15), "2027-01-15");
    for gmt_alias in ["Etc/GMT", "Etc/GMT0", "Etc/GMT+0", "Etc/GMT-0"] {
        let z = must_ok(Zone::parse(gmt_alias), gmt_alias);
        assert_eq!(z, utc, "{gmt_alias} equality with UTC");
        assert_eq!(z.name(), utc.name(), "{gmt_alias} canonical name");
        assert_eq!(hash_of(&z), hash_of(&utc), "{gmt_alias} hash");
        assert_eq!(
            must_ok(sample_date.end_of_day(z), gmt_alias).to_string(),
            "2027-01-15T23:59:59.999999Z",
            "{gmt_alias} end_of_day"
        );
    }

    for h in 1..=12_u8 {
        let name = format!("Etc/GMT+{h}");
        let z = must_ok(Zone::parse(&name), &name);
        assert_eq!(z.name(), name);
        let expected = format!("2027-01-16T{:02}:59:59.999999Z", h - 1);
        assert_eq!(
            must_ok(sample_date.end_of_day(z), &name).to_string(),
            expected,
            "{name} end_of_day"
        );
    }
    for h in 1..=14_u8 {
        let name = format!("Etc/GMT-{h}");
        let z = must_ok(Zone::parse(&name), &name);
        assert_eq!(z.name(), name);
        let expected = format!("2027-01-15T{:02}:59:59.999999Z", 23 - h);
        assert_eq!(
            must_ok(sample_date.end_of_day(z), &name).to_string(),
            expected,
            "{name} end_of_day"
        );
    }

    let kolkata = must_ok(Zone::parse("Asia/Kolkata"), "Asia/Kolkata");
    let calcutta = must_ok(Zone::parse("Asia/Calcutta"), "Asia/Calcutta");
    assert_eq!(kolkata, calcutta);
    assert_eq!(kolkata.name(), "Asia/Kolkata");
    assert_eq!(calcutta.name(), "Asia/Kolkata");

    for canonical in [
        "Etc/GMT+12",
        "Etc/GMT+1",
        "Etc/GMT-1",
        "Etc/GMT-14",
        "Africa/Lagos",
        "America/New_York",
        "America/Los_Angeles",
        "America/Chicago",
        "Europe/London",
        "Europe/Berlin",
        "Europe/Paris",
        "Asia/Tokyo",
        "Australia/Sydney",
    ] {
        assert_eq!(must_ok(Zone::parse(canonical), canonical).name(), canonical);
    }

    assert_eq!(Zone::data_version(), "2026f-core");
    assert_ne!(Zone::data_version().trim(), "");

    for bad in [
        "",
        "utc",
        "etc/utc",
        "Etc/GMT+13",
        "Etc/GMT-15",
        "Mars/Olympus",
        "America/New_York ",
        " UTC",
    ] {
        assert_eq!(Zone::parse(bad), Err(SchemaError::InvalidZone), "{bad:?}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DemoStatus {
    Open,
    Done,
}

impl Choice for DemoStatus {
    const NAME: &'static str = "demo_status";
    const VARIANTS: &'static [&'static str] = &["open", "done"];

    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Done => "done",
        }
    }

    fn parse(value: &str) -> Result<Self, SchemaError> {
        match value {
            "open" => Ok(Self::Open),
            "done" => Ok(Self::Done),
            _ => Err(SchemaError::InvalidChoice),
        }
    }
}

struct DemoApp;
struct DemoPerson;
struct DemoItem;

impl Table for DemoPerson {
    const TABLE_NAME: &'static str = "demo_person";
    const IS_PEOPLE: bool = true;
    type IsPeopleFlag = True;
    type Key = Id<Self>;
    type Columns = ();

    fn schema_def() -> AppTable {
        AppTable {
            name: Self::TABLE_NAME.to_owned(),
            shared: false,
            is_people: true,
            history: None,
            ttl: None,
            merge: false,
            columns: Vec::new(),
            unique_groups: Vec::new(),
            indexes: Vec::new(),
            links: Vec::new(),
            search: Vec::new(),
            meaning: Vec::new(),
        }
    }
}

impl PersonTable for DemoPerson {}
impl InApp<DemoApp> for DemoPerson {}
impl LinksInApp<DemoApp> for DemoPerson {}

impl Table for DemoItem {
    const TABLE_NAME: &'static str = "demo_item";
    const IS_PEOPLE: bool = false;
    type IsPeopleFlag = False;
    type Key = Id<Self>;
    type Columns = ();

    fn schema_def() -> AppTable {
        AppTable {
            name: Self::TABLE_NAME.to_owned(),
            shared: false,
            is_people: false,
            history: None,
            ttl: None,
            merge: false,
            columns: Vec::new(),
            unique_groups: Vec::new(),
            indexes: Vec::new(),
            links: Vec::new(),
            search: Vec::new(),
            meaning: Vec::new(),
        }
    }
}

impl InApp<DemoApp> for DemoItem {}
impl LinksInApp<DemoApp> for DemoItem {}

struct DummyAssigner;

impl IdAssigner for DummyAssigner {
    fn table_id(&mut self, table: &str) -> Result<u32, SchemaError> {
        let _ = table;
        Ok(100)
    }
    fn column_id(&mut self, table: &str, column: &str) -> Result<u16, SchemaError> {
        let _ = (table, column);
        Ok(1)
    }
    fn index_id(&mut self, table: &str, index: &str) -> Result<u32, SchemaError> {
        let _ = (table, index);
        Ok(200)
    }
    fn link_id(&mut self, table: &str, link: &str) -> Result<u32, SchemaError> {
        let _ = (table, link);
        Ok(300)
    }
}

fn require_no_people(_: std::marker::PhantomData<NoPeople>) {}
fn require_one_people(_: std::marker::PhantomData<OnePeople>) {}

#[test]
fn traits_column_handle_and_protection() {
    type S0 = NoPeople;
    type S1 = <S0 as AddPeopleFlag<False>>::Next;
    type S2 = <S1 as AddPeopleFlag<True>>::Next;
    type S3 = <S2 as AddPeopleFlag<False>>::Next;
    const SECRET: Column<NonCopyTable, Guarded<String>> = Column::new("secret");
    let copied = SECRET;
    let cloned = clone_via_trait(&SECRET);
    assert_eq!(SECRET.name, "secret");
    assert_eq!(copied.name, "secret");
    assert_eq!(cloned.name, "secret");
    assert!(format!("{SECRET:?}").contains("Column"));
    assert!(format!("{SECRET:?}").contains("secret"));

    let runtime_col: Column<NonCopyTable, Guarded<String>> = Column::new("runtime_secret");
    assert_eq!(runtime_col.name, "runtime_secret");

    require_no_people(std::marker::PhantomData::<S1>);
    require_one_people(std::marker::PhantomData::<S2>);
    require_one_people(std::marker::PhantomData::<S3>);
    people_ok::<S0>();
    people_ok::<S1>();
    people_ok::<S2>();
    people_ok::<S3>();
    check_person_table::<DemoPerson>();

    const {
        assert!(DemoPerson::IS_PEOPLE);
        assert!(!DemoItem::IS_PEOPLE);
    }
    assert_eq!(DemoPerson::schema_def().name, "demo_person");
    assert_eq!(DemoItem::schema_def().name, "demo_item");
    assert!(!DemoItem::schema_def().is_people);
    assert_eq!(DemoStatus::NAME, "demo_status");
    assert_eq!(DemoStatus::VARIANTS, &["open", "done"]);
    assert_eq!(DemoStatus::Open.as_str(), "open");
    assert_eq!(DemoStatus::Done.as_str(), "done");
    assert_eq!(DemoStatus::parse("open"), Ok(DemoStatus::Open));
    assert_eq!(DemoStatus::parse("done"), Ok(DemoStatus::Done));
    assert_eq!(DemoStatus::parse("bad"), Err(SchemaError::InvalidChoice));

    for (sealed, personal, can_hide, expected) in [
        (false, false, false, false),
        (true, false, false, false),
        (false, true, false, true),
        (false, false, true, true),
        (true, true, false, true),
        (true, false, true, true),
        (false, true, true, true),
        (true, true, true, true),
    ] {
        let prot = ColumnProtection {
            sealed,
            personal,
            personal_by: Some("owner".to_owned()),
            can_hide,
        };
        assert_eq!(
            prot.requires_guarded(),
            expected,
            "sealed={sealed} personal={personal} can_hide={can_hide}"
        );
    }
}

fn plain_protection() -> ColumnProtection {
    ColumnProtection {
        sealed: false,
        personal: false,
        personal_by: None,
        can_hide: false,
    }
}

#[test]
fn metadata_structs_and_id_assigner() {
    let col = AppColumn {
        name: "status".to_owned(),
        ty: AppColumnType::Choice("demo_status".to_owned()),
        optional: false,
        is_key: false,
        unique: true,
        protection: plain_protection(),
        merge_mode: Some(MergeMode::Value),
        never_log: false,
    };
    let schema = AppSchema {
        schema_version: 1,
        choices: vec![ChoiceDef {
            name: "demo_status".to_owned(),
            variants: vec!["open".to_owned(), "done".to_owned()],
        }],
        tables: vec![AppTable {
            name: "demo_item".to_owned(),
            shared: false,
            is_people: false,
            history: Some("30d".to_owned()),
            ttl: None,
            merge: true,
            columns: vec![
                col,
                AppColumn {
                    name: "id".to_owned(),
                    ty: AppColumnType::Id("demo_item".to_owned()),
                    optional: false,
                    is_key: true,
                    unique: false,
                    protection: plain_protection(),
                    merge_mode: Some(MergeMode::Count),
                    never_log: true,
                },
                AppColumn {
                    name: "owner".to_owned(),
                    ty: AppColumnType::Link("demo_person".to_owned()),
                    optional: false,
                    is_key: false,
                    unique: false,
                    protection: plain_protection(),
                    merge_mode: None,
                    never_log: false,
                },
                AppColumn {
                    name: "count".to_owned(),
                    ty: AppColumnType::Core(ColumnType::Scalar(ScalarType::Int)),
                    optional: true,
                    is_key: false,
                    unique: false,
                    protection: plain_protection(),
                    merge_mode: None,
                    never_log: false,
                },
            ],
            unique_groups: vec![vec!["owner".to_owned(), "status".to_owned()]],
            indexes: vec![AppIndex {
                name: "by_status".to_owned(),
                unique: false,
                columns: vec!["status".to_owned()],
            }],
            links: vec![AppLink {
                name: "owner".to_owned(),
                target_table: "demo_person".to_owned(),
                source_columns: vec!["owner".to_owned()],
                delete_with: true,
            }],
            search: vec![NamedSpec {
                name: Some("default".to_owned()),
                columns: vec!["status".to_owned()],
            }],
            meaning: vec![MeaningSpec {
                name: None,
                from: vec!["status".to_owned()],
                size: 8,
            }],
        }],
        access_file: Some("access.lotaki".to_owned()),
    };
    assert_eq!(schema.clone(), schema);
    assert_ne!(format!("{schema:?}"), "");

    let src = SourceFile {
        path: "src/lib.rs".to_owned(),
        contents: "pub struct Demo;".to_owned(),
    };
    assert_eq!(src.path, "src/lib.rs");

    let mut assigner = DummyAssigner;
    assert_eq!(assigner.table_id("demo_item"), Ok(100));
    assert_eq!(assigner.column_id("demo_item", "id"), Ok(1));
    assert_eq!(assigner.index_id("demo_item", "by_status"), Ok(200));
    assert_eq!(assigner.link_id("demo_item", "owner"), Ok(300));
}

#[test]
fn schema_error_display_debug_privacy_and_conversions() {
    let io_err = SchemaError::io(
        "secret_dir/tenant_key.db",
        io::Error::new(ErrorKind::PermissionDenied, "secret_io_detail"),
    );
    assert_eq!(
        io_err,
        SchemaError::Io {
            path: "secret_dir/tenant_key.db".to_owned(),
            kind: ErrorKind::PermissionDenied,
        }
    );

    let inv_schema = SchemaError::InvalidSchema {
        file: Some("secret_schema_file.rs".to_owned()),
        line: Some(12),
        column: Some(3),
        message: "secret_schema_msg".to_owned(),
    };
    let drift = SchemaError::AccessRuleDrift {
        line: 4,
        column: 7,
        message: "secret_rule_msg".to_owned(),
    };

    assert_eq!(
        SchemaError::from(DateRangeError),
        SchemaError::DateOutOfRange
    );
    assert_eq!(
        SchemaError::from(DurationRangeError),
        SchemaError::DurationOutOfRange
    );
    assert_eq!(
        SchemaError::from(KeyError::DecimalOverflow),
        SchemaError::Key(KeyError::DecimalOverflow)
    );
    assert_eq!(
        SchemaError::from(RowError::NotNfc),
        SchemaError::Row(RowError::NotNfc)
    );
    assert_eq!(
        SchemaError::from(HomeError::MissingTenant),
        SchemaError::Home(HomeError::MissingTenant)
    );

    let all = [
        SchemaError::DateOutOfRange,
        SchemaError::DurationOutOfRange,
        SchemaError::Overflow,
        SchemaError::ScaleMismatch {
            expected: 2,
            found: 3,
        },
        SchemaError::InvalidDecimal,
        SchemaError::InvalidDate,
        SchemaError::InvalidTime,
        SchemaError::InvalidZone,
        SchemaError::InvalidChoice,
        SchemaError::InvalidId,
        inv_schema,
        drift,
        io_err,
        SchemaError::from(KeyError::DecimalOverflow),
        SchemaError::from(RowError::NotNfc),
        SchemaError::from(HomeError::MissingTenant),
    ];

    let mut rendered = HashSet::new();
    for err in &all {
        let disp = assert_error_traits(err);
        let dbg = format!("{err:?}");
        assert_eq!(disp, dbg, "Display and Debug must match for {err:?}");
        for secret in [
            "secret_dir/tenant_key.db",
            "secret_io_detail",
            "secret_schema_file.rs",
            "secret_schema_msg",
            "secret_rule_msg",
        ] {
            assert!(!disp.contains(secret), "leaked {secret:?} in {disp:?}");
            assert!(!dbg.contains(secret), "leaked {secret:?} in {dbg:?}");
        }
        assert!(
            rendered.insert(disp),
            "duplicate Display string across variants"
        );
    }
    assert_eq!(rendered.len(), 16);
}
