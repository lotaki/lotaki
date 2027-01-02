//! `AppSchema` validation, shared naming/path helpers, and projection to `lotaki_core::home::Schema`.

use crate::error::SchemaError;
use crate::traits::{AppColumn, AppColumnType, AppSchema, AppTable, IdAssigner};
use lotaki_core::home::{ColumnDef, IndexDef, LinkDef, Schema, TableDef, validate_schema};
use lotaki_core::row::{ColumnType, ScalarType};
use lotaki_store::key::Decimal;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

pub(crate) fn invalid_schema(message: impl Into<String>) -> SchemaError {
    invalid_schema_at(None, None, None, message)
}

pub(crate) fn invalid_schema_at(
    file: Option<&str>,
    line: Option<u32>,
    column: Option<u32>,
    message: impl Into<String>,
) -> SchemaError {
    SchemaError::InvalidSchema {
        file: file.map(str::to_owned),
        line,
        column,
        message: message.into(),
    }
}

pub(crate) fn strip_raw_prefix(name: &str) -> &str {
    name.strip_prefix("r#").unwrap_or(name)
}

pub(crate) fn snake_case(input: &str) -> String {
    let chars: Vec<char> = strip_raw_prefix(input).chars().collect();
    let mut out = String::with_capacity(input.len().saturating_add(4));
    for (idx, &ch) in chars.iter().enumerate() {
        if ch.is_ascii_uppercase() {
            let prev = idx
                .checked_sub(1)
                .and_then(|i| chars.get(i))
                .copied()
                .unwrap_or('_');
            let next = chars.get(idx.saturating_add(1)).copied();
            if idx > 0
                && prev != '_'
                && (!prev.is_ascii_uppercase() || next.is_some_and(|c| c.is_ascii_lowercase()))
            {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn validate_lexical_relative_path(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return false;
    }
    let mut has_normal = false;
    for comp in Path::new(path).components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            _ => return false,
        }
    }
    has_normal
}

pub(crate) fn single_unique_index_name(table: &str, col: &str) -> String {
    format!("unique_{table}_{col}")
}

pub(crate) fn group_unique_index_name(table: &str, cols: &[String]) -> String {
    format!("unique_{table}_{}", cols.join("_"))
}

pub(crate) fn sort_unique_groups(groups: &mut [Vec<String>]) {
    groups.sort();
}

pub(crate) const fn decimal_scale_ok(ty: ColumnType) -> bool {
    match ty {
        ColumnType::Scalar(ScalarType::Decimal { scale })
        | ColumnType::Array(ScalarType::Decimal { scale }) => scale <= Decimal::MAX_SCALE,
        _ => true,
    }
}

const fn is_indexable_type(ty: &AppColumnType) -> bool {
    !matches!(
        ty,
        AppColumnType::Core(ColumnType::Array(_) | ColumnType::Json)
    )
}

fn is_valid_key_type(table_name: &str, ty: &AppColumnType) -> bool {
    match ty {
        AppColumnType::Core(ColumnType::Scalar(
            ScalarType::Int
            | ScalarType::Date
            | ScalarType::Time
            | ScalarType::Decimal { .. }
            | ScalarType::Uuid
            | ScalarType::Text,
        ))
        | AppColumnType::Choice(_) => true,
        AppColumnType::Id(target) => target == table_name,
        _ => false,
    }
}

fn to_core_column_type(ty: &AppColumnType) -> ColumnType {
    match ty {
        AppColumnType::Core(core_ty) => *core_ty,
        AppColumnType::Choice(_) => ColumnType::Scalar(ScalarType::Text),
        AppColumnType::Id(_) | AppColumnType::Link(_) => ColumnType::Scalar(ScalarType::Uuid),
    }
}

fn link_types_match(src: &AppColumnType, dst: &AppColumnType, target_table: &str) -> bool {
    src == dst
        || (matches!(src, AppColumnType::Link(t) if t == target_table)
            && matches!(dst, AppColumnType::Id(t) if t == target_table))
}

fn ensure_valid(ok: bool, message: &str) -> Result<(), SchemaError> {
    ok.then_some(()).ok_or_else(|| invalid_schema(message))
}

fn insert_unique_name<'a>(
    raw_seen: &mut BTreeSet<&'a str>,
    snake_seen: &mut BTreeSet<String>,
    name: &'a str,
    kind: &str,
) -> Result<(), SchemaError> {
    ensure_valid(!name.is_empty(), &format!("empty {kind} name"))?;
    ensure_valid(raw_seen.insert(name), &format!("duplicate {kind} name"))?;
    ensure_valid(
        snake_seen.insert(snake_case(name)),
        &format!("{kind} name collides after snake_case"),
    )
}

