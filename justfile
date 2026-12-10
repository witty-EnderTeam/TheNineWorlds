
# The Nine Worlds - Development Commands

set shell := ["powershell.exe", "-NoLogo", "-Command"]

# Default command
default:
    @just --list

# Run game
run:
    cargo run

# Check workspace
check:
    cargo check --workspace

# Format code
fmt:
    cargo fmt --all

# Check formatting without modifying files
fmt-check:
    cargo fmt --all -- --check

# Run clippy
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Run tests
test:
    cargo test --workspace

# Build debug
build:
    cargo build --workspace

# Build release
release:
    cargo build --release -p nw-game

# Development build with hot-reloading features
dev:
    cargo run -p nw-game --features dev

# Full verification
verify: fmt-check check lint test

# Clean build artifacts
clean:
    cargo clean

# Check unused dependencies
deps:
    cargo machete
