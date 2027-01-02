//! Closed allowlist check for `.lotaki` access files when tables live in Rust.

use crate::error::SchemaError;

#[derive(Clone, Debug)]
struct Line {
    row: u32,
    col: u32,
    indent: usize,
    has_tab_indent: bool,
    text: String,
}

#[derive(Clone, Debug)]
enum Tok {
    Word(String),
    Str,
    Int,
    Sym(char),
}

impl Tok {
    fn is_word(&self, w: &str) -> bool {
        matches!(self, Self::Word(s) if s == w)
    }

    fn is_sym(&self, c: char) -> bool {
        matches!(self, Self::Sym(ch) if *ch == c)
    }

    fn word(&self) -> Option<&str> {
        match self {
            Self::Word(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

fn drift(line: u32, column: u32, message: &str) -> SchemaError {
    SchemaError::AccessRuleDrift {
        line,
        column,
        message: message.to_owned(),
    }
}

fn strip_comments_and_lines(source: &str) -> Result<Vec<Line>, SchemaError> {
    let mut lines = Vec::new();
    for (idx, raw_line) in source.split('\n').enumerate() {
        let line_no = u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX);
        let raw = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let mut out = String::with_capacity(raw.len());
        let mut in_str = false;
        let mut escaped = false;
        let mut str_col = 1_u32;
        let mut chars = raw.chars().enumerate().peekable();
        while let Some((ci, ch)) = chars.next() {
            let col = u32::try_from(ci.saturating_add(1)).unwrap_or(u32::MAX);
            if in_str {
                out.push(ch);
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_str = false;
                }
            } else if ch == '/' && chars.peek().is_some_and(|&(_, next)| next == '/') {
                break;
            } else {
                if ch == '"' {
                    in_str = true;
                    str_col = col;
                }
                out.push(ch);
            }
        }
        if in_str {
            return Err(drift(line_no, str_col, "unclosed string literal"));
        }
        let mut indent = 0_usize;
        let mut has_tab_indent = false;
        for ch in out.chars() {
            if ch == ' ' {
                indent = indent.saturating_add(1);
            } else if ch == '\t' {
                has_tab_indent = true;
                indent = indent.saturating_add(1);
            } else {
                break;
            }
        }
        let text = out.trim().to_owned();
        if !text.is_empty() || has_tab_indent {
            let col = u32::try_from(indent.saturating_add(1)).unwrap_or(u32::MAX);
            lines.push(Line {
                row: line_no,
                col,
                indent,
                has_tab_indent,
                text,
            });
        }
    }
    Ok(lines)
}

fn tokenize(text: &str) -> Vec<Tok> {
    let mut toks = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '"' {
            let mut esc = false;
            for c in chars.by_ref() {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    break;
                }
            }
            toks.push(Tok::Str);
            continue;
        }
        if ch.is_ascii_digit() {
            while let Some(&d) = chars.peek() {
                if d.is_ascii_digit() {
                    let _ = chars.next();
                } else {
                    break;
                }
            }
            toks.push(Tok::Int);
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let mut w = String::new();
            w.push(ch);
            while let Some(&c) = chars.peek() {
                if c.is_ascii_alphanumeric() || c == '_' {
                    w.push(c);
                    let _ = chars.next();
                } else {
                    break;
                }
            }
            toks.push(Tok::Word(w));
            continue;
        }
        toks.push(Tok::Sym(ch));
    }
    toks
}

fn is_action(w: &str) -> bool {
    matches!(w, "read" | "insert" | "update" | "delete")
}

fn is_holder(w: &str) -> bool {
    matches!(w, "person" | "team" | "service" | "link")
}

fn is_kind(w: &str) -> bool {
    matches!(
        w,
        "members" | "guests" | "support" | "services" | "agents" | "nobody"
    )
}

fn is_period(w: &str) -> bool {
    matches!(w, "hour" | "day" | "month")
}

fn is_dur_unit(w: &str) -> bool {
    matches!(w, "minutes" | "hours" | "days")
}

