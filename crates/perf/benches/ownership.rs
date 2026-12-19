//! Candidate selection costs with synthetic path resolution, excluding Win32 enumeration.
use criterion::{criterion_main, Criterion};
use screentime_probe::frame::{resolve_child, FrameChild};
use std::{hint::black_box, path::PathBuf};

fn benches() {
    let mut c = Criterion::default().configure_from_args();
    let children = [(2, 30), (3, 600), (4, 800), (4, 400), (5, 0), (1, 1000)]
        .map(|(pid, visible_area)| FrameChild { pid, visible_area });
    for (name, available) in [("first", 4), ("retry", 3), ("none", 0)] {
        c.bench_function(&format!("frame/{name}"), |b| {
            b.iter(|| {
                resolve_child(1, black_box(children).to_vec(), |pid| {
                    (pid == black_box(available)).then(|| PathBuf::from("C:/Synthetic/app.exe"))
                })
            })
        });
    }
}
criterion_main!(benches);
