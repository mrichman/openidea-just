//! justfile support for OpenIDEA: highlighting, structure and folding,
//! problems while typing and from `just` on save, formatting with
//! `just --dump`, completion, hover and go to declaration.

mod analysis;
mod builtins;
mod check;
mod complete;
mod format;
mod lint;
mod nav;
mod pos;

use analysis::{Analysis, Recipe, analyze};
use lint::{External, Level};
use openidea_plugin::hover::{Hover, HoverProvider};
use openidea_plugin::language_features::{FormatOptions, Injection, Injections, LanguageFeatures};
use openidea_plugin::providers::{CompletionItem, CompletionKind, Document, Providers};
use openidea_plugin::syntax::{
    Fold, FoldKind, Highlight, Symbol, SymbolKind, SyntaxProvider, Token,
};
use openidea_plugin::{
    Context, Diagnostic, Error, Event, Invocation, Location, NotificationLevel, Plugin, Position,
    Range, RelatedInformation, Severity, TextEdit, diagnostics::DiagnosticsProvider, host,
    register_plugin,
};
use pos::LineIndex;
use std::collections::{HashMap, HashSet};

/// The files `just` looks for, plus `*.just` (imports and modules).
const GLOBS: &[&str] = &[
    "justfile",
    "Justfile",
    "JUSTFILE",
    ".justfile",
    "*.just",
    "**/justfile",
    "**/Justfile",
    "**/JUSTFILE",
    "**/.justfile",
    "**/*.just",
];

pub fn is_justfile(path: &str) -> bool {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    name == "justfile" || name == ".justfile" || name.ends_with(".just")
}

#[derive(Default)]
pub struct Just {
    /// For each checked justfile, the files `just`'s problems were published to.
    published: HashMap<String, Vec<String>>,
    /// Told the user `just` is missing in this session.
    told_missing: bool,
}

fn setting(key: &str, default: bool) -> bool {
    host::setting_bool(key).unwrap_or(default)
}

impl Plugin for Just {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        for kind in ["file-saved", "file-opened"] {
            if let Err(e) = host::subscribe_paths(kind, GLOBS) {
                host::log(
                    openidea_plugin::LogLevel::Warn,
                    &format!("could not watch justfiles ({kind}): {e}"),
                );
            }
        }
        Ok(())
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        match id {
            "check" => {
                let editor = ctx.editor().ok_or("Open a justfile first")?;
                let path = editor.path();
                if !is_justfile(&path) {
                    return Err("The current file is not a justfile".into());
                }
                Ok(Some(match self.check(&path)? {
                    0 => "just: no problems".to_owned(),
                    _ => "just reported a problem: see the Problems view".to_owned(),
                }))
            }
            _ => Err(Error::NotFound(format!("command {id}"))),
        }
    }

    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        if !setting("checkOnSave", true) {
            return;
        }
        let mut paths: Vec<&str> = events
            .iter()
            .filter_map(|e| match e {
                Event::FileSaved(p) | Event::FileOpened(p) if is_justfile(p) => Some(p.as_str()),
                _ => None,
            })
            .collect();
        paths.sort_unstable();
        paths.dedup();
        for path in paths {
            match self.check(path) {
                Ok(_) | Err(Error::Denied(_)) | Err(Error::Cancelled) => {}
                Err(e) => host::log(
                    openidea_plugin::LogLevel::Warn,
                    &format!("just check of {path} failed: {e}"),
                ),
            }
        }
    }
}