fn planned_indexes(table: &AppTable) -> Vec<(String, bool, Vec<String>)> {
    let mut out = Vec::new();
    for col in &table.columns {
        if col.unique {
            out.push((
                single_unique_index_name(&table.name, &col.name),
                true,
                vec![col.name.clone()],
            ));
        }
    }
    let mut groups = table.unique_groups.clone();
    sort_unique_groups(&mut groups);
    for group in groups {
        out.push((group_unique_index_name(&table.name, &group), true, group));
    }
    let mut explicit: Vec<_> = table.indexes.iter().collect();
    explicit.sort_by(|a, b| a.name.cmp(&b.name));
    for idx in explicit {
        out.push((idx.name.clone(), idx.unique, idx.columns.clone()));
    }
    out
}

fn validate_choices(schema: &AppSchema) -> Result<BTreeSet<&str>, SchemaError> {
    let mut raw_seen = BTreeSet::new();
    let mut snake_seen = BTreeSet::new();
    for choice in &schema.choices {
        insert_unique_name(&mut raw_seen, &mut snake_seen, &choice.name, "choice")?;
        ensure_valid(!choice.variants.is_empty(), "choice has no variants")?;
        let mut var_raw = BTreeSet::new();
        let mut var_snake = BTreeSet::new();
        for variant in &choice.variants {
            insert_unique_name(&mut var_raw, &mut var_snake, variant, "choice variant")?;
        }
    }
    Ok(raw_seen)
}

fn validate_columns<'a>(
    table: &'a AppTable,
    choices: &BTreeSet<&str>,
    tables_by_name: &BTreeMap<&str, &AppTable>,
) -> Result<(BTreeMap<&'a str, &'a AppColumn>, Vec<&'a AppColumn>), SchemaError> {
    ensure_valid(!table.shared, "shared tables are not supported yet")?;
    ensure_valid(!table.columns.is_empty(), "table has no columns")?;
    let mut raw_seen = BTreeSet::new();
    let mut snake_seen = BTreeSet::new();
    let mut cols_by_name = BTreeMap::new();
    let mut keys = Vec::new();
    for col in &table.columns {
        insert_unique_name(&mut raw_seen, &mut snake_seen, &col.name, "column")?;
        match &col.ty {
            AppColumnType::Core(core_ty) => {
                ensure_valid(decimal_scale_ok(*core_ty), "decimal scale exceeds 38")?;
            }
            AppColumnType::Choice(name) => {
                ensure_valid(choices.contains(name.as_str()), "unknown choice reference")?;
            }
            AppColumnType::Id(target) | AppColumnType::Link(target) => {
                ensure_valid(
                    tables_by_name.contains_key(target.as_str()),
                    "unknown table reference",
                )?;
            }
        }
        ensure_valid(
            !(col.protection.sealed && col.protection.personal),
            "column cannot be both sealed and personal",
        )?;
        if col.is_key {
            ensure_valid(
                !(col.optional
                    || col.protection.sealed
                    || col.protection.personal
                    || col.protection.can_hide),
                "key column cannot be optional or protected",
            )?;
            ensure_valid(
                is_valid_key_type(&table.name, &col.ty),
                "column type is not valid for a key",
            )?;
            keys.push(col);
        }
        if col.unique {
            ensure_valid(
                is_indexable_type(&col.ty),
                "unique column must not be array or json",
            )?;
        }
        cols_by_name.insert(col.name.as_str(), col);
    }
    ensure_valid(!keys.is_empty(), "table has no key column")?;
    for col in &table.columns {
        validate_personal_protection(table, col, &cols_by_name, tables_by_name)?;
    }
    Ok((cols_by_name, keys))
}

fn validate_personal_protection(
    table: &AppTable,
    col: &AppColumn,
    cols_by_name: &BTreeMap<&str, &AppColumn>,
    tables_by_name: &BTreeMap<&str, &AppTable>,
) -> Result<(), SchemaError> {
    if !col.protection.personal {
        return ensure_valid(
            col.protection.personal_by.is_none(),
            "personal_by requires personal",
        );
    }
    if table.is_people {
        return ensure_valid(
            col.protection.personal_by.is_none(),
            "personal_by is not allowed on the people table",
        );
    }
    let owner_name = col
        .protection
        .personal_by
        .as_deref()
        .ok_or_else(|| invalid_schema("non-people personal column requires personal_by"))?;
    let owner = cols_by_name
        .get(owner_name)
        .copied()
        .ok_or_else(|| invalid_schema("personal_by owner column does not exist"))?;
    let AppColumnType::Link(target_name) = &owner.ty else {
        return Err(invalid_schema("personal_by owner column must be a Link"));
    };
    let target_is_people = tables_by_name
        .get(target_name.as_str())
        .is_some_and(|target| target.is_people);
    ensure_valid(target_is_people, "personal_by must link to people table")?;
    ensure_valid(
        !(owner.optional
            || owner.protection.sealed
            || owner.protection.can_hide
            || owner.protection.personal),
        "personal_by owner link cannot be optional, sealed, or guarded",
    )
}