fn parse_perm(toks: &[Tok], pos: &mut usize) -> bool {
    match toks.get(*pos) {
        Some(Tok::Str) => {
            *pos = pos.saturating_add(1);
            true
        }
        Some(Tok::Word(_))
            if toks
                .get(pos.saturating_add(1))
                .is_some_and(|t| t.is_sym('.'))
                && matches!(
                    toks.get(pos.saturating_add(2)),
                    Some(Tok::Word(_) | Tok::Sym('*'))
                ) =>
        {
            *pos = pos.saturating_add(3);
            true
        }
        _ => false,
    }
}

fn parse_duration(toks: &[Tok], pos: &mut usize) -> bool {
    matches!(toks.get(*pos), Some(Tok::Int))
        && toks
            .get(pos.saturating_add(1))
            .and_then(Tok::word)
            .is_some_and(is_dur_unit)
        && {
            *pos = pos.saturating_add(2);
            true
        }
}

fn parse_except(toks: &[Tok], pos: &mut usize) -> bool {
    if !toks.get(*pos).is_some_and(|t| t.is_word("except")) {
        return true;
    }
    *pos = pos.saturating_add(1);
    let mut expect_item = true;
    while let Some(w) = toks.get(*pos).and_then(Tok::word) {
        if !is_kind(w) {
            return false;
        }
        expect_item = false;
        *pos = pos.saturating_add(1);
        if toks.get(*pos).is_some_and(|t| t.is_sym(',')) {
            *pos = pos.saturating_add(1);
            expect_item = true;
        } else {
            break;
        }
    }
    !expect_item
}

fn parse_name_list(toks: &[Tok], pos: &mut usize) -> bool {
    let mut expect_item = true;
    while matches!(toks.get(*pos), Some(Tok::Word(_))) {
        expect_item = false;
        *pos = pos.saturating_add(1);
        if toks.get(*pos).is_some_and(|t| t.is_sym(',')) {
            *pos = pos.saturating_add(1);
            expect_item = true;
        } else {
            break;
        }
    }
    !expect_item
}

fn is_cont_kw(w: &str) -> bool {
    matches!(
        w,
        "and" | "or" | "when" | "unless" | "except" | "approved" | "within"
    )
}

fn is_line81_exception(toks: &[Tok]) -> bool {
    match toks.get(1).and_then(Tok::word) {
        Some("level") => toks.len() == 3 && toks.get(2).and_then(Tok::word).is_some(),
        Some("label") => {
            let mut pos = 2;
            parse_name_list(toks, &mut pos) && pos == toks.len()
        }
        Some("opens") => {
            (toks.len() == 3 && toks.get(2).is_some_and(|t| t.is_word("freely")))
                || (toks.get(2).is_some_and(|t| t.is_word("with")) && {
                    let mut pos = 3;
                    parse_perm(toks, &mut pos) && pos == toks.len()
                })
        }
        _ => false,
    }
}

fn validate_belongs(toks: &[Tok]) -> bool {
    let mut pos = 2;
    let mut expect_item = true;
    while matches!(toks.get(pos), Some(Tok::Word(_))) {
        pos = pos.saturating_add(1);
        if toks.get(pos).is_some_and(|t| t.is_word("as")) {
            pos = pos.saturating_add(1);
            if !matches!(toks.get(pos), Some(Tok::Word(_))) {
                return false;
            }
            pos = pos.saturating_add(1);
        }
        expect_item = false;
        if toks.get(pos).is_some_and(|t| t.is_sym(',')) {
            pos = pos.saturating_add(1);
            expect_item = true;
        } else {
            break;
        }
    }
    !expect_item && pos == toks.len()
}

fn validate_share(toks: &[Tok]) -> bool {
    let mut pos = 1;
    let mut expect_rank = true;
    while matches!(toks.get(pos), Some(Tok::Word(_))) {
        expect_rank = false;
        pos = pos.saturating_add(1);
        if toks.get(pos).is_some_and(|t| t.is_sym('>')) {
            pos = pos.saturating_add(1);
            expect_rank = true;
        } else {
            break;
        }
    }
    if expect_rank || !toks.get(pos).is_some_and(|t| t.is_word("with")) {
        return false;
    }
    pos = pos.saturating_add(1);
    let mut expect_holder = true;
    while let Some(w) = toks.get(pos).and_then(Tok::word) {
        if !is_holder(w) {
            return false;
        }
        expect_holder = false;
        pos = pos.saturating_add(1);
        if toks.get(pos).is_some_and(|t| t.is_sym(',')) {
            pos = pos.saturating_add(1);
            expect_holder = true;
        } else {
            break;
        }
    }
    !expect_holder && pos == toks.len()
}

