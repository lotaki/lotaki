//! Direct Rust source extraction and atomic schema-file writing.

use crate::error::SchemaError;
use crate::schema::{
    invalid_schema, invalid_schema_at, snake_case, validate_lexical_relative_path,
};
use crate::schema_file::encode_schema_file_unchecked;
use crate::traits::{
    AppColumn, AppColumnType, AppIndex, AppLink, AppSchema, AppTable, ChoiceDef, ColumnProtection,
    MeaningSpec, MergeMode, NamedSpec, SourceFile,
};
use lotaki_core::row::{ColumnType, ScalarType};
use lotaki_store::key::Decimal;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static NEXT_TMP: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
enum TokKind {
    Ident(String, bool),
    Str(String),
    Int(u64),
    Punct(char),
}

#[derive(Clone, Debug)]
struct Tok {
    kind: TokKind,
    line: u32,
    col: u32,
}

impl Tok {
    fn is_kw(&self, kw: &str) -> bool {
        matches!(&self.kind, TokKind::Ident(s, false) if s == kw)
    }

    fn is_punct(&self, ch: char) -> bool {
        matches!(self.kind, TokKind::Punct(c) if c == ch)
    }

    fn ident(&self) -> Option<&str> {
        match &self.kind {
            TokKind::Ident(s, _) => Some(s.as_str()),
            _ => None,
        }
    }

