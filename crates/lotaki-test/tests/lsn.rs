//! `lotaki_store::Lsn`: where the numbers end, what comes after each one, and what can be done with
//! two of them.
//!
//! The numbers are written out here, so a wrong limit can't make a wrong answer look right.

use lotaki_store::Lsn;
use std::collections::{BTreeSet, HashMap};

/// 2 to the power of 48. Every LSN is below it.
const LIMIT: u64 = 281_474_976_710_656;

#[test]
fn the_limit_is_two_to_the_power_of_48() {
    assert_eq!(Lsn::LIMIT, LIMIT);
}

#[test]
fn the_next_one_is_one_higher() {
    for (this, next) in [
        (0, 1),
        (1, 2),
        (41, 42),
        // Where a type of 8, 16 or 32 bits would end.
        (255, 256),
        (65_535, 65_536),
        (2_147_483_647, 2_147_483_648),
        (4_294_967_295, 4_294_967_296),
        (140_737_488_355_327, 140_737_488_355_328),
        (281_474_976_710_653, 281_474_976_710_654),
    ] {
        assert_eq!(Lsn(this).next(), Some(Lsn(next)), "after {this}");
    }
}

/// The highest one is right below the limit. It has one before it and none after it.
#[test]
fn the_last_one_is_right_below_the_limit() {
    assert_eq!(Lsn(LIMIT - 2).next(), Some(Lsn(LIMIT - 1)));
    assert_eq!(Lsn(LIMIT - 1).next(), None);
}

/// Anybody can make such a number, because the field is public. There's nothing after it, and it
/// doesn't start again at 0.
#[test]
fn nothing_comes_after_a_number_that_is_too_high() {
    for this in [
        LIMIT,
        LIMIT + 1,
        LIMIT * 2 - 1,
        LIMIT * 2,
        u64::MAX / 2,
        u64::MAX / 2 + 1,
        u64::MAX - 1,
        u64::MAX,
    ] {
        assert_eq!(Lsn(this).next(), None, "after {this}");
    }
}

/// `next` takes a copy, so the one it was asked about is still there.
#[test]
fn asking_for_the_next_one_changes_nothing() {
    let this = Lsn(7);
    let next = this.next();
    assert_eq!(this, Lsn(7));
    assert_eq!(next, Some(Lsn(8)));
    assert_eq!(this.next(), next);
}

#[test]
fn the_order_is_that_of_the_numbers() {
    let mut mixed = [256, u64::MAX, 0, 1, LIMIT, 255, 2, LIMIT - 1].map(Lsn);
    mixed.sort();
    let sorted = [0, 1, 2, 255, 256, LIMIT - 1, LIMIT, u64::MAX].map(Lsn);
    assert_eq!(mixed, sorted);
    for this in [0, 1, 255, LIMIT - 2].map(Lsn) {
        let next = this.next();
        assert_eq!(next.map(|next| next > this), Some(true), "after {this:?}");
        assert_eq!(next.max(Some(this)), next, "after {this:?}");
    }
}

/// So it can be a key, in a map with an order and in one without.
#[test]
fn the_same_number_is_the_same_key() {
    let mut by_hash = HashMap::from([(Lsn(1), "first"), (Lsn(2), "second")]);
    assert_eq!(by_hash.insert(Lsn(2), "again"), Some("second"));
    assert_eq!(by_hash.get(&Lsn(1)), Some(&"first"));
    assert_eq!(by_hash.get(&Lsn(3)), None);
    let after = Lsn(1).next().and_then(|next| by_hash.get(&next));
    assert_eq!(after, Some(&"again"));
    let in_order = BTreeSet::from([Lsn(2), Lsn(1), Lsn(2)]);
    assert_eq!(Vec::from_iter(in_order), [Lsn(1), Lsn(2)]);
    assert_ne!(Lsn(1), Lsn(2));
}

/// A message about an LSN has to say which one it is.
#[test]
fn the_text_for_messages_has_the_number() {
    assert_eq!(format!("{:?}", Lsn(42)), "Lsn(42)");
    assert_eq!(format!("{:?}", Lsn(41).next()), "Some(Lsn(42))");
}
