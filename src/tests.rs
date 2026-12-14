use super::*;
use openidea_plugin::ProcessOutput;
use openidea_plugin::mock::MockHost;

const LANGUAGE: &str = "just";

/// A justfile that uses most of the language; `just --dump` accepts it.
pub const SAMPLE: &str = r#"#!/usr/bin/env just --justfile
set shell := ["bash", "-euo", "pipefail", "-c"]
set dotenv-load
set positional-arguments := false

import? 'local.just'
mod? deploy

version := "1.2.3"
export RUST_LOG := env("RUST_LOG", "info")
target := if os() == "macos" { "aarch64-apple-darwin" } else { "x86_64-unknown-linux-gnu" }
greeting := f'Hello {{ version }}!'
alias b := build

# List the recipes
default:
    @just --list

# Build the project
[group('dev')]
build profile="debug" *features: (check profile)
    cargo build --profile {{ profile }} {{ features }}
    -echo "built {{{{literal}}"

[private]
check $profile:
    echo "checking $profile with {{ BOLD }}{{ uppercase(target) }}{{ NORMAL }}"

[script('python3')]
report:
    print("{{ version }}")

stats:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "{{ greeting }}"

release: build && (check "release")
    echo {{ quote(version) }}
"#;

fn lint_text(text: &str) -> Vec<lint::Finding> {
    let a = analyze(text);
    lint::lint(&a, &External::complete(), lint::Options::default())
}

fn codes(text: &str) -> Vec<&'static str> {
    lint_text(text).into_iter().map(|f| f.code).collect()
}

#[test]
fn sample_has_no_problems() {
    let findings = lint_text(SAMPLE);
    assert!(findings.is_empty(), "{findings:#?}");
}

#[test]
fn sample_items() {
    let a = analyze(SAMPLE);
    let names: Vec<&str> = a.recipes.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        ["default", "build", "check", "report", "stats", "release"]
    );
    let build = a.recipe("build").unwrap();
    assert_eq!(build.signature(), "build profile=… *features");
    assert_eq!(build.doc.as_deref(), Some("Build the project"));
    assert_eq!(build.arity(), (0, None));
    assert!(a.recipe("check").unwrap().params[0].exported);
    assert_eq!(
        a.recipe("stats").unwrap().shebang.as_ref().unwrap().1,
        "bash"
    );
    assert_eq!(a.assignments.len(), 4);
    assert!(a.assignment("RUST_LOG").unwrap().export);
    assert_eq!(a.aliases[0].name, "b");
    assert_eq!(a.imports[0].path.as_deref(), Some("local.just"));
    assert!(a.imports[0].optional);
    assert_eq!(a.modules[0].name, "deploy");
    assert!(a.flag("dotenv-load"));
    assert!(!a.flag("positional-arguments"));
    let deps: Vec<(&str, Option<usize>)> = a
        .recipe_refs
        .iter()
        .map(|d| (d.name.as_str(), d.argc))
        .collect();
    assert_eq!(
        deps,
        [
            ("build", None),
            ("check", Some(1)),
            ("build", Some(0)),
            ("check", Some(1))
        ]
    );
}