fn validate_allow(toks: &[Tok]) -> bool {
    let mut pos = 1;
    let mut actions = Vec::new();
    while let Some(w) = toks.get(pos).and_then(Tok::word) {
        if !is_action(w) || actions.contains(&w) {
            return false;
        }
        actions.push(w);
        pos = pos.saturating_add(1);
        if toks.get(pos).is_some_and(|t| t.is_sym(',')) {
            pos = pos.saturating_add(1);
        } else {
            break;
        }
    }
    if actions.is_empty() {
        return false;
    }
    if toks.get(pos).is_some_and(|t| t.is_word("of")) {
        if actions != ["update"] {
            return false;
        }
        pos = pos.saturating_add(1);
        if !parse_name_list(toks, &mut pos) {
            return false;
        }
    }
    if !toks.get(pos).is_some_and(|t| t.is_word("when")) {
        return false;
    }
    pos = pos.saturating_add(1);
    check_condition_tokens(toks.get(pos..).unwrap_or(&[]))
}

fn has_bare_assign(toks: &[Tok]) -> bool {
    for (idx, tok) in toks.iter().enumerate() {
        if !tok.is_sym('=') {
            continue;
        }
        let prev_op = idx
            .checked_sub(1)
            .and_then(|p| toks.get(p))
            .is_some_and(|t| t.is_sym('=') || t.is_sym('!') || t.is_sym('<') || t.is_sym('>'));
        let next_op = toks
            .get(idx.saturating_add(1))
            .is_some_and(|t| t.is_sym('=') || t.is_sym('>'));
        if !prev_op && !next_op {
            return true;
        }
    }
    false
}

fn check_condition_tokens(toks: &[Tok]) -> bool {
    !toks.is_empty()
        && !has_bare_assign(toks)
        && !toks.iter().any(|t| t.is_sym(':') || t.is_sym(';'))
}

fn check_cond_with_optional_except(toks: &[Tok]) -> bool {
    if let Some(except_pos) = toks.iter().position(|t| t.is_word("except")) {
        let mut ep = except_pos;
        return except_pos > 0
            && parse_except(toks, &mut ep)
            && ep == toks.len()
            && check_condition_tokens(toks.get(..except_pos).unwrap_or(&[]));
    }
    check_condition_tokens(toks)
}

fn parse_num_lit(toks: &[Tok], pos: &mut usize) -> bool {
    if toks.get(*pos).is_some_and(|t| t.is_sym('-')) {
        *pos = pos.saturating_add(1);
    }
    if !matches!(toks.get(*pos), Some(Tok::Int)) {
        return false;
    }
    *pos = pos.saturating_add(1);
    if toks.get(*pos).is_some_and(|t| t.is_sym('.'))
        && matches!(toks.get(pos.saturating_add(1)), Some(Tok::Int))
    {
        *pos = pos.saturating_add(2);
    }
    true
}

fn parse_set_value(toks: &[Tok], pos: &mut usize) -> bool {
    match toks.get(*pos) {
        Some(Tok::Str) => {
            *pos = pos.saturating_add(1);
            true
        }
        Some(Tok::Word(_)) => {
            *pos = pos.saturating_add(1);
            while toks.get(*pos).is_some_and(|t| t.is_sym('.')) {
                *pos = pos.saturating_add(1);
                if !matches!(toks.get(*pos), Some(Tok::Word(_))) {
                    return false;
                }
                *pos = pos.saturating_add(1);
            }
            true
        }
        Some(Tok::Sym('-') | Tok::Int) => parse_num_lit(toks, pos),
        _ => false,
    }
}

