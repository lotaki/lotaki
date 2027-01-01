//! Typed schema wrappers, fixed-scale decimals, calendar dates, timestamps, zones, and table traits.

mod access;
mod decimal;
mod error;
mod extract;
mod schema;
mod schema_file;
mod time;
mod traits;
mod values;
mod zone;

pub use access::check_rust_access_lotaki;
pub use decimal::{Decimal, Scale, UnroundedDecimal, ValidScale};
pub use error::{DateRangeError, DurationRangeError, SchemaError};
pub use extract::{extract_schema_from_sources, write_schema_file};
pub use schema_file::{decode_schema_file, encode_schema_file};
pub use time::{
    Date, DurationSpan, Time, days, hours, minutes, seconds, try_days, try_hours, try_minutes,
    try_seconds,
};
pub use traits::{
    AddPeopleFlag, AppColumn, AppColumnType, AppIndex, AppLink, AppSchema, AppTable, Choice,
    ChoiceDef, Column, ColumnProtection, False, IdAssigner, InApp, LinksInApp, MeaningSpec,
    MergeMode, NamedSpec, NoPeople, OnePeople, PersonTable, SourceFile, Table, True,
    check_person_table, people_ok,
};
pub use values::{Guarded, Id, Link};
pub use zone::Zone;
