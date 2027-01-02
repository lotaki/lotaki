//! Integration tests for `check_rust_access_lotaki` closed allowlist rules.

use lotaki_schema::{SchemaError, check_rust_access_lotaki};

#[track_caller]
fn assert_ok(source: &str, label: &str) {
    let res = check_rust_access_lotaki(source);
    assert!(
        res.is_ok(),
        "{label}: expected Ok, got {res:?}\nsource:\n{source}"
    );
}

#[track_caller]
fn assert_drift(source: &str, label: &str) -> (u32, u32) {
    match check_rust_access_lotaki(source) {
        Err(SchemaError::AccessRuleDrift { line, column, .. }) => {
            assert!(line >= 1, "{label}: expected 1-based line, got {line}");
            assert!(
                column >= 1,
                "{label}: expected 1-based column, got {column}"
            );
            (line, column)
        }
        other => panic!("{label}: expected AccessRuleDrift, got {other:?}\nsource:\n{source}"),
    }
}

#[test]
fn accepts_empty_and_comment_only_files() {
    assert_ok("", "empty file");
    assert_ok("   \n\t\n  \n", "whitespace only");
    assert_ok(
        "// only comments\n// choice status { open, done }\n// email: string\n",
        "comments only",
    );
}

#[test]
fn accepts_all_twelve_table_rule_forms_in_table_and_shared_table() {
    let rules = [
        "belongs to site",
        "belongs to folder as parent, team as owner",
        "share owner > editor > viewer with person, team, service, link",
        "viewer also from parent",
        "editor also from parent as viewer",
        "owner can hand on",
        "allow read when can(read)",
        "allow read, insert when member",
        "allow update of status, note when can(\"payment.approve\")",
        "allow update when editor",
        "require purpose == \"treatment\" except support, services",
        "require set status \"paid\" when amount > 100",
        "require set status \"paid\" approved by 2 with \"payment.approve\" within 7 days when amount > 10000 except services",
        "require set status approved by 1 with \"a.b\" when x == 1",
        "limit 200 different patient per person per day except services",
        "limit 50 different patient via p per login per hour",
        "limit one side of competitor_group for 365 days except support",
        "limit one side of competitor_group",
        "level secret",
        "level from clearance",
        "salary level secret",
        "label medical, legal",
        "label from tags",
        "notes label medical, legal",
        "show card_number as last(4) unless can(\"customer.card\")",
        "show email as domain when guest",
        "show dob as year unless support",
        "show name as first(2) unless member",
        "show salary as hidden when not can(read)",
        "region opens with \"customer.move\"",
        "amount opens freely",
        "status opens with asset.approve",
        "never limit",
    ];

    for kind in ["table", "shared table"] {
        for rule in rules {
            let src = format!("{kind} item {{\n  {rule}\n}}\n");
            assert_ok(&src, &format!("{kind}: {rule}"));
        }
        let combined = format!("{kind} item {{\n  {}\n}}\n", rules.join("\n  "));
        assert_ok(&combined, &format!("{kind}: all rules combined"));
    }
}

#[test]
fn accepts_full_spec_access_example_with_rules_may_use() {
    let example = r#"
levels public < internal < secret
labels medical, legal
never together "payment.enter", "payment.approve"
rules may use normalize, score

table folder {
  belongs to folder as parent
  share owner > editor > viewer with person, team, link
  viewer also from parent
  editor also from parent
  owner  also from parent

  allow read    when can(read) or viewer
  allow insert  when can(insert) or editor
  allow update  when can(update) or editor
  allow delete  when owner
}

table patient_note {
  belongs to patient
  level secret
  label medical

  allow read   when can(read)
  allow insert when can(insert)

  require purpose == "treatment" or (has patient.consent where it.kind == purpose)
  require login.second_factor within 15 minutes   except services
  limit 200 different patient per person per day  except services
}

table payment {
  allow read, insert when can(insert)
  allow update of status when can("payment.approve") or can(insert)

  require set status "paid" approved by 2 with "payment.approve" within 7 days
          when amount > 10000 or sum(amount, same supplier, by paid_at, 7 days where status == "paid") > 10000
}

table customer {
  allow read when can(read)
  show card_number as last(4) unless can("customer.card")
  limit one side of competitor_group for 365 days
  region opens with "customer.move"
}

role clerk   { payment.insert, customer.read }
role lead    includes clerk {
  "payment.approve"
  may give clerk, membership of night_shift
}
role doctor  { patient_note.read; cleared to secret; cleared for medical }
role on_call includes doctor { emergency for 60 minutes past limits }
never lent "payment.approve"
fact shift string

total salary_by_department from employee by department counting person at least 10 {
  people  = count()
  average = avg(salary)
}
"#;
    assert_ok(example, "full spec/access.md example");
}

