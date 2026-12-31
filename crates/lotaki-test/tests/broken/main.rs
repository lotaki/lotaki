//! Tests of the checks themselves. None of them needs `Memory`.

use lotaki_test::store;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

mod reading;
mod right_reading;
mod right_writing;
mod simple;
mod writing;

#[test]
fn all_runs_every_promise() {
    store::all(&|| Arc::new(right_reading::Right::new()));
    let broken =
        || store::all(&|| Arc::new(right_reading::Right::with("an empty store has a row")));
    assert!(
        catch_unwind(AssertUnwindSafe(broken)).is_err(),
        "all did not catch a broken store"
    );
}
