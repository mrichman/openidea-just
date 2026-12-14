//! Formatting through `just --dump`, which prints a justfile in just's
//! canonical format (the same as `just --fmt`) without running anything.
//!
//! The editor's text is unsaved, so it goes to just on stdin. just resolves
//! `import` and `mod` paths relative to the justfile, which stdin doesn't
//! have: they are rewritten to absolute paths first and restored in the
//! output.

use crate::analysis::{Analysis, Span};

pub struct Rewritten {
    pub text: String,
    /// (text in just's output, original text), applied in order.
    restore: Vec<(String, String)>,
}

impl Rewritten {
    pub fn restore(&self, output: &str) -> String {
        let mut out = output.to_owned();
        for (from, to) in &self.restore {
            out = out.replacen(from.as_str(), to, 1);
        }
        out
    }
}

pub fn join(dir: &str, path: &str) -> String {
    if path.starts_with('/') || path.starts_with('~') || is_windows_absolute(path) {
        return path.to_owned();
    }
    let mut parts: Vec<&str> = dir.split('/').collect();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn is_windows_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// Files a `mod name` without a path may load, in just's order.
pub fn module_candidates(dir: &str, name: &str) -> Vec<String> {
    vec![
        format!("{dir}/{name}.just"),
        format!("{dir}/{name}/mod.just"),
        format!("{dir}/{name}/justfile"),
        format!("{dir}/{name}/Justfile"),
        format!("{dir}/{name}/.justfile"),
    ]
}

/// Makes the import and module paths of `text` absolute against `dir`.
/// `module_file` finds the file of a `mod name` without a path.
pub fn rewrite_paths(
    a: &Analysis,
    text: &str,
    dir: &str,
    module_file: impl Fn(&str) -> Option<String>,
) -> Rewritten {
    let mut edits: Vec<(Span, String)> = Vec::new();
    let mut restore = Vec::new();
    let absolute = |literal: &Span, path: &str| -> Option<(Span, String, String)> {
        let abs = join(dir, path);
        if abs == path || abs.contains('\'') {
            return None;
        }
        Some((
            literal.clone(),
            format!("'{abs}'"),
            text[literal.clone()].to_owned(),
        ))
    };
    let mut items: Vec<(Span, String, String)> = Vec::new();
    for im in &a.imports {
        if let Some(p) = &im.path {
            items.extend(absolute(&im.literal, p));
        }
    }
    for m in &a.modules {
        match (&m.literal, &m.path) {
            (Some(lit), Some(p)) => items.extend(absolute(lit, p)),
            (None, _) => {
                if let Some(file) = module_file(&m.name).filter(|f| !f.contains('\'')) {
                    items.push((m.span.end..m.span.end, format!(" '{file}'"), String::new()));
                }
            }
            _ => {}
        }
    }
    // Restore in source order, which is also the order of just's output.
    items.sort_by_key(|(s, _, _)| s.start);
    for (span, with, original) in items {
        restore.push((with.clone(), original));
        edits.push((span, with));
    }
    let mut out = text.to_owned();
    edits.sort_by_key(|(s, _)| std::cmp::Reverse(s.start));
    for (span, with) in edits {
        out.replace_range(span, &with);
    }
    Rewritten { text: out, restore }
}

/// The arguments for formatting stdin.
pub fn dump_args() -> Vec<String> {
    [
        "--justfile",
        "-",
        "--dump",
        "--color",
        "never",
        "--unstable",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

/// Edits that turn `old` into `new`, as (byte span of `old`, replacement).
/// With `lines` (inclusive, 0-based), only changes touching those lines.
pub fn edits(old: &str, new: &str, lines: Option<(usize, usize)>) -> Vec<(Span, String)> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let mut offsets = Vec::with_capacity(a.len() + 1);
    let mut acc = 0;
    offsets.push(0);
    for l in &a {
        acc += l.len();
        offsets.push(acc);
    }
    let mut hunks = Vec::new();
    diff(&a, &b, &mut hunks);
    hunks
        .into_iter()
        .filter(|h| {
            lines.is_none_or(|(s, e)| {
                if h.0 == h.1 {
                    h.0 >= s && h.0 <= e + 1
                } else {
                    h.0 <= e && h.1 > s
                }
            })
        })
        .map(|(i0, i1, j0, j1)| (offsets[i0]..offsets[i1], b[j0..j1].concat()))
        .collect()
}

/// Line hunks (old start, old end, new start, new end) between `a` and `b`.
fn diff(a: &[&str], b: &[&str], out: &mut Vec<(usize, usize, usize, usize)>) {
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf]
    {
        suf += 1;
    }
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    if am.is_empty() && bm.is_empty() {
        return;
    }
    let (n, m) = (am.len(), bm.len());
    if n * m > 4_000_000 {
        out.push((pre, pre + n, pre, pre + m));
        return;
    }
    // Longest common subsequence of the middle lines.
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if am[i] == bm[j] {
                t[(i + 1) * w + j + 1] + 1
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut start: Option<(usize, usize)> = None;
    while i < n || j < m {
        if i < n && j < m && am[i] == bm[j] {
            if let Some((si, sj)) = start.take() {
                out.push((pre + si, pre + i, pre + sj, pre + j));
            }
            i += 1;
            j += 1;
        } else {
            start.get_or_insert((i, j));
            if j < m && (i == n || t[i * w + j + 1] >= t[(i + 1) * w + j]) {
                j += 1;
            } else {
                i += 1;
            }
        }
    }
    if let Some((si, sj)) = start {
        out.push((pre + si, pre + n, pre + sj, pre + m));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyze;

    fn apply(old: &str, edits: &[(Span, String)]) -> String {
        let mut s = old.to_owned();
        let mut sorted = edits.to_vec();
        sorted.sort_by_key(|(sp, _)| std::cmp::Reverse(sp.start));
        for (sp, t) in sorted {
            s.replace_range(sp, &t);
        }
        s
    }

    #[test]
    fn diffs_lines() {
        let old = "a\nb\nc\nd\ne\n";
        let new = "a\nB\nc\nd\nx\ne\n";
        let e = edits(old, new, None);
        assert_eq!(e.len(), 2);
        assert_eq!(apply(old, &e), new);
        let only_first = edits(old, new, Some((0, 1)));
        assert_eq!(apply(old, &only_first), "a\nB\nc\nd\ne\n");
        assert!(edits(old, old, None).is_empty());
        assert_eq!(apply("x", &edits("x", "x\n", None)), "x\n");
    }

    #[test]
    fn rewrites_and_restores_paths() {
        let text = "import 'a.just'\nimport? \"../b.just\"\nmod tools\nmod web 'web/mod.just'\nmod? gone\n";
        let a = analyze(text);
        let r = rewrite_paths(&a, text, "/p/q", |name| {
            (name == "tools").then(|| "/p/q/tools.just".to_owned())
        });
        assert_eq!(
            r.text,
            "import '/p/q/a.just'\nimport? '/p/b.just'\nmod tools '/p/q/tools.just'\nmod web '/p/q/web/mod.just'\nmod? gone\n"
        );
        // just prints the items back with its spacing; the paths come back as written.
        assert_eq!(r.restore(&r.text), text);
    }

    #[test]
    fn joins_paths() {
        assert_eq!(join("/a/b", "c.just"), "/a/b/c.just");
        assert_eq!(join("/a/b", "./x/../c.just"), "/a/b/c.just");
        assert_eq!(join("/a/b", "~/c.just"), "~/c.just");
        assert_eq!(join("/a/b", "/c.just"), "/c.just");
    }
}