fn validate_require(toks: &[Tok]) -> bool {
    if toks.len() < 2 {
        return false;
    }
    if toks.get(1).is_some_and(|t| t.is_word("set")) {
        if !matches!(toks.get(2), Some(Tok::Word(_))) {
            return false;
        }
        let mut pos = 3;
        if let Some(t) = toks.get(pos)
            && !t.is_word("when")
            && !t.is_word("approved")
            && !parse_set_value(toks, &mut pos)
        {
            return false;
        }
        let mut has_approved = false;
        if toks.get(pos).is_some_and(|t| t.is_word("approved")) {
            has_approved = true;
            pos = pos.saturating_add(1);
            if !toks.get(pos).is_some_and(|t| t.is_word("by")) {
                return false;
            }
            pos = pos.saturating_add(1);
            if !matches!(toks.get(pos), Some(Tok::Int)) {
                return false;
            }
            pos = pos.saturating_add(1);
            if !toks.get(pos).is_some_and(|t| t.is_word("with")) {
                return false;
            }
            pos = pos.saturating_add(1);
            if !parse_perm(toks, &mut pos) {
                return false;
            }
            if toks.get(pos).is_some_and(|t| t.is_word("within")) {
                pos = pos.saturating_add(1);
                if !parse_duration(toks, &mut pos) {
                    return false;
                }
            }
        }
        if toks.get(pos).is_some_and(|t| t.is_word("when")) {
            pos = pos.saturating_add(1);
            return check_cond_with_optional_except(toks.get(pos..).unwrap_or(&[]));
        }
        return has_approved && parse_except(toks, &mut pos) && pos == toks.len();
    }
    if toks.get(1).is_some_and(|t| t.is_word("check")) && toks.get(2).is_some_and(|t| t.is_sym('('))
    {
        return false;
    }
    check_cond_with_optional_except(toks.get(1..).unwrap_or(&[]))
}

fn validate_limit(toks: &[Tok]) -> bool {
    if toks.get(1).is_some_and(|t| t.is_word("one")) {
        if !toks.get(2).is_some_and(|t| t.is_word("side"))
            || !toks.get(3).is_some_and(|t| t.is_word("of"))
            || !matches!(toks.get(4), Some(Tok::Word(_)))
        {
            return false;
        }
        let mut pos = 5;
        if toks.get(pos).is_some_and(|t| t.is_word("for")) {
            pos = pos.saturating_add(1);
            if !parse_duration(toks, &mut pos) {
                return false;
            }
        }
        return parse_except(toks, &mut pos) && pos == toks.len();
    }
    if !matches!(toks.get(1), Some(Tok::Int))
        || !toks.get(2).is_some_and(|t| t.is_word("different"))
        || !matches!(toks.get(3), Some(Tok::Word(_)))
    {
        return false;
    }
    let mut pos = 4;
    if toks.get(pos).is_some_and(|t| t.is_word("via")) {
        pos = pos.saturating_add(1);
        if !matches!(toks.get(pos), Some(Tok::Word(_))) {
            return false;
        }
        pos = pos.saturating_add(1);
    }
    if !toks.get(pos).is_some_and(|t| t.is_word("per")) {
        return false;
    }
    pos = pos.saturating_add(1);
    if !toks
        .get(pos)
        .is_some_and(|t| t.is_word("person") || t.is_word("login"))
    {
        return false;
    }
    pos = pos.saturating_add(1);
    if !toks.get(pos).is_some_and(|t| t.is_word("per")) {
        return false;
    }
    pos = pos.saturating_add(1);
    if !toks.get(pos).and_then(Tok::word).is_some_and(is_period) {
        return false;
    }
    pos = pos.saturating_add(1);
    parse_except(toks, &mut pos) && pos == toks.len()
}