#[test]
fn accepts_semicolons_single_line_blocks_and_continuations() {
    assert_ok(
        "role doctor { patient_note.read; cleared to secret; cleared for medical; }",
        "semicolons in role block",
    );
    assert_ok(
        "table asset { allow read when can(read); allow insert when member }",
        "single-line table block with semicolon",
    );
    assert_ok(
        "shared table cfg { allow read when can(read); allow update when editor; }",
        "single-line shared table block with semicolon",
    );

    let open_paren = "table asset {\n  allow read when (\n    can(read)\n    or viewer\n  )\n}\n";
    assert_ok(open_paren, "continuation via open paren");

    let trailing_comma = "table asset {\n  allow read,\n    insert when member\n}\n";
    assert_ok(trailing_comma, "continuation via trailing comma");

    let continuations = [
        "table asset {\n  allow read when can(read)\n  and viewer\n}\n",
        "table asset {\n  allow read when can(read)\n  or editor\n}\n",
        "table asset {\n  require set status \"paid\"\n  when amount > 100\n}\n",
        "table asset {\n  show card_number as last(4)\n  unless can(\"customer.card\")\n}\n",
        "table asset {\n  require purpose == \"treatment\"\n  except support, services\n}\n",
        "table asset {\n  require set status \"paid\"\n  approved by 2 with \"payment.approve\"\n}\n",
        "table asset {\n  require set status \"paid\" approved by 2 with \"payment.approve\"\n  within 7 days\n}\n",
    ];
    for (idx, src) in continuations.iter().enumerate() {
        assert_ok(src, &format!("keyword continuation {idx}"));
    }

    // Spec line-81 exception: column rules whose name happens to be a continuation keyword.
    let exceptions = [
        "table asset {\n  allow read when can(read)\nand level secret\n}\n",
        "table asset {\n  allow read when can(read)\nor label medical\n}\n",
        "table asset {\n  allow read when can(read)\nwhen opens freely\n}\n",
        "table asset {\n  allow read when can(read)\nand opens with \"asset.move\"\n}\n",
        "table asset {\n  allow read when can(read)\nand level secret\n  allow insert when member\n}\n",
        "table asset {\n  allow read when can(read)\nand level < 5\n}\n",
    ];
    for (idx, src) in exceptions.iter().enumerate() {
        assert_ok(src, &format!("line-81 exception/continuation {idx}"));
    }
}

