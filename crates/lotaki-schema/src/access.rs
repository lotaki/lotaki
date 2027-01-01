//! Closed allowlist check for `.lotaki` access files when tables live in Rust.

use crate::error::SchemaError;

/// Checks that `source` follows the Rust-schema allowlist for `.lotaki` access files.
pub fn check_rust_access_lotaki(_source: &str) -> Result<(), SchemaError> {
    Err(SchemaError::InvalidSchema {
        file: None,
        line: None,
        column: None,
        message: "stub".to_owned(),
    })
}