    fn str_lit(&self) -> Option<&str> {
        match &self.kind {
            TokKind::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

struct Lexer<'a> {
    file: &'a str,
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: u32,
    col: u32,
}

impl<'a> Lexer<'a> {
    fn new(file: &'a str, src: &'a str) -> Self {
        Self {
            file,
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos.saturating_add(offset)).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek(0)?;
        self.pos = self.pos.saturating_add(1);
        if b == b'\n' {
            self.line = self.line.saturating_add(1);
            self.col = 1;
        } else {
            self.col = self.col.saturating_add(1);
        }
        Some(b)
    }

    fn err(&self, msg: &str) -> SchemaError {
        invalid_schema_at(Some(self.file), Some(self.line), Some(self.col), msg)
    }

    fn skip_block_comment(&mut self) -> Result<(), SchemaError> {
        let mut depth = 1_usize;
        while depth > 0 {
            match (self.bump(), self.peek(0)) {
                (None, _) => return Err(self.err("unterminated block comment")),
                (Some(b'/'), Some(b'*')) => {
                    let _ = self.bump();
                    depth = depth.saturating_add(1);
                }
                (Some(b'*'), Some(b'/')) => {
                    let _ = self.bump();
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn lex_string(&mut self) -> Result<String, SchemaError> {
        let mut out = String::new();
        let mut chunk_start = self.pos;
        loop {
            match self.peek(0) {
                None => return Err(self.err("unterminated string literal")),
                Some(b'"') => {
                    out.push_str(self.src.get(chunk_start..self.pos).unwrap_or(""));
                    let _ = self.bump();
                    return Ok(out);
                }
                Some(b'\\') => {
                    out.push_str(self.src.get(chunk_start..self.pos).unwrap_or(""));
                    let _ = self.bump();
                    let esc = self
                        .bump()
                        .ok_or_else(|| self.err("unterminated string escape"))?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'0' => out.push('\0'),
                        b'\'' => out.push('\''),
                        other => out.push(char::from(other)),
                    }
                    chunk_start = self.pos;
                }
                Some(_) => {
                    let _ = self.bump();
                }
            }
        }
    }

    fn lex_raw_string(&mut self, hashes: usize) -> Result<String, SchemaError> {
        let start = self.pos;
        loop {
            let quote_pos = self.pos;
            match self.bump() {
                None => return Err(self.err("unterminated raw string literal")),
                Some(b'"') => {
                    let mut matched = 0_usize;
                    while matched < hashes && self.peek(matched) == Some(b'#') {
                        matched = matched.saturating_add(1);
                    }
                    if matched == hashes {
                        for _ in 0..hashes {
                            let _ = self.bump();
                        }
                        return Ok(self.src.get(start..quote_pos).unwrap_or("").to_owned());
                    }
                }
                Some(_) => {}
            }
        }
    }

    fn try_raw_prefix(&mut self) -> Option<usize> {
        let mut off = 0_usize;
        while self.peek(off) == Some(b'#') {
            off = off.saturating_add(1);
        }
        if self.peek(off) == Some(b'"') {
            for _ in 0..=off {
                let _ = self.bump();
            }
            Some(off)
        } else {
            None
        }
    }

    fn lex_char_or_lifetime(&mut self) -> bool {
        if self.peek(0) == Some(b'\\') {
            let mut off = 0_usize;
            while let Some(b) = self.peek(off) {
                off = off.saturating_add(1);
                if b == b'\'' {
                    for _ in 0..off {
                        let _ = self.bump();
                    }
                    return true;
                }
                if b == b'\\' {
                    off = off.saturating_add(1);
                }
            }
            return false;
        }
        if self.peek(0).is_some() && self.peek(1) == Some(b'\'') {
            let _ = self.bump();
            let _ = self.bump();
            return true;
        }
        false
    }

    fn lex_ident(&mut self, first: u8) -> String {
        let mut out = String::new();
        out.push(char::from(first));
        while let Some(b) = self.peek(0) {
            if b.is_ascii_alphanumeric() || b == b'_' {
                out.push(char::from(b));
                let _ = self.bump();
            } else {
                break;
            }
        }
        out
    }

    fn lex_r_token(&mut self) -> Result<TokKind, SchemaError> {
        let _ = self.bump();
        if let Some(hashes) = self.try_raw_prefix() {
            return self.lex_raw_string(hashes).map(TokKind::Str);
        }
        if self.peek(0) == Some(b'#')
            && self
                .peek(1)
                .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        {
            let _ = self.bump();
            let first = self.bump().unwrap_or(b'_');
            return Ok(TokKind::Ident(self.lex_ident(first), true));
        }
        Ok(TokKind::Ident(self.lex_ident(b'r'), false))
    }

    fn lex_b_token(&mut self) -> Result<Option<TokKind>, SchemaError> {
        if self.peek(1) == Some(b'"') {
            let _ = self.bump();
            let _ = self.bump();
            return self.lex_string().map(|s| Some(TokKind::Str(s)));
        }
        if self.peek(1) == Some(b'r') {
            let _ = self.bump();
            let _ = self.bump();
            if let Some(hashes) = self.try_raw_prefix() {
                return self.lex_raw_string(hashes).map(|s| Some(TokKind::Str(s)));
            }
            let tail = self.lex_ident(b'r');
            return Ok(Some(TokKind::Ident(format!("b{tail}"), false)));
        }
        Ok(None)
    }

    fn lex_int(&mut self) -> Result<TokKind, SchemaError> {
        let mut val = 0_u64;
        while let Some(d) = self.peek(0) {
            if d == b'_' {
                let _ = self.bump();
            } else if d.is_ascii_digit() {
                val = val
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(u64::from(d.wrapping_sub(b'0'))))
                    .ok_or_else(|| self.err("integer literal overflow"))?;
                let _ = self.bump();
            } else {
                break;
            }
        }
        Ok(TokKind::Int(val))
    }

    fn lex_all(mut self) -> Result<Vec<Tok>, SchemaError> {
        let mut tokens = Vec::new();
        while let Some(b) = self.peek(0) {
            if b.is_ascii_whitespace() {
                let _ = self.bump();
                continue;
            }
            let (line, col) = (self.line, self.col);
            if b == b'/' && self.peek(1) == Some(b'/') {
                while let Some(c) = self.bump() {
                    if c == b'\n' {
                        break;
                    }
                }
                continue;
            }
            if b == b'/' && self.peek(1) == Some(b'*') {
                let _ = self.bump();
                let _ = self.bump();
                self.skip_block_comment()?;
                continue;
            }
            let kind = if b == b'"' {
                let _ = self.bump();
                TokKind::Str(self.lex_string()?)
            } else if b == b'b'
                && let Some(k) = self.lex_b_token()?
            {
                k
            } else if b == b'r' {
                self.lex_r_token()?
            } else if b == b'\'' {
                let _ = self.bump();
                if self.lex_char_or_lifetime() {
                    continue;
                }
                TokKind::Punct('\'')
            } else if b.is_ascii_digit() {
                self.lex_int()?
            } else if b.is_ascii_alphabetic() || b == b'_' {
                let _ = self.bump();
                TokKind::Ident(self.lex_ident(b), false)
            } else {
                let _ = self.bump();
                TokKind::Punct(char::from(b))
            };
            tokens.push(Tok { kind, line, col });
        }
        Ok(tokens)
    }
}

struct TokStream<'a> {
    file: &'a str,
    tokens: &'a [Tok],
    pos: usize,
}

impl<'a> TokStream<'a> {
    fn new(file: &'a str, tokens: &'a [Tok]) -> Self {
        Self {
            file,
            tokens,
            pos: 0,
        }
    }

    fn peek(&self) -> Option<&'a Tok> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&'a Tok> {
        self.tokens.get(self.pos.saturating_add(offset))
    }

    fn next(&mut self) -> Option<&'a Tok> {
        let tok = self.peek()?;
        self.pos = self.pos.saturating_add(1);
        Some(tok)
    }

    fn err(&self, msg: &str) -> SchemaError {
        let (line, col) = self
            .peek()
            .map_or((None, None), |t| (Some(t.line), Some(t.col)));
        invalid_schema_at(Some(self.file), line, col, msg)
    }

    fn expect_punct(&mut self, ch: char) -> Result<(), SchemaError> {
        match self.next() {
            Some(t) if t.is_punct(ch) => Ok(()),
            _ => Err(self.err(&format!("expected '{ch}'"))),
        }
    }

    fn expect_ident(&mut self) -> Result<String, SchemaError> {
        match self.next() {
            Some(t) => t
                .ident()
                .map(str::to_owned)
                .ok_or_else(|| self.err("expected identifier")),
            None => Err(self.err("expected identifier")),
        }
    }

    fn expect_str(&mut self) -> Result<String, SchemaError> {
        match self.next() {
            Some(t) => t
                .str_lit()
                .map(str::to_owned)
                .ok_or_else(|| self.err("expected string literal")),
            None => Err(self.err("expected string literal")),
        }
    }

    fn skip_balanced(&mut self, open: char, close: char) -> Result<(), SchemaError> {
        let _ = self.next();
        let mut depth = 1_usize;
        while depth > 0 {
            let tok = self.next().ok_or_else(|| self.err("unclosed delimiter"))?;
            if tok.is_punct(open) {
                depth = depth.saturating_add(1);
            } else if tok.is_punct(close) {
                depth = depth.saturating_sub(1);
            }
        }
        Ok(())
    }

    fn collect_balanced(&mut self, open: char, close: char) -> Result<&'a [Tok], SchemaError> {
        self.expect_punct(open)?;
        let start = self.pos;
        let mut depth = 1_usize;
        while depth > 0 {
            let tok = self.next().ok_or_else(|| self.err("unclosed delimiter"))?;
            if tok.is_punct(open) {
                depth = depth.saturating_add(1);
            } else if tok.is_punct(close) {
                depth = depth.saturating_sub(1);
            }
        }
        let end = self.pos.saturating_sub(1);
        Ok(self.tokens.get(start..end).unwrap_or(&[]))
    }

    fn parse_path(&mut self) -> Result<NonEmptyPath, SchemaError> {
        let first = self.expect_ident()?;
        let mut rest = Vec::new();
        while self.peek().is_some_and(|t| t.is_punct(':'))
            && self.peek_at(1).is_some_and(|t| t.is_punct(':'))
        {
            let _ = self.next();
            let _ = self.next();
            rest.push(self.expect_ident()?);
        }
        Ok(NonEmptyPath { first, rest })
    }

    fn skip_visibility(&mut self) -> Result<(), SchemaError> {
        if self.peek().is_some_and(|t| t.is_kw("pub")) {
            let _ = self.next();
            if self.peek().is_some_and(|t| t.is_punct('(')) {
                self.skip_balanced('(', ')')?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct Attr {
    name: String,
    args: Option<Vec<Tok>>,
}

#[derive(Clone, Debug)]
struct NonEmptyPath {
    first: String,
    rest: Vec<String>,
}

impl NonEmptyPath {
    fn last(&self) -> &str {
        self.rest.last().map_or(self.first.as_str(), String::as_str)
    }

    fn to_vec(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.rest.len().saturating_add(1));
        out.push(self.first.clone());
        out.extend(self.rest.iter().cloned());
        out
    }
}

#[derive(Clone, Debug)]
struct TypeExpr {
    path: NonEmptyPath,
    args: Vec<TypeArg>,
}

#[derive(Clone, Debug)]
enum TypeArg {
    Type(TypeExpr),
    Int(u64),
}

#[derive(Clone, Debug)]
struct TableItem {
    mod_path: Vec<String>,
    file: String,
    name: String,
    attrs: Vec<Attr>,
    fields: Vec<FieldItem>,
}

#[derive(Clone, Debug)]
struct FieldItem {
    name: String,
    attrs: Vec<Attr>,
    ty: TypeExpr,
}

#[derive(Clone, Debug)]
struct ChoiceItem {
    file: String,
    name: String,
    variants: Vec<String>,
}

#[derive(Clone, Debug)]
struct AppItem {
    mod_path: Vec<String>,
    name: String,
    tables: Vec<NonEmptyPath>,
    access: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct ModuleEnv {
    imports: BTreeMap<String, Vec<String>>,
}

#[derive(Default)]
struct Extracted {
    modules: BTreeMap<Vec<String>, ModuleEnv>,
    tables: BTreeMap<Vec<String>, TableItem>,
    choices: BTreeMap<Vec<String>, ChoiceItem>,
    apps: Vec<AppItem>,
}

fn normalize_path_str(raw: &str) -> Result<String, SchemaError> {
    if !validate_lexical_relative_path(raw) {
        return Err(invalid_schema("invalid relative source path"));
    }
    let mut parts = Vec::new();
    for comp in Path::new(raw).components() {
        if let Component::Normal(s) = comp {
            parts.push(s.to_string_lossy());
        }
    }
    Ok(parts.join("/"))
}

fn dir_of(path: &str) -> String {
    path.rsplit_once('/')
        .map_or(String::new(), |(dir, _)| dir.to_owned())
}

fn join_rel(base: &str, name: &str) -> String {
    format!("{base}/{name}")
}

fn resolve_child_base(file_path: &str, is_root: bool) -> String {
    if is_root || file_path.ends_with("/mod.rs") {
        dir_of(file_path)
    } else {
        file_path
            .strip_suffix(".rs")
            .unwrap_or(file_path)
            .to_owned()
    }
}

fn parse_attrs(cur: &mut TokStream<'_>) -> Result<(Vec<Attr>, Option<String>), SchemaError> {
    let mut attrs = Vec::new();
    let mut path_val = None;
    while cur.peek().is_some_and(|t| t.is_punct('#')) {
        let _ = cur.next();
        if cur.peek().is_some_and(|t| t.is_punct('!')) {
            let _ = cur.next();
            let _ = cur.collect_balanced('[', ']')?;
            continue;
        }
        let inner = cur.collect_balanced('[', ']')?;
        let mut ac = TokStream::new(cur.file, inner);
        let path = ac.parse_path()?;
        let name = path.last().to_owned();
        if name == "path" && ac.peek().is_some_and(|t| t.is_punct('=')) {
            let _ = ac.next();
            path_val = Some(ac.expect_str()?);
            continue;
        }
        let args = if ac.peek().is_some_and(|t| t.is_punct('(')) {
            Some(ac.collect_balanced('(', ')')?.to_vec())
        } else {
            None
        };
        attrs.push(Attr { name, args });
    }
    Ok((attrs, path_val))
}

fn is_cfg_test(attrs: &[Attr]) -> bool {
    attrs.iter().any(|a| {
        a.name == "cfg"
            && a.args.as_ref().is_some_and(|toks| {
                toks.len() == 1 && toks.first().is_some_and(|t| t.is_kw("test"))
            })
    })
}

fn has_derive(attrs: &[Attr], want: &str) -> bool {
    for attr in attrs {
        if attr.name != "derive" {
            continue;
        }
        let Some(args) = &attr.args else { continue };
        let mut c = TokStream::new("", args);
        while c.peek().is_some() {
            if let Ok(path) = c.parse_path()
                && path.last() == want
            {
                return true;
            }
            if c.peek().is_some_and(|t| t.is_punct(',')) {
                let _ = c.next();
            } else {
                break;
            }
        }
    }
    false
}

fn resolve_use_prefix(
    mod_path: &[String],
    first: &str,
    rest: &[String],
) -> Result<Vec<String>, SchemaError> {
    let mut base = match first {
        "crate" => Vec::new(),
        "self" => mod_path.to_vec(),
        "super" => {
            if mod_path.is_empty() {
                return Err(invalid_schema("super:: past crate root"));
            }
            mod_path
                .get(..mod_path.len().saturating_sub(1))
                .unwrap_or(&[])
                .to_vec()
        }
        _ => {
            let mut out = Vec::with_capacity(rest.len().saturating_add(1));
            out.push(first.to_owned());
            out.extend(rest.iter().cloned());
            return Ok(out);
        }
    };
    for seg in rest {
        if seg == "super" {
            if base.pop().is_none() {
                return Err(invalid_schema("super:: past crate root"));
            }
        } else if seg != "self" {
            base.push(seg.clone());
        }
    }
    Ok(base)
}

fn parse_use_tree(
    cur: &mut TokStream<'_>,
    mod_path: &[String],
    prefix: &[String],
    imports: &mut BTreeMap<String, Vec<String>>,
) -> Result<(), SchemaError> {
    if cur.peek().is_some_and(|t| t.is_punct('{')) {
        let inner = cur.collect_balanced('{', '}')?;
        let mut tc = TokStream::new(cur.file, inner);
        while tc.peek().is_some() {
            parse_use_tree(&mut tc, mod_path, prefix, imports)?;
            if tc.peek().is_some_and(|t| t.is_punct(',')) {
                let _ = tc.next();
            } else {
                break;
            }
        }
        return Ok(());
    }
    let first = cur.expect_ident()?;
    let (head, mut rest) = if let Some((h, t)) = prefix.split_first() {
        let mut r = t.to_vec();
        r.push(first);
        (h.as_str(), r)
    } else {
        (first.as_str(), Vec::new())
    };
    while cur.peek().is_some_and(|t| t.is_punct(':'))
        && cur.peek_at(1).is_some_and(|t| t.is_punct(':'))
    {
        let _ = cur.next();
        let _ = cur.next();
        if cur.peek().is_some_and(|t| t.is_punct('{')) {
            let mut next_prefix = Vec::with_capacity(rest.len().saturating_add(1));
            next_prefix.push(head.to_owned());
            next_prefix.extend(rest);
            return parse_use_tree(cur, mod_path, &next_prefix, imports);
        }
        if cur.peek().is_some_and(|t| t.is_punct('*')) {
            let _ = cur.next();
            return Ok(());
        }
        rest.push(cur.expect_ident()?);
    }
    let last = rest.last().map_or(head, String::as_str);
    let alias = if cur.peek().is_some_and(|t| t.is_kw("as")) {
        let _ = cur.next();
        cur.expect_ident()?
    } else if last == "self" {
        let resolved = resolve_use_prefix(mod_path, head, &rest)?;
        if let Some(last_seg) = resolved.last() {
            imports.insert(last_seg.clone(), resolved);
        }
        return Ok(());
    } else {
        last.to_owned()
    };
    let resolved = resolve_use_prefix(mod_path, head, &rest)?;
    imports.insert(alias, resolved);
    Ok(())
}

fn parse_type_expr(cur: &mut TokStream<'_>) -> Result<TypeExpr, SchemaError> {
    let path = cur.parse_path()?;
    let mut args = Vec::new();
    if cur.peek().is_some_and(|t| t.is_punct('<')) {
        let _ = cur.next();
        while !cur.peek().is_some_and(|t| t.is_punct('>')) {
            if let Some(Tok {
                kind: TokKind::Int(n),
                ..
            }) = cur.peek()
            {
                let v = *n;
                let _ = cur.next();
                args.push(TypeArg::Int(v));
            } else {
                args.push(TypeArg::Type(parse_type_expr(cur)?));
            }
            if cur.peek().is_some_and(|t| t.is_punct(',')) {
                let _ = cur.next();
            } else {
                break;
            }
        }
        cur.expect_punct('>')?;
    }
    Ok(TypeExpr { path, args })
}

fn parse_struct_item(
    cur: &mut TokStream<'_>,
    mod_path: &[String],
    attrs: Vec<Attr>,
) -> Result<TableItem, SchemaError> {
    let name = cur.expect_ident()?;
    if cur.peek().is_some_and(|t| t.is_punct('<')) {
        return Err(invalid_schema_at(
            Some(cur.file),
            None,
            None,
            "generic Table structs are not supported",
        ));
    }
    if cur.peek().is_some_and(|t| t.is_punct('(')) {
        cur.skip_balanced('(', ')')?;
        if cur.peek().is_some_and(|t| t.is_punct(';')) {
            let _ = cur.next();
        }
        return Err(invalid_schema("tuple Table structs are not supported"));
    }
    if cur.peek().is_some_and(|t| t.is_punct(';')) {
        let _ = cur.next();
        return Err(invalid_schema("unit Table structs are not supported"));
    }
    let body = cur.collect_balanced('{', '}')?;
    let mut bc = TokStream::new(cur.file, body);
    let mut fields = Vec::new();
    while bc.peek().is_some() {
        let (f_attrs, _) = parse_attrs(&mut bc)?;
        bc.skip_visibility()?;
        let f_name = bc.expect_ident()?;
        bc.expect_punct(':')?;
        let f_ty = parse_type_expr(&mut bc)?;
        if bc.peek().is_some_and(|t| t.is_punct(',')) {
            let _ = bc.next();
        }
        fields.push(FieldItem {
            name: f_name,
            attrs: f_attrs,
            ty: f_ty,
        });
    }
    Ok(TableItem {
        mod_path: mod_path.to_vec(),
        file: cur.file.to_owned(),
        name,
        attrs,
        fields,
    })
}

fn parse_enum_item(cur: &mut TokStream<'_>) -> Result<ChoiceItem, SchemaError> {
    let name = cur.expect_ident()?;
    if cur.peek().is_some_and(|t| t.is_punct('<')) {
        return Err(invalid_schema_at(
            Some(cur.file),
            None,
            None,
            "generic Choice enums are not supported",
        ));
    }
    let body = cur.collect_balanced('{', '}')?;
    let mut bc = TokStream::new(cur.file, body);
    let mut variants = Vec::new();
    while bc.peek().is_some() {
        let _ = parse_attrs(&mut bc)?;
        let v_name = bc.expect_ident()?;
        if bc
            .peek()
            .is_some_and(|t| t.is_punct('(') || t.is_punct('{') || t.is_punct('='))
        {
            return Err(invalid_schema_at(
                Some(cur.file),
                None,
                None,
                "Choice enum variants must be unit variants without discriminants",
            ));
        }
        if bc.peek().is_some_and(|t| t.is_punct(',')) {
            let _ = bc.next();
        }
        variants.push(v_name);
    }
    Ok(ChoiceItem {
        file: cur.file.to_owned(),
        name,
        variants,
    })
}

fn parse_app_macro(cur: &mut TokStream<'_>, mod_path: &[String]) -> Result<AppItem, SchemaError> {
    let body = if cur.peek().is_some_and(|t| t.is_punct('{')) {
        cur.collect_balanced('{', '}')?
    } else if cur.peek().is_some_and(|t| t.is_punct('(')) {
        cur.collect_balanced('(', ')')?
    } else {
        cur.collect_balanced('[', ']')?
    };
    let mut ac = TokStream::new(cur.file, body);
    let name = ac.expect_ident()?;
    let inner = ac.collect_balanced('{', '}')?;
    let mut ic = TokStream::new(cur.file, inner);
    let mut tables = Vec::new();
    let mut access = None;
    let mut seen_tables = false;
    while ic.peek().is_some() {
        let key = ic.expect_ident()?;
        ic.expect_punct(':')?;
        if key == "tables" {
            if seen_tables {
                return Err(invalid_schema("duplicate tables field in app!"));
            }
            seen_tables = true;
            let list = ic.collect_balanced('[', ']')?;
            let mut lc = TokStream::new(cur.file, list);
            while lc.peek().is_some() {
                tables.push(lc.parse_path()?);
                if lc.peek().is_some_and(|t| t.is_punct(',')) {
                    let _ = lc.next();
                } else {
                    break;
                }
            }
        } else if key == "access" {
            if access.is_some() {
                return Err(invalid_schema("duplicate access field in app!"));
            }
            access = Some(ic.expect_str()?);
        } else {
            return Err(invalid_schema("unknown field in app!"));
        }
        if ic.peek().is_some_and(|t| t.is_punct(',')) {
            let _ = ic.next();
        }
    }
    if !seen_tables || tables.is_empty() {
        return Err(invalid_schema("app! tables list must be non-empty"));
    }
    Ok(AppItem {
        mod_path: mod_path.to_vec(),
        name,
        tables,
        access,
    })
}

fn skip_item_tail(cur: &mut TokStream<'_>) -> Result<(), SchemaError> {
    while let Some(tok) = cur.peek() {
        if tok.is_punct(';') {
            let _ = cur.next();
            return Ok(());
        }
        if tok.is_punct('{') {
            cur.skip_balanced('{', '}')?;
            return Ok(());
        }
        let _ = cur.next();
    }
    Ok(())
}

fn load_module_tokens(
    child_base: &str,
    mod_name: &str,
    path_override: Option<&str>,
    files: &BTreeMap<String, String>,
) -> Result<(String, Vec<Tok>), SchemaError> {
    let (chosen, src) = if let Some(rel) = path_override {
        let norm_rel = normalize_path_str(rel)?;
        let candidate = join_rel(child_base, &norm_rel);
        let src = files
            .get(&candidate)
            .ok_or_else(|| invalid_schema("module file not found"))?;
        (candidate, src)
    } else {
        let p_file = join_rel(child_base, &format!("{mod_name}.rs"));
        let p_mod = join_rel(child_base, &format!("{mod_name}/mod.rs"));
        match (files.get(&p_file), files.get(&p_mod)) {
            (Some(_), Some(_)) => return Err(invalid_schema("ambiguous module file")),
            (None, None) => return Err(invalid_schema("missing module file")),
            (Some(src), None) => (p_file, src),
            (None, Some(src)) => (p_mod, src),
        }
    };
    let toks = Lexer::new(&chosen, src).lex_all()?;
    Ok((chosen, toks))
}

fn parse_module(
    file: &str,
    child_base: &str,
    mod_path: &[String],
    tokens: &[Tok],
    files: &BTreeMap<String, String>,
    out: &mut Extracted,
) -> Result<(), SchemaError> {
    let mut cur = TokStream::new(file, tokens);
    while cur.peek().is_some() {
        let (attrs, path_override) = parse_attrs(&mut cur)?;
        if is_cfg_test(&attrs) {
            skip_item_tail(&mut cur)?;
            continue;
        }
        cur.skip_visibility()?;
        let Some(tok) = cur.peek() else { break };
        if tok.is_kw("mod") {
            let _ = cur.next();
            let name = cur.expect_ident()?;
            let mut child_path = mod_path.to_vec();
            child_path.push(name.clone());
            if cur.peek().is_some_and(|t| t.is_punct(';')) {
                let _ = cur.next();
                let (child_file, child_toks) =
                    load_module_tokens(child_base, &name, path_override.as_deref(), files)?;
                let next_base = resolve_child_base(&child_file, false);
                parse_module(
                    &child_file,
                    &next_base,
                    &child_path,
                    &child_toks,
                    files,
                    out,
                )?;
            } else {
                let body = cur.collect_balanced('{', '}')?;
                let next_base = join_rel(child_base, &name);
                parse_module(file, &next_base, &child_path, body, files, out)?;
            }
        } else if tok.is_kw("use") {
            let _ = cur.next();
            let mut imports = BTreeMap::new();
            parse_use_tree(&mut cur, mod_path, &[], &mut imports)?;
            cur.expect_punct(';')?;
            out.modules
                .entry(mod_path.to_vec())
                .or_default()
                .imports
                .extend(imports);
        } else if tok.is_kw("struct") {
            let _ = cur.next();
            if has_derive(&attrs, "Table") {
                let item = parse_struct_item(&mut cur, mod_path, attrs)?;
                let mut key = mod_path.to_vec();
                key.push(item.name.clone());
                out.tables.insert(key, item);
            } else {
                skip_item_tail(&mut cur)?;
            }
        } else if tok.is_kw("enum") {
            let _ = cur.next();
            if has_derive(&attrs, "Choice") {
                let item = parse_enum_item(&mut cur)?;
                let mut key = mod_path.to_vec();
                key.push(item.name.clone());
                out.choices.insert(key, item);
            } else {
                skip_item_tail(&mut cur)?;
            }
        } else if tok.is_kw("app") && cur.peek_at(1).is_some_and(|t| t.is_punct('!')) {
            let _ = cur.next();
            let _ = cur.next();
            out.apps.push(parse_app_macro(&mut cur, mod_path)?);
        } else {
            skip_item_tail(&mut cur)?;
        }
    }
    Ok(())
}

fn resolve_symbol(
    extracted: &Extracted,
    from_mod: &[String],
    path: &NonEmptyPath,
    is_target: &mut dyn FnMut(&[String]) -> bool,
) {
    if matches!(path.first.as_str(), "crate" | "self" | "super") {
        if let Ok(abs) = resolve_use_prefix(from_mod, &path.first, &path.rest) {
            follow_reexports(extracted, abs, is_target);
        }
        return;
    }
    let mut local = from_mod.to_vec();
    local.push(path.first.clone());
    local.extend(path.rest.iter().cloned());
    if is_target(&local) {
        return;
    }
    if let Some(env) = extracted.modules.get(from_mod)
        && let Some(imported) = env.imports.get(&path.first)
    {
        let mut combined = imported.clone();
        combined.extend(path.rest.iter().cloned());
        follow_reexports(extracted, combined, is_target);
        return;
    }
    let _ = is_target(&path.to_vec());
}

fn follow_reexports(
    extracted: &Extracted,
    mut path: Vec<String>,
    is_target: &mut dyn FnMut(&[String]) -> bool,
) {
    let mut seen = BTreeSet::new();
    while !is_target(&path) {
        if !seen.insert(path.clone()) {
            return;
        }
        let (parent, leaf) = match path.as_slice() {
            [parent @ .., leaf] if !parent.is_empty() => (parent, leaf),
            _ => return,
        };
        let Some(env) = extracted.modules.get(parent) else {
            return;
        };
        let Some(next) = env.imports.get(leaf) else {
            return;
        };
        path.clone_from(next);
    }
}

fn set_once(flag: &mut bool, msg: &str) -> Result<(), SchemaError> {
    if *flag {
        return Err(invalid_schema(msg));
    }
    *flag = true;
    Ok(())
}

fn set_opt_once<T>(slot: &mut Option<T>, val: T, msg: &str) -> Result<(), SchemaError> {
    if slot.is_some() {
        return Err(invalid_schema(msg));
    }
    *slot = Some(val);
    Ok(())
}

fn parse_col_list(toks: &[Tok], file: &str) -> Result<Vec<String>, SchemaError> {
    let mut c = TokStream::new(file, toks);
    let mut cols = Vec::new();
    while c.peek().is_some() {
        cols.push(snake_case(&c.expect_ident()?));
        if c.peek().is_some_and(|t| t.is_punct(',')) {
            let _ = c.next();
        } else {
            break;
        }
    }
    Ok(cols)
}

fn apply_table_attrs(table: &mut AppTable, attrs: &[Attr], file: &str) -> Result<(), SchemaError> {
    for attr in attrs {
        if attr.name != "table" {
            continue;
        }
        let args = attr
            .args
            .as_ref()
            .ok_or_else(|| invalid_schema_at(Some(file), None, None, "expected #[table(...)]"))?;
        let mut c = TokStream::new(file, args);
        while c.peek().is_some() {
            let kw = c.expect_ident()?;
            match kw.as_str() {
                "people" => set_once(&mut table.is_people, "duplicate people attribute")?,
                "merge" => set_once(&mut table.merge, "duplicate merge attribute")?,
                "history" => {
                    c.expect_punct('=')?;
                    set_opt_once(
                        &mut table.history,
                        c.expect_str()?,
                        "duplicate history attribute",
                    )?;
                }
                "ttl" => {
                    c.expect_punct('=')?;
                    set_opt_once(&mut table.ttl, c.expect_str()?, "duplicate ttl attribute")?;
                }
                "unique" => {
                    let inner = c.collect_balanced('(', ')')?;
                    table.unique_groups.push(parse_col_list(inner, file)?);
                }
                "index" => {
                    let inner = c.collect_balanced('(', ')')?;
                    let cols = parse_col_list(inner, file)?;
                    let name = format!("index_{}_{}", table.name, cols.join("_"));
                    table.indexes.push(AppIndex {
                        name,
                        unique: false,
                        columns: cols,
                    });
                }
                "search" => {
                    let inner = c.collect_balanced('(', ')')?;
                    table.search.push(NamedSpec {
                        name: None,
                        columns: parse_col_list(inner, file)?,
                    });
                }
                "meaning" => {
                    let inner = c.collect_balanced('(', ')')?;
                    let mut mc = TokStream::new(file, inner);
                    let mut from = Vec::new();
                    let mut size = 0_u32;
                    while mc.peek().is_some() {
                        let k = mc.expect_ident()?;
                        if k == "from" {
                            let f_inner = mc.collect_balanced('(', ')')?;
                            from = parse_col_list(f_inner, file)?;
                        } else if k == "size" {
                            mc.expect_punct('=')?;
                            let Some(Tok {
                                kind: TokKind::Int(n),
                                ..
                            }) = mc.next()
                            else {
                                return Err(invalid_schema("meaning size must be integer"));
                            };
                            size = u32::try_from(*n)
                                .map_err(|_| invalid_schema("meaning size overflow"))?;
                        } else {
                            return Err(invalid_schema("unknown meaning argument"));
                        }
                        if mc.peek().is_some_and(|t| t.is_punct(',')) {
                            let _ = mc.next();
                        }
                    }
                    table.meaning.push(MeaningSpec {
                        name: None,
                        from,
                        size,
                    });
                }
                _ => return Err(invalid_schema("unknown #[table(...)] option")),
            }
            if c.peek().is_some_and(|t| t.is_punct(',')) {
                let _ = c.next();
            }
        }
    }
    Ok(())
}

struct FieldFlags {
    is_key: bool,
    unique: bool,
    prot: ColumnProtection,
    merge_mode: Option<MergeMode>,
    never_log: bool,
    link_delete_with: Option<bool>,
}

fn parse_field_flags(attrs: &[Attr], file: &str) -> Result<FieldFlags, SchemaError> {
    let mut flags = FieldFlags {
        is_key: false,
        unique: false,
        prot: ColumnProtection {
            sealed: false,
            personal: false,
            personal_by: None,
            can_hide: false,
        },
        merge_mode: None,
        never_log: false,
        link_delete_with: None,
    };
    for attr in attrs {
        match attr.name.as_str() {
            "key" => set_once(&mut flags.is_key, "duplicate key attribute")?,
            "unique" => set_once(&mut flags.unique, "duplicate unique attribute")?,
            "sealed" => set_once(&mut flags.prot.sealed, "duplicate sealed attribute")?,
            "can_hide" => set_once(&mut flags.prot.can_hide, "duplicate can_hide attribute")?,
            "never_log" => set_once(&mut flags.never_log, "duplicate never_log attribute")?,
            "personal" => {
                set_once(&mut flags.prot.personal, "duplicate personal attribute")?;
                if let Some(args) = &attr.args {
                    let mut c = TokStream::new(file, args);
                    let k = c.expect_ident()?;
                    if k != "by" {
                        return Err(invalid_schema("expected #[personal(by = col)]"));
                    }
                    c.expect_punct('=')?;
                    flags.prot.personal_by = Some(snake_case(&c.expect_ident()?));
                }
            }
            "link" => {
                let mut delete_with = false;
                if let Some(args) = &attr.args {
                    let mut c = TokStream::new(file, args);
                    if c.expect_ident()? == "delete_with" {
                        delete_with = true;
                    } else {
                        return Err(invalid_schema("unknown #[link] option"));
                    }
                }
                set_opt_once(
                    &mut flags.link_delete_with,
                    delete_with,
                    "duplicate link attribute",
                )?;
            }
            "merge" => {
                let mode = match &attr.args {
                    None => MergeMode::Value,
                    Some(args) => {
                        let mut c = TokStream::new(file, args);
                        if c.expect_ident()? == "count" {
                            MergeMode::Count
                        } else {
                            return Err(invalid_schema("unknown #[merge] mode"));
                        }
                    }
                };
                set_opt_once(&mut flags.merge_mode, mode, "duplicate merge attribute")?;
            }
            "doc" | "allow" | "warn" | "deny" | "forbid" | "expect" | "cfg_attr" => {}
            _ => return Err(invalid_schema("unknown field attribute")),
        }
    }
    Ok(flags)
}

fn last_seg(ty: &TypeExpr) -> &str {
    ty.path.last()
}

fn resolve_scalar_type(ty: &TypeExpr) -> Result<Option<ScalarType>, SchemaError> {
    if ty.args.is_empty() {
        return Ok(match last_seg(ty) {
            "bool" => Some(ScalarType::Bool),
            "i64" => Some(ScalarType::Int),
            "f64" => Some(ScalarType::Float),
            "Date" => Some(ScalarType::Date),
            "Time" => Some(ScalarType::Time),
            "String" => Some(ScalarType::Text),
            _ => None,
        });
    }
    if last_seg(ty) == "Decimal"
        && let [TypeArg::Int(scale)] = ty.args.as_slice()
    {
        let sc = u8::try_from(*scale).map_err(|_| invalid_schema("decimal scale exceeds 38"))?;
        if sc > Decimal::MAX_SCALE {
            return Err(invalid_schema("decimal scale exceeds 38"));
        }
        return Ok(Some(ScalarType::Decimal { scale: sc }));
    }
    if last_seg(ty) == "Vec"
        && let [TypeArg::Type(inner)] = ty.args.as_slice()
        && last_seg(inner) == "u8"
        && inner.args.is_empty()
    {
        return Ok(Some(ScalarType::Bytes));
    }
    Ok(None)
}

fn resolve_inner_type(
    ty: &TypeExpr,
    mod_path: &[String],
    extracted: &Extracted,
    used_choices: &mut BTreeMap<String, ChoiceDef>,
) -> Result<AppColumnType, SchemaError> {
    if last_seg(ty) == "JsonValue" && ty.args.is_empty() {
        return Ok(AppColumnType::Core(ColumnType::Json));
    }
    if let Some(s) = resolve_scalar_type(ty)? {
        return Ok(AppColumnType::Core(ColumnType::Scalar(s)));
    }
    if last_seg(ty) == "Vec"
        && let [TypeArg::Type(raw_elem)] = ty.args.as_slice()
    {
        let elem = if last_seg(raw_elem) == "Option"
            && let [TypeArg::Type(inner)] = raw_elem.args.as_slice()
        {
            inner
        } else {
            raw_elem
        };
        if last_seg(elem) == "Link" {
            return Err(invalid_schema("Vec<Link<T>> is not supported"));
        }
        let s = resolve_scalar_type(elem)?
            .ok_or_else(|| invalid_schema("unsupported Vec element type"))?;
        return Ok(AppColumnType::Core(ColumnType::Array(s)));
    }
    if (last_seg(ty) == "Id" || last_seg(ty) == "Link")
        && let [TypeArg::Type(target)] = ty.args.as_slice()
    {
        let mut tbl = None;
        resolve_symbol(extracted, mod_path, &target.path, &mut |p| {
            tbl = extracted.tables.get(p);
            tbl.is_some()
        });
        let tbl = tbl.ok_or_else(|| invalid_schema("unknown Id/Link target table"))?;
        let name = snake_case(&tbl.name);
        return Ok(if last_seg(ty) == "Id" {
            AppColumnType::Id(name)
        } else {
            AppColumnType::Link(name)
        });
    }
    if ty.args.is_empty() {
        let mut ch = None;
        resolve_symbol(extracted, mod_path, &ty.path, &mut |p| {
            ch = extracted.choices.get(p);
            ch.is_some()
        });
        if let Some(ch) = ch {
            if ch.variants.is_empty() {
                return Err(invalid_schema_at(
                    Some(&ch.file),
                    None,
                    None,
                    "Choice enum has no variants",
                ));
            }
            let c_name = snake_case(&ch.name);
            let variants: Vec<String> = ch.variants.iter().map(|v| snake_case(v)).collect();
            used_choices.insert(
                c_name.clone(),
                ChoiceDef {
                    name: c_name.clone(),
                    variants,
                },
            );
            return Ok(AppColumnType::Choice(c_name));
        }
    }
    Err(invalid_schema("unsupported field type"))
}

fn build_table(
    item: &TableItem,
    extracted: &Extracted,
    used_choices: &mut BTreeMap<String, ChoiceDef>,
) -> Result<AppTable, SchemaError> {
    let mut table = AppTable {
        name: snake_case(&item.name),
        shared: false,
        is_people: false,
        history: None,
        ttl: None,
        merge: false,
        columns: Vec::new(),
        unique_groups: Vec::new(),
        indexes: Vec::new(),
        links: Vec::new(),
        search: Vec::new(),
        meaning: Vec::new(),
    };
    apply_table_attrs(&mut table, &item.attrs, &item.file)?;
    for field in &item.fields {
        let flags = parse_field_flags(&field.attrs, &item.file)?;
        let (is_guarded, after_guard) = if last_seg(&field.ty) == "Guarded"
            && let [TypeArg::Type(inner)] = field.ty.args.as_slice()
        {
            (true, inner)
        } else {
            (false, &field.ty)
        };
        let (optional, inner_ty) = if last_seg(after_guard) == "Option"
            && let [TypeArg::Type(inner)] = after_guard.args.as_slice()
        {
            (true, inner)
        } else {
            (false, after_guard)
        };
        if last_seg(inner_ty) == "Guarded" {
            return Err(invalid_schema("Option<Guarded<T>> is not allowed"));
        }
        if is_guarded != flags.prot.requires_guarded() {
            return Err(invalid_schema(
                "Guarded<T> must match #[personal] or #[can_hide]",
            ));
        }
        let col_name = snake_case(&field.name);
        let col_ty = resolve_inner_type(inner_ty, &item.mod_path, extracted, used_choices)?;
        if let Some(delete_with) = flags.link_delete_with {
            let AppColumnType::Link(target_table) = &col_ty else {
                return Err(invalid_schema("#[link] requires a Link<T> field"));
            };
            table.links.push(AppLink {
                name: col_name.clone(),
                target_table: target_table.clone(),
                source_columns: vec![col_name.clone()],
                delete_with,
            });
        }
        table.columns.push(AppColumn {
            name: col_name,
            ty: col_ty,
            optional,
            is_key: flags.is_key,
            unique: flags.unique,
            protection: flags.prot,
            merge_mode: flags.merge_mode,
            never_log: flags.never_log,
        });
    }
    Ok(table)
}

/// Extracts an `AppSchema` directly from in-memory Rust `SourceFile` entries without `rustc`.
pub fn extract_schema_from_sources(
    sources: &[SourceFile],
    app_name: Option<&str>,
) -> Result<AppSchema, SchemaError> {
    let mut files = BTreeMap::new();
    for src in sources {
        let norm = normalize_path_str(&src.path)?;
        if norm.starts_with("tests/") {
            continue;
        }
        files.insert(norm, src.contents.clone());
    }
    let (entry, entry_src) = if let Some(s) = files.get("src/lib.rs") {
        ("src/lib.rs", s)
    } else if let Some(s) = files.get("src/main.rs") {
        ("src/main.rs", s)
    } else {
        return Err(invalid_schema(
            "missing src/lib.rs or src/main.rs entry point",
        ));
    };
    let entry_toks = Lexer::new(entry, entry_src).lex_all()?;
    let root_base = resolve_child_base(entry, true);
    let mut extracted = Extracted::default();
    parse_module(entry, &root_base, &[], &entry_toks, &files, &mut extracted)?;

    let app = match app_name {
        None => match extracted.apps.as_slice() {
            [only] => only,
            _ => return Err(invalid_schema("expected exactly one app! block")),
        },
        Some(want) => {
            let mut matched = extracted.apps.iter().filter(|a| a.name == want);
            let first = matched
                .next()
                .ok_or_else(|| invalid_schema("named app! block not found"))?;
            if matched.next().is_some() {
                return Err(invalid_schema("duplicate named app! block"));
            }
            first
        }
    };

    let mut seen_keys = BTreeSet::new();
    let mut used_choices = BTreeMap::new();
    let mut tables = Vec::with_capacity(app.tables.len());
    for raw_ref in &app.tables {
        let mut found = None;
        resolve_symbol(&extracted, &app.mod_path, raw_ref, &mut |p| {
            found = extracted.tables.get_key_value(p);
            found.is_some()
        });
        let Some((key, item)) = found else {
            return Err(invalid_schema("app! references unknown table"));
        };
        if !seen_keys.insert(key.clone()) {
            return Err(invalid_schema("duplicate table entry in app!"));
        }
        tables.push(build_table(item, &extracted, &mut used_choices)?);
    }

    let schema = AppSchema {
        schema_version: 1,
        choices: used_choices.into_values().collect(),
        tables,
        access_file: app.access.clone(),
    };
    schema.validate()?;
    Ok(schema)
}

struct TempGuard(Option<PathBuf>);

impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            drop(fs::remove_file(path));
        }
    }
}

fn io_res<T>(path: &Path, res: std::io::Result<T>) -> Result<T, SchemaError> {
    res.map_err(|e| SchemaError::io(path.to_string_lossy(), e))
}

fn check_inside_root(full: &Path, canon_root: &Path) -> Result<PathBuf, SchemaError> {
    let canon = io_res(full, fs::canonicalize(full))?;
    if !canon.starts_with(canon_root) {
        return Err(invalid_schema("path escapes crate root via symlink"));
    }
    Ok(canon)
}

fn read_source_checked(
    crate_root: &Path,
    canon_root: &Path,
    rel: &str,
) -> Result<String, SchemaError> {
    let full = crate_root.join(rel);
    let canon = check_inside_root(&full, canon_root)?;
    io_res(Path::new(rel), fs::read_to_string(&canon))
}

fn path_present(path: &Path) -> bool {
    path.exists() || fs::symlink_metadata(path).is_ok()
}

fn collect_disk_mods(
    crate_root: &Path,
    canon_root: &Path,
    file: &str,
    child_base: &str,
    tokens: &[Tok],
    out: &mut BTreeMap<String, String>,
) -> Result<(), SchemaError> {
    let mut cur = TokStream::new(file, tokens);
    while cur.peek().is_some() {
        let (attrs, path_override) = parse_attrs(&mut cur)?;
        if is_cfg_test(&attrs) {
            skip_item_tail(&mut cur)?;
            continue;
        }
        cur.skip_visibility()?;
        let Some(tok) = cur.peek() else { break };
        if tok.is_kw("mod") {
            let _ = cur.next();
            let name = cur.expect_ident()?;
            if cur.peek().is_some_and(|t| t.is_punct(';')) {
                let _ = cur.next();
                let child = if let Some(rel) = path_override.as_deref() {
                    let norm_rel = normalize_path_str(rel)?;
                    join_rel(child_base, &norm_rel)
                } else {
                    let p_file = join_rel(child_base, &format!("{name}.rs"));
                    let p_mod = join_rel(child_base, &format!("{name}/mod.rs"));
                    let has_file = path_present(&crate_root.join(&p_file));
                    let has_mod = path_present(&crate_root.join(&p_mod));
                    match (has_file, has_mod) {
                        (true, true) => return Err(invalid_schema("ambiguous module file")),
                        (true, false) => p_file,
                        (false, _) => p_mod,
                    }
                };
                collect_disk_sources(crate_root, canon_root, &child, false, out)?;
            } else {
                let body = cur.collect_balanced('{', '}')?;
                let next_base = join_rel(child_base, &name);
                collect_disk_mods(crate_root, canon_root, file, &next_base, body, out)?;
            }
        } else {
            skip_item_tail(&mut cur)?;
        }
    }
    Ok(())
}

fn collect_disk_sources(
    crate_root: &Path,
    canon_root: &Path,
    file: &str,
    is_root: bool,
    out: &mut BTreeMap<String, String>,
) -> Result<(), SchemaError> {
    if out.contains_key(file) {
        return Ok(());
    }
    let contents = read_source_checked(crate_root, canon_root, file)?;
    let toks = Lexer::new(file, &contents).lex_all()?;
    out.insert(file.to_owned(), contents);
    let child_base = resolve_child_base(file, is_root);
    collect_disk_mods(crate_root, canon_root, file, &child_base, &toks, out)
}

fn check_access_file_no_escape(
    crate_root: &Path,
    canon_root: &Path,
    rel: &str,
) -> Result<(), SchemaError> {
    let full = crate_root.join(rel);
    for ancestor in full.ancestors() {
        if fs::symlink_metadata(ancestor).is_ok() {
            let _ = check_inside_root(ancestor, canon_root)?;
            break;
        }
    }
    Ok(())
}

fn atomic_write(out_path: &Path, bytes: &[u8]) -> Result<(), SchemaError> {
    let parent = match out_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    io_res(parent, fs::create_dir_all(parent))?;
    let seq = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| Duration::as_nanos(&d));
    let tmp_path = parent.join(format!(
        ".lotaki-schema-{}-{nanos}-{seq}.tmp",
        std::process::id()
    ));
    let mut tmp_file = io_res(
        &tmp_path,
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path),
    )?;
    let mut guard = TempGuard(Some(tmp_path.clone()));
    let write_res = tmp_file
        .write_all(bytes)
        .and_then(|()| tmp_file.sync_all())
        .and_then(|()| {
            drop(tmp_file);
            fs::rename(&tmp_path, out_path)
        });
    io_res(out_path, write_res)?;
    guard.0 = None;
    let dir = io_res(parent, File::open(parent))?;
    io_res(parent, dir.sync_all())
}

/// Extracts an `AppSchema` from `crate_root` and atomically writes canonical bytes to `out_path`.
pub fn write_schema_file(
    crate_root: &Path,
    app_name: Option<&str>,
    out_path: &Path,
) -> Result<AppSchema, SchemaError> {
    let canon_root = io_res(crate_root, fs::canonicalize(crate_root))?;
    let entry = if path_present(&crate_root.join("src/lib.rs")) {
        "src/lib.rs"
    } else {
        "src/main.rs"
    };
    let mut disk_files = BTreeMap::new();
    collect_disk_sources(crate_root, &canon_root, entry, true, &mut disk_files)?;
    let sources: Vec<SourceFile> = disk_files
        .into_iter()
        .map(|(path, contents)| SourceFile { path, contents })
        .collect();
    let schema = extract_schema_from_sources(&sources, app_name)?;
    if let Some(rel) = &schema.access_file {
        check_access_file_no_escape(crate_root, &canon_root, rel)?;
    }
    let bytes = encode_schema_file_unchecked(&schema);
    atomic_write(out_path, &bytes)?;
    Ok(schema)
}
