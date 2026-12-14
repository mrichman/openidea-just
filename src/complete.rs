//! Completion: what fits at the caret, from the justfile's own items, its
//! imports and what `just` has built in.

use crate::analysis::{Analysis, Scope, Span};
use crate::builtins::{self, SettingKind};
use crate::lint::External;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Recipe,
    Variable,
    Parameter,
    Function,
    Builtin,
    Constant,
    Setting,
    Attribute,
    Keyword,
    Snippet,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub label: String,
    pub kind: Kind,
    pub insert: String,
    pub snippet: bool,
    pub detail: Option<String>,
    pub doc: Option<String>,
    /// Sort group: lower comes first.
    pub rank: u8,
}

impl Item {
    fn new(label: impl Into<String>, kind: Kind, rank: u8) -> Self {
        let label = label.into();
        Self {
            insert: label.clone(),
            label,
            kind,
            snippet: false,
            detail: None,
            doc: None,
            rank,
        }
    }

    fn insert(mut self, text: impl Into<String>, snippet: bool) -> Self {
        self.insert = text.into();
        self.snippet = snippet;
        self
    }

    fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = Some(d.into());
        self
    }

    fn doc(mut self, d: impl Into<String>) -> Self {
        self.doc = Some(d.into());
        self
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Context {
    Nothing,
    LineStart,
    Setting,
    Attribute,
    Recipes,
    Expression(Scope),
}

/// Items at byte `offset`, and the span the chosen item replaces (the
/// identifier being typed: just names may contain `-`).
pub fn complete(a: &Analysis, ext: &External, text: &str, offset: usize) -> (Vec<Item>, Span) {
    let offset = offset.min(text.len());
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let bytes = text.as_bytes();
    let mut word_start = offset;
    while word_start > line_start && is_name_char(bytes[word_start - 1]) {
        word_start -= 1;
    }
    let mut word_end = offset;
    while word_end < text.len() && is_name_char(bytes[word_end]) {
        word_end += 1;
    }
    let replace = word_start..word_end;
    let items = match context(a, text, line_start, word_start) {
        Context::Nothing => Vec::new(),
        Context::LineStart => line_start_items(),
        Context::Setting => setting_items(),
        Context::Attribute => attribute_items(),
        Context::Recipes => recipe_items(a, ext),
        Context::Expression(scope) => expression_items(a, ext, scope, text),
    };
    (items, replace)
}

fn is_name_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

fn context(a: &Analysis, text: &str, line_start: usize, word_start: usize) -> Context {
    let prefix = &text[line_start..word_start];
    let line_end = text[line_start..]
        .find('\n')
        .map_or(text.len(), |i| line_start + i);
    let line = &text[line_start..line_end];

    if line.starts_with([' ', '\t']) {
        // A recipe body line: only interpolations hold expressions.
        let Some(r) = body_recipe(a, text, line_start) else {
            return Context::Nothing;
        };
        let open = prefix.rfind("{{");
        let close = prefix.rfind("}}");
        return match (open, close) {
            (Some(o), c) if c.is_none_or(|c| c < o) && !prefix[..o].ends_with("{{") => {
                Context::Expression(Scope::Recipe(r))
            }
            _ => Context::Nothing,
        };
    }
    if inside_string(prefix) || prefix.trim_start().starts_with('#') {
        return Context::Nothing;
    }
    let trimmed = prefix.trim_end();
    if prefix.is_empty() {
        return Context::LineStart;
    }
    if prefix.starts_with('[') {
        return if trimmed.ends_with('[') || trimmed.ends_with(',') {
            Context::Attribute
        } else {
            Context::Nothing
        };
    }
    let mut words = prefix.split_whitespace();
    let first = words.next().unwrap_or("");
    if first == "set" {
        return if prefix.trim_end() == "set" && prefix.ends_with(char::is_whitespace) {
            Context::Setting
        } else if prefix.contains(":=") {
            Context::Expression(Scope::Global)
        } else {
            Context::Nothing
        };
    }
    if first == "alias" {
        return if prefix.contains(":=") || prefix.trim_end().ends_with('=') {
            Context::Recipes
        } else {
            Context::Nothing
        };
    }
    if matches!(first, "import" | "mod" | "unexport") {
        return Context::Nothing;
    }
    if let Some(r) = a.recipes.iter().position(|r| r.header.start == line_start) {
        return recipe_header_context(prefix, r);
    }
    if let Some(eq) = prefix.find(":=") {
        let lhs = &prefix[..eq];
        if let Some(f) = a
            .functions
            .iter()
            .position(|f| lhs.trim_start().starts_with(&format!("{}(", f.name)))
        {
            return Context::Expression(Scope::Function(f));
        }
        return Context::Expression(Scope::Global);
    }
    // A recipe header being typed before the analysis knows it.
    if find_colon(prefix).is_some() {
        return Context::Recipes;
    }
    Context::Nothing
}

fn recipe_header_context(prefix: &str, r: usize) -> Context {
    let Some(colon) = find_colon(prefix) else {
        // Parameters: a default value after `=` is an expression.
        return if prefix.trim_end().ends_with('=') {
            Context::Expression(Scope::Recipe(r))
        } else {
            Context::Nothing
        };
    };
    // Dependencies: inside `( … )` the first word is the recipe, the rest
    // are arguments.
    let deps = &prefix[colon + 1..];
    let mut depth = 0i32;
    let mut open_at = None;
    for (i, c) in deps.char_indices() {
        match c {
            '(' => {
                depth += 1;
                if depth == 1 {
                    open_at = Some(i);
                }
            }
            ')' => depth -= 1,
            _ => {}
        }
    }
    match (depth, open_at) {
        (d, Some(o)) if d > 0 => {
            if deps[o + 1..].trim().is_empty() {
                Context::Recipes
            } else {
                Context::Expression(Scope::Recipe(r))
            }
        }
        _ => Context::Recipes,
    }
}

/// The `:` that ends a recipe header (not `:=`, `::` or inside a string).
fn find_colon(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == b'\'' || c == b'"' || c == b'`' {
            quote = Some(c);
        } else if c == b':' {
            if b.get(i + 1) == Some(&b'=') || b.get(i + 1) == Some(&b':') {
                i += 2;
                continue;
            }
            if i > 0 && b[i - 1] == b':' {
                i += 1;
                continue;
            }
            return Some(i);
        }
        i += 1;
    }
    None
}