impl Just {
    /// Runs `just --dump` on a saved justfile and publishes the error it
    /// reports, if any. Returns the number of problems published.
    fn check(&mut self, path: &str) -> Result<usize, Error> {
        let project = host::project_of(path)
            .ok_or_else(|| Error::NotFound(format!("{path} is not in an open project")))?;
        let args: Vec<String> = ["--justfile", path, "--dump", "--color", "never"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let out = match project.run_process("just", &args, None) {
            Ok(out) => out,
            Err(Error::Denied(c)) => return Err(Error::Denied(c)),
            Err(e) => {
                if !self.told_missing {
                    self.told_missing = true;
                    host::notify(
                        NotificationLevel::Warning,
                        "just",
                        &format!(
                            "Couldn't run `just` ({e}). Install it (`brew install just`, `cargo install just`) to check and format justfiles."
                        ),
                    );
                }
                return Err(e);
            }
        };
        let mut by_file: HashMap<String, Vec<Diagnostic>> = HashMap::new();
        by_file.insert(path.to_owned(), Vec::new());
        if out.status != Some(0)
            && let Some(err) = check::parse(&out.stderr)
        {
            let (file, line, range) = match &err.location {
                Some(loc) => {
                    let file = if loc.file == "-" {
                        path.to_owned()
                    } else {
                        format::join(format::parent(path), &loc.file)
                    };
                    let text = project.read_file(&file).unwrap_or_default();
                    let idx = LineIndex::new(&text);
                    let start = (idx.line_start(loc.line) + loc.column).min(text.len());
                    let line_end = text[start..].find('\n').map_or(text.len(), |n| start + n);
                    let mut end = (start + loc.width).min(line_end).max(start);
                    while !text.is_char_boundary(end) {
                        end += 1;
                    }
                    (file, loc.line, idx.range(&(start..end)))
                }
                None => (path.to_owned(), 0, Range::default()),
            };
            // The same problem found while typing is already shown.
            let shown = file == path
                && project.read_file(path).is_ok_and(|text| {
                    let a = analyze(&text);
                    let ext = external(path, &a);
                    let idx = LineIndex::new(&text);
                    lint::lint(&a, &ext, lint_options())
                        .iter()
                        .any(|f| f.level == Level::Error && idx.line(f.span.start) == line)
                });
            if !shown {
                let mut d =
                    Diagnostic::new(range, Severity::Error, err.message.clone()).code("just");
                d.source = Some("just".into());
                by_file.entry(file).or_default().push(d);
            }
        }
        let count = by_file.values().map(Vec::len).sum();
        let previous = self.published.remove(path).unwrap_or_default();
        for old in previous.iter().filter(|f| !by_file.contains_key(*f)) {
            host::publish_diagnostics(old, &[])?;
        }
        for (file, items) in &by_file {
            host::publish_diagnostics(file, items)?;
        }
        self.published
            .insert(path.to_owned(), by_file.into_keys().collect());
        Ok(count)
    }
}

fn lint_options() -> lint::Options {
    lint::Options {
        unused_parameters: setting("unusedParameters", true),
    }
}

/// What the files `a` imports declare, read from the project. Incomplete
/// when an import can't be read.
fn external(path: &str, a: &Analysis) -> External {
    let mut ext = External::complete();
    if a.imports.is_empty() {
        return ext;
    }
    let Some(project) = host::project_of(path) else {
        ext.complete = false;
        return ext;
    };
    let mut seen: HashSet<String> = HashSet::from([path.to_owned()]);
    let mut queue: Vec<(String, bool, usize)> = Vec::new();
    let enqueue = |queue: &mut Vec<(String, bool, usize)>,
                   ext: &mut External,
                   from: &str,
                   a: &Analysis,
                   depth: usize| {
        for im in &a.imports {
            match &im.path {
                Some(p) if !p.starts_with('~') => {
                    queue.push((format::join(format::parent(from), p), im.optional, depth));
                }
                _ => ext.complete = false,
            }
        }
    };
    enqueue(&mut queue, &mut ext, path, a, 1);
    while let Some((file, optional, depth)) = queue.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        match project.read_file(&file) {
            Ok(text) => {
                let ia = analyze(&text);
                ext.add(&ia);
                let idx = LineIndex::new(&text);
                for (name, span) in ia
                    .recipes
                    .iter()
                    .map(|r| (&r.name, &r.span))
                    .chain(ia.assignments.iter().map(|v| (&v.name, &v.span)))
                    .chain(ia.functions.iter().map(|f| (&f.name, &f.span)))
                {
                    ext.locations
                        .entry(name.clone())
                        .or_insert_with(|| (file.clone(), idx.range(span)));
                }
                if depth < 4 {
                    enqueue(&mut queue, &mut ext, &file, &ia, depth + 1);
                }
            }
            Err(_) if optional => {}
            Err(_) => ext.complete = false,
        }
    }
    ext
}

fn severity(level: Level) -> Severity {
    match level {
        Level::Error => Severity::Error,
        Level::Warning => Severity::Warning,
        Level::Hint => Severity::Hint,
    }
}

// ---------------------------------------------------------------------------
// Syntax: highlighting, structure, folding

