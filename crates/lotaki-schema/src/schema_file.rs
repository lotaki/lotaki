//! Deterministic canonical schema-file codec for `AppSchema`.

use crate::error::SchemaError;
use crate::schema::{invalid_schema, sort_unique_groups};
use crate::traits::{
    AppColumn, AppColumnType, AppIndex, AppLink, AppSchema, AppTable, ChoiceDef, ColumnProtection,
    MeaningSpec, MergeMode, NamedSpec,
};
use lotaki_core::row::{ColumnType, JsonValue, ScalarType, decode_json, parse_and_encode_json};

fn push_hex_escape(code: u32, out: &mut String) {
    let hex = b"0123456789abcdef";
    out.push_str("\\u00");
    let hi = usize::try_from((code >> 4) & 0xF).unwrap_or(0);
    let lo = usize::try_from(code & 0xF).unwrap_or(0);
    out.push(char::from(hex.get(hi).copied().unwrap_or(b'0')));
    out.push(char::from(hex.get(lo).copied().unwrap_or(b'0')));
}

fn write_json_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => push_hex_escape(c as u32, out),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_opt_str(value: Option<&str>, out: &mut String) {
    match value {
        None => out.push_str("null"),
        Some(s) => write_json_str(s, out),
    }
}

fn write_bool(value: bool, out: &mut String) {
    out.push_str(if value { "true" } else { "false" });
}

fn write_array<T>(items: &[T], out: &mut String, mut write_item: impl FnMut(&T, &mut String)) {
    out.push('[');
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        write_item(item, out);
    }
    out.push(']');
}

fn write_str_array(items: &[String], out: &mut String) {
    write_array(items, out, |s, buf| write_json_str(s, buf));
}

fn scalar_name(scalar: ScalarType) -> &'static str {
    match scalar {
        ScalarType::Bool => "bool",
        ScalarType::Int => "int",
        ScalarType::Date => "date",
        ScalarType::Time => "time",
        ScalarType::Float => "float",
        ScalarType::Text => "text",
        ScalarType::Bytes => "bytes",
        ScalarType::Uuid => "uuid",
        ScalarType::Decimal { .. } => "decimal",
    }
}

fn write_scalar(scalar: ScalarType, out: &mut String) {
    out.push('{');
    if let ScalarType::Decimal { scale } = scalar {
        out.push_str("\"scale\":");
        out.push_str(&scale.to_string());
        out.push(',');
    }
    out.push_str("\"type\":\"");
    out.push_str(scalar_name(scalar));
    out.push_str("\"}");
}

fn write_col_type(ty: &AppColumnType, out: &mut String) {
    match ty {
        AppColumnType::Core(ColumnType::Scalar(s)) => {
            out.push_str("{\"kind\":\"scalar\",\"scalar\":");
            write_scalar(*s, out);
            out.push('}');
        }
        AppColumnType::Core(ColumnType::Array(s)) => {
            out.push_str("{\"kind\":\"array\",\"scalar\":");
            write_scalar(*s, out);
            out.push('}');
        }
        AppColumnType::Core(ColumnType::Json) => out.push_str("{\"kind\":\"json\"}"),
        AppColumnType::Choice(name) => {
            out.push_str("{\"kind\":\"choice\",\"name\":");
            write_json_str(name, out);
            out.push('}');
        }
        AppColumnType::Id(name) => {
            out.push_str("{\"kind\":\"id\",\"name\":");
            write_json_str(name, out);
            out.push('}');
        }
        AppColumnType::Link(name) => {
            out.push_str("{\"kind\":\"link\",\"name\":");
            write_json_str(name, out);
            out.push('}');
        }
    }
}

