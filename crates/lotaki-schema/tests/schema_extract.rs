//! Integration tests for `AppSchema::validate`, `to_core_schema`, schema-file codec, and extraction.

use lotaki_core::home::{CUSTOMER_NUMBER_START, Schema, USER_TABLE_START, validate_schema};
use lotaki_core::row::{ColumnType, ScalarType};
use lotaki_schema::{
    AppColumn, AppColumnType, AppIndex, AppLink, AppSchema, AppTable, ChoiceDef, ColumnProtection,
    IdAssigner, MeaningSpec, MergeMode, NamedSpec, SchemaError, SourceFile, decode_schema_file,
    encode_schema_file, extract_schema_from_sources, write_schema_file,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
static CWD_LOCK: Mutex<()> = Mutex::new(());

fn no_prot() -> ColumnProtection {
    ColumnProtection {
        sealed: false,
        personal: false,
        personal_by: None,
        can_hide: false,
    }
}

fn scalar(s: ScalarType) -> AppColumnType {
    AppColumnType::Core(ColumnType::Scalar(s))
}

fn array(s: ScalarType) -> AppColumnType {
    AppColumnType::Core(ColumnType::Array(s))
}

fn col(name: &str, ty: AppColumnType) -> AppColumn {
    AppColumn {
        name: name.to_owned(),
        ty,
        optional: false,
        is_key: false,
        unique: false,
        protection: no_prot(),
        merge_mode: None,
        never_log: false,
    }
}

fn key_col(name: &str, ty: AppColumnType) -> AppColumn {
    let mut c = col(name, ty);
    c.is_key = true;
    c
}

fn id_key(table_name: &str) -> AppColumn {
    key_col("id", AppColumnType::Id(table_name.to_owned()))
}

fn text_col(name: &str) -> AppColumn {
    col(name, scalar(ScalarType::Text))
}

fn int_col(name: &str) -> AppColumn {
    col(name, scalar(ScalarType::Int))
}

fn link_def(name: &str, target: &str, sources: &[&str], delete_with: bool) -> AppLink {
    AppLink {
        name: name.to_owned(),
        target_table: target.to_owned(),
        source_columns: sources.iter().map(|s| (*s).to_owned()).collect(),
        delete_with,
    }
}

fn table(name: &str, columns: Vec<AppColumn>) -> AppTable {
    AppTable {
        name: name.to_owned(),
        shared: false,
        is_people: false,
        history: None,
        ttl: None,
        merge: false,
        columns,
        unique_groups: Vec::new(),
        indexes: Vec::new(),
        links: Vec::new(),
        search: Vec::new(),
        meaning: Vec::new(),
    }
}

fn people_table(name: &str, extra: Vec<AppColumn>) -> AppTable {
    let mut cols = vec![id_key(name)];
    cols.extend(extra);
    let mut t = table(name, cols);
    t.is_people = true;
    t
}

fn schema(tables: Vec<AppTable>) -> AppSchema {
    AppSchema {
        schema_version: 1,
        choices: Vec::new(),
        tables,
        access_file: None,
    }
}

fn simple_schema() -> AppSchema {
    schema(vec![table(
        "asset",
        vec![id_key("asset"), text_col("title")],
    )])
}

#[track_caller]
fn assert_invalid(s: &AppSchema, label: &str) {
    let res = s.validate();
    assert!(
        matches!(res, Err(SchemaError::InvalidSchema { .. })),
        "{label}: expected InvalidSchema, got {res:?}"
    );
}

#[track_caller]
fn assert_valid(s: &AppSchema, label: &str) {
    let res = s.validate();
    assert!(res.is_ok(), "{label}: expected Ok, got {res:?}");
}

struct SeqAssigner {
    next_table: u32,
    next_col: BTreeMap<String, u16>,
    next_index: u32,
    next_link: u32,
    index_id_calls: usize,
}

impl SeqAssigner {
    fn new() -> Self {
        Self {
            next_table: USER_TABLE_START,
            next_col: BTreeMap::new(),
            next_index: 1,
            next_link: 1,
            index_id_calls: 0,
        }
    }
}

impl IdAssigner for SeqAssigner {
    fn table_id(&mut self, _table: &str) -> Result<u32, SchemaError> {
        let id = self.next_table;
        self.next_table += 1;
        Ok(id)
    }

    fn column_id(&mut self, table: &str, _column: &str) -> Result<u16, SchemaError> {
        let entry = self.next_col.entry(table.to_owned()).or_insert(1);
        let id = *entry;
        *entry += 1;
        Ok(id)
    }

    fn index_id(&mut self, _table: &str, _index: &str) -> Result<u32, SchemaError> {
        self.index_id_calls += 1;
        let id = self.next_index;
        self.next_index += 1;
        Ok(id)
    }

    fn link_id(&mut self, _table: &str, _link: &str) -> Result<u32, SchemaError> {
        let id = self.next_link;
        self.next_link += 1;
        Ok(id)
    }
}

struct DescAssigner {
    next_table: u32,
    next_col: BTreeMap<String, u16>,
    next_index: u32,
    next_link: u32,
    col_ids: BTreeMap<(String, String), u16>,
}

impl DescAssigner {
    fn new() -> Self {
        Self {
            next_table: 5000,
            next_col: BTreeMap::new(),
            next_index: 9000,
            next_link: 8000,
            col_ids: BTreeMap::new(),
        }
    }
}

impl IdAssigner for DescAssigner {
    fn table_id(&mut self, _table: &str) -> Result<u32, SchemaError> {
        let id = self.next_table;
        self.next_table -= 17;
        Ok(id)
    }

    fn column_id(&mut self, table: &str, column: &str) -> Result<u16, SchemaError> {
        let entry = self.next_col.entry(table.to_owned()).or_insert(200);
        let id = *entry;
        *entry -= 3;
        self.col_ids
            .insert((table.to_owned(), column.to_owned()), id);
        Ok(id)
    }

    fn index_id(&mut self, _table: &str, _index: &str) -> Result<u32, SchemaError> {
        let id = self.next_index;
        self.next_index -= 11;
        Ok(id)
    }

    fn link_id(&mut self, _table: &str, _link: &str) -> Result<u32, SchemaError> {
        let id = self.next_link;
        self.next_link -= 13;
        Ok(id)
    }
}

struct FailingAssigner {
    fail_on: &'static str,
    next_t: u32,
    next_c: BTreeMap<String, u16>,
    next_i: u32,
    next_l: u32,
}

impl FailingAssigner {
    fn new(fail_on: &'static str) -> Self {
        Self {
            fail_on,
            next_t: USER_TABLE_START,
            next_c: BTreeMap::new(),
            next_i: 1,
            next_l: 1,
        }
    }
}

impl IdAssigner for FailingAssigner {
    fn table_id(&mut self, _table: &str) -> Result<u32, SchemaError> {
        if self.fail_on == "dup_table" {
            return Ok(USER_TABLE_START);
        }
        if self.fail_on == "err_table" {
            return Err(SchemaError::Overflow);
        }
        let id = self.next_t.min(CUSTOMER_NUMBER_START - 1);
        self.next_t += 1;
        Ok(id)
    }

    fn column_id(&mut self, table: &str, _column: &str) -> Result<u16, SchemaError> {
        if self.fail_on == "dup_col" {
            return Ok(1);
        }
        if self.fail_on == "err_col" {
            return Err(SchemaError::Overflow);
        }
        let entry = self.next_c.entry(table.to_owned()).or_insert(1);
        let id = *entry;
        *entry += 1;
        Ok(id)
    }

    fn index_id(&mut self, _table: &str, _index: &str) -> Result<u32, SchemaError> {
        if self.fail_on == "dup_idx" {
            return Ok(7);
        }
        if self.fail_on == "err_idx" {
            return Err(SchemaError::Overflow);
        }
        let id = self.next_i;
        self.next_i += 1;
        Ok(id)
    }

    fn link_id(&mut self, _table: &str, _link: &str) -> Result<u32, SchemaError> {
        if self.fail_on == "dup_link" {
            return Ok(9);
        }
        if self.fail_on == "err_link" {
            return Err(SchemaError::Overflow);
        }
        let id = self.next_l;
        self.next_l += 1;
        Ok(id)
    }
}

fn link_table(name: &str, target: &str, optional: bool) -> AppTable {
    let mut lnk = col("next", AppColumnType::Link(target.to_owned()));
    lnk.optional = optional;
    let mut t = table(name, vec![id_key(name), lnk]);
    t.links.push(link_def("next", target, &["next"], false));
    t
}

fn fifty_table_cyclic_schema() -> AppSchema {
    let mut tables = Vec::with_capacity(50);
    for i in 0..50_usize {
        let name = format!("node_{i:02}");
        let next = format!("node_{:02}", (i + 1) % 50);
        let mut cols = vec![
            id_key(&name),
            col("next", AppColumnType::Link(next.clone())),
        ];
        for c in 0..10_usize {
            let ty = match c % 4 {
                0 => scalar(ScalarType::Text),
                1 => scalar(ScalarType::Int),
                2 => scalar(ScalarType::Decimal { scale: 2 }),
                _ => scalar(ScalarType::Bool),
            };
            cols.push(col(&format!("c_{c}"), ty));
        }
        let mut t = table(&name, cols);
        t.links.push(link_def("next", &next, &["next"], false));
        tables.push(t);
    }
    schema(tables)
}

#[test]
fn validate_accepts_minimal_cyclic_and_people_schemas() {
    assert_valid(&simple_schema(), "minimal schema");
    let mut email = text_col("email");
    email.protection.personal = true;
    let all = vec![
        link_table("node_a", "node_b", false),
        link_table("node_b", "node_a", false),
        link_table("folder", "folder", true),
        link_table("ca", "cb", false),
        link_table("cb", "cc", false),
        link_table("cc", "ca", false),
        people_table("person", vec![email]),
    ];
    assert_valid(&schema(all), "cyclic + self-link + 1 people table");
    assert_valid(&fifty_table_cyclic_schema(), "50-table cyclic schema");
}

#[test]
fn validate_rejects_version_emptiness_and_table_or_column_collisions() {
    let mut bad_ver = simple_schema();
    bad_ver.schema_version = 0;
    assert_invalid(&bad_ver, "schema_version == 0");
    assert_invalid(&schema(Vec::new()), "empty tables");
    assert_invalid(&schema(vec![table("empty", Vec::new())]), "empty columns");
    assert_invalid(&schema(vec![table("nk", vec![int_col("x")])]), "no key");

    let dup_t = table("asset", vec![id_key("asset")]);
    assert_invalid(&schema(vec![dup_t.clone(), dup_t]), "dup table");
    let camel = table("WorkOrder", vec![id_key("WorkOrder")]);
    let snake = table("work_order", vec![id_key("work_order")]);
    assert_invalid(&schema(vec![camel, snake]), "snake_case table collision");
    assert_invalid(
        &schema(vec![table(
            "",
            vec![key_col("id", scalar(ScalarType::Int))],
        )]),
        "empty table name",
    );
    assert_invalid(
        &schema(vec![table(
            "a",
            vec![id_key("a"), int_col("x"), int_col("x")],
        )]),
        "dup column name",
    );
    assert_invalid(
        &schema(vec![table(
            "a",
            vec![id_key("a"), int_col("WorkOrder"), int_col("work_order")],
        )]),
        "snake_case column collision",
    );
    assert_invalid(
        &schema(vec![table("a", vec![id_key("a"), int_col("")])]),
        "empty column name",
    );
    assert_invalid(
        &schema(vec![people_table("p1", vec![]), people_table("p2", vec![])]),
        "two people tables",
    );
}

#[test]
fn validate_rejects_choice_reference_and_decimal_scale_errors() {
    let bad_choices = [
        (
            "dup choice",
            vec![
                ChoiceDef {
                    name: "st".to_owned(),
                    variants: vec!["open".to_owned()],
                },
                ChoiceDef {
                    name: "st".to_owned(),
                    variants: vec!["done".to_owned()],
                },
            ],
        ),
        (
            "empty choice name",
            vec![ChoiceDef {
                name: String::new(),
                variants: vec!["open".to_owned()],
            }],
        ),
        (
            "empty variants",
            vec![ChoiceDef {
                name: "st".to_owned(),
                variants: Vec::new(),
            }],
        ),
        (
            "empty variant",
            vec![ChoiceDef {
                name: "st".to_owned(),
                variants: vec![String::new()],
            }],
        ),
        (
            "dup variant",
            vec![ChoiceDef {
                name: "st".to_owned(),
                variants: vec!["a".to_owned(), "a".to_owned()],
            }],
        ),
        (
            "snake_case variant collision",
            vec![ChoiceDef {
                name: "st".to_owned(),
                variants: vec!["FooBar".to_owned(), "foo_bar".to_owned()],
            }],
        ),
    ];
    for (label, choices) in bad_choices {
        let mut s = simple_schema();
        s.choices = choices;
        assert_invalid(&s, label);
    }
}

#[test]
fn validate_rejects_bad_references_and_decimal_scale_39() {
    assert_invalid(
        &schema(vec![table(
            "a",
            vec![
                id_key("a"),
                col("st", AppColumnType::Choice("no".to_owned())),
            ],
        )]),
        "unknown choice ref",
    );
    assert_invalid(
        &schema(vec![table(
            "a",
            vec![id_key("a"), col("o", AppColumnType::Id("no".to_owned()))],
        )]),
        "unknown Id ref",
    );
    assert_invalid(
        &schema(vec![
            table("a", vec![key_col("id", AppColumnType::Id("b".to_owned()))]),
            table("b", vec![id_key("b")]),
        ]),
        "Id(other) as key",
    );
    assert_invalid(
        &schema(vec![table(
            "a",
            vec![id_key("a"), col("l", AppColumnType::Link("no".to_owned()))],
        )]),
        "unknown Link ref",
    );
    assert_invalid(
        &schema(vec![table(
            "a",
            vec![
                id_key("a"),
                col("d", scalar(ScalarType::Decimal { scale: 39 })),
            ],
        )]),
        "scalar scale 39",
    );
    assert_invalid(
        &schema(vec![table(
            "a",
            vec![
                id_key("a"),
                col("d", array(ScalarType::Decimal { scale: 39 })),
            ],
        )]),
        "array scale 39",
    );
    assert_valid(
        &schema(vec![table(
            "a",
            vec![
                id_key("a"),
                col("d", scalar(ScalarType::Decimal { scale: 38 })),
            ],
        )]),
        "scale 38",
    );
}

#[test]
fn validate_checks_three_way_protection_matrix() {
    let person = people_table("person", vec![]);
    let item = table("item", vec![id_key("item")]);

    let mut both = text_col("s");
    both.protection.sealed = true;
    both.protection.personal = true;
    assert_invalid(
        &schema(vec![table("a", vec![id_key("a"), both])]),
        "sealed && personal",
    );

    let mut bare_p = text_col("s");
    bare_p.protection.personal = true;
    assert_invalid(
        &schema(vec![person.clone(), table("a", vec![id_key("a"), bare_p])]),
        "bare personal on non-people",
    );

    let mut p_by_people = text_col("secret");
    p_by_people.protection.personal = true;
    p_by_people.protection.personal_by = Some("owner".to_owned());
    assert_invalid(
        &schema(vec![people_table(
            "person",
            vec![
                col("owner", AppColumnType::Link("person".to_owned())),
                p_by_people,
            ],
        )]),
        "personal_by on people table",
    );

    let mut not_p = text_col("s");
    not_p.protection.personal_by = Some("owner".to_owned());
    assert_invalid(
        &schema(vec![
            person.clone(),
            table(
                "a",
                vec![
                    id_key("a"),
                    col("owner", AppColumnType::Link("person".to_owned())),
                    not_p,
                ],
            ),
        ]),
        "personal_by without personal",
    );

    let check_owner = |owner_col: Option<AppColumn>, label: &str| {
        let mut s_col = text_col("note");
        s_col.protection.personal = true;
        s_col.protection.personal_by = Some("owner".to_owned());
        let mut cols = vec![id_key("a")];
        if let Some(oc) = owner_col {
            cols.push(oc);
        }
        cols.push(s_col);
        assert_invalid(
            &schema(vec![person.clone(), item.clone(), table("a", cols)]),
            label,
        );
    };
    check_owner(None, "personal_by missing owner");
    check_owner(Some(text_col("owner")), "personal_by non-Link");
    check_owner(
        Some(col("owner", AppColumnType::Link("item".to_owned()))),
        "personal_by non-people Link",
    );
    let mut opt = col("owner", AppColumnType::Link("person".to_owned()));
    opt.optional = true;
    check_owner(Some(opt), "personal_by optional owner");
    let mut hide = col("owner", AppColumnType::Link("person".to_owned()));
    hide.protection.can_hide = true;
    check_owner(Some(hide), "personal_by can_hide owner");
    let mut pers = col("owner", AppColumnType::Link("person".to_owned()));
    pers.protection.personal = true;
    pers.protection.personal_by = Some("owner".to_owned());
    check_owner(Some(pers), "personal_by personal owner");

    let mut sc = text_col("sc");
    sc.protection.sealed = true;
    sc.protection.can_hide = true;
    let mut pc = text_col("pc");
    pc.protection.personal = true;
    pc.protection.personal_by = Some("owner".to_owned());
    pc.protection.can_hide = true;
    assert_valid(
        &schema(vec![
            person,
            table(
                "doc",
                vec![
                    id_key("doc"),
                    col("owner", AppColumnType::Link("person".to_owned())),
                    sc,
                    pc,
                ],
            ),
        ]),
        "sealed+can_hide and personal+can_hide",
    );
}

#[test]
fn validate_checks_keys_and_unique_columns() {
    type ColMut = fn(&mut AppColumn);
    let bad_flags: &[(&str, ColMut)] = &[
        ("optional", |c| c.optional = true),
        ("sealed", |c| c.protection.sealed = true),
        ("personal", |c| c.protection.personal = true),
        ("can_hide", |c| c.protection.can_hide = true),
    ];
    for (label, mutate) in bad_flags {
        let mut k = key_col("k", scalar(ScalarType::Int));
        mutate(&mut k);
        assert_invalid(&schema(vec![table("a", vec![k])]), &format!("key {label}"));
    }
    for (label, ty) in [
        ("Bool", scalar(ScalarType::Bool)),
        ("Float", scalar(ScalarType::Float)),
        ("Bytes", scalar(ScalarType::Bytes)),
        ("Array", array(ScalarType::Int)),
        ("Json", AppColumnType::Core(ColumnType::Json)),
    ] {
        assert_invalid(
            &schema(vec![table("a", vec![key_col("k", ty)])]),
            &format!("key {label}"),
        );
    }
    for (label, ty) in [
        ("Int", scalar(ScalarType::Int)),
        ("Date", scalar(ScalarType::Date)),
        ("Time", scalar(ScalarType::Time)),
        ("Decimal", scalar(ScalarType::Decimal { scale: 2 })),
        ("Uuid", scalar(ScalarType::Uuid)),
        ("Text", scalar(ScalarType::Text)),
        ("Choice", AppColumnType::Choice("st".to_owned())),
        ("Id(self)", AppColumnType::Id("a".to_owned())),
    ] {
        let mut s = schema(vec![table("a", vec![key_col("k", ty)])]);
        s.choices.push(ChoiceDef {
            name: "st".to_owned(),
            variants: vec!["open".to_owned()],
        });
        assert_valid(&s, &format!("valid key {label}"));
    }
    for (label, ty) in [
        ("Array", array(ScalarType::Text)),
        ("Json", AppColumnType::Core(ColumnType::Json)),
    ] {
        let mut u = col("u", ty);
        u.unique = true;
        assert_invalid(
            &schema(vec![table("a", vec![id_key("a"), u])]),
            &format!("unique {label}"),
        );
    }

    let mut us = text_col("us");
    us.unique = true;
    us.protection.sealed = true;
    let mut up = col("up", scalar(ScalarType::Decimal { scale: 2 }));
    up.unique = true;
    up.protection.personal = true;
    up.protection.personal_by = Some("owner".to_owned());
    let mut uh = col("uh", AppColumnType::Choice("st".to_owned()));
    uh.unique = true;
    uh.protection.can_hide = true;
    let mut ui = col("ui", AppColumnType::Id("person".to_owned()));
    ui.unique = true;
    let mut ul = col("ul", AppColumnType::Link("person".to_owned()));
    ul.unique = true;
    let mut s = schema(vec![
        people_table("person", vec![]),
        table(
            "a",
            vec![
                id_key("a"),
                col("owner", AppColumnType::Link("person".to_owned())),
                us,
                up,
                uh,
                ui,
                ul,
            ],
        ),
    ]);
    s.choices.push(ChoiceDef {
        name: "st".to_owned(),
        variants: vec!["open".to_owned()],
    });
    assert_valid(&s, "unique guarded/id/link scalars");
}

#[test]
fn validate_checks_groups_indexes_links_search_meaning_and_access_file() {
    let base_t = || {
        table(
            "a",
            vec![
                id_key("a"),
                text_col("x"),
                text_col("y"),
                col("arr", array(ScalarType::Int)),
                col("j", AppColumnType::Core(ColumnType::Json)),
            ],
        )
    };
    let svec = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    for (label, groups) in [
        ("len 0", vec![vec![]]),
        ("len 1", vec![svec(&["x"])]),
        ("missing", vec![svec(&["x", "nope"])]),
        ("dup col", vec![svec(&["x", "x"])]),
        ("array", vec![svec(&["x", "arr"])]),
        ("json", vec![svec(&["x", "j"])]),
        ("reordered dup", vec![svec(&["x", "y"]), svec(&["y", "x"])]),
    ] {
        let mut t = base_t();
        t.unique_groups = groups;
        assert_invalid(&schema(vec![t]), &format!("unique_groups {label}"));
    }
    for (label, idxs) in [
        (
            "empty name",
            vec![AppIndex {
                name: String::new(),
                unique: false,
                columns: svec(&["x"]),
            }],
        ),
        (
            "dup name",
            vec![
                AppIndex {
                    name: "ix".to_owned(),
                    unique: false,
                    columns: svec(&["x"]),
                },
                AppIndex {
                    name: "ix".to_owned(),
                    unique: false,
                    columns: svec(&["y"]),
                },
            ],
        ),
        (
            "empty cols",
            vec![AppIndex {
                name: "ix".to_owned(),
                unique: false,
                columns: Vec::new(),
            }],
        ),
        (
            "missing col",
            vec![AppIndex {
                name: "ix".to_owned(),
                unique: false,
                columns: svec(&["no"]),
            }],
        ),
        (
            "dup col",
            vec![AppIndex {
                name: "ix".to_owned(),
                unique: false,
                columns: svec(&["x", "x"]),
            }],
        ),
        (
            "array col",
            vec![AppIndex {
                name: "ix".to_owned(),
                unique: false,
                columns: svec(&["arr"]),
            }],
        ),
        (
            "json col",
            vec![AppIndex {
                name: "ix".to_owned(),
                unique: false,
                columns: svec(&["j"]),
            }],
        ),
    ] {
        let mut t = base_t();
        t.indexes = idxs;
        assert_invalid(&schema(vec![t]), &format!("index {label}"));
    }
}

#[test]
fn validate_checks_search_meaning_and_lexical_access_file() {
    let base_t = || table("a", vec![id_key("a"), text_col("x")]);
    let svec = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut ts = base_t();
    ts.search.push(NamedSpec {
        name: None,
        columns: Vec::new(),
    });
    assert_invalid(&schema(vec![ts]), "empty search");
    let mut ts = base_t();
    ts.search.push(NamedSpec {
        name: None,
        columns: svec(&["missing"]),
    });
    assert_invalid(&schema(vec![ts]), "missing search col");
    let mut tm = base_t();
    tm.meaning.push(MeaningSpec {
        name: None,
        from: Vec::new(),
        size: 768,
    });
    assert_invalid(&schema(vec![tm]), "empty meaning from");
    let mut tm = base_t();
    tm.meaning.push(MeaningSpec {
        name: None,
        from: svec(&["missing"]),
        size: 768,
    });
    assert_invalid(&schema(vec![tm]), "missing meaning col");
    let mut tm = base_t();
    tm.meaning.push(MeaningSpec {
        name: None,
        from: svec(&["x"]),
        size: 0,
    });
    assert_invalid(&schema(vec![tm]), "zero meaning size");

    for bad_path in [
        "",
        "/abs/access.lotaki",
        "../access.lotaki",
        "a/../b.lotaki",
        "a\0b",
    ] {
        let mut s = simple_schema();
        s.access_file = Some(bad_path.to_owned());
        assert_invalid(&s, &format!("bad access_file {bad_path:?}"));
    }
    for ok_path in ["access.lotaki", "config/nonexistent_access.lotaki"] {
        let mut s = simple_schema();
        s.access_file = Some(ok_path.to_owned());
        assert_valid(&s, &format!("ok access_file {ok_path:?}"));
    }
}

#[test]
fn validate_checks_app_links() {
    let person = people_table("person", vec![]);
    let target = table(
        "tgt",
        vec![
            key_col("k1", scalar(ScalarType::Int)),
            key_col("k2", scalar(ScalarType::Text)),
        ],
    );
    let make_src = |links: Vec<AppLink>| {
        let mut sk = int_col("sk");
        sk.protection.sealed = true;
        let mut pl = col("pl", AppColumnType::Link("person".to_owned()));
        pl.protection.personal = true;
        pl.protection.personal_by = Some("p_link".to_owned());
        let mut src = table(
            "src",
            vec![
                id_key("src"),
                int_col("a"),
                text_col("b"),
                col("bad", scalar(ScalarType::Bool)),
                col("p_link", AppColumnType::Link("person".to_owned())),
                sk,
                pl,
            ],
        );
        src.links = links;
        schema(vec![person.clone(), target.clone(), src])
    };
    for (label, lnk) in [
        ("empty name", link_def("", "tgt", &["a", "b"], false)),
        ("missing target", link_def("l", "nope", &["a"], false)),
        ("empty src", link_def("l", "tgt", &[], false)),
        ("missing src", link_def("l", "tgt", &["no", "b"], false)),
        ("dup src", link_def("l", "tgt", &["a", "a"], false)),
        ("sealed src", link_def("l", "person", &["sk"], false)),
        ("personal src", link_def("l", "person", &["pl"], false)),
        ("arity mismatch", link_def("l", "tgt", &["a"], false)),
        ("type mismatch", link_def("l", "tgt", &["bad", "b"], false)),
    ] {
        assert_invalid(&make_src(vec![lnk]), &format!("link {label}"));
    }
    assert_invalid(
        &make_src(vec![
            link_def("dup", "person", &["p_link"], false),
            link_def("dup", "person", &["p_link"], false),
        ]),
        "duplicate link name",
    );
    assert_valid(
        &make_src(vec![
            link_def("to_tgt", "tgt", &["a", "b"], false),
            link_def("to_p", "person", &["p_link"], true),
        ]),
        "valid scalar and Link links",
    );
}

#[test]
fn to_core_schema_projects_types_flags_indexes_and_non_monotonic_ids() {
    let mut s_col = text_col("s_col");
    s_col.protection.sealed = true;
    let mut p_col = text_col("p_col");
    p_col.protection.personal = true;
    p_col.protection.personal_by = Some("owner".to_owned());
    let mut u_col = text_col("email");
    u_col.unique = true;
    let mut doc_tbl = table(
        "doc",
        vec![
            id_key("doc"),
            key_col("seq", scalar(ScalarType::Int)),
            col("status", AppColumnType::Choice("st".to_owned())),
            col("owner", AppColumnType::Link("person".to_owned())),
            col("raw", scalar(ScalarType::Bytes)),
            col("raws", array(ScalarType::Bytes)),
            s_col,
            p_col,
            u_col,
            text_col("z"),
            text_col("a"),
        ],
    );
    doc_tbl
        .unique_groups
        .push(vec!["z".to_owned(), "a".to_owned()]);
    doc_tbl.indexes.push(AppIndex {
        name: "idx_raw".to_owned(),
        unique: false,
        columns: vec!["z".to_owned()],
    });
    doc_tbl
        .links
        .push(link_def("owner", "person", &["owner"], true));

    let mut s = schema(vec![people_table("person", vec![]), doc_tbl]);
    s.choices.push(ChoiceDef {
        name: "st".to_owned(),
        variants: vec!["open".to_owned(), "done".to_owned()],
    });
    let mut assigner = DescAssigner::new();
    let core: Schema = s.to_core_schema(&mut assigner).expect("to_core_schema");
    validate_schema(&core).expect("validate_schema");

    assert!(core.tables.windows(2).all(|w| w[0].number < w[1].number));
    for tb in &core.tables {
        assert!(!tb.shared);
        assert!(tb.columns.windows(2).all(|w| w[0].number < w[1].number));
        assert!(tb.indexes.windows(2).all(|w| w[0].number < w[1].number));
        assert!(tb.links.windows(2).all(|w| w[0].number < w[1].number));
        assert!(tb.columns.iter().all(|c| c.default_bytes.is_none()));
    }
    let doc = core.tables.iter().find(|tb| tb.name == "doc").expect("doc");
    let fc = |n: &str| doc.columns.iter().find(|c| c.name == n).expect(n);
    assert_eq!(fc("id").ty, ColumnType::Scalar(ScalarType::Uuid));
    assert_eq!(fc("status").ty, ColumnType::Scalar(ScalarType::Text));
    assert_eq!(fc("owner").ty, ColumnType::Scalar(ScalarType::Uuid));
    assert_eq!(fc("raw").ty, ColumnType::Scalar(ScalarType::Bytes));
    assert_eq!(fc("raws").ty, ColumnType::Array(ScalarType::Bytes));
    assert!(fc("s_col").sealed && !fc("s_col").personal);
    assert!(!fc("p_col").sealed && fc("p_col").personal);

    let id_num = assigner.col_ids[&("doc".to_owned(), "id".to_owned())];
    let seq_num = assigner.col_ids[&("doc".to_owned(), "seq".to_owned())];
    assert!(id_num > seq_num);
    assert_eq!(doc.row_key_columns, vec![id_num, seq_num]);

    let idx_names: BTreeSet<&str> = doc.indexes.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        idx_names,
        BTreeSet::from(["unique_doc_email", "unique_doc_z_a", "idx_raw"])
    );
    let grp = doc
        .indexes
        .iter()
        .find(|i| i.name == "unique_doc_z_a")
        .expect("grp");
    let z_num = assigner.col_ids[&("doc".to_owned(), "z".to_owned())];
    let a_num = assigner.col_ids[&("doc".to_owned(), "a".to_owned())];
    assert!(grp.unique);
    assert_eq!(grp.columns, vec![z_num, a_num]);

    let mut seq = SeqAssigner::new();
    let fifty = fifty_table_cyclic_schema()
        .to_core_schema(&mut seq)
        .expect("50-table");
    validate_schema(&fifty).expect("50-table validates");
    assert_eq!(fifty.tables.len(), 50);
}

