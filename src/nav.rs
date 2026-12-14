//! Hover and go to declaration.

use crate::analysis::{Analysis, Scope, Span};
use crate::builtins;
use crate::complete::short;

/// What a name at an offset refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A span in this file.
    Here(Span),
    /// A recipe, variable or function of an imported file.
    Imported(String),
    /// A file: an import or a module.
    Import(usize),
    Module(usize),
}

fn contains(span: &Span, offset: usize) -> bool {
    span.start <= offset && offset <= span.end && span.start < span.end
}

pub fn definition(a: &Analysis, offset: usize) -> Option<Target> {
    if let Some(r) = a.refs.iter().find(|r| contains(&r.span, offset)) {
        let local = match r.scope {
            Scope::Recipe(i) => a
                .recipes
                .get(i)
                .and_then(|rec| rec.params.iter().find(|p| p.name == r.name))
                .map(|p| p.span.clone()),
            Scope::Function(i) => a
                .functions
                .get(i)
                .and_then(|f| f.params.iter().find(|(n, _)| *n == r.name))
                .map(|(_, s)| s.clone()),
            Scope::Global => None,
        };
        return local
            .or_else(|| a.assignment(&r.name).map(|v| v.span.clone()))
            .map(Target::Here)
            .or_else(|| {
                builtins::constant(&r.name)
                    .is_none()
                    .then(|| Target::Imported(r.name.clone()))
            });
    }
    if let Some(d) = a.recipe_refs.iter().find(|d| contains(&d.span, offset)) {
        return a
            .recipe(&d.name)
            .map(|r| Target::Here(r.span.clone()))
            .or_else(|| Some(Target::Imported(d.name.clone())));
    }
    if let Some(c) = a.calls.iter().find(|c| contains(&c.span, offset)) {
        if builtins::function(&c.name).is_some() {
            return None;
        }
        return a
            .functions
            .iter()
            .find(|f| f.name == c.name)
            .map(|f| Target::Here(f.span.clone()))
            .or_else(|| Some(Target::Imported(c.name.clone())));
    }
    if let Some(i) = a
        .imports
        .iter()
        .position(|im| contains(&im.literal, offset))
    {
        return Some(Target::Import(i));
    }
    if let Some(i) = a.modules.iter().position(|m| {
        contains(&m.span, offset) || m.literal.as_ref().is_some_and(|l| contains(l, offset))
    }) {
        return Some(Target::Module(i));
    }
    None
}

