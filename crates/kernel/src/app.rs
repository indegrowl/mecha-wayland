//! The `App`: the program's state.

use std::any::TypeId;
use std::collections::VecDeque;
use std::process::ExitCode;
use std::rc::Rc;

use crate::event::Route;
use crate::lifecycle::{Exit, Tick, default_runner};
use crate::query::Query;
use crate::queue::{EventEntry, Job};
use crate::resource::{ResourceMut, Resources};
use crate::system::{ChangedEntry, SystemId};
use crate::table::SlotTable;
use crate::{Event, Module, Resource, Shutdown};

/// The program's state.
///
/// Holds the resources, the systems and the event queue; later kernel
/// parts add the registry and the tree.
///
/// Its life: [`App::add_module`]s install; [`App::run`] hands it to the
/// runner, which [`App::tick`]s until [`App::exit`] (the default runner
/// also stops once no work is left); then [`Shutdown`] is sent and the
/// resources drop in reverse insertion order.
pub struct App {
    resources: Resources,
    /// Each sent event type's systems and buffer, by event slot.
    pub(crate) events: SlotTable<EventEntry>,
    /// Each resource's `OnChanged` systems, by resource slot.
    pub(crate) changed_systems: SlotTable<ChangedEntry>,
    /// The one FIFO queue, across all event types.
    queue: VecDeque<Job>,
    /// What [`App::has_pending_work`] also asks.
    pending: Vec<fn(&App) -> bool>,
    /// Whether a [`App::flush`] is running, so a nested one skips the
    /// drain.
    flushing: bool,
    /// The module types installed so far.
    installed: Vec<TypeId>,
    /// The code [`App::exit`] was first called with.
    exit: Option<u8>,
    /// What [`App::run`] hands the app to; the default runner if `None`.
    runner: Option<fn(&mut App) -> ExitCode>,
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
            events: SlotTable::new(),
            changed_systems: SlotTable::new(),
            queue: VecDeque::new(),
            pending: Vec::new(),
            flushing: false,
            installed: Vec::new(),
            exit: None,
            runner: None,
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

    pub(crate) fn resources(&self) -> &Resources {
        &self.resources
    }

    pub(crate) fn resources_mut(&mut self) -> &mut Resources {
        &mut self.resources
    }

    /// Clear `R`'s changed bit and return what it was.
    ///
    /// Taking it before a flush stops that flush's `OnChanged<R>`; every
    /// flush clears all changed bits, so this only sees writes since the
    /// last flush.
    ///
    /// # Panics
    ///
    /// If no `R` is inserted.
    #[track_caller]
    pub fn take_resource_changed<R: Resource>(&mut self) -> bool {
        self.resources.take_changed::<R>()
    }

    /// Run `f` on every `E` flushed from now on, after the systems added
    /// for `E` before it. [`App::add_system`] without the id, for chains.
    pub fn system<E: Event>(&mut self, f: impl Fn(&mut App, &E) + 'static) -> &mut Self {
        self.add_system(f);
        self
    }

    /// Run `f` on every `E` flushed from now on, after the systems added
    /// for `E` before it, including during the dispatch that adds it.
    /// The id is for [`App::remove_system`].
    pub fn add_system<E: Event>(&mut self, f: impl Fn(&mut App, &E) + 'static) -> SystemId {
        let route = E::__route();
        let index = match route {
            Route::Event(slot) => {
                if !self.events.contains(slot) {
                    self.events.insert(slot, EventEntry::new::<E>());
                }
                let entry = self.events.get_mut(slot).expect("inserted above");
                entry.push::<E>(Rc::new(f))
            }
            Route::Changed(slot) => {
                if !self.changed_systems.contains(slot) {
                    self.changed_systems.insert(slot, ChangedEntry::new());
                }
                let entry = self.changed_systems.get_mut(slot).expect("inserted above");
                entry.push(E::__erase_changed(Rc::new(f)))
            }
        };
        SystemId::new(route, index)
    }

    /// Stop running the system `id` names, at once, even partway through
    /// a dispatch. An id already removed, or one whose slot or index this
    /// app lacks, is a no-op. Ids are not checked against their app: one
    /// from another app that names a place this app has removes the
    /// system there.
    pub fn remove_system(&mut self, id: SystemId) {
        match id.route() {
            Route::Event(slot) => {
                if let Some(entry) = self.events.get_mut(slot) {
                    entry.remove(id.index());
                }
            }
            Route::Changed(slot) => {
                if let Some(entry) = self.changed_systems.get_mut(slot) {
                    entry.remove(id.index());
                }
            }
        }
    }

    /// Queue `event` for `E`'s systems; nothing runs until
    /// [`App::flush`]. Dropped here if `E` has no systems now, so a
    /// system added between the send and the flush doesn't see it.
    pub fn send<E: Event>(&mut self, event: E) {
        match E::__route() {
            Route::Event(slot) => {
                let Some(entry) = self.events.get_mut(slot) else {
                    return;
                };
                if entry.live == 0 {
                    return;
                }
                entry.typed_mut::<E>().buffer.push_back(event);
                self.queue.push_back(Job::Event(slot));
            }
            Route::Changed(slot) => {
                if has_live(&self.changed_systems, slot) {
                    self.queue.push_back(Job::Changed(slot));
                }
            }
        }
    }

