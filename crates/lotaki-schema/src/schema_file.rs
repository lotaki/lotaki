//! Deterministic canonical schema-file codec for `AppSchema`.

use crate::error::SchemaError;
use crate::traits::AppSchema;

/// Encodes `schema` into canonical `schema_version: 1` JSON bytes.
pub fn encode_schema_file(_schema: &AppSchema) -> Result<Vec<u8>, SchemaError> {
    Err(SchemaError::InvalidSchema {
        file: None,
        line: None,
        column: None,
        message: "stub".to_owned(),
    })
}

/// Decodes and validates canonical `schema_version: 1` JSON bytes into an `AppSchema`.
pub fn decode_schema_file(_bytes: &[u8]) -> Result<AppSchema, SchemaError> {
    Err(SchemaError::InvalidSchema {
        file: None,
        line: None,
        column: None,
        message: "stub".to_owned(),
    })
}
