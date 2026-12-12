//! The same bench scenarios against the old `app` (feature `old`) and the
//! new `kernel` (feature `new`).
//!
//! `just bench-comet` builds both sides, runs them back to back on the
//! Comet and prints new/old ratios. Scenarios use only what this crate
//! exports, so one bench source serves both sides; where the two APIs
//! differ, the difference goes in a small per-side helper here, never in
//! `benches/`. The `old` side is deleted once the kernel has proven itself.
//!
//! With neither feature the library is empty, so workspace-wide commands
//! (`cargo test --workspace`, the pre-commit hook) still build; the bench
//! binary then refuses to run.

#[cfg(all(feature = "old", feature = "new"))]
compile_error!("kernel-bench: enable exactly one of the `old` and `new` features");

#[cfg(all(feature = "old", not(feature = "new")))]
pub use app::App;
#[cfg(all(feature = "new", not(feature = "old")))]
pub use kernel::App;
