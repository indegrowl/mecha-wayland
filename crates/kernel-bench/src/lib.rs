//! The same bench scenarios against the old `app` (feature `old`) and the
//! new `kernel` (feature `new`).
//!
//! `just bench-comet` builds both sides, runs them back to back on the
//! Comet and prints new/old ratios. Scenarios use only what this crate
//! exports, so one bench source serves both sides; where the two APIs
//! differ, the difference goes in a small per-side helper here, never in
//! `benches/`. The `old` side is deleted once the kernel has proven itself.
//!
//! With neither feature the library is empty, so workspace-wide commands
//! (`cargo test --workspace`, the pre-commit hook) still build; the bench
//! binary then refuses to run.

#[cfg(all(feature = "old", feature = "new"))]
compile_error!("kernel-bench: enable exactly one of the `old` and `new` features");

#[cfg(all(feature = "old", not(feature = "new")))]
pub use app::{App, Res, ResMut};
#[cfg(all(feature = "new", not(feature = "old")))]
pub use kernel::{App, Res, ResMut};

/// Declares the resource types `$r(pub u64)`, the way each side wants:
/// `impl Resource` on the old `app`, the derive on the kernel.
#[cfg(all(feature = "old", not(feature = "new")))]
macro_rules! resources {
    ($($r:ident),* $(,)?) => {$(
        /// A bench resource.
        pub struct $r(pub u64);
        impl app::Resource for $r {}
    )*};
}
#[cfg(all(feature = "new", not(feature = "old")))]
macro_rules! resources {
    ($($r:ident),* $(,)?) => {$(
        /// A bench resource.
        #[derive(kernel::Resource)]
        pub struct $r(pub u64);
    )*};
}

/// Declares the 64 resources `R0`..`R63`, [`insert_all`] and [`READERS`].
#[cfg(any(feature = "old", feature = "new"))]
macro_rules! sixty_four {
    ($($r:ident = $n:literal),* $(,)?) => {
        resources!($($r),*);

        /// Inserts `R0(0)`..`R63(63)` into `app`.
        pub fn insert_all(app: &mut App) {
            $(app.insert_resource($r($n));)*
        }

        /// One reader per resource: `READERS[n]` returns `Rn`'s value.
        pub const READERS: [fn(&App) -> u64; 64] = [$(|app: &App| app.resource::<$r>().0),*];
    };
}

#[cfg(any(feature = "old", feature = "new"))]
#[rustfmt::skip]
sixty_four!(
    R0 = 0, R1 = 1, R2 = 2, R3 = 3, R4 = 4, R5 = 5, R6 = 6, R7 = 7,
    R8 = 8, R9 = 9, R10 = 10, R11 = 11, R12 = 12, R13 = 13, R14 = 14, R15 = 15,
    R16 = 16, R17 = 17, R18 = 18, R19 = 19, R20 = 20, R21 = 21, R22 = 22, R23 = 23,
    R24 = 24, R25 = 25, R26 = 26, R27 = 27, R28 = 28, R29 = 29, R30 = 30, R31 = 31,
    R32 = 32, R33 = 33, R34 = 34, R35 = 35, R36 = 36, R37 = 37, R38 = 38, R39 = 39,
    R40 = 40, R41 = 41, R42 = 42, R43 = 43, R44 = 44, R45 = 45, R46 = 46, R47 = 47,
    R48 = 48, R49 = 49, R50 = 50, R51 = 51, R52 = 52, R53 = 53, R54 = 54, R55 = 55,
    R56 = 56, R57 = 57, R58 = 58, R59 = 59, R60 = 60, R61 = 61, R62 = 62, R63 = 63,
);

/// A permutation of `0..n`, the same for the same `seed` on every run and
/// both sides: Fisher-Yates driven by xorshift64.
#[cfg(any(feature = "old", feature = "new"))]
pub fn shuffled(n: usize, seed: u64) -> Vec<usize> {
    // xorshift64 sticks at zero, so mix the seed into a nonzero state.
    let mut state = (seed ^ 0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        let j = (next() % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// Size of the buffer [`evict`] writes: well past the Comet's 512 KiB L2.
#[cfg(any(feature = "old", feature = "new"))]
const EVICT_BYTES: usize = 8 << 20;

/// Writes an 8 MiB buffer, pushing the resources out of the CPU caches.
#[cfg(any(feature = "old", feature = "new"))]
pub fn evict() {
    use std::cell::{Cell, RefCell};
    thread_local! {
        static BUF: RefCell<Vec<u8>> = RefCell::new(vec![0; EVICT_BYTES]);
        static FILL: Cell<u8> = const { Cell::new(0) };
    }
    // A new byte each call, so no write is a no-op.
    let fill = FILL.with(|f| {
        let v = f.get().wrapping_add(1);
        f.set(v);
        v
    });
    BUF.with_borrow_mut(|buf| {
        buf.fill(fill);
        std::hint::black_box(buf.as_slice());
    });
}