fn validate_show(toks: &[Tok]) -> bool {
    if !matches!(toks.get(1), Some(Tok::Word(_))) || !toks.get(2).is_some_and(|t| t.is_word("as")) {
        return false;
    }
    let mut pos = 3;
    match toks.get(pos).and_then(Tok::word) {
        Some("hidden" | "domain" | "year") => pos = pos.saturating_add(1),
        Some("first" | "last")
            if toks
                .get(pos.saturating_add(1))
                .is_some_and(|t| t.is_sym('('))
                && matches!(toks.get(pos.saturating_add(2)), Some(Tok::Int))
                && toks
                    .get(pos.saturating_add(3))
                    .is_some_and(|t| t.is_sym(')')) =>
        {
            pos = pos.saturating_add(4);
        }
        _ => return false,
    }
    if !toks
        .get(pos)
        .is_some_and(|t| t.is_word("unless") || t.is_word("when"))
    {
        return false;
    }
    check_condition_tokens(toks.get(pos.saturating_add(1)..).unwrap_or(&[]))
}

fn validate_table_rule(rule: &str, line: u32, col: u32) -> Result<(), SchemaError> {
    let toks = tokenize(rule);
    let Some(first) = toks.first().and_then(Tok::word) else {
        return Err(drift(line, col, "invalid table access rule"));
    };
    let ok = match first {
        "belongs" if toks.get(1).is_some_and(|t| t.is_word("to")) => validate_belongs(&toks),
        "share" => validate_share(&toks),
        "allow" => validate_allow(&toks),
        "require" => validate_require(&toks),
        "limit" => validate_limit(&toks),
        "show" => validate_show(&toks),
        "never" => toks.len() == 2 && toks.get(1).is_some_and(|t| t.is_word("limit")),
        "level" => {
            (toks.len() == 2 && toks.get(1).and_then(Tok::word).is_some_and(|w| w != "from"))
                || (toks.len() == 3
                    && toks.get(1).is_some_and(|t| t.is_word("from"))
                    && toks.get(2).and_then(Tok::word).is_some())
        }
        "label" => {
            if toks.get(1).is_some_and(|t| t.is_word("from")) {
                toks.len() == 3 && toks.get(2).and_then(Tok::word).is_some()
            } else {
                let mut pos = 1;
                parse_name_list(&toks, &mut pos) && pos == toks.len()
            }
        }
        _ if is_line81_exception(&toks) => true,
        _ => match toks.get(1).and_then(Tok::word) {
            Some("also") => {
                toks.get(2).is_some_and(|t| t.is_word("from"))
                    && toks.get(3).and_then(Tok::word).is_some()
                    && (toks.len() == 4
                        || (toks.len() == 6
                            && toks.get(4).is_some_and(|t| t.is_word("as"))
                            && toks.get(5).and_then(Tok::word).is_some()))
            }
            Some("can") => {
                toks.len() == 4
                    && toks.get(2).is_some_and(|t| t.is_word("hand"))
                    && toks.get(3).is_some_and(|t| t.is_word("on"))
            }
            _ => false,
        },
    };
    if ok {
        Ok(())
    } else {
        Err(drift(line, col, "disallowed or malformed table rule"))
    }
}

fn collect_brace_body(
    lines: &[Line],
    idx: &mut usize,
    first_rest: &str,
    header_line: u32,
    header_col: u32,
) -> Result<Vec<(u32, u32, String, bool)>, SchemaError> {
    let mut segments = Vec::new();
    let mut depth = 1_usize;
    let mut bdepth = 0_usize;
    let mut cur_line = header_line;
    let mut cur_col = header_col;
    let mut buf = String::new();
    let mut feed = |text: &str,
                    lno: u32,
                    cno: u32,
                    segs: &mut Vec<(u32, u32, String, bool)>|
     -> Result<bool, SchemaError> {
        let mut in_str = false;
        let mut esc = false;
        cur_line = lno;
        cur_col = cno;
        for (bi, ch) in text.char_indices() {
            if in_str {
                buf.push(ch);
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
                continue;
            }
            match ch {
                '"' => {
                    in_str = true;
                    buf.push(ch);
                }
                '(' | '[' => {
                    bdepth = bdepth.saturating_add(1);
                    buf.push(ch);
                }
                ')' | ']' => {
                    bdepth = bdepth.saturating_sub(1);
                    buf.push(ch);
                }
                '{' => {
                    depth = depth.saturating_add(1);
                    buf.push(ch);
                }
                '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let t = buf.trim().to_owned();
                        if !t.is_empty() {
                            segs.push((cur_line, cur_col, t, false));
                        }
                        buf.clear();
                        let rest = text.get(bi.saturating_add(ch.len_utf8())..).unwrap_or("");
                        if !rest.trim().is_empty() {
                            return Err(drift(cur_line, cur_col, "unexpected text after '}'"));
                        }
                        return Ok(true);
                    }
                    buf.push(ch);
                }
                ';' if bdepth == 0 => {
                    let t = buf.trim().to_owned();
                    if !t.is_empty() {
                        segs.push((cur_line, cur_col, t, true));
                    }
                    buf.clear();
                }
                _ => buf.push(ch),
            }
        }
        let t = buf.trim().to_owned();
        if !t.is_empty() {
            segs.push((cur_line, cur_col, t, false));
        }
        buf.clear();
        Ok(false)
    };
    if feed(first_rest, header_line, header_col, &mut segments)? {
        return Ok(segments);
    }
    while let Some(ln) = lines.get(*idx) {
        *idx = idx.saturating_add(1);
        if feed(&ln.text, ln.row, ln.col, &mut segments)? {
            return Ok(segments);
        }
    }
    Err(drift(header_line, header_col, "unclosed '{' block"))
}

