//! Queries: several resources at once, each shared or exclusive.

use std::any::type_name;
use std::cell::RefCell;
use std::marker::PhantomData;

use crate::resource::{Entry, ResourceMut, not_inserted_named};
use crate::slot::FIRST_RESERVED_SLOT;
use crate::{App, Resource};

mod sealed {
    pub trait Sealed {}
}

/// Names a resource inside a query, shared: yields `&R`. A lifetime-free
/// marker so it fits a turbofish.
pub struct Res<R: Resource>(PhantomData<fn() -> R>);

/// Names a resource inside a query, exclusive: yields a [`ResourceMut`].
pub struct ResMut<R: Resource>(PhantomData<fn() -> R>);

/// What [`App::query`] fetches: [`Res<R>`] for a `&R`, [`ResMut<R>`] for
/// a [`ResourceMut`], or a tuple of one to six of those for a tuple of
/// them. Sealed; the impls here are the whole set.
///
/// A resource may appear twice only if every occurrence is shared.
/// Anything else panics, since the type system cannot see that `A` is `A`.
pub trait Query: sealed::Sealed {
    /// What [`App::query`] returns.
    type Out<'a>;

    #[doc(hidden)]
    #[track_caller]
    fn fetch(app: &mut App) -> Self::Out<'_>;
}

/// One element of a query. Only the tuple impls of [`Query`] use it.
#[doc(hidden)]
pub trait Element: sealed::Sealed {
    const MUTABLE: bool;
    type Out<'a>;
    fn slot() -> u32;
    fn type_name() -> &'static str;
    fn view(fetched: Fetched<'_>) -> Self::Out<'_>;
}

/// One element's entry, fetched: the hand-off from `fetch_entries` to
/// [`Element::view`]. A struct with private fields, so the crate's
/// private types stay out of the public interface.
#[doc(hidden)]
pub struct Fetched<'a> {
    entry: Borrowed<'a>,
    list: &'a RefCell<Vec<u32>>,
    slot: u32,
}

/// An entry borrowed shared (it may be named again) or exclusive.
enum Borrowed<'a> {
    Shared(&'a Entry),
    Exclusive(&'a mut Entry),
}

impl<R: Resource> sealed::Sealed for Res<R> {}
impl<R: Resource> Element for Res<R> {
    const MUTABLE: bool = false;
    type Out<'a> = &'a R;

    fn slot() -> u32 {
        R::__slot()
    }

    fn type_name() -> &'static str {
        type_name::<R>()
    }

    fn view(fetched: Fetched<'_>) -> &R {
        let entry: &Entry = match fetched.entry {
            Borrowed::Shared(entry) => entry,
            Borrowed::Exclusive(entry) => entry,
        };
        entry
            .value
            .downcast_ref()
            .expect("an entry holds its slot's type")
    }
}

impl<R: Resource> sealed::Sealed for ResMut<R> {}
impl<R: Resource> Element for ResMut<R> {
    const MUTABLE: bool = true;
    type Out<'a> = ResourceMut<'a, R>;

    fn slot() -> u32 {
        R::__slot()
    }

    fn type_name() -> &'static str {
        type_name::<R>()
    }

    fn view(fetched: Fetched<'_>) -> ResourceMut<'_, R> {
        let Borrowed::Exclusive(entry) = fetched.entry else {
            unreachable!("a `ResMut` element is always fetched exclusively")
        };
        ResourceMut::new(entry, fetched.list, fetched.slot)
    }
}

impl<R: Resource> Query for Res<R> {
    type Out<'a> = &'a R;

    #[track_caller]
    fn fetch(app: &mut App) -> &R {
        <(Self,) as Query>::fetch(app).0
    }
}

impl<R: Resource> Query for ResMut<R> {
    type Out<'a> = ResourceMut<'a, R>;

    #[track_caller]
    fn fetch(app: &mut App) -> ResourceMut<'_, R> {
        <(Self,) as Query>::fetch(app).0
    }
}

/// One element's wish: its type's slot, whether it is exclusive, and its
/// type's name for the panics.
type Want = (u32, bool, &'static str);

/// Borrow the entries `want` names, with no aliasing: a resource named
/// exclusively appears once; one named shared may appear any number of
/// times, and every occurrence gets the same `&Entry`.
///
/// The table hands out distinct slots only, so a repeat's place in the
/// slot list is taken by a slot no type has (from `FIRST_RESERVED_SLOT`
/// up): the table reads it as absent, and the repeat is never looked at.
///
/// # Panics
///
/// If one resource appears twice and at least once exclusively, or if a
/// named resource is not inserted.
#[track_caller]
fn fetch_entries<const N: usize>(app: &mut App, want: [Want; N]) -> [Fetched<'_>; N] {
    // For each element, the index of the first element naming its slot.
    let mut first = [0usize; N];
    for i in 0..N {
        let (slot, mutable, name) = want[i];
        first[i] = i;
        if let Some(j) = (0..i).find(|&j| want[j].0 == slot) {
            assert!(
                !(mutable || want[j].1),
                "a query names resource {name} twice, at least once mutably"
            );
            first[i] = j;
        }
    }
    let slots: [u32; N] = std::array::from_fn(|i| {
        if first[i] == i {
            want[i].0
        } else {
            FIRST_RESERVED_SLOT + i as u32
        }
    });

    let (mut found, list) = app.resources_mut().entries_mut(slots);
    let mut shared: [Option<&Entry>; N] = [None; N];
    let mut out: [Option<Fetched<'_>>; N] = [const { None }; N];
    for i in 0..N {
        let (slot, mutable, name) = want[i];
        let entry = if first[i] == i {
            let Some(entry) = found[i].take() else {
                not_inserted_named(name)
            };
            if mutable {
                Borrowed::Exclusive(entry)
            } else {
                let entry: &Entry = entry;
                shared[i] = Some(entry);
                Borrowed::Shared(entry)
            }
        } else {
            Borrowed::Shared(shared[first[i]].expect("a repeat is shared, after its first"))
        };
        out[i] = Some(Fetched { entry, list, slot });
    }
    out.map(|fetched| fetched.expect("every element was fetched"))
}

/// `Query` for a tuple of `Element`s: fetch every entry in one go, then
/// build each view.
macro_rules! tuple_query {
    ($($T:ident),+) => {
        impl<$($T: Element),+> sealed::Sealed for ($($T,)+) {}

        impl<$($T: Element),+> Query for ($($T,)+) {
            type Out<'a> = ($($T::Out<'a>,)+);

            #[allow(non_snake_case)]
            #[track_caller]
            fn fetch(app: &mut App) -> Self::Out<'_> {
                let want = [$(($T::slot(), $T::MUTABLE, $T::type_name())),+];
                let [$($T,)+] = fetch_entries(app, want);
                ($($T::view($T),)+)
            }
        }
    };
}

tuple_query!(A);
tuple_query!(A, B);
tuple_query!(A, B, C);
tuple_query!(A, B, C, D);
tuple_query!(A, B, C, D, E);
tuple_query!(A, B, C, D, E, F);
