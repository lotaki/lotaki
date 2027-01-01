//! Schema types, validation, default filling, and wire codec for `home`.

use crate::home::{CUSTOMER_NUMBER_START, HomeError, USER_TABLE_START};
use crate::row::{
    ColumnFlag, ColumnType, RawColumn, RowError, RowPart, ScalarType, decode_cell, put_bytes,
    put_var_u64, take_bytes, take_var_u64,
};
use lotaki_store::key::Decimal;
use std::collections::{BTreeMap, BTreeSet};

const MIN_TABLE_BYTES: usize = 22;
const MIN_COL_BYTES: usize = 9;
const MIN_INDEX_BYTES: usize = 10;
const MIN_LINK_BYTES: usize = 13;

pub(crate) fn ensure_home(ok: bool, err: HomeError) -> Result<(), HomeError> {
    ok.then_some(()).ok_or(err)
}

pub(crate) fn take_fixed<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], HomeError> {
    let (head, rest) = input.split_first_chunk::<N>().ok_or(HomeError::Truncated)?;
    *input = rest;
    Ok(*head)
}

pub(crate) fn take_byte(input: &mut &[u8]) -> Result<u8, HomeError> {
    take_fixed::<1>(input).map(|[b]| b)
}

pub(crate) fn take_u32_le(input: &mut &[u8]) -> Result<u32, HomeError> {
    take_fixed::<4>(input).map(u32::from_le_bytes)
}

pub(crate) fn take_u64_le(input: &mut &[u8]) -> Result<u64, HomeError> {
    take_fixed::<8>(input).map(u64::from_le_bytes)
}

pub(crate) fn take_count(input: &mut &[u8], min_elem: usize) -> Result<usize, HomeError> {
    let n = usize::try_from(take_var_u64(input)?).unwrap_or(usize::MAX);
    ensure_home(
        n <= input.len().checked_div(min_elem).unwrap_or(0),
        HomeError::Truncated,
    )?;
    Ok(n)
}

pub(crate) fn take_fixed_vec<const N: usize, T>(
    input: &mut &[u8],
    parse: fn([u8; N]) -> T,
) -> Result<Vec<T>, HomeError> {
    let count = take_count(input, N)?;
    let (chunks, _) = input.as_chunks::<N>();
    let out = chunks.iter().take(count).copied().map(parse).collect();
    *input = input.get(count.wrapping_mul(N)..).unwrap_or_default();
    Ok(out)
}

pub(crate) fn take_utf8(
    input: &mut &[u8],
    on_err: fn(&'static str) -> HomeError,
) -> Result<String, HomeError> {
    let raw = take_bytes(input)?;
    std::str::from_utf8(raw)
        .map(str::to_owned)
        .map_err(|_| on_err("invalid UTF-8"))
}

pub(crate) fn check_ascending<K: Ord>(
    keys: impl IntoIterator<Item = K>,
    on_err: impl FnOnce() -> HomeError,
) -> Result<(), HomeError> {
    let mut prev: Option<K> = None;
    for key in keys {
        if prev.as_ref().is_some_and(|p| key <= *p) {
            return Err(on_err());
        }
        prev = Some(key);
    }
    Ok(())
}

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

pub(crate) fn bad_schema(why: &'static str) -> HomeError {
    HomeError::InvalidSchema(why.to_owned())
}

fn check_table_column_ids(columns: &[ColumnDef]) -> Result<(), HomeError> {
    ensure_home(!columns.is_empty(), bad_schema("table has no columns"))?;
    let mut prev = 0_u16;
    for col in columns {
        ensure_home(
            col.number > prev,
            bad_schema("column numbers must be non-zero and strictly ascending"),
        )?;
        prev = col.number;
    }
    Ok(())
}

fn check_column_scale(ty: ColumnType) -> Result<(), HomeError> {
    let scale = match ty {
        ColumnType::Scalar(ScalarType::Decimal { scale })
        | ColumnType::Array(ScalarType::Decimal { scale }) => scale,
        _ => 0,
    };
    ensure_home(
        scale <= Decimal::MAX_SCALE,
        bad_schema("decimal scale exceeds 38"),
    )
}

fn is_row_key_type(ty: ColumnType) -> bool {
    matches!(
        ty,
        ColumnType::Scalar(
            ScalarType::Int
                | ScalarType::Date
                | ScalarType::Time
                | ScalarType::Decimal { .. }
                | ScalarType::Uuid
                | ScalarType::Text
        )
    )
}

fn check_col_refs<'a>(table: &'a TableDef, ids: &[u16]) -> Result<Vec<&'a ColumnDef>, HomeError> {
    ensure_home(
        !ids.is_empty(),
        bad_schema("column reference list is empty"),
    )?;
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        ensure_home(seen.insert(id), bad_schema("duplicate column reference"))?;
        let col = table
            .columns
            .binary_search_by_key(&id, |c| c.number)
            .ok()
            .and_then(|i| table.columns.get(i))
            .ok_or_else(|| bad_schema("referenced column does not exist"))?;
        out.push(col);
    }
    Ok(out)
}

