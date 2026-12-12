//! Per-type slot numbers: what the derives' generated code calls.
//!
//! A type's slot is its index in an app's tables. Each kind of type
//! (resources, events; components later) has its own process-wide
//! counter, so every `App` in the process agrees on the numbers and an app
//! without some type has a hole there.

/// The first of the top slots, `FIRST_RESERVED_SLOT..=u32::MAX`, that no
/// type ever gets: a query stands one in for each repeated element, and a
/// query has at most six elements.
pub(crate) const FIRST_RESERVED_SLOT: u32 = u32::MAX - 5;

#[doc(hidden)]
pub mod __private {
    use std::any::TypeId;
    use std::collections::HashMap;
    use std::hash::{BuildHasherDefault, Hasher};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{LazyLock, OnceLock, RwLock};

    // What `#[call]` writes calls these.
    pub use crate::call::{call_handle, set_call};
    pub use crate::event::Route;
    // What the derives and `#[call]` write their entries and schema impls
    // with: macros of `kernel-registry`, so their `unsafe` passes the
    // deriving crate's `forbid(unsafe_code)`.
    pub use kernel_registry::{EventSchema, export, unsafe_impl_data, unsafe_impl_event_schema};

    /// Written by both `#[derive(Resource)]` and `#[derive(Event)]` for a
    /// shared type, which each export it as `crate::Type`: deriving both on
    /// one type is two impls (E0119), not a duplicate name found at
    /// registry build.
    pub trait OneExportName {}

    /// The event slot of `E`, for its registry entry.
    pub fn event_slot<E: crate::Event>() -> u32 {
        match E::__route() {
            Route::Event(slot) => slot,
            Route::Changed(_) => unreachable!("OnChanged has no event slot"),
        }
    }

    /// One kind of type's slots: a counter for the plain types and a map
    /// for the generic ones.
    struct Kind {
        /// What the slots number, for the out-of-slots panic.
        name: &'static str,
        /// The next free slot.
        next: AtomicU32,
        /// Slots of the generic types, which can't own a `static` each (a
        /// `static` in a generic function is one for every instance).
        generic: LazyLock<RwLock<SlotMap>>,
    }

    impl Kind {
        const fn new(name: &'static str) -> Self {
            Self {
                name,
                next: AtomicU32::new(0),
                generic: LazyLock::new(Default::default),
            }
        }

        fn next_slot(&self) -> u32 {
            let slot = self.next.fetch_add(1, Ordering::Relaxed);
            assert!(
                slot < super::FIRST_RESERVED_SLOT,
                "out of {} slots: the top ones are reserved for query sentinels",
                self.name
            );
            slot
        }

        /// The generic type `T`'s slot, taken on first use.
        fn generic_slot<T: 'static>(&self) -> u32 {
            let id = TypeId::of::<T>();
            if let Some(&slot) = self
                .generic
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .get(&id)
            {
                return slot;
            }
            *self
                .generic
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .entry(id)
                .or_insert_with(|| self.next_slot())
        }
    }

    static RESOURCES: Kind = Kind::new("resource");
    static EVENTS: Kind = Kind::new("event");

    /// One non-generic resource type's slot, taken on first use.
    pub struct SlotCell(OnceLock<u32>);

    impl SlotCell {
        // Only the derive's `static`s build one: no `Default`.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self(OnceLock::new())
        }

        #[inline]
        pub fn get(&self) -> u32 {
            *self.0.get_or_init(|| RESOURCES.next_slot())
        }
    }

    /// One non-generic event type's slot, taken on first use. Events count
    /// apart from resources.
    pub struct EventSlotCell(OnceLock<u32>);

    impl EventSlotCell {
        // Only the derive's `static`s build one: no `Default`.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self(OnceLock::new())
        }

        #[inline]
        pub fn get(&self) -> u32 {
            *self.0.get_or_init(|| EVENTS.next_slot())
        }
    }

    /// Hashes a `TypeId`, which is already a hash: mixes the words it
    /// writes, without SipHash's cost.
    #[derive(Default)]
    struct TypeIdHasher(u64);

    impl Hasher for TypeIdHasher {
        fn finish(&self) -> u64 {
            self.0
        }

        fn write(&mut self, bytes: &[u8]) {
            for chunk in bytes.chunks(8) {
                let mut word = [0; 8];
                word[..chunk.len()].copy_from_slice(chunk);
                self.write_u64(u64::from_ne_bytes(word));
            }
        }

        fn write_u64(&mut self, word: u64) {
            self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
        }
    }

    type SlotMap = HashMap<TypeId, u32, BuildHasherDefault<TypeIdHasher>>;

    /// A generic `#[native]` resource type's slot, taken on first use.
    pub fn generic_slot<T: 'static>() -> u32 {
        RESOURCES.generic_slot::<T>()
    }

    /// A generic `#[native]` event type's slot, taken on first use.
    pub fn generic_event_slot<T: 'static>() -> u32 {
        EVENTS.generic_slot::<T>()
    }
}