#[test]
fn sample_highlights() {
    let a = analyze(SAMPLE);
    let kind_of = |needle: &str| {
        let at = SAMPLE.find(needle).unwrap();
        a.tokens
            .iter()
            .find(|(s, _)| s.start == at)
            .map(|(_, k)| *k)
    };
    assert_eq!(kind_of("set shell"), Some(Highlight::Keyword));
    assert_eq!(kind_of("shell :="), Some(Highlight::Property));
    assert_eq!(kind_of("\"bash\""), Some(Highlight::String));
    assert_eq!(kind_of("# Build the project"), Some(Highlight::DocComment));
    assert_eq!(kind_of("group"), Some(Highlight::Attribute));
    assert_eq!(kind_of("build profile"), Some(Highlight::Function));
    assert_eq!(kind_of("profile=\"debug\""), Some(Highlight::Variable));
    assert_eq!(kind_of("{{ profile }}"), Some(Highlight::Macro));
    assert_eq!(kind_of("{{{{literal"), Some(Highlight::Escape));
    assert_eq!(kind_of("uppercase"), Some(Highlight::Builtin));
    assert_eq!(kind_of("BOLD"), Some(Highlight::Constant));
    assert_eq!(kind_of("#!/usr/bin/env bash"), Some(Highlight::Macro));
    assert_eq!(kind_of("if os()"), Some(Highlight::Keyword));
    assert_eq!(kind_of("f'Hello"), Some(Highlight::Keyword));
    // Tokens never overlap.
    let mut sorted = a.tokens.clone();
    sorted.sort_by_key(|(s, _)| s.start);
    for w in sorted.windows(2) {
        assert!(w[0].0.end <= w[1].0.start, "overlap: {:?} {:?}", w[0], w[1]);
    }
}

#[test]
fn reports_unknown_names() {
    assert_eq!(codes("set bogus\n"), ["unknown-setting"]);
    assert_eq!(codes("[bogus]\nfoo:\n  echo\n"), ["unknown-attribute"]);
    assert_eq!(codes("foo:\n  echo {{ nope() }}\n"), ["undefined-function"]);
    assert_eq!(codes("foo:\n  echo {{ nope }}\n"), ["undefined-variable"]);
    assert_eq!(codes("foo: nope\n"), ["undefined-recipe"]);
    assert_eq!(codes("alias f := nope\n"), ["undefined-recipe"]);
    assert_eq!(codes("x := HEX + PATH_SEP\n"), Vec::<&str>::new());
}

#[test]
fn reports_argument_counts() {
    assert_eq!(
        codes("foo x y=\"1\" *z:\n  echo {{x}}{{y}}{{z}}\nbar: (foo)\n"),
        ["argument-count"]
    );
    assert_eq!(
        codes("foo x:\n  echo {{x}}\nbar: (foo \"a\" \"b\")\n"),
        ["argument-count"]
    );
    assert!(codes("foo x +y:\n  echo {{x}}{{y}}\nbar: (foo \"a\" \"b\" \"c\")\n").is_empty());
    assert_eq!(codes("x := uppercase()\n"), ["argument-count"]);
    assert_eq!(codes("x := replace('a', 'b')\n"), ["argument-count"]);
    assert!(codes("x := join('a', 'b', 'c') + env('A') + env('A', 'b')\n").is_empty());
    // An expression argument is one argument.
    assert!(codes("v := 'a'\nfoo x:\n  echo {{x}}\nbar: (foo v + \"b\")\n").is_empty());
}

#[test]
fn reports_duplicates_unless_platform_specific() {
    assert_eq!(codes("foo:\n  echo\nfoo:\n  echo\n"), ["duplicate-recipe"]);
    assert!(codes("[linux]\nfoo:\n  echo\n[macos]\nfoo:\n  echo\n").is_empty());
    assert!(codes("set allow-duplicate-recipes\nfoo:\n  echo\nfoo:\n  echo\n").is_empty());
    assert_eq!(codes("x := 'a'\nx := 'b'\n"), ["duplicate-variable"]);
    assert_eq!(
        codes("set shell := ['a']\nset shell := ['b']\n"),
        ["duplicate-setting"]
    );
    assert!(codes("[windows]\nset shell := ['a']\nset shell := ['b']\n").is_empty());
    assert_eq!(
        codes("foo:\n  echo\nalias foo := foo\n"),
        ["alias-conflict"]
    );
}