    /// Dispatch queued events in send order, across all types, until the
    /// queue is empty: events sent along the way run too, after those
    /// already queued. Within an event, systems run in the order added.
    ///
    /// Then drain the changed resources once, in flag order: each with
    /// live `OnChanged<R>` systems queues one `OnChanged<R>`, the others
    /// are just cleared; then dispatch until empty again. A write made
    /// after the drain, by an `OnChanged` system too, waits for the next
    /// flush, so one flush never loops.
    ///
    /// A system may flush: a nested flush runs the queue only, from where
    /// it is, and each event still dispatches once; the outermost flush
    /// drains, so writes made before a nested flush still reach it.
    pub fn flush(&mut self) {
        if self.flushing {
            self.run_queue();
            return;
        }
        self.flushing = true;
        self.run_queue();
        self.drain_changed();
        self.run_queue();
        self.flushing = false;
    }

    /// Pop and run jobs until the queue is empty.
    fn run_queue(&mut self) {
        while let Some(job) = self.queue.pop_front() {
            job.run(self);
        }
    }

    /// Queue a [`Job::Changed`] for each changed resource with live
    /// `OnChanged` systems, in flag order; unlist every changed resource.
    fn drain_changed(&mut self) {
        let Self {
            resources,
            changed_systems,
            queue,
            ..
        } = self;
        resources.drain_changed(|slot| {
            if has_live(changed_systems, slot) {
                queue.push_back(Job::Changed(slot));
            }
        });
    }

    /// Have [`App::has_pending_work`] also ask `f`: for work outside the
    /// queue, such as requests buffered but not yet sent.
    pub fn pending_check(&mut self, f: fn(&App) -> bool) -> &mut Self {
        self.pending.push(f);
        self
    }

    /// Whether work is left for another flush: a queued event, a changed
    /// resource with live `OnChanged` systems, or anything a
    /// [`App::pending_check`] reports.
    pub fn has_pending_work(&self) -> bool {
        !self.queue.is_empty()
            || self
                .resources
                .any_changed(|slot| has_live(&self.changed_systems, slot))
            || self.pending.iter().any(|check| check(self))
    }

    /// Install `module` now. See [`Module`].
    ///
    /// # Panics
    ///
    /// If a module of the same type was installed already, here or
    /// further up the current `install`.
    #[track_caller]
    pub fn add_module<M: Module>(&mut self, module: M) -> &mut Self {
        let id = TypeId::of::<M>();
        assert!(
            !self.installed.contains(&id),
            "module {} installed twice",
            std::any::type_name::<M>()
        );
        self.installed.push(id);
        module.install(self);
        self
    }

    /// One step of the loop: send [`Tick`], then [`App::flush`], which
    /// runs everything it caused and drains the changed list once.
    pub fn tick(&mut self) {
        self.send(Tick);
        self.flush();
    }

    /// Ask the app to end with `code`: every runner returns it after the
    /// current tick. Sends [`Exit`] so systems hear it. Only the first
    /// call counts; later ones, from `Shutdown` systems too, are ignored.
    pub fn exit(&mut self, code: u8) {
        if let Some(first) = self.exit {
            log::debug!("exit({code}) ignored: already exiting with {first}");
            return;
        }
        self.exit = Some(code);
        self.send(Exit { code });
    }

    /// The code [`App::exit`] was called with, if it was: runners check
    /// it after each tick.
    pub fn exit_code(&self) -> Option<u8> {
        self.exit
    }

    /// The function [`App::run`] hands the app to: set by the module that
    /// owns the loop, such as one that waits on the outside world. It
    /// follows the runner contract: tick, return after a tick in which
    /// [`App::exit_code`] became set, with that code.
    ///
    /// # Panics
    ///
    /// If a runner is already set: two modules both think they own the
    /// loop.
    #[track_caller]
    pub fn set_runner(&mut self, runner: fn(&mut App) -> ExitCode) -> &mut Self {
        assert!(self.runner.is_none(), "runner already set");
        self.runner = Some(runner);
        self
    }

    /// Hand the app to its runner ([`default_runner`](crate::default_runner)
    /// if none was set); when it returns, send [`Shutdown`], flush, and
    /// drop the app, resources in reverse insertion order. Returns the
    /// code [`App::exit`] was called with, if it was (also from a
    /// `Shutdown` system, or under a runner that ignored it), else the
    /// runner's, for `main` to return.
    pub fn run(mut self) -> ExitCode {
        let runner = self.runner.unwrap_or(default_runner);
        let code = runner(&mut self);
        self.send(Shutdown);
        self.flush();
        // `exit` decides: a runner that ignored it, or a first `exit` from
        // a `Shutdown` system, still ends the app with its code.
        self.exit_code().map_or(code, ExitCode::from)
    }
}

/// Whether the resource in `slot` has live `OnChanged` systems.
fn has_live(changed_systems: &SlotTable<ChangedEntry>, slot: u32) -> bool {
    changed_systems
        .get(slot)
        .is_some_and(|entry| entry.live > 0)
}
