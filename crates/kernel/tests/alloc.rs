//! The steady state allocates nothing: flagging a resource and draining
//! the changed list reuse the list's capacity.

use kernel::{App, Resource};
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
