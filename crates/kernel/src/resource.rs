//! Resources: the program's data, one value per type, with a changed bit.

use std::any::{Any, type_name};
use std::cell::RefCell;
use std::ops::{Deref, DerefMut};

use crate::table::SlotTable;

/// A value the [`App`](crate::App) holds one of per type.
///
/// Only `#[derive(Resource)]` implements it: the derive writes a hidden
/// method that gives the type its slot in the app's tables.
///
/// ```
/// use kernel::Resource;
///
/// #[derive(Resource)]
/// struct Counter(u32);
///
/// #[derive(Resource)]
/// #[native]
/// struct Cache<T: 'static>(Vec<T>);
/// ```
///
/// A hand-written impl does not compile:
///
/// ```compile_fail,E0046
/// struct Counter(u32);
/// impl kernel::Resource for Counter {}
/// ```
///
/// Nor does a generic resource without `#[native]` (one name for many types
/// can't be exported):
///
/// ```compile_fail
/// use kernel::Resource;
///
/// #[derive(Resource)]
/// struct Cache<T: 'static>(Vec<T>);
/// ```
pub trait Resource: 'static {
    #[doc(hidden)]
    fn __slot() -> u32;
}

/// One resource: its value, its changed bit, and whether its slot is on
/// the changed list.
pub(crate) struct Entry {
    /// The resource: the `R` whose slot this entry is at.
    pub(crate) value: Box<dyn Any>,
    /// Written since the last drain or take.
    pub(crate) changed: bool,
    /// On the changed list. Outlives `changed` when a take clears that: the
    /// drain then skips the slot, and a write in between doesn't list it
    /// twice.
    pub(crate) listed: bool,
    /// Who inserted it: `0` is the host. Kernel part 8 types it.
    #[allow(dead_code, reason = "kernel part 8 reads it")]
    pub(crate) owner: u32,
    /// Its place in the registry, once exported.
    #[allow(dead_code, reason = "the registry part reads it")]
    pub(crate) registry: Option<u32>,
}

impl Entry {
    fn new<R: Resource>(value: R, changed: bool) -> Self {
        Self {
            value: Box::new(value),
            changed,
            listed: false,
            owner: 0,
            registry: None,
        }
    }
}

/// Set the changed bit, and list the slot unless it is listed already.
fn flag(changed: &mut bool, listed: &mut bool, list: &RefCell<Vec<u32>>, slot: u32) {
    *changed = true;
    if !*listed {
        *listed = true;
        list.borrow_mut().push(slot);
    }
}

/// Exclusive access to a resource, and the only way to a `&mut R`.
///
/// Derefs both ways. The first `DerefMut` sets the changed bit and lists
/// the resource for the next drain; later ones change nothing more.
/// Assigning an equal value through `DerefMut` still counts as a change:
/// use [`ResourceMut::set_if_neq`] when that matters.
pub struct ResourceMut<'a, R> {
    value: &'a mut R,
    changed: &'a mut bool,
    listed: &'a mut bool,
    list: &'a RefCell<Vec<u32>>,
    slot: u32,
}

impl<'a, R: Resource> ResourceMut<'a, R> {
    /// A guard on `entry`, the entry at `slot`, flagging onto `list`.
    ///
    /// # Panics
    ///
    /// If `entry` doesn't hold an `R`.
    pub(crate) fn new(entry: &'a mut Entry, list: &'a RefCell<Vec<u32>>, slot: u32) -> Self {
        let Entry {
            value,
            changed,
            listed,
            ..
        } = entry;
        let Some(value) = value.downcast_mut::<R>() else {
            panic!("resource slot {slot} doesn't hold a {}", type_name::<R>());
        };
        Self {
            value,
            changed,
            listed,
            list,
            slot,
        }
    }

    fn flag(&mut self) {
        flag(self.changed, self.listed, self.list, self.slot);
    }

    /// Write `value` only if it differs from what is there, flagging the
    /// resource only then. Returns whether it wrote.
    pub fn set_if_neq(&mut self, value: R) -> bool
    where
        R: PartialEq,
    {
        if *self.value == value {
            return false;
        }
        *self.value = value;
        self.flag();
        true
    }
}

impl<R: Resource> Deref for ResourceMut<'_, R> {
    type Target = R;

    fn deref(&self) -> &R {
        self.value
    }
}

impl<R: Resource> DerefMut for ResourceMut<'_, R> {
    fn deref_mut(&mut self) -> &mut R {
        if !*self.changed {
            self.flag();
        }
        self.value
    }
}

/// Every inserted resource, at its type's slot, and the slots flagged
/// since the last drain.
pub(crate) struct Resources {
    table: SlotTable<Entry>,
    /// Flagged slots, in flag order, each at most once (an entry's
    /// `listed`). A `RefCell` so that guards on several entries at once
    /// can all push to it.
    changed: RefCell<Vec<u32>>,
    /// Slots in first-insertion order, each once: the reverse is the
    /// drop order.
    order: Vec<u32>,
}

impl Resources {
    pub(crate) const fn new() -> Self {
        Self {
            table: SlotTable::new(),
            changed: RefCell::new(Vec::new()),
            order: Vec::new(),
        }
    }

    /// Store `value`, flagged, and return what was there.
    pub(crate) fn insert<R: Resource>(&mut self, value: R) -> Option<R> {
        let slot = R::__slot();
        if self.table.contains(slot) {
            let mut guard = self.get_mut::<R>();
            return Some(std::mem::replace(&mut *guard, value));
        }
        let mut entry = Entry::new(value, false);
        flag(&mut entry.changed, &mut entry.listed, &self.changed, slot);
        self.table.insert(slot, entry);
        self.order.push(slot);
        None
    }