#[test]
fn accepts_plugin_blocks_and_rejects_tabs_in_indented_blocks() {
    let valid_plugins = [
        "agent triage:\n  model = \"x\"\n  tools:\n    search\n",
        "agent triage {\n  model = \"x\"\n  tools {\n    search\n  }\n}\n",
        "models {\n  fast = \"local\"\n}\n",
        "tool search:\n  description = \"finds rows\"\n",
        "agent triage:\n  model = \"x\"\n\ntable asset {\n  allow read when member\n}\n",
    ];
    for (idx, src) in valid_plugins.iter().enumerate() {
        assert_ok(src, &format!("valid plugin block {idx}"));
    }

    assert_drift("agent triage:\n\tmodel = \"x\"\n", "leading tab indent");
    assert_drift(
        "agent triage:\n  \tmodel = \"x\"\n",
        "mixed space-tab indent",
    );
    assert_drift("agent triage:\nnext_line\n", "unindented plugin body");
    assert_drift("agent triage:\n", "empty indented plugin block");
    assert_drift(
        "agent triage:\n  model = \"x\"\n  tools:\n\tsearch\n",
        "tab inside nested indented plugin block",
    );
    assert_drift(
        "\tagent triage:\n  model = \"x\"\n",
        "tab on plugin header line",
    );
    assert_drift(
        "agent triage { model = \"x\"",
        "unclosed brace in plugin block",
    );
    assert_ok(
        "agent triage:\n  model = \"x\"\n  tools:\n    search:\n      limit = 5\n  next = \"y\"\n",
        "spaces-only deeply nested plugin block",
    );
    assert_ok(
        "agent triage {\n  tools {\n    nested {\n      k = \"v\"\n    }\n  }\n}\n",
        "nested brace plugin block",
    );
}

#[test]
fn handles_comments_and_strings_properly() {
    let src = r#"
// choice x { a }
// email: string
// people
// } ;
table asset {
  // email: string
  allow read when note == "a:b;c{d}e//f\"g" // people } ;
  // comment between rule and continuation
  and viewer
  allow update when can(update)
  // comment before line-81 exception
  and level secret
  ;
  allow insert when member;;
  require purpose == "check // not comment"
}
"#;
    assert_ok(src, "comments and strings with special chars");

    assert_drift(
        "table asset {\n  allow read when note == \"unclosed\n}\n",
        "unclosed string literal",
    );
}

#[test]
fn rejects_top_level_drift_and_malformed_syntax() {
    let cases = [
        ("choice status { open, done }", "top-level choice brace"),
        ("choice status:", "top-level choice colon"),
        ("choices status { open, done }", "typoed choices header"),
        (
            "tables asset { allow read when member }",
            "typoed tables header",
        ),
        (
            "table asset:\n  allow read when member\n",
            "colon form for table",
        ),
        (
            "shared table asset:\n  allow read when member\n",
            "colon form for shared table",
        ),
        (
            "table { allow read when member }",
            "table header missing name",
        ),
        (
            "table 123 { allow read when member }",
            "table header non-word name",
        ),
        (
            "shared asset { allow read when member }",
            "shared header missing table keyword",
        ),
        ("role clerk:\n  asset.read\n", "colon form for role"),
        (
            "total t from x by y counting z:\n  c = count()\n",
            "colon form for total",
        ),
        ("email: string", "bare top-level column"),
        ("123", "non-word top-level integer"),
        ("\"orphan\"", "non-word top-level string"),
        (
            "table asset {\n  allow read when member\n",
            "unclosed brace",
        ),
        ("}", "stray closing brace"),
        (
            "table asset {\n  allow read when (can(read)\n}\n",
            "unclosed paren",
        ),
        ("role clerk {\n  asset.read\n", "unclosed role brace"),
        ("role { asset.read }", "role missing name"),
        ("role clerk extra { asset.read }", "role bad third word"),
        ("levels", "empty levels"),
        ("levels a <", "trailing separator in levels"),
        ("labels", "empty labels"),
        ("labels a,", "trailing separator in labels"),
        ("never together \"a.read\"", "incomplete never together"),
        ("never lent", "empty never lent"),
        ("never lent \"a.b\",", "trailing separator in never lent"),
        ("never allow \"a.b\"", "unknown never verb"),
        ("fact shift", "fact missing type"),
        ("rules may use", "empty rules may use"),
        ("rules may use a,", "trailing separator in rules may use"),
    ];
    for (src, label) in cases {
        assert_drift(src, label);
    }

    assert_ok(
        "never together approve, enter\n",
        "never together with bare words",
    );
    assert_ok(
        "never together \"a.b\", enter\n",
        "never together with quoted and bare word",
    );

    let (line, col) = assert_drift(
        "// ok\n\nchoice status { open, done }\n",
        "line and column reporting",
    );
    assert_eq!(line, 3);
    assert!(col >= 1);
}

