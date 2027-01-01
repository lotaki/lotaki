//! Schema types, validation, default filling, and wire codec stubs for `home`.

use crate::home::HomeError;
use crate::row::{ColumnType, RowPart};

/// A column definition inside a table schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnDef {
    /// Column number (`1..=65_535`).
    pub number: u16,
    /// Non-empty column name unique within its table.
    pub name: String,
    /// Column value type.
    pub ty: ColumnType,
    /// Whether the column may be empty.
    pub optional: bool,
    /// Whether the column is sealed under the tenant's key.
    pub sealed: bool,
    /// Whether the column is sealed under the person's key.
    pub personal: bool,
    /// Canonical cell bytes applied when the column is absent from a row part.
    pub default_bytes: Option<Vec<u8>>,
}

/// An index definition inside a table schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexDef {
    /// Global index number (`1..CUSTOMER_NUMBER_START`).
    pub number: u32,
    /// Non-empty index name unique within its table.
    pub name: String,
    /// Whether indexed values must be unique.
    pub unique: bool,
    /// Column numbers forming the index key in ascending order.
    pub columns: Vec<u16>,
}

/// A link definition between tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkDef {
    /// Global link number (`1..CUSTOMER_NUMBER_START`).
    pub number: u32,
    /// Non-empty link name unique within its table.
    pub name: String,
    /// Number of the target table inside the schema.
    pub target_table: u32,
    /// Source column numbers matching the target table's row key columns.
    pub source_columns: Vec<u16>,
}

/// A table schema definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableDef {
    /// Table number (`USER_TABLE_START..CUSTOMER_NUMBER_START`).
    pub number: u32,
    /// Non-empty table name unique across the schema.
    pub name: String,
    /// Whether rows in this table are shared across tenants in `home`.
    pub shared: bool,
    /// Column numbers forming the row key in ascending order.
    pub row_key_columns: Vec<u16>,
    /// Columns in strictly ascending number order.
    pub columns: Vec<ColumnDef>,
    /// Indexes in strictly ascending number order.
    pub indexes: Vec<IndexDef>,
    /// Links in strictly ascending number order.
    pub links: Vec<LinkDef>,
}

/// A complete checked schema version stored in `home`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schema {
    /// Schema version number (`>= 1`).
    pub version: u64,
    /// Tables in strictly ascending number order.
    pub tables: Vec<TableDef>,
}

/// Validates every invariant of `schema` before storing it.
pub fn validate_schema(_schema: &Schema) -> Result<(), HomeError> {
    Err(HomeError::InvalidSchema("not implemented".to_owned()))
}

/// Encodes a validated `Schema` deterministically.
pub fn encode_schema(_schema: &Schema) -> Result<Vec<u8>, HomeError> {
    Err(HomeError::InvalidSchema("not implemented".to_owned()))
}

/// Decodes and validates a `Schema` from canonical wire bytes.
pub fn decode_schema(_bytes: &[u8]) -> Result<Schema, HomeError> {
    Err(HomeError::InvalidSchema("not implemented".to_owned()))
}

/// Fills missing optional or defaulted columns in a decoded `RowPart` using `table`.
pub fn fill_missing_defaults(_table: &TableDef, _part: &mut RowPart) -> Result<(), HomeError> {
    Err(HomeError::InvalidSchema("not implemented".to_owned()))
}
