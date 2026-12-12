//! `#[call]`: a replaceable function runs its built-in until replaced;
//! `replace` and `current` chain providers; calls are told apart by name,
//! not signature; a provider gets the whole app.

use kernel::{App, Event, Resource, call};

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

/// The items no smaller than the query is long.
#[call]
pub fn rank(app: &mut App, query: &str, items: &[u32]) -> Vec<u32> {
    log(app, "builtin");
    items
        .iter()
        .copied()
        .filter(|&item| item as usize >= query.len())
        .collect()
}

#[call]
fn ping(app: &mut App) {
    log(app, "ping");
}

#[call]
fn pong(app: &mut App) {
    log(app, "pong");
}

/// A caller that knows nothing of replacements.
fn search(app: &mut App) -> Vec<u32> {
    rank(app, "ab", &[1, 2, 3])
}

#[test]
fn unreplaced_runs_the_builtin() {
    let mut app = app();
    assert_eq!(rank(&mut app, "ab", &[1, 2, 3]), [2, 3]);
    assert_eq!(rank(&mut app, "", &[1, 2, 3]), [1, 2, 3]);
    assert_eq!(logged(&app), ["builtin", "builtin"]);
    assert!(
        !app.has_resource::<__call_rank>(),
        "calling inserts nothing"
    );
}

#[test]
fn replace_with_changes_every_caller() {
    let mut app = app();
    assert_eq!(search(&mut app), [2, 3]);
    app.replace::<rank::Call>()
        .with(|_app, query, items| items.iter().rev().copied().take(query.len()).collect());
    assert_eq!(search(&mut app), [3, 2]);
    assert_eq!(rank(&mut app, "a", &[4, 5]), [5]);
    assert_eq!(logged(&app), ["builtin"], "the built-in no longer runs");
}

#[test]
fn current_is_the_builtin_until_replaced() {
    let mut app = app();
    let builtin = app.current::<rank::Call>();
    assert_eq!(builtin.call(&mut app, "ab", &[1, 2, 3]), [2, 3]);
    assert_eq!(logged(&app), ["builtin"]);

    app.replace::<rank::Call>()
        .with(|_app, _query, _items| vec![7]);
    let replaced = app.current::<rank::Call>();
    assert_eq!(replaced.call(&mut app, "ab", &[1, 2, 3]), [7]);
    assert_eq!(
        builtin.call(&mut app, "ab", &[1, 2, 3]),
        [2, 3],
        "a handle keeps what it was taken as"
    );
    assert_eq!(logged(&app), ["builtin", "builtin"]);
}

#[test]
fn chains_stack_in_replace_order() {
    let mut app = app();

    let builtin = app.current::<rank::Call>();
    app.replace::<rank::Call>().with(move |app, query, items| {
        log(app, "A");
        builtin.call(app, query, items)
    });

    let a = app.current::<rank::Call>();
    let before_b = a.clone();
    app.replace::<rank::Call>().with(move |app, query, items| {
        log(app, "B");
        a.call(app, query, items)
    });

    assert_eq!(rank(&mut app, "ab", &[1, 2, 3]), [2, 3]);
    assert_eq!(logged(&app), ["B", "A", "builtin"], "once each");

    app.resource_mut::<Log>().0.clear();
    assert_eq!(before_b.call(&mut app, "ab", &[1, 2, 3]), [2, 3]);
    assert_eq!(logged(&app), ["A", "builtin"], "taken before B");
}

#[test]
fn same_signature_calls_are_separate() {
    let mut app = app();
    app.replace::<ping::Call>().with(|app| log(app, "replaced"));
    ping(&mut app);
    pong(&mut app);
    assert_eq!(logged(&app), ["replaced", "pong"]);
    app.current::<pong::Call>().call(&mut app);
    app.current::<ping::Call>().call(&mut app);
    assert_eq!(logged(&app), ["replaced", "pong", "pong", "replaced"]);
}

/// The least item a provider lets through.
#[derive(Resource)]
struct Floor(u32);

/// How often a provider ran.
#[derive(Resource, Default)]
struct Ranked(u32);

/// Sent by a provider, with how many items it let through.
#[derive(Event)]
struct Kept(usize);

