#[cfg(any(feature = "old", feature = "new"))]
mod scenarios {
    use std::hint::black_box;

    use criterion::{BatchSize, Criterion, criterion_group};
    use kernel_bench::{App, R0, R1, R2, READERS, Res, ResMut, evict, insert_all, shuffled};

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

    criterion_group!(benches, app, resource);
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
