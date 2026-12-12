#![forbid(unsafe_code)]
//! The bottom of the mecha-wayland plugin system: what every program built
//! on mecha-wayland installs onto. See the kernel design
//! (`docs/superpowers/specs/2026-12-12-kernel-design.md`).

// The derives write `::kernel::…`; this makes that path work inside the
// kernel too.
extern crate self as kernel;

mod app;
mod call;
mod event;
mod module;
mod query;
mod queue;
mod resource;
mod slot;
mod system;
mod table;

pub use app::App;
pub use call::{Call, call};
pub use event::{Event, OnChanged};
pub use kernel_derive::Event;
pub use kernel_derive::Resource;
pub use module::Module;
pub use query::{Query, Res, ResMut};
pub use resource::{Resource, ResourceMut};
#[doc(hidden)]
pub use slot::__private;
pub use system::SystemId;
