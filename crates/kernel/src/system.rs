//! Systems: the closures an event runs, one list per slot.
//!
//! A sent event's systems hang in its event slot's [`Typed<E>`]; an
//! [`OnChanged<R>`](crate::OnChanged)'s systems, erased to take no event,
//! hang in `R`'s resource slot's [`ChangedEntry`]. Removing a system swaps
//! in the list's no-op: no tombstones, no compaction, no check during
//! dispatch.

use std::collections::VecDeque;
use std::rc::Rc;

use smallvec::SmallVec;

use crate::App;
use crate::event::Route;

/// A system on a sent event `E`.
pub(crate) type System<E> = Rc<dyn Fn(&mut App, &E)>;

/// A system on a resource's changes, erased to take no event.
pub(crate) type ChangedSystem = Rc<dyn Fn(&mut App)>;

/// One registered system: where its list hangs and its place in it.
/// From [`App::add_system`]; given to [`App::remove_system`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SystemId {
    route: Route,
    index: u32,
}

impl SystemId {
    pub(crate) const fn new(route: Route, index: usize) -> Self {
        Self {
            route,
            index: index as u32,
        }
    }

    pub(crate) const fn route(self) -> Route {
        self.route
    }

    pub(crate) const fn index(self) -> usize {
        self.index as usize
    }
}

/// A sent event type's systems and the events of it waiting in the queue.
pub(crate) struct Typed<E> {
    /// In registration order; a removed one is [`Typed::noop`].
    pub(crate) systems: SmallVec<[System<E>; 4]>,
    /// Sent and not yet dispatched, in send order. Keeps its capacity.
    pub(crate) buffer: VecDeque<E>,
    /// What a removed system is swapped for: one per event type, made on
    /// the first removal.
    noop: Option<System<E>>,
}

impl<E: 'static> Typed<E> {
    pub(crate) fn new() -> Self {
        Self {
            systems: SmallVec::new(),
            buffer: VecDeque::new(),
            noop: None,
        }
    }

    /// Swap the system at `index` for the no-op. Whether it was live: an
    /// index past the list or already removed changes nothing.
    pub(crate) fn remove(&mut self, index: usize) -> bool {
        let noop = self
            .noop
            .get_or_insert_with(|| Rc::new(|_: &mut App, _: &E| {}));
        swap_in_noop(&mut self.systems, index, noop)
    }
}

/// A resource's `OnChanged` systems.
pub(crate) struct ChangedEntry {
    /// In registration order; a removed one is [`ChangedEntry::noop`].
    pub(crate) systems: SmallVec<[ChangedSystem; 4]>,
    /// How many systems are not the no-op.
    pub(crate) live: u32,
    /// What a removed system is swapped for, made on the first removal.
    noop: Option<ChangedSystem>,
}

impl ChangedEntry {
    pub(crate) fn new() -> Self {
        Self {
            systems: SmallVec::new(),
            live: 0,
            noop: None,
        }
    }

    /// Add `system` last; its index.
    pub(crate) fn push(&mut self, system: ChangedSystem) -> usize {
        self.systems.push(system);
        self.live += 1;
        self.systems.len() - 1
    }

    /// Swap the system at `index` for the no-op, if it is live.
    pub(crate) fn remove(&mut self, index: usize) {
        let noop = self.noop.get_or_insert_with(|| Rc::new(|_: &mut App| {}));
        if swap_in_noop(&mut self.systems, index, noop) {
            self.live -= 1;
        }
    }
}

/// Put `noop` at `index` unless it is there already or `index` is past
/// the list; whether it did.
fn swap_in_noop<S: ?Sized>(systems: &mut SmallVec<[Rc<S>; 4]>, index: usize, noop: &Rc<S>) -> bool {
    match systems.get_mut(index) {
        Some(system) if !Rc::ptr_eq(system, noop) => {
            *system = Rc::clone(noop);
            true
        }
        _ => false,
    }
}
