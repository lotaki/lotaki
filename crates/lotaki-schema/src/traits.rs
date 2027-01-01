//! Compile-time table traits, column handles, and `AppSchema` metadata structs.

use crate::error::SchemaError;
use lotaki_core::row::ColumnType;
use std::fmt::{self, Debug, Formatter};
use std::marker::PhantomData;

/// Choice enum stored as canonical text with `snake_case` variant names.
pub trait Choice: Copy + Eq + 'static {
    /// Schema name of the choice type.
    const NAME: &'static str;
    /// Declared variant names in `snake_case`.
    const VARIANTS: &'static [&'static str];

    /// Returns the variant's canonical `snake_case` name.
    #[must_use]
    fn as_str(self) -> &'static str;

    /// Parses a variant from its canonical `snake_case` name.
    fn parse(value: &str) -> Result<Self, SchemaError>;
}

/// Non-recursive table trait emitted by `#[derive(Table)]`.
pub trait Table: Sized + 'static {
    /// Schema table name in `snake_case`.
    const TABLE_NAME: &'static str;
    /// Whether this table is marked `#[table(people)]`.
    const IS_PEOPLE: bool;
    /// Type-level flag (`False` or `True`) checked by `app!` via `AddPeopleFlag`.
    type IsPeopleFlag: 'static;
    /// Primary key type or tuple of key types in declared order.
    type Key: 'static;
    /// Generated typed column-handle struct.
    type Columns: 'static;

    /// Builds the runtime `AppTable` metadata for this table.
    fn schema_def() -> AppTable;
}

/// Marker emitted by `app!` for every table included in app `A`.
pub trait InApp<A> {}

/// Non-recursive link membership check emitted by `#[derive(Table)]`.
pub trait LinksInApp<A>: Table {}

/// Marker emitted iff `#[table(people)]` is present.
pub trait PersonTable: Table {}

/// Type-level boolean `false` for `Table::IsPeopleFlag`.
pub struct False;

/// Type-level boolean `true` for `Table::IsPeopleFlag`.
pub struct True;

/// Type-level accumulator state: zero people tables seen.
pub struct NoPeople;

/// Type-level accumulator state: one people table seen.
pub struct OnePeople;

/// Type-level accumulator accepting at most one `True` flag across an app's tables.
pub trait AddPeopleFlag<F> {
    /// Next accumulator state after folding in `F`.
    type Next;
}

impl AddPeopleFlag<False> for NoPeople {
    type Next = NoPeople;
}

impl AddPeopleFlag<True> for NoPeople {
    type Next = OnePeople;
}

impl AddPeopleFlag<False> for OnePeople {
    type Next = OnePeople;
}

/// Forces evaluation of an `AddPeopleFlag` accumulator chain inside `app!`.
pub const fn people_ok<T>() {}

/// Forces verification that `#[personal(by = ...)]` targets a `PersonTable`.
pub const fn check_person_table<T: PersonTable>() {}

/// Typed column handle emitted as table constants (for example `Asset::STATUS`).
/// Implements `Clone`, `Copy`, and `Debug` manually with no bounds on `T` or `V`.
pub struct Column<T, V> {
    /// Declared column name.
    pub name: &'static str,
    _marker: PhantomData<fn() -> (T, V)>,
}

impl<T, V> Column<T, V> {
    /// Constructs a column handle with `name`.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            _marker: PhantomData,
        }
    }
}

impl<T, V> Clone for Column<T, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for Column<T, V> {}

impl<T, V> Debug for Column<T, V> {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        to.debug_struct("Column").field("name", &self.name).finish()
    }
}

/// Protection flags separating `#[sealed]`, `#[personal]`, and `#[can_hide]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnProtection {
    /// Encrypted under the tenant key.
    pub sealed: bool,
    /// Encrypted under the person key.
    pub personal: bool,
    /// Owner link column name for `#[personal(by = owner)]`.
    pub personal_by: Option<String>,
    /// May be hidden by access rules.
    pub can_hide: bool,
}

impl ColumnProtection {
    /// Returns `true` when the Rust field must be wrapped in `Guarded<...>`.
    #[must_use]
    pub const fn requires_guarded(&self) -> bool {
        self.personal || self.can_hide
    }
}

/// Merge strategy for `#[merge]` columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeMode {
    /// Merge by value.
    Value,
    /// Merge by delta count.
    Count,
}

