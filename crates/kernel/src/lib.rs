#![forbid(unsafe_code)]
//! The bottom of the mecha-wayland plugin system: what every program built
//! on mecha-wayland installs onto. See the kernel design
//! (`docs/superpowers/specs/2026-12-12-kernel-design.md`).

// The derives write `::kernel::…`; this makes that path work inside the
// kernel too.
extern crate self as kernel;

mod resource;
mod slot;

pub use kernel_derive::Resource;
pub use resource::Resource;
#[doc(hidden)]
pub use slot::__private;

/// The program's state.
///
/// A stub for now: kernel part 2 (`App` and resources) fills it in.
#[derive(Debug, Default)]
pub struct App {}

impl App {
    /// An empty app.
    pub fn new() -> Self {
        Self {}
    }
}
