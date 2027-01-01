//! What a store promises, one function for each promise.
//!
//! Each takes a function that opens an empty store, and panics if the promise isn't kept. They accept
//! everything the promise allows, so they're right for every store.

use lotaki_store::Store;
use std::sync::Arc;

mod failures;
mod helpers;
mod log;
mod numbers;
mod reading;
mod records;
mod writing;

pub use failures::{FailureHarness, FailurePoint, promise_23};
pub use log::{promise_17, promise_18, promise_19, promise_20, promise_21};
pub use numbers::{promise_14, promise_15, promise_16};
pub use reading::{promise_11, promise_12, promise_13, promise_22};
pub use records::{Simple, records};
pub use writing::{
    promise_1, promise_2, promise_3, promise_4, promise_5, promise_6, promise_7, promise_8,
    promise_9, promise_10,
};

/// Every promise, one after another. Each gets stores of its own.
pub fn all(open: &dyn Fn() -> Arc<dyn Store>) {
    for promise in [
        promise_1, promise_2, promise_3, promise_4, promise_5, promise_6, promise_7, promise_8,
        promise_9, promise_10, promise_11, promise_12, promise_13, promise_14, promise_15,
        promise_16, promise_17, promise_18, promise_19, promise_20, promise_21, promise_22,
    ] {
        promise(open);
    }
}