fn check_item_number(number: u32, prev: u32) -> Result<u32, HomeError> {
    ensure_home(
        (1..CUSTOMER_NUMBER_START).contains(&number),
        bad_schema("schema item number out of range"),
    )?;
    ensure_home(
        number > prev,
        bad_schema("schema item numbers must be strictly ascending"),
    )?;
    Ok(number)
}

fn validate_table(
    table: &TableDef,
    global_indexes: &mut BTreeSet<u32>,
) -> Result<Vec<ColumnType>, HomeError> {
    check_table_column_ids(&table.columns)?;
    let mut col_names = BTreeSet::new();
    for col in &table.columns {
        ensure_home(
            !col.name.is_empty() && col_names.insert(col.name.as_str()),
            bad_schema("empty or duplicate column name"),
        )?;
        check_column_scale(col.ty)?;
        if let Some(default_bytes) = &col.default_bytes {
            ensure_home(
                !(col.sealed || col.personal),
                bad_schema("sealed or personal column cannot have a default"),
            )?;
            let _val = decode_cell(col.ty, default_bytes)
                .map_err(|_| bad_schema("invalid column default bytes"))?;
        }
    }

    let row_key_cols = check_col_refs(table, &table.row_key_columns)?;
    let mut row_key_types = Vec::with_capacity(row_key_cols.len());
    for col in row_key_cols {
        ensure_home(
            !(col.optional || col.sealed || col.personal),
            bad_schema("row key column cannot be optional, sealed, or personal"),
        )?;
        ensure_home(
            is_row_key_type(col.ty),
            bad_schema("column type not allowed in row key"),
        )?;
        row_key_types.push(col.ty);
    }

    let mut prev_idx = 0_u32;
    let mut idx_names = BTreeSet::new();
    for index in &table.indexes {
        prev_idx = check_item_number(index.number, prev_idx)?;
        ensure_home(
            global_indexes.insert(index.number),
            bad_schema("duplicate global index number"),
        )?;
        ensure_home(
            !index.name.is_empty() && idx_names.insert(index.name.as_str()),
            bad_schema("empty or duplicate index name"),
        )?;
        for col in check_col_refs(table, &index.columns)? {
            ensure_home(
                matches!(col.ty, ColumnType::Scalar(_)),
                bad_schema("indexed column must be scalar"),
            )?;
        }
    }
    Ok(row_key_types)
}

fn validate_links(
    table: &TableDef,
    table_info: &BTreeMap<u32, (bool, Vec<ColumnType>)>,
    global_links: &mut BTreeSet<u32>,
) -> Result<(), HomeError> {
    let mut prev_link = 0_u32;
    let mut link_names = BTreeSet::new();
    for link in &table.links {
        prev_link = check_item_number(link.number, prev_link)?;
        ensure_home(
            global_links.insert(link.number),
            bad_schema("duplicate global link number"),
        )?;
        ensure_home(
            !link.name.is_empty() && link_names.insert(link.name.as_str()),
            bad_schema("empty or duplicate link name"),
        )?;
        let &(target_shared, ref target_key_types) = table_info
            .get(&link.target_table)
            .ok_or_else(|| bad_schema("link target table does not exist"))?;
        ensure_home(
            !table.shared || target_shared,
            bad_schema("shared table cannot link to non-shared table"),
        )?;
        let src_cols = check_col_refs(table, &link.source_columns)?;
        ensure_home(
            src_cols.len() == target_key_types.len(),
            bad_schema("link column count does not match target row key"),
        )?;
        for (src, &dst_ty) in src_cols.into_iter().zip(target_key_types) {
            ensure_home(
                !(src.sealed || src.personal),
                bad_schema("link source column cannot be sealed or personal"),
            )?;
            ensure_home(
                src.ty == dst_ty,
                bad_schema("link column type does not match target row key"),
            )?;
        }
    }
    Ok(())
}

