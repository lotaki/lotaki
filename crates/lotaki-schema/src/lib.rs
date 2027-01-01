//! Typed schema wrappers, fixed-scale decimals, calendar dates, timestamps, zones, and table traits.

mod decimal;
mod error;
mod time;
mod traits;
mod values;
mod zone;

pub use decimal::{Decimal, Scale, UnroundedDecimal, ValidScale};
pub use error::{DateRangeError, DurationRangeError, SchemaError};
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