fn write_column(col: &AppColumn, out: &mut String) {
    out.push_str("{\"is_key\":");
    write_bool(col.is_key, out);
    out.push_str(",\"merge_mode\":");
    match col.merge_mode {
        None => out.push_str("null"),
        Some(MergeMode::Value) => out.push_str("\"value\""),
        Some(MergeMode::Count) => out.push_str("\"count\""),
    }
    out.push_str(",\"name\":");
    write_json_str(&col.name, out);
    out.push_str(",\"never_log\":");
    write_bool(col.never_log, out);
    out.push_str(",\"optional\":");
    write_bool(col.optional, out);
    out.push_str(",\"protection\":{\"can_hide\":");
    write_bool(col.protection.can_hide, out);
    out.push_str(",\"personal\":");
    write_bool(col.protection.personal, out);
    out.push_str(",\"personal_by\":");
    write_opt_str(col.protection.personal_by.as_deref(), out);
    out.push_str(",\"sealed\":");
    write_bool(col.protection.sealed, out);
    out.push_str("},\"ty\":");
    write_col_type(&col.ty, out);
    out.push_str(",\"unique\":");
    write_bool(col.unique, out);
    out.push('}');
}

fn write_table(table: &AppTable, out: &mut String) {
    let mut indexes: Vec<&AppIndex> = table.indexes.iter().collect();
    indexes.sort_by(|a, b| a.name.cmp(&b.name));
    let mut links: Vec<&AppLink> = table.links.iter().collect();
    links.sort_by(|a, b| a.name.cmp(&b.name));
    let mut groups = table.unique_groups.clone();
    sort_unique_groups(&mut groups);

    out.push_str("{\"columns\":");
    write_array(&table.columns, out, write_column);
    out.push_str(",\"history\":");
    write_opt_str(table.history.as_deref(), out);
    out.push_str(",\"indexes\":");
    write_array(&indexes, out, |ix, b| {
        b.push_str("{\"columns\":");
        write_str_array(&ix.columns, b);
        b.push_str(",\"name\":");
        write_json_str(&ix.name, b);
        b.push_str(",\"unique\":");
        write_bool(ix.unique, b);
        b.push('}');
    });
    out.push_str(",\"is_people\":");
    write_bool(table.is_people, out);
    out.push_str(",\"links\":");
    write_array(&links, out, |l, b| {
        b.push_str("{\"delete_with\":");
        write_bool(l.delete_with, b);
        b.push_str(",\"name\":");
        write_json_str(&l.name, b);
        b.push_str(",\"source_columns\":");
        write_str_array(&l.source_columns, b);
        b.push_str(",\"target_table\":");
        write_json_str(&l.target_table, b);
        b.push('}');
    });
    out.push_str(",\"meaning\":");
    write_array(&table.meaning, out, |m, b| {
        b.push_str("{\"from\":");
        write_str_array(&m.from, b);
        b.push_str(",\"name\":");
        write_opt_str(m.name.as_deref(), b);
        b.push_str(",\"size\":");
        b.push_str(&m.size.to_string());
        b.push('}');
    });
    out.push_str(",\"merge\":");
    write_bool(table.merge, out);
    out.push_str(",\"name\":");
    write_json_str(&table.name, out);
    out.push_str(",\"search\":");
    write_array(&table.search, out, |s, b| {
        b.push_str("{\"columns\":");
        write_str_array(&s.columns, b);
        b.push_str(",\"name\":");
        write_opt_str(s.name.as_deref(), b);
        b.push('}');
    });
    out.push_str(",\"shared\":");
    write_bool(table.shared, out);
    out.push_str(",\"ttl\":");
    write_opt_str(table.ttl.as_deref(), out);
    out.push_str(",\"unique_groups\":");
    write_array(&groups, out, |g, b| write_str_array(g, b));
    out.push('}');
}

