set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments

export PATH := justfile_directory() / ".tools" + ":" + env("PATH")

# List available commands.
default:
    @just --list

# Install pinned Rust/BPF tools and enable commit hooks.
setup:
    bash scripts/setup-tools.sh
    git config core.hooksPath .githooks

# Format Rust sources.
fmt:
    cargo fmt --all

# Check Rust formatting.
fmt-check:
    cargo fmt --all -- --check

# Run Clippy.
lint:
    cargo clippy --locked -p vera -p vera-common --all-targets -- -D warnings

# Run unprivileged unit tests.
test:
    cargo test --locked -p vera -p vera-common

# Check formatting, lint, and tests.
check: fmt-check lint test

# Build the release binary with embedded eBPF.
build:
    cargo build --locked --release -p vera

# Build and observe a Compose project; optionally choose a Docker socket.
observe project="efir" socket="/var/run/docker.sock": build
    sudo --preserve-env=NO_COLOR -- ./target/release/vera observe --project "$1" --socket "$2"

# Build and enforce a TOML policy; optionally choose a Docker socket.
enforce config="vera.example.toml" socket="/var/run/docker.sock": build
    sudo --preserve-env=NO_COLOR -- ./target/release/vera enforce --config "$1" --socket "$2"
