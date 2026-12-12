//! A table indexed by slot number.
//!
//! The one table the kernel stores per-type data in: resources now; later
//! the system lists, the event buffers, the registry and the component
//! columns. A slot is a type's process-wide number (see `slot`), so an app
//! that lacks a type has a hole there, or ends before it.

/// Values by slot, with `None` holes.
pub(crate) struct SlotTable<T> {
    entries: Vec<Option<T>>,
}

impl<T> SlotTable<T> {
    pub(crate) const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// The value at `slot`: `None` for a hole or a slot past the end.
    pub(crate) fn get(&self, slot: u32) -> Option<&T> {
        self.entries.get(slot as usize)?.as_ref()
    }

    /// The value at `slot`: `None` for a hole or a slot past the end.
    pub(crate) fn get_mut(&mut self, slot: u32) -> Option<&mut T> {
        self.entries.get_mut(slot as usize)?.as_mut()
    }

    /// Store `value` at `slot`, growing the table with holes to reach it,
    /// and return what was there.
    pub(crate) fn insert(&mut self, slot: u32, value: T) -> Option<T> {
        let index = slot as usize;
        if index >= self.entries.len() {
            self.entries.resize_with(index + 1, || None);
        }
        self.entries[index].replace(value)
    }

    /// Take the value at `slot`, leaving a hole.
    pub(crate) fn remove(&mut self, slot: u32) -> Option<T> {
        self.entries.get_mut(slot as usize)?.take()
    }

    pub(crate) fn contains(&self, slot: u32) -> bool {
        self.get(slot).is_some()
    }

    /// The values at several slots at once, in the order named: `None`
    /// for a hole or a slot past the end.
    ///
    /// # Panics
    ///
    /// If a slot is named twice, present or not.
    pub(crate) fn get_disjoint_mut<const N: usize>(
        &mut self,
        slots: [u32; N],
    ) -> [Option<&mut T>; N] {
        for (i, slot) in slots.iter().enumerate() {
            assert!(!slots[..i].contains(slot), "slot {slot} named twice");
        }
        let len = self.entries.len();
        if slots.iter().all(|&slot| (slot as usize) < len) {
            let indices = slots.map(|slot| slot as usize);
            let found = self
                .entries
                .get_disjoint_mut(indices)
                .expect("slots are distinct and in range");
            return found.map(Option::as_mut);
        }
        // A slot past the end: a missing type, or a query's sentinel for a
        // shared repeat, so every query with one comes here. Walk the whole
        // table instead.
        let mut found = [const { None }; N];
        for (index, entry) in self.entries.iter_mut().enumerate() {
            if let Some(k) = slots.iter().position(|&slot| slot as usize == index) {
                found[k] = entry.as_mut();
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_grows_with_holes() {
        let mut t = SlotTable::new();
        assert_eq!(t.insert(3, 'd'), None);
        assert_eq!(t.entries.len(), 4);
        assert!(!t.contains(0) && !t.contains(2) && t.contains(3));
        assert!(!t.contains(4) && !t.contains(u32::MAX));
        assert_eq!(t.get(1), None);
        assert_eq!(t.get(3), Some(&'d'));
        assert_eq!(t.insert(1, 'b'), None);
        assert_eq!(t.entries.len(), 4, "an insert into a hole doesn't grow");
        assert_eq!(t.insert(3, 'D'), Some('d'));
        *t.get_mut(1).unwrap() = 'B';
        assert_eq!(t.get(1), Some(&'B'));
        assert_eq!(t.get_mut(9), None);
    }

    #[test]
    fn get_disjoint_mut_gives_none_for_absent() {
        let mut t = SlotTable::new();
        t.insert(0, 10);
        t.insert(2, 12);
        let [a, hole, c, past] = t.get_disjoint_mut([0, 1, 2, 7]);
        assert_eq!(
            (a.copied(), hole, c.copied(), past),
            (Some(10), None, Some(12), None)
        );
        let [c, a] = t.get_disjoint_mut([2, 0]);
        *c.unwrap() += 1;
        *a.unwrap() += 1;
        assert_eq!((t.get(0), t.get(2)), (Some(&11), Some(&13)));
        let [] = t.get_disjoint_mut([]);
    }

    #[test]
    #[should_panic(expected = "twice")]
    fn get_disjoint_mut_panics_on_a_repeat() {
        let mut t = SlotTable::new();
        t.insert(0, 10);
        let _ = t.get_disjoint_mut([0, 5, 0]);
    }

    #[test]
    #[should_panic(expected = "twice")]
    fn get_disjoint_mut_panics_on_a_repeated_absent_slot() {
        let mut t = SlotTable::<u8>::new();
        let _ = t.get_disjoint_mut([5, 5]);
    }
}
