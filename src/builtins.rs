//! What `just` itself knows: built-in functions, settings, attributes and
//! constants, with the documentation shown by completion and hover.
//!
//! Kept in step with just 1.59 (`src/function.rs`, `src/setting.rs`,
//! `src/attribute.rs`, `src/constants.rs` and the README).

/// Unbounded maximum argument count (variadic functions).
pub const MANY: u8 = u8::MAX;

pub struct Function {
    pub name: &'static str,
    pub min: u8,
    pub max: u8,
    pub signature: &'static str,
    pub doc: &'static str,
    pub deprecated: Option<&'static str>,
}

const fn f(
    name: &'static str,
    min: u8,
    max: u8,
    signature: &'static str,
    doc: &'static str,
) -> Function {
    Function {
        name,
        min,
        max,
        signature,
        doc,
        deprecated: None,
    }
}

pub static FUNCTIONS: &[Function] = &[
    f(
        "absolute_path",
        1,
        1,
        "absolute_path(path)",
        "Absolute path to relative `path` in the working directory.",
    ),
    f(
        "append",
        2,
        2,
        "append(suffix, s)",
        "Append `suffix` to whitespace-separated strings in `s`.",
    ),
    f(
        "arch",
        0,
        0,
        "arch()",
        "Instruction set architecture, e.g. `\"aarch64\"` or `\"x86_64\"`.",
    ),
    f(
        "assert",
        2,
        2,
        "assert(condition, message)",
        "Error with `message` if `condition` is false.",
    ),
    f(
        "blake3",
        1,
        1,
        "blake3(string)",
        "BLAKE3 hash of `string` as a hexadecimal string.",
    ),
    f(
        "blake3_file",
        1,
        1,
        "blake3_file(path)",
        "BLAKE3 hash of the file at `path` as a hexadecimal string.",
    ),
    f(
        "bool",
        1,
        1,
        "bool(value)",
        "Converts `value` to the canonical boolean values.",
    ),
    f(
        "cache_directory",
        0,
        0,
        "cache_directory()",
        "The user-specific cache directory.",
    ),
    f(
        "canonicalize",
        1,
        1,
        "canonicalize(path)",
        "Canonicalize `path` by resolving symlinks and removing `.`, `..` and extra `/`.",
    ),
    f(
        "capitalize",
        1,
        1,
        "capitalize(s)",
        "Convert the first character of `s` to uppercase and the rest to lowercase.",
    ),
    f(
        "choose",
        2,
        2,
        "choose(n, alphabet)",
        "Generate a string of `n` randomly selected characters from `alphabet`.",
    ),
    f(
        "clean",
        1,
        1,
        "clean(path)",
        "Simplify `path` by removing extra path separators, intermediate `.` components and `..` where possible.",
    ),
    f(
        "config_directory",
        0,
        0,
        "config_directory()",
        "The user-specific configuration directory.",
    ),
    f(
        "config_local_directory",
        0,
        0,
        "config_local_directory()",
        "The local user-specific configuration directory.",
    ),
    f(
        "data_directory",
        0,
        0,
        "data_directory()",
        "The user-specific data directory.",
    ),
    f(
        "data_local_directory",
        0,
        0,
        "data_local_directory()",
        "The local user-specific data directory.",
    ),
    f(
        "datetime",
        1,
        1,
        "datetime(format)",
        "Local time formatted with `format` (strftime syntax).",
    ),
    f(
        "datetime_utc",
        1,
        1,
        "datetime_utc(format)",
        "UTC time formatted with `format` (strftime syntax).",
    ),
    f(
        "encode_uri_component",
        1,
        1,
        "encode_uri_component(s)",
        "Percent-encode characters in `s` except `[A-Za-z0-9_.!~*'()-]`.",
    ),
    f(
        "env",
        1,
        2,
        "env(key[, default])",
        "The environment variable `key`. Without `default`, aborts if it is not present.",
    ),
    Function {
        name: "env_var",
        min: 1,
        max: 1,
        signature: "env_var(key)",
        doc: "Deprecated alias for `env(key)`.",
        deprecated: Some("`env_var` is deprecated: use `env(key)`"),
    },
    Function {
        name: "env_var_or_default",
        min: 2,
        max: 2,
        signature: "env_var_or_default(key, default)",
        doc: "Deprecated alias for `env(key, default)`.",
        deprecated: Some("`env_var_or_default` is deprecated: use `env(key, default)`"),
    },
    f(
        "error",
        1,
        1,
        "error(message)",
        "Abort execution and report `message` to the user.",
    ),
    f(
        "executable_directory",
        0,
        0,
        "executable_directory()",
        "The user-specific executable directory.",
    ),
    f(
        "extension",
        1,
        1,
        "extension(path)",
        "Extension of `path`: `extension(\"/foo/bar.txt\")` is `txt`.",
    ),
    f(
        "file_name",
        1,
        1,
        "file_name(path)",
        "File name of `path` without leading directories.",
    ),
    f(
        "file_stem",
        1,
        1,
        "file_stem(path)",
        "File name of `path` without its extension.",
    ),
    f(
        "home_directory",
        0,
        0,
        "home_directory()",
        "The user's home directory.",
    ),
    f(
        "invocation_directory",
        0,
        0,
        "invocation_directory()",
        "Absolute path of the directory `just` was invoked from.",
    ),
    f(
        "invocation_directory_native",
        0,
        0,
        "invocation_directory_native()",
        "Absolute path of the directory `just` was invoked from, without Cygwin conversion on Windows.",
    ),
    f(
        "is_dependency",
        0,
        0,
        "is_dependency()",
        "`true` if the current recipe runs as a dependency of another recipe.",
    ),
    f(
        "join",
        2,
        MANY,
        "join(a, b…)",
        "Join paths with the platform's path separator.",
    ),
    f(
        "join_list",
        1,
        2,
        "join_list(value[, separator])",
        "Join the elements of a list into one string (separator defaults to a space).",
    ),
    f(
        "just_executable",
        0,
        0,
        "just_executable()",
        "Absolute path of the `just` executable.",
    ),
    f(
        "just_pid",
        0,
        0,
        "just_pid()",
        "Process id of the `just` executable.",
    ),
    f(
        "just_version",
        0,
        0,
        "just_version()",
        "Version of the `just` executable.",
    ),
    f(
        "justfile",
        0,
        0,
        "justfile()",
        "Path of the current justfile.",
    ),
    f(
        "justfile_directory",
        0,
        0,
        "justfile_directory()",
        "Parent directory of the current justfile.",
    ),
    f(
        "kebabcase",
        1,
        1,
        "kebabcase(s)",
        "Convert `s` to `kebab-case`.",
    ),
    f("len", 1, 1, "len(value)", "Number of elements in `value`."),
    f(
        "lowercamelcase",
        1,
        1,
        "lowercamelcase(s)",
        "Convert `s` to `lowerCamelCase`.",
    ),
    f(
        "lowercase",
        1,
        1,
        "lowercase(s)",
        "Convert `s` to lowercase.",
    ),
    f(
        "module_directory",
        0,
        0,
        "module_directory()",
        "Parent directory of the current module file.",
    ),
    f(
        "module_file",
        0,
        0,
        "module_file()",
        "Path of the current module file.",
    ),
    f(
        "module_path",
        0,
        0,
        "module_path()",
        "The `::`-separated path of the current module.",
    ),
    f("num_cpus", 0, 0, "num_cpus()", "Number of logical CPUs."),
    f(
        "num_jobs",
        0,
        0,
        "num_jobs()",
        "The value of `--jobs`, or an empty list.",
    ),
    f(
        "os",
        0,
        0,
        "os()",
        "Operating system, e.g. `\"linux\"`, `\"macos\"` or `\"windows\"`.",
    ),
    f(
        "os_family",
        0,
        0,
        "os_family()",
        "Operating system family: `\"unix\"` or `\"windows\"`.",
    ),
    f(
        "parent_directory",
        1,
        1,
        "parent_directory(path)",
        "Parent directory of `path`.",
    ),
    f(
        "path_exists",
        1,
        1,
        "path_exists(path)",
        "`true` if `path` points at an existing entity.",
    ),
    f(
        "prepend",
        2,
        2,
        "prepend(prefix, s)",
        "Prepend `prefix` to whitespace-separated strings in `s`.",
    ),
    f(
        "quote",
        1,
        1,
        "quote(s)",
        "Quote `s` for the shell: replace `'` with `'\\''` and wrap in single quotes.",
    ),
    f(
        "read",
        1,
        1,
        "read(path)",
        "Contents of the file at `path` as a string.",
    ),
    f(
        "recipe_name",
        0,
        0,
        "recipe_name()",
        "Name of the current recipe.",
    ),
    f(
        "replace",
        3,
        3,
        "replace(s, from, to)",
        "Replace all occurrences of `from` in `s` with `to`.",
    ),
    f(
        "replace_regex",
        3,
        3,
        "replace_regex(s, regex, replacement)",
        "Replace all matches of `regex` in `s` with `replacement` (Rust regex syntax).",
    ),
    f(
        "require",
        1,
        1,
        "require(name)",
        "Path of executable `name` on `PATH`; aborts if it is not found.",
    ),
    f(
        "runtime_directory",
        0,
        0,
        "runtime_directory()",
        "The user-specific runtime directory (Linux only).",
    ),
    f(
        "semver_matches",
        2,
        2,
        "semver_matches(version, requirement)",
        "`true` if `version` matches the semver `requirement`.",
    ),
    f(
        "sha256",
        1,
        1,
        "sha256(string)",
        "SHA-256 hash of `string` as a hexadecimal string.",
    ),
    f(
        "sha256_file",
        1,
        1,
        "sha256_file(path)",
        "SHA-256 hash of the file at `path` as a hexadecimal string.",
    ),
    f(
        "shell",
        1,
        MANY,
        "shell(command, args…)",
        "Standard output of shell script `command` run with arguments `args`, using the configured shell.",
    ),
    f(
        "shoutykebabcase",
        1,
        1,
        "shoutykebabcase(s)",
        "Convert `s` to `SHOUTY-KEBAB-CASE`.",
    ),
    f(
        "shoutysnakecase",
        1,
        1,
        "shoutysnakecase(s)",
        "Convert `s` to `SHOUTY_SNAKE_CASE`.",
    ),
    f(
        "show",
        1,
        1,
        "show(value)",
        "Converts `value` into a string containing its literal representation.",
    ),
    f(
        "snakecase",
        1,
        1,
        "snakecase(s)",
        "Convert `s` to `snake_case`.",
    ),
    f(
        "source_directory",
        0,
        0,
        "source_directory()",
        "Parent directory of the current source file.",
    ),
    f(
        "source_file",
        0,
        0,
        "source_file()",
        "Path of the current source file.",
    ),
    f(
        "split",
        1,
        2,
        "split(string[, separator])",
        "Split `string` into a list on each occurrence of `separator`.",
    ),
    f(
        "style",
        1,
        2,
        "style(styles[, text])",
        "Terminal escape sequence for `styles` (`\"command\"`, `\"error\"`, `\"warning\"`, `\"bold\"`, …), or `text` styled with it.",
    ),
    f(
        "titlecase",
        1,
        1,
        "titlecase(s)",
        "Convert `s` to `Title Case`.",
    ),
    f(
        "trim",
        1,
        1,
        "trim(s)",
        "Remove leading and trailing whitespace from `s`.",
    ),
    f(
        "trim_end",
        1,
        1,
        "trim_end(s)",
        "Remove trailing whitespace from `s`.",
    ),
    f(
        "trim_end_match",
        2,
        2,
        "trim_end_match(s, substring)",
        "Remove the suffix `substring` from `s` once.",
    ),
    f(
        "trim_end_matches",
        2,
        2,
        "trim_end_matches(s, substring)",
        "Repeatedly remove the suffix `substring` from `s`.",
    ),
    f(
        "trim_start",
        1,
        1,
        "trim_start(s)",
        "Remove leading whitespace from `s`.",
    ),
    f(
        "trim_start_match",
        2,
        2,
        "trim_start_match(s, substring)",
        "Remove the prefix `substring` from `s` once.",
    ),
    f(
        "trim_start_matches",
        2,
        2,
        "trim_start_matches(s, substring)",
        "Repeatedly remove the prefix `substring` from `s`.",
    ),
    f(
        "uppercamelcase",
        1,
        1,
        "uppercamelcase(s)",
        "Convert `s` to `UpperCamelCase`.",
    ),
    f(
        "uppercase",
        1,
        1,
        "uppercase(s)",
        "Convert `s` to uppercase.",
    ),
    f("uuid", 0, 0, "uuid()", "A random version 4 UUID."),
    f(
        "which",
        1,
        1,
        "which(name)",
        "Path of executable `name` on `PATH`, or an empty string if it is not found.",
    ),
    f(
        "without_extension",
        1,
        1,
        "without_extension(path)",
        "`path` without its extension.",
    ),
];