fn update_bracket_depth(mut depth: isize, text: &str) -> Option<isize> {
    let mut in_str = false;
    let mut esc = false;
    for ch in text.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' | '[' => depth = depth.saturating_add(1),
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(depth)
}

fn validate_table_block(
    lines: &[Line],
    idx: &mut usize,
    first_rest: &str,
    header_line: u32,
    header_col: u32,
) -> Result<(), SchemaError> {
    let segs = collect_brace_body(lines, idx, first_rest, header_line, header_col)?;
    let mut rules: Vec<(u32, u32, String)> = Vec::new();
    let mut open_brackets = 0_isize;
    let mut prev_ended_semi = false;
    for (lno, cno, seg, ended_with_semi) in segs {
        let toks = tokenize(&seg);
        let starts_cont =
            toks.first().and_then(Tok::word).is_some_and(is_cont_kw) && !is_line81_exception(&toks);
        let prev_comma =
            !prev_ended_semi && rules.last().is_some_and(|(_, _, prev)| prev.ends_with(','));
        let next_brackets = update_bracket_depth(open_brackets, &seg)
            .ok_or_else(|| drift(lno, cno, "unmatched closing bracket in table block"))?;
        if (open_brackets > 0 || prev_comma || starts_cont)
            && let Some((_, _, prev)) = rules.last_mut()
        {
            prev.push(' ');
            prev.push_str(&seg);
        } else {
            rules.push((lno, cno, seg));
        }
        open_brackets = next_brackets;
        prev_ended_semi = ended_with_semi;
    }
    if open_brackets != 0 {
        return Err(drift(
            header_line,
            header_col,
            "unclosed bracket in table block",
        ));
    }
    for (lno, cno, rule) in rules {
        validate_table_rule(&rule, lno, cno)?;
    }
    Ok(())
}

fn split_open_brace(text: &str) -> Option<(&str, &str)> {
    let mut in_str = false;
    let mut esc = false;
    for (idx, ch) in text.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
        } else if ch == '{' {
            let head = text.get(..idx)?;
            let rest = text.get(idx.saturating_add(1)..)?;
            return Some((head, rest));
        }
    }
    None
}

fn validate_role_header(toks: &[Tok]) -> bool {
    if toks.len() < 2 || toks.get(1).and_then(Tok::word).is_none() {
        return false;
    }
    if toks.len() == 2 {
        return true;
    }
    if !toks.get(2).is_some_and(|t| t.is_word("includes")) {
        return false;
    }
    let mut pos = 3;
    parse_name_list(toks, &mut pos) && pos == toks.len()
}

