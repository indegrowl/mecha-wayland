//! The one FIFO queue and dispatch.
//!
//! The queue holds slot numbers only: within one event type the order is
//! FIFO too, so dispatching a [`Job::Event`] pops the front of that slot's
//! own buffer. Buffers and the queue keep their capacity, so a steady
//! send + flush allocates nothing.

use std::any::Any;

use crate::system::{System, Typed};
use crate::{App, Event};

/// One queued dispatch.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Job {
    /// The front event of this event slot's buffer.
    Event(u32),
    /// An `OnChanged` of the resource in this resource slot.
    Changed(u32),
}

impl Job {
    pub(crate) fn run(self, app: &mut App) {
        match self {
            Self::Event(slot) => {
                let dispatch = app
                    .events
                    .get(slot)
                    .expect("a queued event's slot has an entry")
                    .dispatch;
                dispatch(app, slot);
            }
            Self::Changed(slot) => run_changed(app, slot),
        }
    }
}

/// One sent event type's slot: its [`Typed<E>`], erased, and what to do
/// with it without knowing `E`.
pub(crate) struct EventEntry {
    /// A [`Typed<E>`].
    typed: Box<dyn Any>,
    /// How many systems are not the no-op.
    pub(crate) live: u32,
    /// Pop and dispatch the front event.
    pub(crate) dispatch: fn(&mut App, u32),
    /// [`Typed::remove`]: swap a system for the no-op; whether it was
    /// live.
    remove: fn(&mut dyn Any, usize) -> bool,
}

impl EventEntry {
    pub(crate) fn new<E: Event>() -> Self {
        Self {
            typed: Box::new(Typed::<E>::new()),
            live: 0,
            dispatch: dispatch_event::<E>,
            remove: |typed, index| {
                typed
                    .downcast_mut::<Typed<E>>()
                    .expect("an event slot holds its own type")
                    .remove(index)
            },
        }
    }

    pub(crate) fn typed<E: Event>(&self) -> &Typed<E> {
        self.typed
            .downcast_ref()
            .expect("an event slot holds its own type")
    }

    pub(crate) fn typed_mut<E: Event>(&mut self) -> &mut Typed<E> {
        self.typed
            .downcast_mut()
            .expect("an event slot holds its own type")
    }

    /// Add `system` last; its index.
    pub(crate) fn push<E: Event>(&mut self, system: System<E>) -> usize {
        self.live += 1;
        let systems = &mut self.typed_mut::<E>().systems;
        systems.push(system);
        systems.len() - 1
    }

    /// Swap the system at `index` for the no-op, if it is live.
    pub(crate) fn remove(&mut self, index: usize) {
        if (self.remove)(&mut *self.typed, index) {
            self.live -= 1;
        }
    }
}

/// Pop the front `E` and run `E`'s systems on it in registration order.
///
/// The event is moved out first, so a nested flush can't see it again.
/// The list is walked by index, re-fetched and its `Rc` cloned each step:
/// a system added during dispatch runs in it, a removal takes effect at
/// once.
fn dispatch_event<E: Event>(app: &mut App, slot: u32) {
    let event = app
        .events
        .get_mut(slot)
        .expect("a queued event's slot has an entry")
        .typed_mut::<E>()
        .buffer
        .pop_front()
        .expect("one buffered event per queued job");
    let mut index = 0;
    while let Some(system) = app
        .events
        .get(slot)
        .and_then(|entry| entry.typed::<E>().systems.get(index).cloned())
    {
        system(app, &event);
        index += 1;
    }
}

/// Run the `OnChanged` systems of the resource in `slot`, walked as
/// [`dispatch_event`] walks.
fn run_changed(app: &mut App, slot: u32) {
    let mut index = 0;
    while let Some(system) = app
        .changed_systems
        .get(slot)
        .and_then(|entry| entry.systems.get(index).cloned())
    {
        system(app);
        index += 1;
    }
}
