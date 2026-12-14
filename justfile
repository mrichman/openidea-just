# Development tasks for the Just plugin for OpenIDEA.

# The OpenIDEA release this plugin builds against (keep in step with Cargo.toml).
openidea_tag := "v0.1.60"

# `openidea-plugin` from `just install-tool`, else the one on PATH.
local_tool := justfile_directory() / ".tools/bin/openidea-plugin"
tool := if path_exists(local_tool) == "true" { local_tool } else { "openidea-plugin" }

# List the recipes
default:
    @just --list

[private]
_need-tool:
    @command -v {{ quote(tool) }} >/dev/null || { echo "openidea-plugin not found: run \`just install-tool\` first" >&2; exit 1; }

# Install the openidea-plugin tool for this IDE release into .tools/
install-tool:
    cargo install --locked --git https://github.com/l0ng-ai/openidea --tag {{ openidea_tag }} ide-host --bin openidea-plugin --root .tools

# Run the unit tests
test *args:
    cargo test {{ args }}

# Check formatting and run clippy
lint:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings

# Format the Rust code
fmt:
    cargo fmt

# Build dist/plugin.wasm and validate the package
build: _need-tool
    {{ tool }} build

# Build a debug component
build-debug: _need-tool
    {{ tool }} build --debug

# Validate the package as the IDE would install it
check: _need-tool
    {{ tool }} check

# Everything CI should run
ci: lint test build

# Load this folder into OpenIDEA for development
link: build
    {{ tool }} link

# Stop loading this folder in OpenIDEA
unlink: _need-tool
    {{ tool }} unlink

# List the folders linked into OpenIDEA
links: _need-tool
    {{ tool }} links

# Lint real justfiles with the plugin's checks (should find no errors in files just accepts)
lint-files +files:
    JUSTFILES="{{ files }}" cargo test lint_files -- --ignored --nocapture

# Write a signed <id>-<version>.oiplugin
pack key publisher="mrichman": build
    {{ tool }} pack --key {{ quote(key) }} --publisher {{ publisher }}

# Remove build output
clean:
    cargo clean
    rm -rf dist