#[test]
fn reports_parameter_problems() {
    assert_eq!(codes("foo a a:\n  echo {{a}}\n"), ["duplicate-parameter"]);
    assert_eq!(
        codes("foo a='1' b:\n  echo {{a}}{{b}}\n"),
        ["parameter-order"]
    );
    assert_eq!(codes("foo *a b:\n  echo {{a}}{{b}}\n"), ["parameter-order"]);
    let unused = lint_text("foo a:\n  echo hi\n");
    assert_eq!(unused[0].code, "unused-parameter");
    assert!(unused[0].unnecessary);
    assert!(codes("set positional-arguments\nfoo a:\n  echo $1\n").is_empty());
    assert!(codes("foo $a:\n  echo $a\n").is_empty());
    assert!(codes("[positional-arguments]\nfoo a:\n  echo $1\n").is_empty());
}

#[test]
fn reports_setting_values_and_deprecations() {
    assert_eq!(codes("set shell := 'bash'\n"), ["setting-value"]);
    assert_eq!(codes("set dotenv-load := 'yes'\n"), ["setting-value"]);
    assert_eq!(codes("set tempdir\n"), ["setting-value"]);
    assert_eq!(codes("set windows-powershell\n"), ["deprecated"]);
    assert_eq!(codes("x := env_var('HOME')\n"), ["deprecated"]);
}

#[test]
fn reports_syntax_problems() {
    assert_eq!(
        codes("foo:\n    echo a\n\techo b\n"),
        ["inconsistent-indentation"]
    );
    assert_eq!(codes("x := 'abc\n"), ["unterminated-string"]);
    assert_eq!(
        codes("foo:\n  echo {{ x\nx := '1'\n"),
        ["unterminated-interpolation"]
    );
    assert_eq!(codes("  echo\n"), ["unexpected-indent"]);
    assert_eq!(codes("foo\n"), ["syntax"]);
}

#[test]
fn user_functions() {
    assert_eq!(codes("f(a) := a + 'x'\nx := f('1')\n"), ["unstable"]);
    assert!(codes("set unstable\nf(a, b) := a + b\nx := f('1', '2')\n").is_empty());
    assert_eq!(
        codes("set unstable\nf(a) := a\nx := f()\n"),
        ["argument-count"]
    );
    assert_eq!(codes("set unstable\nf(a) := b\n"), ["undefined-variable"]);
}

#[test]
fn imports_supply_names() {
    let text = "import 'lib.just'\nall: helper\n  echo {{ shared }}\n";
    let a = analyze(text);
    let mut ext = External::complete();
    ext.add(&analyze("shared := '1'\nhelper:\n  echo\n"));
    assert!(lint::lint(&a, &ext, lint::Options::default()).is_empty());
    // An import that can't be read: names may come from it.
    let mut unknown = External::complete();
    unknown.complete = false;
    assert!(
        lint::lint(
            &analyze("all: helper\n"),
            &unknown,
            lint::Options::default()
        )
        .is_empty()
    );
}

#[test]
fn injections_follow_the_interpreter() {
    let a = analyze(SAMPLE);
    let ranges = injection_ranges(&a, SAMPLE);
    let langs: Vec<&str> = ranges.iter().map(|(_, l)| *l).collect();
    assert!(langs.contains(&"shellscript"));
    assert!(langs.contains(&"python"));
    let python = ranges.iter().find(|(_, l)| *l == "python").unwrap();
    assert_eq!(&SAMPLE[python.0.clone()], "print(\"");
    // The shebang line is not part of the script's range.
    let stats = SAMPLE.find("    set -euo").unwrap() + 4;
    let shell = ranges.iter().find(|(r, _)| r.start == stats).unwrap();
    assert!(SAMPLE[shell.0.clone()].starts_with("set -euo pipefail\n    echo \""));
    assert_eq!(language_of("/usr/local/bin/python3.12"), Some("python"));
    assert_eq!(language_of("nu"), None);
}

