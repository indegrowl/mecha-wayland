//! Resource queries: several resources at once, shared or exclusive, with
//! the old `app`'s aliasing rules.

use kernel::{App, OnChanged, Res, ResMut, Resource};

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
struct Score(u32);

#[derive(Resource, Debug, PartialEq)]
struct Title(String);

/// Which `OnChanged` systems ran, in order.
#[derive(Resource, Default)]
struct Changed(Vec<&'static str>);

/// Log `name` into [`Changed`] on each `OnChanged<R>`.
fn hear<R: Resource>(app: &mut App, name: &'static str) {
    app.system::<OnChanged<R>>(move |app, _| app.resource_mut::<Changed>().0.push(name));
}

/// Flush and return which `OnChanged` systems ran.
fn changed(app: &mut App) -> &[&'static str] {
    app.flush();
    &app.resource::<Changed>().0
}

/// Never inserted by any test.
#[derive(Resource, Default, Debug)]
struct Never;

#[test]
fn a_query_reads_and_writes_several_resources() {
    let mut app = App::new();
    app.insert_resource(Score(1));
    app.insert_resource(Title("t".into()));
    // Inserts flag; start clean so the query's own effect is visible.
    app.take_resource_changed::<Score>();
    app.take_resource_changed::<Title>();
    {
        let (score, mut title) = app.query::<(Res<Score>, ResMut<Title>)>();
        title.0.push_str(&score.0.to_string());
    }
    assert_eq!(app.resource::<Title>().0, "t1");
    assert!(app.take_resource_changed::<Title>());
    assert!(
        !app.take_resource_changed::<Score>(),
        "a read through Res does not flag"
    );
}

#[test]
fn a_single_resource_element_is_a_query() {
    let mut app = App::new();
    app.insert_resource(Score(4));
    assert_eq!(app.query::<Res<Score>>(), &Score(4));
    app.query::<ResMut<Score>>().0 = 5;
    assert_eq!(app.resource::<Score>(), &Score(5));
}

#[test]
fn a_resource_may_repeat_when_every_occurrence_is_shared() {
    let mut app = App::new();
    app.insert_resource(Score(4));
    app.insert_resource(Title("t".into()));
    let (first, title, second) = app.query::<(Res<Score>, Res<Title>, Res<Score>)>();
    assert_eq!(first, second);
    assert_eq!((first, &*title.0), (&Score(4), "t"));
}

#[test]
fn a_shared_repeat_mixes_with_a_mutable_resource() {
    #[derive(Resource, Default)]
    struct A(u32);
    #[derive(Resource, Default)]
    struct B(u32);

    let mut app = App::new();
    app.init_resource::<Changed>();
    hear::<A>(&mut app, "a");
    hear::<B>(&mut app, "b");
    app.insert_resource(A(7));
    app.init_resource::<B>();
    // Inserts flag; start clean so the query's own effect is visible.
    app.take_resource_changed::<A>();
    {
        let (first, mut b, second) = app.query::<(Res<A>, ResMut<B>, Res<A>)>();
        assert_eq!((first.0, second.0), (7, 7));
        b.0 = first.0 + second.0;
    }
    assert_eq!(app.resource::<B>().0, 14);
    assert_eq!(changed(&mut app), ["b"]);
}

#[test]
#[should_panic(expected = "a query names resource query::Score twice, at least once mutably")]
fn a_resource_shared_and_mutable_panics() {
    let mut app = App::new();
    app.insert_resource(Score(0));
    let _ = app.query::<(ResMut<Score>, Res<Score>)>();
}

#[test]
#[should_panic(expected = "a query names resource query::Score twice, at least once mutably")]
fn a_resource_twice_mutably_panics() {
    let mut app = App::new();
    app.insert_resource(Score(0));
    let _ = app.query::<(ResMut<Score>, ResMut<Score>)>();
}

/// `Never` gets its slot here, after `Score`'s, so it lies past this app's
/// table end: the query takes the table's out-of-range path.
#[test]
#[should_panic(expected = "resource query::Never is not inserted")]
fn a_query_naming_an_absent_resource_panics() {
    let mut app = App::new();
    app.insert_resource(Score(0));
    let _ = app.query::<(Res<Score>, ResMut<Never>)>();
}

#[test]
fn a_six_element_query_compiles_and_flags_only_the_written() {
    #[derive(Resource, Default)]
    struct A(u32);
    #[derive(Resource, Default)]
    struct B(u32);
    #[derive(Resource, Default)]
    struct C(u32);
    #[derive(Resource, Default)]
    struct D(u32);
    #[derive(Resource, Default)]
    struct E(u32);
    #[derive(Resource, Default)]
    struct F(u32);

    let mut app = App::new();
    app.init_resource::<Changed>();
    hear::<A>(&mut app, "a");
    hear::<B>(&mut app, "b");
    hear::<C>(&mut app, "c");
    hear::<D>(&mut app, "d");
    hear::<E>(&mut app, "e");
    hear::<F>(&mut app, "f");
    app.init_resource::<A>()
        .init_resource::<B>()
        .init_resource::<C>()
        .init_resource::<D>()
        .init_resource::<E>()
        .init_resource::<F>();
    {
        let (a, mut b, c, mut d, e, f) =
            app.query::<(Res<A>, ResMut<B>, Res<C>, ResMut<D>, Res<E>, Res<F>)>();
        b.0 = a.0 + c.0 + 1;
        d.0 = e.0 + f.0 + 2;
    }
    assert_eq!((app.resource::<B>().0, app.resource::<D>().0), (1, 2));
    // Init doesn't flag, so the changed list is exactly what the query wrote.
    assert_eq!(changed(&mut app), ["b", "d"]);
}
