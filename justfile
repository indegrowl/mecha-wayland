# `just` with no arguments lists the recipes.
default:
    @just --list

# Format every crate in the workspace.
fmt:
    cargo fmt --all

# Fail if any file is not formatted.
fmt-check:
    cargo fmt --all --check

# Run every test in the workspace.
test:
    cargo test --workspace

# What must pass before a commit: formatting, then tests.
check: fmt-check test

ci_crates := "-p kernel -p kernel-derive -p shm -p kernel-testkit -p kernel-bench -p kernel-registry"

# What CI runs on the fork: checks for the kernel crates only, formatting
# included (no benches run). Other crates join as they move onto the kernel.
ci:
    cargo fmt {{ci_crates}} --check
    cargo clippy -p kernel -p kernel-derive -p shm -p kernel-testkit -p kernel-registry --all-targets -- -D warnings
    # No feature must still build: workspace-wide commands build it that way.
    cargo clippy -p kernel-bench --all-targets -- -D warnings
    cargo clippy -p kernel-bench --all-targets --features old -- -D warnings
    cargo clippy -p kernel-bench --all-targets --features new -- -D warnings
    cargo test -p kernel -p kernel-derive -p shm -p kernel-testkit -p kernel-registry
    # linkme does not build for wasm32: the registry and the kernel must
    # still check there.
    cargo check -p kernel-registry --tests --target wasm32-unknown-unknown
    cargo check -p kernel --target wasm32-unknown-unknown
    # The exported schema hashes, as consts: the same on wasm32.
    cargo check -p kernel --target wasm32-unknown-unknown --test exports
    # Each bench scenario does the same work on both sides.
    cargo test -p kernel-bench --features old
    cargo test -p kernel-bench --features new
    bash scripts/test-bench-ratios.sh
    cargo bench -p kernel-bench --features old --no-run
    cargo bench -p kernel-bench --features new --no-run

# Install the git pre-commit hook.
setup:
    ln -sf ../../scripts/pre-commit.sh .git/hooks/pre-commit
    @echo "pre-commit hook installed"

# Bench the old app against the kernel on the Comet: run by hand, never on
# CI. Optional FILTER picks benchmarks by name.
[positional-arguments]
bench-comet *FILTER:
    scripts/bench-comet.sh "$@"
