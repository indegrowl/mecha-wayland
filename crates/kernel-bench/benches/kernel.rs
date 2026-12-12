#[cfg(any(feature = "old", feature = "new"))]
mod scenarios {
    use std::hint::black_box;

    use criterion::{BatchSize, Criterion, criterion_group};
    use kernel_bench::{
        App, R0, R1, R2, READERS, Res, ResMut, chain_1000, chain_app, evict, full_app, insert_all,
        interleaved_16x1000, interleaved_app, listened_app, one_type_1000, one_type_app, settle,
        shuffled, tick_app, untracked_app, write_all_and_settle,
    };

    fn app(c: &mut Criterion) {
        let mut group = c.benchmark_group("app");
        group.bench_function("new", |b| b.iter(|| black_box(App::new())));
        group.finish();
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

    fn event(c: &mut Criterion) {
        let mut group = c.benchmark_group("event");

        for systems in [1, 2, 4, 10] {
            let mut app = one_type_app(systems);
            group.bench_function(format!("one_type_1000/systems_{systems}"), |b| {
                b.iter(|| one_type_1000(black_box(&mut app)))
            });
        }

        let mut app = interleaved_app();
        group.bench_function("interleaved_16x1000", |b| {
            b.iter(|| interleaved_16x1000(black_box(&mut app)))
        });

        let mut app = chain_app();
        group.bench_function("chain_1000", |b| b.iter(|| chain_1000(black_box(&mut app))));

        group.finish();
    }

    fn tick(c: &mut Criterion) {
        let mut group = c.benchmark_group("tick");

        let mut app = tick_app(0);
        group.bench_function("empty", |b| {
            b.iter(|| kernel_bench::tick(black_box(&mut app)))
        });

        let mut app = tick_app(10);
        group.bench_function("systems_10", |b| {
            b.iter(|| kernel_bench::tick(black_box(&mut app)))
        });

        group.finish();
    }

    fn drain(c: &mut Criterion) {
        let mut group = c.benchmark_group("drain");

        let mut app = listened_app();
        group.bench_function("idle_64", |b| b.iter(|| settle(black_box(&mut app))));

        let mut app = listened_app();
        group.bench_function("all_64", |b| {
            b.iter(|| write_all_and_settle(black_box(&mut app)))
        });

        // The same writes with nothing listening: what the changed flags
        // cost on their own.
        let mut app = untracked_app();
        group.bench_function("untracked_64", |b| {
            b.iter(|| write_all_and_settle(black_box(&mut app)))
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

    /// New side only: the old `app` has no registry, so the ratios show
    /// this as missing an old side.
    #[cfg(feature = "new")]
    fn registry(c: &mut Criterion) {
        use kernel_bench::build_registry;

        eprintln!("registry/build: {} entries", build_registry());
        let mut group = c.benchmark_group("registry");
        group.bench_function("build", |b| b.iter(build_registry));
        group.finish();
    }

    #[cfg(not(feature = "new"))]
    criterion_group!(benches, app, resource, event, drain, tick);
    #[cfg(feature = "new")]
    criterion_group!(benches, app, resource, event, drain, call, tick, registry);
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
