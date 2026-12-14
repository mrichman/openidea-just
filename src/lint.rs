//! Checks of a justfile's text, fast enough to run while typing.
//!
//! These are the errors `just` itself reports when it loads a justfile
//! (unknown settings, attributes and functions, undefined variables and
//! recipes, wrong argument counts, duplicates, bad indentation), plus a few
//! warnings it doesn't have (unused parameters, deprecated names).

use crate::analysis::{Analysis, ParamKind, Recipe, Scope, SettingValue, Span};
use crate::builtins::{self, MANY, PLATFORM_ATTRIBUTES, SettingKind};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Hint,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub span: Span,
    pub level: Level,
    pub message: String,
    pub code: &'static str,
    pub unnecessary: bool,
    pub deprecated: bool,
    /// Another place in the same file that explains it (the first definition).
    pub related: Option<(Span, String)>,
}

impl Finding {
    fn new(span: Span, level: Level, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            span,
            level,
            message: message.into(),
            code,
            unnecessary: false,
            deprecated: false,
            related: None,
        }
    }
}

/// Names that come from other files (imports).
#[derive(Default, Debug)]
pub struct External {
    /// Recipe name → (min, max) arguments.
    pub recipes: HashMap<String, (usize, Option<usize>)>,
    pub variables: HashSet<String>,
    /// User function name → parameter count.
    pub functions: HashMap<String, usize>,
    pub aliases: HashSet<String>,
    /// Where imported recipes, variables and functions are declared.
    pub locations: HashMap<String, (String, openidea_plugin::Range)>,
    /// False when an import could not be read: then names that are not
    /// found locally may still exist, and are not reported.
    pub complete: bool,
}

impl External {
    pub fn complete() -> Self {
        Self {
            complete: true,
            ..Self::default()
        }
    }

    /// Adds what a (parsed) imported file declares.
    pub fn add(&mut self, a: &Analysis) {
        for r in &a.recipes {
            self.recipes.insert(r.name.clone(), r.arity());
        }
        for v in &a.assignments {
            self.variables.insert(v.name.clone());
        }
        for f in &a.functions {
            self.functions.insert(f.name.clone(), f.params.len());
        }
        for al in &a.aliases {
            self.aliases.insert(al.name.clone());
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub unused_parameters: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            unused_parameters: true,
        }
    }
}

