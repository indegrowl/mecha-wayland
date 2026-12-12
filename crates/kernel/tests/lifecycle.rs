//! The app's life: ticks, exit, runners, shutdown and the drop order.

use std::cell::{Cell, RefCell};
use std::process::ExitCode;
use std::rc::Rc;

use kernel::{App, Event, Exit, OnChanged, Resource, Shutdown, Tick};

#[derive(Resource, Default)]
struct Score(u32);

#[derive(Event)]
struct Later;

/// Counts the runs of a system it is moved into.
fn counter() -> Rc<Cell<u32>> {
    Rc::new(Cell::new(0))
}

fn count_ticks(app: &mut App) -> Rc<Cell<u32>> {
    let ticks = counter();
    let t = ticks.clone();
    app.system::<Tick>(move |_, _| t.set(t.get() + 1));
    ticks
}

type DropLog = Rc<RefCell<Vec<&'static str>>>;

/// Resources that record their drop, by name, into a shared log.
macro_rules! dropped {
    ($($r:ident),*) => {$(
        #[derive(Resource)]
        struct $r(&'static str, DropLog);
        impl Drop for $r {
            fn drop(&mut self) {
                self.1.borrow_mut().push(self.0);
            }
        }
    )*};
}
dropped!(DA, DB, DC);

#[test]
fn tick_sends_tick_and_drains() {
    let mut app = App::new();
    app.init_resource::<Score>();
    app.system::<Tick>(|app, _| app.resource_mut::<Score>().0 += 1);
    let changed = counter();
    let c = changed.clone();
    app.system::<OnChanged<Score>>(move |_, _| c.set(c.get() + 1));
    app.tick();
    assert_eq!(app.resource::<Score>().0, 1);
    assert_eq!(changed.get(), 1);
}

#[test]
fn default_runner_ticks_once_when_idle() {
    let mut app = App::new();
    let ticks = count_ticks(&mut app);
    assert_eq!(app.run(), ExitCode::SUCCESS);
    assert_eq!(ticks.get(), 1);
}

#[test]
fn default_runner_ticks_while_pending() {
    let mut app = App::new();
    // Inserted, so flagged: the first tick's drain hears it.
    app.insert_resource(Score(0));
    // Each write lands after that tick's drain, so it is the next tick's
    // pending work: ticks 1–3 write, tick 4 sees 3 and writes nothing.
    app.system::<OnChanged<Score>>(|app, _| {
        if app.resource::<Score>().0 < 3 {
            app.resource_mut::<Score>().0 += 1;
        }
    });
    let ticks = count_ticks(&mut app);
    let seen = Rc::new(Cell::new(0));
    let s = seen.clone();
    app.system::<Shutdown>(move |app, _| s.set(app.resource::<Score>().0));
    assert_eq!(app.run(), ExitCode::SUCCESS);
    assert_eq!(seen.get(), 3);
    assert_eq!(ticks.get(), 4);
}

#[test]
fn exit_finishes_the_tick_then_returns() {
    let mut app = App::new();
    app.system::<Tick>(|app, _| {
        app.exit(3);
        app.send(Later);
    });
    let later = counter();
    let l = later.clone();
    app.system::<Later>(move |_, _| l.set(l.get() + 1));
    let ticks = count_ticks(&mut app);
    assert_eq!(app.run(), ExitCode::from(3));
    assert_eq!(later.get(), 1);
    assert_eq!(ticks.get(), 1);
}

#[test]
fn exit_is_heard() {
    let mut app = App::new();
    let heard = Rc::new(Cell::new(None));
    let h = heard.clone();
    app.system::<Exit>(move |_, exit| h.set(Some(exit.code)));
    app.exit(7);
    app.flush();
    assert_eq!(heard.get(), Some(7));
    assert_eq!(app.exit_code(), Some(7));
}

#[test]
fn first_exit_wins() {
    let mut app = App::new();
    let heard = counter();
    let h = heard.clone();
    app.system::<Exit>(move |_, _| h.set(h.get() + 1));
    app.exit(2);
    app.exit(5);
    app.flush();
    assert_eq!(app.exit_code(), Some(2));
    assert_eq!(heard.get(), 1);
}

#[test]
fn a_sent_exit_ends_nothing() {
    let mut app = App::new();
    app.system::<Tick>(|app, _| app.send(Exit { code: 4 }));
    app.system::<Exit>(|_, _| {});
    assert_eq!(app.run(), ExitCode::SUCCESS);
}

#[test]
fn custom_runner_is_used() {
    let mut app = App::new();
    let ticks = count_ticks(&mut app);
    app.set_runner(|app| {
        app.tick();
        app.tick();
        ExitCode::from(9)
    });
    assert_eq!(app.run(), ExitCode::from(9));
    assert_eq!(ticks.get(), 2);
}

#[test]
#[should_panic(expected = "runner already set")]
fn second_runner_panics() {
    App::new()
        .set_runner(|_| ExitCode::SUCCESS)
        .set_runner(|_| ExitCode::SUCCESS);
}

#[test]
fn shutdown_runs_with_resources_present() {
    let mut app = App::new();
    app.insert_resource(Score(5));
    let seen = Rc::new(Cell::new(0));
    let s = seen.clone();
    app.system::<Shutdown>(move |app, _| s.set(s.get() + app.resource::<Score>().0));
    assert_eq!(app.run(), ExitCode::SUCCESS);
    assert_eq!(seen.get(), 5);
}

#[test]
fn shutdown_systems_can_send() {
    let mut app = App::new();
    app.system::<Shutdown>(|app, _| app.send(Later));
    let later = counter();
    let l = later.clone();
    app.system::<Later>(move |_, _| l.set(l.get() + 1));
    assert_eq!(app.run(), ExitCode::SUCCESS);
    assert_eq!(later.get(), 1);
}

#[test]
fn exit_from_shutdown_is_ignored() {
    let mut app = App::new();
    app.system::<Tick>(|app, _| app.exit(1));
    app.system::<Shutdown>(|app, _| app.exit(2));
    assert_eq!(app.run(), ExitCode::from(1));
}

#[test]
fn resources_drop_in_reverse_insertion_order() {
    let log = DropLog::default();
    // `DC` takes the lowest slot of the three, so slot order isn't
    // insertion order.
    App::new().insert_resource(DC("warm", log.clone()));
    log.borrow_mut().clear();

    let mut app = App::new();
    app.insert_resource(DA("A", log.clone()));
    app.insert_resource(DB("B", log.clone()));
    app.insert_resource(DC("C", log.clone()));
    assert_eq!(app.run(), ExitCode::SUCCESS);
    assert_eq!(*log.borrow(), ["C", "B", "A"]);
}

#[test]
fn reinsert_keeps_first_drop_place() {
    let log = DropLog::default();
    let mut app = App::new();
    app.insert_resource(DA("A1", log.clone()));
    app.insert_resource(DB("B", log.clone()));
    drop(app.insert_resource(DA("A2", log.clone())));
    assert_eq!(*log.borrow(), ["A1"]);
    assert_eq!(app.run(), ExitCode::SUCCESS);
    assert_eq!(*log.borrow(), ["A1", "B", "A2"]);
}

#[test]
fn plain_drop_uses_the_same_order() {
    let log = DropLog::default();
    let mut app = App::new();
    let shut = counter();
    let s = shut.clone();
    app.system::<Shutdown>(move |_, _| s.set(s.get() + 1));
    app.insert_resource(DA("A", log.clone()));
    app.insert_resource(DB("B", log.clone()));
    drop(app);
    assert_eq!(*log.borrow(), ["B", "A"]);
    assert_eq!(shut.get(), 0);
}

#[test]
fn first_exit_from_shutdown_sets_the_code() {
    let mut app = App::new();
    app.system::<Shutdown>(|app, _| app.exit(2));
    assert_eq!(app.run(), ExitCode::from(2));
}

#[test]
fn exit_overrides_a_runner_that_ignores_it() {
    let mut app = App::new();
    app.set_runner(|app| {
        app.exit(6);
        app.tick();
        ExitCode::SUCCESS
    });
    assert_eq!(app.run(), ExitCode::from(6));
}
