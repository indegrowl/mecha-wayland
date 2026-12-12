//! The steady state allocates nothing: flagging a resource, draining
//! the changed list, and sending and flushing events reuse capacity.

use kernel::{App, Event, OnChanged, Resource};
use kernel_testkit::alloc::{CountingAlloc, count};

#[global_allocator]
static A: CountingAlloc = CountingAlloc;

#[derive(Resource, Default)]
struct Score(u32);

#[derive(Resource, Default)]
struct Seen(u32);

#[test]
fn steady_write_and_drain_allocate_nothing() {
    let mut app = App::new();
    app.init_resource::<Score>().init_resource::<Seen>();
    app.system::<OnChanged<Score>>(|app, _| app.resource_mut::<Seen>().0 += 1);
    // Warm up: the first flag grows the changed list, the drain the queue.
    app.resource_mut::<Score>().0 += 1;
    app.flush();

    let ((), allocs) = count(|| {
        for _ in 0..1000 {
            app.resource_mut::<Score>().0 += 1;
            app.flush();
        }
    });
    assert_eq!(allocs, 0);
    assert_eq!(app.resource::<Seen>().0, 1001);
}

#[derive(Event)]
struct Ping;

#[derive(Event)]
struct Pong(u32);

#[test]
fn steady_send_and_flush_allocate_nothing() {
    let mut app = App::new();
    app.init_resource::<Score>();
    app.system::<Ping>(|app, _| app.resource_mut::<Score>().0 += 1)
        .system::<Ping>(|app, _| app.resource_mut::<Score>().0 += 1)
        .system::<Pong>(|app, pong| app.resource_mut::<Score>().0 += pong.0)
        .system::<Pong>(|app, pong| app.resource_mut::<Score>().0 += pong.0);
    let round = |app: &mut App| {
        app.send(Ping);
        app.send(Pong(1));
        app.send(Ping);
        app.flush();
    };
    // Warm up: the first round grows the buffers and the queue.
    round(&mut app);

    let ((), allocs) = count(|| {
        for _ in 0..1000 {
            round(&mut app);
        }
    });
    assert_eq!(allocs, 0);
    assert_eq!(app.resource::<Score>().0, 1001 * 6);
}

#[test]
fn steady_tick_allocates_nothing() {
    let mut app = App::new();
    app.init_resource::<Score>().init_resource::<Seen>();
    app.system::<kernel::Tick>(|app, _| app.resource_mut::<Score>().0 += 1)
        .system::<OnChanged<Score>>(|app, _| app.resource_mut::<Seen>().0 += 1);
    // Warm up: the first tick grows the buffers, the queue and the list.
    app.tick();

    let ((), allocs) = count(|| {
        for _ in 0..1000 {
            app.tick();
        }
    });
    assert_eq!(allocs, 0);
    assert_eq!(app.resource::<Seen>().0, 1001);
}