#[test]
fn rejects_malformed_total_headers_and_bodies() {
    let cases = [
        (
            "total 123 from x by y counting z { c = count() }",
            "total non-word name",
        ),
        (
            "total t x by y counting z { c = count() }",
            "total missing from",
        ),
        (
            "total t from 123 by y counting z { c = count() }",
            "total non-word source",
        ),
        (
            "total t from x y counting z { c = count() }",
            "total missing by",
        ),
        (
            "total t from x by 123 counting z { c = count() }",
            "total bad by list",
        ),
        (
            "total t from x by y { c = count() }",
            "total missing counting",
        ),
        (
            "total t from x by y counting 123 { c = count() }",
            "total non-word counting target",
        ),
        (
            "total t from x by y counting z at most 10 { c = count() }",
            "total at without least",
        ),
        (
            "total t from x by y counting z at least ten { c = count() }",
            "total at least non-int",
        ),
        ("total t from x by y counting z", "total missing body"),
        ("total t from x by y counting z {", "total unclosed body"),
    ];
    for (src, label) in cases {
        assert_drift(src, label);
    }
}

#[test]
fn rejects_schema_drift_and_bad_rules_inside_table_and_shared_table() {
    let bad_lines = [
        "people",
        "merge",
        "merge(count)",
        "history = 90 days",
        "ttl = 24 hours",
        "id: id key",
        "email: string? unique personal",
        "total: decimal(2) = `price * count`",
        "key(source, at)",
        "unique(site, title)",
        "index(site, status)",
        "search(title)",
        "meaning(from(title), size = 768)",
        "never_log",
        "check(views >= 0)",
        "delete_with",
        "status = \"open\"",
        "123",
        "\"foo\" level secret",
        "allow",
        "allow fly when member",
        "allow read",
        "allow when member",
        "allow update of 123 when member",
        "allow read of col when member",
        "allow read, update of col when member",
        "allow read when",
        "require",
        "require status = \"paid\"",
        "require check(views >= 0)",
        "require set",
        "require set status approved",
        "require set status approved by two with \"a.b\"",
        "require set status approved by 2 \"a.b\"",
        "require set status approved by 2 with 123",
        "require set status approved by 2 with \"a.b\" within soon",
        "require set status \"paid\" approved by 1 with \"a.b\" except admins",
        "require set status \"paid\" approved by 1 with \"a.b\" except support,",
        "require set status \"paid\" when",
        "require except members",
        "share owner >",
        "share owner >, with person",
        "share owner > editor with nobody",
        "limit 10 things per person per day",
        "limit 10 different patient via 123 per person per day",
        "limit 10 different patient person per day",
        "limit 10 different patient per admin per day",
        "limit 10 different patient per person day",
        "limit 10 different patient per person per week",
        "limit 10 different patient per person per day except admins",
        "limit 10 different patient per person per day except support,",
        "limit one side competitor_group",
        "limit one side of competitor_group for soon",
        "show 123 as hidden unless member",
        "show x as middle(2) unless member",
        "show x as hidden",
        "x opens now",
        "never stop",
        "belongs to",
        "belongs to a,",
        "belongs to folder as 123",
        "level",
        "label",
    ];
    for kind in ["table", "shared table"] {
        for bad in bad_lines {
            let src = format!("{kind} asset {{\n  allow read when member\n  {bad}\n}}\n");
            let (line, col) = assert_drift(&src, &format!("{kind}: {bad}"));
            assert_eq!(line, 3, "{kind}: {bad} should report line 3");
            assert!(col >= 1, "{kind}: {bad} should report 1-based column");
        }
    }
}

