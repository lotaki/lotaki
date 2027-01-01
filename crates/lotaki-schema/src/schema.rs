//! `AppSchema` validation and projection to `lotaki_core::home::Schema`.

use crate::error::SchemaError;
use crate::traits::{AppSchema, IdAssigner};
use lotaki_core::home::Schema;

impl AppSchema {
    /// Validates every structural and protection invariant of this `AppSchema`.
    pub fn validate(&self) -> Result<(), SchemaError> {
        Err(SchemaError::InvalidSchema {
            file: None,
            line: None,
            column: None,
            message: "stub".to_owned(),
        })
    }

    /// Projects this `AppSchema` into a validated `lotaki_core::home::Schema` using `assign_ids`.
    pub fn to_core_schema(&self, _assign_ids: &mut impl IdAssigner) -> Result<Schema, SchemaError> {
        Err(SchemaError::InvalidSchema {
            file: None,
            line: None,
            column: None,
            message: "stub".to_owned(),
        })
    }
}