#[test]
fn to_core_schema_rejects_index_collisions_before_index_id_and_assigner_errors() {
    struct LowTableIdAssigner {
        next_col: u16,
    }
    impl IdAssigner for LowTableIdAssigner {
        fn table_id(&mut self, _table: &str) -> Result<u32, SchemaError> {
            Ok(5)
        }
        fn column_id(&mut self, _table: &str, _column: &str) -> Result<u16, SchemaError> {
            let id = self.next_col;
            self.next_col += 1;
            Ok(id)
        }
        fn index_id(&mut self, _table: &str, _index: &str) -> Result<u32, SchemaError> {
            Ok(1)
        }
        fn link_id(&mut self, _table: &str, _link: &str) -> Result<u32, SchemaError> {
            Ok(1)
        }
    }

    let assert_no_idx_call = |t: AppTable, label: &str| {
        let mut spy = SeqAssigner::new();
        let res = schema(vec![t]).to_core_schema(&mut spy);
        assert!(
            matches!(res, Err(SchemaError::InvalidSchema { .. })),
            "{label}: {res:?}"
        );
        assert_eq!(spy.index_id_calls, 0, "{label}: called index_id");
    };

    let mut email = text_col("email");
    email.unique = true;
    let mut t1 = table("t", vec![id_key("t"), email]);
    t1.indexes.push(AppIndex {
        name: "unique_t_email".to_owned(),
        unique: false,
        columns: vec!["email".to_owned()],
    });
    assert_no_idx_call(t1, "single vs explicit");

    let mut ab = text_col("a_b");
    ab.unique = true;
    let mut t2 = table("t", vec![id_key("t"), ab, text_col("a"), text_col("b")]);
    t2.unique_groups.push(vec!["a".to_owned(), "b".to_owned()]);
    assert_no_idx_call(t2, "single vs group");

    let mut t3 = table(
        "t",
        vec![
            id_key("t"),
            text_col("a_b"),
            text_col("c"),
            text_col("a"),
            text_col("b_c"),
        ],
    );
    t3.unique_groups
        .push(vec!["a_b".to_owned(), "c".to_owned()]);
    t3.unique_groups
        .push(vec!["a".to_owned(), "b_c".to_owned()]);
    assert_no_idx_call(t3, "group vs group");

    let mut t4 = table("t", vec![id_key("t"), text_col("a"), text_col("b")]);
    t4.unique_groups.push(vec!["a".to_owned(), "b".to_owned()]);
    t4.indexes.push(AppIndex {
        name: "unique_t_a_b".to_owned(),
        unique: false,
        columns: vec!["a".to_owned()],
    });
    assert_no_idx_call(t4, "group vs explicit");

    let make_pair = |a: &str, b: &str| {
        let mut u = text_col("u");
        u.unique = true;
        let mut t = table(
            a,
            vec![id_key(a), u, col(b, AppColumnType::Link(b.to_owned()))],
        );
        t.links.push(link_def(b, b, &[b], false));
        t
    };
    let two = schema(vec![make_pair("ta", "tb"), make_pair("tb", "ta")]);
    for mode in [
        "dup_table",
        "dup_col",
        "dup_idx",
        "dup_link",
        "err_table",
        "err_col",
        "err_idx",
        "err_link",
    ] {
        let mut a = FailingAssigner::new(mode);
        assert!(
            two.to_core_schema(&mut a).is_err(),
            "{mode}: expected error"
        );
    }

    let res = simple_schema().to_core_schema(&mut LowTableIdAssigner { next_col: 1 });
    assert!(
        matches!(res, Err(SchemaError::Home(_))),
        "table ID below USER_TABLE_START must fail validate_schema(&core): {res:?}"
    );
}

