#[cfg(any(feature = "old", feature = "new"))]
mod scenarios {
    use std::hint::black_box;

    use criterion::{Criterion, criterion_group};

    fn app(c: &mut Criterion) {
        let mut group = c.benchmark_group("app");
        group.bench_function("new", |b| b.iter(|| black_box(kernel_bench::App::new())));
        group.finish();
    }

    criterion_group!(benches, app);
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
