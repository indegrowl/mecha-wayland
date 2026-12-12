use kernel_testkit::alloc::{CountingAlloc, count};

#[global_allocator]
static A: CountingAlloc = CountingAlloc;

#[test]
fn counts_one_allocation() {
    let (v, n) = count(|| Vec::<u8>::with_capacity(16));
    assert_eq!(n, 1);
    drop(v);
}

#[test]
fn counts_zero_when_nothing_allocates() {
    let mut buf = Vec::<u8>::with_capacity(16);
    let ((), n) = count(|| buf.push(1));
    assert_eq!(n, 0);
}

#[test]
fn other_threads_are_not_counted() {
    let (_, n) = count(|| {
        let h = std::thread::spawn(|| (0..100).map(|i| vec![i; 8]).collect::<Vec<_>>().len());
        h.join().unwrap()
    });
    // Spawning and joining allocate a little on this thread; the 100 vecs
    // on the other thread must not show up.
    assert!(n < 100, "counted {n}");
}
