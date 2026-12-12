//! Test-only helpers for the kernel crates.
//!
//! Use as a dev-dependency only, never a normal one.

pub mod alloc;
pub mod logs;

/// Builds the program's registry, [`kernel::registry()`], and panics with
/// its error if a name is exported twice: a test that calls it finds a
/// duplicate name at `cargo test`, not when the program first builds the
/// registry. Not on wasm32, which has no registry.
#[cfg(not(target_family = "wasm"))]
#[track_caller]
pub fn assert_exports_build() {
    if let Err(err) = kernel::registry() {
        panic!("the exports don't build: {err}");
    }
}