fn rich_schema() -> AppSchema {
    let mut sh = text_col("sealed_hide");
    sh.optional = true;
    sh.protection.sealed = true;
    sh.protection.can_hide = true;
    sh.never_log = true;
    let mut ph = text_col("pers_hide");
    ph.protection.personal = true;
    ph.protection.personal_by = Some("owner".to_owned());
    ph.protection.can_hide = true;
    ph.unique = true;
    let mut mv = text_col("m_val");
    mv.merge_mode = Some(MergeMode::Value);
    let mut mc = int_col("m_cnt");
    mc.merge_mode = Some(MergeMode::Count);
    let cols = vec![
        id_key("rich"),
        col("c_bool", scalar(ScalarType::Bool)),
        int_col("c_int"),
        col("c_date", scalar(ScalarType::Date)),
        col("c_time", scalar(ScalarType::Time)),
        col("c_float", scalar(ScalarType::Float)),
        col("c_d0", scalar(ScalarType::Decimal { scale: 0 })),
        col("c_d38", scalar(ScalarType::Decimal { scale: 38 })),
        text_col("c_text"),
        col("c_bytes", scalar(ScalarType::Bytes)),
        col("c_uuid", scalar(ScalarType::Uuid)),
        col("a_bool", array(ScalarType::Bool)),
        col("a_bytes", array(ScalarType::Bytes)),
        col("a_d2", array(ScalarType::Decimal { scale: 2 })),
        col("c_json", AppColumnType::Core(ColumnType::Json)),
        col("c_choice", AppColumnType::Choice("status".to_owned())),
        col("owner", AppColumnType::Link("person".to_owned())),
        col("p2", AppColumnType::Link("person".to_owned())),
        sh,
        ph,
        mv,
        mc,
    ];
    let mut rich = table("rich", cols);
    rich.history = Some("90 \"days\"\\\n\t\u{00e9}".to_owned());
    rich.ttl = Some("24h \u{65e5}\u{672c}\u{8a9e}".to_owned());
    rich.merge = true;
    rich.unique_groups = vec![
        vec!["c_text".to_owned(), "c_int".to_owned()],
        vec!["c_bool".to_owned(), "c_date".to_owned()],
    ];
    rich.indexes = vec![
        AppIndex {
            name: "ix_z".to_owned(),
            unique: false,
            columns: vec!["c_int".to_owned()],
        },
        AppIndex {
            name: "ix_a".to_owned(),
            unique: true,
            columns: vec!["c_text".to_owned()],
        },
    ];
    rich.links = vec![
        link_def("l_z", "person", &["p2"], true),
        link_def("l_a", "person", &["owner"], false),
    ];
    rich.search = vec![
        NamedSpec {
            name: Some("s\"\\\n\t\u{03b1}".to_owned()),
            columns: vec!["c_text".to_owned()],
        },
        NamedSpec {
            name: None,
            columns: vec!["c_text".to_owned(), "m_val".to_owned()],
        },
    ];
    rich.meaning = vec![
        MeaningSpec {
            name: Some("m\"\\\n\t\u{2603}".to_owned()),
            from: vec!["c_text".to_owned()],
            size: 768,
        },
        MeaningSpec {
            name: None,
            from: vec!["m_val".to_owned()],
            size: 384,
        },
    ];
    AppSchema {
        schema_version: 1,
        choices: vec![
            ChoiceDef {
                name: "z_choice".to_owned(),
                variants: vec!["one".to_owned()],
            },
            ChoiceDef {
                name: "status".to_owned(),
                variants: vec!["open".to_owned(), "done".to_owned()],
            },
        ],
        tables: vec![rich, people_table("person", vec![])],
        access_file: Some("access.lotaki".to_owned()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum JVal {
    Obj(Vec<(String, JVal)>),
    Arr(Vec<JVal>),
    Str(String),
    Num(String),
    Bool(bool),
    Null,
}

fn j_skip(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn j_str(bytes: &[u8], i: &mut usize) -> String {
    assert_eq!(bytes[*i], b'"');
    *i += 1;
    let mut out = String::new();
    while *i < bytes.len() {
        let b = bytes[*i];
        *i += 1;
        if b == b'"' {
            return out;
        }
        if b == b'\\' {
            let esc = bytes[*i];
            *i += 1;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\u{08}'),
                b'f' => out.push('\u{0c}'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let hex = std::str::from_utf8(&bytes[*i..*i + 4]).expect("hex");
                    *i += 4;
                    let code = u32::from_str_radix(hex, 16).expect("code");
                    out.push(char::from_u32(code).expect("char"));
                }
                other => panic!("unexpected escape {other}"),
            }
        } else {
            let start = *i - 1;
            while *i < bytes.len() && (bytes[*i] & 0xC0) == 0x80 {
                *i += 1;
            }
            out.push_str(std::str::from_utf8(&bytes[start..*i]).expect("utf8"));
        }
    }
    panic!("unterminated json string");
}

fn j_parse(bytes: &[u8], i: &mut usize) -> JVal {
    j_skip(bytes, i);
    match bytes[*i] {
        b'{' => j_parse_obj(bytes, i),
        b'[' => j_parse_arr(bytes, i),
        b'"' => JVal::Str(j_str(bytes, i)),
        b't' => {
            *i += 4;
            JVal::Bool(true)
        }
        b'f' => {
            *i += 5;
            JVal::Bool(false)
        }
        b'n' => {
            *i += 4;
            JVal::Null
        }
        _ => {
            let start = *i;
            while *i < bytes.len()
                && !bytes[*i].is_ascii_whitespace()
                && !matches!(bytes[*i], b',' | b'}' | b']')
            {
                *i += 1;
            }
            JVal::Num(
                std::str::from_utf8(&bytes[start..*i])
                    .expect("num")
                    .to_owned(),
            )
        }
    }
}

fn j_parse_obj(bytes: &[u8], i: &mut usize) -> JVal {
    *i += 1;
    let mut items = Vec::new();
    j_skip(bytes, i);
    if bytes[*i] == b'}' {
        *i += 1;
        return JVal::Obj(items);
    }
    loop {
        j_skip(bytes, i);
        let k = j_str(bytes, i);
        j_skip(bytes, i);
        assert_eq!(bytes[*i], b':');
        *i += 1;
        items.push((k, j_parse(bytes, i)));
        j_skip(bytes, i);
        if bytes[*i] == b',' {
            *i += 1;
        } else {
            assert_eq!(bytes[*i], b'}');
            *i += 1;
            return JVal::Obj(items);
        }
    }
}

fn j_parse_arr(bytes: &[u8], i: &mut usize) -> JVal {
    *i += 1;
    let mut items = Vec::new();
    j_skip(bytes, i);
    if bytes[*i] == b']' {
        *i += 1;
        return JVal::Arr(items);
    }
    loop {
        items.push(j_parse(bytes, i));
        j_skip(bytes, i);
        if bytes[*i] == b',' {
            *i += 1;
        } else {
            assert_eq!(bytes[*i], b']');
            *i += 1;
            return JVal::Arr(items);
        }
    }
}

fn j_write_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn j_write(v: &JVal, out: &mut String) {
    match v {
        JVal::Obj(items) => {
            out.push('{');
            for (idx, (k, val)) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                j_write_str(k, out);
                out.push(':');
                j_write(val, out);
            }
            out.push('}');
        }
        JVal::Arr(items) => {
            out.push('[');
            for (idx, val) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                j_write(val, out);
            }
            out.push(']');
        }
        JVal::Str(s) => j_write_str(s, out),
        JVal::Num(n) => out.push_str(n),
        JVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JVal::Null => out.push_str("null"),
    }
}

fn j_to_bytes(v: &JVal) -> Vec<u8> {
    let mut s = String::new();
    j_write(v, &mut s);
    s.into_bytes()
}

fn j_mutate_first_diff(a: &mut JVal, b: &JVal, replacement: &str) -> bool {
    match (a, b) {
        (JVal::Obj(aa), JVal::Obj(bb)) => {
            for (ak, av) in aa.iter_mut() {
                if let Some((_, bv)) = bb.iter().find(|(bk, _)| bk == ak) {
                    if j_mutate_first_diff(av, bv, replacement) {
                        return true;
                    }
                } else {
                    replacement.clone_into(ak);
                    return true;
                }
            }
            false
        }
        (JVal::Arr(aa), JVal::Arr(bb)) => aa
            .iter_mut()
            .zip(bb.iter())
            .any(|(av, bv)| j_mutate_first_diff(av, bv, replacement)),
        (JVal::Str(sa), JVal::Str(sb)) if sa != sb => {
            replacement.clone_into(sa);
            true
        }
        (JVal::Num(na), JVal::Num(nb)) if na != nb => {
            replacement.clone_into(na);
            true
        }
        _ => false,
    }
}

#[test]
fn schema_file_round_trips_deterministically_and_sorts_canonically() {
    let s1 = rich_schema();
    let b1 = encode_schema_file(&s1).expect("encode rich");
    let b2 = encode_schema_file(&s1).expect("encode rich again");
    assert_eq!(b1, b2, "encoding must be deterministic");

    let mut i = 0;
    let parsed = j_parse(&b1, &mut i);
    j_skip(&b1, &mut i);
    assert_eq!(i, b1.len(), "single JSON value");
    let JVal::Obj(root) = parsed else {
        panic!("root must be JSON object");
    };
    assert_eq!(
        root.iter()
            .find(|(k, _)| k == "schema_version")
            .map(|(_, v)| v),
        Some(&JVal::Num("1".to_owned()))
    );

    let mut s_reordered = s1.clone();
    s_reordered.choices.reverse();
    s_reordered.tables.reverse();
    for tb in &mut s_reordered.tables {
        tb.indexes.reverse();
        tb.links.reverse();
        tb.unique_groups.reverse();
    }
    assert_eq!(
        b1,
        encode_schema_file(&s_reordered).expect("encode reordered")
    );

    let decoded = decode_schema_file(&b1).expect("decode rich");
    assert_eq!(
        decoded
            .choices
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["status", "z_choice"]
    );
    assert_eq!(
        decoded
            .tables
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["person", "rich"]
    );
    let rich = &decoded.tables[1];
    assert_eq!(
        rich.indexes
            .iter()
            .map(|ix| ix.name.as_str())
            .collect::<Vec<_>>(),
        vec!["ix_a", "ix_z"]
    );
    assert_eq!(
        rich.links
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>(),
        vec!["l_a", "l_z"]
    );
    assert_eq!(
        rich.unique_groups,
        vec![
            vec!["c_bool".to_owned(), "c_date".to_owned()],
            vec!["c_text".to_owned(), "c_int".to_owned()],
        ]
    );
    assert_eq!(rich.columns, s1.tables[0].columns);
    assert_eq!(rich.search, s1.tables[0].search);
    assert_eq!(rich.meaning, s1.tables[0].meaning);
    assert_eq!(rich.history, s1.tables[0].history);
    assert_eq!(rich.ttl, s1.tables[0].ttl);
    assert_eq!(decoded.access_file, Some("access.lotaki".to_owned()));
}

#[test]
fn schema_file_preserves_declared_order_of_columns_keys_groups_search_and_meaning() {
    let mut base = table(
        "t",
        vec![
            key_col("k1", scalar(ScalarType::Int)),
            key_col("k2", scalar(ScalarType::Text)),
            text_col("a"),
            text_col("b"),
        ],
    );
    base.unique_groups = vec![vec!["a".to_owned(), "b".to_owned()]];
    base.search = vec![
        NamedSpec {
            name: None,
            columns: vec!["a".to_owned()],
        },
        NamedSpec {
            name: None,
            columns: vec!["b".to_owned()],
        },
    ];
    base.meaning = vec![
        MeaningSpec {
            name: None,
            from: vec!["a".to_owned()],
            size: 128,
        },
        MeaningSpec {
            name: None,
            from: vec!["b".to_owned()],
            size: 256,
        },
    ];
    let base_bytes = encode_schema_file(&schema(vec![base.clone()])).expect("base enc");

    let mut swapped_col = base.clone();
    swapped_col.columns.swap(2, 3);
    let b = encode_schema_file(&schema(vec![swapped_col])).expect("enc");
    assert_ne!(base_bytes, b);
    assert_eq!(
        decode_schema_file(&b).expect("dec").tables[0].columns[2].name,
        "b"
    );

    let mut swapped_key = base.clone();
    swapped_key.columns.swap(0, 1);
    let b = encode_schema_file(&schema(vec![swapped_key])).expect("enc");
    assert_ne!(base_bytes, b);
    assert_eq!(
        decode_schema_file(&b).expect("dec").tables[0].columns[0].name,
        "k2"
    );

    let mut swapped_grp = base.clone();
    swapped_grp.unique_groups = vec![vec!["b".to_owned(), "a".to_owned()]];
    let b = encode_schema_file(&schema(vec![swapped_grp])).expect("enc");
    assert_ne!(base_bytes, b);
    assert_eq!(
        decode_schema_file(&b).expect("dec").tables[0].unique_groups[0],
        vec!["b", "a"]
    );

    let mut swapped_search = base.clone();
    swapped_search.search.swap(0, 1);
    let b = encode_schema_file(&schema(vec![swapped_search])).expect("enc");
    assert_ne!(base_bytes, b);
    assert_eq!(
        decode_schema_file(&b).expect("dec").tables[0].search[0].columns,
        vec!["b"]
    );

    let mut swapped_meaning = base;
    swapped_meaning.meaning.swap(0, 1);
    let b = encode_schema_file(&schema(vec![swapped_meaning])).expect("enc");
    assert_ne!(base_bytes, b);
    assert_eq!(
        decode_schema_file(&b).expect("dec").tables[0].meaning[0].size,
        256
    );
}

#[test]
fn schema_file_rejects_invalid_schemas_and_malformed_json() {
    let mut bad = simple_schema();
    bad.schema_version = 0;
    assert!(encode_schema_file(&bad).is_err());
    assert!(decode_schema_file(&[0xFF, 0xFE]).is_err());
    assert!(decode_schema_file(b"{bad").is_err());

    let valid_bytes = encode_schema_file(&simple_schema()).expect("encode");
    let mut trailing = valid_bytes.clone();
    trailing.extend_from_slice(b" {}");
    assert!(decode_schema_file(&trailing).is_err());

    let parse_root = |b: &[u8]| {
        let mut i = 0;
        match j_parse(b, &mut i) {
            JVal::Obj(entries) => entries,
            other => panic!("expected object, got {other:?}"),
        }
    };
    let mut dup = parse_root(&valid_bytes);
    dup.push(("schema_version".to_owned(), JVal::Num("1".to_owned())));
    assert!(decode_schema_file(&j_to_bytes(&JVal::Obj(dup))).is_err());

    for bad_ver in [
        JVal::Num("0".to_owned()),
        JVal::Num("1.0".to_owned()),
        JVal::Str("1".to_owned()),
    ] {
        let mut entries = parse_root(&valid_bytes);
        if let Some((_, v)) = entries.iter_mut().find(|(k, _)| k == "schema_version") {
            *v = bad_ver;
        }
        assert!(decode_schema_file(&j_to_bytes(&JVal::Obj(entries))).is_err());
    }
    let mut missing = parse_root(&valid_bytes);
    missing.retain(|(k, _)| k != "schema_version");
    assert!(decode_schema_file(&j_to_bytes(&JVal::Obj(missing))).is_err());
    let mut extra = parse_root(&valid_bytes);
    extra.push(("unknown_extra_field".to_owned(), JVal::Bool(true)));
    assert!(decode_schema_file(&j_to_bytes(&JVal::Obj(extra))).is_err());
}

#[test]
fn schema_file_rejects_mutated_enums_scales_and_broken_links() {
    let diff_reject = |a: &AppSchema, b: &AppSchema, replacement: &str, label: &str| {
        let ba = encode_schema_file(a).expect(label);
        let bb = encode_schema_file(b).expect(label);
        let (mut ia, mut ib) = (0, 0);
        let mut ja = j_parse(&ba, &mut ia);
        let jb = j_parse(&bb, &mut ib);
        assert!(
            j_mutate_first_diff(&mut ja, &jb, replacement),
            "{label}: expected diff"
        );
        assert!(
            decode_schema_file(&j_to_bytes(&ja)).is_err(),
            "{label}: mutated JSON must fail"
        );
    };

    let mut m_val = simple_schema();
    let mut mc = int_col("m");
    mc.merge_mode = Some(MergeMode::Value);
    m_val.tables[0].columns.push(mc);
    let mut m_cnt = m_val.clone();
    m_cnt.tables[0].columns[2].merge_mode = Some(MergeMode::Count);
    diff_reject(&m_val, &m_cnt, "invalid_merge_mode", "MergeMode");

    let mut k_sc = simple_schema();
    k_sc.tables[0].columns.push(int_col("x"));
    let mut k_ar = simple_schema();
    k_ar.tables[0]
        .columns
        .push(col("x", array(ScalarType::Int)));
    diff_reject(&k_sc, &k_ar, "invalid_kind", "AppColumnType kind");

    let mut t_int = simple_schema();
    t_int.tables[0].columns.push(int_col("x"));
    let mut t_bool = simple_schema();
    t_bool.tables[0]
        .columns
        .push(col("x", scalar(ScalarType::Bool)));
    diff_reject(&t_int, &t_bool, "invalid_scalar", "ScalarType");

    let mut d2 = simple_schema();
    d2.tables[0]
        .columns
        .push(col("x", scalar(ScalarType::Decimal { scale: 2 })));
    let mut d3 = simple_schema();
    d3.tables[0]
        .columns
        .push(col("x", scalar(ScalarType::Decimal { scale: 3 })));
    diff_reject(&d2, &d3, "39", "Decimal scale 39");

    let make_lnk = |target: &str| {
        let mut t1 = table(
            "a",
            vec![
                id_key("a"),
                col("l", AppColumnType::Link(target.to_owned())),
            ],
        );
        t1.links.push(link_def("l", target, &["l"], false));
        schema(vec![t1, table("b", vec![id_key("b")])])
    };
    diff_reject(&make_lnk("a"), &make_lnk("b"), "missing_tbl", "broken link");
}

fn j_parse_root_obj(bytes: &[u8]) -> Vec<(String, JVal)> {
    let mut i = 0;
    match j_parse(bytes, &mut i) {
        JVal::Obj(entries) => entries,
        other => panic!("expected object, got {other:?}"),
    }
}

fn j_set_field(entries: &mut [(String, JVal)], key: &str, val: JVal) {
    let slot = entries
        .iter_mut()
        .find(|(k, _)| k == key)
        .expect("field present");
    slot.1 = val;
}

fn j_mutate_rich_table(root: &mut [(String, JVal)], f: impl FnOnce(&mut [(String, JVal)])) {
    let JVal::Arr(tables) = &mut root
        .iter_mut()
        .find(|(k, _)| k == "tables")
        .expect("tables")
        .1
    else {
        panic!("tables must be array");
    };
    let JVal::Obj(rich) = &mut tables[1] else {
        panic!("rich table must be object");
    };
    f(rich);
}

#[track_caller]
fn assert_rich_mut_err(base_bytes: &[u8], label: &str, mutate: impl FnOnce(&mut [(String, JVal)])) {
    let mut root = j_parse_root_obj(base_bytes);
    mutate(&mut root);
    assert!(
        decode_schema_file(&j_to_bytes(&JVal::Obj(root))).is_err(),
        "{label}: expected decode error"
    );
}

#[test]
fn schema_file_escapes_control_chars_and_rejects_non_object_root() {
    let mut ctrl_schema = simple_schema();
    ctrl_schema.tables[0].history = Some("a\rb\x01c\x07d\x0be\x0cf\x1fg".to_owned());
    ctrl_schema.tables[0].ttl = Some("t\r\x02\x1e".to_owned());
    ctrl_schema.tables[0].search.push(NamedSpec {
        name: Some("s\r\x08\x0f".to_owned()),
        columns: vec!["title".to_owned()],
    });
    let encoded_ctrl = encode_schema_file(&ctrl_schema).expect("encode control chars");
    let encoded_str = std::str::from_utf8(&encoded_ctrl).expect("utf8");
    assert!(encoded_str.contains("\\r"));
    assert!(encoded_str.contains("\\u0001"));
    assert!(encoded_str.contains("\\u0007"));
    assert!(encoded_str.contains("\\u000b"));
    assert!(encoded_str.contains("\\u000c"));
    assert!(encoded_str.contains("\\u001f"));
    let decoded_ctrl = decode_schema_file(&encoded_ctrl).expect("decode control chars");
    assert_eq!(decoded_ctrl, ctrl_schema);

    assert!(decode_schema_file(b"[]").is_err());
}

#[test]
fn schema_file_rejects_field_and_item_type_mismatches() {
    let base_bytes = encode_schema_file(&rich_schema()).expect("encode rich");
    assert_rich_mut_err(&base_bytes, "schema_version out of u32 range", |r| {
        j_set_field(r, "schema_version", JVal::Num("-1".to_owned()));
    });
    assert_rich_mut_err(&base_bytes, "access_file non-opt-str", |r| {
        j_set_field(r, "access_file", JVal::Num("123".to_owned()));
    });
    assert_rich_mut_err(&base_bytes, "choices non-array", |r| {
        j_set_field(r, "choices", JVal::Obj(Vec::new()));
    });
    assert_rich_mut_err(&base_bytes, "choice bad object", |r| {
        j_set_field(r, "choices", JVal::Arr(vec![JVal::Obj(Vec::new())]));
    });
    assert_rich_mut_err(&base_bytes, "choice name non-str", |r| {
        j_set_field(
            r,
            "choices",
            JVal::Arr(vec![JVal::Obj(vec![
                ("name".to_owned(), JVal::Num("123".to_owned())),
                ("variants".to_owned(), JVal::Arr(Vec::new())),
            ])]),
        );
    });
    assert_rich_mut_err(&base_bytes, "col is_key non-bool", |r| {
        j_mutate_rich_table(r, |t| {
            let JVal::Arr(cols) = &mut t.iter_mut().find(|(k, _)| k == "columns").expect("c").1
            else {
                panic!("cols");
            };
            let JVal::Obj(col0) = &mut cols[0] else {
                panic!("col0");
            };
            j_set_field(col0, "is_key", JVal::Str("yes".to_owned()));
        });
    });
    for key in ["indexes", "links", "meaning", "search"] {
        assert_rich_mut_err(&base_bytes, key, |r| {
            j_mutate_rich_table(r, |t| {
                j_set_field(t, key, JVal::Arr(vec![JVal::Obj(Vec::new())]));
            });
        });
    }
    assert_rich_mut_err(&base_bytes, "unique_groups bad item", |r| {
        j_mutate_rich_table(r, |t| {
            j_set_field(
                t,
                "unique_groups",
                JVal::Arr(vec![JVal::Str("bad".to_owned())]),
            );
        });
    });
}

#[test]
fn schema_file_rejects_bad_column_type_and_scalar_objects() {
    let base_bytes = encode_schema_file(&rich_schema()).expect("encode rich");
    for (label, bad_ty) in [
        ("ty non-object", JVal::Str("json".to_owned())),
        (
            "ty single-key invalid kind",
            JVal::Obj(vec![("kind".to_owned(), JVal::Str("notjson".to_owned()))]),
        ),
        (
            "ty kind+name invalid",
            JVal::Obj(vec![
                ("kind".to_owned(), JVal::Str("other".to_owned())),
                ("name".to_owned(), JVal::Str("foo".to_owned())),
            ]),
        ),
        (
            "ty unexpected keys",
            JVal::Obj(vec![("foo".to_owned(), JVal::Str("bar".to_owned()))]),
        ),
        (
            "scalar non-object",
            JVal::Obj(vec![
                ("kind".to_owned(), JVal::Str("scalar".to_owned())),
                ("scalar".to_owned(), JVal::Str("int".to_owned())),
            ]),
        ),
        (
            "scalar non-decimal with scale",
            JVal::Obj(vec![
                ("kind".to_owned(), JVal::Str("scalar".to_owned())),
                (
                    "scalar".to_owned(),
                    JVal::Obj(vec![
                        ("scale".to_owned(), JVal::Num("2".to_owned())),
                        ("type".to_owned(), JVal::Str("int".to_owned())),
                    ]),
                ),
            ]),
        ),
        (
            "scalar decimal scale > 255",
            JVal::Obj(vec![
                ("kind".to_owned(), JVal::Str("scalar".to_owned())),
                (
                    "scalar".to_owned(),
                    JVal::Obj(vec![
                        ("scale".to_owned(), JVal::Num("300".to_owned())),
                        ("type".to_owned(), JVal::Str("decimal".to_owned())),
                    ]),
                ),
            ]),
        ),
        (
            "scalar unexpected keys",
            JVal::Obj(vec![
                ("kind".to_owned(), JVal::Str("scalar".to_owned())),
                (
                    "scalar".to_owned(),
                    JVal::Obj(vec![("foo".to_owned(), JVal::Num("1".to_owned()))]),
                ),
            ]),
        ),
    ] {
        assert_rich_mut_err(&base_bytes, label, |root| {
            j_mutate_rich_table(root, |rich| {
                let JVal::Arr(cols) = &mut rich
                    .iter_mut()
                    .find(|(k, _)| k == "columns")
                    .expect("columns")
                    .1
                else {
                    panic!("columns must be array");
                };
                let JVal::Obj(col0) = &mut cols[0] else {
                    panic!("col0 must be object");
                };
                j_set_field(col0, "ty", bad_ty);
            });
        });
    }
}

fn src(path: &str, contents: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        contents: contents.to_owned(),
    }
}

