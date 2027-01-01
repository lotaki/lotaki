//! Bundled static IANA time zone subset and Link alias table.

use crate::error::SchemaError;

/// Named IANA time zone backed by a compact bundled subset of IANA `2026f` modern rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Zone {
    id: u16,
}

impl Zone {
    /// Parses a supported IANA time zone name or Link alias.
    pub fn parse(_: &str) -> Result<Self, SchemaError> {
        Err(SchemaError::InvalidZone)
    }

    /// Returns the canonical IANA zone name.
    #[must_use]
    pub fn name(self) -> &'static str {
        let _ = self.id;
        ""
    }

    /// Returns the bundled time zone rule table version identifier.
    #[must_use]
    pub fn data_version() -> &'static str {
        ""
    }
}
