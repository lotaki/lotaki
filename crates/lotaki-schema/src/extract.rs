//! Direct Rust source extraction and atomic schema-file writing.

use crate::error::SchemaError;
use crate::traits::{AppSchema, SourceFile};
use std::path::Path;

/// Extracts an `AppSchema` directly from in-memory Rust `SourceFile` entries without `rustc`.
pub fn extract_schema_from_sources(
    _sources: &[SourceFile],
    _app_name: Option<&str>,
) -> Result<AppSchema, SchemaError> {
    Err(SchemaError::InvalidSchema {
        file: None,
        line: None,
        column: None,
        message: "stub".to_owned(),
    })
}

/// Extracts an `AppSchema` from `crate_root` and atomically writes canonical bytes to `out_path`.
pub fn write_schema_file(
    _crate_root: &Path,
    _app_name: Option<&str>,
    _out_path: &Path,
) -> Result<AppSchema, SchemaError> {
    Err(SchemaError::InvalidSchema {
        file: None,
        line: None,
        column: None,
        message: "stub".to_owned(),
    })
}
