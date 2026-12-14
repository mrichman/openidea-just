//! One pass over a justfile: highlight tokens, the items it declares, the
//! names it uses and the syntax problems it has.
//!
//! The scanner follows just's own lexer closely enough for an editor: it is
//! line based (recipe bodies are the indented lines after a recipe header),
//! newlines inside `(`, `[` and `{` continue a line, and strings may span
//! lines. It never fails: anything it does not understand becomes a problem
//! and scanning carries on with the next line.

use crate::builtins;
use openidea_plugin::syntax::Highlight;
use std::ops::Range;

pub type Span = Range<usize>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Recipe(usize),
    Function(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamKind {
    Plain,
    /// `*name`: zero or more.
    Star,
    /// `+name`: one or more.
    Plus,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub span: Span,
    pub kind: ParamKind,
    pub exported: bool,
    pub default: Option<Span>,
}

#[derive(Clone, Debug)]
pub struct Recipe {
    pub name: String,
    pub span: Span,
    /// The header line(s).
    pub header: Span,
    /// From the name to the end of the last body line.
    pub extent: Span,
    pub quiet: bool,
    pub params: Vec<Param>,
    pub attrs: Vec<usize>,
    pub doc: Option<String>,
    /// `#!` line of a shebang recipe and the interpreter it names.
    pub shebang: Option<(Span, String)>,
    /// Body text without indentation, sigils and interpolations.
    pub segments: Vec<Span>,
    /// Segments of linewise lines that are shell comments.
    pub comment_segments: Vec<Span>,
}

impl Recipe {
    pub fn signature(&self) -> String {
        let mut s = self.name.clone();
        for p in &self.params {
            s.push(' ');
            match p.kind {
                ParamKind::Star => s.push('*'),
                ParamKind::Plus => s.push('+'),
                ParamKind::Plain => {}
            }
            if p.exported {
                s.push('$');
            }
            s.push_str(&p.name);
            if p.default.is_some() {
                s.push_str("=…");
            }
        }
        s
    }

    /// Minimum and maximum number of arguments (`None`: unbounded).
    pub fn arity(&self) -> (usize, Option<usize>) {
        let mut min = 0;
        let mut max = Some(0);
        for p in &self.params {
            match p.kind {
                ParamKind::Plain => {
                    if p.default.is_none() {
                        min += 1;
                    }
                    max = max.map(|m| m + 1);
                }
                ParamKind::Plus => {
                    if p.default.is_none() {
                        min += 1;
                    }
                    max = None;
                }
                ParamKind::Star => max = None,
            }
        }
        (min, max)
    }
}

#[derive(Clone, Debug)]
pub struct Assignment {
    pub name: String,
    pub span: Span,
    pub export: bool,
    pub value: Span,
    pub attrs: Vec<usize>,
    pub line: Span,
}

#[derive(Clone, Debug)]
pub struct Alias {
    pub name: String,
    pub span: Span,
    pub attrs: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingValue {
    /// `set name`
    Implicit,
    Bool(bool),
    Str(String),
    List(Vec<String>),
    Other,
}

#[derive(Clone, Debug)]
pub struct SettingItem {
    pub name: String,
    pub span: Span,
    pub value: SettingValue,
    pub value_span: Option<Span>,
    pub attrs: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub optional: bool,
    /// The path as written, when it is a plain string.
    pub path: Option<String>,
    pub literal: Span,
}

#[derive(Clone, Debug)]
pub struct Module {
    pub name: String,
    pub span: Span,
    pub path: Option<String>,
    pub literal: Option<Span>,
}

#[derive(Clone, Debug)]
pub struct FunctionDef {
    pub name: String,
    pub span: Span,
    pub params: Vec<(String, Span)>,
    pub value: Span,
}

/// A variable (or constant) used in an expression.
#[derive(Clone, Debug)]
pub struct Ref {
    pub name: String,
    pub span: Span,
    pub scope: Scope,
}

#[derive(Clone, Debug)]
pub struct Call {
    pub name: String,
    pub span: Span,
    pub argc: usize,
}

/// A recipe named by a dependency or an alias.
#[derive(Clone, Debug)]
pub struct RecipeRef {
    pub name: String,
    pub span: Span,
    /// Arguments passed; `None` for aliases and splats.
    pub argc: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct AttrUse {
    pub name: String,
    pub span: Span,
    /// The plain string arguments, in order.
    pub strings: Vec<String>,
    pub has_args: bool,
}

#[derive(Clone, Debug)]
pub struct Problem {
    pub span: Span,
    pub message: String,
    pub code: &'static str,
}

#[derive(Default, Debug)]
pub struct Analysis {
    pub tokens: Vec<(Span, Highlight)>,
    pub recipes: Vec<Recipe>,
    pub assignments: Vec<Assignment>,
    pub aliases: Vec<Alias>,
    pub settings: Vec<SettingItem>,
    pub imports: Vec<Import>,
    pub modules: Vec<Module>,
    pub functions: Vec<FunctionDef>,
    pub attributes: Vec<AttrUse>,
    pub refs: Vec<Ref>,
    pub calls: Vec<Call>,
    pub recipe_refs: Vec<RecipeRef>,
    /// Line comments outside recipe bodies, for folding.
    pub comment_lines: Vec<Span>,
    pub problems: Vec<Problem>,
}

impl Analysis {
    /// Whether a boolean setting is on (`set name` or `set name := true`).
    pub fn flag(&self, name: &str) -> bool {
        self.settings.iter().any(|s| {
            s.name == name && matches!(s.value, SettingValue::Implicit | SettingValue::Bool(true))
        })
    }

    pub fn recipe(&self, name: &str) -> Option<&Recipe> {
        self.recipes.iter().find(|r| r.name == name)
    }

    pub fn assignment(&self, name: &str) -> Option<&Assignment> {
        self.assignments.iter().find(|a| a.name == name)
    }

    pub fn attrs<'a>(&'a self, ids: &'a [usize]) -> impl Iterator<Item = &'a AttrUse> + 'a {
        ids.iter().filter_map(|&i| self.attributes.get(i))
    }

    pub fn has_attr(&self, ids: &[usize], name: &str) -> bool {
        self.attrs(ids).any(|a| a.name == name)
    }
}

pub fn analyze(text: &str) -> Analysis {
    let mut a = Analyzer {
        text,
        b: text.as_bytes(),
        out: Analysis::default(),
    };
    a.run();
    a.out.tokens.sort_by_key(|(s, _)| s.start);
    a.out
}

// ---------------------------------------------------------------------------
// Lexer

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum T {
    Name,
    Str,
    Backtick,
    Comment,
    Op,
    Error,
}

#[derive(Clone, Debug)]
struct Tok {
    t: T,
    span: Span,
    /// Strings and backticks: closed.
    closed: bool,
}

const OPS2: &[&str] = &[
    "&&", "||", "==", "!=", "=~", "!~", ":=", "::", "++", "{{", "}}",
];
const OPS1: &[u8] = b":=+/!,()[]{}@*$?";
const BINOPS: &[&str] = &["+", "++", "/", "==", "!=", "=~", "!~", "&&", "||"];

fn is_name_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_name_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

struct Analyzer<'a> {
    text: &'a str,
    b: &'a [u8],
    out: Analysis,
}

impl<'a> Analyzer<'a> {
    fn eol(&self, from: usize) -> usize {
        self.b[from..]
            .iter()
            .position(|&c| c == b'\n')
            .map_or(self.b.len(), |i| from + i)
    }

    fn after_eol(&self, eol: usize) -> usize {
        (eol + 1).min(self.b.len())
    }

    fn char_len(&self, at: usize) -> usize {
        self.text[at..].chars().next().map_or(1, char::len_utf8)
    }

    fn hl(&mut self, span: Span, kind: Highlight) {
        if span.start < span.end {
            self.out.tokens.push((span, kind));
        }
    }

    fn problem(&mut self, span: Span, code: &'static str, message: impl Into<String>) {
        self.out.problems.push(Problem {
            span,
            message: message.into(),
            code,
        });
    }

    fn s(&self, span: &Span) -> &'a str {
        &self.text[span.clone()]
    }

    /// End of a string literal starting at `at` (at the quote), and whether
    /// it is closed. `format`: `{{ … }}` inside is an expression.
    fn string_end(&self, at: usize, format: bool) -> (usize, bool) {
        let b = self.b;
        let q = b[at];
        let triple = b.len() >= at + 3 && b[at + 1] == q && b[at + 2] == q;
        let open = if triple { 3 } else { 1 };
        let mut i = at + open;
        let cooked = q == b'"';
        while i < b.len() {
            if cooked && b[i] == b'\\' {
                i += 2;
                continue;
            }
            if format && b[i..].starts_with(b"{{{{") {
                i += 4;
                continue;
            }
            if format && b[i..].starts_with(b"{{") {
                let (_, end, _) = self.lex_interpolation(i + 2, b.len());
                i = end;
                continue;
            }
            if b[i] == q && (!triple || b[i..].starts_with(&[q, q, q])) {
                return (i + open, true);
            }
            if !triple && q == b'`' && b[i] == b'\n' {
                break;
            }
            i += 1;
        }
        // Unterminated: stop at the end of the opening line so one stray
        // quote doesn't swallow the rest of the file.
        (self.eol(at), false)
    }

    /// Lexes one token at `i` (not whitespace).
    fn token(&self, i: usize) -> Tok {
        let b = self.b;
        let c = b[i];
        if c == b'#' {
            return Tok {
                t: T::Comment,
                span: i..self.eol(i),
                closed: true,
            };
        }
        if is_name_start(c) {
            let mut j = i + 1;
            while j < b.len() && is_name_char(b[j]) {
                j += 1;
            }
            // `x'…'` (shell-expanded) and `f'…'` (format) strings.
            if j == i + 1
                && (c == b'x' || c == b'f')
                && j < b.len()
                && (b[j] == b'\'' || b[j] == b'"')
            {
                let (end, closed) = self.string_end(j, c == b'f');
                return Tok {
                    t: T::Str,
                    span: i..end,
                    closed,
                };
            }
            return Tok {
                t: T::Name,
                span: i..j,
                closed: true,
            };
        }
        if c == b'\'' || c == b'"' {
            let (end, closed) = self.string_end(i, false);
            return Tok {
                t: T::Str,
                span: i..end,
                closed,
            };
        }
        if c == b'`' {
            let (end, closed) = self.string_end(i, false);
            return Tok {
                t: T::Backtick,
                span: i..end,
                closed,
            };
        }
        for op in OPS2 {
            if b[i..].starts_with(op.as_bytes()) {
                return Tok {
                    t: T::Op,
                    span: i..i + 2,
                    closed: true,
                };
            }
        }
        if OPS1.contains(&c) {
            return Tok {
                t: T::Op,
                span: i..i + 1,
                closed: true,
            };
        }
        Tok {
            t: T::Error,
            span: i..i + self.char_len(i),
            closed: true,
        }
    }

    /// Tokens of a logical line starting at `from`; returns them and the
    /// offset after the line's newline. Newlines inside brackets continue.
    fn lex_line(&self, from: usize) -> (Vec<Tok>, usize) {
        let b = self.b;
        let mut toks = Vec::new();
        let mut depth = 0usize;
        let mut i = from;
        while i < b.len() {
            let c = b[i];
            if c == b'\n' {
                if depth == 0 {
                    return (toks, i + 1);
                }
                i += 1;
                continue;
            }
            if c == b' ' || c == b'\t' || c == b'\r' {
                i += 1;
                continue;
            }
            if c == b'\\' && b.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            let tok = self.token(i);
            if tok.t == T::Op {
                match &self.text[tok.span.clone()] {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
            i = tok.span.end.max(i + 1);
            toks.push(tok);
        }
        (toks, b.len())
    }

    /// Tokens of an interpolation whose `{{` ends at `from`, up to its `}}`
    /// or `limit`. Returns the tokens, the offset after `}}` and whether it
    /// was closed.
    fn lex_interpolation(&self, from: usize, limit: usize) -> (Vec<Tok>, usize, bool) {
        let b = self.b;
        let mut toks = Vec::new();
        let mut braces = 0usize;
        let mut i = from;
        while i < limit {
            let c = b[i];
            if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' {
                i += 1;
                continue;
            }
            if braces == 0 && b[i..].starts_with(b"}}") {
                return (toks, i + 2, true);
            }
            let mut tok = self.token(i);
            if tok.t == T::Comment {
                // `#` has no meaning inside an interpolation.
                tok = Tok {
                    t: T::Error,
                    span: i..i + 1,
                    closed: true,
                };
            }
            if tok.t == T::Op {
                match &self.text[tok.span.clone()] {
                    "{" => braces += 1,
                    "}" => braces = braces.saturating_sub(1),
                    "}}" if braces > 0 => {
                        braces -= 1;
                        tok.span = i..i + 1;
                    }
                    _ => {}
                }
            }
            if tok.span.end > limit {
                tok.span.end = limit;
            }
            i = tok.span.end.max(i + 1);
            toks.push(tok);
        }
        (toks, limit, false)
    }

    // -----------------------------------------------------------------------
    // Items

    fn run(&mut self) {
        let len = self.b.len();
        let mut pos = 0;
        let mut attrs: Vec<usize> = Vec::new();
        // The comment right above the current item: (token index, text).
        let mut doc: Option<(usize, String)> = None;
        while pos < len {
            let eol = self.eol(pos);
            let line = &self.text[pos..eol];
            if line.trim().is_empty() {
                pos = self.after_eol(eol);
                doc = None;
                continue;
            }
            let c = self.b[pos];
            if c == b' ' || c == b'\t' {
                let start = pos + (line.len() - line.trim_start().len());
                self.problem(
                    start..eol,
                    "unexpected-indent",
                    "Unexpected indentation: recipe lines must follow a recipe header",
                );
                pos = self.after_eol(eol);
                continue;
            }
            if c == b'#' {
                let end = self.text[pos..eol].trim_end().len() + pos;
                let kind = if line.starts_with("#!") && pos == 0 {
                    Highlight::Macro
                } else {
                    Highlight::Comment
                };
                self.out.comment_lines.push(pos..end);
                doc = Some((self.out.tokens.len(), line[1..].trim().to_owned()));
                self.hl(pos..end, kind);
                pos = self.after_eol(eol);
                continue;
            }
            let (toks, next) = self.lex_line(pos);
            if c == b'[' {
                self.attribute_line(&toks, &mut attrs);
                pos = next;
                continue;
            }
            let taken = std::mem::take(&mut attrs);
            let recipe = self.item(&toks, pos..next, taken, doc.take());
            pos = next;
            if let Some(r) = recipe {
                pos = self.body(r, pos);
            }
        }
    }

    /// Highlights comments and reports unterminated strings and stray
    /// characters among `toks`.
    fn trivia(&mut self, toks: &[Tok]) {
        for t in toks {
            match t.t {
                T::Comment => self.hl(t.span.clone(), Highlight::Comment),
                T::Error => self.problem(
                    t.span.clone(),
                    "syntax",
                    format!("Unexpected character `{}`", &self.text[t.span.clone()]),
                ),
                _ => {}
            }
        }
    }

    fn attribute_line(&mut self, toks: &[Tok], out: &mut Vec<usize>) {
        self.trivia(toks);
        let toks: Vec<Tok> = toks.iter().filter(|t| t.t != T::Comment).cloned().collect();
        let mut i = 0;
        while i < toks.len() {
            let t = &toks[i];
            let s = self.s(&t.span);
            match (t.t, s) {
                (T::Op, "[" | "]" | ",") => {
                    self.hl(t.span.clone(), Highlight::Punctuation);
                    i += 1;
                }
                (T::Name, _) => {
                    self.hl(t.span.clone(), Highlight::Attribute);
                    let mut attr = AttrUse {
                        name: s.to_owned(),
                        span: t.span.clone(),
                        strings: Vec::new(),
                        has_args: false,
                    };
                    i += 1;
                    if i < toks.len() && self.s(&toks[i].span) == ":" {
                        // `[group: 'name']`
                        self.hl(toks[i].span.clone(), Highlight::Punctuation);
                        i += 1;
                        attr.has_args = true;
                        if i < toks.len() {
                            let end = self.value_end(&toks, i);
                            self.collect_strings(&toks[i..end], &mut attr.strings);
                            self.expr(&toks[i..end], Scope::Global);
                            i = end;
                        }
                    } else if i < toks.len() && self.s(&toks[i].span) == "(" {
                        let close = self.matching(&toks, i);
                        self.hl(toks[i].span.clone(), Highlight::Punctuation);
                        attr.has_args = true;
                        let mut j = i + 1;
                        while j < close {
                            // `key=value` arguments of `[arg(…)]`.
                            if toks[j].t == T::Name
                                && j + 1 < close
                                && self.s(&toks[j + 1].span) == "="
                            {
                                self.hl(toks[j].span.clone(), Highlight::Property);
                                self.hl(toks[j + 1].span.clone(), Highlight::Operator);
                                j += 2;
                                continue;
                            }
                            if self.s(&toks[j].span) == "," {
                                self.hl(toks[j].span.clone(), Highlight::Punctuation);
                                j += 1;
                                continue;
                            }
                            let end = self.expression_end(&toks[..close], j).max(j + 1);
                            self.collect_strings(&toks[j..end], &mut attr.strings);
                            self.expr(&toks[j..end], Scope::Global);
                            j = end;
                        }
                        if close < toks.len() {
                            self.hl(toks[close].span.clone(), Highlight::Punctuation);
                        }
                        i = close + 1;
                    }
                    out.push(self.out.attributes.len());
                    self.out.attributes.push(attr);
                }
                _ => {
                    self.problem(t.span.clone(), "syntax", "Expected an attribute name");
                    i += 1;
                }
            }
        }
    }

    fn collect_strings(&self, toks: &[Tok], out: &mut Vec<String>) {
        if let [t] = toks
            && t.t == T::Str
            && let Some(v) = string_value(self.s(&t.span))
        {
            out.push(v);
        }
    }

    /// One top-level item; returns the recipe index when it is a recipe.
    fn item(
        &mut self,
        toks: &[Tok],
        line: Span,
        attrs: Vec<usize>,
        doc: Option<(usize, String)>,
    ) -> Option<usize> {
        self.trivia(toks);
        let toks: Vec<Tok> = toks.iter().filter(|t| t.t != T::Comment).cloned().collect();
        let first = toks.first()?;
        let s = |i: usize| toks.get(i).map_or("", |t: &Tok| &self.text[t.span.clone()]);
        let is_name = |i: usize| toks.get(i).is_some_and(|t| t.t == T::Name);

        if first.t == T::Op && s(0) == "@" {
            self.hl(first.span.clone(), Highlight::Operator);
            return self.recipe(&toks, 1, line, attrs, doc, true);
        }
        if first.t != T::Name {
            self.problem(
                first.span.clone(),
                "syntax",
                format!("Unexpected `{}` at the start of a line", s(0)),
            );
            return None;
        }
        match s(0) {
            "alias" if is_name(1) && matches!(s(2), ":=" | "=") => {
                self.hl(toks[0].span.clone(), Highlight::Keyword);
                self.hl(toks[1].span.clone(), Highlight::Function);
                self.hl(toks[2].span.clone(), Highlight::Operator);
                let end = self.path(&toks, 3);
                if end > 3 {
                    let span = toks[3].span.start..toks[end - 1].span.end;
                    let name = self.text[span.clone()]
                        .split_whitespace()
                        .collect::<String>();
                    self.out.recipe_refs.push(RecipeRef {
                        name,
                        span,
                        argc: None,
                    });
                } else {
                    self.problem(
                        toks[2].span.clone(),
                        "syntax",
                        "Expected the recipe the alias names",
                    );
                }
                self.extra(&toks, end);
                self.out.aliases.push(Alias {
                    name: s(1).to_owned(),
                    span: toks[1].span.clone(),
                    attrs,
                });
                None
            }
            "export" | "eager" if is_name(1) && s(2) == ":=" => {
                self.hl(toks[0].span.clone(), Highlight::Keyword);
                self.assignment(&toks[1..], line, attrs, s(0) == "export");
                None
            }
            "unexport" if toks.len() == 2 && is_name(1) => {
                self.hl(toks[0].span.clone(), Highlight::Keyword);
                self.hl(toks[1].span.clone(), Highlight::Variable);
                None
            }
            "import" if s(1) == "?" || toks.get(1).is_some_and(|t| t.t == T::Str) => {
                self.hl(toks[0].span.clone(), Highlight::Keyword);
                let mut i = 1;
                let optional = s(1) == "?";
                if optional {
                    self.hl(toks[1].span.clone(), Highlight::Operator);
                    i = 2;
                }
                match toks.get(i) {
                    Some(t) if t.t == T::Str => {
                        let lit = t.span.clone();
                        self.string(&lit, Scope::Global);
                        let path = string_value(self.s(&lit));
                        self.out.imports.push(Import {
                            optional,
                            path,
                            literal: lit,
                        });
                        self.extra(&toks, i + 1);
                    }
                    _ => self.problem(
                        toks[0].span.clone(),
                        "syntax",
                        "Expected the path of the file to import",
                    ),
                }
                None
            }
            "mod" if s(1) == "?" || (is_name(1) && (toks.len() == 2 || toks[2].t == T::Str)) => {
                self.hl(toks[0].span.clone(), Highlight::Keyword);
                let mut i = 1;
                let optional = s(1) == "?";
                if optional {
                    self.hl(toks[1].span.clone(), Highlight::Operator);
                    i = 2;
                }
                let Some(name) = toks.get(i).filter(|t| t.t == T::Name).cloned() else {
                    self.problem(toks[0].span.clone(), "syntax", "Expected the module name");
                    return None;
                };
                self.hl(name.span.clone(), Highlight::Namespace);
                i += 1;
                let mut module = Module {
                    name: self.s(&name.span).to_owned(),
                    span: name.span.clone(),
                    path: None,
                    literal: None,
                };
                if let Some(t) = toks.get(i).filter(|t| t.t == T::Str) {
                    let lit = t.span.clone();
                    self.string(&lit, Scope::Global);
                    module.path = string_value(self.s(&lit));
                    module.literal = Some(lit);
                    i += 1;
                }
                self.extra(&toks, i);
                self.out.modules.push(module);
                None
            }
            "set" if is_name(1) && (toks.len() == 2 || s(2) == ":=") => {
                self.hl(toks[0].span.clone(), Highlight::Keyword);
                self.hl(toks[1].span.clone(), Highlight::Property);
                let mut item = SettingItem {
                    name: s(1).to_owned(),
                    span: toks[1].span.clone(),
                    value: SettingValue::Implicit,
                    value_span: None,
                    attrs,
                };
                if toks.len() > 2 {
                    self.hl(toks[2].span.clone(), Highlight::Operator);
                    let value = &toks[3..];
                    if value.is_empty() {
                        self.problem(
                            toks[2].span.clone(),
                            "syntax",
                            "Expected a value after `:=`",
                        );
                    } else {
                        item.value_span =
                            Some(value[0].span.start..value[value.len() - 1].span.end);
                        item.value = self.setting_value(value);
                        self.expr(value, Scope::Global);
                    }
                }
                self.out.settings.push(item);
                None
            }
            _ if s(1) == "(" => {
                self.function(&toks, attrs);
                None
            }
            _ if s(1) == ":=" => {
                self.assignment(&toks, line, attrs, false);
                None
            }
            _ => self.recipe(&toks, 0, line, attrs, doc, false),
        }
    }

    /// Reports tokens after the end of an item.
    fn extra(&mut self, toks: &[Tok], from: usize) {
        if let Some(t) = toks.get(from) {
            let span = t.span.start..toks[toks.len() - 1].span.end;
            self.problem(span, "syntax", "Unexpected text after the end of the item");
        }
    }

    fn setting_value(&self, value: &[Tok]) -> SettingValue {
        match value {
            [t] if t.t == T::Name && matches!(self.s(&t.span), "true" | "false") => {
                SettingValue::Bool(self.s(&t.span) == "true")
            }
            [t] if t.t == T::Str => {
                string_value(self.s(&t.span)).map_or(SettingValue::Other, SettingValue::Str)
            }
            [first, ..] if self.s(&first.span) == "[" => SettingValue::List(
                value
                    .iter()
                    .filter(|t| t.t == T::Str)
                    .filter_map(|t| string_value(self.s(&t.span)))
                    .collect(),
            ),
            _ => SettingValue::Other,
        }
    }

    fn assignment(&mut self, toks: &[Tok], line: Span, attrs: Vec<usize>, export: bool) {
        self.hl(toks[0].span.clone(), Highlight::Variable);
        self.hl(toks[1].span.clone(), Highlight::Operator);
        let value = &toks[2..];
        let value_span = match (value.first(), value.last()) {
            (Some(f), Some(l)) => f.span.start..l.span.end,
            _ => {
                self.problem(
                    toks[1].span.clone(),
                    "syntax",
                    "Expected a value after `:=`",
                );
                toks[1].span.end..toks[1].span.end
            }
        };
        let end = self.expression_end(value, 0);
        self.expr(value, Scope::Global);
        self.extra(value, end);
        self.out.assignments.push(Assignment {
            name: self.s(&toks[0].span).to_owned(),
            span: toks[0].span.clone(),
            export,
            value: value_span,
            attrs,
            line,
        });
    }

    fn function(&mut self, toks: &[Tok], _attrs: Vec<usize>) {
        let index = self.out.functions.len();
        self.hl(toks[0].span.clone(), Highlight::Function);
        let close = self.matching(toks, 1);
        self.hl(toks[1].span.clone(), Highlight::Punctuation);
        let mut params = Vec::new();
        for t in &toks[2..close.min(toks.len())] {
            match t.t {
                T::Name => {
                    self.hl(t.span.clone(), Highlight::Variable);
                    params.push((self.s(&t.span).to_owned(), t.span.clone()));
                }
                _ if self.s(&t.span) == "," => self.hl(t.span.clone(), Highlight::Punctuation),
                _ => self.problem(t.span.clone(), "syntax", "Expected a parameter name"),
            }
        }
        let mut value = toks[1].span.end..toks[1].span.end;
        if close < toks.len() {
            self.hl(toks[close].span.clone(), Highlight::Punctuation);
            if toks.get(close + 1).is_some_and(|t| self.s(&t.span) == ":=") {
                self.hl(toks[close + 1].span.clone(), Highlight::Operator);
                let body = &toks[close + 2..];
                if let (Some(f), Some(l)) = (body.first(), body.last()) {
                    value = f.span.start..l.span.end;
                }
                self.expr(body, Scope::Function(index));
            } else {
                self.problem(
                    toks[close].span.clone(),
                    "syntax",
                    "Expected `:=` after the function's parameters",
                );
            }
        } else {
            self.problem(toks[1].span.clone(), "syntax", "Unclosed `(`");
        }
        self.out.functions.push(FunctionDef {
            name: self.s(&toks[0].span).to_owned(),
            span: toks[0].span.clone(),
            params,
            value,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn recipe(
        &mut self,
        toks: &[Tok],
        at: usize,
        line: Span,
        attrs: Vec<usize>,
        doc: Option<(usize, String)>,
        quiet: bool,
    ) -> Option<usize> {
        let Some(name) = toks.get(at).filter(|t| t.t == T::Name).cloned() else {
            let span = toks.get(at).map_or(line.clone(), |t| t.span.clone());
            self.problem(span, "syntax", "Expected a recipe name");
            return None;
        };
        let index = self.out.recipes.len();
        self.hl(name.span.clone(), Highlight::Function);
        let scope = Scope::Recipe(index);
        let mut params = Vec::new();
        let mut i = at + 1;
        let mut colon = None;
        while i < toks.len() {
            let t = toks[i].clone();
            let s = self.s(&t.span);
            if t.t == T::Op && s == ":" {
                colon = Some(i);
                break;
            }
            let mut kind = ParamKind::Plain;
            let mut exported = false;
            let mut j = i;
            if t.t == T::Op && (s == "*" || s == "+") {
                kind = if s == "*" {
                    ParamKind::Star
                } else {
                    ParamKind::Plus
                };
                self.hl(t.span.clone(), Highlight::Operator);
                j += 1;
            }
            if toks.get(j).is_some_and(|t| self.s(&t.span) == "$") {
                exported = true;
                self.hl(toks[j].span.clone(), Highlight::Operator);
                j += 1;
            }
            match toks.get(j) {
                Some(p) if p.t == T::Name => {
                    self.hl(p.span.clone(), Highlight::Variable);
                    let mut param = Param {
                        name: self.s(&p.span).to_owned(),
                        span: p.span.clone(),
                        kind,
                        exported,
                        default: None,
                    };
                    j += 1;
                    if toks.get(j).is_some_and(|t| self.s(&t.span) == "=") {
                        self.hl(toks[j].span.clone(), Highlight::Operator);
                        j += 1;
                        if j < toks.len() && self.s(&toks[j].span) != ":" {
                            let end = self.value_end(toks, j);
                            param.default = Some(toks[j].span.start..toks[end - 1].span.end);
                            self.expr(&toks[j..end], scope);
                            j = end;
                        } else {
                            self.problem(
                                toks[j - 1].span.clone(),
                                "syntax",
                                "Expected a default value after `=`",
                            );
                        }
                    }
                    params.push(param);
                    i = j;
                }
                _ => {
                    let bad = toks.get(j).map_or(t.span.clone(), |t| t.span.clone());
                    if self.s(&bad) == ":=" && j == at + 1 {
                        self.problem(bad.clone(), "syntax", "Unexpected `:=`");
                    } else {
                        self.problem(bad.clone(), "syntax", "Expected a parameter name or `:`");
                    }
                    i = j + 1;
                }
            }
        }
        let header_end = toks.last().map_or(name.span.end, |t| t.span.end);
        match colon {
            Some(c) => {
                self.hl(toks[c].span.clone(), Highlight::Punctuation);
                self.dependencies(toks, c + 1, scope);
            }
            None if params.is_empty() && toks.len() == at + 1 => {
                self.problem(
                    name.span.clone(),
                    "syntax",
                    "Expected `:` (a recipe) or `:=` (a variable) after the name",
                );
            }
            None => self.problem(
                name.span.end..header_end,
                "syntax",
                "Expected `:` at the end of the recipe header",
            ),
        }
        let doc = doc.map(|(token, text)| {
            if let Some(t) = self.out.tokens.get_mut(token) {
                t.1 = Highlight::DocComment;
            }
            text
        });
        // A `[doc('…')]` attribute wins over the comment.
        let doc = self
            .out
            .attrs(&attrs)
            .find(|a| a.name == "doc")
            .and_then(|a| a.strings.first().cloned())
            .or(doc);
        self.out.recipes.push(Recipe {
            name: self.s(&name.span).to_owned(),
            span: name.span.clone(),
            header: line.start..header_end,
            extent: name.span.start..header_end,
            quiet,
            params,
            attrs,
            doc,
            shebang: None,
            segments: Vec::new(),
            comment_segments: Vec::new(),
        });
        Some(index)
    }

    /// `NAME (:: NAME)*` from `i`; returns the index after it.
    fn path(&mut self, toks: &[Tok], mut i: usize) -> usize {
        let start = i;
        while let Some(t) = toks.get(i) {
            if t.t == T::Name && (i == start || self.s(&toks[i - 1].span) == "::") {
                self.hl(t.span.clone(), Highlight::FunctionCall);
            } else if self.s(&t.span) == "::" && i > start && toks[i - 1].t == T::Name {
                self.hl(t.span.clone(), Highlight::Punctuation);
            } else {
                break;
            }
            i += 1;
        }
        i
    }

    fn dependencies(&mut self, toks: &[Tok], mut i: usize, scope: Scope) {
        while i < toks.len() {
            let t = toks[i].clone();
            let s = self.s(&t.span);
            match (t.t, s) {
                (T::Name, _) => {
                    let end = self.path(toks, i);
                    let span = t.span.start..toks[end - 1].span.end;
                    self.out.recipe_refs.push(RecipeRef {
                        name: self.s(&span).to_owned(),
                        span,
                        argc: Some(0),
                    });
                    i = end;
                }
                (T::Op, "&&") => {
                    self.hl(t.span.clone(), Highlight::Operator);
                    i += 1;
                }
                (T::Op, "*") if toks.get(i + 1).is_some_and(|t| self.s(&t.span) == "(") => {
                    self.hl(t.span.clone(), Highlight::Operator);
                    i = self.dependency_call(toks, i + 1, scope, true);
                }
                (T::Op, "(") => i = self.dependency_call(toks, i, scope, false),
                _ => {
                    self.problem(
                        t.span.clone(),
                        "syntax",
                        format!("Unexpected `{s}` in the dependencies"),
                    );
                    i += 1;
                }
            }
        }
    }

    /// `( target argument* )` at `open`; returns the index after `)`.
    fn dependency_call(&mut self, toks: &[Tok], open: usize, scope: Scope, splat: bool) -> usize {
        let close = self.matching(toks, open);
        self.hl(toks[open].span.clone(), Highlight::Punctuation);
        let inner = &toks[..close.min(toks.len())];
        let start = open + 1;
        let end = self.path(inner, start);
        if end == start {
            self.problem(
                toks[open].span.clone(),
                "syntax",
                "Expected the name of a recipe after `(`",
            );
        } else {
            let span = toks[start].span.start..toks[end - 1].span.end;
            let mut argc = Some(0usize);
            let mut j = end;
            while j < inner.len() {
                if self.s(&inner[j].span) == "*" {
                    self.hl(inner[j].span.clone(), Highlight::Operator);
                    argc = None;
                    j += 1;
                    continue;
                }
                let e = self.expression_end(inner, j).max(j + 1);
                self.expr(&inner[j..e], scope);
                argc = argc.map(|n| n + 1);
                j = e;
            }
            self.out.recipe_refs.push(RecipeRef {
                name: self.s(&span).to_owned(),
                span,
                argc: if splat { None } else { argc },
            });
        }
        if close < toks.len() {
            self.hl(toks[close].span.clone(), Highlight::Punctuation);
        } else {
            self.problem(toks[open].span.clone(), "syntax", "Unclosed `(`");
        }
        close + 1
    }

    // -----------------------------------------------------------------------
    // Recipe bodies

    fn body(&mut self, r: usize, from: usize) -> usize {
        let b = self.b;
        let mut lines: Vec<(usize, usize)> = Vec::new();
        let mut scan = from;
        let mut end_of_body = from;
        while scan < b.len() {
            let eol = self.eol(scan);
            let line = &self.text[scan..eol];
            if line.trim().is_empty() {
                scan = self.after_eol(eol);
                continue;
            }
            if b[scan] != b' ' && b[scan] != b'\t' {
                break;
            }
            lines.push((scan, eol));
            scan = self.after_eol(eol);
            end_of_body = scan;
        }
        let Some(&(first_start, first_end)) = lines.first() else {
            return from;
        };
        let first = &self.text[first_start..first_end];
        let indent = &first[..first.len() - first.trim_start().len()];
        let indent_len = indent.len();
        let shebang = first.trim_start().starts_with("#!");
        let script = shebang
            || self
                .out
                .has_attr(&self.out.recipes[r].attrs.clone(), "script");
        let mut continued = false;
        let mut segments = Vec::new();
        let mut comments = Vec::new();
        for (n, &(start, eol)) in lines.iter().enumerate() {
            let line = &self.text[start..eol];
            let content = if line.as_bytes().starts_with(indent.as_bytes()) {
                start + indent_len
            } else {
                let ws = line.len() - line.trim_start().len();
                if !script || line.len() - line.trim_start().len() < indent_len {
                    self.problem(
                        start..start + ws,
                        "inconsistent-indentation",
                        "Recipe line has inconsistent leading whitespace: it must start with the same indentation as the first line",
                    );
                }
                start + ws
            };
            let end = start + line.trim_end_matches('\r').len();
            if n == 0 && shebang {
                let trimmed = self.text[content..end].trim_end();
                let span = content..content + trimmed.len();
                self.hl(span.clone(), Highlight::Macro);
                self.out.recipes[r].shebang = Some((span, interpreter(trimmed)));
                continue;
            }
            let mut i = content;
            if !script && !continued {
                while i < end && matches!(b[i], b'@' | b'-' | b'?') {
                    i += 1;
                }
                self.hl(content..i, Highlight::Operator);
            }
            let comment = !script && !continued && b.get(i) == Some(&b'#');
            let before = segments.len();
            self.line_text(r, i, end, &mut segments);
            if comment {
                comments.extend_from_slice(&segments[before..]);
            }
            continued = !script && self.text[content..end].trim_end().ends_with('\\');
        }
        let recipe = &mut self.out.recipes[r];
        recipe.segments = segments;
        recipe.comment_segments = comments;
        let last = lines.last().map_or(from, |&(_, eol)| eol);
        recipe.extent.end = last;
        end_of_body
    }

    /// Splits one body line into text segments and interpolations.
    fn line_text(&mut self, r: usize, from: usize, end: usize, segments: &mut Vec<Span>) {
        let b = self.b;
        let mut seg = from;
        let mut i = from;
        while i < end {
            if b[i..end].starts_with(b"{{{{") {
                if seg < i {
                    segments.push(seg..i);
                }
                self.hl(i..i + 4, Highlight::Escape);
                i += 4;
                seg = i;
                continue;
            }
            if b[i..end].starts_with(b"{{") {
                if seg < i {
                    segments.push(seg..i);
                }
                self.hl(i..i + 2, Highlight::Macro);
                let (toks, after, closed) = self.lex_interpolation(i + 2, end);
                self.trivia(&toks);
                self.interpolation(&toks, i, Scope::Recipe(r));
                if closed {
                    self.hl(after - 2..after, Highlight::Macro);
                } else {
                    self.problem(
                        i..i + 2,
                        "unterminated-interpolation",
                        "Unterminated interpolation: expected `}}`",
                    );
                }
                i = after;
                seg = i;
                continue;
            }
            i += 1;
        }
        if seg < end {
            segments.push(seg..end);
        }
    }

    fn interpolation(&mut self, toks: &[Tok], open: usize, scope: Scope) {
        if toks.is_empty() {
            self.problem(open..open + 2, "syntax", "Empty interpolation");
            return;
        }
        let end = self.expression_end(toks, 0);
        self.expr(toks, scope);
        if end < toks.len() {
            let span = toks[end].span.start..toks[toks.len() - 1].span.end;
            self.problem(span, "syntax", "Expected `}}` after the expression");
        }
    }

    // -----------------------------------------------------------------------
    // Expressions

    /// Index of the token matching the opener at `open`, or `toks.len()`.
    fn matching(&self, toks: &[Tok], open: usize) -> usize {
        let mut depth = 0usize;
        for (i, t) in toks.iter().enumerate().skip(open) {
            if t.t != T::Op {
                continue;
            }
            match self.s(&t.span) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return i;
                    }
                }
                _ => {}
            }
        }
        toks.len()
    }

    fn value_end(&self, toks: &[Tok], i: usize) -> usize {
        let Some(t) = toks.get(i) else { return i };
        let s = self.s(&t.span);
        match t.t {
            T::Op if s == "!" => self.value_end(toks, i + 1),
            T::Op if matches!(s, "(" | "[") => (self.matching(toks, i) + 1).min(toks.len()),
            T::Name if s == "if" => self.conditional_end(toks, i),
            T::Name if toks.get(i + 1).is_some_and(|n| self.s(&n.span) == "(") => {
                (self.matching(toks, i + 1) + 1).min(toks.len())
            }
            _ => i + 1,
        }
    }

    fn conditional_end(&self, toks: &[Tok], i: usize) -> usize {
        let mut j = i + 1;
        while j < toks.len() && self.s(&toks[j].span) != "{" {
            j = if matches!(self.s(&toks[j].span), "(" | "[") {
                self.matching(toks, j) + 1
            } else {
                j + 1
            };
        }
        if j >= toks.len() {
            return toks.len();
        }
        j = self.matching(toks, j) + 1;
        if toks.get(j).is_some_and(|t| self.s(&t.span) == "else") {
            j += 1;
            match toks.get(j).map(|t| self.s(&t.span)) {
                Some("if") => return self.conditional_end(toks, j),
                Some("{") => return (self.matching(toks, j) + 1).min(toks.len()),
                _ => {}
            }
        }
        j.min(toks.len())
    }

    /// Index after the expression starting at `i`.
    fn expression_end(&self, toks: &[Tok], i: usize) -> usize {
        if i >= toks.len() {
            return i;
        }
        if self.s(&toks[i].span) == "/" {
            return self.expression_end(toks, i + 1);
        }
        let mut j = self.value_end(toks, i);
        while j < toks.len() && toks[j].t == T::Op && BINOPS.contains(&self.s(&toks[j].span)) {
            j = self.value_end(toks, j + 1);
        }
        j
    }

    /// Highlights an expression and records the names it uses.
    fn expr(&mut self, toks: &[Tok], scope: Scope) {
        let mut i = 0;
        while i < toks.len() {
            let t = toks[i].clone();
            let s = self.s(&t.span);
            match t.t {
                T::Comment | T::Error => {}
                T::Str => self.string(&t.span, scope),
                T::Backtick => {
                    self.hl(t.span.clone(), Highlight::StringSpecial);
                    if !t.closed {
                        self.problem(
                            t.span.clone(),
                            "unterminated-string",
                            "Unterminated backtick",
                        );
                    }
                }
                T::Name if matches!(s, "if" | "else") => {
                    self.hl(t.span.clone(), Highlight::Keyword)
                }
                T::Name if toks.get(i + 1).is_some_and(|n| self.s(&n.span) == "(") => {
                    let close = self.matching(toks, i + 1);
                    let argc = self.argc(&toks[i + 2..close.min(toks.len())]);
                    let kind = if builtins::function(s).is_some() {
                        Highlight::Builtin
                    } else {
                        Highlight::FunctionCall
                    };
                    self.hl(t.span.clone(), kind);
                    self.out.calls.push(Call {
                        name: s.to_owned(),
                        span: t.span.clone(),
                        argc,
                    });
                }
                T::Name if matches!(s, "true" | "false") => {
                    self.hl(t.span.clone(), Highlight::Atom)
                }
                T::Name => {
                    let kind = if builtins::constant(s).is_some() {
                        Highlight::Constant
                    } else {
                        Highlight::Variable
                    };
                    self.hl(t.span.clone(), kind);
                    self.out.refs.push(Ref {
                        name: s.to_owned(),
                        span: t.span.clone(),
                        scope,
                    });
                }
                T::Op => {
                    let kind = if matches!(s, "(" | ")" | "[" | "]" | "{" | "}" | "," | ":" | "::")
                    {
                        Highlight::Punctuation
                    } else {
                        Highlight::Operator
                    };
                    self.hl(t.span.clone(), kind);
                }
            }
            i += 1;
        }
    }

    fn argc(&self, inner: &[Tok]) -> usize {
        if inner.is_empty() {
            return 0;
        }
        let mut depth = 0usize;
        let mut commas = 0;
        for t in inner {
            match (t.t, self.s(&t.span)) {
                (T::Op, "(" | "[" | "{") => depth += 1,
                (T::Op, ")" | "]" | "}") => depth = depth.saturating_sub(1),
                (T::Op, ",") if depth == 0 => commas += 1,
                _ => {}
            }
        }
        let trailing = inner.last().is_some_and(|t| self.s(&t.span) == ",");
        commas + 1 - usize::from(trailing)
    }

    /// Highlights a string literal: prefix, escapes and the interpolations
    /// of format strings.
    fn string(&mut self, span: &Span, scope: Scope) {
        let b = self.b;
        let mut i = span.start;
        let (shell, format) = match b[i] {
            b'x' => (true, false),
            b'f' => (false, true),
            _ => (false, false),
        };
        if shell || format {
            self.hl(i..i + 1, Highlight::Keyword);
            i += 1;
        }
        let closed = {
            let (end, closed) = self.string_end(i, format);
            closed && end == span.end
        };
        if !closed {
            self.problem(span.clone(), "unterminated-string", "Unterminated string");
        }
        let base = if shell {
            Highlight::StringSpecial
        } else {
            Highlight::String
        };
        let cooked = b[i] == b'"';
        let mut seg = i;
        let mut j = i + 1;
        while j < span.end {
            if cooked && b[j] == b'\\' && j + 1 < span.end {
                self.hl(seg..j, base);
                let mut e = j + 2;
                if b[j + 1] == b'u' && b.get(j + 2) == Some(&b'{') {
                    e = b[j..span.end]
                        .iter()
                        .position(|&c| c == b'}')
                        .map_or(span.end, |p| j + p + 1);
                } else if b[j + 1] >= 0x80 {
                    e = j + 1 + self.char_len(j + 1);
                }
                self.hl(j..e, Highlight::Escape);
                j = e;
                seg = j;
                continue;
            }
            if format && b[j..span.end].starts_with(b"{{{{") {
                self.hl(seg..j, base);
                self.hl(j..j + 4, Highlight::Escape);
                j += 4;
                seg = j;
                continue;
            }
            if format && b[j..span.end].starts_with(b"{{") {
                self.hl(seg..j, base);
                self.hl(j..j + 2, Highlight::Macro);
                let (toks, after, ok) = self.lex_interpolation(j + 2, span.end);
                self.trivia(&toks);
                self.interpolation(&toks, j, scope);
                if ok {
                    self.hl(after - 2..after, Highlight::Macro);
                }
                j = after;
                seg = j;
                continue;
            }
            j += 1;
        }
        self.hl(seg..span.end, base);
    }
}

/// The value of a plain string literal (no `x`/`f` prefix, no escapes
/// other than the simple ones).
pub fn string_value(lit: &str) -> Option<String> {
    let q = lit.chars().next()?;
    if q != '\'' && q != '"' {
        return None;
    }
    let open = if lit.starts_with("'''") || lit.starts_with("\"\"\"") {
        3
    } else {
        1
    };
    if lit.len() < open * 2 {
        return None;
    }
    let inner = &lit[open..lit.len() - open];
    if q == '\'' {
        return Some(inner.to_owned());
    }
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '\n' => {}
            _ => return None,
        }
    }
    Some(out)
}

/// The interpreter a shebang line names: `#!/usr/bin/env -S uv run` → `uv`.
pub fn interpreter(shebang: &str) -> String {
    let mut words = shebang.trim_start_matches("#!").split_whitespace();
    let Some(first) = words.next() else {
        return String::new();
    };
    let base = first.rsplit(['/', '\\']).next().unwrap_or(first);
    if base == "env" {
        return words
            .find(|w| !w.starts_with('-'))
            .map(|w| w.to_owned())
            .unwrap_or_default();
    }
    base.to_owned()
}
