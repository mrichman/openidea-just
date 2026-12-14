# Just for OpenIDEA

Support for [just](https://github.com/casey/just) justfiles in [OpenIDEA](https://github.com/l0ng-ai/openidea): `justfile`, `Justfile`, `.justfile` and `*.just` files.

## Features

**Highlighting.** Recipes, parameters, dependencies, variables, settings, attributes, keywords, strings (including `x'…'` and `f'…'`), escapes, backticks, comments, doc comments and `{{ interpolations }}`. Recipe bodies are highlighted in their own language:

| Recipe | Body language |
| --- | --- |
| `#!/usr/bin/env bash` (`sh`, `zsh`, …) or a plain recipe with the default shell | Shell Script |
| `#!/usr/bin/env python3`, `uv run --script`, `[script('python3')]` | Python |
| `node`, `bun`, `deno` | JavaScript |
| `ruby`, `perl`, `pwsh` | Ruby, Perl, PowerShell |

Plain recipes follow `set shell`. The Structure view lists modules, variables, functions, aliases and recipes. Recipes and runs of comment lines fold.

**Problems while you type.** These are the errors `just` reports when it loads a file, so you see them before you run anything:

- unknown settings, attributes and functions; setting values of the wrong type
- undefined variables, recipes (in dependencies and aliases) and functions, including names from `import`ed files
- wrong argument counts for recipe dependencies, built-in functions and user functions
- duplicate recipes, variables, aliases, settings and parameters (allowed with `[linux]`/`[macos]`/… or `set allow-duplicate-*`)
- an alias named like a recipe; parameters after a variadic one or without a default after one with a default
- inconsistent recipe indentation, stray indentation, unterminated strings, backticks and interpolations

It also reports things `just` accepts but you probably don't want:

- unused recipe parameters, shown faded (not reported with `set positional-arguments`, `[positional-arguments]`, `set export` or `$param`)
- deprecated settings and functions (`windows-shell`, `windows-powershell`, `env_var`, `env_var_or_default`)
- user-defined functions without `set unstable`

**Problems from `just` on open and save.** `just --dump` loads the saved file with its imports and modules and reports the first error it finds. Errors in imported files and modules show in those files. `--dump` only prints the justfile: it doesn't run recipes, backticks, `shell()` or `dotenv-command`.

**Formatting.** Reformat Code, Reformat Selection and format on save use `just --dump`, which is just's own formatter (the same output as `just --fmt`). Only the lines that change are edited. `set indentation` is respected. Reformat Selection keeps the changes on the selected lines. The unsaved text goes to just on stdin, with `import` and `mod` paths made absolute so just can find those files, and restored afterwards.

Select the formatter under **Settings › Editor › Code Style › Formatter › Plugin Formatters** if another one is configured for Just.

**Completion.**

- Keywords and recipe snippets at the start of a line.
- Settings after `set`, inserted with a value template.
- Attributes inside `[…]`.
- Recipes in dependencies and after `alias x :=`.
- Parameters, variables, built-in and user functions, constants and `if` in expressions, dependency arguments and `{{ }}` interpolations.

**Hover and Go to Declaration.** Hover shows built-in function, setting and attribute documentation, recipe signatures with doc comments, and variable definitions. Go to Declaration (`⌘B` / `Ctrl+B`) jumps from a recipe, variable, parameter or function to its definition (also in imported files), and from an `import` or `mod` to its file.

## Requirements

- OpenIDEA 0.1.60 or later (plugin API 1.19+).
- [`just`](https://just.systems) on `PATH` for checking on save and formatting (`brew install just`). Highlighting, completion, hover and the checks while typing don't need it.

## Permissions

| Capability | Why |
| --- | --- |
| `project.read` (required) | Reads imported justfiles so their recipes and variables are known; publishes the problems `just` reports. |
| `events` (required) | Checks a justfile with `just` when you open or save it. |
| `process:just` (optional) | Runs `just --dump` to check and format. Refuse it and everything else keeps working. |

## Settings

**Settings › Plugins › Just**:

| Setting | Default | |
| --- | --- | --- |
| Check with just when a justfile is opened or saved | on | Runs `just --dump` on open/save. |
| Highlight recipe bodies as their script language | on | Embedded shell/Python/… highlighting of recipe bodies. Off: recipe bodies stay plain except comments, sigils and interpolations. |
| Report unused recipe parameters | on | |

The command **Just: Check Justfile with just** checks the current file on demand.

## Development

```sh
# The OpenIDEA plugin tool (once), matching the IDE release:
cargo install --locked --git https://github.com/l0ng-ai/openidea --tag v0.1.60 ide-host --bin openidea-plugin

cargo test                 # unit tests against the SDK's mock host
openidea-plugin build      # builds dist/plugin.wasm (wasm32-wasip2) and validates the package
openidea-plugin link       # loads this folder into OpenIDEA for development
```

After `link`, open **Settings › Plugins**, select **Just** under **Linked for development**, click **Review Permissions…** and allow it. After changes, run `openidea-plugin build` and **Reload from disk** in the plugin's details.

To check the linter against real justfiles (it should report no errors on files `just` accepts):

```sh
JUSTFILES="path/to/justfile other.just" cargo test lint_files -- --ignored --nocapture
```

### Layout

| File | |
| --- | --- |
| `plugin.toml` | Manifest: language, providers, command, settings, capabilities. |
| `languages/just.toml` | File detection, comments, indentation. |
| `src/analysis.rs` | Lexer and item parser: highlight tokens, recipes, variables, references, syntax problems. |
| `src/lint.rs` | Checks while typing. |
| `src/complete.rs`, `src/nav.rs` | Completion; hover and Go to Declaration. |
| `src/format.rs`, `src/check.rs` | `just --dump` formatting and diffing; parsing just's errors. |
| `src/builtins.rs` | just 1.59's functions, settings, attributes and constants with their docs. |
| `src/lib.rs` | The plugin: SDK traits, events, injections, structure, folding. |
