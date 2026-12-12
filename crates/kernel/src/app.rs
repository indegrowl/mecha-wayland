//! The `App`: the program's state.

use crate::Resource;
use crate::query::Query;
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

    /// Whether an `R` is inserted.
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

    /// Several resources at once: `&R` for each [`Res<R>`](crate::Res),
    /// a [`ResourceMut`] for each [`ResMut<R>`](crate::ResMut), as a tuple
    /// when `Q` is one.
    ///
    /// ```
    /// use kernel::{App, Res, ResMut, Resource};
    ///
    /// #[derive(Resource)]
    /// struct Speed(u32);
    /// #[derive(Resource)]
    /// struct Distance(u32);
    ///
    /// let mut app = App::new();
    /// app.insert_resource(Speed(3));
    /// app.insert_resource(Distance(0));
    /// let (speed, mut distance) = app.query::<(Res<Speed>, ResMut<Distance>)>();
    /// distance.0 += speed.0;
    /// assert_eq!(app.resource::<Distance>().0, 3);
    /// ```
    ///
    /// # Panics
    ///
    /// If a named resource is not inserted, or if `Q` names one resource
    /// twice, at least once as `ResMut`.
    #[track_caller]
    pub fn query<Q: Query>(&mut self) -> Q::Out<'_> {
        Q::fetch(self)
    }

    pub(crate) fn resources_mut(&mut self) -> &mut Resources {
        &mut self.resources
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