/// Validates every invariant of `schema` before storing it.
pub fn validate_schema(schema: &Schema) -> Result<(), HomeError> {
    ensure_home(
        schema.version >= 1,
        bad_schema("schema version must be >= 1"),
    )?;
    let mut prev_table = 0_u32;
    let mut table_names = BTreeSet::new();
    let mut global_indexes = BTreeSet::new();
    let mut table_info = BTreeMap::new();
    for table in &schema.tables {
        ensure_home(
            (USER_TABLE_START..CUSTOMER_NUMBER_START).contains(&table.number),
            bad_schema("table number out of range"),
        )?;
        ensure_home(
            table.number > prev_table,
            bad_schema("table numbers must be strictly ascending"),
        )?;
        prev_table = table.number;
        ensure_home(
            !table.name.is_empty() && table_names.insert(table.name.as_str()),
            bad_schema("empty or duplicate table name"),
        )?;
        let row_key_types = validate_table(table, &mut global_indexes)?;
        table_info.insert(table.number, (table.shared, row_key_types));
    }
    let mut global_links = BTreeSet::new();
    for table in &schema.tables {
        validate_links(table, &table_info, &mut global_links)?;
    }
    Ok(())
}

fn put_u16_vec(cols: &[u16], out: &mut Vec<u8>) {
    put_var_u64(cols.len() as u64, out);
    for &col in cols {
        out.extend_from_slice(&col.to_le_bytes());
    }
}

fn take_u16_le(input: &mut &[u8]) -> Result<u16, HomeError> {
    take_fixed::<2>(input).map(u16::from_le_bytes)
}

fn take_u16_vec(input: &mut &[u8]) -> Result<Vec<u16>, HomeError> {
    take_fixed_vec(input, u16::from_le_bytes)
}

fn put_scalar_type(ty: ScalarType, out: &mut Vec<u8>) {
    out.push(ty.array_tag());
    if let ScalarType::Decimal { scale } = ty {
        out.push(scale);
    }
}

fn take_scalar_type(input: &mut &[u8]) -> Result<ScalarType, HomeError> {
    match take_byte(input)? {
        1 => Ok(ScalarType::Bool),
        2 => Ok(ScalarType::Int),
        3 => Ok(ScalarType::Date),
        4 => Ok(ScalarType::Time),
        5 => Ok(ScalarType::Float),
        6 => {
            let scale = take_byte(input)?;
            ensure_home(
                scale <= Decimal::MAX_SCALE,
                bad_schema("decimal scale exceeds 38"),
            )?;
            Ok(ScalarType::Decimal { scale })
        }
        7 => Ok(ScalarType::Text),
        8 => Ok(ScalarType::Bytes),
        9 => Ok(ScalarType::Uuid),
        _ => Err(bad_schema("invalid scalar type tag")),
    }
}

fn put_column_type(ty: ColumnType, out: &mut Vec<u8>) {
    match ty {
        ColumnType::Scalar(s) => {
            out.push(0);
            put_scalar_type(s, out);
        }
        ColumnType::Array(s) => {
            out.push(1);
            put_scalar_type(s, out);
        }
        ColumnType::Json => out.push(2),
    }
}

fn take_column_type(input: &mut &[u8]) -> Result<ColumnType, HomeError> {
    match take_byte(input)? {
        0 => take_scalar_type(input).map(ColumnType::Scalar),
        1 => take_scalar_type(input).map(ColumnType::Array),
        2 => Ok(ColumnType::Json),
        _ => Err(bad_schema("invalid column type tag")),
    }
}

fn take_bool(input: &mut &[u8]) -> Result<bool, HomeError> {
    match take_byte(input)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(bad_schema("invalid boolean byte")),
    }
}

/// Encodes a validated `Schema` deterministically.
pub fn encode_schema(schema: &Schema) -> Result<Vec<u8>, HomeError> {
    validate_schema(schema)?;
    let mut out = Vec::new();
    put_var_u64(schema.version, &mut out);
    put_var_u64(schema.tables.len() as u64, &mut out);
    for table in &schema.tables {
        out.extend_from_slice(&table.number.to_le_bytes());
        put_bytes(table.name.as_bytes(), &mut out);
        out.push(u8::from(table.shared));
        put_u16_vec(&table.row_key_columns, &mut out);
        put_var_u64(table.columns.len() as u64, &mut out);
        for col in &table.columns {
            out.extend_from_slice(&col.number.to_le_bytes());
            put_bytes(col.name.as_bytes(), &mut out);
            put_column_type(col.ty, &mut out);
            out.extend_from_slice(&[
                u8::from(col.optional),
                u8::from(col.sealed),
                u8::from(col.personal),
            ]);
            match &col.default_bytes {
                None => out.push(0),
                Some(bytes) => {
                    out.push(1);
                    put_bytes(bytes, &mut out);
                }
            }
        }
        put_var_u64(table.indexes.len() as u64, &mut out);
        for index in &table.indexes {
            out.extend_from_slice(&index.number.to_le_bytes());
            put_bytes(index.name.as_bytes(), &mut out);
            out.push(u8::from(index.unique));
            put_u16_vec(&index.columns, &mut out);
        }
        put_var_u64(table.links.len() as u64, &mut out);
        for link in &table.links {
            out.extend_from_slice(&link.number.to_le_bytes());
            put_bytes(link.name.as_bytes(), &mut out);
            out.extend_from_slice(&link.target_table.to_le_bytes());
            put_u16_vec(&link.source_columns, &mut out);
        }
    }
    Ok(out)
}