impl SyntaxProvider for Just {
    fn highlights(&mut self, _language: &str, text: &str) -> Vec<Token> {
        let a = analyze(text);
        let mut tokens: Vec<Token> = a
            .tokens
            .iter()
            .map(|(range, kind)| Token {
                range: range.clone(),
                kind: *kind,
            })
            .collect();
        // Shell comments in recipe bodies, unless the shell highlights them.
        let injected = setting("shellInjection", true);
        for r in &a.recipes {
            if !injected || body_language(&a, r).is_none() {
                tokens.extend(r.comment_segments.iter().map(|s| Token {
                    range: s.clone(),
                    kind: Highlight::Comment,
                }));
            }
        }
        tokens
    }

    fn outline(&mut self, _language: &str, text: &str) -> Vec<Symbol> {
        let a = analyze(text);
        let mut out = Vec::new();
        let line_of = |span: &std::ops::Range<usize>| {
            let end = text[span.start..]
                .find('\n')
                .map_or(text.len(), |n| span.start + n);
            span.start..end.max(span.end)
        };
        for m in &a.modules {
            out.push(Symbol {
                name: m.name.clone(),
                detail: m.path.clone(),
                kind: SymbolKind::Module,
                range: line_of(&m.span),
                name_range: m.span.clone(),
                parent: None,
            });
        }
        for v in &a.assignments {
            out.push(Symbol {
                name: v.name.clone(),
                detail: text.get(v.value.clone()).map(|s| complete::short(s, 40)),
                kind: if v.export {
                    SymbolKind::Constant
                } else {
                    SymbolKind::Variable
                },
                range: line_of(&v.span),
                name_range: v.span.clone(),
                parent: None,
            });
        }
        for f in &a.functions {
            out.push(Symbol {
                name: f.name.clone(),
                detail: Some(format!(
                    "({})",
                    f.params
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
                kind: SymbolKind::Function,
                range: f.span.start..f.value.end.max(f.span.end),
                name_range: f.span.clone(),
                parent: None,
            });
        }
        for al in &a.aliases {
            out.push(Symbol {
                name: al.name.clone(),
                detail: Some("alias".into()),
                kind: SymbolKind::Key,
                range: line_of(&al.span),
                name_range: al.span.clone(),
                parent: None,
            });
        }
        for r in &a.recipes {
            let sig = r.signature();
            let params = sig[r.name.len()..].trim().to_owned();
            out.push(Symbol {
                name: r.name.clone(),
                detail: (!params.is_empty()).then_some(params),
                kind: SymbolKind::Function,
                range: r.extent.clone(),
                name_range: r.span.clone(),
                parent: None,
            });
        }
        out.sort_by_key(|s| s.range.start);
        out
    }

    fn folding(&mut self, _language: &str, text: &str) -> Vec<Fold> {
        let a = analyze(text);
        let idx = LineIndex::new(text);
        let mut folds = Vec::new();
        for r in &a.recipes {
            let (start, end) = (idx.line(r.extent.start), idx.line(r.extent.end));
            if end > start {
                folds.push(Fold {
                    start_line: start as u32,
                    end_line: end as u32,
                    kind: FoldKind::Region,
                });
            }
        }
        // Runs of two or more comment lines.
        let mut run: Option<(usize, usize)> = None;
        for c in &a.comment_lines {
            let line = idx.line(c.start);
            run = match run {
                Some((s, e)) if line == e + 1 => Some((s, line)),
                Some((s, e)) => {
                    if e > s {
                        folds.push(Fold {
                            start_line: s as u32,
                            end_line: e as u32,
                            kind: FoldKind::Comment,
                        });
                    }
                    Some((line, line))
                }
                None => Some((line, line)),
            };
        }
        if let Some((s, e)) = run
            && e > s
        {
            folds.push(Fold {
                start_line: s as u32,
                end_line: e as u32,
                kind: FoldKind::Comment,
            });
        }
        folds
    }
}

// ---------------------------------------------------------------------------
// Recipe bodies as embedded shell (or Python, JavaScript, …)

/// The language of a recipe's body, from its shebang, `[script(…)]` or the
/// `shell` setting.
fn body_language(a: &Analysis, r: &Recipe) -> Option<&'static str> {
    let first = |s: &str| s.split_whitespace().next().unwrap_or("").to_owned();
    let list_head = |name: &str| {
        a.settings
            .iter()
            .filter(|s| s.name == name && !a.has_attr(&s.attrs, "windows"))
            .find_map(|s| match &s.value {
                analysis::SettingValue::List(v) => v.first().cloned(),
                _ => None,
            })
    };
    let script_attr = a.attrs(&r.attrs).find(|at| at.name == "script");
    let interpreter = if let Some((_, i)) = &r.shebang {
        i.clone()
    } else if let Some(at) = script_attr {
        at.strings
            .first()
            .map(|s| first(s))
            .or_else(|| list_head("script-interpreter"))
            .unwrap_or_else(|| "sh".into())
    } else if a.flag("default-script") && !a.has_attr(&r.attrs, "shell") {
        list_head("script-interpreter").unwrap_or_else(|| "sh".into())
    } else {
        list_head("shell").unwrap_or_else(|| "sh".into())
    };
    language_of(&interpreter)
}

fn language_of(interpreter: &str) -> Option<&'static str> {
    let base = interpreter
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(interpreter)
        .to_ascii_lowercase();
    let base = base
        .trim_end_matches(".exe")
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    match base {
        "sh" | "bash" | "zsh" | "dash" | "ksh" | "ash" | "mksh" => Some("shellscript"),
        "python" | "pypy" | "uv" => Some("python"),
        "node" | "nodejs" | "bun" | "deno" => Some("javascript"),
        "ruby" => Some("ruby"),
        "perl" => Some("perl"),
        "pwsh" | "powershell" => Some("powershell"),
        _ => None,
    }
}