    /// Store `R::default()`, unflagged, if `R` is absent.
    pub(crate) fn init<R: Resource + Default>(&mut self) {
        let slot = R::__slot();
        if !self.table.contains(slot) {
            self.table.insert(slot, Entry::new(R::default(), false));
            self.order.push(slot);
        }
    }

    pub(crate) fn contains<R: Resource>(&self) -> bool {
        self.table.contains(R::__slot())
    }

    /// Panics if `R` is not inserted.
    #[track_caller]
    pub(crate) fn get<R: Resource>(&self) -> &R {
        let Some(value) = self.try_get() else {
            not_inserted::<R>()
        };
        value
    }

    /// The `R` resource, or `None` if it is not inserted: one lookup.
    pub(crate) fn try_get<R: Resource>(&self) -> Option<&R> {
        let entry = self.table.get(R::__slot())?;
        Some(
            entry
                .value
                .downcast_ref()
                .expect("an entry holds its slot's type"),
        )
    }

    /// Panics if `R` is not inserted.
    #[track_caller]
    pub(crate) fn get_mut<R: Resource>(&mut self) -> ResourceMut<'_, R> {
        let slot = R::__slot();
        let Some(entry) = self.table.get_mut(slot) else {
            not_inserted::<R>()
        };
        ResourceMut::new(entry, &self.changed, slot)
    }

    /// The entries at `slots`, in the order named (`None` for an absent
    /// one), and the changed list their guards flag onto.
    ///
    /// # Panics
    ///
    /// If a slot is named twice.
    pub(crate) fn entries_mut<const N: usize>(
        &mut self,
        slots: [u32; N],
    ) -> ([Option<&mut Entry>; N], &RefCell<Vec<u32>>) {
        (self.table.get_disjoint_mut(slots), &self.changed)
    }

    /// Clear `R`'s changed bit and return what it was. The slot stays
    /// listed: the next drain skips it. Panics if `R` is not inserted.
    #[track_caller]
    pub(crate) fn take_changed<R: Resource>(&mut self) -> bool {
        let Some(entry) = self.table.get_mut(R::__slot()) else {
            not_inserted::<R>()
        };
        std::mem::take(&mut entry.changed)
    }

    /// Whether a listed slot whose bit is still set passes `f`.
    pub(crate) fn any_changed(&self, mut f: impl FnMut(u32) -> bool) -> bool {
        self.changed.borrow().iter().any(|&slot| {
            self.table
                .get(slot)
                .is_some_and(|entry| entry.changed && f(slot))
        })
    }

    /// Call `f` with each listed slot whose bit is still set, in flag
    /// order, clearing both bits; then empty the list, keeping its
    /// capacity.
    pub(crate) fn drain_changed(&mut self, mut f: impl FnMut(u32)) {
        let list = self.changed.get_mut();
        for &slot in list.iter() {
            let entry = self
                .table
                .get_mut(slot)
                .expect("a listed slot holds an entry");
            entry.listed = false;
            if std::mem::take(&mut entry.changed) {
                f(slot);
            }
        }
        list.clear();
    }
}

#[cold]
#[track_caller]
fn not_inserted<R>() -> ! {
    not_inserted_named(type_name::<R>())
}

impl Drop for Resources {
    /// Drop the resources in reverse insertion order, so one inserted
    /// later (which may lean on an earlier one) goes first.
    fn drop(&mut self) {
        for &slot in self.order.iter().rev() {
            drop(self.table.remove(slot));
        }
    }
}

/// Panic that the resource type `name` is not inserted.
#[cold]
#[track_caller]
pub(crate) fn not_inserted_named(name: &str) -> ! {
    panic!("resource {name} is not inserted")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Resource;

    #[derive(Resource, Default)]
    struct A(u32);
    #[derive(Resource, Default)]
    struct B(u32);
    #[derive(Resource, Default)]
    struct C(u32);

    fn drained(rs: &mut Resources) -> Vec<u32> {
        let mut out = Vec::new();
        rs.drain_changed(|slot| out.push(slot));
        out
    }

    #[test]
    fn drain_visits_in_flag_order_and_clears() {
        let mut rs = Resources::new();
        rs.init::<A>();
        rs.init::<B>();
        rs.init::<C>();
        rs.get_mut::<C>().0 = 1;
        rs.get_mut::<A>().0 = 1;
        rs.get_mut::<C>().0 = 2;
        assert_eq!(drained(&mut rs), [C::__slot(), A::__slot()]);
        assert!(!rs.take_changed::<A>() && !rs.take_changed::<C>());
        assert_eq!(drained(&mut rs), []);
        let capacity = rs.changed.borrow().capacity();
        assert!(capacity >= 2, "the drain keeps the list's capacity");
        rs.get_mut::<A>().0 = 2;
        assert_eq!(
            drained(&mut rs),
            [A::__slot()],
            "a drained entry lists again"
        );
        assert_eq!(rs.changed.borrow().capacity(), capacity);
    }

    #[test]
    fn drain_skips_a_taken_bit() {
        let mut rs = Resources::new();
        rs.init::<A>();
        rs.init::<B>();
        rs.get_mut::<A>().0 = 1;
        rs.get_mut::<B>().0 = 1;
        assert!(rs.take_changed::<A>());
        assert_eq!(drained(&mut rs), [B::__slot()]);
        rs.get_mut::<A>().0 = 2;
        assert_eq!(drained(&mut rs), [A::__slot()], "the drain unlisted it");
    }

    #[test]
    fn the_changed_list_holds_a_resource_once() {
        let mut rs = Resources::new();
        rs.init::<A>();
        for i in 0..100 {
            rs.get_mut::<A>().0 = i;
            assert!(rs.take_changed::<A>());
        }
        assert_eq!(rs.changed.borrow().len(), 1);
    }
}