fn decode_table(input: &mut &[u8]) -> Result<TableDef, HomeError> {
    let number = take_u32_le(input)?;
    let name = take_utf8(input, bad_schema)?;
    let shared = take_bool(input)?;
    let row_key_columns = take_u16_vec(input)?;

    let col_count = take_count(input, MIN_COL_BYTES)?;
    let mut columns = Vec::with_capacity(col_count);
    for _ in 0..col_count {
        let col_number = take_u16_le(input)?;
        let col_name = take_utf8(input, bad_schema)?;
        let ty = take_column_type(input)?;
        let optional = take_bool(input)?;
        let sealed = take_bool(input)?;
        let personal = take_bool(input)?;
        let default_bytes = match take_byte(input)? {
            0 => None,
            1 => Some(take_bytes(input)?.to_vec()),
            _ => return Err(bad_schema("invalid optional default tag")),
        };
        columns.push(ColumnDef {
            number: col_number,
            name: col_name,
            ty,
            optional,
            sealed,
            personal,
            default_bytes,
        });
    }

    let idx_count = take_count(input, MIN_INDEX_BYTES)?;
    let mut indexes = Vec::with_capacity(idx_count);
    for _ in 0..idx_count {
        indexes.push(IndexDef {
            number: take_u32_le(input)?,
            name: take_utf8(input, bad_schema)?,
            unique: take_bool(input)?,
            columns: take_u16_vec(input)?,
        });
    }

    let link_count = take_count(input, MIN_LINK_BYTES)?;
    let mut links = Vec::with_capacity(link_count);
    for _ in 0..link_count {
        links.push(LinkDef {
            number: take_u32_le(input)?,
            name: take_utf8(input, bad_schema)?,
            target_table: take_u32_le(input)?,
            source_columns: take_u16_vec(input)?,
        });
    }

    Ok(TableDef {
        number,
        name,
        shared,
        row_key_columns,
        columns,
        indexes,
        links,
    })
}

/// Decodes and validates a `Schema` from canonical wire bytes.
pub fn decode_schema(bytes: &[u8]) -> Result<Schema, HomeError> {
    let mut rest = bytes;
    let version = take_var_u64(&mut rest)?;
    let table_count = take_count(&mut rest, MIN_TABLE_BYTES)?;
    let mut tables = Vec::with_capacity(table_count);
    for _ in 0..table_count {
        tables.push(decode_table(&mut rest)?);
    }
    ensure_home(rest.is_empty(), HomeError::TrailingBytes)?;
    let schema = Schema { version, tables };
    validate_schema(&schema)?;
    Ok(schema)
}

/// Fills missing optional or defaulted columns in a decoded `RowPart` using `table`.
pub fn fill_missing_defaults(table: &TableDef, part: &mut RowPart) -> Result<(), HomeError> {
    check_table_column_ids(&table.columns)?;
    let mut prev_id = 0_u16;
    for col in &part.columns {
        ensure_home(col.id > prev_id, HomeError::Row(RowError::BadColumnId))?;
        prev_id = col.id;
    }
    let mut merged = BTreeMap::new();
    for col in &part.columns {
        merged.insert(col.id, col.clone());
    }
    for def in &table.columns {
        if merged.contains_key(&def.number) {
            continue;
        }
        let col = if let Some(bytes) = &def.default_bytes {
            RawColumn {
                id: def.number,
                flag: ColumnFlag::Plain,
                bytes: bytes.clone(),
            }
        } else if def.optional {
            RawColumn {
                id: def.number,
                flag: ColumnFlag::Empty,
                bytes: Vec::new(),
            }
        } else {
            return Err(HomeError::MissingRequiredColumn {
                table: table.number,
                column: def.number,
            });
        };
        merged.insert(def.number, col);
    }
    part.columns = merged.into_values().collect();
    Ok(())
}