pub fn function(name: &str) -> Option<&'static Function> {
    FUNCTIONS.iter().find(|f| f.name == name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    /// `set name` or `set name := true|false`.
    Bool,
    /// `set name := "string"`.
    Str,
    /// `set name := ["command", "arg", …]`.
    List,
}

pub struct Setting {
    pub name: &'static str,
    pub kind: SettingKind,
    pub doc: &'static str,
    pub deprecated: Option<&'static str>,
}

const fn s(name: &'static str, kind: SettingKind, doc: &'static str) -> Setting {
    Setting {
        name,
        kind,
        doc,
        deprecated: None,
    }
}

use SettingKind::{Bool, List, Str};

pub static SETTINGS: &[Setting] = &[
    s(
        "allow-duplicate-recipes",
        Bool,
        "Allow recipes appearing later in a justfile to override earlier recipes with the same name.",
    ),
    s(
        "allow-duplicate-variables",
        Bool,
        "Allow variables appearing later in a justfile to override earlier variables with the same name.",
    ),
    s(
        "default-list",
        Bool,
        "List recipes instead of running the default recipe.",
    ),
    s(
        "default-script",
        Bool,
        "Default recipes to script instead of shell.",
    ),
    s(
        "dotenv-command",
        Str,
        "Run a command and load its output as an environment file.",
    ),
    s(
        "dotenv-filename",
        Str,
        "Load a `.env` file with a custom name, if present.",
    ),
    s("dotenv-load", Bool, "Load a `.env` file, if present."),
    s(
        "dotenv-override",
        Bool,
        "Override existing environment variables with values from the `.env` file.",
    ),
    s(
        "dotenv-path",
        Str,
        "Load a `.env` file from a custom path and error if it is not present. Overrides `dotenv-filename`.",
    ),
    s(
        "dotenv-required",
        Bool,
        "Error if a `.env` file isn't found.",
    ),
    s(
        "export",
        Bool,
        "Export all variables as environment variables.",
    ),
    s(
        "fallback",
        Bool,
        "Search for a justfile in the parent directory if the first recipe on the command line is not found.",
    ),
    s(
        "guards",
        Bool,
        "Enable the `?` guard sigil on recipe lines.",
    ),
    s(
        "ignore-comments",
        Bool,
        "Ignore shell recipe lines beginning with `#`. Does not apply to script recipes.",
    ),
    s(
        "indentation",
        Str,
        "Recipe body indentation used when formatting with `--fmt` or `--dump`.",
    ),
    s("lazy", Bool, "Don't evaluate unused variables."),
    s(
        "lists",
        Bool,
        "Values may be lists of strings instead of strings. Currently unstable.",
    ),
    s(
        "minimum-version",
        Str,
        "Error if `just` is older than this `MAJOR.MINOR.PATCH` version.",
    ),
    s(
        "no-cd",
        Bool,
        "Don't change directory when executing recipes.",
    ),
    s(
        "no-exit-message",
        Bool,
        "Don't print exit messages if recipes fail.",
    ),
    s(
        "positional-arguments",
        Bool,
        "Pass recipe arguments as positional arguments (`$1`, `$@`, …).",
    ),
    s(
        "quiet",
        Bool,
        "Disable echoing recipe lines before executing.",
    ),
    s(
        "script-interpreter",
        List,
        "Command used to invoke recipes with an empty `[script]` attribute. Default `['sh', '-eu']`.",
    ),
    s(
        "shell",
        List,
        "Command used to invoke recipes and evaluate backticks.",
    ),
    s(
        "tempdir",
        Str,
        "Create temporary directories in `tempdir` instead of the system default temporary directory.",
    ),
    s("unstable", Bool, "Enable unstable features."),
    Setting {
        name: "windows-powershell",
        kind: Bool,
        doc: "Use PowerShell on Windows as the default shell. Deprecated: use the `[windows]` attribute on `set shell`.",
        deprecated: Some(
            "`windows-powershell` is deprecated: put the `[windows]` attribute on `set shell`",
        ),
    },
    Setting {
        name: "windows-shell",
        kind: List,
        doc: "Command used to invoke recipes and evaluate backticks on Windows. Deprecated: use the `[windows]` attribute on `set shell`.",
        deprecated: Some(
            "`windows-shell` is deprecated: put the `[windows]` attribute on `set shell`",
        ),
    },
    s(
        "working-directory",
        Str,
        "Working directory for recipes and backticks, relative to the default working directory.",
    ),
];

