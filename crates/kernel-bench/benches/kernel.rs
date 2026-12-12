use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};

fn app(c: &mut Criterion) {
    let mut group = c.benchmark_group("app");
    group.bench_function("new", |b| b.iter(|| black_box(kernel_bench::App::new())));
    group.finish();
}

criterion_group!(benches, app);
criterion_main!(benches);
