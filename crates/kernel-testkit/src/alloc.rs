//! Count heap allocations in tests.
//!
//! A test binary opts in by installing [`CountingAlloc`] as its global
//! allocator:
//!
//! ```ignore
//! #[global_allocator]
//! static A: kernel_testkit::alloc::CountingAlloc = kernel_testkit::alloc::CountingAlloc;
//! ```
//!
//! Counts are per thread, so tests running in parallel don't disturb each
//! other.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

/// Set by the first allocation through [`CountingAlloc`].
static INSTALLED: AtomicBool = AtomicBool::new(false);

fn bump() {
    INSTALLED.store(true, Ordering::Relaxed);
    // `try_with`: allocations during thread teardown must not panic.
    let _ = COUNT.try_with(|c| c.set(c.get() + 1));
}

fn current() -> u64 {
    COUNT.try_with(Cell::get).unwrap_or(0)
}

/// The system allocator, counting `alloc`, `alloc_zeroed` and `realloc`
/// calls on the calling thread.
pub struct CountingAlloc;

// SAFETY: every method forwards to `System` with the caller's arguments
// unchanged, so `System`'s guarantees hold; counting touches only a
// const-initialised thread-local that never allocates.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump();
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump();
        // SAFETY: the caller upholds `GlobalAlloc::alloc_zeroed`'s contract.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump();
        // SAFETY: the caller upholds `GlobalAlloc::realloc`'s contract.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller upholds `GlobalAlloc::dealloc`'s contract.
        unsafe { System.dealloc(ptr, layout) }
    }
}

/// Run `f` and return its result with the number of allocations made on this
/// thread while it ran.
///
/// Panics unless the test binary installed [`CountingAlloc`] as its global
/// allocator, so a forgotten `#[global_allocator]` can't pass as zero
/// allocations.
pub fn count<R>(f: impl FnOnce() -> R) -> (R, u64) {
    // Any allocation proves (or disproves) that we are the allocator.
    drop(std::hint::black_box(Box::new(0u8)));
    assert!(
        INSTALLED.load(Ordering::Relaxed),
        "CountingAlloc is not the global allocator: add \
         `#[global_allocator] static A: CountingAlloc = CountingAlloc;` to the test binary"
    );
    let before = current();
    let result = f();
    (result, current() - before)
}
