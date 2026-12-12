use std::sync::{Arc, Barrier};

use kernel::__private::Route;
use kernel::{Event, OnChanged, Resource};

#[derive(Resource)]
struct A;
#[derive(Resource)]
struct B;
#[derive(Resource)]
#[native]
struct G<T: 'static>(T);
#[derive(Resource)]
#[native]
struct NativeButNotGeneric;

#[test]
fn each_type_has_one_stable_slot() {
    assert_eq!(A::__slot(), A::__slot());
    assert_ne!(A::__slot(), B::__slot());
}

#[test]
fn generic_instances_get_distinct_slots() {
    assert_ne!(G::<u8>::__slot(), G::<u16>::__slot());
    assert_eq!(G::<u8>::__slot(), G::<u8>::__slot());
}

#[test]
fn native_on_a_plain_type_is_accepted() {
    assert_eq!(NativeButNotGeneric::__slot(), NativeButNotGeneric::__slot());
    assert_ne!(NativeButNotGeneric::__slot(), A::__slot());
}

#[test]
fn slots_agree_across_threads() {
    macro_rules! fresh {
        ($($name:ident),*) => {
            $(#[derive(Resource)] struct $name;)*
            fn touch() -> [u32; 16] {
                [$($name::__slot()),*]
            }
        };
    }
    fresh!(
        T0, T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15
    );

    const THREADS: usize = 8;
    let barrier = Arc::new(Barrier::new(THREADS));
    let handles: Vec<_> = (0..THREADS)
        .map(|_| {
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                touch()
            })
        })
        .collect();
    let results: Vec<[u32; 16]> = handles.into_iter().map(|h| h.join().unwrap()).collect();

    for r in &results {
        assert_eq!(*r, results[0]);
    }
    let mut sorted = results[0];
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        assert_ne!(pair[0], pair[1], "two types share a slot: {:?}", results[0]);
    }
}

#[test]
fn generic_slots_agree_across_threads() {
    struct Fresh<const N: usize>;
    #[derive(Resource)]
    #[native]
    struct H<T: 'static>(T);

    fn touch() -> [u32; 4] {
        [
            H::<Fresh<0>>::__slot(),
            H::<Fresh<1>>::__slot(),
            H::<Fresh<2>>::__slot(),
            H::<Fresh<3>>::__slot(),
        ]
    }

    const THREADS: usize = 8;
    let barrier = Arc::new(Barrier::new(THREADS));
    let handles: Vec<_> = (0..THREADS)
        .map(|_| {
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                touch()
            })
        })
        .collect();
    let results: Vec<[u32; 4]> = handles.into_iter().map(|h| h.join().unwrap()).collect();

    for r in &results {
        assert_eq!(*r, results[0]);
    }
    let mut sorted = results[0];
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
}

#[derive(Event)]
struct E1;
#[derive(Event)]
struct E2(#[allow(dead_code)] u8);
#[derive(Event)]
#[native]
struct GE<T: 'static>(#[allow(dead_code)] T);

#[test]
fn events_have_their_own_stable_slots() {
    assert_eq!(E1::__route(), E1::__route());
    assert_ne!(E1::__route(), E2::__route());
    assert_ne!(GE::<u8>::__route(), GE::<u16>::__route());
}

#[test]
fn on_changed_routes_to_the_resource_slot() {
    assert_eq!(OnChanged::<A>::__route(), Route::Changed(A::__slot()));
}
