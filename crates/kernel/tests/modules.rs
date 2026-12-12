//! Modules install at once, in add order, and each type only once.

use kernel::{App, Module, Resource};

#[derive(Resource)]
struct Score(u32);

#[derive(Resource, Default)]
struct Log(Vec<&'static str>);

fn log(app: &mut App, name: &'static str) {
    app.init_resource::<Log>();
    app.resource_mut::<Log>().0.push(name);
}

struct Scorer;
impl Module for Scorer {
    fn install(self, app: &mut App) {
        app.insert_resource(Score(1));
    }
}

struct A;
impl Module for A {
    fn install(self, app: &mut App) {
        log(app, "A");
    }
}

struct B;
impl Module for B {
    fn install(self, app: &mut App) {
        log(app, "B");
    }
}

struct Outer;
impl Module for Outer {
    fn install(self, app: &mut App) {
        app.add_module(A);
        log(app, "Outer");
    }
}

struct Recursive;
impl Module for Recursive {
    fn install(self, app: &mut App) {
        app.add_module(Recursive);
    }
}

#[test]
fn install_runs_at_once() {
    let mut app = App::new();
    app.add_module(Scorer);
    assert_eq!(app.resource::<Score>().0, 1);
}

#[test]
fn modules_install_in_add_order() {
    let mut app = App::new();
    app.add_module(A).add_module(B);
    assert_eq!(app.resource::<Log>().0, ["A", "B"]);
}

#[test]
#[should_panic(expected = "installed twice")]
fn same_type_twice_panics() {
    App::new().add_module(A).add_module(A);
}

#[test]
fn nested_install_of_other_type_works() {
    let mut app = App::new();
    app.add_module(Outer);
    assert_eq!(app.resource::<Log>().0, ["A", "Outer"]);
}

#[test]
#[should_panic(expected = "installed twice")]
fn nested_install_of_same_type_panics() {
    App::new().add_module(Recursive);
}
