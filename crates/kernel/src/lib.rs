#![forbid(unsafe_code)]
//! The bottom of the mecha-wayland plugin system: what every program built
//! on mecha-wayland installs onto. See the kernel design
//! (`docs/superpowers/specs/2026-12-12-kernel-design.md`).
//!
//! An app's life: [`App::add_module`]s install, [`App::run`] hands the app
//! to its runner, the runner [`App::tick`]s until [`App::exit`] (or, for
//! [`default_runner`], until no work is left), then [`Shutdown`] is sent
//! and resources drop in reverse insertion order. Timers and waiting come
//! from a runner module (ring), never the kernel.

// The derives write `::kernel::…`; this makes that path work inside the
// kernel too.
extern crate self as kernel;

mod app;
mod call;
mod data;
mod event;
mod lifecycle;
mod module;
mod query;
mod queue;
mod resource;
mod slot;
mod system;
mod table;

pub use app::App;
pub use call::{Call, call};
pub use data::{Data, Text, TextTooLong};
pub use event::{Event, OnChanged};
pub use kernel_derive::Data;
pub use kernel_derive::Event;
pub use kernel_derive::Resource;
pub use lifecycle::{Exit, Shutdown, Tick, default_runner};
pub use module::Module;
pub use query::{Query, Res, ResMut};
pub use resource::{Resource, ResourceMut};
#[doc(hidden)]
pub use slot::__private;
pub use system::SystemId;

/// The registry's types, for the derives.
#[doc(hidden)]
pub mod registry {
    pub use kernel_registry::*;
}