const LIB_FIXTURE: &str = r###"
// #[derive(Table)] struct CommentFake { id: Id<CommentFake> }
/// app! { DocFake { tables: [CommentFake] } }
/* outer /* nested #[derive(Table)] struct BlockFake { id: Id<BlockFake> } */ still comment */
use lotaki_schema::{Date, Decimal, Guarded, Id, Link, Time};
use crate::types::{HTTPStatus, Person};
use crate::sub::{self as submod, WorkOrder as OrderAlias};
const S1: &str = "fake \" #[derive(Table)] app! { StrFake { tables: [A] } }";
const C1: char = '"';
const R1: &str = r#"#[derive(Table)] struct RawFake { id: Id<RawFake> }"#;
const R2: &str = r##"app! { RawApp { tables: [RawFake] } }"##;
pub mod types;
pub mod sub;
fn broken_queries() {
    let _ = dql!("source task | where old_name == 1");
    let _ = dql! { source broken };
}
#[cfg(test)]
struct CfgFake { #[key] id: Id<CfgFake> }
#[cfg(test)]
mod tests {
    #[derive(Table)]
    struct TestOnly { #[key] id: Id<TestOnly> }
}
app! {
    MainApp {
        tables: [Person, OrderAlias,],
        access: "access.lotaki",
    }
}
"###;

const TYPES_FIXTURE: &str = r"
use lotaki_schema::{Id, Guarded};
#[derive(Choice)]
pub enum HTTPStatus { Open, ApiV2, ID, r#type }
#[derive(lotaki_schema::Table)]
#[table(people)]
pub struct Person {
    #[key] pub id: Id<Person>,
    #[personal] #[unique] pub email: Guarded<String>,
    #[personal] pub bio: Guarded<Option<String>>,
}
";

const WORK_ORDER_FIXTURE: &str = r#"
use lotaki_schema::{Date, Decimal, Guarded, Id, Link, Time};
use super::super::types::{HTTPStatus, Person};
#[derive(Table)]
#[table(unique(site, title))]
#[table(index(site, status))]
#[table(history = "90 days")]
#[table(ttl = "24 hours")]
#[table(merge)]
#[table(search(title))]
#[table(meaning(from(title), size = 768))]
pub struct WorkOrder {
    #[key] pub id: Id<WorkOrder>,
    #[link(delete_with)] pub owner: Link<Person>,
    pub site: String,
    pub title: String,
    pub status: HTTPStatus,
    pub r#type: String,
    pub active: bool,
    #[merge(count)] pub views: i64,
    pub ratio: f64,
    pub day: Date,
    pub at: Time,
    pub price: Decimal<2>,
    pub raw: Vec<u8>,
    pub data: JsonValue,
    pub tags: Vec<String>,
    pub opt_tags: Vec<Option<String>>,
    pub blobs: Vec<Vec<u8>>,
    pub opt_blobs: Vec<Option<Vec<u8>>>,
    #[sealed] #[never_log] pub secret: String,
    #[personal(by = owner)] pub note: Guarded<Option<String>>,
    #[can_hide] #[merge] pub salary: Guarded<Decimal<2>>,
    #[sealed] #[can_hide] pub margin: Guarded<String>,
}
"#;

#[test]
fn extract_handles_broken_dql_comments_strings_cfg_test_and_all_attributes() {
    let sources = vec![
        src("src/lib.rs", LIB_FIXTURE),
        src("src/types.rs", TYPES_FIXTURE),
        src(
            "src/sub/mod.rs",
            "pub mod leaf;\npub use self::leaf::WorkOrder;\n",
        ),
        src("src/sub/leaf.rs", WORK_ORDER_FIXTURE),
        src(
            "tests/something.rs",
            "#[derive(Table)] struct ShouldSkip { #[key] id: Id<ShouldSkip> }\n",
        ),
    ];
    let s1 = extract_schema_from_sources(&sources, None).expect("extract 1");
    let s2 = extract_schema_from_sources(&sources, None).expect("extract 2");
    assert_eq!(s1, s2);
    assert_eq!(
        encode_schema_file(&s1).expect("enc1"),
        encode_schema_file(&s2).expect("enc2")
    );
    let mut assigner = SeqAssigner::new();
    let core = s1.to_core_schema(&mut assigner).expect("to_core");
    validate_schema(&core).expect("core validates");

    assert_eq!(s1.access_file, Some("access.lotaki".to_owned()));
    let choice = s1
        .choices
        .iter()
        .find(|c| c.name == "http_status")
        .expect("http_status");
    assert_eq!(choice.variants, vec!["open", "api_v2", "id", "type"]);
    let wo = s1
        .tables
        .iter()
        .find(|t| t.name == "work_order")
        .expect("work_order");
    assert_eq!(wo.history.as_deref(), Some("90 days"));
    assert_eq!(wo.ttl.as_deref(), Some("24 hours"));
    assert!(wo.merge);
    assert_eq!(
        wo.unique_groups,
        vec![vec!["site".to_owned(), "title".to_owned()]]
    );
    assert_eq!(wo.indexes.len(), 1);
    assert_eq!(wo.search.len(), 1);
    assert_eq!(wo.meaning.len(), 1);
    assert_eq!(wo.meaning[0].size, 768);
    assert!(wo.links.iter().any(|l| l.name == "owner" && l.delete_with));
    assert!(wo.columns.iter().any(|c| c.name == "type"));
    assert!(
        wo.columns
            .iter()
            .any(|c| c.name == "raw" && c.ty == scalar(ScalarType::Bytes))
    );
    assert!(
        wo.columns
            .iter()
            .any(|c| c.name == "blobs" && c.ty == array(ScalarType::Bytes))
    );
    assert!(
        wo.columns
            .iter()
            .any(|c| c.name == "opt_blobs" && c.ty == array(ScalarType::Bytes))
    );
    assert!(
        wo.columns
            .iter()
            .any(|c| c.name == "views" && c.merge_mode == Some(MergeMode::Count))
    );
    assert!(wo.columns.iter().any(|c| c.name == "salary"
        && c.merge_mode == Some(MergeMode::Value)
        && c.protection.can_hide));
    assert!(
        wo.columns
            .iter()
            .any(|c| c.name == "secret" && c.never_log && c.protection.sealed)
    );
}

#[test]
fn extract_resolves_duplicate_module_names_and_app_selection() {
    let sources = vec![
        src(
            "src/main.rs",
            "mod billing;\nmod sales;\napp! { BillingApp { tables: [billing::Item] } }\napp! { SalesApp { tables: [sales::Item] } }\napp! { BothApp { tables: [billing::Item, sales::Item] } }\n",
        ),
        src(
            "src/billing.rs",
            "#[derive(Table)] pub struct Item { #[key] pub id: Id<Item>, pub invoice_total: i64 }\n",
        ),
        src(
            "src/sales.rs",
            "#[derive(Table)] pub struct Item { #[key] pub id: Id<Item>, pub lead_score: i64 }\n",
        ),
    ];
    assert!(extract_schema_from_sources(&sources, None).is_err());
    assert!(extract_schema_from_sources(&sources, Some("Missing")).is_err());
    assert!(extract_schema_from_sources(&sources, Some("BothApp")).is_err());
    assert!(
        extract_schema_from_sources(&sources, Some("BillingApp"))
            .expect("BillingApp")
            .tables[0]
            .columns
            .iter()
            .any(|c| c.name == "invoice_total")
    );
    assert!(
        extract_schema_from_sources(&sources, Some("SalesApp"))
            .expect("SalesApp")
            .tables[0]
            .columns
            .iter()
            .any(|c| c.name == "lead_score")
    );

    let grouped = vec![
        src(
            "src/lib.rs",
            "mod m;\nuse crate::m::{self, A as A2, B};\napp! { G { tables: [A2, B] } }\n",
        ),
        src(
            "src/m.rs",
            "#[derive(Table)] pub struct A { #[key] pub id: Id<A> }\n#[derive(Table)] pub struct B { #[key] pub id: Id<B>, pub a: Link<A> }\n",
        ),
    ];
    assert!(extract_schema_from_sources(&grouped, None).is_ok());
    assert!(extract_schema_from_sources(&[src("src/lib.rs", "fn f() {}")], None).is_err());
    assert!(
        extract_schema_from_sources(&[src("src/lib.rs", "app! { Empty { tables: [] } }")], None)
            .is_err()
    );
    assert!(
        extract_schema_from_sources(
            &[src(
                "src/lib.rs",
                "#[derive(Table)] struct A { #[key] id: Id<A> }\napp! { Dup { tables: [A, A] } }"
            )],
            None
        )
        .is_err()
    );
}

#[test]
fn extract_rejects_bad_types_guarded_misuse_and_choices() {
    let bad_tables = [
        (
            "Vec<Link<T>>",
            "struct T { #[key] id: Id<T>, xs: Vec<Link<T>> }",
        ),
        (
            "Vec<Option<Link<T>>>",
            "struct T { #[key] id: Id<T>, xs: Vec<Option<Link<T>>> }",
        ),
        ("i32", "struct T { #[key] id: Id<T>, x: i32 }"),
        ("u64", "struct T { #[key] id: Id<T>, x: u64 }"),
        ("f32", "struct T { #[key] id: Id<T>, x: f32 }"),
        (
            "Vec<JsonValue>",
            "struct T { #[key] id: Id<T>, x: Vec<JsonValue> }",
        ),
        (
            "Vec<Vec<i64>>",
            "struct T { #[key] id: Id<T>, x: Vec<Vec<i64>> }",
        ),
        (
            "Option<Guarded<String>>",
            "struct T { #[key] id: Id<T>, #[can_hide] x: Option<Guarded<String>> }",
        ),
        (
            "plain personal",
            "struct T { #[key] id: Id<T>, #[personal] x: String }",
        ),
        (
            "plain can_hide",
            "struct T { #[key] id: Id<T>, #[can_hide] x: String }",
        ),
        (
            "unguarded Guarded",
            "struct T { #[key] id: Id<T>, x: Guarded<String> }",
        ),
        (
            "sealed Guarded",
            "struct T { #[key] id: Id<T>, #[sealed] x: Guarded<String> }",
        ),
    ];
    for (label, def) in bad_tables {
        let code = format!("#[derive(Table)]\n{def}\napp! {{ A {{ tables: [T] }} }}\n");
        let res = extract_schema_from_sources(&[src("src/lib.rs", &code)], None);
        assert!(
            matches!(res, Err(SchemaError::InvalidSchema { .. })),
            "{label}: {res:?}"
        );
    }
    let bad_choices = [
        ("collision", "#[derive(Choice)] enum E { FooBar, foo_bar }"),
        ("empty", "#[derive(Choice)] enum E {}"),
        ("tuple", "#[derive(Choice)] enum E { A(i64) }"),
        ("struct", "#[derive(Choice)] enum E { A { x: i64 } }"),
        ("discriminant", "#[derive(Choice)] enum E { A = 1 }"),
        ("generic", "#[derive(Choice)] enum E<T> { A }"),
    ];
    for (label, def) in bad_choices {
        let code = format!(
            "{def}\n#[derive(Table)] struct T {{ #[key] id: Id<T>, e: E }}\napp! {{ A {{ tables: [T] }} }}\n"
        );
        assert!(
            extract_schema_from_sources(&[src("src/lib.rs", &code)], None).is_err(),
            "choice {label}"
        );
    }
}

#[test]
fn extract_rejects_bad_module_paths_and_missing_entry() {
    assert!(
        extract_schema_from_sources(
            &[src(
                "src/lib.rs",
                "#[path = \"../escape.rs\"] mod x; app! { A { tables: [] } }"
            )],
            None
        )
        .is_err()
    );
    assert!(extract_schema_from_sources(&[src("src/lib.rs", "mod missing;\n#[derive(Table)] struct T { #[key] id: Id<T> }\napp! { A { tables: [T] } }")], None).is_err());
    assert!(
        extract_schema_from_sources(
            &[
                src("src/lib.rs", "mod foo;\n#[derive(Table)] struct T { #[key] id: Id<T> }\napp! { A { tables: [T] } }"),
                src("src/foo.rs", ""),
                src("src/foo/mod.rs", ""),
            ],
            None
        )
        .is_err()
    );
    assert!(extract_schema_from_sources(&[src("other/file.rs", "")], None).is_err());
    assert!(
        extract_schema_from_sources(
            &[
                src(
                    "src/lib.rs",
                    "#[derive(Table)] struct T { #[key] id: Id<T> }\napp! { A { tables: [T] } }"
                ),
                src("src/../evil.rs", ""),
            ],
            None
        )
        .is_err()
    );
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let base = std::env::temp_dir();
        loop {
            let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("{prefix}-{}-{n}", std::process::id()));
            if fs::create_dir(&path).is_ok() {
                return Self { path };
            }
        }
    }

