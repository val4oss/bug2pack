# Quality gate and dev shortcuts for bug2pack.
# Run `just` to list the recipes.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Isolated XDG directories for mock runs, so they never touch the real
# config, annotations.db or cache.db (see AGENTS.md, Non-negotiables).
dev_dir := justfile_directory() / "target" / "dev"
msrv := "1.89"

# List available recipes
default:
    @just --list

# --- Quality gate ----------------------------------------------------------

# Full quality gate: must pass before every commit
check: fmt lint test arch deny lines

# Check formatting (does not modify files)
fmt:
    cargo fmt --all --check

# Format every crate in place
format:
    cargo fmt --all

# Lint every crate and target, warnings are errors
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Run the whole test suite (never needs network or credentials)
test:
    cargo test --workspace

# Check the crate dependency rules (ADR 0002, AGENTS.md)
arch:
    scripts/arch.sh

# Check licenses (AGPL-compatible), bans, sources and RustSec advisories
deny:
    cargo deny check

# Check that Markdown and TOML lines do not exceed 80 characters
lines:
    @! LC_ALL=C.UTF-8 grep -rnP '^.{81,}$' \
        --include='*.md' --include='*.toml' \
        --exclude-dir=target --exclude-dir=vendor --exclude-dir=.git .

# Check that the workspace builds with the minimum supported Rust version
msrv:
    cargo +{{msrv}} check --workspace --all-targets

# Long random sessions of the TUI (the plain `just test` runs short ones)
fuzz steps="40000":
    B2P_FUZZ_STEPS={{steps}} cargo test -p b2p-tui --release fuzz::

# --- Development -----------------------------------------------------------

# Run b2p against the real Bug Trackers, with your own config and data
run *args:
    cargo run -p bug2pack -- {{args}}

# Run b2p on fake data, isolated from your real config and data
mock *args:
    mkdir -p {{dev_dir}}/{config,data,cache,state}
    XDG_CONFIG_HOME={{dev_dir}}/config \
    XDG_DATA_HOME={{dev_dir}}/data \
    XDG_CACHE_HOME={{dev_dir}}/cache \
    XDG_STATE_HOME={{dev_dir}}/state \
    env -u B2P_BZ_KEY cargo run -p bug2pack -- --mock {{args}}

# Follow the log of the mock run
mock-log:
    tail -F {{dev_dir}}/state/b2p/b2p.log

# Remove the mock run's config, annotations and cache
mock-reset:
    rm -rf {{dev_dir}}

# Review pending insta snapshot changes of the TUI tests
snap:
    cargo insta review

# Build and open the API documentation of the workspace
doc:
    cargo doc --workspace --no-deps --open

# --- Release ---------------------------------------------------------------

# Create a release: update version in Cargo.toml, commit and apply git tag
release version:
    scripts/release.sh {{version}}