pub(crate) fn encode_schema_file_unchecked(schema: &AppSchema) -> Vec<u8> {
    let mut choices: Vec<&ChoiceDef> = schema.choices.iter().collect();
    choices.sort_by(|a, b| a.name.cmp(&b.name));
    let mut tables: Vec<&AppTable> = schema.tables.iter().collect();
    tables.sort_by(|a, b| a.name.cmp(&b.name));

    let mut out = String::new();
    out.push_str("{\"access_file\":");
    write_opt_str(schema.access_file.as_deref(), &mut out);
    out.push_str(",\"choices\":");
    write_array(&choices, &mut out, |ch, b| {
        b.push_str("{\"name\":");
        write_json_str(&ch.name, b);
        b.push_str(",\"variants\":");
        write_str_array(&ch.variants, b);
        b.push('}');
    });
    out.push_str(",\"schema_version\":");
    out.push_str(&schema.schema_version.to_string());
    out.push_str(",\"tables\":");
    write_array(&tables, &mut out, |t, b| write_table(t, b));
    out.push('}');
    out.into_bytes()
}

/// Encodes `schema` into canonical `schema_version: 1` JSON bytes.
pub fn encode_schema_file(schema: &AppSchema) -> Result<Vec<u8>, SchemaError> {
    schema.validate()?;
    Ok(encode_schema_file_unchecked(schema))
}

fn expect_obj<'a, const N: usize>(
    value: &'a JsonValue,
    keys: [&str; N],
) -> Result<[&'a JsonValue; N], SchemaError> {
    let JsonValue::Object(entries) = value else {
        return Err(invalid_schema("expected JSON object"));
    };
    if entries.len() != N
        || !entries
            .iter()
            .zip(keys.iter())
            .all(|((k, _), want)| k.as_str() == *want)
    {
        return Err(invalid_schema("unexpected or missing object keys"));
    }
    let mut out = [value; N];
    for (slot, (_, v)) in out.iter_mut().zip(entries.iter()) {
        *slot = v;
    }
    Ok(out)
}

fn expect_str(value: &JsonValue) -> Result<String, SchemaError> {
    match value {
        JsonValue::Text(s) => Ok(s.clone()),
        _ => Err(invalid_schema("expected JSON string")),
    }
}

fn expect_opt_str(value: &JsonValue) -> Result<Option<String>, SchemaError> {
    match value {
        JsonValue::Null => Ok(None),
        JsonValue::Text(s) => Ok(Some(s.clone())),
        _ => Err(invalid_schema("expected JSON string or null")),
    }
}

fn expect_bool(value: &JsonValue) -> Result<bool, SchemaError> {
    match value {
        JsonValue::Bool(b) => Ok(*b),
        _ => Err(invalid_schema("expected JSON boolean")),
    }
}

fn expect_u32(value: &JsonValue) -> Result<u32, SchemaError> {
    match value {
        JsonValue::Int(n) => u32::try_from(*n).map_err(|_| invalid_schema("integer out of range")),
        _ => Err(invalid_schema("expected JSON integer")),
    }
}

fn expect_array(value: &JsonValue) -> Result<&[JsonValue], SchemaError> {
    match value {
        JsonValue::List(items) => Ok(items),
        _ => Err(invalid_schema("expected JSON array")),
    }
}

fn decode_str_array(value: &JsonValue) -> Result<Vec<String>, SchemaError> {
    expect_array(value)?.iter().map(expect_str).collect()
}

fn decode_scalar(value: &JsonValue) -> Result<ScalarType, SchemaError> {
    let JsonValue::Object(entries) = value else {
        return Err(invalid_schema("expected scalar object"));
    };
    match entries.as_slice() {
        [(k1, scale_v), (k2, type_v)] if k1 == "scale" && k2 == "type" => {
            if expect_str(type_v)? != "decimal" {
                return Err(invalid_schema("unexpected scalar type with scale"));
            }
            let scale = u8::try_from(expect_u32(scale_v)?)
                .map_err(|_| invalid_schema("decimal scale out of range"))?;
            Ok(ScalarType::Decimal { scale })
        }
        [(k, type_v)] if k == "type" => match expect_str(type_v)?.as_str() {
            "bool" => Ok(ScalarType::Bool),
            "int" => Ok(ScalarType::Int),
            "date" => Ok(ScalarType::Date),
            "time" => Ok(ScalarType::Time),
            "float" => Ok(ScalarType::Float),
            "text" => Ok(ScalarType::Text),
            "bytes" => Ok(ScalarType::Bytes),
            "uuid" => Ok(ScalarType::Uuid),
            _ => Err(invalid_schema("invalid scalar type")),
        },
        _ => Err(invalid_schema("invalid scalar object keys")),
    }
}