pub fn setting(name: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|s| s.name == name)
}

pub struct Attribute {
    pub name: &'static str,
    /// Completion snippet (without the brackets).
    pub snippet: &'static str,
    pub signature: &'static str,
    pub doc: &'static str,
}

const fn a(
    name: &'static str,
    snippet: &'static str,
    signature: &'static str,
    doc: &'static str,
) -> Attribute {
    Attribute {
        name,
        snippet,
        signature,
        doc,
    }
}

pub static ATTRIBUTES: &[Attribute] = &[
    a(
        "android",
        "android",
        "[android]",
        "Enable the item on Android.",
    ),
    a(
        "arg",
        "arg(\"${1:name}\", ${2:long=\"${3:name}\"})",
        "[arg(ARG, help=…, long=…, short=…, pattern=…, value=…, min=…, max=…)]",
        "Configure how argument `ARG` is passed: as a `--long` or `-s` option, a flag with a fixed `value`, a `pattern` it must match, `help` text for usage messages.",
    ),
    a(
        "cache",
        "cache",
        "[cache]",
        "Skip recipe invocations when a matching entry exists in the cache. Currently unstable.",
    ),
    a(
        "confirm",
        "confirm",
        "[confirm] / [confirm(PROMPT)]",
        "Require confirmation before running the recipe, optionally with a custom prompt.",
    ),
    a(
        "continue",
        "continue(\"${1:SIGINT}\")",
        "[continue(SIGNALS)]",
        "Continue normally if a command is interrupted by one of `SIGNALS` and exits successfully. Defaults to `SIGINT`.",
    ),
    a(
        "default",
        "default",
        "[default]",
        "Use the recipe as the module's default recipe.",
    ),
    a(
        "doc",
        "doc(\"$1\")",
        "[doc(DOC)]",
        "Set the recipe or module's documentation comment to `DOC`.",
    ),
    a(
        "dragonfly",
        "dragonfly",
        "[dragonfly]",
        "Enable the item on DragonFly BSD.",
    ),
    a(
        "env",
        "env(\"${1:NAME}\", \"${2:value}\")",
        "[env(NAME, VALUE)]",
        "Set environment variable `NAME` to `VALUE` for the recipe.",
    ),
    a(
        "exit-message",
        "exit-message",
        "[exit-message]",
        "Print an error message if the recipe fails, regardless of `set no-exit-message`.",
    ),
    a(
        "extension",
        "extension(\"${1:.py}\")",
        "[extension(EXT)]",
        "Set the shebang recipe script's file extension to `EXT` (include the period).",
    ),
    a(
        "freebsd",
        "freebsd",
        "[freebsd]",
        "Enable the item on FreeBSD.",
    ),
    a(
        "group",
        "group(\"$1\")",
        "[group(NAME)]",
        "Put the recipe or module in group `NAME`.",
    ),
    a("linux", "linux", "[linux]", "Enable the item on Linux."),
    a("macos", "macos", "[macos]", "Enable the item on macOS."),
    a(
        "metadata",
        "metadata(\"$1\")",
        "[metadata(METADATA)]",
        "Attach `METADATA` to the recipe.",
    ),
    a("netbsd", "netbsd", "[netbsd]", "Enable the item on NetBSD."),
    a(
        "no-cd",
        "no-cd",
        "[no-cd]",
        "Don't change directory before executing the recipe.",
    ),
    a(
        "no-exit-message",
        "no-exit-message",
        "[no-exit-message]",
        "Don't print an error message if the recipe fails.",
    ),
    a(
        "no-quiet",
        "no-quiet",
        "[no-quiet]",
        "Override globally quiet recipes and always echo the recipe.",
    ),
    a(
        "openbsd",
        "openbsd",
        "[openbsd]",
        "Enable the item on OpenBSD.",
    ),
    a(
        "parallel",
        "parallel",
        "[parallel]",
        "Run the recipe's dependencies in parallel.",
    ),
    a(
        "positional-arguments",
        "positional-arguments",
        "[positional-arguments]",
        "Pass this recipe's arguments as positional arguments.",
    ),
    a(
        "private",
        "private",
        "[private]",
        "Make the recipe, alias or variable private: hidden from `--list` and `--summary`.",
    ),
    a(
        "script",
        "script(\"${1:bash}\")",
        "[script] / [script(COMMAND)]",
        "Run the recipe as a script, interpreted by `COMMAND` or `set script-interpreter`.",
    ),
    a(
        "shell",
        "shell",
        "[shell]",
        "Run the recipe as a shell recipe, overriding `set default-script`.",
    ),
    a(
        "timestamp",
        "timestamp",
        "[timestamp] / [timestamp(FORMAT)]",
        "Print command timestamps, optionally with `FORMAT`.",
    ),
    a(
        "unix",
        "unix",
        "[unix]",
        "Enable the item on Unix systems (including macOS).",
    ),
    a(
        "windows",
        "windows",
        "[windows]",
        "Enable the item on Windows.",
    ),
    a(
        "working-directory",
        "working-directory(\"$1\")",
        "[working-directory(PATH)]",
        "Run the recipe in `PATH`, relative to the default working directory.",
    ),
];

