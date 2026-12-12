//! Systems, the one FIFO queue, `send` and `flush`: dispatch order,
//! changes to the system lists during dispatch, dropped events, nested
//! flushes, slots another `App` gave out, and pending work.

use kernel::{App, Event, OnChanged, Resource, SystemId};

/// What ran, in order.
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

#[derive(Event)]
struct A;

#[derive(Event)]
struct B;

#[derive(Event)]
struct C;

#[derive(Event)]
struct Step(u32);

#[derive(Event)]
struct Other;

/// Registered only in a second `App`, by one test.
#[derive(Event)]
struct Late;

/// Registered in no `App`.
#[derive(Event)]
struct Unheard;

/// A system's id, for another system to remove.
#[derive(Resource)]
struct Victim(SystemId);

#[derive(Resource, Default)]
struct Brightness;

/// Inserted to make a pending check report work.
#[derive(Resource)]
struct Busy;

// ── order ───────────────────────────────────────────────────────────────

#[test]
fn systems_run_in_registration_order() {
    let mut app = app();
    app.add_system::<A>(|app, _| log(app, "1"));
    app.add_system::<A>(|app, _| log(app, "2"));
    app.add_system::<A>(|app, _| log(app, "3"));
    app.send(A);
    assert!(logged(&app).is_empty(), "nothing runs before flush");
    app.flush();
    assert_eq!(logged(&app), ["1", "2", "3"]);
}

#[test]
fn events_dispatch_in_send_order_across_types() {
    let mut app = app();
    app.add_system::<A>(|app, _| log(app, "a"));
    app.add_system::<B>(|app, _| log(app, "b"));
    app.send(A);
    app.send(B);
    app.send(A);
    app.flush();
    assert_eq!(logged(&app), ["a", "b", "a"]);
}

#[test]
fn a_system_sending_its_own_type_goes_to_the_back() {
    let mut app = app();
    app.add_system::<Step>(|app, step| {
        log(app, ["step0", "step1", "step2"][step.0 as usize]);
        if step.0 > 0 {
            app.send(Step(step.0 - 1));
        }
    });
    app.add_system::<Other>(|app, _| log(app, "other"));
    app.send(Step(2));
    app.send(Other);
    app.flush();
    assert_eq!(logged(&app), ["step2", "other", "step1", "step0"]);
}

#[test]
fn each_event_value_reaches_its_systems() {
    let mut app = app();
    app.add_system::<Step>(|app, step| log(app, ["s0", "s1", "s2"][step.0 as usize]));
    app.send(Step(1));
    app.send(Step(0));
    app.send(Step(2));
    app.flush();
    assert_eq!(logged(&app), ["s1", "s0", "s2"]);
}

// ── the system lists during dispatch ────────────────────────────────────

#[test]
fn a_system_added_during_dispatch_runs_in_it() {
    let mut app = app();
    app.add_system::<A>(|app, _| {
        log(app, "first");
        app.add_system::<A>(|app, _| log(app, "added"));
    });
    app.send(A);
    app.flush();
    assert_eq!(logged(&app), ["first", "added"]);
}

#[test]
fn removal_during_dispatch_stops_a_later_system() {
    let mut app = app();
    app.add_system::<A>(|app, _| {
        log(app, "first");
        let victim = app.resource::<Victim>().0;
        app.remove_system(victim);
    });
    let victim = app.add_system::<A>(|app, _| log(app, "victim"));
    app.add_system::<A>(|app, _| log(app, "last"));
    app.insert_resource(Victim(victim));
    app.send(A);
    app.flush();
    assert_eq!(logged(&app), ["first", "last"]);
}

#[test]
fn remove_system_twice_is_a_no_op() {
    let mut app = app();
    let first = app.add_system::<A>(|app, _| log(app, "first"));
    app.add_system::<A>(|app, _| log(app, "second"));
    app.remove_system(first);
    // A second removal must not count down again: the count would reach
    // 0 and `send` would drop the event.
    app.remove_system(first);
    app.send(A);
    app.flush();
    assert_eq!(logged(&app), ["second"]);
}

