use std::hint::black_box;
use std::time::Duration;

use criterion::{criterion_group, criterion_main, Criterion};
use qmlrs::{HeadlessRenderer, QmlEngine};

const COUNTER_WIDTH: u32 = 520;
const COUNTER_HEIGHT: u32 = 600;
const FRAME_BUDGET_120_FPS: std::time::Duration =
    std::time::Duration::from_nanos(1_000_000_000 / 120);

fn engine() -> QmlEngine {
    let mut engine = QmlEngine::new();
    engine.add_import_path("examples/common");
    engine
        .load_file("examples/counter/Main.qml")
        .expect("counter sample loads");
    engine
}

fn scene_benchmark(criterion: &mut Criterion) {
    let mut engine = engine();
    criterion.bench_function("counter/scene", |bencher| {
        bencher.iter(|| black_box(engine.scene_shared()));
    });
}

fn frame_benchmark(criterion: &mut Criterion) {
    let mut engine = engine();
    let scene = engine.scene();
    let mut renderer = match HeadlessRenderer::new(COUNTER_WIDTH, COUNTER_HEIGHT) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping GPU frame benchmark: {error}");
            return;
        }
    };
    eprintln!(
        "120 fps frame budget: {:.3} ms",
        FRAME_BUDGET_120_FPS.as_secs_f64() * 1000.0
    );

    criterion.bench_function("counter/frame", |bencher| {
        bencher.iter(|| {
            renderer
                .render_frame(black_box(&scene))
                .expect("frame renders");
            renderer.synchronize().expect("GPU work completes");
        });
    });

    criterion.bench_function("counter/render+readback", |bencher| {
        bencher.iter(|| {
            let pixels = renderer.render(black_box(&scene)).expect("frame renders");
            black_box(pixels.len());
        });
    });
}

fn scene_and_frame_benchmark(criterion: &mut Criterion) {
    let mut engine = engine();
    let mut renderer = match HeadlessRenderer::new(COUNTER_WIDTH, COUNTER_HEIGHT) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping combined benchmark: {error}");
            return;
        }
    };
    criterion.bench_function("counter/scene+frame", |bencher| {
        bencher.iter(|| {
            engine
                .advance(Duration::from_millis(8))
                .expect("animations advance");
            let scene = engine.scene_shared();
            renderer
                .render_frame(black_box(&scene))
                .expect("frame renders");
            renderer.synchronize().expect("GPU work completes");
        });
    });

    criterion.bench_function("counter/scene+render+readback", |bencher| {
        bencher.iter(|| {
            engine
                .advance(Duration::from_millis(8))
                .expect("animations advance");
            let scene = engine.scene_shared();
            let pixels = renderer.render(black_box(&scene)).expect("frame renders");
            black_box(pixels.len());
        });
    });
}

fn reactive_frame_benchmark(criterion: &mut Criterion) {
    let mut engine = engine();
    let root = engine.root().expect("counter root");
    let mut renderer = match HeadlessRenderer::new(COUNTER_WIDTH, COUNTER_HEIGHT) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping reactive benchmark: {error}");
            return;
        }
    };
    let mut count = 0.0;
    criterion.bench_function("counter/reactive-frame", |bencher| {
        bencher.iter(|| {
            count = (count + 1.0) % 10.0;
            engine
                .set_property(&root, "count", count)
                .expect("counter updates");
            engine
                .advance(Duration::from_millis(8))
                .expect("animations advance");
            let scene = engine.scene_shared();
            renderer
                .render_frame(black_box(&scene))
                .expect("frame renders");
            renderer.synchronize().expect("GPU work completes");
        });
    });
}

criterion_group!(
    name = benches;
    config = Criterion::default().sample_size(30);
    targets = scene_benchmark,
        frame_benchmark,
        scene_and_frame_benchmark,
        reactive_frame_benchmark
);
criterion_main!(benches);
