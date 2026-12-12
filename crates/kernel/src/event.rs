//! Events: what systems run on. One kind of message, sent and routed by
//! type.

use std::marker::PhantomData;
use std::rc::Rc;

use kernel_registry::Schema;

use crate::{App, Resource};

/// Where an event type's systems hang: its own event slot, or, for
/// [`OnChanged<R>`], `R`'s resource slot.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// A sent event, by its event slot.
    Event(u32),
    /// A resource's change, by its resource slot.
    Changed(u32),
}

/// The schema of a shared (`pub`, not `#[native]`) event, which
/// `#[derive(Event)]` writes. Not [`Data`](crate::Data): an event is
/// copied, never mapped, so it skips `Data`'s `#[repr(C)]` and padding
/// checks, and must not be a field of a type that is mapped.
#[doc(hidden)]
pub trait EventSchema: 'static {
    const SCHEMA: &'static Schema;
}

/// A message the [`App`] routes to the systems on its type.
///
/// Only `#[derive(Event)]` implements it, apart from the kernel's own
/// [`OnChanged<R>`]: the derive writes a hidden method that gives the
/// type its event slot. Event slots count apart from resource slots.
///
/// ```
/// use kernel::Event;
///
/// #[derive(Event)]
/// struct Tapped(u32);
///
/// #[derive(Event)]
/// #[native]
/// struct Loaded<T: 'static>(T);
/// ```
///
/// A hand-written impl does not compile:
///
/// ```compile_fail,E0046
/// struct Tapped(u32);
/// impl kernel::Event for Tapped {}
/// ```
///
/// Nor does a generic event without `#[native]` (one name for many types
/// can't be exported):
///
/// ```compile_fail
/// use kernel::Event;
///
/// #[derive(Event)]
/// struct Loaded<T: 'static>(T);
/// ```
pub trait Event: 'static {
    #[doc(hidden)]
    fn __route() -> Route;

    /// `f` as a system on `R`'s changes: only [`OnChanged<R>`] has one.
    /// It carries nothing and is never buffered, so its value is made up
    /// on the spot.
    #[doc(hidden)]
    #[allow(clippy::type_complexity, reason = "the system shapes, spelt out")]
    fn __erase_changed(f: Rc<dyn Fn(&mut App, &Self)>) -> Rc<dyn Fn(&mut App)> {
        let _ = f;
        unreachable!("only OnChanged routes to a resource's changes")
    }
}

/// The event that resource `R` changed; carries nothing. Queued once per
/// flush in which `R` was written, by the drain; `send` one to run its
/// systems by hand.
pub struct OnChanged<R>(PhantomData<fn() -> R>);

impl<R> OnChanged<R> {
    /// The event value.
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R> Default for OnChanged<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Resource> Event for OnChanged<R> {
    fn __route() -> Route {
        Route::Changed(R::__slot())
    }

    fn __erase_changed(f: Rc<dyn Fn(&mut App, &Self)>) -> Rc<dyn Fn(&mut App)> {
        Rc::new(move |app| f(app, &OnChanged::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Count(u32);

    #[test]
    fn an_erased_on_changed_system_gets_the_app() {
        #[allow(clippy::type_complexity)]
        let system: Rc<dyn Fn(&mut App, &OnChanged<Count>)> =
            Rc::new(|app, _| app.resource_mut::<Count>().0 += 1);
        let erased = OnChanged::<Count>::__erase_changed(system);
        let mut app = App::new();
        app.init_resource::<Count>();
        erased(&mut app);
        erased(&mut app);
        assert_eq!(app.resource::<Count>().0, 2);
    }
}
