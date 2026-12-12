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
pub use app::{App, OnChanged, Res, ResMut, Tick};
#[cfg(all(feature = "new", not(feature = "old")))]
pub use kernel::{App, OnChanged, Res, ResMut, Tick};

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
        #[repr(C)]
        pub struct $r(pub u64);
    )*};
}

/// Declares the event types `$e(pub $t)`, the way each side wants: `impl
/// Signal` on the old `app` (its systems and `signal` are the kernel's
/// events), the derive on the kernel.
#[cfg(all(feature = "old", not(feature = "new")))]
macro_rules! events {
    ($($e:ident($t:ty)),* $(,)?) => {$(
        /// A bench event.
        pub struct $e(pub $t);
        impl app::Signal for $e {}
    )*};
}
#[cfg(all(feature = "new", not(feature = "old")))]
macro_rules! events {
    ($($e:ident($t:ty)),* $(,)?) => {$(
        /// A bench event.
        #[derive(kernel::Event)]
        pub struct $e(pub $t);
    )*};
}

/// Declares the 64 resources `R0`..`R63`, [`insert_all`], [`READERS`],
/// [`write_all`] and [`listen_changed_all`].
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

        /// Writes each of `R0`..`R63` once, flagging all 64 changed.
        pub fn write_all(app: &mut App) {
            $(app.resource_mut::<$r>().0 += 1;)*
        }

        /// Registers one counting `OnChanged<Rn>` system on each of
        /// `R0`..`R63`.
        pub fn listen_changed_all(app: &mut App) {
            $(app.system::<OnChanged<$r>>(count::<OnChanged<$r>>);)*
        }
    };
}

/// Declares the 16 events `Ev0`..`Ev15`, [`send_n`] and [`listen`].
#[cfg(any(feature = "old", feature = "new"))]
macro_rules! sixteen {
    ($($e:ident = $n:literal),* $(,)?) => {
        events!($($e(u64)),*);

        /// Sends `Ev<N>(e)`.
        ///
        /// # Panics
        ///
        /// If `N` is 16 or more.
        #[inline]
        pub fn send_n<const N: usize>(app: &mut App, e: u64) {
            match N {
                $($n => send(app, $e(e)),)*
                _ => panic!("no event Ev{N}"),
            }
        }

        /// Registers `copies` counting systems on `Ev<n>`.
        ///
        /// # Panics
        ///
        /// If `n` is 16 or more.
        pub fn listen(app: &mut App, n: usize, copies: usize) {
            for _ in 0..copies {
                match n {
                    $($n => { app.system::<$e>(count::<$e>); })*
                    _ => panic!("no event Ev{n}"),
                }
            }
        }
    };
}

#[cfg(any(feature = "old", feature = "new"))]
#[rustfmt::skip]
sixteen!(
    Ev0 = 0, Ev1 = 1, Ev2 = 2, Ev3 = 3, Ev4 = 4, Ev5 = 5, Ev6 = 6, Ev7 = 7,
    Ev8 = 8, Ev9 = 9, Ev10 = 10, Ev11 = 11, Ev12 = 12, Ev13 = 13, Ev14 = 14, Ev15 = 15,
);

#[cfg(any(feature = "old", feature = "new"))]
resources!(Count, Bumps);

#[cfg(any(feature = "old", feature = "new"))]
events!(Chain(u32));

/// A counting system: bumps [`Count`], so the dispatch can't be
/// optimised away. A plain `fn`, as the old side's systems must be.
#[cfg(any(feature = "old", feature = "new"))]
fn count<E>(app: &mut App, _: &E) {
    app.resource_mut::<Count>().0 += 1;
}

/// Queues `e` for its systems: `signal` on the old side, `send` on the
/// kernel.
#[cfg(all(feature = "old", not(feature = "new")))]
#[inline]
fn send<E: app::Signal>(app: &mut App, e: E) {
    app.signal(e);
}
#[cfg(all(feature = "new", not(feature = "old")))]
#[inline]
fn send<E: kernel::Event>(app: &mut App, e: E) {
    app.send(e);
}