    fn write(&self, rel: &str, contents: &str) -> PathBuf {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&full, contents).expect("write fixture");
        full
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct CwdGuard {
    original: PathBuf,
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.original);
    }
}

fn assert_no_tmp_files(dir: &Path) {
    for entry in fs::read_dir(dir).expect("read_dir") {
        let name = entry
            .expect("entry")
            .file_name()
            .to_string_lossy()
            .into_owned();
        assert!(!name.contains(".tmp"), "leftover temp file: {name}");
    }
}

#[test]
fn write_schema_file_writes_atomically_and_handles_bare_relative_output() {
    let crate_dir = TempDir::new("lotaki-wsf-crate");
    crate_dir.write(
        "src/lib.rs",
        "mod models;\nmod sub;\nuse models::Asset;\nuse sub::leaf::Leaf;\napp! { MyApp { tables: [Asset, Leaf], access: \"access.lotaki\" } }\n",
    );
    crate_dir.write(
        "src/models.rs",
        "#[derive(Table)] pub struct Asset { #[key] pub id: Id<Asset>, pub title: String }\n",
    );
    crate_dir.write("src/sub/mod.rs", "pub mod leaf;\n");
    crate_dir.write(
        "src/sub/leaf.rs",
        "#[derive(Table)] pub struct Leaf { #[key] pub id: Id<Leaf> }\n",
    );
    crate_dir.write(
        "access.lotaki",
        "table asset {\n  allow read when member\n}\n",
    );
    crate_dir.write(
        "tests/it.rs",
        "#[derive(Table)] pub struct Fake { #[key] pub id: Id<Fake> }\n",
    );

    let out_dir = TempDir::new("lotaki-wsf-out");
    let nested_out = out_dir.path.join("deep/lotaki.schema.json");
    let s1 = write_schema_file(&crate_dir.path, None, &nested_out).expect("first write");
    let b1 = fs::read(&nested_out).expect("read first");
    let s2 = write_schema_file(&crate_dir.path, None, &nested_out).expect("second write");
    assert_eq!(s1, s2);
    assert_eq!(b1, fs::read(&nested_out).expect("read second"));
    assert_eq!(decode_schema_file(&b1).expect("decode written"), s1);
    assert_no_tmp_files(nested_out.parent().expect("parent"));

    let _lock = CWD_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let _guard = CwdGuard {
        original: std::env::current_dir().expect("cwd"),
    };
    let rel_dir = TempDir::new("lotaki-wsf-rel");
    std::env::set_current_dir(&rel_dir.path).expect("chdir");
    let rel_out = Path::new("lotaki.schema.json");
    assert_eq!(
        write_schema_file(&crate_dir.path, None, rel_out).expect("rel write"),
        s1
    );
    assert_eq!(fs::read(rel_dir.path.join(rel_out)).expect("read rel"), b1);
    assert_no_tmp_files(&rel_dir.path);
}

#[test]
fn write_schema_file_refuses_missing_root_parent_traversal_and_symlinks() {
    let out_dir = TempDir::new("lotaki-wsf-esc-out");
    let out_file = out_dir.path.join("lotaki.schema.json");
    assert!(matches!(
        write_schema_file(&out_dir.path.join("missing"), None, &out_file),
        Err(SchemaError::Io { .. })
    ));

    let outside = TempDir::new("lotaki-wsf-outside");
    let outside_rs = outside.write(
        "outside.rs",
        "#[derive(Table)] pub struct Bad { #[key] pub id: Id<Bad> }\n",
    );
    let outside_lotaki = outside.write("outside.lotaki", "table bad { allow read when member }\n");

    let esc = TempDir::new("lotaki-wsf-esc");
    esc.write(
        "src/lib.rs",
        "#[path = \"../outside.rs\"] mod bad;\napp! { A { tables: [bad::Bad] } }\n",
    );
    assert!(write_schema_file(&esc.path, None, &out_file).is_err());

    let sym_mod = TempDir::new("lotaki-wsf-sym-mod");
    sym_mod.write(
        "src/lib.rs",
        "mod bad;\napp! { A { tables: [bad::Bad] } }\n",
    );
    symlink(&outside_rs, sym_mod.path.join("src/bad.rs")).expect("symlink mod");
    assert!(write_schema_file(&sym_mod.path, None, &out_file).is_err());

    let sym_attr = TempDir::new("lotaki-wsf-sym-attr");
    sym_attr.write(
        "src/lib.rs",
        "#[path = \"linked.rs\"] mod bad;\napp! { A { tables: [bad::Bad] } }\n",
    );
    symlink(&outside_rs, sym_attr.path.join("src/linked.rs")).expect("symlink attr");
    assert!(write_schema_file(&sym_attr.path, None, &out_file).is_err());

    let sym_acc = TempDir::new("lotaki-wsf-sym-acc");
    sym_acc.write("src/lib.rs", "#[derive(Table)] pub struct OkT { #[key] pub id: Id<OkT> }\napp! { A { tables: [OkT], access: \"access.lotaki\" } }\n");
    symlink(&outside_lotaki, sym_acc.path.join("access.lotaki")).expect("symlink access");
    assert!(write_schema_file(&sym_acc.path, None, &out_file).is_err());

    let sym_acc_dir = TempDir::new("lotaki-wsf-sym-acc-dir");
    sym_acc_dir.write("src/lib.rs", "#[derive(Table)] pub struct OkT { #[key] pub id: Id<OkT> }\napp! { A { tables: [OkT], access: \"linked_dir/missing.lotaki\" } }\n");
    symlink(&outside.path, sym_acc_dir.path.join("linked_dir")).expect("symlink access dir");
    assert!(write_schema_file(&sym_acc_dir.path, None, &out_file).is_err());

    let dangling = TempDir::new("lotaki-wsf-dangling-lib");
    fs::create_dir_all(dangling.path.join("src")).expect("create src");
    symlink(
        outside.path.join("does_not_exist.rs"),
        dangling.path.join("src/lib.rs"),
    )
    .expect("dangling symlink");
    assert!(write_schema_file(&dangling.path, None, &out_file).is_err());
}

#[test]
fn extract_covers_lexer_parser_module_and_attribute_edge_cases() {
    let rich_sources = vec![
        src(
            "src/lib.rs",
            r###"
#![allow(dead_code)]
const BS: &[u8] = b"hi\\\n\r\t\0\'\q";
const RBS: &[u8] = br#"raw " hash "#;
const RSH: &str = r##"inner "# still raw"##;
const CH_ESC: char = '\'';
const CH_BS: char = '\\';
const CH_NL: char = '\n';
const NUM: u64 = 1_000;
const BR_VAR: u64 = br;
fn borrow<'a>(x: &'a str) -> &'a str { x }
#[derive]
struct EmptyDerive { x: i64 }
#[derive(Debug, Clone)]
struct NonTable { x: i64 }
struct Plain { x: i64 }
enum PlainEnum { A, B }
mod holder;
#[path = "custom.rs"]
mod custom;
mod inline_mod {
    #[derive(Table)]
    pub struct InlineT {
        #[key]
        pub id: Id<InlineT>,
    }
}
use crate::self;
use crate::custom::*;
use crate::custom::self;
pub(crate) struct VisOk { pub(super) x: i64 }
#[derive(Debug, Table)]
#[table(merge,)]
pub(crate) struct RootT {
    #[key] pub(super) id: Id<RootT>,
    #[link] pub c: Link<crate::custom::CustomT>,
    pub h: Link<inline_mod::InlineT>,
}
app!(ParensApp { tables: [crate::custom::CustomT, inline_mod::InlineT] });
app![BracketApp { tables: [RootT, crate::custom::CustomT, inline_mod::InlineT] }];
const TAIL_NO_SEMI: u64 = 42
"###,
        ),
        src("src/holder.rs", "pub mod nested;\n"),
        src(
            "src/holder/nested.rs",
            "#[derive(Table)] pub struct NestedT { #[key] pub id: Id<NestedT> }\n",
        ),
        src(
            "src/custom.rs",
            "#[derive(Debug, Choice)] pub enum CustKind { One, Two }\n#[derive(Table)] pub struct CustomT { #[key] pub id: Id<CustomT>, pub k: CustKind }\n",
        ),
    ];
    let parens = extract_schema_from_sources(&rich_sources, Some("ParensApp")).expect("ParensApp");
    assert_eq!(parens.tables.len(), 2);
    assert!(parens.choices.iter().any(|c| c.name == "cust_kind"));

    let bracket =
        extract_schema_from_sources(&rich_sources, Some("BracketApp")).expect("BracketApp");
    assert_eq!(bracket.tables.len(), 3);
    assert!(bracket.tables[0].merge);

    let reexport_abs = vec![
        src(
            "src/lib.rs",
            "mod types;\nmod mid;\n#[allow(dead_code)]\n#[derive(Table)]\npub struct Root { #[key] pub id: Id<Root> }\nmod holder { #[derive(Table)] pub struct Child { #[key] pub id: Id<Child>, pub p: Link<types::P> } }\napp! { A { tables: [Root, holder::Child, types::P] } }\n",
        ),
        src(
            "src/types.rs",
            "#[derive(Table)] pub struct P { #[key] pub id: Id<P> }\n",
        ),
        src("src/mid.rs", "pub use self::loop_a as loop_a;\n"),
    ];
    assert!(extract_schema_from_sources(&reexport_abs, None).is_ok());

    let bad_sources = [
        ("unterminated block comment", "/* unclosed"),
        ("unterminated string", "const S: &str = \"unclosed"),
        ("unterminated string escape", "const S: &str = \"abc\\"),
        ("unterminated raw string", "const S: &str = r#\"unclosed"),
        (
            "integer overflow",
            "const N: u64 = 99999999999999999999999999999;",
        ),
        ("unterminated char escape", "const C: char = '\\"),
        ("super past root", "use super::Foo;"),
        (
            "expect_punct mismatch",
            "#[derive(Table)] struct T { #[key] id Id<T> } app! { A { tables: [T] } }",
        ),
        (
            "expect_ident mismatch",
            "#[derive(Table)] struct 123 {} app! { A { tables: [T] } }",
        ),
        ("expect_ident eof", "mod"),
        ("expect_str mismatch", "#[path = 123] mod x;"),
        ("expect_str eof", "#[path =] mod x;"),
        (
            "non-ident table option",
            "#[derive(Table)] #[table(123)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
        ),
        (
            "generic table struct",
            "#[derive(Table)] struct G<T> { #[key] id: Id<G> } app! { A { tables: [G] } }",
        ),
        (
            "tuple table struct",
            "#[derive(Table)] struct Tup(Id<Tup>); app! { A { tables: [Tup] } }",
        ),
        (
            "tuple table struct no semi",
            "#[derive(Table)] struct Tup(Id<Tup>)",
        ),
        (
            "unit table struct",
            "#[derive(Table)] struct Unit; app! { A { tables: [Unit] } }",
        ),
        (
            "dup tables in app",
            "#[derive(Table)] struct T { #[key] id: Id<T> } app! { A { tables: [T], tables: [T] } }",
        ),
        (
            "dup access in app",
            "#[derive(Table)] struct T { #[key] id: Id<T> } app! { A { tables: [T], access: \"a\", access: \"b\" } }",
        ),
        (
            "unknown field in app",
            "#[derive(Table)] struct T { #[key] id: Id<T> } app! { A { tables: [T], extra: 1 } }",
        ),
        (
            "missing #[path] file",
            "#[path = \"nope.rs\"] mod nope; #[derive(Table)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
        ),
        (
            "dup named app",
            "#[derive(Table)] struct T { #[key] id: Id<T> } app! { Dup { tables: [T] } } app! { Dup { tables: [T] } }",
        ),
        ("app unknown table", "app! { A { tables: [NoSuchTable] } }"),
        (
            "reexport cycle",
            "mod m; app! { A { tables: [crate::m::Missing] } }",
        ),
        (
            "bare #[table]",
            "#[derive(Table)] #[table] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
        ),
        (
            "meaning non-int size",
            "#[derive(Table)] #[table(meaning(from(title), size = \"big\"))] struct T { #[key] id: Id<T>, title: String } app! { A { tables: [T] } }",
        ),
        (
            "meaning overflow size",
            "#[derive(Table)] #[table(meaning(from(title), size = 999999999999))] struct T { #[key] id: Id<T>, title: String } app! { A { tables: [T] } }",
        ),
        (
            "meaning unknown arg",
            "#[derive(Table)] #[table(meaning(from(title), bad = 1))] struct T { #[key] id: Id<T>, title: String } app! { A { tables: [T] } }",
        ),
        (
            "unknown table option",
            "#[derive(Table)] #[table(bogus)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
        ),
        (
            "personal bad arg",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[personal(foo = owner)] x: Guarded<String> } app! { A { tables: [T] } }",
        ),
        (
            "link unknown option",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[link(other)] l: Link<T> } app! { A { tables: [T] } }",
        ),
        (
            "merge unknown mode",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[merge(max)] x: i64 } app! { A { tables: [T] } }",
        ),
        (
            "unknown field attr",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[bogus] x: i64 } app! { A { tables: [T] } }",
        ),
        (
            "decimal scale 39",
            "#[derive(Table)] struct T { #[key] id: Id<T>, d: Decimal<39> } app! { A { tables: [T] } }",
        ),
        (
            "decimal scale 300",
            "#[derive(Table)] struct T { #[key] id: Id<T>, d: Decimal<300> } app! { A { tables: [T] } }",
        ),
        ("unclosed pub visibility", "pub(crate struct T {}"),
        ("unclosed app brace", "app! { A {"),
        (
            "multi type arg",
            "#[derive(Table)] struct T { #[key] id: Id<T>, p: Pair<i64, i64> } app! { A { tables: [T] } }",
        ),
        (
            "unknown Link target",
            "#[derive(Table)] struct T { #[key] id: Id<T>, l: Link<NoSuch> } app! { A { tables: [T] } }",
        ),
        (
            "link on non-Link",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[link] x: String } app! { A { tables: [T] } }",
        ),
    ];
    for (label, code) in bad_sources {
        let mut files = vec![src("src/lib.rs", code)];
        if label == "reexport cycle" {
            files.push(src("src/m.rs", "pub use self::Missing;\n"));
        }
        let res = extract_schema_from_sources(
            &files,
            if label == "dup named app" {
                Some("Dup")
            } else {
                None
            },
        );
        assert!(
            matches!(res, Err(SchemaError::InvalidSchema { .. })),
            "{label}: expected InvalidSchema, got {res:?}"
        );
    }
}