/// Markdown for the name at `offset`, and the span it describes.
pub fn hover(a: &Analysis, text: &str, offset: usize) -> Option<(String, Span)> {
    let code = |s: &str| format!("```just\n{s}\n```");
    if let Some(c) = a.calls.iter().find(|c| contains(&c.span, offset)) {
        if let Some(f) = a.functions.iter().find(|f| f.name == c.name) {
            let params: Vec<&str> = f.params.iter().map(|(n, _)| n.as_str()).collect();
            let body = text.get(f.value.clone()).unwrap_or("").trim();
            return Some((
                code(&format!("{}({}) := {}", f.name, params.join(", "), body)),
                c.span.clone(),
            ));
        }
        let f = builtins::function(&c.name)?;
        let mut md = format!("{}\n\n{}", code(f.signature), f.doc);
        if let Some(d) = f.deprecated {
            md.push_str(&format!("\n\n**Deprecated:** {d}"));
        }
        return Some((md, c.span.clone()));
    }
    if let Some(r) = a.refs.iter().find(|r| contains(&r.span, offset)) {
        if let Scope::Recipe(i) = r.scope
            && let Some(rec) = a.recipes.get(i)
            && let Some(p) = rec.params.iter().find(|p| p.name == r.name)
        {
            let mut md = format!("Parameter `{}` of recipe `{}`", p.name, rec.name);
            if let Some(d) = &p.default {
                md.push_str(&format!(
                    ", default `{}`",
                    short(text.get(d.clone()).unwrap_or(""), 60)
                ));
            }
            return Some((md, r.span.clone()));
        }
        if let Some(v) = a.assignment(&r.name) {
            return Some((variable(a, text, v.name.as_str()), r.span.clone()));
        }
        if let Some(value) = builtins::constant(&r.name) {
            return Some((format!("Constant `{}`: `{value}`", r.name), r.span.clone()));
        }
        return None;
    }
    if let Some(d) = a.recipe_refs.iter().find(|d| contains(&d.span, offset)) {
        let r = a.recipe(&d.name)?;
        return Some((recipe(a, r), d.span.clone()));
    }
    if let Some(r) = a.recipes.iter().find(|r| contains(&r.span, offset)) {
        return Some((recipe(a, r), r.span.clone()));
    }
    if let Some(v) = a.assignments.iter().find(|v| contains(&v.span, offset)) {
        return Some((variable(a, text, &v.name), v.span.clone()));
    }
    if let Some(s) = a.settings.iter().find(|s| contains(&s.span, offset)) {
        let def = builtins::setting(&s.name)?;
        let mut md = format!("**set {}**\n\n{}", def.name, def.doc);
        if let Some(d) = def.deprecated {
            md.push_str(&format!("\n\n**Deprecated:** {d}"));
        }
        return Some((md, s.span.clone()));
    }
    if let Some(at) = a.attributes.iter().find(|at| contains(&at.span, offset)) {
        let def = builtins::attribute(&at.name)?;
        return Some((
            format!("{}\n\n{}", code(def.signature), def.doc),
            at.span.clone(),
        ));
    }
    if let Some(m) = a.modules.iter().find(|m| contains(&m.span, offset)) {
        let path = m
            .path
            .clone()
            .unwrap_or_else(|| format!("{0}.just, {0}/mod.just or {0}/justfile", m.name));
        return Some((
            format!(
                "Module `{}` from `{path}`: run its recipes as `just {}::recipe`",
                m.name, m.name
            ),
            m.span.clone(),
        ));
    }
    None
}

fn variable(a: &Analysis, text: &str, name: &str) -> String {
    let v = a.assignment(name).expect("caller checked");
    let line = text.get(v.line.clone()).unwrap_or("").trim_end();
    let mut md = format!("```just\n{line}\n```");
    if v.export {
        md.push_str("\n\nExported to recipes as an environment variable.");
    }
    md
}

fn recipe(a: &Analysis, r: &crate::analysis::Recipe) -> String {
    let mut md = String::from("```just\n");
    for at in a.attrs(&r.attrs) {
        md.push_str(&format!("[{}]\n", at.name));
    }
    if r.quiet {
        md.push('@');
    }
    md.push_str(&r.signature());
    md.push_str("\n```");
    if let Some(d) = &r.doc {
        md.push_str("\n\n");
        md.push_str(d);
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyze;

    #[test]
    fn definitions() {
        let text = "v := 'a'\nbuild x:\n  echo {{x}} {{v}}\nall: (build v)\n";
        let a = analyze(text);
        let at = |needle: &str, nth: usize| text.match_indices(needle).nth(nth).unwrap().0;
        assert_eq!(
            definition(&a, at("{{x", 0) + 2),
            Some(Target::Here(at("x:", 0)..at("x:", 0) + 1))
        );
        assert_eq!(definition(&a, at("{{v", 0) + 2), Some(Target::Here(0..1)));
        assert_eq!(
            definition(&a, at("(build", 0) + 2),
            Some(Target::Here(at("build", 0)..at("build", 0) + 5))
        );
    }

    #[test]
    fn hovers() {
        let text = "# Builds it\nbuild x='1':\n  echo {{uppercase(x)}}\n";
        let a = analyze(text);
        let (md, _) = hover(&a, text, text.find("uppercase").unwrap()).unwrap();
        assert!(md.contains("uppercase(s)"));
        let (md, _) = hover(&a, text, text.find("build").unwrap()).unwrap();
        assert!(md.contains("build x=…") && md.contains("Builds it"), "{md}");
        let (md, _) = hover(&a, text, text.find("(x)").unwrap() + 1).unwrap();
        assert!(md.contains("Parameter `x`"), "{md}");
    }
}