pub fn attribute(name: &str) -> Option<&'static Attribute> {
    ATTRIBUTES.iter().find(|a| a.name == name)
}

/// Platform attributes: two items with the same name are allowed when they
/// are enabled on different platforms.
pub const PLATFORM_ATTRIBUTES: &[&str] = &[
    "android",
    "dragonfly",
    "freebsd",
    "linux",
    "macos",
    "netbsd",
    "openbsd",
    "unix",
    "windows",
];

/// Built-in constants and what they expand to (shown escaped).
pub static CONSTANTS: &[(&str, &str)] = &[
    ("HEX", "0123456789abcdef"),
    ("HEXLOWER", "0123456789abcdef"),
    ("HEXUPPER", "0123456789ABCDEF"),
    ("PATH_SEP", "/ (\\ on Windows)"),
    ("PATH_VAR_SEP", ": (; on Windows)"),
    ("CLEAR", "\\ec"),
    ("NORMAL", "\\e[0m"),
    ("BOLD", "\\e[1m"),
    ("ITALIC", "\\e[3m"),
    ("UNDERLINE", "\\e[4m"),
    ("INVERT", "\\e[7m"),
    ("HIDE", "\\e[8m"),
    ("STRIKETHROUGH", "\\e[9m"),
    ("BLACK", "\\e[30m"),
    ("RED", "\\e[31m"),
    ("GREEN", "\\e[32m"),
    ("YELLOW", "\\e[33m"),
    ("BLUE", "\\e[34m"),
    ("MAGENTA", "\\e[35m"),
    ("CYAN", "\\e[36m"),
    ("WHITE", "\\e[37m"),
    ("BG_BLACK", "\\e[40m"),
    ("BG_RED", "\\e[41m"),
    ("BG_GREEN", "\\e[42m"),
    ("BG_YELLOW", "\\e[43m"),
    ("BG_BLUE", "\\e[44m"),
    ("BG_MAGENTA", "\\e[45m"),
    ("BG_CYAN", "\\e[46m"),
    ("BG_WHITE", "\\e[47m"),
];

pub fn constant(name: &str) -> Option<&'static str> {
    CONSTANTS.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// Top-level keywords that start an item.
pub static ITEM_KEYWORDS: &[(&str, &str)] = &[
    (
        "alias",
        "`alias name := recipe`: another name for a recipe.",
    ),
    (
        "eager",
        "`eager name := value`: evaluate the variable even when `set lazy` is on.",
    ),
    (
        "export",
        "`export name := value`: a variable that is also exported to recipes as an environment variable.",
    ),
    (
        "import",
        "`import 'path'`: include another justfile's recipes and variables. `import?` ignores a missing file.",
    ),
    (
        "mod",
        "`mod name ['path']`: a submodule; its recipes run as `just name::recipe`. `mod?` ignores a missing file.",
    ),
    ("set", "`set name := value`: change a setting."),
    (
        "unexport",
        "`unexport NAME`: remove an environment variable from recipe and backtick environments.",
    ),
];