fn validate_index_columns<'a>(
    cols_by_name: &BTreeMap<&'a str, &'a AppColumn>,
    cols: &[String],
    min_len: usize,
    require_indexable: bool,
) -> Result<Vec<&'a AppColumn>, SchemaError> {
    ensure_valid(cols.len() >= min_len, "column list is too short")?;
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(cols.len());
    for name in cols {
        let col = cols_by_name
            .get(name.as_str())
            .copied()
            .ok_or_else(|| invalid_schema("referenced column does not exist"))?;
        ensure_valid(seen.insert(name.as_str()), "duplicate column reference")?;
        if require_indexable {
            ensure_valid(
                is_indexable_type(&col.ty),
                "indexed column must not be array or json",
            )?;
        }
        out.push(col);
    }
    Ok(out)
}

fn validate_table_indexes_and_specs(
    table: &AppTable,
    cols_by_name: &BTreeMap<&str, &AppColumn>,
) -> Result<(), SchemaError> {
    let mut group_sets = BTreeSet::new();
    for group in &table.unique_groups {
        let _ = validate_index_columns(cols_by_name, group, 2, true)?;
        let mut sorted: Vec<&str> = group.iter().map(String::as_str).collect();
        sorted.sort_unstable();
        ensure_valid(group_sets.insert(sorted), "duplicate unique group")?;
    }
    for idx in &table.indexes {
        ensure_valid(!idx.name.is_empty(), "empty index name")?;
        let _ = validate_index_columns(cols_by_name, &idx.columns, 1, true)?;
    }
    let mut index_names = BTreeSet::new();
    for (name, _, _) in planned_indexes(table) {
        ensure_valid(
            index_names.insert(name),
            "duplicate or colliding index name",
        )?;
    }
    for search in &table.search {
        ensure_valid(search.name.as_deref() != Some(""), "empty search spec name")?;
        let _ = validate_index_columns(cols_by_name, &search.columns, 1, false)?;
    }
    for meaning in &table.meaning {
        ensure_valid(
            meaning.name.as_deref() != Some(""),
            "empty meaning spec name",
        )?;
        ensure_valid(meaning.size > 0, "meaning size must be positive")?;
        let _ = validate_index_columns(cols_by_name, &meaning.from, 1, false)?;
    }
    Ok(())
}

fn validate_links(
    table: &AppTable,
    cols_by_name: &BTreeMap<&str, &AppColumn>,
    keys_by_table: &BTreeMap<&str, Vec<&AppColumn>>,
) -> Result<(), SchemaError> {
    let mut link_names = BTreeSet::new();
    for link in &table.links {
        ensure_valid(!link.name.is_empty(), "empty link name")?;
        ensure_valid(link_names.insert(link.name.as_str()), "duplicate link name")?;
        let target_keys = keys_by_table
            .get(link.target_table.as_str())
            .ok_or_else(|| invalid_schema("link target table does not exist"))?;
        let src_cols = validate_index_columns(cols_by_name, &link.source_columns, 1, false)?;
        ensure_valid(
            src_cols.len() == target_keys.len(),
            "link arity does not match target key",
        )?;
        for (src_col, dst_col) in src_cols.into_iter().zip(target_keys.iter()) {
            ensure_valid(
                !(src_col.protection.sealed || src_col.protection.personal),
                "link source column cannot be sealed or personal",
            )?;
            ensure_valid(
                link_types_match(&src_col.ty, &dst_col.ty, &link.target_table),
                "link column type does not match target key",
            )?;
        }
    }
    Ok(())
}

