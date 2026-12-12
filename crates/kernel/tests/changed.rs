//! The `OnChanged` drain inside `flush`: once per flush, in flag order,
//! after the queue first empties; writes made after it wait for the next
//! flush.

use kernel::{App, Event, OnChanged, Resource};

/// What ran, in order. Written by systems; nothing listens to it.
#[derive(Resource, Default)]
struct Log(Vec<&'static str>);

fn log(app: &mut App, what: &'static str) {
    app.resource_mut::<Log>().0.push(what);
}

fn logged(app: &App) -> &[&'static str] {
    &app.resource::<Log>().0
}

fn app() -> App {
    let mut app = App::new();
    app.init_resource::<Log>();
    app
}

#[derive(Resource, Default)]
struct A(u32);

#[derive(Resource, Default)]
struct B(u32);

#[derive(Event)]
struct Ping;

#[test]
fn a_write_fires_on_changed_once_per_flush() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    for _ in 0..3 {
        app.resource_mut::<A>().0 += 1;
    }
    app.flush();
    assert_eq!(logged(&app), ["a"]);
    app.flush();
    assert_eq!(logged(&app), ["a"], "nothing changed since");
}

#[test]
fn insert_fires_init_does_not() {
    let mut app = app();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    app.system::<OnChanged<B>>(|app, _| log(app, "b"));
    app.init_resource::<A>();
    app.insert_resource(B(1));
    app.flush();
    assert_eq!(logged(&app), ["b"]);
    app.insert_resource(B(2));
    app.flush();
    assert_eq!(logged(&app), ["b", "b"], "replacing flags too");
}

#[test]
fn take_resource_changed_suppresses_the_drain() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    app.resource_mut::<A>().0 += 1;
    assert!(app.take_resource_changed::<A>());
    assert!(!app.has_pending_work(), "the bit is clear");
    app.flush();
    assert!(logged(&app).is_empty());
    app.resource_mut::<A>().0 += 1;
    app.flush();
    assert_eq!(logged(&app), ["a"], "the next write fires again");
}

#[test]
fn a_system_registered_before_the_resource_exists_hears_it() {
    let mut app = app();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    app.flush();
    app.insert_resource(A(1));
    app.flush();
    assert_eq!(logged(&app), ["a"]);
}

#[test]
fn the_drain_goes_in_flag_order() {
    let mut app = app();
    app.init_resource::<A>().init_resource::<B>();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    app.system::<OnChanged<B>>(|app, _| log(app, "b"));
    app.resource_mut::<B>().0 += 1;
    app.resource_mut::<A>().0 += 1;
    app.resource_mut::<B>().0 += 1;
    app.flush();
    assert_eq!(logged(&app), ["b", "a"]);
}

#[test]
fn the_drain_runs_after_the_queue_empties() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    app.system::<Ping>(|app, _| {
        app.resource_mut::<A>().0 += 1;
        log(app, "ping");
    });
    app.send(Ping);
    app.send(Ping);
    app.flush();
    assert_eq!(logged(&app), ["ping", "ping", "a"]);
}

#[test]
fn a_write_by_an_on_changed_system_waits_for_the_next_flush() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| {
        app.resource_mut::<A>().0 += 1;
        log(app, "a");
    });
    app.resource_mut::<A>().0 += 1;
    for runs in 1..=3 {
        app.flush();
        assert_eq!(logged(&app).len(), runs, "one run per flush");
        assert!(app.has_pending_work(), "the write is listed for the next");
    }
    assert_eq!(app.resource::<A>().0, 4);
}

#[test]
fn events_queued_by_on_changed_systems_run_in_the_same_flush() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| {
        log(app, "a");
        app.send(Ping);
    });
    app.system::<Ping>(|app, _| log(app, "ping"));
    app.resource_mut::<A>().0 += 1;
    app.flush();
    assert_eq!(logged(&app), ["a", "ping"]);
    assert!(!app.has_pending_work());
}

#[test]
fn sending_on_changed_by_hand_runs_its_systems() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    let removed = app.add_system::<OnChanged<A>>(|app, _| log(app, "removed"));
    app.remove_system(removed);
    app.send(OnChanged::<A>::new());
    app.flush();
    assert_eq!(logged(&app), ["a"], "no write, so no drained one");
    app.resource_mut::<A>().0 += 1;
    app.send(OnChanged::<A>::new());
    app.flush();
    assert_eq!(
        logged(&app),
        ["a", "a", "a"],
        "the sent one and the drained one"
    );
}

#[test]
fn a_change_without_listeners_is_not_pending() {
    let mut app = app();
    app.init_resource::<A>();
    app.resource_mut::<A>().0 += 1;
    assert!(!app.has_pending_work());
    let id = app.add_system::<OnChanged<A>>(|app, _| log(app, "a"));
    assert!(app.has_pending_work(), "a listener makes it pending");
    app.remove_system(id);
    assert!(!app.has_pending_work(), "a removed listener does not count");
    app.flush();
    let id = app.add_system::<OnChanged<A>>(|app, _| log(app, "a"));
    assert!(!app.has_pending_work(), "the flush unlisted it, no event");
    app.flush();
    assert!(logged(&app).is_empty());
    app.remove_system(id);
}

#[test]
fn a_flush_inside_an_on_changed_system_does_not_loop() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| {
        app.resource_mut::<A>().0 += 1;
        log(app, "a");
        app.flush();
    });
    app.resource_mut::<A>().0 += 1;
    for runs in 1..=3 {
        app.flush();
        assert_eq!(logged(&app).len(), runs, "one run per outer flush");
    }
    assert_eq!(app.resource::<A>().0, 4);
}

#[test]
fn a_write_before_a_nested_flush_drains_in_the_outer_flush() {
    let mut app = app();
    app.init_resource::<A>();
    app.system::<OnChanged<A>>(|app, _| log(app, "a"));
    app.system::<Ping>(|app, _| {
        app.resource_mut::<A>().0 += 1;
        app.flush();
        log(app, "ping");
    });
    app.send(Ping);
    app.flush();
    assert_eq!(
        logged(&app),
        ["ping", "a"],
        "drained once, after the nested flush returns"
    );
    assert!(!app.has_pending_work());
}