#[test]
fn outline_and_folds() {
    let mut p = Just::default();
    let symbols = SyntaxProvider::outline(&mut p, LANGUAGE, SAMPLE);
    let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert!(
        names.starts_with(&[
            "deploy", "version", "RUST_LOG", "target", "greeting", "b", "default", "build"
        ]),
        "{names:?}"
    );
    let folds = SyntaxProvider::folding(&mut p, LANGUAGE, "# a\n# b\nfoo:\n  echo 1\n  echo 2\n");
    assert!(folds.contains(&Fold {
        start_line: 2,
        end_line: 4,
        kind: FoldKind::Region
    }));
    assert!(folds.contains(&Fold {
        start_line: 0,
        end_line: 1,
        kind: FoldKind::Comment
    }));
}

#[test]
fn diagnostics_provider_reads_imports() {
    let host = MockHost::install().with_capabilities(&["project.read", "events"]);
    host.add_file("lib.just", "helper:\n  echo\n");
    let text = "import 'lib.just'\nall: helper missing\n";
    host.open_editor("/project/justfile", LANGUAGE, text, &[]);
    host.refresh_diagnostics(&mut Just::default());
    let diags = &host.provider_diagnostics()["/project/justfile"];
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].code.as_deref(), Some("undefined-recipe"));
    assert_eq!(
        diags[0].range.start,
        Position {
            line: 1,
            character: 12
        }
    );
}

#[test]
fn formats_with_just_dump() {
    let host = MockHost::install().with_capabilities(&["project.read", "process:just"]);
    host.add_file("tools.just", "x:\n  echo\n");
    host.on_process("just", |args, stdin| {
        assert_eq!(
            args,
            [
                "--justfile",
                "-",
                "--dump",
                "--color",
                "never",
                "--unstable"
            ]
        );
        assert_eq!(
            stdin,
            Some("mod tools '/project/tools.just'\nfoo   :=  'a'\nbar:\n  echo {{foo}}\n")
        );
        Ok(ProcessOutput {
            status: Some(0),
            stdout: "mod tools '/project/tools.just'\nfoo := 'a'\nbar:\n    echo {{ foo }}\n"
                .into(),
            stderr: String::new(),
        })
    });
    let doc = Document {
        path: "/project/justfile".into(),
        language: LANGUAGE.into(),
        version: 1,
        text: "mod tools\nfoo   :=  'a'\nbar:\n  echo {{foo}}\n".into(),
    };
    let edits = Just::default()
        .format(
            &doc,
            None,
            FormatOptions {
                tab_size: 4,
                insert_spaces: true,
            },
        )
        .unwrap();
    let idx = LineIndex::new(&doc.text);
    let mut text = doc.text.clone();
    for e in edits.iter().rev() {
        let span = idx.offset(e.range.start)..idx.offset(e.range.end);
        text.replace_range(span, &e.text);
    }
    assert_eq!(text, "mod tools\nfoo := 'a'\nbar:\n    echo {{ foo }}\n");
    assert_eq!(edits.len(), 2, "the unchanged lines keep their place");
}

#[test]
fn formatting_reports_just_errors() {
    let _host = {
        let h = MockHost::install().with_capabilities(&["project.read", "process:just"]);
        h.on_process("just", |_, _| {
            Ok(ProcessOutput {
                status: Some(1),
                stdout: String::new(),
                stderr: "error: unknown setting `bogus`\n ——▶ justfile:1:5\n  │\n1 │ set bogus\n  │     ^^^^^\n".into(),
            })
        });
        h
    };
    let doc = Document {
        path: "/project/justfile".into(),
        language: LANGUAGE.into(),
        version: 1,
        text: "set bogus\n".into(),
    };
    let err = Just::default()
        .format(
            &doc,
            None,
            FormatOptions {
                tab_size: 4,
                insert_spaces: true,
            },
        )
        .unwrap_err();
    assert!(
        err.to_string().contains("unknown setting `bogus` (line 1)"),
        "{err}"
    );
}