fn validate_total_header(toks: &[Tok]) -> bool {
    let mut pos = 1;
    if !matches!(toks.get(pos), Some(Tok::Word(_))) {
        return false;
    }
    pos = pos.saturating_add(1);
    if !toks.get(pos).is_some_and(|t| t.is_word("from")) {
        return false;
    }
    pos = pos.saturating_add(1);
    if !matches!(toks.get(pos), Some(Tok::Word(_))) {
        return false;
    }
    pos = pos.saturating_add(1);
    if !toks.get(pos).is_some_and(|t| t.is_word("by")) {
        return false;
    }
    pos = pos.saturating_add(1);
    if !parse_name_list(toks, &mut pos) {
        return false;
    }
    if !toks.get(pos).is_some_and(|t| t.is_word("counting")) {
        return false;
    }
    pos = pos.saturating_add(1);
    if !matches!(toks.get(pos), Some(Tok::Word(_))) {
        return false;
    }
    pos = pos.saturating_add(1);
    if toks.get(pos).is_some_and(|t| t.is_word("at")) {
        pos = pos.saturating_add(1);
        if !toks.get(pos).is_some_and(|t| t.is_word("least")) {
            return false;
        }
        pos = pos.saturating_add(1);
        if !matches!(toks.get(pos), Some(Tok::Int)) {
            return false;
        }
        pos = pos.saturating_add(1);
    }
    pos == toks.len()
}

fn validate_indented_plugin(
    lines: &[Line],
    idx: &mut usize,
    header: &Line,
) -> Result<(), SchemaError> {
    let mut count = 0_usize;
    while let Some(ln) = lines.get(*idx) {
        if ln.indent <= header.indent {
            break;
        }
        if ln.has_tab_indent {
            return Err(drift(
                ln.row,
                ln.col,
                "tabs are not allowed in plugin indentation",
            ));
        }
        count = count.saturating_add(1);
        *idx = idx.saturating_add(1);
    }
    if count == 0 {
        return Err(drift(header.row, header.col, "empty indented plugin block"));
    }
    Ok(())
}

fn validate_never(head_toks: &[Tok]) -> bool {
    if head_toks.get(1).is_some_and(|t| t.is_word("together")) {
        let mut pos = 2;
        let first_ok = parse_perm(head_toks, &mut pos)
            || (head_toks.get(pos).and_then(Tok::word).is_some() && {
                pos = pos.saturating_add(1);
                true
            });
        let comma_ok = head_toks.get(pos).is_some_and(|t| t.is_sym(','));
        if comma_ok {
            pos = pos.saturating_add(1);
        }
        let second_ok = parse_perm(head_toks, &mut pos)
            || (head_toks.get(pos).and_then(Tok::word).is_some() && {
                pos = pos.saturating_add(1);
                true
            });
        first_ok && comma_ok && second_ok && pos == head_toks.len()
    } else if head_toks.get(1).is_some_and(|t| t.is_word("lent")) {
        let mut pos = 2;
        let mut expect_perm = true;
        while parse_perm(head_toks, &mut pos) {
            expect_perm = false;
            if head_toks.get(pos).is_some_and(|t| t.is_sym(',')) {
                pos = pos.saturating_add(1);
                expect_perm = true;
            } else {
                break;
            }
        }
        !expect_perm && pos == head_toks.len()
    } else {
        false
    }
}

fn check_simple_top_level(
    first: &str,
    head_toks: &[Tok],
    row: u32,
    col: u32,
) -> Result<(), SchemaError> {
    match first {
        "levels" => {
            let mut pos = 1;
            let mut expect_level = true;
            while matches!(head_toks.get(pos), Some(Tok::Word(_))) {
                expect_level = false;
                pos = pos.saturating_add(1);
                if head_toks.get(pos).is_some_and(|t| t.is_sym('<')) {
                    pos = pos.saturating_add(1);
                    expect_level = true;
                } else {
                    break;
                }
            }
            if expect_level || pos != head_toks.len() {
                Err(drift(row, col, "malformed levels declaration"))
            } else {
                Ok(())
            }
        }
        "labels" => {
            let mut pos = 1;
            if !parse_name_list(head_toks, &mut pos) || pos != head_toks.len() {
                Err(drift(row, col, "malformed labels declaration"))
            } else {
                Ok(())
            }
        }
        "never" => {
            if validate_never(head_toks) {
                Ok(())
            } else {
                Err(drift(row, col, "malformed never declaration"))
            }
        }
        "fact" => {
            if head_toks.len() != 3
                || head_toks.get(1).and_then(Tok::word).is_none()
                || head_toks.get(2).and_then(Tok::word).is_none()
            {
                Err(drift(row, col, "malformed fact declaration"))
            } else {
                Ok(())
            }
        }
        _ => {
            let mut pos = 3;
            if !head_toks.get(1).is_some_and(|t| t.is_word("may"))
                || !head_toks.get(2).is_some_and(|t| t.is_word("use"))
                || !parse_name_list(head_toks, &mut pos)
                || pos != head_toks.len()
            {
                Err(drift(row, col, "malformed rules may use declaration"))
            } else {
                Ok(())
            }
        }
    }
}

