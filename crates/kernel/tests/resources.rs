//! Resources: insert and init, single access, the write guard and its
//! changed bit, and slots another `App` gave out.

use kernel::{App, Resource};

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
struct Score(u32);

/// Not `Default`: must be inserted by value.
#[derive(Resource, Debug, PartialEq)]
struct Title(String);

/// Never inserted by any test.
#[derive(Resource, Default, Debug)]
struct Never;

// ── insert, init, single access ─────────────────────────────────────────

#[test]
fn insert_returns_none_then_the_old_value() {
    let mut app = App::new();
    assert_eq!(app.insert_resource(Score(1)), None);
    assert_eq!(app.resource::<Score>(), &Score(1));
    assert_eq!(app.insert_resource(Score(2)), Some(Score(1)));
    assert_eq!(app.resource::<Score>(), &Score(2));
}

#[test]
fn a_non_default_resource_is_inserted_by_value() {
    let mut app = App::new();
    app.insert_resource(Title("hi".into()));
    assert_eq!(app.resource::<Title>().0, "hi");
}

#[test]
fn init_inserts_default_once_and_keeps_an_existing_value() {
    let mut app = App::new();
    assert!(!app.has_resource::<Score>());
    app.init_resource::<Score>();
    assert!(app.has_resource::<Score>());
    assert_eq!(app.resource::<Score>(), &Score(0));
    app.resource_mut::<Score>().0 = 5;
    app.init_resource::<Score>();
    assert_eq!(
        app.resource::<Score>(),
        &Score(5),
        "init is a no-op when present"
    );
    app.insert_resource(Score(7));
    app.init_resource::<Score>();
    assert_eq!(app.resource::<Score>(), &Score(7));
}

#[test]
#[should_panic(expected = "not inserted")]
fn reading_an_absent_resource_panics() {
    let app = App::new();
    let _ = app.resource::<Never>();
}

#[test]
#[should_panic(expected = "not inserted")]
fn writing_an_absent_resource_panics() {
    let mut app = App::new();
    let _ = app.resource_mut::<Never>();
}

#[test]
fn the_guard_flags_on_the_first_deref_mut_only() {
    let mut app = App::new();
    app.init_resource::<Score>();
    assert!(!app.take_resource_changed::<Score>(), "init does not flag");
    {
        let guard = app.resource_mut::<Score>();
        let _ = guard.0;
    }
    assert!(
        !app.take_resource_changed::<Score>(),
        "a read does not flag"
    );
    {
        let mut guard = app.resource_mut::<Score>();
        guard.0 = 1;
        guard.0 = 2;
    }
    assert!(app.take_resource_changed::<Score>());
    assert!(!app.take_resource_changed::<Score>(), "take clears");
}

#[test]
fn insert_flags_and_a_replace_flags_again() {
    let mut app = App::new();
    app.insert_resource(Score(1));
    assert!(app.take_resource_changed::<Score>());
    app.insert_resource(Score(2));
    assert!(app.take_resource_changed::<Score>());
}

#[test]
fn set_if_neq_flags_only_on_a_difference() {
    let mut app = App::new();
    app.insert_resource(Score(1));
    app.take_resource_changed::<Score>();
    assert!(!app.resource_mut::<Score>().set_if_neq(Score(1)));
    assert!(!app.take_resource_changed::<Score>());
    assert!(app.resource_mut::<Score>().set_if_neq(Score(2)));
    assert!(app.take_resource_changed::<Score>());
    assert_eq!(app.resource::<Score>(), &Score(2));
}

// ── slots across apps and types ─────────────────────────────────────────

#[test]
fn a_slot_past_the_end_or_in_a_hole_reads_as_absent() {
    #[derive(Resource)]
    struct Late(u8);
    #[derive(Resource)]
    struct Early(u8);
    let mut other = App::new();
    other.insert_resource(Late(1)); // Late's slot exists in the process
    let mut app = App::new();
    app.insert_resource(Early(1));
    assert!(!app.has_resource::<Late>());
    assert_eq!(app.resource::<Early>().0, 1);
    assert!(
        std::panic::catch_unwind(|| App::new().resource::<Late>().0)
            .unwrap_err()
            .downcast_ref::<String>()
            .unwrap()
            .contains("is not inserted")
    );
}

#[test]
fn two_apps_hold_separate_values() {
    let mut one = App::new();
    let mut two = App::new();
    one.insert_resource(Score(1));
    two.insert_resource(Score(2));
    assert_eq!(one.resource::<Score>(), &Score(1));
    assert_eq!(two.resource::<Score>(), &Score(2));
}

#[test]
fn generic_instances_are_separate_resources() {
    #[derive(Resource, Debug, PartialEq)]
    #[native]
    struct G<T: 'static>(T);
    let mut app = App::new();
    app.insert_resource(G(1u8));
    app.insert_resource(G(2u16));
    assert_eq!(app.resource::<G<u8>>(), &G(1));
    assert_eq!(app.resource::<G<u16>>(), &G(2));
}
