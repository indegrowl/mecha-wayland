#[cfg(any(feature = "old", feature = "new"))]
mod scenarios {
    use std::hint::black_box;

    use criterion::{BatchSize, Criterion, criterion_group};
    use kernel_bench::{
        App, Count, R0, R1, R2, READERS, Res, ResMut, evict, insert_all, listen, listen_chain,
        listen_changed_all, send_chain, send_n, settle, shuffled, write_all,
    };

    fn app(c: &mut Criterion) {
        let mut group = c.benchmark_group("app");
        group.bench_function("new", |b| b.iter(|| black_box(App::new())));
        group.finish();
    }

    /// An app holding `R0`..`R63`.
    fn full_app() -> App {
        let mut app = App::new();
        insert_all(&mut app);
        app
    }

    fn resource(c: &mut Criterion) {
        let mut group = c.benchmark_group("resource");

        // `black_box(&app)` each time round, so the lookup can't be hoisted
        // out of the loop.
        let app = full_app();
        group.bench_function("read_same", |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for _ in 0..1000 {
                    sum = sum.wrapping_add(black_box(&app).resource::<R0>().0);
                }
                sum
            })
        });

        let mut app = full_app();
        group.bench_function("write_same", |b| {
            b.iter(|| {
                for _ in 0..1000 {
                    black_box(&mut app).resource_mut::<R0>().0 += 1;
                }
            })
        });

        group.bench_function("insert_64", |b| {
            b.iter_batched(
                App::new,
                |mut app| {
                    insert_all(&mut app);
                    app
                },
                BatchSize::SmallInput,
            )
        });

        let app = full_app();
        let order: Vec<usize> = shuffled(1024, 1).into_iter().map(|i| i % 64).collect();
        group.bench_function("read_scattered", |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for &i in &order {
                    sum = sum.wrapping_add(READERS[i](black_box(&app)));
                }
                sum
            })
        });

        let order = shuffled(64, 1);
        group.bench_function("read_scattered_cold", |b| {
            b.iter_batched(
                evict,
                |()| {
                    let mut sum = 0u64;
                    for &i in &order {
                        sum = sum.wrapping_add(READERS[i](black_box(&app)));
                    }
                    sum
                },
                BatchSize::PerIteration,
            )
        });

        let mut app = full_app();
        group.bench_function("query3", |b| {
            b.iter(|| {
                for _ in 0..1000 {
                    let (r0, mut r1, r2) =
                        black_box(&mut app).query::<(Res<R0>, ResMut<R1>, Res<R2>)>();
                    r1.0 = r1.0.wrapping_add(r0.0 + r2.0);
                }
            })
        });

        group.finish();
    }

    /// An app holding only [`Count`], for the counting systems.
    fn counting_app() -> App {
        let mut app = App::new();
        app.insert_resource(Count(0));
        app
    }

    fn event(c: &mut Criterion) {
        let mut group = c.benchmark_group("event");

        for systems in [1, 2, 4, 10] {
            let mut app = counting_app();
            listen(&mut app, 0, systems);
            group.bench_function(format!("one_type_1000/systems_{systems}"), |b| {
                b.iter(|| {
                    let app = black_box(&mut app);
                    for i in 0..1000 {
                        send_n::<0>(app, i);
                    }
                    settle(app);
                })
            });
        }

        let mut app = counting_app();
        for n in 0..16 {
            listen(&mut app, n, 1);
        }
        group.bench_function("interleaved_16x1000", |b| {
            b.iter(|| {
                let app = black_box(&mut app);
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
            })
        });

        // `Chain(999)` down to `Chain(0)`: 1000 events, each sent by the
        // system of the one before.
        let mut app = counting_app();
        listen_chain(&mut app);
        group.bench_function("chain_1000", |b| {
            b.iter(|| {
                let app = black_box(&mut app);
                send_chain(app, 999);
                settle(app);
            })
        });

        group.finish();
    }

    /// [`full_app`] with an `OnChanged` system on each resource, settled
    /// once so the inserts' changed flags are gone.
    fn listened_app() -> App {
        let mut app = full_app();
        app.insert_resource(Count(0));
        listen_changed_all(&mut app);
        settle(&mut app);
        app
    }

    fn drain(c: &mut Criterion) {
        let mut group = c.benchmark_group("drain");

        let mut app = listened_app();
        group.bench_function("idle_64", |b| b.iter(|| settle(black_box(&mut app))));

        let mut app = listened_app();
        group.bench_function("all_64", |b| {
            b.iter(|| {
                let app = black_box(&mut app);
                write_all(app);
                settle(app);
            })
        });

        group.finish();
    }

    /// New side only: the old `app` has no calls, so the ratios show
    /// these as missing an old side.
    #[cfg(feature = "new")]
    fn call(c: &mut Criterion) {
        use kernel_bench::{score, score_plain};

        let mut group = c.benchmark_group("call");

        let mut app = App::new();
        group.bench_function("builtin", |b| {
            b.iter(|| {
                let mut sum = 0;
                for _ in 0..1000 {
                    sum += score(black_box(&mut app), black_box("a query"));
                }
                sum
            })
        });

        let mut app = App::new();
        app.replace::<score::Call>().with(score_plain);
        group.bench_function("replaced", |b| {
            b.iter(|| {
                let mut sum = 0;
                for _ in 0..1000 {
                    sum += score(black_box(&mut app), black_box("a query"));
                }
                sum
            })
        });

        let mut app = App::new();
        group.bench_function("plain_fn", |b| {
            b.iter(|| {
                let mut sum = 0;
                for _ in 0..1000 {
                    sum += score_plain(black_box(&mut app), black_box("a query"));
                }
                sum
            })
        });

        group.finish();
    }

    #[cfg(not(feature = "new"))]
    criterion_group!(benches, app, resource, event, drain);
    #[cfg(feature = "new")]
    criterion_group!(benches, app, resource, event, drain, call);
}

#[cfg(any(feature = "old", feature = "new"))]
fn main() {
    // What `criterion_main!` expands to: its `main` would be private inside
    // the gated module.
    scenarios::benches();
    criterion::Criterion::default()
        .configure_from_args()
        .final_summary();
}

#[cfg(not(any(feature = "old", feature = "new")))]
fn main() {
    eprintln!("kernel-bench: enable exactly one of the `old` and `new` features");
    std::process::exit(2);
}