#[test]
fn removing_an_id_from_another_app_does_not_panic() {
    let mut other = App::new();
    for _ in 0..6 {
        other.add_system::<B>(|_, _| {});
    }
    let past_the_list = other.add_system::<B>(|_, _| {});
    let unknown_type = other.add_system::<Late>(|_, _| {});
    let unknown_change = other.add_system::<OnChanged<Busy>>(|_, _| {});

    let mut app = app();
    app.add_system::<B>(|app, _| log(app, "b"));
    app.remove_system(past_the_list);
    app.remove_system(unknown_type);
    app.remove_system(unknown_change);
    app.send(B);
    app.flush();
    assert_eq!(logged(&app), ["b"]);
}

// ── dropped events ──────────────────────────────────────────────────────

#[test]
fn an_event_with_no_live_systems_is_dropped() {
    let mut app = app();
    app.send(A);
    app.add_system::<A>(|app, _| log(app, "late"));
    app.flush();
    assert!(logged(&app).is_empty(), "sent before any system");

    let mut app = self::app();
    let only = app.add_system::<A>(|app, _| log(app, "removed"));
    app.remove_system(only);
    app.send(A);
    app.add_system::<A>(|app, _| log(app, "late"));
    app.flush();
    assert!(
        logged(&app).is_empty(),
        "sent after every system was removed"
    );
}

#[test]
fn an_event_sent_to_no_app_s_systems_is_dropped() {
    let mut app = app();
    app.send(Unheard);
    assert!(!app.has_pending_work());
    app.flush();
}

// ── flush ───────────────────────────────────────────────────────────────

#[test]
fn nested_flush_runs_each_event_once() {
    let mut app = app();
    app.add_system::<A>(|app, _| {
        log(app, "a");
        app.send(B);
        app.flush();
    });
    app.add_system::<B>(|app, _| log(app, "b"));
    app.add_system::<C>(|app, _| log(app, "c"));
    app.send(A);
    app.send(C);
    app.flush();
    assert_eq!(logged(&app), ["a", "c", "b"]);
    app.flush();
    assert_eq!(logged(&app), ["a", "c", "b"]);
}

#[test]
fn a_slot_past_the_end_is_handled() {
    let mut second = App::new();
    let id = second.add_system::<Late>(|_, _| {});

    let mut app = app();
    app.send(Late);
    assert!(!app.has_pending_work());
    app.flush();
    app.remove_system(id);
}

#[test]
fn system_is_chainable() {
    let mut app = app();
    app.system::<A>(|app, _| log(app, "a"))
        .system::<B>(|app, _| log(app, "b"));
    app.send(B);
    app.send(A);
    app.flush();
    assert_eq!(logged(&app), ["b", "a"]);
}

#[test]
fn plain_functions_are_systems() {
    fn on_a(app: &mut App, _: &A) {
        log(app, "fn");
    }
    let mut app = app();
    app.system(on_a);
    app.send(A);
    app.flush();
    assert_eq!(logged(&app), ["fn"]);
}

// ── OnChanged sent by hand ──────────────────────────────────────────────

#[test]
fn a_hand_sent_on_changed_runs_its_systems() {
    let mut app = app();
    app.add_system::<OnChanged<Brightness>>(|app, _| log(app, "changed"));
    let removed = app.add_system::<OnChanged<Brightness>>(|app, _| log(app, "removed"));
    app.add_system::<OnChanged<Brightness>>(|app, _| log(app, "last"));
    app.remove_system(removed);
    app.remove_system(removed);
    app.send(OnChanged::<Brightness>::new());
    assert!(app.has_pending_work());
    app.flush();
    assert_eq!(logged(&app), ["changed", "last"]);
}

#[test]
fn an_on_changed_with_no_live_systems_is_dropped() {
    let mut app = app();
    app.send(OnChanged::<Brightness>::new());
    assert!(!app.has_pending_work());
    let only = app.add_system::<OnChanged<Brightness>>(|app, _| log(app, "removed"));
    app.remove_system(only);
    app.send(OnChanged::<Brightness>::new());
    assert!(!app.has_pending_work());
    app.flush();
    assert!(logged(&app).is_empty());
}

// ── pending work ────────────────────────────────────────────────────────

#[test]
fn pending_work_tracks_the_queue_and_checks() {
    let mut app = app();
    assert!(!app.has_pending_work());
    app.add_system::<A>(|_, _| {});
    app.send(A);
    assert!(app.has_pending_work(), "a queued event");
    app.flush();
    assert!(!app.has_pending_work());

    app.pending_check(|app| app.has_resource::<Busy>())
        .pending_check(|_| false);
    assert!(!app.has_pending_work());
    app.insert_resource(Busy);
    assert!(app.has_pending_work(), "a check reports work");
}