/// Schema column type excluding `Vec<Link<T>>` and `Vec<Option<Link<T>>>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppColumnType {
    /// Core `lotaki-core` column type.
    Core(ColumnType),
    /// Choice enum referenced by schema name.
    Choice(String),
    /// Typed row identifier for the named table.
    Id(String),
    /// Typed foreign-key link targeting the named table.
    Link(String),
}

/// Column metadata inside an `AppTable`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "matches brief 2.3 AppColumn schema metadata fields"
)]
pub struct AppColumn {
    /// Column name.
    pub name: String,
    /// Column type.
    pub ty: AppColumnType,
    /// Whether the column is optional.
    pub optional: bool,
    /// Whether the column is part of the table primary key.
    pub is_key: bool,
    /// Whether the column carries a single-column unique constraint.
    pub unique: bool,
    /// Protection flags for this column.
    pub protection: ColumnProtection,
    /// Optional merge mode.
    pub merge_mode: Option<MergeMode>,
    /// Whether the column is excluded from logs.
    pub never_log: bool,
}

/// Secondary or unique index metadata inside an `AppTable`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIndex {
    /// Index name.
    pub name: String,
    /// Whether the index enforces uniqueness.
    pub unique: bool,
    /// Indexed column names in declared order.
    pub columns: Vec<String>,
}

/// Foreign-key link metadata inside an `AppTable`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppLink {
    /// Link name.
    pub name: String,
    /// Target table name.
    pub target_table: String,
    /// Source column names in declared order.
    pub source_columns: Vec<String>,
    /// Whether deleting the target cascades to this table.
    pub delete_with: bool,
}

/// Choice enum metadata inside an `AppSchema`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceDef {
    /// Choice schema name.
    pub name: String,
    /// Variant names in `snake_case`.
    pub variants: Vec<String>,
}

/// Named column list metadata (for example `search`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedSpec {
    /// Optional spec name.
    pub name: Option<String>,
    /// Referenced column names.
    pub columns: Vec<String>,
}

/// Embedding spec metadata (`meaning`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeaningSpec {
    /// Optional spec name.
    pub name: Option<String>,
    /// Source column names.
    pub from: Vec<String>,
    /// Vector dimension size.
    pub size: u32,
}

/// Table metadata inside an `AppSchema`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppTable {
    /// Table name in `snake_case`.
    pub name: String,
    /// Always `false` until `#[table(shared)]` lands.
    pub shared: bool,
    /// Whether this table is marked `#[table(people)]`.
    pub is_people: bool,
    /// Optional history retention setting.
    pub history: Option<String>,
    /// Optional TTL setting.
    pub ttl: Option<String>,
    /// Whether merge mode is enabled.
    pub merge: bool,
    /// Table columns in declared order.
    pub columns: Vec<AppColumn>,
    /// Multi-column unique constraint groups.
    pub unique_groups: Vec<Vec<String>>,
    /// Explicit indexes.
    pub indexes: Vec<AppIndex>,
    /// Foreign-key links.
    pub links: Vec<AppLink>,
    /// Search specs.
    pub search: Vec<NamedSpec>,
    /// Meaning specs.
    pub meaning: Vec<MeaningSpec>,
}

/// Complete application schema metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSchema {
    /// Schema format version.
    pub schema_version: u32,
    /// Choice definitions.
    pub choices: Vec<ChoiceDef>,
    /// Table definitions.
    pub tables: Vec<AppTable>,
    /// Optional relative path to `access.lotaki`.
    pub access_file: Option<String>,
}

/// Deterministic ID allocator for projecting `AppSchema` into `lotaki_core::home::Schema`.
pub trait IdAssigner {
    /// Assigns a numeric ID for `table`.
    fn table_id(&mut self, table: &str) -> Result<u32, SchemaError>;
    /// Assigns a numeric ID for `column` inside `table`.
    fn column_id(&mut self, table: &str, column: &str) -> Result<u16, SchemaError>;
    /// Assigns a numeric ID for `index` inside `table`.
    fn index_id(&mut self, table: &str, index: &str) -> Result<u32, SchemaError>;
    /// Assigns a numeric ID for `link` inside `table`.
    fn link_id(&mut self, table: &str, link: &str) -> Result<u32, SchemaError>;
}

/// Source file input used for direct schema extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Relative source file path.
    pub path: String,
    /// UTF-8 Rust source text.
    pub contents: String,
}
