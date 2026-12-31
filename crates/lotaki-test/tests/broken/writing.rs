//! The checks for promises 1 to 10 notice a store that breaks them.

use crate::right_writing::Right;
use lotaki_store::Store;
use lotaki_test::store;
use std::{sync::Arc, thread};

type Promise = fn(&dyn Fn() -> Arc<dyn Store>);

/// Whether this check passes on a store with this fault. It runs on a thread, so a panic ends there.
fn passes(promise: Promise, fault: &'static str) -> bool {
    thread::spawn(move || promise(&move || Arc::new(Right::with(fault))))
        .join()
        .is_ok()
}

/// The right store passes, and one with any of these faults doesn't.
fn notices(promise: Promise, faults: &[&'static str]) {
    promise(&|| Arc::new(Right::new()));
    let missed: Vec<_> = faults
        .iter()
        .filter(|fault| passes(promise, fault))
        .collect();
    assert!(missed.is_empty(), "not noticed: {missed:?}");
}

#[test]
fn a_group_is_applied_as_a_whole() {
    notices(
        store::promise_1,
        &[
            "1: refuses everything after a mistake",
            "1: a wrong group changes the tables",
            "1: a wrong group stays in the log",
            "1: a wrong group raises newest",
            "1: a wrong group raises next",
            "1: a wrong group is flushed",
        ],
    );
}

#[test]
fn lsns_follow_each_other() {
    notices(
        store::promise_2,
        &[
            "2: starts at 2",
            "2: its own LSN can be too high",
            "2: the wanted LSN can be too high",
            "2: the limit is an LSN",
            "2: a gap is fine",
            "2: a lower one is fine",
            "2: names what the group should begin with",
        ],
    );
}

#[test]
fn an_empty_group_does_nothing() {
    notices(
        store::promise_3,
        &[
            "3: refuses a transaction without changes",
            "3: passes over a transaction without changes",
            "3: refuses an empty group",
            "3: an empty group is flushed",
            "3: an empty group takes a number",
        ],
    );
}

#[test]
fn changes_are_applied_in_order() {
    notices(
        store::promise_4,
        &[
            "4: each sees what was there before the group",
            "4: ranges come last",
            "4: puts come last",
            "4: the last change is lost",
        ],
    );
}

#[test]
fn expect_looks_at_what_is_there() {
    notices(
        store::promise_5,
        &[
            "5: a delete relies on nothing",
            "5: nothing is checked",
            "5: absent accepts a value",
            "5: absent accepts the kind absent",
            "5: at accepts nothing",
            "5: at accepts any value",
            "5: any needs a value",
            "5: any needs nothing",
            "5: absent never fits",
            "5: at never fits",
            "5: at refuses the kind absent",
            "5: at looks at older",
            "5: at also accepts older",
            "5: never says what's there",
            "5: says what was expected",
            "5: looks in every table",
        ],
    );
}

#[test]
fn a_transaction_names_a_key_once() {
    notices(
        store::promise_6,
        &[
            "6: a delete names nothing",
            "6: a key can come twice",
            "6: only the last key counts",
            "6: only the last range counts",
            "6: a range before a key is fine",
            "6: a key counts in every table",
            "6: a range counts in every table",
            "6: the end of a range before counts",
            "6: a range before counts below its start",
            "6: an empty range before counts",
            "6: a reversed range before counts",
            "6: a range before begins after its start",
            "6: a range after a key is fine",
            "6: ranges can't overlap",
            "6: a range after counts in every table",
            "6: the end of a range after counts",
            "6: a range after counts below its start",
            "6: an empty range after counts",
            "6: a range after begins after its start",
            "6: a range names its start",
            "6: a group names a key once",
            "6: put, put is fine",
            "6: put, delete is fine",
            "6: delete, put is fine",
            "6: delete, delete is fine",
            "6: put, put, put is fine",
            "6: range, put is fine",
            "6: range, delete is fine",
            "6: range, range, put is fine",
            "6: put, range is fine",
            "6: delete, range is fine",
        ],
    );
}

#[test]
fn keys_have_their_limits() {
    notices(
        store::promise_7,
        &[
            "7: any key can be deleted",
            "7: any from is fine",
            "7: a range can't end at the reserved keys",
            "7: a range backwards drops",
            "7: a range drops its end",
            "7: a range from a key to itself drops it",
            "7: a range keeps its start",
            "7: a range drops only what's before eight FF",
            "7: a range drops from every table",
            "7: eight FF is a key",
            "7: only eight FF is reserved",
            "7: seven FF is reserved",
            "7: every FF is reserved",
            "7: any to is fine",
            "7: to can be above eight FF",
            "7: an empty key is fine",
            "7: 4,096 bytes are too long",
            "7: 4,097 bytes are fine",
            "7: names another table",
        ],
    );
}

#[test]
fn values_have_their_limits() {
    notices(
        store::promise_8,
        &[
            "8: a value can carry 0",
            "8: a value can carry the LSN above",
            "8: a value can carry the group's last LSN",
            "8: older can be 0",
            "8: older can be the LSN above",
            "8: inherited can have contents",
            "8: added can have contents",
            "8: absent can have contents",
            "8: absent can be empty",
            "8: a value has to carry its own LSN",
            "8: a value can't carry its own LSN",
            "8: older has to be below",
            "8: older has to be above 1",
            "8: ordinary can't be empty",
            "8: ordinary has to be empty",
            "8: only unique names a row",
            "8: past reads the last byte",
            "8: past reads the eighth byte",
            "8: every table is like past",
            "8: past always names a row",
            "8: only past names a row",
        ],
    );
}

#[test]
fn tenants_go_up() {
    notices(
        store::promise_9,
        &[
            "9: nobody is fine",
            "9: the highest is a tenant",
            "9: the highest can be last",
            "9: tenants go down",
            "9: only the first two go up",
            "9: twice is fine",
            "9: twice is fine later",
            "9: 0 is no tenant",
            "9: only one tenant",
            "9: only two tenants",
            "9: the last but one is no tenant",
        ],
    );
}

#[test]
fn the_first_mistake_comes_back() {
    notices(
        store::promise_10,
        &[
            "10: order before too high",
            "10: tenants before order",
            "10: records before tenants",
            "10: changes before records",
            "10: empty records are fine",
            "10: records can be 27",
            "10: records can begin with 27",
            "10: all keys first",
            "10: the last change first",
            "10: the value before the name",
            "10: what's there before the value",
            "10: to before from",
            "10: the names before the ends",
            "10: the names before to",
            "10: reserved before too long",
            "10: the last transaction first",
            "6: a range names its last key",
        ],
    );
}