/// Runs everything queued, then the `OnChanged` drain: `tick` on the old
/// side (its drains are `PostTick` systems), `flush` on the kernel.
#[cfg(all(feature = "old", not(feature = "new")))]
pub fn settle(app: &mut App) {
    app.tick();
}
#[cfg(all(feature = "new", not(feature = "old")))]
pub fn settle(app: &mut App) {
    app.flush();
}

/// Registers the [`Chain`] system: it counts, then sends `Chain(n - 1)`
/// until `n` is 0, so a sent `Chain(n)` dispatches `n + 1` events one
/// after another.
#[cfg(any(feature = "old", feature = "new"))]
pub fn listen_chain(app: &mut App) {
    fn step(app: &mut App, chain: &Chain) {
        count(app, chain);
        if chain.0 > 0 {
            send(app, Chain(chain.0 - 1));
        }
    }
    app.system::<Chain>(step);
}

/// Sends `Chain(n)`.
#[cfg(any(feature = "old", feature = "new"))]
pub fn send_chain(app: &mut App, n: u32) {
    send(app, Chain(n));
}

// ── scenarios ───────────────────────────────────────────────────────────
//
// Each bench's setup and the body of one iteration, so `benches/` times
// exactly what `tests/scenarios.rs` checks.

/// An app holding `R0`..`R63`.
#[cfg(any(feature = "old", feature = "new"))]
pub fn full_app() -> App {
    let mut app = App::new();
    insert_all(&mut app);
    app
}

/// An app holding only [`Count`], for the counting systems.
#[cfg(any(feature = "old", feature = "new"))]
pub fn counting_app() -> App {
    let mut app = App::new();
    app.insert_resource(Count(0));
    app
}

/// `event/one_type_1000/systems_N`: a [`counting_app`] with `systems`
/// counting systems on `Ev0`.
#[cfg(any(feature = "old", feature = "new"))]
pub fn one_type_app(systems: usize) -> App {
    let mut app = counting_app();
    listen(&mut app, 0, systems);
    app
}

/// One `event/one_type_1000` iteration: 1000 `Ev0`s, then settle.
#[cfg(any(feature = "old", feature = "new"))]
#[inline]
pub fn one_type_1000(app: &mut App) {
    for i in 0..1000 {
        send_n::<0>(app, i);
    }
    settle(app);
}

/// `event/interleaved_16x1000`: a [`counting_app`] with one counting
/// system on each of `Ev0`..`Ev15`.
#[cfg(any(feature = "old", feature = "new"))]
pub fn interleaved_app() -> App {
    let mut app = counting_app();
    for n in 0..16 {
        listen(&mut app, n, 1);
    }
    app
}

/// One `event/interleaved_16x1000` iteration: 1000 rounds of `Ev0`..`Ev15`,
/// then settle.
#[cfg(any(feature = "old", feature = "new"))]
#[inline]
pub fn interleaved_16x1000(app: &mut App) {
    for i in 0..1000 {
        send_n::<0>(app, i);
        send_n::<1>(app, i);
        send_n::<2>(app, i);
        send_n::<3>(app, i);
        send_n::<4>(app, i);
        send_n::<5>(app, i);
        send_n::<6>(app, i);
        send_n::<7>(app, i);
        send_n::<8>(app, i);
        send_n::<9>(app, i);
        send_n::<10>(app, i);
        send_n::<11>(app, i);
        send_n::<12>(app, i);
        send_n::<13>(app, i);
        send_n::<14>(app, i);
        send_n::<15>(app, i);
    }
    settle(app);
}

/// `event/chain_1000`: a [`counting_app`] with the [`Chain`] system.
#[cfg(any(feature = "old", feature = "new"))]
pub fn chain_app() -> App {
    let mut app = counting_app();
    listen_chain(&mut app);
    app
}

/// One `event/chain_1000` iteration: `Chain(999)` down to `Chain(0)`, 1000
/// events, each sent by the system of the one before.
#[cfg(any(feature = "old", feature = "new"))]
#[inline]
pub fn chain_1000(app: &mut App) {
    send_chain(app, 999);
    settle(app);
}