pub fn lint(a: &Analysis, ext: &External, opts: Options) -> Vec<Finding> {
    let mut out: Vec<Finding> = a
        .problems
        .iter()
        .map(|p| Finding::new(p.span.clone(), Level::Error, p.code, p.message.clone()))
        .collect();
    let platform = |attrs: &[usize]| {
        a.attrs(attrs)
            .any(|at| PLATFORM_ATTRIBUTES.contains(&at.name.as_str()))
    };

    // Settings.
    let mut seen_settings: HashMap<&str, usize> = HashMap::new();
    for (i, s) in a.settings.iter().enumerate() {
        let Some(def) = builtins::setting(&s.name) else {
            out.push(Finding::new(
                s.span.clone(),
                Level::Error,
                "unknown-setting",
                format!("Unknown setting `{}`", s.name),
            ));
            continue;
        };
        if let Some(msg) = def.deprecated {
            let mut f = Finding::new(s.span.clone(), Level::Warning, "deprecated", msg);
            f.deprecated = true;
            out.push(f);
        }
        let span = s.value_span.clone().unwrap_or(s.span.clone());
        let bad = match (def.kind, &s.value) {
            (SettingKind::Bool, SettingValue::Implicit | SettingValue::Bool(_)) => None,
            (SettingKind::Bool, _) => Some(format!("`{}` takes `true` or `false`", s.name)),
            (SettingKind::Str, SettingValue::Implicit) => Some(format!(
                "`{}` needs a value: `set {} := \"…\"`",
                s.name, s.name
            )),
            (SettingKind::Str, SettingValue::Bool(_) | SettingValue::List(_)) => {
                Some(format!("`{}` takes a string", s.name))
            }
            (SettingKind::List, SettingValue::Implicit) => Some(format!(
                "`{}` needs a value: `set {} := [\"command\", \"arg\"]`",
                s.name, s.name
            )),
            (SettingKind::List, SettingValue::Bool(_) | SettingValue::Str(_)) => Some(format!(
                "`{}` takes a list: `[\"command\", \"arg\", …]`",
                s.name
            )),
            _ => None,
        };
        if let Some(msg) = bad {
            out.push(Finding::new(span, Level::Error, "setting-value", msg));
        }
        if let Some(&first) = seen_settings.get(s.name.as_str()) {
            if !platform(&s.attrs) && !platform(&a.settings[first].attrs) {
                let mut f = Finding::new(
                    s.span.clone(),
                    Level::Error,
                    "duplicate-setting",
                    format!("Setting `{}` is set more than once", s.name),
                );
                f.related = Some((a.settings[first].span.clone(), "first set here".into()));
                out.push(f);
            }
        } else {
            seen_settings.insert(&s.name, i);
        }
    }

    // Attributes.
    for at in &a.attributes {
        if builtins::attribute(&at.name).is_none() {
            out.push(Finding::new(
                at.span.clone(),
                Level::Error,
                "unknown-attribute",
                format!("Unknown attribute `{}`", at.name),
            ));
        }
    }

    // Duplicate definitions.
    let allow_dup_recipes = a.flag("allow-duplicate-recipes");
    let allow_dup_vars = a.flag("allow-duplicate-variables");
    let mut recipes: HashMap<&str, usize> = HashMap::new();
    for (i, r) in a.recipes.iter().enumerate() {
        match recipes.get(r.name.as_str()) {
            Some(&first)
                if !allow_dup_recipes
                    && !platform(&r.attrs)
                    && !platform(&a.recipes[first].attrs) =>
            {
                let mut f = Finding::new(
                    r.span.clone(),
                    Level::Error,
                    "duplicate-recipe",
                    format!("Recipe `{}` is defined more than once", r.name),
                );
                f.related = Some((a.recipes[first].span.clone(), "first defined here".into()));
                out.push(f);
            }
            Some(_) => {}
            None => {
                recipes.insert(&r.name, i);
            }
        }
    }
    let mut vars: HashMap<&str, usize> = HashMap::new();
    for (i, v) in a.assignments.iter().enumerate() {
        match vars.get(v.name.as_str()) {
            Some(&first)
                if !allow_dup_vars
                    && !platform(&v.attrs)
                    && !platform(&a.assignments[first].attrs) =>
            {
                let mut f = Finding::new(
                    v.span.clone(),
                    Level::Error,
                    "duplicate-variable",
                    format!("Variable `{}` is defined more than once", v.name),
                );
                f.related = Some((
                    a.assignments[first].span.clone(),
                    "first defined here".into(),
                ));
                out.push(f);
            }
            Some(_) => {}
            None => {
                vars.insert(&v.name, i);
            }
        }
    }
    let mut aliases: HashMap<&str, usize> = HashMap::new();
    for (i, al) in a.aliases.iter().enumerate() {
        if let Some(&first) = aliases.get(al.name.as_str()) {
            if !platform(&al.attrs) && !platform(&a.aliases[first].attrs) {
                let mut f = Finding::new(
                    al.span.clone(),
                    Level::Error,
                    "duplicate-alias",
                    format!("Alias `{}` is defined more than once", al.name),
                );
                f.related = Some((a.aliases[first].span.clone(), "first defined here".into()));
                out.push(f);
            }
        } else {
            aliases.insert(&al.name, i);
        }
        if let Some(&r) = recipes.get(al.name.as_str()) {
            let mut f = Finding::new(
                al.span.clone(),
                Level::Error,
                "alias-conflict",
                format!("Alias `{}` has the same name as a recipe", al.name),
            );
            f.related = Some((a.recipes[r].span.clone(), "the recipe".into()));
            out.push(f);
        }
    }
    let mut functions: HashMap<&str, usize> = HashMap::new();
    for (i, func) in a.functions.iter().enumerate() {
        if let Some(&first) = functions.get(func.name.as_str()) {
            let mut f = Finding::new(
                func.span.clone(),
                Level::Error,
                "duplicate-function",
                format!("Function `{}` is defined more than once", func.name),
            );
            f.related = Some((a.functions[first].span.clone(), "first defined here".into()));
            out.push(f);
        } else {
            functions.insert(&func.name, i);
        }
        let mut params = HashSet::new();
        for (name, span) in &func.params {
            if !params.insert(name.as_str()) {
                out.push(Finding::new(
                    span.clone(),
                    Level::Error,
                    "duplicate-parameter",
                    format!("Function `{}` has duplicate parameter `{name}`", func.name),
                ));
            }
        }
    }
    if !a.functions.is_empty() && !a.flag("unstable") {
        for func in &a.functions {
            out.push(Finding::new(
                func.span.clone(),
                Level::Warning,
                "unstable",
                "User-defined functions are unstable: add `set unstable` or run just with `--unstable`",
            ));
        }
    }

    // Recipe parameters.
    for r in &a.recipes {
        params(r, &mut out);
    }

    // Dependencies and alias targets.
    for d in &a.recipe_refs {
        if d.name.contains("::") {
            continue; // a module's recipe
        }
        let arity = match recipes.get(d.name.as_str()) {
            Some(&i) => Some(a.recipes[i].arity()),
            None => ext.recipes.get(&d.name).copied(),
        };
        match (arity, d.argc) {
            (None, _) if ext.complete => {
                out.push(Finding::new(
                    d.span.clone(),
                    Level::Error,
                    "undefined-recipe",
                    format!("Recipe `{}` is not defined", d.name),
                ));
            }
            (Some((min, max)), Some(n)) if n < min || max.is_some_and(|m| n > m) => {
                let takes = match max {
                    Some(m) if m == min => format!("{min}"),
                    Some(m) => format!("{min} to {m}"),
                    None => format!("at least {min}"),
                };
                out.push(Finding::new(
                    d.span.clone(),
                    Level::Error,
                    "argument-count",
                    format!(
                        "Recipe `{}` takes {takes} argument{}, but {n} {} given",
                        d.name,
                        if takes == "1" { "" } else { "s" },
                        if n == 1 { "is" } else { "are" }
                    ),
                ));
            }
            _ => {}
        }
    }

    // Variables.
    let defined = |name: &str| vars.contains_key(name) || ext.variables.contains(name);
    for r in &a.refs {
        let local = match r.scope {
            Scope::Recipe(i) => a
                .recipes
                .get(i)
                .is_some_and(|rec| rec.params.iter().any(|p| p.name == r.name)),
            Scope::Function(i) => a
                .functions
                .get(i)
                .is_some_and(|f| f.params.iter().any(|(n, _)| *n == r.name)),
            Scope::Global => false,
        };
        if local || defined(&r.name) || builtins::constant(&r.name).is_some() {
            continue;
        }
        if ext.complete {
            out.push(Finding::new(
                r.span.clone(),
                Level::Error,
                "undefined-variable",
                format!("Variable `{}` is not defined", r.name),
            ));
        }
    }

    // Function calls.
    for c in &a.calls {
        let user = functions
            .get(c.name.as_str())
            .map(|&i| a.functions[i].params.len())
            .or(ext.functions.get(&c.name).copied());
        if let Some(n) = user {
            if c.argc != n {
                out.push(Finding::new(
                    c.span.clone(),
                    Level::Error,
                    "argument-count",
                    format!(
                        "Function `{}` takes {n} argument{}, but {} {} given",
                        c.name,
                        plural(n),
                        c.argc,
                        verb(c.argc)
                    ),
                ));
            }
            continue;
        }
        match builtins::function(&c.name) {
            Some(f) => {
                let (min, max) = (f.min as usize, f.max);
                if c.argc < min || (max != MANY && c.argc > max as usize) {
                    let takes = match max {
                        MANY => format!("at least {min} argument{}", plural(min)),
                        m if m as usize == min => format!("{min} argument{}", plural(min)),
                        m => format!("{min} or {m} arguments"),
                    };
                    out.push(Finding::new(
                        c.span.clone(),
                        Level::Error,
                        "argument-count",
                        format!(
                            "`{}` takes {takes}, but {} {} given",
                            c.name,
                            c.argc,
                            verb(c.argc)
                        ),
                    ));
                }
                if let Some(msg) = f.deprecated {
                    let mut finding =
                        Finding::new(c.span.clone(), Level::Warning, "deprecated", msg);
                    finding.deprecated = true;
                    out.push(finding);
                }
            }
            None if ext.complete => {
                out.push(Finding::new(
                    c.span.clone(),
                    Level::Error,
                    "undefined-function",
                    format!("Function `{}` is not defined", c.name),
                ));
            }
            None => {}
        }
    }

    // Unused parameters.
    if opts.unused_parameters && !a.flag("positional-arguments") && !a.flag("export") {
        for (i, r) in a.recipes.iter().enumerate() {
            if a.has_attr(&r.attrs, "positional-arguments") {
                continue;
            }
            for p in &r.params {
                if p.exported || p.name.starts_with('_') {
                    continue;
                }
                let used = a
                    .refs
                    .iter()
                    .any(|rf| rf.scope == Scope::Recipe(i) && rf.name == p.name);
                if !used {
                    let mut f = Finding::new(
                        p.span.clone(),
                        Level::Hint,
                        "unused-parameter",
                        format!(
                            "Parameter `{}` is never used: refer to it as `{{{{{}}}}}`, export it as `${}`, or use positional arguments",
                            p.name, p.name, p.name
                        ),
                    );
                    f.unnecessary = true;
                    out.push(f);
                }
            }
        }
    }

    out
}

fn params(r: &Recipe, out: &mut Vec<Finding>) {
    let mut seen = HashSet::new();
    let mut defaulted = false;
    for (i, p) in r.params.iter().enumerate() {
        if !seen.insert(p.name.as_str()) {
            out.push(Finding::new(
                p.span.clone(),
                Level::Error,
                "duplicate-parameter",
                format!("Recipe `{}` has duplicate parameter `{}`", r.name, p.name),
            ));
        }
        if p.kind != ParamKind::Plain && i + 1 < r.params.len() {
            out.push(Finding::new(
                r.params[i + 1].span.clone(),
                Level::Error,
                "parameter-order",
                "A parameter can't follow a variadic parameter",
            ));
        }
        if p.kind == ParamKind::Plain {
            if p.default.is_some() {
                defaulted = true;
            } else if defaulted {
                out.push(Finding::new(
                    p.span.clone(),
                    Level::Error,
                    "parameter-order",
                    format!(
                        "Parameter `{}` without a default follows a parameter with one",
                        p.name
                    ),
                ));
            }
        }
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn verb(n: usize) -> &'static str {
    if n == 1 { "is" } else { "are" }
}