fn check_top_level_stmt(ln: &Line, lines: &[Line], idx: &mut usize) -> Result<(), SchemaError> {
    if ln.text.is_empty() {
        return Ok(());
    }
    if ln.text == "}" {
        return Err(drift(ln.row, ln.col, "unexpected '}'"));
    }
    let head_toks = tokenize(&ln.text);
    let first = head_toks
        .first()
        .and_then(Tok::word)
        .ok_or_else(|| drift(ln.row, ln.col, "expected statement keyword"))?;

    match first {
        "choice" | "choices" | "tables" => {
            Err(drift(ln.row, ln.col, "schema declarations belong in Rust"))
        }
        "table" | "shared" => {
            let (head, rest) = split_open_brace(&ln.text)
                .ok_or_else(|| drift(ln.row, ln.col, "table block requires '{'"))?;
            let ht = tokenize(head);
            let ok_head = if first == "table" {
                ht.len() == 2 && ht.get(1).and_then(Tok::word).is_some()
            } else {
                ht.len() == 3
                    && ht.get(1).is_some_and(|t| t.is_word("table"))
                    && ht.get(2).and_then(Tok::word).is_some()
            };
            if !ok_head {
                return Err(drift(ln.row, ln.col, "malformed table header"));
            }
            validate_table_block(lines, idx, rest, ln.row, ln.col)
        }
        "role" => {
            let (head, rest) = split_open_brace(&ln.text)
                .ok_or_else(|| drift(ln.row, ln.col, "role block requires '{'"))?;
            if !validate_role_header(&tokenize(head)) {
                return Err(drift(ln.row, ln.col, "malformed role header"));
            }
            let _ = collect_brace_body(lines, idx, rest, ln.row, ln.col)?;
            Ok(())
        }
        "total" => {
            let (head, rest) = split_open_brace(&ln.text)
                .ok_or_else(|| drift(ln.row, ln.col, "total block requires '{'"))?;
            if !validate_total_header(&tokenize(head)) {
                return Err(drift(ln.row, ln.col, "malformed total header"));
            }
            let _ = collect_brace_body(lines, idx, rest, ln.row, ln.col)?;
            Ok(())
        }
        "levels" | "labels" | "never" | "fact" | "rules" => {
            check_simple_top_level(first, &head_toks, ln.row, ln.col)
        }
        _ => {
            if let Some((_, rest)) = split_open_brace(&ln.text) {
                let _ = collect_brace_body(lines, idx, rest, ln.row, ln.col)?;
                Ok(())
            } else if ln.text.ends_with(':') {
                if ln.has_tab_indent {
                    return Err(drift(
                        ln.row,
                        ln.col,
                        "tabs are not allowed in plugin indentation",
                    ));
                }
                validate_indented_plugin(lines, idx, ln)
            } else {
                Err(drift(ln.row, ln.col, "unexpected top-level statement"))
            }
        }
    }
}

/// Checks that `source` follows the Rust-schema allowlist for `.lotaki` access files.
pub fn check_rust_access_lotaki(source: &str) -> Result<(), SchemaError> {
    let lines = strip_comments_and_lines(source)?;
    let mut idx = 0_usize;
    while let Some(ln) = lines.get(idx) {
        idx = idx.saturating_add(1);
        check_top_level_stmt(ln, &lines, &mut idx)?;
    }
    Ok(())
}
