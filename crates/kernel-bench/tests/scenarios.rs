//! Each bench scenario's setup and one iteration, checked by the work it
//! does: the [`Count`] its counting systems add. Runs on either side
//! (`--features old` or `--features new`), so both bench the same work.

#![cfg(any(feature = "old", feature = "new"))]

use kernel_bench::{
    App, Bumps, Count, chain_1000, chain_app, interleaved_16x1000, interleaved_app, listened_app,
    one_type_1000, one_type_app, settle, tick, tick_app, untracked_app, write_all_and_settle,
};

/// How much `Count` grows when `iteration` runs once on `app`.
fn count_delta(app: &mut App, iteration: fn(&mut App)) -> u64 {
    let before = app.resource::<Count>().0;
    iteration(app);
    app.resource::<Count>().0 - before
}

#[test]
fn one_type_runs_each_system_on_each_event() {
    for systems in [1, 2, 4, 10] {
        let mut app = one_type_app(systems);
        assert_eq!(
            count_delta(&mut app, one_type_1000),
            1000 * systems as u64,
            "systems_{systems}"
        );
    }
}

#[test]
fn interleaved_runs_every_event() {
    let mut app = interleaved_app();
    assert_eq!(count_delta(&mut app, interleaved_16x1000), 16_000);
}

#[test]
fn chain_runs_a_thousand_events() {
    let mut app = chain_app();
    assert_eq!(count_delta(&mut app, chain_1000), 1000);
}

#[test]
fn an_idle_drain_runs_nothing() {
    let mut app = listened_app();
    assert_eq!(count_delta(&mut app, settle), 0);
}

#[test]
fn draining_all_runs_each_listener_once() {
    let mut app = listened_app();
    assert_eq!(count_delta(&mut app, write_all_and_settle), 64);
}

#[test]
fn untracked_writes_run_nothing() {
    let mut app = untracked_app();
    assert_eq!(count_delta(&mut app, write_all_and_settle), 0);
}

#[test]
fn tick_runs_the_tick_systems_and_one_drain() {
    let mut app = tick_app(10);
    let bumps = app.resource::<Bumps>().0;
    let count = app.resource::<Count>().0;
    for _ in 0..5 {
        tick(&mut app);
    }
    assert_eq!(app.resource::<Bumps>().0 - bumps, 50);
    assert_eq!(app.resource::<Count>().0 - count, 5);
}

#[test]
fn empty_tick_does_nothing_visible() {
    let mut app = tick_app(0);
    assert_eq!(count_delta(&mut app, tick), 0);
}

/// `registry/build` sees the 1000 synthetic resources, each with its
/// `OnChanged` entry. New side only.
#[cfg(feature = "new")]
#[test]
fn registry_holds_the_synthetic_resources() {
    let len = kernel_bench::build_registry();
    assert!(len >= 2000, "only {len} entries");
}