#[test]
fn write_schema_file_covers_main_rs_cfg_test_inline_mod_and_atomic_errors() {
    use std::os::unix::fs::PermissionsExt as _;

    struct RestorePerms {
        dir: PathBuf,
        mode: u32,
    }

    impl Drop for RestorePerms {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(self.mode));
        }
    }

    let crate_dir = TempDir::new("lotaki-wsf-main");
    crate_dir.write(
        "src/main.rs",
        "#[cfg(test)]\nmod tests;\nmod inline_m { pub struct Unused; }\n#[path = \"shared.rs\"]\nmod s1;\n#[path = \"shared.rs\"]\nmod s2;\napp! { MainOnly { tables: [s1::Item] } }\n",
    );
    crate_dir.write(
        "src/shared.rs",
        "#[derive(Table)] pub struct Item { #[key] pub id: Id<Item> }\n",
    );

    let out_dir = TempDir::new("lotaki-wsf-main-out");
    let out_file = out_dir.path.join("main.schema.json");
    let schema = write_schema_file(&crate_dir.path, Some("MainOnly"), &out_file).expect("main.rs");
    assert!(schema.access_file.is_none());
    assert_eq!(schema.tables.len(), 1);
    assert_no_tmp_files(&out_dir.path);

    let non_empty_dir = out_dir.path.join("blocking_dir");
    fs::create_dir_all(&non_empty_dir).expect("create blocking dir");
    fs::write(non_empty_dir.join("keep"), b"x").expect("write keep");
    let rename_err = write_schema_file(&crate_dir.path, Some("MainOnly"), &non_empty_dir);
    assert!(
        matches!(rename_err, Err(SchemaError::Io { .. })),
        "rename onto non-empty dir must fail: {rename_err:?}"
    );
    assert_no_tmp_files(&out_dir.path);

    let ro_dir = TempDir::new("lotaki-wsf-ro");
    let orig_mode = fs::metadata(&ro_dir.path)
        .expect("metadata")
        .permissions()
        .mode();
    let _restore = RestorePerms {
        dir: ro_dir.path.clone(),
        mode: orig_mode,
    };
    fs::set_permissions(&ro_dir.path, fs::Permissions::from_mode(0o555)).expect("chmod 0555");
    let ro_out = ro_dir.path.join("schema.json");
    let create_err = write_schema_file(&crate_dir.path, Some("MainOnly"), &ro_out);
    assert!(
        matches!(create_err, Err(SchemaError::Io { .. })),
        "write in read-only dir must fail: {create_err:?}"
    );
}