fn injection_ranges(a: &Analysis, text: &str) -> Vec<(std::ops::Range<usize>, &'static str)> {
    let mut out = Vec::new();
    for r in &a.recipes {
        let Some(lang) = body_language(a, r) else {
            continue;
        };
        let mut cur: Option<std::ops::Range<usize>> = None;
        for s in &r.segments {
            cur = match cur {
                Some(c)
                    if text[c.end..s.start]
                        .bytes()
                        .all(|b| b.is_ascii_whitespace()) =>
                {
                    Some(c.start..s.end)
                }
                Some(c) => {
                    out.push((c, lang));
                    Some(s.clone())
                }
                None => Some(s.clone()),
            };
        }
        if let Some(c) = cur {
            out.push((c, lang));
        }
    }
    out.truncate(1000);
    out
}

impl Injections for Just {
    fn injections(&mut self, doc: &Document) -> Vec<Injection> {
        if !setting("shellInjection", true) {
            return Vec::new();
        }
        let a = analyze(&doc.text);
        let idx = LineIndex::new(&doc.text);
        injection_ranges(&a, &doc.text)
            .into_iter()
            .map(|(span, lang)| Injection {
                range: idx.range(&span),
                language: lang.into(),
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Problems while typing

impl DiagnosticsProvider for Just {
    fn diagnostics(&mut self, doc: &Document) -> Vec<Diagnostic> {
        let a = analyze(&doc.text);
        let ext = external(&doc.path, &a);
        let idx = LineIndex::new(&doc.text);
        lint::lint(&a, &ext, lint_options())
            .into_iter()
            .map(|f| {
                let mut d =
                    Diagnostic::new(idx.range(&f.span), severity(f.level), f.message).code(f.code);
                d.unnecessary = f.unnecessary;
                d.deprecated = f.deprecated;
                if let Some((span, message)) = f.related {
                    d.related.push(RelatedInformation {
                        location: Location {
                            path: doc.path.clone(),
                            range: idx.range(&span),
                        },
                        message,
                    });
                }
                d
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Completion and go to declaration

impl Providers for Just {
    fn completion(
        &mut self,
        doc: &Document,
        at: Position,
        _trigger: Option<&str>,
    ) -> Vec<CompletionItem> {
        let idx = LineIndex::new(&doc.text);
        let offset = idx.offset(at);
        let a = analyze(&doc.text);
        let ext = external(&doc.path, &a);
        let (items, replace) = complete::complete(&a, &ext, &doc.text, offset);
        let replace = idx.range(&replace);
        items
            .into_iter()
            .map(|i| {
                let kind = match i.kind {
                    complete::Kind::Recipe => CompletionKind::Method,
                    complete::Kind::Variable => CompletionKind::Variable,
                    complete::Kind::Parameter => CompletionKind::TypeParameter,
                    complete::Kind::Function | complete::Kind::Builtin => CompletionKind::Function,
                    complete::Kind::Constant => CompletionKind::Constant,
                    complete::Kind::Setting => CompletionKind::Property,
                    complete::Kind::Attribute => CompletionKind::Enum,
                    complete::Kind::Keyword => CompletionKind::Keyword,
                    complete::Kind::Snippet => CompletionKind::Snippet,
                };
                let mut item = CompletionItem::new(&i.label, kind);
                item.insert_text = i.insert;
                item.snippet = i.snippet;
                item.detail = i.detail;
                item.documentation = i.doc;
                item.replace = Some(replace);
                item.sort_text = Some(format!("{}{}", i.rank, i.label));
                item
            })
            .collect()
    }

    fn definition(&mut self, doc: &Document, at: Position) -> Vec<Location> {
        let idx = LineIndex::new(&doc.text);
        let offset = idx.offset(at);
        let a = analyze(&doc.text);
        let here = |span: &std::ops::Range<usize>| Location {
            path: doc.path.clone(),
            range: idx.range(span),
        };
        let file = |path: String| Location {
            path,
            range: Range::default(),
        };
        let dir = format::parent(&doc.path);
        match nav::definition(&a, offset) {
            Some(nav::Target::Here(span)) => vec![here(&span)],
            Some(nav::Target::Imported(name)) => external(&doc.path, &a)
                .locations
                .remove(&name)
                .map(|(path, range)| Location { path, range })
                .into_iter()
                .collect(),
            Some(nav::Target::Import(i)) => a.imports[i]
                .path
                .iter()
                .map(|p| file(format::join(dir, p)))
                .collect(),
            Some(nav::Target::Module(i)) => {
                let m = &a.modules[i];
                match &m.path {
                    Some(p) => vec![file(format::join(dir, p))],
                    None => host::project_of(&doc.path)
                        .and_then(|project| {
                            format::module_candidates(dir, &m.name)
                                .into_iter()
                                .find(|c| project.exists(c).unwrap_or(false))
                        })
                        .map(file)
                        .into_iter()
                        .collect(),
                }
            }
            None => Vec::new(),
        }
    }
}

impl HoverProvider for Just {
    fn hover(&mut self, doc: &Document, at: Position) -> Option<Hover> {
        let idx = LineIndex::new(&doc.text);
        let a = analyze(&doc.text);
        let (md, span) = nav::hover(&a, &doc.text, idx.offset(at))?;
        Some(Hover::new(md).range(idx.range(&span)))
    }
}

// ---------------------------------------------------------------------------
// Formatting

impl LanguageFeatures for Just {
    fn format(
        &mut self,
        doc: &Document,
        range: Option<Range>,
        _options: FormatOptions,
    ) -> Result<Vec<TextEdit>, Error> {
        let project = host::project_of(&doc.path)
            .ok_or_else(|| Error::NotFound(format!("{} is not in an open project", doc.path)))?;
        let a = analyze(&doc.text);
        let dir = format::parent(&doc.path);
        let rewritten = format::rewrite_paths(&a, &doc.text, dir, |name| {
            format::module_candidates(dir, name)
                .into_iter()
                .find(|c| project.exists(c).unwrap_or(false))
        });
        let out = project.run_process("just", &format::dump_args(), Some(&rewritten.text))?;
        if out.status != Some(0) {
            let msg = match check::parse(&out.stderr) {
                Some(e) => match e.location {
                    Some(loc) => format!("{} (line {})", e.message, loc.line + 1),
                    None => e.message,
                },
                None => out
                    .stderr
                    .trim()
                    .lines()
                    .next()
                    .unwrap_or("just failed")
                    .to_owned(),
            };
            return Err(Error::Failed(format!("just can't format this file: {msg}")));
        }
        let formatted = rewritten.restore(&out.stdout);
        let idx = LineIndex::new(&doc.text);
        let lines = range.map(|r| (r.start.line as usize, r.end.line as usize));
        Ok(format::edits(&doc.text, &formatted, lines)
            .into_iter()
            .map(|(span, text)| TextEdit {
                range: idx.range(&span),
                text,
            })
            .collect())
    }
}

register_plugin!(
    Just,
    syntax,
    providers,
    hover,
    diagnostics,
    language_features,
    injections
);

#[cfg(test)]
mod tests;
