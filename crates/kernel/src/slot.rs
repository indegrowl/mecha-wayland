//! Per-type slot numbers: what the derives' generated code calls.
//!
//! A type's slot is its index in an app's tables. Each kind of type
//! (resources now; events and components later) has its own process-wide
//! counter, so every `App` in the process agrees on the numbers and an app
//! without some type has a hole there.

#[doc(hidden)]
pub mod __private {
    use std::any::TypeId;
    use std::collections::HashMap;
    use std::hash::{BuildHasherDefault, Hasher};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{LazyLock, OnceLock, RwLock};

    /// The next free resource slot.
    static RESOURCE_SLOTS: AtomicU32 = AtomicU32::new(0);

    fn next_resource_slot() -> u32 {
        let slot = RESOURCE_SLOTS.fetch_add(1, Ordering::Relaxed);
        assert!(slot != u32::MAX, "out of resource slots");
        slot
    }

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
            *self.0.get_or_init(next_resource_slot)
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

    /// Slots of the generic resource types, which can't own a `static`
    /// each (a `static` in a generic function is one for every instance).
    static GENERIC_RESOURCE_SLOTS: LazyLock<RwLock<SlotMap>> = LazyLock::new(Default::default);

    /// A generic `#[native]` resource type's slot, taken on first use.
    pub fn generic_slot<T: 'static>() -> u32 {
        let id = TypeId::of::<T>();
        if let Some(&slot) = GENERIC_RESOURCE_SLOTS
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
        {
            return slot;
        }
        *GENERIC_RESOURCE_SLOTS
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .entry(id)
            .or_insert_with(next_resource_slot)
    }
}
