# Justfile for gam_rust development

# Default recipe
default:
    @just --list

# Build all
build:
    cargo build --release

# Build specific app
build-guild:
    cargo build --release -p gam-guild

build-backstage:
    cargo build --release -p gam-backstage

build-seed:
    cargo build --release -p gam-seed

# Check code
check:
    cargo check --all

# Lint
lint:
    cargo clippy -- -D warnings

# Format
fmt:
    cargo fmt

# Run unit tests
test:
    cargo test --lib

# Run unit tests with output
test-verbose:
    cargo test --lib -- --nocapture

# Run smoke tests (requires server running)
test-smoke:
    cargo test --test smoke_guild

# Run seed
seed:
    cargo run -p gam-seed

# Run guild dev server
dev-guild:
    cargo run -p gam-guild

# Run backstage dev server
dev-backstage:
    cargo run -p gam-backstage

# Docker build
docker-build:
    docker compose build

# Docker up
docker-up:
    docker compose up -d --force-recreate

# Docker down
docker-down:
    docker compose down --rmi local

# Docker rebuild
docker-rebuild:
    docker compose up -d --build

# Clean
clean:
    cargo clean

# Run both servers
dev:
    cargo run -p gam-guild & cargo run -p gam-backstage