#[test]
fn rejects_trailing_tokens_after_closing_brace_and_allows_comment() {
    let trailing = [
        (
            "table asset { allow read when member } email: string",
            "table trailing column",
        ),
        (
            "table asset { allow read when member } choice s { a }",
            "table trailing choice",
        ),
        (
            "role r { asset.read } email: string",
            "role trailing column",
        ),
        (
            "total t from e by d counting p { c = count() } choice s { a }",
            "total trailing choice",
        ),
        ("agent a { x = 1 } choice s { a }", "plugin trailing choice"),
        ("agent a { x = 1 } garbage", "plugin trailing garbage"),
    ];
    for (src, label) in trailing {
        assert_drift(src, label);
    }

    assert_ok(
        "table asset { allow read when member } // ok",
        "trailing comment after closing brace",
    );
}

#[test]
fn accepts_lambda_arrow_in_require_condition() {
    let src = "table asset {\n  allow read when true\n  require not some(data.flags, x => x == \"blocked\")\n}\n";
    assert_ok(src, "DTL lambda arrow => in require");
}

#[test]
fn rejects_bare_assign_and_stray_colon_in_rule_conditions() {
    let cases = [
        (
            "table asset {\n  allow read when history = 90 days\n}\n",
            "allow bare assign",
        ),
        (
            "table asset {\n  allow read when total: decimal(2) = \"x\"\n}\n",
            "allow colon and bare assign",
        ),
        (
            "table asset {\n  show x as hidden when a = 1\n}\n",
            "show bare assign",
        ),
        (
            "table asset {\n  allow read when email: string\n}\n",
            "allow stray colon",
        ),
        (
            "table asset {\n  allow read when (\n    email: string\n  )\n}\n",
            "allow parenthesized stray colon",
        ),
        (
            "table asset {\n  allow read when member\n  and email: string\n}\n",
            "allow continued stray colon",
        ),
        (
            "table asset {\n  require email: string\n}\n",
            "require stray colon",
        ),
    ];
    for (src, label) in cases {
        assert_drift(src, label);
    }

    assert_ok(
        "table asset {\n  allow read when msg == \"a: b\"\n}\n",
        "colon inside quoted string",
    );
}

#[test]
fn rejects_multiline_paren_semi_negative_brackets_and_comma_across_semi() {
    let cases = [
        (
            "table asset {\n  allow read when (\n    a == 1; b == 2\n  )\n}\n",
            "multi-line paren semicolon",
        ),
        (
            "table asset {\n  allow read when (\n    a == 1; email: string\n  )\n}\n",
            "multi-line paren semicolon with colon drift",
        ),
        (
            "table asset {\n  allow read when a == 1)\n  allow insert when (\n}\n",
            "negative open brackets across rules",
        ),
        (
            "table asset {\n  allow read, ; insert when member\n}\n",
            "comma continuation across semicolon",
        ),
    ];
    for (src, label) in cases {
        assert_drift(src, label);
    }
}

#[test]
fn validates_require_set_value_grammar() {
    let valid = [
        (
            "table asset {\n  require set delta -5 when a > 1\n}\n",
            "negative integer value",
        ),
        (
            "table asset {\n  require set price 19.99 when member\n}\n",
            "decimal value",
        ),
        (
            "table asset {\n  require set status Status.paid when member\n}\n",
            "dotted path value",
        ),
    ];
    for (src, label) in valid {
        assert_ok(src, label);
    }

    assert_drift(
        "table asset {\n  require set status : when x == 1\n}\n",
        "invalid colon value in require set",
    );
}

#[test]
fn allows_open_brace_inside_quoted_plugin_header_name() {
    assert_ok(
        "agent \"a{b}\":\n  model = \"x\"\n",
        "quoted brace in plugin header",
    );
}

#[test]
fn enforces_selected_access_strictness_rules() {
    let cases = [
        (
            "table asset {\n  require x == 1 except admins\n}\n",
            "plain require invalid except kind",
        ),
        (
            "table asset {\n  level from\n}\n",
            "level from missing column",
        ),
        (
            "table asset {\n  label from\n}\n",
            "label from missing column",
        ),
        (
            "table asset {\n  allow read, read when member\n}\n",
            "duplicate allow action",
        ),
        (
            "agent triage:\n\t\n  model = \"x\"\n",
            "tab-only blank line in indented plugin block",
        ),
    ];
    for (src, label) in cases {
        assert_drift(src, label);
    }
}