fn decode_col_type(value: &JsonValue) -> Result<AppColumnType, SchemaError> {
    let JsonValue::Object(entries) = value else {
        return Err(invalid_schema("expected column type object"));
    };
    match entries.as_slice() {
        [(k1, kind_v)] if k1 == "kind" => {
            if expect_str(kind_v)? == "json" {
                Ok(AppColumnType::Core(ColumnType::Json))
            } else {
                Err(invalid_schema("invalid column type kind"))
            }
        }
        [(k1, kind_v), (k2, scalar_v)] if k1 == "kind" && k2 == "scalar" => {
            match expect_str(kind_v)?.as_str() {
                "scalar" => Ok(AppColumnType::Core(ColumnType::Scalar(decode_scalar(
                    scalar_v,
                )?))),
                "array" => Ok(AppColumnType::Core(ColumnType::Array(decode_scalar(
                    scalar_v,
                )?))),
                _ => Err(invalid_schema("invalid column type kind")),
            }
        }
        [(k1, kind_v), (k2, name_v)] if k1 == "kind" && k2 == "name" => {
            let name = expect_str(name_v)?;
            match expect_str(kind_v)?.as_str() {
                "choice" => Ok(AppColumnType::Choice(name)),
                "id" => Ok(AppColumnType::Id(name)),
                "link" => Ok(AppColumnType::Link(name)),
                _ => Err(invalid_schema("invalid column type kind")),
            }
        }
        _ => Err(invalid_schema("invalid column type object")),
    }
}

fn decode_column(value: &JsonValue) -> Result<AppColumn, SchemaError> {
    let [
        is_key_v,
        merge_v,
        name_v,
        never_log_v,
        opt_v,
        prot_v,
        ty_v,
        unique_v,
    ] = expect_obj(
        value,
        [
            "is_key",
            "merge_mode",
            "name",
            "never_log",
            "optional",
            "protection",
            "ty",
            "unique",
        ],
    )?;
    let merge_mode = match merge_v {
        JsonValue::Null => None,
        JsonValue::Text(s) if s == "value" => Some(MergeMode::Value),
        JsonValue::Text(s) if s == "count" => Some(MergeMode::Count),
        _ => return Err(invalid_schema("invalid merge_mode")),
    };
    let [can_hide_v, personal_v, personal_by_v, sealed_v] =
        expect_obj(prot_v, ["can_hide", "personal", "personal_by", "sealed"])?;
    Ok(AppColumn {
        is_key: expect_bool(is_key_v)?,
        merge_mode,
        name: expect_str(name_v)?,
        never_log: expect_bool(never_log_v)?,
        optional: expect_bool(opt_v)?,
        protection: ColumnProtection {
            can_hide: expect_bool(can_hide_v)?,
            personal: expect_bool(personal_v)?,
            personal_by: expect_opt_str(personal_by_v)?,
            sealed: expect_bool(sealed_v)?,
        },
        ty: decode_col_type(ty_v)?,
        unique: expect_bool(unique_v)?,
    })
}