#[test]
fn schema_file_rejects_every_table_column_and_item_type_mismatch() {
    let base_bytes = encode_schema_file(&rich_schema()).expect("encode rich");
    let bad = || JVal::Num("0".to_owned());
    let obj = |pairs: Vec<(&str, JVal)>| {
        JVal::Obj(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    let set_first_elem_field = |t: &mut [(String, JVal)], arr_key: &str, field: &str, val: JVal| {
        let JVal::Arr(items) = &mut t.iter_mut().find(|(k, _)| k == arr_key).expect(arr_key).1
        else {
            panic!("{arr_key} must be array");
        };
        let JVal::Obj(item) = &mut items[0] else {
            panic!("{arr_key}[0] must be object");
        };
        j_set_field(item, field, val);
    };

    assert_rich_mut_err(&base_bytes, "choice variants non-array", |r| {
        j_set_field(
            r,
            "choices",
            JVal::Arr(vec![obj(vec![
                ("name", JVal::Str("st".to_owned())),
                ("variants", bad()),
            ])]),
        );
    });
    assert_rich_mut_err(&base_bytes, "root tables non-array", |r| {
        j_set_field(r, "tables", bad());
    });
    assert_rich_mut_err(&base_bytes, "table element non-object", |r| {
        j_set_field(r, "tables", JVal::Arr(vec![bad()]));
    });
    for key in [
        "columns",
        "indexes",
        "links",
        "meaning",
        "search",
        "unique_groups",
        "history",
        "is_people",
        "merge",
        "name",
        "shared",
        "ttl",
    ] {
        assert_rich_mut_err(&base_bytes, &format!("table.{key}"), |r| {
            j_mutate_rich_table(r, |t| j_set_field(t, key, bad()));
        });
    }
    assert_rich_mut_err(&base_bytes, "column element non-object", |r| {
        j_mutate_rich_table(r, |t| j_set_field(t, "columns", JVal::Arr(vec![bad()])));
    });
    for key in ["protection", "name", "never_log", "optional", "unique"] {
        assert_rich_mut_err(&base_bytes, &format!("column.{key}"), |r| {
            j_mutate_rich_table(r, |t| set_first_elem_field(t, "columns", key, bad()));
        });
    }
    for key in ["can_hide", "personal", "personal_by", "sealed"] {
        assert_rich_mut_err(&base_bytes, &format!("protection.{key}"), |r| {
            j_mutate_rich_table(r, |t| {
                let JVal::Arr(cols) = &mut t.iter_mut().find(|(k, _)| k == "columns").expect("c").1
                else {
                    panic!("columns must be array");
                };
                let JVal::Obj(col0) = &mut cols[0] else {
                    panic!("col0 must be object");
                };
                let JVal::Obj(prot) = &mut col0
                    .iter_mut()
                    .find(|(k, _)| k == "protection")
                    .expect("protection")
                    .1
                else {
                    panic!("protection must be object");
                };
                j_set_field(prot, key, bad());
            });
        });
    }
}

#[test]
fn schema_file_rejects_every_nested_entry_and_ty_field_mismatch() {
    let base_bytes = encode_schema_file(&rich_schema()).expect("encode rich");
    let bad = || JVal::Num("0".to_owned());
    let obj = |pairs: Vec<(&str, JVal)>| {
        JVal::Obj(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    let set_first_elem_field = |t: &mut [(String, JVal)], arr_key: &str, field: &str, val: JVal| {
        let JVal::Arr(items) = &mut t.iter_mut().find(|(k, _)| k == arr_key).expect(arr_key).1
        else {
            panic!("{arr_key} must be array");
        };
        let JVal::Obj(item) = &mut items[0] else {
            panic!("{arr_key}[0] must be object");
        };
        j_set_field(item, field, val);
    };

    for (arr, key, val) in [
        ("indexes", "columns", bad()),
        ("indexes", "name", bad()),
        ("indexes", "unique", bad()),
        ("links", "delete_with", bad()),
        ("links", "name", bad()),
        ("links", "source_columns", bad()),
        ("links", "target_table", bad()),
        ("meaning", "from", bad()),
        ("meaning", "name", bad()),
        ("meaning", "size", JVal::Str("bad".to_owned())),
        ("search", "columns", bad()),
        ("search", "name", bad()),
    ] {
        assert_rich_mut_err(&base_bytes, &format!("{arr}.{key}"), |r| {
            j_mutate_rich_table(r, |t| set_first_elem_field(t, arr, key, val));
        });
    }
    for (label, bad_ty) in [
        (
            "scalar scale+type non-str",
            obj(vec![
                ("kind", JVal::Str("scalar".to_owned())),
                (
                    "scalar",
                    obj(vec![("scale", JVal::Num("2".to_owned())), ("type", bad())]),
                ),
            ]),
        ),
        (
            "scalar decimal scale non-u32",
            obj(vec![
                ("kind", JVal::Str("scalar".to_owned())),
                (
                    "scalar",
                    obj(vec![
                        ("scale", JVal::Str("bad".to_owned())),
                        ("type", JVal::Str("decimal".to_owned())),
                    ]),
                ),
            ]),
        ),
        (
            "scalar type non-str",
            obj(vec![
                ("kind", JVal::Str("scalar".to_owned())),
                ("scalar", obj(vec![("type", bad())])),
            ]),
        ),
        ("ty single-key kind non-str", obj(vec![("kind", bad())])),
        (
            "ty scalar kind non-str",
            obj(vec![("kind", bad()), ("scalar", obj(Vec::new()))]),
        ),
        (
            "ty array bad scalar",
            obj(vec![
                ("kind", JVal::Str("array".to_owned())),
                ("scalar", JVal::Str("bad".to_owned())),
            ]),
        ),
        (
            "ty choice name non-str",
            obj(vec![
                ("kind", JVal::Str("choice".to_owned())),
                ("name", bad()),
            ]),
        ),
        (
            "ty named kind non-str",
            obj(vec![
                ("kind", bad()),
                ("name", JVal::Str("status".to_owned())),
            ]),
        ),
    ] {
        assert_rich_mut_err(&base_bytes, label, |r| {
            j_mutate_rich_table(r, |t| set_first_elem_field(t, "columns", "ty", bad_ty));
        });
    }
}

type ExtractErrCase = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

#[test]
fn extract_covers_remaining_lexer_parser_and_resolve_error_paths() {
    let ok = extract_schema_from_sources(
        &[src(
            "./src/lib.rs",
            "const R_UNDER: u64 = r#_raw;\n#[derive(Table)] struct T { #[key] id: Id<T> }\napp! { A { tables: [T] } }\n#[allow(dead_code)]",
        )],
        None,
    )
    .expect("curdir prefix, raw underscore ident, trailing attr");
    assert_eq!(ok.tables.len(), 1);

    let cases: &[ExtractErrCase] = &[
        ("unclosed byte string", "const B: &[u8] = b\"unclosed", &[]),
        ("unclosed inner attr", "#![allow(dead_code)", &[]),
        ("unclosed outer attr", "#[allow(dead_code)", &[]),
        ("non-ident attr path", "#[123] struct X;", &[]),
        ("unclosed attr args", "#[allow(dead_code]", &[]),
        ("unclosed use brace", "use { a", &[]),
        ("bad item in use brace", "use { 123 };", &[]),
        ("non-ident use head", "use 123;", &[]),
        ("non-ident use segment", "use a::123;", &[]),
        ("non-ident use alias", "use a as 123;", &[]),
        ("use super self at root", "use super::self;", &[]),
        (
            "non-path field type",
            "#[derive(Table)] struct T { #[key] id: Id<T>, x: 123 } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "non-path type arg",
            "#[derive(Table)] struct T { #[key] id: Id<T>, x: Option<;> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "unclosed generic angle",
            "#[derive(Table)] struct T { #[key] id: Id<T>, x: Option<String } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "unclosed tuple struct",
            "#[derive(Table)] struct Tup(Id<Tup>",
            &[],
        ),
        (
            "unclosed table struct body",
            "#[derive(Table)] struct T { #[key] id: Id<T>",
            &[],
        ),
        (
            "bad field attr",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[ x: i64 } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "bad field vis",
            "#[derive(Table)] struct T { #[key] id: Id<T>, pub(crate x: i64 } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "non-ident field name",
            "#[derive(Table)] struct T { #[key] id: Id<T>, 123: i64 } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "non-ident choice name",
            "#[derive(Choice)] enum 123 {}",
            &[],
        ),
        ("unclosed choice body", "#[derive(Choice)] enum E { A", &[]),
        ("bad variant attr", "#[derive(Choice)] enum E { #[ A }", &[]),
        (
            "non-ident variant name",
            "#[derive(Choice)] enum E { 123 }",
            &[],
        ),
        ("unclosed app parens", "app!(A { tables: [T] }", &[]),
        ("non-delim app macro", "app! 123", &[]),
        ("non-ident app name", "app! { 123 {} }", &[]),
        ("missing app body brace", "app! { A }", &[]),
        ("non-ident app field", "app! { A { 123: [] } }", &[]),
        ("missing app colon", "app! { A { tables [] } }", &[]),
        ("non-bracket app tables", "app! { A { tables: 123 } }", &[]),
        ("non-path app table", "app! { A { tables: [123] } }", &[]),
        (
            "non-path app table seg",
            "app! { A { tables: [a::123] } }",
            &[],
        ),
        (
            "non-str app access",
            "app! { A { tables: [T], access: 123 } }",
            &[],
        ),
        ("unclosed fn tail", "fn f() {", &[]),
        (
            "lex error in child mod",
            "mod bad;",
            &[("src/bad.rs", "/* unclosed")],
        ),
        ("unclosed cfg test tail", "#[cfg(test)] fn f() {", &[]),
        (
            "parse error in child mod",
            "mod bad;",
            &[("src/bad.rs", "use 123;")],
        ),
        ("unclosed inline mod", "mod inline {", &[]),
        ("parse error in inline mod", "mod inline { use 123; }", &[]),
        ("missing use semi", "use crate::foo", &[]),
        ("unclosed plain struct", "struct Plain {", &[]),
        ("unclosed plain enum", "enum Plain {", &[]),
        (
            "super link from root",
            "#[derive(Table)] struct T { #[key] id: Id<T>, l: Link<super::Foo> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "link missing parent mod",
            "#[derive(Table)] struct T { #[key] id: Id<T>, l: Link<crate::no_mod::Item> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "link missing leaf in mod",
            "mod em;\n#[derive(Table)] struct T { #[key] id: Id<T>, l: Link<crate::em::Missing> } app! { A { tables: [T] } }",
            &[("src/em.rs", "use crate::T;\n")],
        ),
    ];
    assert_extract_invalid_cases(cases);
}

fn assert_extract_invalid_cases(cases: &[ExtractErrCase]) {
    for (label, lib, extras) in cases {
        let mut files = vec![src("src/lib.rs", lib)];
        for (p, c) in *extras {
            files.push(src(p, c));
        }
        let res = extract_schema_from_sources(&files, None);
        assert!(
            matches!(res, Err(SchemaError::InvalidSchema { .. })),
            "{label}: expected InvalidSchema, got {res:?}"
        );
    }
}

#[test]
fn extract_covers_remaining_table_attr_error_paths() {
    assert_extract_invalid_cases(&[
        (
            "table history missing eq",
            "#[derive(Table)] #[table(history \"90d\")] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table history non-str",
            "#[derive(Table)] #[table(history = 123)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table ttl missing eq",
            "#[derive(Table)] #[table(ttl \"24h\")] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table ttl non-str",
            "#[derive(Table)] #[table(ttl = 123)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table unique missing parens",
            "#[derive(Table)] #[table(unique)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table unique non-ident",
            "#[derive(Table)] #[table(unique(123))] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table index missing parens",
            "#[derive(Table)] #[table(index)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table index non-ident",
            "#[derive(Table)] #[table(index(123))] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table search missing parens",
            "#[derive(Table)] #[table(search)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table search non-ident",
            "#[derive(Table)] #[table(search(123))] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table meaning missing parens",
            "#[derive(Table)] #[table(meaning)] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table meaning non-ident arg",
            "#[derive(Table)] #[table(meaning(123))] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table meaning from missing parens",
            "#[derive(Table)] #[table(meaning(from))] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table meaning from non-ident",
            "#[derive(Table)] #[table(meaning(from(123)))] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "table meaning size missing eq",
            "#[derive(Table)] #[table(meaning(size 768))] struct T { #[key] id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
    ]);
}

#[test]
fn extract_covers_remaining_field_attr_error_paths() {
    assert_extract_invalid_cases(&[
        (
            "personal non-ident arg",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[personal(123)] x: Guarded<String> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "personal missing eq",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[personal(by owner)] x: Guarded<String> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "personal non-ident owner",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[personal(by = 123)] x: Guarded<String> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "link non-ident arg",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[link(123)] l: Link<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "merge non-ident arg",
            "#[derive(Table)] struct T { #[key] id: Id<T>, #[merge(123)] x: i64 } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "vec decimal scale 39",
            "#[derive(Table)] struct T { #[key] id: Id<T>, xs: Vec<Decimal<39>> } app! { A { tables: [T] } }",
            &[],
        ),
    ]);
}

#[test]
fn write_schema_file_covers_remaining_disk_and_atomic_write_errors() {
    use std::os::unix::fs::PermissionsExt as _;

    struct RestorePerms {
        dir: PathBuf,
        mode: u32,
    }

    impl Drop for RestorePerms {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(self.mode));
        }
    }

    let out_dir = TempDir::new("lotaki-wsf-err-out");
    let out_file = out_dir.path.join("schema.json");
    for (label, lib) in [
        ("disk lex error", "/* unclosed"),
        ("disk bad attr", "#[unclosed"),
        ("disk cfg test unclosed", "#[cfg(test)] fn f() {"),
        ("disk bad vis", "pub(crate struct X {}"),
        ("disk trailing attr", "#[allow(dead_code)]"),
        ("disk non-ident mod", "mod 123;"),
        ("disk unclosed inline mod", "mod inline {"),
        ("disk unclosed fn", "fn f() {"),
        ("disk empty app", "app! { A { tables: [] } }"),
    ] {
        let crate_dir = TempDir::new("lotaki-wsf-err-crate");
        crate_dir.write("src/lib.rs", lib);
        let res = write_schema_file(&crate_dir.path, None, &out_file);
        assert!(
            matches!(res, Err(SchemaError::InvalidSchema { .. })),
            "{label}: expected InvalidSchema, got {res:?}"
        );
    }

    let valid_crate = TempDir::new("lotaki-wsf-io-crate");
    valid_crate.write(
        "src/lib.rs",
        "#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\napp! { A { tables: [T] } }\n",
    );
    let file_blocker = out_dir.write("blocker", "not a dir");
    let mkdir_err = write_schema_file(&valid_crate.path, None, &file_blocker.join("schema.json"));
    assert!(
        matches!(mkdir_err, Err(SchemaError::Io { .. })),
        "create_dir_all under regular file must fail: {mkdir_err:?}"
    );

    let wo_dir = TempDir::new("lotaki-wsf-wo");
    let orig_mode = fs::metadata(&wo_dir.path)
        .expect("metadata")
        .permissions()
        .mode();
    let _restore = RestorePerms {
        dir: wo_dir.path.clone(),
        mode: orig_mode,
    };
    fs::set_permissions(&wo_dir.path, fs::Permissions::from_mode(0o300)).expect("chmod 0300");
    let dir_open_err = write_schema_file(&valid_crate.path, None, &wo_dir.path.join("schema.json"));
    assert!(
        matches!(dir_open_err, Err(SchemaError::Io { .. })),
        "opening write-only parent dir for fsync must fail: {dir_open_err:?}"
    );
}

#[test]
fn extract_preserves_utf8_in_strings_and_path_attrs() {
    let access_sources = vec![src(
        "src/lib.rs",
        "#[derive(Table)] pub struct Real { #[key] pub id: Id<Real> }\napp! { App { tables: [Real], access: \"données/access.lotaki\" } }\n",
    )];
    let extracted = extract_schema_from_sources(&access_sources, None).expect("utf8 access path");
    assert_eq!(
        extracted.access_file.as_deref(),
        Some("données/access.lotaki")
    );

    let mod_sources = vec![
        src(
            "src/lib.rs",
            "#[path = \"café.rs\"] mod cafe;\napp! { App { tables: [cafe::Cafe] } }\n",
        ),
        src(
            "src/café.rs",
            "#[derive(Table)] pub struct Cafe { #[key] pub id: Id<Cafe> }\n",
        ),
    ];
    let mod_extracted = extract_schema_from_sources(&mod_sources, None).expect("utf8 mod path");
    assert_eq!(mod_extracted.tables.len(), 1);
    assert_eq!(mod_extracted.tables[0].name, "cafe");
}

#[test]
fn extract_lexes_escaped_backslash_char_and_byte_char_literals() {
    let char_src = r"fn trap() { let _c = '\\'; }
#[derive(Table)] pub struct Real { #[key] pub id: Id<Real> }
app! { App { tables: [Real] } }
fn tail<'a>() {}
";
    let res1 = extract_schema_from_sources(&[src("src/lib.rs", char_src)], None)
        .expect("char literal backslash");
    assert_eq!(res1.tables.len(), 1);
    assert_eq!(res1.tables[0].name, "real");

    let byte_char_src = r"fn f() { let _ = b'\\'; }
#[derive(Table)] pub struct T { #[key] pub id: Id<T> }
app! { App { tables: [T] } }
fn g<'a>() {}
";
    let res2 = extract_schema_from_sources(&[src("src/lib.rs", byte_char_src)], None)
        .expect("byte char literal backslash");
    assert_eq!(res2.tables.len(), 1);
    assert_eq!(res2.tables[0].name, "t");
}

#[test]
fn extract_prefers_explicit_module_import_over_crate_root_item() {
    let sources = vec![
        src(
            "src/lib.rs",
            "mod billing;\nmod use_site;\n#[derive(Table)] pub struct Item { #[key] pub id: Id<Item> }\napp! { App { tables: [Item, billing::BillItem, use_site::Order] } }\n",
        ),
        src(
            "src/billing.rs",
            "#[derive(Table)] pub struct BillItem { #[key] pub id: Id<BillItem> }\npub use self::BillItem as Item;\n",
        ),
        src(
            "src/use_site.rs",
            "use crate::billing::Item;\n#[derive(Table)] pub struct Order { #[key] pub id: Id<Order>, #[link] pub item: Link<Item> }\n",
        ),
    ];
    let extracted = extract_schema_from_sources(&sources, None).expect("extract import shadowing");
    let order = extracted
        .tables
        .iter()
        .find(|t| t.name == "order")
        .expect("order table");
    assert_eq!(order.links.len(), 1);
    assert_eq!(order.links[0].target_table, "bill_item");
}

#[test]
fn extract_ignores_standard_doc_and_allow_field_attributes() {
    let sources = vec![src(
        "src/lib.rs",
        "#[derive(Table)]\npub struct T {\n    #[key] pub id: Id<T>,\n    #[doc = \"hi\"] pub name: String,\n    #[allow(non_snake_case)] pub MyCol: String,\n}\napp! { App { tables: [T] } }\n",
    )];
    let extracted = extract_schema_from_sources(&sources, None).expect("standard field attrs");
    let names: Vec<&str> = extracted.tables[0]
        .columns
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, vec!["id", "name", "my_col"]);
}

#[test]
fn extract_and_write_resolve_external_child_file_in_inline_mod() {
    let lib = "mod domain { pub mod asset; }\napp! { App { tables: [domain::asset::Asset] } }\n";
    let asset = "#[derive(Table)] pub struct Asset { #[key] pub id: Id<Asset> }\n";
    let mem = extract_schema_from_sources(
        &[src("src/lib.rs", lib), src("src/domain/asset.rs", asset)],
        None,
    )
    .expect("in-memory inline mod child file");
    assert_eq!(mem.tables.len(), 1);
    assert_eq!(mem.tables[0].name, "asset");

    let crate_dir = TempDir::new("lotaki-wsf-inline-child");
    crate_dir.write("src/lib.rs", lib);
    crate_dir.write("src/domain/asset.rs", asset);
    let out_dir = TempDir::new("lotaki-wsf-inline-child-out");
    let out_file = out_dir.path.join("schema.json");
    let disk =
        write_schema_file(&crate_dir.path, None, &out_file).expect("on-disk inline mod child file");
    assert_eq!(disk.tables.len(), 1);
    assert_eq!(disk.tables[0].name, "asset");
}

#[test]
fn validate_and_extract_reject_sealed_personal_by_owner_without_app_link() {
    let mut sealed_owner = col("owner", AppColumnType::Link("person".to_owned()));
    sealed_owner.protection.sealed = true;
    let mut body = text_col("body");
    body.protection.personal = true;
    body.protection.personal_by = Some("owner".to_owned());
    assert_invalid(
        &schema(vec![
            people_table("person", vec![]),
            table("doc", vec![id_key("doc"), sealed_owner, body]),
        ]),
        "personal_by sealed owner without AppLink",
    );

    let src_code = "#[derive(Table)] #[table(people)] pub struct Person { #[key] pub id: Id<Person> }\n#[derive(Table)] pub struct Doc {\n    #[key] pub id: Id<Doc>,\n    #[sealed] pub owner: Link<Person>,\n    #[personal(by = owner)] pub body: Guarded<String>,\n}\napp! { App { tables: [Person, Doc] } }\n";
    let res = extract_schema_from_sources(&[src("src/lib.rs", src_code)], None);
    assert!(
        matches!(res, Err(SchemaError::InvalidSchema { .. })),
        "extract sealed owner without #[link] must fail: {res:?}"
    );
}

#[test]
fn write_schema_file_rejects_ambiguous_foo_rs_and_foo_mod_rs() {
    let crate_dir = TempDir::new("lotaki-wsf-ambig");
    crate_dir.write(
        "src/lib.rs",
        "mod foo;\n#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\napp! { App { tables: [T] } }\n",
    );
    crate_dir.write("src/foo.rs", "");
    crate_dir.write("src/foo/mod.rs", "");
    let out_dir = TempDir::new("lotaki-wsf-ambig-out");
    let res = write_schema_file(&crate_dir.path, None, &out_dir.path.join("schema.json"));
    assert!(
        matches!(res, Err(SchemaError::InvalidSchema { .. })),
        "ambiguous foo.rs and foo/mod.rs must fail: {res:?}"
    );
}

#[test]
fn extract_rejects_super_super_past_crate_root() {
    let sources = vec![
        src(
            "src/lib.rs",
            "mod a;\n#[derive(Table)] pub struct Root { #[key] pub id: Id<Root> }\napp! { App { tables: [Root, a::Child] } }\n",
        ),
        src(
            "src/a.rs",
            "use super::super::Root;\n#[derive(Table)] pub struct Child { #[key] pub id: Id<Child>, #[link] pub root: Link<Root> }\n",
        ),
    ];
    let res = extract_schema_from_sources(&sources, None);
    assert!(
        matches!(res, Err(SchemaError::InvalidSchema { .. })),
        "super::super from depth 1 must fail: {res:?}"
    );
}

#[test]
fn extract_rejects_duplicate_table_and_field_attributes() {
    assert_extract_invalid_cases(&[
        (
            "duplicate history attr",
            "#[derive(Table)] #[table(people, history = \"1d\", history = \"2d\")] pub struct P { #[key] pub id: Id<P> } app! { A { tables: [P] } }",
            &[],
        ),
        (
            "duplicate merge table attr",
            "#[derive(Table)] #[table(merge, merge)] pub struct T { #[key] pub id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate merge field attr",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T>, #[merge] #[merge(count)] pub c: i64 } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate personal field attr",
            "#[derive(Table)] #[table(people)] pub struct P { #[key] pub id: Id<P>, #[personal] #[personal] pub email: Guarded<String> } app! { A { tables: [P] } }",
            &[],
        ),
    ]);
}

#[test]
fn extract_normalizes_personal_by_and_unique_columns_to_snake_case() {
    let sources = vec![src(
        "src/lib.rs",
        "#[derive(Table)] #[table(people)] pub struct Person { #[key] pub id: Id<Person> }\n#[derive(Table)] #[table(unique(MyCol, OtherCol))] pub struct Doc {\n    #[key] pub id: Id<Doc>,\n    #[link] pub MyOwner: Link<Person>,\n    #[personal(by = MyOwner)] pub note: Guarded<String>,\n    pub MyCol: String,\n    pub OtherCol: String,\n}\napp! { App { tables: [Person, Doc] } }\n",
    )];
    let extracted = extract_schema_from_sources(&sources, None).expect("snake_case attr refs");
    let doc = extracted
        .tables
        .iter()
        .find(|t| t.name == "doc")
        .expect("doc table");
    assert_eq!(
        doc.unique_groups,
        vec![vec!["my_col".to_owned(), "other_col".to_owned()]]
    );
    let note = doc
        .columns
        .iter()
        .find(|c| c.name == "note")
        .expect("note column");
    assert_eq!(note.protection.personal_by.as_deref(), Some("my_owner"));
}

#[test]
fn validate_rejects_dot_and_backslash_access_file_paths() {
    for bad_path in [
        ".",
        "./",
        "..\\access.lotaki",
        "a\\..\\access.lotaki",
        "C:\\access.lotaki",
    ] {
        let mut s = simple_schema();
        s.access_file = Some(bad_path.to_owned());
        assert_invalid(&s, &format!("bad access_file {bad_path:?}"));
    }
}

#[test]
fn validate_rejects_shared_table_and_empty_spec_names() {
    let mut shared = simple_schema();
    shared.tables[0].shared = true;
    assert_invalid(&shared, "AppTable.shared = true");

    let mut empty_search = simple_schema();
    empty_search.tables[0].search.push(NamedSpec {
        name: Some(String::new()),
        columns: vec!["title".to_owned()],
    });
    assert_invalid(&empty_search, "NamedSpec empty name");

    let mut empty_meaning = simple_schema();
    empty_meaning.tables[0].meaning.push(MeaningSpec {
        name: Some(String::new()),
        from: vec!["title".to_owned()],
        size: 768,
    });
    assert_invalid(&empty_meaning, "MeaningSpec empty name");
}

#[test]
fn extract_rejects_single_segment_unresolved_reexport_alias() {
    let sources = vec![src(
        "src/lib.rs",
        "mod m {\n    use Missing as Alias;\n    #[derive(Table)] pub struct T { #[key] pub id: Id<T>, #[link] pub x: Link<Alias> }\n}\napp! { A { tables: [m::T] } }\n",
    )];
    let res = extract_schema_from_sources(&sources, None);
    assert!(
        matches!(res, Err(SchemaError::InvalidSchema { .. })),
        "single-segment unresolved reexport alias must fail: {res:?}"
    );
}

#[test]
fn extract_lexes_hex_and_unicode_char_escapes() {
    let code = "fn f() { let _a = '\\x41'; let _b = '\\u{41}'; }\n#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\napp! { A { tables: [T] } }\n";
    let extracted = extract_schema_from_sources(&[src("src/lib.rs", code)], None)
        .expect("hex and unicode char escapes");
    assert_eq!(extracted.tables.len(), 1);
    assert_eq!(extracted.tables[0].name, "t");
}

#[test]
fn extract_rejects_remaining_duplicate_table_and_field_attributes() {
    assert_extract_invalid_cases(&[
        (
            "duplicate people attr",
            "#[derive(Table)] #[table(people, people)] pub struct P { #[key] pub id: Id<P> } app! { A { tables: [P] } }",
            &[],
        ),
        (
            "duplicate ttl attr",
            "#[derive(Table)] #[table(ttl = \"1h\", ttl = \"2h\")] pub struct T { #[key] pub id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate key attr",
            "#[derive(Table)] pub struct T { #[key] #[key] pub id: Id<T> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate unique attr",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T>, #[unique] #[unique] pub name: String } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate sealed attr",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T>, #[sealed] #[sealed] pub secret: String } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate can_hide attr",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T>, #[can_hide] #[can_hide] pub secret: Guarded<String> } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate never_log attr",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T>, #[never_log] #[never_log] pub secret: String } app! { A { tables: [T] } }",
            &[],
        ),
        (
            "duplicate link attr",
            "#[derive(Table)] pub struct P { #[key] pub id: Id<P> }\n#[derive(Table)] pub struct T { #[key] pub id: Id<T>, #[link] #[link(delete_with)] pub p: Link<P> }\napp! { A { tables: [P, T] } }",
            &[],
        ),
    ]);
}

#[test]
fn write_schema_file_propagates_error_from_inline_mod_child() {
    let crate_dir = TempDir::new("lotaki-wsf-inline-err");
    crate_dir.write(
        "src/lib.rs",
        "mod domain { pub mod missing; }\napp! { App { tables: [domain::missing::Item] } }\n",
    );
    let out_dir = TempDir::new("lotaki-wsf-inline-err-out");
    let res = write_schema_file(&crate_dir.path, None, &out_dir.path.join("schema.json"));
    assert!(
        matches!(res, Err(SchemaError::Io { .. })),
        "missing external child inside inline mod must fail: {res:?}"
    );
}

#[track_caller]
fn assert_extract_err_msg(sources: &[SourceFile], want: &str, label: &str) {
    match extract_schema_from_sources(sources, None) {
        Err(SchemaError::InvalidSchema { message, .. }) => {
            assert_eq!(message, want, "{label}: unexpected message");
        }
        other => panic!("{label}: expected InvalidSchema({want:?}), got {other:?}"),
    }
}

#[test]
fn validate_rejects_partial_link_and_id_type_matches() {
    let tgt_id = table("tgt", vec![id_key("tgt")]);
    let tgt_int = table("tgt_int", vec![key_col("id", scalar(ScalarType::Int))]);
    let other = table("other", vec![id_key("other")]);

    let mut src_int_to_id = table("src", vec![id_key("src"), int_col("k")]);
    src_int_to_id
        .links
        .push(link_def("l", "tgt", &["k"], false));
    assert_invalid(
        &schema(vec![tgt_id.clone(), src_int_to_id]),
        "Int source linked to Id(tgt) key",
    );

    let mut src_link_to_int = table(
        "src",
        vec![
            id_key("src"),
            col("k", AppColumnType::Link("tgt_int".to_owned())),
        ],
    );
    src_link_to_int
        .links
        .push(link_def("l", "tgt_int", &["k"], false));
    assert_invalid(
        &schema(vec![tgt_int, src_link_to_int]),
        "Link(tgt_int) source linked to Int key",
    );

    let mut src_wrong_link = table(
        "src",
        vec![
            id_key("src"),
            col("k", AppColumnType::Link("other".to_owned())),
        ],
    );
    src_wrong_link
        .links
        .push(link_def("l", "tgt", &["k"], false));
    assert_invalid(
        &schema(vec![tgt_id, other, src_wrong_link]),
        "Link(other) source linked to Id(tgt) key",
    );
}

#[test]
fn schema_file_leaves_ascii_space_unescaped_and_rejects_bad_object_keys() {
    let mut s = simple_schema();
    s.tables[0].history = Some("a b\x1f".to_owned());
    let encoded = encode_schema_file(&s).expect("encode space and 0x1f");
    let encoded_str = std::str::from_utf8(&encoded).expect("utf8");
    assert!(
        encoded_str.contains("a b"),
        "space must stay literal: {encoded_str}"
    );
    assert!(
        !encoded_str.contains("\\u0020"),
        "space must not be hex-escaped: {encoded_str}"
    );
    assert!(
        encoded_str.contains("\\u001f"),
        "0x1f must be hex-escaped: {encoded_str}"
    );
    assert_eq!(decode_schema_file(&encoded).expect("decode"), s);

    let base_bytes = encode_schema_file(&rich_schema()).expect("encode rich");
    let obj = |pairs: Vec<(&str, JVal)>| {
        JVal::Obj(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    for (label, bad_ty) in [
        (
            "scalar wrong first key with decimal",
            obj(vec![
                ("kind", JVal::Str("scalar".to_owned())),
                (
                    "scalar",
                    obj(vec![
                        ("bad", JVal::Num("2".to_owned())),
                        ("type", JVal::Str("decimal".to_owned())),
                    ]),
                ),
            ]),
        ),
        (
            "scalar wrong second key with scale",
            obj(vec![
                ("kind", JVal::Str("scalar".to_owned())),
                (
                    "scalar",
                    obj(vec![
                        ("scale", JVal::Num("2".to_owned())),
                        ("zz", JVal::Str("decimal".to_owned())),
                    ]),
                ),
            ]),
        ),
        (
            "scalar single wrong key with int",
            obj(vec![
                ("kind", JVal::Str("scalar".to_owned())),
                ("scalar", obj(vec![("foo", JVal::Str("int".to_owned()))])),
            ]),
        ),
        (
            "col type single wrong key with json",
            obj(vec![("foo", JVal::Str("json".to_owned()))]),
        ),
        (
            "col type wrong first key with name",
            obj(vec![
                ("bad", JVal::Str("id".to_owned())),
                ("name", JVal::Str("rich".to_owned())),
            ]),
        ),
        (
            "col type wrong second key with kind",
            obj(vec![
                ("kind", JVal::Str("id".to_owned())),
                ("zz", JVal::Str("rich".to_owned())),
            ]),
        ),
    ] {
        assert_rich_mut_err(&base_bytes, label, |root| {
            j_mutate_rich_table(root, |rich| {
                let JVal::Arr(cols) = &mut rich
                    .iter_mut()
                    .find(|(k, _)| k == "columns")
                    .expect("columns")
                    .1
                else {
                    panic!("columns must be array");
                };
                let JVal::Obj(col0) = &mut cols[0] else {
                    panic!("col0 must be object");
                };
                j_set_field(col0, "ty", bad_ty);
            });
        });
    }
}

#[test]
fn extract_kills_lexer_parser_and_resolve_mutants() {
    match extract_schema_from_sources(&[src("src/lib.rs", "\n    /*")], None) {
        Err(SchemaError::InvalidSchema {
            file,
            line,
            column,
            message,
        }) => {
            assert_eq!(file.as_deref(), Some("src/lib.rs"));
            assert_eq!(line, Some(2));
            assert_eq!(column, Some(7));
            assert_eq!(message, "unterminated block comment");
        }
        other => panic!("expected unterminated block comment at 2:8, got {other:?}"),
    }

    assert_extract_err_msg(
        &[src(
            "src/lib.rs",
            "/* outer /* inner */\n#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\napp! { A { tables: [T] } }\n",
        )],
        "unterminated block comment",
        "unterminated nested block comment before valid code",
    );

    let rich = extract_schema_from_sources(
        &[
            src(
                "src/lib.rs",
                r###"
// unclosed " quote
/* outer /* inner */ */
fn f() {
    foo!(r#"hi"##);
    let _ = '\"';
    let _ = match 'x' { '\''|'"' => 1, _ => 0 };
    'a: loop { break 'a}
    let _ = 1 / 2;
}
other_macro! { x }
#[doc = "hi"]
mod ext;
#[cfg(not(test))]
mod real_a {
    #[derive(Table)] pub struct RealA { #[key] pub id: Id<RealA> }
}
#[cfg(unix)]
mod real_b {
    #[derive(Table)] pub struct RealB { #[key] pub id: Id<RealB> }
}
mod ref_site {
    use crate::ext::self;
    #[derive(Table)]
    pub struct RefT {
        #[key] pub id: Id<RefT>,
        #[link] pub e: Link<ext::ExtT>,
        pub r#_raw: String,
        pub br: String,
        pub d38: Decimal<38>,
    }
}
app! {
    App {
        tables: [ext::ExtT, real_a::RealA, real_b::RealB, ref_site::RefT],
        access: r#"access.lotaki"#,
    }
}
"###,
            ),
            src(
                "src/ext.rs",
                "#[derive(Table)] pub struct ExtT { #[key] pub id: Id<ExtT> }\n",
            ),
        ],
        None,
    )
    .expect("rich lexer/parser/resolve fixture");
    assert_eq!(rich.access_file.as_deref(), Some("access.lotaki"));
    assert_eq!(rich.tables.len(), 4);
    let ref_t = rich
        .tables
        .iter()
        .find(|t| t.name == "ref_t")
        .expect("ref_t");
    assert!(ref_t.columns.iter().any(|c| c.name == "_raw"));
    assert!(ref_t.columns.iter().any(|c| c.name == "br"));
    assert!(
        ref_t
            .columns
            .iter()
            .any(|c| c.name == "d38" && c.ty == scalar(ScalarType::Decimal { scale: 38 }))
    );

    let div_same_line = extract_schema_from_sources(
        &[src(
            "src/lib.rs",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\nfn f() { let _ = 1 / 2; } app! { A { tables: [T] } }\n",
        )],
        None,
    )
    .expect("division on same line as app!");
    assert_eq!(div_same_line.tables.len(), 1);
}

#[test]
fn extract_kills_parser_resolve_and_dangling_entry_mutants() {
    assert_extract_err_msg(
        &[src(
            "src/lib.rs",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T>, pub x; String } app! { A { tables: [T] } }",
        )],
        "expected ':'",
        "expect_punct mismatch message",
    );
    assert_extract_err_msg(
        &[src(
            "src/lib.rs",
            "#[derive(Debug:x Table)] pub struct Fake { #[key] pub id: Id<Fake> } app! { A { tables: [Fake] } }",
        )],
        "app! references unknown table",
        "malformed single-colon derive path",
    );
    assert_extract_err_msg(
        &[
            src(
                "src/lib.rs",
                "mod m;\nuse crate::m:x Real;\napp! { A { tables: [Real] } }\n",
            ),
            src(
                "src/m.rs",
                "#[derive(Table)] pub struct Real { #[key] pub id: Id<Real> }\n",
            ),
        ],
        "expected ';'",
        "malformed single-colon use path",
    );
    for (label, def) in [
        ("tuple", "#[derive(Choice)] enum E { A(i64) }"),
        ("struct", "#[derive(Choice)] enum E { A { x: i64 } }"),
        ("discriminant", "#[derive(Choice)] enum E { A = 1 }"),
    ] {
        let code = format!(
            "{def}\n#[derive(Table)] struct T {{ #[key] id: Id<T>, e: E }}\napp! {{ A {{ tables: [T] }} }}\n"
        );
        assert_extract_err_msg(
            &[src("src/lib.rs", &code)],
            "Choice enum variants must be unit variants without discriminants",
            label,
        );
    }
    assert_extract_err_msg(
        &[src("src/lib.rs", "app! { Empty { tables: [] } }")],
        "app! tables list must be non-empty",
        "empty app tables list message",
    );
    assert_extract_err_msg(
        &[
            src(
                "src/lib.rs",
                "mod m;\nuse crate::m::Bar as Foo;\napp! { A { tables: [crate::Foo] } }\n",
            ),
            src(
                "src/m.rs",
                "#[derive(Table)] pub struct Bar { #[key] pub id: Id<Bar> }\n",
            ),
        ],
        "app! references unknown table",
        "root import alias not followed via crate::",
    );
    assert_extract_err_msg(
        &[src(
            "src/lib.rs",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T>, pub d: Decimal<39>, pub bad: i32 } app! { A { tables: [T] } }",
        )],
        "decimal scale exceeds 38",
        "decimal scale 39 rejected before later bad field",
    );

    let dangling_with_main = TempDir::new("lotaki-wsf-dangling-with-main");
    let missing_target = TempDir::new("lotaki-wsf-missing-target");
    dangling_with_main.write(
        "src/main.rs",
        "#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\napp! { A { tables: [T] } }\n",
    );
    symlink(
        missing_target.path.join("does_not_exist.rs"),
        dangling_with_main.path.join("src/lib.rs"),
    )
    .expect("dangling lib.rs symlink");
    let out_dir = TempDir::new("lotaki-wsf-dangling-with-main-out");
    let res = write_schema_file(
        &dangling_with_main.path,
        None,
        &out_dir.path.join("schema.json"),
    );
    assert!(
        matches!(res, Err(SchemaError::Io { .. })),
        "dangling src/lib.rs must take precedence over src/main.rs: {res:?}"
    );
}

#[test]
fn decode_rejects_wrong_single_key_json_on_plain_column() {
    let base_bytes = encode_schema_file(&rich_schema()).expect("encode rich");
    assert_rich_mut_err(
        &base_bytes,
        "non-key non-unique col type single wrong key with json",
        |root| {
            j_mutate_rich_table(root, |rich| {
                let JVal::Arr(cols) = &mut rich
                    .iter_mut()
                    .find(|(k, _)| k == "columns")
                    .expect("columns")
                    .1
                else {
                    panic!("columns must be array");
                };
                let json_col = cols
                    .iter_mut()
                    .find_map(|entry| {
                        let JVal::Obj(fields) = entry else {
                            return None;
                        };
                        let is_json = fields.iter().any(|(k, v)| {
                            k == "name" && matches!(v, JVal::Str(s) if s == "c_json")
                        });
                        is_json.then_some(fields)
                    })
                    .expect("c_json column");
                j_set_field(
                    json_col,
                    "ty",
                    JVal::Obj(vec![("foo".to_owned(), JVal::Str("json".to_owned()))]),
                );
            });
        },
    );
}

#[test]
fn extract_kills_final_five_lexer_and_use_self_mutants() {
    let raw_extra_hash = extract_schema_from_sources(
        &[src(
            "src/lib.rs",
            "#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\nfn f() { foo!(r#\"hi\"##); }\napp! { A { tables: [T] } }\n",
        )],
        None,
    )
    .expect("raw string followed by extra hash");
    assert_eq!(raw_extra_hash.tables.len(), 1);

    let escaped_quote_char = extract_schema_from_sources(
        &[src(
            "src/lib.rs",
            "const C: char = '\\\"';\n#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\napp! { A { tables: [T] } }\nfn g<'a>() {}\n",
        )],
        None,
    )
    .expect("escaped double-quote char literal without trailing quote");
    assert_eq!(escaped_quote_char.tables.len(), 1);

    let mod_semi_comment = extract_schema_from_sources(
        &[
            src(
                "src/lib.rs",
                "#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\npub mod s;//comment\napp! { A { tables: [T] } }\n",
            ),
            src("src/s.rs", ""),
        ],
        None,
    )
    .expect("module semicolon immediately followed by line comment");
    assert_eq!(mod_semi_comment.tables.len(), 1);

    let line_comment_quote = extract_schema_from_sources(
        &[src(
            "src/lib.rs",
            "// unclosed \"\n#[derive(Table)] pub struct T { #[key] pub id: Id<T> }\napp! { A { tables: [T] } }\n",
        )],
        None,
    )
    .expect("line comment containing unclosed quote");
    assert_eq!(line_comment_quote.tables.len(), 1);

    let use_self_nested = extract_schema_from_sources(
        &[src(
            "src/lib.rs",
            "mod outer { pub mod ext { #[derive(Table)] pub struct ExtT { #[key] pub id: Id<ExtT> } } }\nmod ref_site { use crate::outer::ext::self; #[derive(Table)] pub struct RefT { #[key] pub id: Id<RefT>, #[link] pub e: Link<ext::ExtT> } }\napp! { A { tables: [outer::ext::ExtT, ref_site::RefT] } }\n",
        )],
        None,
    )
    .expect("nested use crate::outer::ext::self");
    let ref_t = use_self_nested
        .tables
        .iter()
        .find(|t| t.name == "ref_t")
        .expect("ref_t");
    assert_eq!(ref_t.links[0].target_table, "ext_t");
}
