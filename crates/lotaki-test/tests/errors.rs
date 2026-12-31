//! The text of `StoreError`: it names the LSNs and the table and never a key. Apart from that the words
//! are up to whoever writes them.

use lotaki_store::{Lsn, StoreError, Table};
use std::error::Error;

/// Every table, by its name in `docs/format.md`.
const NAMES: [(Table, &str); 11] = [
    (Table::Meta, "meta"),
    (Table::Row, "row"),
    (Table::Unique, "unique"),
    (Table::Index, "index"),
    (Table::Link, "link"),
    (Table::Plugin, "plugin"),
    (Table::Block, "block"),
    (Table::Past, "past"),
    (Table::PastOrder, "past_order"),
    (Table::Brought, "brought"),
    (Table::Once, "once"),
];

const THERE: Option<Lsn> = Some(Lsn(7_340_519));

/// Those that name a table, all about the same one and the same key.
fn with_table(table: Table, key: &[u8]) -> [StoreError; 7] {
    let key = key.to_vec();
    [
        StoreError::EmptyKey { table },
        StoreError::KeyTooLong { table },
        StoreError::Reserved { table },
        StoreError::TwiceInOne {
            table,
            key: key.clone(),
        },
        StoreError::BadValue {
            table,
            key: key.clone(),
        },
        StoreError::Replaced {
            table,
            key: key.clone(),
            there: THERE,
        },
        StoreError::Replaced {
            table,
            key,
            there: None,
        },
    ]
}

fn with_lsn(lsn: Lsn) -> [StoreError; 4] {
    [
        StoreError::OutOfOrder { next: lsn },
        StoreError::Backwards { next: lsn },
        StoreError::Trimmed { oldest: lsn },
        StoreError::Replaced {
            table: Table::Row,
            key: b"key".to_vec(),
            there: Some(lsn),
        },
    ]
}

fn with_reason(reason: &str) -> [StoreError; 4] {
    [
        StoreError::Stopped(reason.to_owned()),
        StoreError::Damaged(reason.to_owned()),
        StoreError::Io(reason.to_owned()),
        StoreError::MaybeSaved(reason.to_owned()),
    ]
}

/// One of every kind, and `Replaced` in both of its forms.
fn all() -> Vec<StoreError> {
    let mut all = vec![
        StoreError::TooHigh,
        StoreError::BadTenants,
        StoreError::BadRecords,
        StoreError::TooBig,
    ];
    all.extend(with_table(Table::Row, b"key"));
    all.extend(with_lsn(Lsn(42)).into_iter().take(3));
    all.extend(with_reason("because"));
    all
}

/// Whether this is in the text and isn't part of a longer word or number.
fn has(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|part| part == word)
}

#[test]
fn the_table_is_named_as_in_the_format() {
    for (table, name) in NAMES {
        for error in with_table(table, b"key") {
            let text = error.to_string();
            assert!(has(&text, name), "{name} is missing: {text}");
        }
    }
}

/// So the name is that of the table and not a word that's always there.
#[test]
fn another_table_gives_another_text() {
    for (table, name) in NAMES {
        for (other, other_name) in NAMES {
            for (one, two) in with_table(table, b"key")
                .into_iter()
                .zip(with_table(other, b"key"))
            {
                let same = one.to_string() == two.to_string();
                assert_eq!(same, table == other, "{name}, {other_name}: {one}");
            }
        }
    }
}

#[test]
fn the_lsn_is_named() {
    for lsn in [0, 1, 7_340_519, Lsn::LIMIT, u64::MAX] {
        for error in with_lsn(Lsn(lsn)) {
            let text = error.to_string();
            assert!(has(&text, &lsn.to_string()), "{lsn} is missing: {text}");
        }
    }
    let too_high = StoreError::TooHigh.to_string();
    assert!(
        has(&too_high, &Lsn::LIMIT.to_string()),
        "{} is missing: {too_high}",
        Lsn::LIMIT
    );
}

#[test]
fn the_reason_is_named() {
    for reason in ["the disk is full", "no such file (os error 2)"] {
        for error in with_reason(reason) {
            let text = error.to_string();
            assert!(text.contains(reason), "{reason} is missing: {text}");
        }
    }
}

/// It says so in words, and not with a number or the way Rust writes an `Option`.
#[test]
fn replaced_says_that_nothing_is_there() {
    let [.., nothing] = with_table(Table::Row, b"key").map(|error| error.to_string());
    assert!(nothing.contains("nothing"), "{nothing}");
    assert!(!nothing.contains("None"), "{nothing}");
    assert!(!nothing.contains(|c: char| c.is_ascii_digit()), "{nothing}");
}

/// The two keys have no byte in common. If the texts are the same, nothing of a key is in there, in
/// whatever form it could be written.
#[test]
fn no_key_is_in_the_text() {
    let one = with_table(Table::Unique, b"ada@example.com");
    let two = with_table(Table::Unique, &[0xF7; 15]);
    for (one, two) in one.into_iter().zip(two) {
        assert_ne!(one.to_string(), "");
        assert_eq!(one.to_string(), two.to_string());
        assert_eq!(format!("{one:?}"), format!("{two:?}"));
        assert_eq!(format!("{one:#?}"), format!("{two:#?}"));
    }
}

/// `unwrap` and most logs print this one.
#[test]
fn debug_prints_the_same_as_display() {
    for error in all() {
        let text = error.to_string();
        assert_ne!(text, "");
        assert_eq!(format!("{error:?}"), text);
        assert_eq!(format!("{error:#?}"), text);
    }
}

#[test]
fn each_one_has_a_text_of_its_own() {
    let texts: Vec<String> = all().iter().map(ToString::to_string).collect();
    for (place, text) in texts.iter().enumerate() {
        assert!(!text.trim().is_empty(), "number {place} says nothing");
        let first = texts.iter().position(|other| other == text);
        assert_eq!(first, Some(place), "twice: {text}");
    }
}

/// So `?` can turn it into a boxed error, also one that goes to another thread.
#[test]
fn it_is_an_error() {
    for error in all() {
        let text = error.to_string();
        assert_ne!(text, "");
        let boxed: Box<dyn Error + Send + Sync> = error.clone().into();
        assert_eq!(boxed.to_string(), text);
        assert_eq!(boxed.downcast_ref::<StoreError>(), Some(&error));
    }
}