#[test]
fn guards_comment_stripping_duration_units_and_line81_level_boundaries() {
    // Escaped quote before // inside string, plus quote inside trailing // comment.
    assert_ok(
        "table asset { allow read when msg == \"a\\\"//b\" // \"ignored\n}\n",
        "comment stripping with escaped quote and trailing quote in comment",
    );
    // Single slash in condition must not truncate line before closing paren.
    assert_ok(
        "table asset {\n  allow read when (a / 2) == 1\n}\n",
        "single slash inside condition",
    );

    // Invalid duration units must be rejected by is_dur_unit.
    assert_drift(
        "table asset {\n  limit one side of competitor_group for 10 weeks\n}\n",
        "limit invalid duration unit weeks",
    );
    assert_drift(
        "table asset {\n  require set status \"p\" approved by 1 with \"a.b\" within 5 weeks when x == 1\n}\n",
        "require set invalid duration unit weeks",
    );

    // Line-81 exception boundary: exact 3 tokens with word value stands alone after non-continuing rule.
    assert_ok(
        "table asset {\n  level public\n  and level secret\n}\n",
        "line-81 level exception after level rule",
    );
    // Non-word value and extra token after `and level` must continue rather than stand alone.
    assert_ok(
        "table asset {\n  allow read when a == 1\n  and level 5\n}\n",
        "and level with integer continues condition",
    );
    assert_ok(
        "table asset {\n  allow read when a == 1\n  and level secret extra\n}\n",
        "and level with four tokens continues condition",
    );
}

#[test]
fn covers_round1_require_set_multiline_trailing_and_escaped_plugin_header() {
    let bad_require_set = [
        (
            "table asset {\n  require set delta - when a > 1\n}\n",
            "dangling minus in require set",
        ),
        (
            "table asset {\n  require set price 19. when a > 1\n}\n",
            "trailing dot after integer in require set",
        ),
        (
            "table asset {\n  require set status Status. when a > 1\n}\n",
            "trailing dot before when in require set",
        ),
        (
            "table asset {\n  require set status Status. 1 when a > 1\n}\n",
            "non-word segment after dot in require set",
        ),
    ];
    for (src, label) in bad_require_set {
        assert_drift(src, label);
    }

    assert_drift(
        "table asset {\n  allow read when member\n} email: string\n",
        "trailing tokens after closing brace on continuation line",
    );

    assert_ok(
        "agent \"a\\\\\\\"{b}\":\n  model = \"x\"\n",
        "escaped backslash and quote before brace in plugin header",
    );
}

#[test]
fn kills_access_boundary_and_escape_mutants() {
    let valid_cases = [
        (
            "table asset { allow read when a != 1 }",
            "not-equal operator",
        ),
        (
            "table asset { allow read when a <= 1 and b >= 2 }",
            "less-or-equal and greater-or-equal operators",
        ),
        (
            "table asset { require set price 19 when 1 == 1 }",
            "integer set value followed by when and int",
        ),
        (
            "table asset { require ok }",
            "single-token require condition",
        ),
        (
            "table asset { require check == 1 }",
            "require field named check",
        ),
        (
            "table asset { require a(1) }",
            "require call not named check",
        ),
        (
            "table asset { allow read when note == \"a\\\\\" }",
            "escaped backslash closing string in brace body",
        ),
        (
            "table asset { allow read when note == \")\" }",
            "closing paren inside quoted string in table rule",
        ),
        (
            "agent \"a\\\"{b}\":\n  model = \"x\"\n",
            "escaped quote before brace in plugin header",
        ),
    ];
    for (src, label) in valid_cases {
        assert_ok(src, label);
    }
}