/// `drain/idle_64` and `drain/all_64`: a [`full_app`] plus [`Count`], with
/// an `OnChanged` system on each resource, settled once so the inserts'
/// changed flags are gone.
#[cfg(any(feature = "old", feature = "new"))]
pub fn listened_app() -> App {
    let mut app = full_app();
    app.insert_resource(Count(0));
    listen_changed_all(&mut app);
    settle(&mut app);
    app
}

/// `drain/untracked_64`: a [`full_app`] plus [`Count`] with no
/// `OnChanged` systems, settled once so the inserts' changed flags are
/// gone.
#[cfg(any(feature = "old", feature = "new"))]
pub fn untracked_app() -> App {
    let mut app = full_app();
    app.insert_resource(Count(0));
    settle(&mut app);
    app
}

/// One `drain/all_64` or `drain/untracked_64` iteration: write each of
/// `R0`..`R63`, then settle.
#[cfg(any(feature = "old", feature = "new"))]
#[inline]
pub fn write_all_and_settle(app: &mut App) {
    write_all(app);
    settle(app);
}

/// A replaceable call: the letters in `query`, as `u64` since a call's
/// result is shared with plugins (`usize` is not). New side only; the old
/// `app` has no calls.
#[cfg(all(feature = "new", not(feature = "old")))]
#[kernel::call]
pub fn score(_app: &mut App, query: &str) -> u64 {
    query.bytes().filter(u8::is_ascii_alphabetic).count() as u64
}

/// [`score`]'s body as a plain function: the baseline a call is measured
/// against, and the bench's replacement.
#[cfg(all(feature = "new", not(feature = "old")))]
pub fn score_plain(_app: &mut App, query: &str) -> u64 {
    query.bytes().filter(u8::is_ascii_alphabetic).count() as u64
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

/// `tick/empty` and `tick/systems_10`: a [`counting_app`] plus [`Bumps`],
/// with `systems` `Tick` systems each bumping `Bumps`, and one
/// `OnChanged<Bumps>` system counting, so each tick's drain does work.
#[cfg(any(feature = "old", feature = "new"))]
pub fn tick_app(systems: usize) -> App {
    fn bump(app: &mut App, _: &Tick) {
        app.resource_mut::<Bumps>().0 += 1;
    }
    let mut app = counting_app();
    app.insert_resource(Bumps(0));
    for _ in 0..systems {
        app.system::<Tick>(bump);
    }
    app.system::<OnChanged<Bumps>>(count::<OnChanged<Bumps>>);
    // One tick settles the insert's changed flag.
    tick(&mut app);
    app
}

/// One tick: `Tick` (and, on the old side, `PostTick`), then everything
/// they caused and the drain.
#[cfg(any(feature = "old", feature = "new"))]
pub fn tick(app: &mut App) {
    app.tick();
}

/// Declares the 1000 synthetic resources `X0`..`X999`, so
/// `registry/build` sorts and checks a registry of realistic size. New
/// side only: the old `app` has no registry. The names come from
/// `build.rs`.
#[cfg(all(feature = "new", not(feature = "old")))]
macro_rules! registry_1k {
    ($($x:ident),* $(,)?) => {
        /// Synthetic registry entries for `registry/build`.
        pub mod synthetic {
            resources!($($x),*);
        }
    };
}

#[cfg(all(feature = "new", not(feature = "old")))]
include!(concat!(env!("OUT_DIR"), "/registry_1k.rs"));

/// Builds the registry over every export linked in, the 1000 synthetic
/// resources included, and returns how many entries it has.
///
/// # Panics
///
/// If a name is exported twice.
#[cfg(all(feature = "new", not(feature = "old")))]
pub fn build_registry() -> usize {
    use kernel::registry::{EXPORTS, Registry};
    match Registry::build(&EXPORTS) {
        Ok(registry) => registry.len(),
        Err(err) => panic!("{err}"),
    }
}
