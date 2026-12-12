//! The steady state allocates nothing: flagging a resource, draining
//! the changed list, and sending and flushing events reuse capacity.

use kernel::{App, Event, Resource};
use kernel_testkit::alloc::{CountingAlloc, count};

#[global_allocator]
static A: CountingAlloc = CountingAlloc;

#[derive(Resource, Default)]
struct Score(u32);

#[test]
fn steady_flag_and_drain_allocate_nothing() {
    let mut app = App::new();
    app.init_resource::<Score>();
    // Warm up: the first flag grows the changed list.
    app.resource_mut::<Score>().0 += 1;
    app.__drain_resource_changes(|_| {});

    let ((), allocs) = count(|| {
        for _ in 0..1000 {
            app.resource_mut::<Score>().0 += 1;
            let mut seen = 0;
            app.__drain_resource_changes(|_| seen += 1);
            assert_eq!(seen, 1);
        }
    });
    assert_eq!(allocs, 0);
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
