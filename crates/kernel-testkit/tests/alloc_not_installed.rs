//! No `#[global_allocator]` here on purpose: `count` must refuse rather than
//! report a reassuring 0.

#[test]
#[should_panic(expected = "CountingAlloc is not the global allocator")]
fn count_refuses_without_the_counting_allocator() {
    let _ = kernel_testkit::alloc::count(|| Vec::<u8>::with_capacity(16));
}