fn inside_string(prefix: &str) -> bool {
    let mut quote: Option<char> = None;
    for c in prefix.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' || c == '`' => quote = Some(c),
            None if c == '#' => return false,
            None => {}
        }
    }
    quote.is_some()
}

/// The recipe whose body the indented line at `line_start` belongs to.
fn body_recipe(a: &Analysis, text: &str, line_start: usize) -> Option<usize> {
    let (i, r) = a
        .recipes
        .iter()
        .enumerate()
        .filter(|(_, r)| r.header.start < line_start)
        .max_by_key(|(_, r)| r.header.start)?;
    // Every line between the header and this one is blank or indented.
    let between = text.get(r.header.end..line_start)?;
    let header_tail = between.find('\n').map_or("", |n| &between[n + 1..]);
    header_tail
        .split('\n')
        .all(|l| l.trim().is_empty() || l.starts_with([' ', '\t']))
        .then_some(i)
}

fn line_start_items() -> Vec<Item> {
    let mut out: Vec<Item> = builtins::ITEM_KEYWORDS
        .iter()
        .map(|(kw, doc)| {
            let snippet = match *kw {
                "alias" => "alias ${1:name} := ${2:recipe}",
                "eager" => "eager ${1:name} := $0",
                "export" => "export ${1:NAME} := $0",
                "import" => "import '${1:path}'",
                "mod" => "mod ${1:name}",
                "set" => "set ",
                "unexport" => "unexport ${1:NAME}",
                _ => kw,
            };
            Item::new(*kw, Kind::Keyword, 1)
                .insert(snippet, true)
                .doc(*doc)
        })
        .collect();
    out.push(
        Item::new("recipe", Kind::Snippet, 2)
            .insert("${1:name}:\n    $0", true)
            .detail("New recipe")
            .doc("```just\nname:\n    command\n```"),
    );
    out.push(
        Item::new("default", Kind::Snippet, 2)
            .insert("default:\n    @just --list", true)
            .detail("Default recipe that lists the recipes"),
    );
    out.push(
        Item::new("shebang", Kind::Snippet, 2)
            .insert(
                "${1:name}:\n    #!/usr/bin/env ${2:bash}\n    ${3:set -euo pipefail}\n    $0",
                true,
            )
            .detail("New shebang (script) recipe"),
    );
    out
}

fn setting_items() -> Vec<Item> {
    builtins::SETTINGS
        .iter()
        .map(|s| {
            let insert = match s.kind {
                SettingKind::Bool => s.name.to_owned(),
                SettingKind::Str => format!("{} := \"$1\"", s.name),
                SettingKind::List if s.name == "shell" || s.name == "windows-shell" => {
                    format!("{} := [\"${{1:bash}}\", \"${{2:-cu}}\"]", s.name)
                }
                SettingKind::List => format!("{} := [\"${{1:sh}}\", \"${{2:-eu}}\"]", s.name),
            };
            let kind = match s.kind {
                SettingKind::Bool => "boolean",
                SettingKind::Str => "string",
                SettingKind::List => "[COMMAND, ARGS…]",
            };
            let mut item = Item::new(
                s.name,
                Kind::Setting,
                if s.deprecated.is_some() { 9 } else { 1 },
            )
            .insert(insert, s.kind != SettingKind::Bool)
            .detail(kind)
            .doc(s.doc);
            if s.deprecated.is_some() {
                item.detail = Some(format!("{kind} (deprecated)"));
            }
            item
        })
        .collect()
}

fn attribute_items() -> Vec<Item> {
    builtins::ATTRIBUTES
        .iter()
        .map(|at| {
            let snippet = at.snippet != at.name;
            Item::new(at.name, Kind::Attribute, 1)
                .insert(at.snippet, snippet)
                .detail(at.signature)
                .doc(at.doc)
        })
        .collect()
}

fn recipe_items(a: &Analysis, ext: &External) -> Vec<Item> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for r in &a.recipes {
        if !seen.insert(r.name.clone()) {
            continue;
        }
        let mut item = Item::new(&r.name, Kind::Recipe, 1).detail(r.signature());
        if let Some(d) = &r.doc {
            item = item.doc(d.clone());
        }
        out.push(item);
    }
    for name in ext.recipes.keys() {
        if seen.insert(name.clone()) {
            out.push(Item::new(name, Kind::Recipe, 2).detail("imported"));
        }
    }
    for m in &a.modules {
        out.push(Item::new(format!("{}::", m.name), Kind::Snippet, 3).detail("module"));
    }
    out
}

fn expression_items(a: &Analysis, ext: &External, scope: Scope, text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    match scope {
        Scope::Recipe(r) => {
            if let Some(rec) = a.recipes.get(r) {
                for p in &rec.params {
                    if seen.insert(p.name.clone()) {
                        out.push(
                            Item::new(&p.name, Kind::Parameter, 0)
                                .detail(format!("parameter of {}", rec.name)),
                        );
                    }
                }
            }
        }
        Scope::Function(f) => {
            if let Some(func) = a.functions.get(f) {
                for (p, _) in &func.params {
                    if seen.insert(p.clone()) {
                        out.push(
                            Item::new(p, Kind::Parameter, 0)
                                .detail(format!("parameter of {}()", func.name)),
                        );
                    }
                }
            }
        }
        Scope::Global => {}
    }
    for v in &a.assignments {
        if seen.insert(v.name.clone()) {
            let value = text.get(v.value.clone()).unwrap_or("").trim();
            out.push(Item::new(&v.name, Kind::Variable, 1).detail(short(value, 48)));
        }
    }
    for v in &ext.variables {
        if seen.insert(v.clone()) {
            out.push(Item::new(v, Kind::Variable, 2).detail("imported"));
        }
    }
    for f in &a.functions {
        if seen.insert(f.name.clone()) {
            let params: Vec<&str> = f.params.iter().map(|(n, _)| n.as_str()).collect();
            out.push(
                Item::new(&f.name, Kind::Function, 2)
                    .insert(call_snippet(&f.name, params.len()), true)
                    .detail(format!("{}({})", f.name, params.join(", "))),
            );
        }
    }
    for f in builtins::FUNCTIONS {
        if f.deprecated.is_some() || !seen.insert(f.name.to_owned()) {
            continue;
        }
        let n = f.min as usize;
        out.push(
            Item::new(f.name, Kind::Builtin, 3)
                .insert(call_snippet(f.name, n), true)
                .detail(f.signature)
                .doc(f.doc),
        );
    }
    for (name, value) in builtins::CONSTANTS {
        if seen.insert((*name).to_owned()) {
            out.push(Item::new(*name, Kind::Constant, 4).detail(*value));
        }
    }
    out.push(
        Item::new("if", Kind::Keyword, 5)
            .insert(
                "if ${1:a} == ${2:b} { ${3:\"yes\"} } else { ${4:\"no\"} }",
                true,
            )
            .detail("conditional expression"),
    );
    out
}

/// `s` on one line, cut to about `max` characters.
pub fn short(s: &str, max: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        return one;
    }
    let cut: String = one.chars().take(max).collect();
    format!("{cut}…")
}

fn call_snippet(name: &str, args: usize) -> String {
    if args == 0 {
        return format!("{name}()");
    }
    let params: Vec<String> = (1..=args).map(|i| format!("${i}")).collect();
    format!("{name}({})$0", params.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyze;

    fn at(text: &str) -> Vec<String> {
        let offset = text.find('|').unwrap();
        let text = text.replace('|', "");
        let a = analyze(&text);
        let (items, _) = complete(&a, &External::complete(), &text, offset);
        items.into_iter().map(|i| i.label).collect()
    }

    #[test]
    fn settings_after_set() {
        let labels = at("set |\n");
        assert!(labels.contains(&"shell".to_owned()));
        assert!(labels.contains(&"dotenv-load".to_owned()));
    }

    #[test]
    fn attributes_in_brackets() {
        let labels = at("[gr|\nfoo:\n  echo\n");
        assert!(labels.contains(&"group".to_owned()));
        assert!(at("[private, |]\nfoo:\n").contains(&"no-cd".to_owned()));
    }

    #[test]
    fn recipes_in_dependencies() {
        let text = "build:\n  cargo build\ntest x:\n  echo\nall: bu|\n";
        let labels = at(text);
        assert!(labels.contains(&"build".to_owned()));
        assert!(labels.contains(&"test".to_owned()));
        assert!(!labels.contains(&"uuid".to_owned()));
        assert!(at("t x:\n  echo\nall: (|)\n").contains(&"t".to_owned()));
    }

    #[test]
    fn arguments_and_interpolations_are_expressions() {
        let text = "v := 'a'\nt x:\n  echo\nall y: (t |)\n";
        let labels = at(text);
        assert!(labels.contains(&"v".to_owned()));
        assert!(labels.contains(&"y".to_owned()));
        assert!(labels.contains(&"env".to_owned()));
        let labels = at("v := 'a'\nbuild target:\n  echo {{ ta| }}\n");
        assert!(labels.contains(&"target".to_owned()));
        assert!(labels.contains(&"v".to_owned()));
        assert!(at("build target:\n  echo ta|\n").is_empty());
    }

    #[test]
    fn keywords_at_line_start() {
        let labels = at("al|\n");
        assert!(labels.contains(&"alias".to_owned()));
        assert!(labels.contains(&"recipe".to_owned()));
    }

    #[test]
    fn alias_targets() {
        assert!(at("build:\n  echo\nalias b := |\n").contains(&"build".to_owned()));
    }

    #[test]
    fn replaces_names_with_dashes() {
        let text = "foo-bar:\n  echo\nall: foo-b\n";
        let a = analyze(text);
        let offset = text.len() - 1;
        let (_, span) = complete(&a, &External::complete(), text, offset);
        assert_eq!(&text[span], "foo-b");
    }
}
