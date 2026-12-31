//! Promises 11 to 22. For each comparison there's a store that breaks just that one. What its check
//! says is looked at too, so another comparison can't stand in for one that's gone.

use crate::right_reading::Right;
use lotaki_store::Store;
use lotaki_test::store::{
    promise_11, promise_12, promise_13, promise_14, promise_15, promise_16, promise_17, promise_18,
    promise_19, promise_20, promise_21, promise_22,
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

type Promise = fn(&dyn Fn() -> Arc<dyn Store>);

const PROMISES: [Promise; 12] = [
    promise_11, promise_12, promise_13, promise_14, promise_15, promise_16, promise_17, promise_18,
    promise_19, promise_20, promise_21, promise_22,
];

/// What a check says when it calls `unwrap` on an error.
const ERROR: &str = "called `Result::unwrap()` on an `Err` value";

/// Each of these stores breaks the promise, and the check says so in these words.
fn notices(promise: Promise, broken: &[(&'static str, &str)]) {
    for &(fault, words) in broken {
        let check = || promise(&|| Arc::new(Right::with(fault)));
        let panic = catch_unwind(AssertUnwindSafe(check));
        let Err(panic) = panic else {
            panic!("nobody notices: {fault}");
        };
        let said = panic.downcast_ref::<String>().map(String::as_str);
        let said = said
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("nothing");
        assert!(said.contains(words), "{fault}: the check says {said}");
    }
}

#[test]
fn the_right_store_keeps_them_all() {
    for promise in PROMISES {
        promise(&|| Arc::new(Right::new()));
    }
}

/// A store with files may do these.
#[test]
fn what_the_promises_allow_is_fine() {
    for allowed in [
        "allowed: Soon flushes too",
        "allowed: trim keeps more",
        "allowed: trim keeps the newest",
        "allowed: Trimmed between skipped numbers",
    ] {
        for promise in PROMISES {
            promise(&|| Arc::new(Right::with(allowed)));
        }
    }
}

#[test]
fn promise_11_notices() {
    notices(
        promise_11,
        &[
            (
                "an empty store has a row",
                "what a scan shows of an empty store",
            ),
            (
                "a view has the LSN that's flushed",
                "the LSN of a view after two writes",
            ),
            (
                "a view hides what isn't flushed",
                "what a scan shows after two writes",
            ),
            ("get loses older", "what get gives after two writes"),
            ("get loses kind", "what get gives after two writes"),
            ("a range drops nothing", "after everything else was dropped"),
            (
                "an empty view goes along",
                "that was made before anything was written",
            ),
            ("a view goes along", "that was made before the drop"),
            ("a view ends with its store", "whose store is gone"),
        ],
    );
}

#[test]
fn promise_12_notices() {
    let scan = "what a scan shows between any bytes";
    notices(
        promise_12,
        &[
            ("get cuts long keys", "what get gives for any bytes"),
            (
                "get leaks reserved outside row",
                "what get gives for reserved bytes",
            ),
            (
                "scan leaks reserved outside row",
                "what a scan shows for reserved bytes",
            ),
            ("a scan has its end too", scan),
            ("a scan leaves out where it begins", scan),
            ("a scan turns its ends round", scan),
            ("a scan only goes forwards", scan),
            ("a scan doesn't end", scan),
        ],
    );
}

#[test]
fn promise_13_notices() {
    notices(
        promise_13,
        &[
            ("a scan keeps the lock", "it hangs"),
            (
                "a scan breaks flush",
                "what flush gives after or inside a scan",
            ),
            (
                "a scan breaks the numbers",
                "the numbers after or inside a scan",
            ),
            ("a scan breaks the log", "the log after or inside a scan"),
            (
                "a scan breaks new views",
                "a new view after or inside a scan",
            ),
            (
                "a scan breaks the view",
                "the old view after or inside a scan",
            ),
            (
                "a scan ends at a write",
                "a scan doesn't show what the view has while",
            ),
        ],
    );
}

#[test]
fn promise_14_notices() {
    notices(
        promise_14,
        &[
            (
                "newest counts skipped numbers",
                "newest isn't the last transaction",
            ),
            (
                "flushed counts skipped numbers",
                "flushed isn't a transaction that it can be",
            ),
            ("next forgets a skip", "next isn't the one after it"),
        ],
    );
}

#[test]
fn promise_15_notices() {
    let answers = "what skip_to answers";
    notices(
        promise_15,
        &[
            ("skip_to takes the limit", answers),
            ("skip_to takes above the limit", answers),
            ("skip_to looks at next before the limit", answers),
            ("skip_to refuses the number it's at", answers),
            ("skip_to goes back", answers),
            ("skip_to does nothing", "next after skip_to"),
            ("a refused skip counts", "next after skip_to"),
            ("skip_to raises newest", "skip_to changes something else"),
            ("a skipped number can be used", "a skipped number"),
            (
                "the number after a skip is refused",
                "the number it was raised to",
            ),
            (
                "next stays below the limit",
                "next after the number it was raised to",
            ),
            (
                "a low number is only out of order",
                "a write when no number is left",
            ),
            (
                "an empty group is too high at the end",
                "an empty group when no number is left",
            ),
        ],
    );
}

#[test]
fn promise_16_notices() {
    notices(
        promise_16,
        &[
            ("Disk isn't flushed", "flushed is behind after Disk"),
            ("flush does nothing", "flushed is behind after flush"),
            ("flush gives what was flushed before", "what flush gives"),
            ("Soon lowers flushed", "flushed goes down after Soon"),
            ("a range isn't flushed", "flushed is behind after a range"),
            (
                "only a range at the end is flushed",
                "flushed is behind after a range",
            ),
            (
                "only a range that drops something is flushed",
                "flushed is behind after a range",
            ),
        ],
    );
}

/// What's wrong with one of the two logs is noticed on both.
const LOGS: [(&str, &str); 8] = [
    ("the log has what isn't flushed", "the log after"),
    ("the log has the one it's asked for too", "the log after"),
    ("the log can't be asked beyond the end", ERROR),
    ("the log can't be asked at the last number", ERROR),
    ("the log is backwards", "the log after"),
    ("the log has other tenants", "the log after"),
    ("the log has other records", "the log after"),
    ("the log has other numbers", "the log after"),
];

#[test]
fn promise_17_notices() {
    notices(promise_17, &LOGS);
}

#[test]
fn promise_18_notices() {
    notices(promise_18, &LOGS);
    notices(
        promise_18,
        &[
            ("log_of gives every transaction", "the log after"),
            ("log_of looks at the first tenant only", "the log after"),
        ],
    );
}

#[test]
fn promise_19_notices() {
    let changes = "a log changes while somebody holds it";
    notices(
        promise_19,
        &[
            ("a log keeps the lock", "it hangs"),
            ("a log reads on", changes),
            ("trim cuts a log short", changes),
            ("a log ends with its store", changes),
        ],
    );
}

#[test]
fn promise_20_notices() {
    notices(
        promise_20,
        &[
            ("the log is empty after a trim", "is forgotten"),
            ("log_of doesn't say Trimmed for others", "is forgotten"),
            ("Trimmed names another number", "is forgotten"),
            ("Trimmed comes in the log", ERROR),
            ("Trimmed also after the last one that's gone", ERROR),
            ("trim forgets one more", "nothing after"),
        ],
    );
}

#[test]
fn promise_21_notices() {
    notices(
        promise_21,
        &[
            (
                "trim gives what it's asked for",
                "what trim gives in an empty store",
            ),
            ("what trim gives goes down", "what trim gives goes down"),
            (
                "trim forgets all that's flushed",
                "trim forgets more than it was asked to",
            ),
            (
                "trim forgets what isn't flushed",
                "trim forgets what isn't flushed",
            ),
            ("trim takes rows away", "trim changes something else"),
            ("trim forgets one more", "on is gone"),
            ("trim forgets nothing", "is still there"),
        ],
    );
}

/// The first two writers wait for each other in these stores, so it doesn't depend on luck.
#[test]
fn promise_22_notices() {
    notices(
        promise_22,
        &[
            ("two writers meet", "every LSN is there once"),
            (
                "a late writer takes from the log",
                "the log has what each thread wrote",
            ),
            (
                "a late writer takes a row away",
                "the tables have what each thread wrote",
            ),
            ("a late writer hears nonsense", "a writer may only be told"),
            ("a group goes in one by one", "a view shows half a group"),
        ],
    );
}
