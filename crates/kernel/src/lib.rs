#![forbid(unsafe_code)]
//! The bottom of the mecha-wayland plugin system: what every program built
//! on mecha-wayland installs onto. See the kernel design
//! (`docs/superpowers/specs/2026-12-12-kernel-design.md`).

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
