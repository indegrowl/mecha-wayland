//! The app's life: the events every app has and the default runner.
//!
//! An app adds its modules, then [`App::run`] hands it to the runner,
//! which ticks until it ends: by [`App::exit`], or, for the default
//! runner, when no work is left. Then `run` sends [`Shutdown`], flushes,
//! and drops the app, resources in reverse insertion order.
//!
//! The kernel knows nothing about time or the outside world: timers and
//! waiting on fds come from a runner module (ring), never the kernel.

use std::process::ExitCode;

use crate::{App, Event};

/// Sent once at the start of every [`App::tick`].
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick;

/// Sent once after the runner returns, before the app drops; every
/// resource is still there.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shutdown;

/// The notice that [`App::exit`] was called, with the code the app will
/// end with. Sending one by hand reaches its systems but ends nothing:
/// [`App::exit`] is the request.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    /// The process exit code.
    pub code: u8,
}

/// The runner when no module set one: tick, and again while
/// [`App::has_pending_work`] holds; return after a tick that called
/// [`App::exit`], with its code, or once no work is left, with success.
/// Never sleeps: an app that waits on the outside world sets its own
/// runner.
pub fn default_runner(app: &mut App) -> ExitCode {
    loop {
        app.tick();
        if let Some(code) = app.exit_code() {
            return ExitCode::from(code);
        }
        if !app.has_pending_work() {
            return ExitCode::SUCCESS;
        }
    }
}
