#![cfg(all(feature = "engine", feature = "renderer"))]

use std::time::{Duration, Instant};

use qmlrs::{HeadlessRenderer, QmlEngine};

const WIDTH: u32 = 520;
const HEIGHT: u32 = 600;
const FRAME_BUDGET: Duration = Duration::from_nanos(1_000_000_000 / 120);

fn engine() -> QmlEngine {
    let mut engine = QmlEngine::new();
    engine.add_import_path("examples/common");
    engine
}

#[test]
#[ignore = "release-mode performance target: cargo test --release --test performance -- --ignored --nocapture"]
fn counter_sustains_120_fps_with_reactive_updates() {
    let mut engine = engine();
    engine
        .load_file("examples/counter/Main.qml")
        .expect("counter loads");
    let root = engine.root().expect("counter root");
    let mut renderer = match HeadlessRenderer::new(WIDTH, HEIGHT) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping performance test: {error}");
            return;
        }
    };

    // Warm up shader compilation, glyph atlases, and caches.
    for count in 0..30 {
        engine.set_property(&root, "count", count % 10).unwrap();
        engine.advance(Duration::from_millis(8)).unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
    }

    let mut frame_times = Vec::with_capacity(240);
    for count in 0..240 {
        let start = Instant::now();
        engine.set_property(&root, "count", count % 10).unwrap();
        engine.advance(Duration::from_millis(8)).unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
        frame_times.push(start.elapsed());
    }
    frame_times.sort_unstable();

    let average = frame_times.iter().sum::<Duration>() / frame_times.len() as u32;
    let p95 = frame_times[frame_times.len() * 95 / 100];
    let worst = *frame_times.last().unwrap();
    eprintln!(
        "counter frame: avg {:.3} ms, p95 {:.3} ms, worst {:.3} ms; p95 headroom {:.0} fps",
        average.as_secs_f64() * 1000.0,
        p95.as_secs_f64() * 1000.0,
        worst.as_secs_f64() * 1000.0,
        1.0 / p95.as_secs_f64(),
    );
    assert!(
        p95 <= FRAME_BUDGET,
        "counter p95 frame time {:?} exceeds the 120 fps budget {:?}",
        p95,
        FRAME_BUDGET
    );
}

fn measure_example_frame_times(
    file: &str,
    width: u32,
    height: u32,
) -> Option<(Duration, Duration, Duration)> {
    let mut engine = engine();
    engine.load_file(file).expect("example loads");
    let mut renderer = match HeadlessRenderer::new(width, height) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping {file}: {error}");
            return None;
        }
    };

    for _ in 0..20 {
        engine.advance(Duration::from_millis(8)).unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
    }

    let mut frame_times = Vec::with_capacity(120);
    for _ in 0..120 {
        let start = Instant::now();
        engine.advance(Duration::from_millis(8)).unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
        frame_times.push(start.elapsed());
    }
    frame_times.sort_unstable();
    let average = frame_times.iter().sum::<Duration>() / frame_times.len() as u32;
    let p95 = frame_times[frame_times.len() * 95 / 100];
    let worst = *frame_times.last().unwrap();
    Some((average, p95, worst))
}

#[test]
#[ignore = "release-mode performance target: cargo test --release --test performance -- --ignored --nocapture"]
fn feature_examples_sustain_120_fps() {
    let examples = [
        ("animations", "examples/animations/Main.qml"),
        ("transforms", "examples/transforms/Main.qml"),
        ("gradients", "examples/gradients/Main.qml"),
        ("shaders", "examples/shaders/Main.qml"),
        ("states", "examples/states/Main.qml"),
        ("jsimport", "examples/jsimport/Main.qml"),
        ("texttransforms", "examples/texttransforms/Main.qml"),
    ];
    let mut measured = 0;
    for (name, file) in examples {
        let Some((average, p95, worst)) = measure_example_frame_times(file, 960, 640) else {
            continue;
        };
        measured += 1;
        eprintln!(
            "{name} frame: avg {:.3} ms, p95 {:.3} ms, worst {:.3} ms",
            average.as_secs_f64() * 1000.0,
            p95.as_secs_f64() * 1000.0,
            worst.as_secs_f64() * 1000.0,
        );
        assert!(
            p95 <= FRAME_BUDGET,
            "{name} p95 frame time {:?} exceeds the 120 fps budget {:?}",
            p95,
            FRAME_BUDGET
        );
    }
    assert!(measured > 0, "no GPU adapter was available");
}