#[test]
fn checks_on_save_and_clears_when_fixed() {
    let host = MockHost::install().with_capabilities(&["project.read", "events", "process:just"]);
    // An error only just finds: the module's recipe is missing.
    host.add_file("justfile", "mod tools\nall: tools::nope\n");
    host.on_process("just", |args, _| {
        assert_eq!(&args[..2], ["--justfile", "/project/justfile"]);
        Ok(ProcessOutput {
            status: Some(1),
            stdout: String::new(),
            stderr: "error: variable `nope` not defined\n ——▶ tools.just:2:10\n  │\n2 │   echo {{nope}}\n  │          ^^^^\n".into(),
        })
    });
    host.add_file("tools.just", "x:\n  echo {{nope}}\n");
    let mut p = Just::default();
    p.handle_events(
        &[
            Event::FileSaved("/project/justfile".into()),
            Event::FileSaved("/project/a.txt".into()),
        ],
        &host.invocation(),
    );
    assert_eq!(host.process_runs().len(), 1, "only justfiles are checked");
    let published = host.diagnostics();
    let d = &published["/project/tools.just"][0];
    assert_eq!(d.message, "variable `nope` not defined");
    assert_eq!(d.source.as_deref(), Some("just"));
    assert_eq!(
        (
            d.range.start.line,
            d.range.start.character,
            d.range.end.character
        ),
        (1, 9, 13)
    );
    assert!(published.get("/project/justfile").is_none_or(Vec::is_empty));

    host.on_process("just", |_, _| {
        Ok(ProcessOutput {
            status: Some(0),
            stdout: String::new(),
            stderr: String::new(),
        })
    });
    p.handle_events(
        &[Event::FileSaved("/project/justfile".into())],
        &host.invocation(),
    );
    assert!(
        host.diagnostics()
            .get("/project/tools.just")
            .is_none_or(Vec::is_empty),
        "fixed problems are cleared"
    );
}

#[test]
fn completion_and_hover_through_the_providers() {
    let _host = MockHost::install();
    let text = "set \n";
    let doc = Document {
        path: "/project/justfile".into(),
        language: LANGUAGE.into(),
        version: 1,
        text: text.into(),
    };
    let items = Just::default().completion(
        &doc,
        Position {
            line: 0,
            character: 4,
        },
        None,
    );
    let shell = items.iter().find(|i| i.label == "shell").unwrap();
    assert!(shell.snippet && shell.insert_text.starts_with("shell := [\"${1:bash}\""));
    let doc = Document {
        text: "x := uppercase('a')\n".into(),
        ..doc
    };
    let hover = Just::default()
        .hover(
            &doc,
            Position {
                line: 0,
                character: 7,
            },
        )
        .unwrap();
    assert!(hover.markdown.contains("uppercase(s)"));
}

#[test]
fn is_justfile_names() {
    assert!(is_justfile("/p/justfile"));
    assert!(is_justfile("/p/Justfile"));
    assert!(is_justfile("/p/.justfile"));
    assert!(is_justfile("/p/ci.just"));
    assert!(!is_justfile("/p/justfile.md"));
}

/// Lints real justfiles: `JUSTFILES="a b" cargo test lint_files -- --ignored --nocapture`.
#[test]
#[ignore]
fn lint_files() {
    for path in std::env::var("JUSTFILES")
        .unwrap_or_default()
        .split_whitespace()
    {
        let text = std::fs::read_to_string(path).unwrap();
        let a = analyze(&text);
        let mut ext = External::complete();
        // Read imports from disk like the plugin reads them from the project.
        for im in &a.imports {
            if let Some(p) = &im.path {
                match std::fs::read_to_string(format::join(format::parent(path), p)) {
                    Ok(t) => ext.add(&analyze(&t)),
                    Err(_) if im.optional => {}
                    Err(_) => ext.complete = false,
                }
            }
        }
        let idx = LineIndex::new(&text);
        for f in lint::lint(&a, &ext, lint::Options::default()) {
            let p = idx.position(f.span.start);
            println!(
                "{path}:{}:{}: {:?} {}: {}",
                p.line + 1,
                p.character + 1,
                f.level,
                f.code,
                f.message
            );
        }
    }
}
