//! Classification only. Fixture construction is outside the timed loop.
use criterion::{criterion_main, BenchmarkId, Criterion};
use screentime_core::{classify, Hwnd, Rect, WindowInfo};
use std::hint::black_box;

fn bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("classify");
    for n in [20, 150] {
        for layout in ["covered", "disjoint"] {
            let windows: Vec<_> = (0..n)
                .map(|i| {
                    let x = if layout == "covered" {
                        0
                    } else {
                        i as i32 * 100
                    };
                    WindowInfo {
                        hwnd: Hwnd(i as u64 + 1),
                        pid: i as u32 + 1,
                        exe_path: format!("C:/Synthetic/app{i}.exe").into(),
                        title: String::new(),
                        rect: Rect {
                            left: x,
                            top: 0,
                            right: x + 100,
                            bottom: 100,
                        },
                        is_minimized: false,
                        is_maximized: false,
                        is_cloaked: false,
                        z_order_index: i,
                    }
                })
                .collect();
            group.bench_with_input(BenchmarkId::new(layout, n), &windows, |b, w| {
                b.iter(|| classify(black_box(w), Some(Hwnd(1)), &[], false))
            });
        }
    }
    group.finish();
}
fn benches() {
    bench(&mut Criterion::default().configure_from_args());
}
criterion_main!(benches);