#[test]
fn rejects_line81_share_limit_show_and_rule_boundary_drift() {
    let drift_cases = [
        ("table asset { foo level 5 }", "line81 level non-word"),
        ("table asset { foo level a b }", "line81 level extra word"),
        ("table asset { foo label }", "line81 label empty"),
        (
            "table asset { foo label a 123 }",
            "line81 label trailing non-word",
        ),
        ("table asset { foo opens 123 }", "line81 opens non-freely"),
        (
            "table asset { foo opens freely extra }",
            "line81 opens freely trailing word",
        ),
        (
            "table asset { foo opens x \"a.b\" }",
            "line81 opens wrong keyword before perm",
        ),
        (
            "table asset { foo opens with 123 }",
            "line81 opens with non-perm",
        ),
        (
            "table asset { foo opens with a.b extra }",
            "line81 opens with trailing extra",
        ),
        (
            "table asset { share owner extra person }",
            "share missing with keyword",
        ),
        (
            "table asset { share owner with person extra }",
            "share trailing word after holder",
        ),
        (
            "table asset { share owner with person, }",
            "share trailing comma after holder",
        ),
        (
            "table asset { require x == 1 except support extra }",
            "require trailing word after except",
        ),
        (
            "table asset { limit one side bad grp }",
            "limit one side missing of",
        ),
        (
            "table asset { limit one side of 123 }",
            "limit one side non-word group",
        ),
        (
            "table asset { limit one side of grp extra }",
            "limit one side trailing word",
        ),
        (
            "table asset { limit 10 other grp }",
            "limit missing different",
        ),
        (
            "table asset { limit 10 different 123 }",
            "limit different non-word target",
        ),
        (
            "table asset { show card as first(two) unless member }",
            "show first non-int arg",
        ),
        (
            "table asset { show card as first(4, unless member }",
            "show first missing closing paren",
        ),
        ("table asset { belongs by site }", "belongs missing to"),
        (
            "table asset { level foo bar }",
            "level non-from second word",
        ),
        ("table asset { level from 123 }", "level from non-word"),
        ("table asset { label from 123 }", "label from non-word"),
        ("table asset { label from a b }", "label from trailing word"),
    ];
    for (src, label) in drift_cases {
        assert_drift(src, label);
    }
}

#[test]
fn rejects_also_can_role_never_fact_rules_and_shared_header_drift() {
    let drift_cases = [
        (
            "table asset { viewer also to parent }",
            "also missing from keyword",
        ),
        ("table asset { viewer also from 123 }", "also from non-word"),
        (
            "table asset { viewer also from parent by role }",
            "also missing as keyword",
        ),
        (
            "table asset { viewer also from parent as 123 }",
            "also as non-word",
        ),
        ("table asset { owner can pass on }", "can missing hand"),
        ("table asset { owner can hand off }", "can missing on"),
        ("role 123 { asset.read }", "role non-word name"),
        (
            "role lead includes { asset.read }",
            "role empty includes list",
        ),
        (
            "role lead includes clerk 123 { asset.read }",
            "role trailing token in includes",
        ),
        (
            "never together \"a.b\" \"c.d\"",
            "never together missing comma",
        ),
        ("fact 123 string", "fact non-word name"),
        ("fact shift 123", "fact non-word type"),
        ("rules may call normalize", "rules may missing use"),
        (
            "shared other asset { allow read when member }",
            "shared header wrong second keyword",
        ),
        (
            "shared table 123 { allow read when member }",
            "shared header non-word table name",
        ),
    ];
    for (src, label) in drift_cases {
        assert_drift(src, label);
    }
}

#[test]
fn kills_final_four_access_mutants() {
    assert_ok(
        "table asset {\n  require a == 1\n  and opens with a.b == 1\n}\n",
        "continuation line starting with and opens with extra condition",
    );
    assert_drift(
        "table asset { limit 10 notdiff patient per person per day }",
        "limit missing different keyword with full suffix",
    );
    assert_drift(
        "table asset { limit 10 different 123 per person per day }",
        "limit different non-word target with full suffix",
    );
    assert_drift(
        "table asset { limit ten different patient per person per day }",
        "limit non-int count with full suffix",
    );
    assert_ok(
        "agent \"a\\\\\" {\n  model = \"x\"\n}\n",
        "escaped backslash before closing quote in braced plugin header",
    );
}