fn build_core_table(
    table_number: u32,
    table: &AppTable,
    table_ids: &BTreeMap<&str, u32>,
    assign_ids: &mut dyn IdAssigner,
    used_index_ids: &mut BTreeSet<u32>,
    used_link_ids: &mut BTreeSet<u32>,
) -> Result<TableDef, SchemaError> {
    let mut col_ids = BTreeMap::new();
    let mut core_cols = BTreeMap::new();
    let mut row_key_columns = Vec::new();
    for col in &table.columns {
        let col_id = assign_ids.column_id(&table.name, &col.name)?;
        let def = ColumnDef {
            number: col_id,
            name: col.name.clone(),
            ty: to_core_column_type(&col.ty),
            optional: col.optional,
            sealed: col.protection.sealed,
            personal: col.protection.personal,
            default_bytes: None,
        };
        ensure_valid(
            core_cols.insert(col_id, def).is_none(),
            "duplicate assigned column ID",
        )?;
        col_ids.insert(col.name.as_str(), col_id);
        if col.is_key {
            row_key_columns.push(col_id);
        }
    }
    let mut core_indexes = BTreeMap::new();
    for (idx_name, unique, cols) in planned_indexes(table) {
        let idx_id = assign_ids.index_id(&table.name, &idx_name)?;
        ensure_valid(used_index_ids.insert(idx_id), "duplicate assigned index ID")?;
        let col_nums = cols
            .iter()
            .filter_map(|n| col_ids.get(n.as_str()).copied())
            .collect();
        core_indexes.insert(
            idx_id,
            IndexDef {
                number: idx_id,
                name: idx_name,
                unique,
                columns: col_nums,
            },
        );
    }
    let sorted_links: BTreeMap<_, _> = table.links.iter().map(|l| (l.name.as_str(), l)).collect();
    let mut core_links = BTreeMap::new();
    for link in sorted_links.into_values() {
        let link_id = assign_ids.link_id(&table.name, &link.name)?;
        ensure_valid(used_link_ids.insert(link_id), "duplicate assigned link ID")?;
        let src_nums = link
            .source_columns
            .iter()
            .filter_map(|n| col_ids.get(n.as_str()).copied())
            .collect();
        let target_table = table_ids
            .get(link.target_table.as_str())
            .copied()
            .unwrap_or(0);
        core_links.insert(
            link_id,
            LinkDef {
                number: link_id,
                name: link.name.clone(),
                target_table,
                source_columns: src_nums,
            },
        );
    }
    Ok(TableDef {
        number: table_number,
        name: table.name.clone(),
        shared: false,
        row_key_columns,
        columns: core_cols.into_values().collect(),
        indexes: core_indexes.into_values().collect(),
        links: core_links.into_values().collect(),
    })
}

impl AppSchema {
    /// Validates every structural and protection invariant of this `AppSchema`.
    pub fn validate(&self) -> Result<(), SchemaError> {
        ensure_valid(self.schema_version >= 1, "schema_version must be >= 1")?;
        ensure_valid(!self.tables.is_empty(), "schema has no tables")?;
        let choices = validate_choices(self)?;

        let mut raw_tables = BTreeSet::new();
        let mut snake_tables = BTreeSet::new();
        let mut tables_by_name = BTreeMap::new();
        let mut people_count = 0_usize;
        for table in &self.tables {
            insert_unique_name(&mut raw_tables, &mut snake_tables, &table.name, "table")?;
            if table.is_people {
                people_count = people_count.saturating_add(1);
            }
            tables_by_name.insert(table.name.as_str(), table);
        }
        ensure_valid(people_count <= 1, "at most one people table is allowed")?;

        let mut validated = Vec::with_capacity(self.tables.len());
        let mut keys_by_table = BTreeMap::new();
        for table in &self.tables {
            let (cols, keys) = validate_columns(table, &choices, &tables_by_name)?;
            validate_table_indexes_and_specs(table, &cols)?;
            validated.push((table, cols));
            keys_by_table.insert(table.name.as_str(), keys);
        }
        for (table, cols) in &validated {
            validate_links(table, cols, &keys_by_table)?;
        }
        if let Some(access_file) = &self.access_file {
            ensure_valid(
                validate_lexical_relative_path(access_file),
                "access_file must be a valid relative path",
            )?;
        }
        Ok(())
    }

    /// Projects this `AppSchema` into a validated `lotaki_core::home::Schema` using `assign_ids`.
    pub fn to_core_schema(&self, assign_ids: &mut impl IdAssigner) -> Result<Schema, SchemaError> {
        self.to_core_schema_dyn(assign_ids)
    }

    fn to_core_schema_dyn(&self, assign_ids: &mut dyn IdAssigner) -> Result<Schema, SchemaError> {
        self.validate()?;
        let mut sorted_tables: Vec<&AppTable> = self.tables.iter().collect();
        sorted_tables.sort_by(|a, b| a.name.cmp(&b.name));

        let mut table_ids = BTreeMap::new();
        let mut numbered_tables = BTreeMap::new();
        for table in sorted_tables {
            let id = assign_ids.table_id(&table.name)?;
            ensure_valid(
                numbered_tables.insert(id, table).is_none(),
                "duplicate assigned table ID",
            )?;
            table_ids.insert(table.name.as_str(), id);
        }

        let mut used_index_ids = BTreeSet::new();
        let mut used_link_ids = BTreeSet::new();
        let mut core_tables = Vec::with_capacity(numbered_tables.len());
        for (table_number, table) in numbered_tables {
            core_tables.push(build_core_table(
                table_number,
                table,
                &table_ids,
                assign_ids,
                &mut used_index_ids,
                &mut used_link_ids,
            )?);
        }
        let core = Schema {
            version: u64::from(self.schema_version),
            tables: core_tables,
        };
        validate_schema(&core)?;
        Ok(core)
    }
}