fn decode_table(value: &JsonValue) -> Result<AppTable, SchemaError> {
    let [
        cols_v,
        history_v,
        indexes_v,
        is_people_v,
        links_v,
        meaning_v,
        merge_v,
        name_v,
        search_v,
        shared_v,
        ttl_v,
        groups_v,
    ] = expect_obj(
        value,
        [
            "columns",
            "history",
            "indexes",
            "is_people",
            "links",
            "meaning",
            "merge",
            "name",
            "search",
            "shared",
            "ttl",
            "unique_groups",
        ],
    )?;
    let columns = expect_array(cols_v)?
        .iter()
        .map(decode_column)
        .collect::<Result<_, _>>()?;
    let indexes = expect_array(indexes_v)?
        .iter()
        .map(|ix| {
            let [c_v, n_v, u_v] = expect_obj(ix, ["columns", "name", "unique"])?;
            Ok(AppIndex {
                columns: decode_str_array(c_v)?,
                name: expect_str(n_v)?,
                unique: expect_bool(u_v)?,
            })
        })
        .collect::<Result<_, SchemaError>>()?;
    let links = expect_array(links_v)?
        .iter()
        .map(|l| {
            let [dw_v, n_v, sc_v, tt_v] =
                expect_obj(l, ["delete_with", "name", "source_columns", "target_table"])?;
            Ok(AppLink {
                delete_with: expect_bool(dw_v)?,
                name: expect_str(n_v)?,
                source_columns: decode_str_array(sc_v)?,
                target_table: expect_str(tt_v)?,
            })
        })
        .collect::<Result<_, SchemaError>>()?;
    let meaning = expect_array(meaning_v)?
        .iter()
        .map(|m| {
            let [from_v, n_v, size_v] = expect_obj(m, ["from", "name", "size"])?;
            Ok(MeaningSpec {
                from: decode_str_array(from_v)?,
                name: expect_opt_str(n_v)?,
                size: expect_u32(size_v)?,
            })
        })
        .collect::<Result<_, SchemaError>>()?;
    let search = expect_array(search_v)?
        .iter()
        .map(|s| {
            let [c_v, n_v] = expect_obj(s, ["columns", "name"])?;
            Ok(NamedSpec {
                columns: decode_str_array(c_v)?,
                name: expect_opt_str(n_v)?,
            })
        })
        .collect::<Result<_, SchemaError>>()?;
    let unique_groups = expect_array(groups_v)?
        .iter()
        .map(decode_str_array)
        .collect::<Result<_, _>>()?;
    Ok(AppTable {
        columns,
        history: expect_opt_str(history_v)?,
        indexes,
        is_people: expect_bool(is_people_v)?,
        links,
        meaning,
        merge: expect_bool(merge_v)?,
        name: expect_str(name_v)?,
        search,
        shared: expect_bool(shared_v)?,
        ttl: expect_opt_str(ttl_v)?,
        unique_groups,
    })
}

/// Decodes and validates canonical `schema_version: 1` JSON bytes into an `AppSchema`.
pub fn decode_schema_file(bytes: &[u8]) -> Result<AppSchema, SchemaError> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| invalid_schema("schema file is not UTF-8"))?;
    let encoded = parse_and_encode_json(text)?;
    let root = decode_json(&encoded).unwrap_or(JsonValue::Null);
    let [access_v, choices_v, ver_v, tables_v] = expect_obj(
        &root,
        ["access_file", "choices", "schema_version", "tables"],
    )?;
    let schema_version = expect_u32(ver_v)?;
    if schema_version != 1 {
        return Err(invalid_schema("unsupported schema_version"));
    }
    let choices = expect_array(choices_v)?
        .iter()
        .map(|ch| {
            let [n_v, var_v] = expect_obj(ch, ["name", "variants"])?;
            Ok(ChoiceDef {
                name: expect_str(n_v)?,
                variants: decode_str_array(var_v)?,
            })
        })
        .collect::<Result<_, SchemaError>>()?;
    let tables = expect_array(tables_v)?
        .iter()
        .map(decode_table)
        .collect::<Result<_, _>>()?;
    let schema = AppSchema {
        access_file: expect_opt_str(access_v)?,
        choices,
        schema_version,
        tables,
    };
    schema.validate()?;
    Ok(schema)
}
