//! The `App`: the program's state.

use crate::Resource;
use crate::resource::{ResourceMut, Resources};

/// The program's state.
///
/// Holds the resources for now; later kernel parts add systems, events,
/// the registry and the tree.
pub struct App {
    resources: Resources,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").finish_non_exhaustive()
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// An empty app.
    pub const fn new() -> Self {
        Self {
            resources: Resources::new(),
        }
    }

    /// Store `value` as the `R` resource, flagged as changed, and return
    /// the value it replaced.
    pub fn insert_resource<R: Resource>(&mut self, value: R) -> Option<R> {
        self.resources.insert(value)
    }

    /// Store `R::default()`, not flagged, unless an `R` is there already.
    pub fn init_resource<R: Resource + Default>(&mut self) -> &mut Self {
        self.resources.init::<R>();
        self
    }

    pub fn has_resource<R: Resource>(&self) -> bool {
        self.resources.contains::<R>()
    }

    /// The `R` resource.
    ///
    /// # Panics
    ///
    /// If no `R` is inserted.
    #[track_caller]
    pub fn resource<R: Resource>(&self) -> &R {
        self.resources.get()
    }

    /// The `R` resource, behind a guard that flags it on the first write.
    ///
    /// # Panics
    ///
    /// If no `R` is inserted.
    #[track_caller]
    pub fn resource_mut<R: Resource>(&mut self) -> ResourceMut<'_, R> {
        self.resources.get_mut()
    }

    /// Clear `R`'s changed bit and return what it was.
    ///
    /// # Panics
    ///
    /// If no `R` is inserted.
    #[track_caller]
    pub fn take_resource_changed<R: Resource>(&mut self) -> bool {
        self.resources.take_changed::<R>()
    }

    /// Call `f` with the slot of each resource changed since the last
    /// drain. Until kernel part 3 builds `OnChanged` on it.
    #[doc(hidden)]
    pub fn __drain_resource_changes(&mut self, f: impl FnMut(u32)) {
        self.resources.drain_changed(f);
    }
}