/// The last [`Kept`] its system saw.
#[derive(Resource, Default)]
struct LastKept(usize);

#[test]
fn a_provider_has_full_app() {
    let mut app = app();
    app.insert_resource(Floor(3));
    app.init_resource::<Ranked>();
    app.init_resource::<LastKept>();
    app.system(|app, kept: &Kept| app.resource_mut::<LastKept>().0 = kept.0);

    app.replace::<rank::Call>().with(|app, _query, items| {
        let floor = app.resource::<Floor>().0;
        app.resource_mut::<Ranked>().0 += 1;
        let kept: Vec<u32> = items
            .iter()
            .copied()
            .filter(|&item| item >= floor)
            .collect();
        app.send(Kept(kept.len()));
        kept
    });

    assert_eq!(rank(&mut app, "", &[1, 2, 3, 4]), [3, 4]);
    assert_eq!(app.resource::<Ranked>().0, 1);
    assert_eq!(app.resource::<LastKept>().0, 0, "sent, not yet flushed");
    app.flush();
    assert_eq!(app.resource::<LastKept>().0, 2);
}

#[test]
fn a_provider_may_replace_its_own_call() {
    let mut app = app();
    app.replace::<ping::Call>().with(|app| {
        log(app, "once");
        app.replace::<ping::Call>().with(|app| log(app, "after"));
    });
    ping(&mut app);
    ping(&mut app);
    ping(&mut app);
    assert_eq!(logged(&app), ["once", "after", "after"]);
}

/// A private call over a private type, in a private module: owned and
/// borrowed parameters, a `mut` one, and a caller outside the module.
mod vault {
    use kernel::{App, Data, call};

    #[derive(Data)]
    #[repr(C)]
    pub(crate) struct Secret(pub(crate) u32);

    #[call]
    fn reveal(app: &mut App, mut secret: Secret, scale: &u32) -> u32 {
        super::log(app, "reveal");
        secret.0 *= scale;
        secret.0
    }

    pub(crate) fn open(app: &mut App) -> u32 {
        reveal(app, Secret(21), &2)
    }

    pub(crate) fn double_it(app: &mut App) {
        let builtin = app.current::<reveal::Call>();
        app.replace::<reveal::Call>()
            .with(move |app, secret, scale| 2 * builtin.call(app, secret, scale));
    }
}

#[test]
fn a_private_call_works() {
    let mut app = app();
    assert_eq!(vault::open(&mut app), 42);
    vault::double_it(&mut app);
    assert_eq!(vault::open(&mut app), 84);
    assert_eq!(logged(&app), ["reveal", "reveal"]);
}

/// Sets a lint level from inside its body, where its docs go on too.
#[call]
fn spare(app: &mut App, unused: u32) -> u32 {
    #![allow(unused_variables)]
    //! Counts nothing.
    log(app, "spare");
    7
}

#[test]
fn inner_attributes_in_the_body_work() {
    let mut app = app();
    assert_eq!(spare(&mut app, 1), 7);
    app.replace::<spare::Call>().with(|_app, given| given);
    assert_eq!(spare(&mut app, 1), 1);
    assert_eq!(logged(&app), ["spare"]);
}

/// Two calls of one module, the second named as the first with
/// `_builtin` after: what `#[call]` writes for one must not clash with
/// what it writes for the other.
mod twins {
    use kernel::{App, call};

    #[call]
    pub(crate) fn level(app: &mut App) -> u32 {
        super::log(app, "level");
        1
    }

    #[call]
    pub(crate) fn level_builtin(app: &mut App) -> u32 {
        super::log(app, "level_builtin");
        2
    }
}

#[test]
fn calls_named_alike_are_separate() {
    let mut app = app();
    assert_eq!(twins::level(&mut app), 1);
    assert_eq!(twins::level_builtin(&mut app), 2);
    app.replace::<twins::level::Call>().with(|_app| 10);
    assert_eq!(twins::level(&mut app), 10);
    assert_eq!(twins::level_builtin(&mut app), 2);
    assert_eq!(
        app.current::<twins::level_builtin::Call>().call(&mut app),
        2
    );
    assert_eq!(
        logged(&app),
        ["level", "level_builtin", "level_builtin", "level_builtin"]
    );
}
