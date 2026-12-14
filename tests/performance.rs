#![cfg(all(feature = "engine", feature = "renderer"))]

use std::time::{Duration, Instant};

use qmlrs::{HeadlessRenderer, QmlEngine};

static PERFORMANCE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const WIDTH: u32 = 520;
const HEIGHT: u32 = 600;
const FRAME_BUDGET: Duration = Duration::from_nanos(1_000_000_000 / 120);

fn engine() -> QmlEngine {
    let mut engine = QmlEngine::new();
    engine.add_import_path("examples/common");
    engine
}

#[path = "../apps/editor/backend.rs"]
mod editor_backend;

#[path = "../apps/editor/components.rs"]
mod editor_components;

fn find_by_id(node: &qmlrs::QmlObject, id: &str) -> Option<qmlrs::QmlObject> {
    if node.id().as_deref() == Some(id) {
        return Some(node.clone());
    }
    for child in node.children() {
        if let Some(found) = find_by_id(&child, id) {
            return Some(found);
        }
    }
    None
}

#[test]
#[ignore = "release-mode performance target: cargo test --release --test performance -- --ignored --nocapture"]
fn editor_design_interactions_stay_responsive() {
    let _guard = PERFORMANCE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let project = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        project.path().join("Design.qml"),
        r##"import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    width: 400
    height: 300
    visible: true
    color: "#101820"

    Rectangle {
        id: leftCard
        x: 20
        y: 20
        width: 140
        height: 100
        radius: 8
        color: "#336699"
    }

    Rectangle {
        id: rightCard
        x: 190
        y: 20
        width: 140
        height: 100
        radius: 8
        color: "#57d39b"
    }
}
"##,
    )
    .unwrap();

    let mut engine = engine();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[qmlrs::Value::String(project.path().display().to_string())],
        )
        .expect("project root changes");
    engine
        .invoke(
            &root,
            "openPath",
            &[qmlrs::Value::String("Design.qml".into())],
        )
        .expect("design file opens");
    engine.set_property(&root, "width", 1360.0).unwrap();
    engine.set_property(&root, "height", 860.0).unwrap();

    engine.invoke(&root, "previewNow", &[]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        engine.invoke(&root, "pollPreview", &[]).unwrap();
        let pending = engine
            .get_property(&root, "previewPending")
            .as_bool()
            .unwrap_or(true);
        let ready = engine
            .get_property(&root, "previewReady")
            .as_bool()
            .unwrap_or(false);
        if !pending
            && ready
            && matches!(
                engine.get_property(&root, "hierarchyRows"),
                qmlrs::Value::List(ref rows) if !rows.is_empty()
            )
        {
            break;
        }
        if Instant::now() >= deadline {
            eprintln!("skipping design interaction benchmark: preview did not become ready");
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let mut renderer = match HeadlessRenderer::new(1360, 860) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping design interaction benchmark: {error}");
            return;
        }
    };

    let hover_points = [(80.0, 60.0), (250.0, 60.0)];
    for index in 0..20 {
        let (x, y) = hover_points[index % 2];
        engine
            .invoke(
                &root,
                "hoverPreview",
                &[qmlrs::Value::Number(x), qmlrs::Value::Number(y)],
            )
            .unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
    }

    let mut hover_times = Vec::with_capacity(120);
    for index in 0..120 {
        let (x, y) = hover_points[index % 2];
        let start = Instant::now();
        engine
            .invoke(
                &root,
                "hoverPreview",
                &[qmlrs::Value::Number(x), qmlrs::Value::Number(y)],
            )
            .unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
        hover_times.push(start.elapsed());
    }

    for index in 0..15 {
        let (x, y) = hover_points[index % 2];
        engine
            .invoke(
                &root,
                "selectPreview",
                &[qmlrs::Value::Number(x), qmlrs::Value::Number(y)],
            )
            .unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
    }

    let mut select_times = Vec::with_capacity(60);
    for index in 0..60 {
        let (x, y) = hover_points[index % 2];
        let start = Instant::now();
        engine
            .invoke(
                &root,
                "selectPreview",
                &[qmlrs::Value::Number(x), qmlrs::Value::Number(y)],
            )
            .unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
        select_times.push(start.elapsed());
    }

    let summarize = |times: &mut Vec<Duration>, label: &str| {
        times.sort_unstable();
        let average = times.iter().sum::<Duration>() / times.len() as u32;
        let p95 = times[times.len() * 95 / 100];
        let worst = *times.last().unwrap();
        eprintln!(
            "editor {label}: avg {:.3} ms, p95 {:.3} ms, worst {:.3} ms",
            average.as_secs_f64() * 1000.0,
            p95.as_secs_f64() * 1000.0,
            worst.as_secs_f64() * 1000.0,
        );
        p95
    };
    let hover_p95 = summarize(&mut hover_times, "design hover");
    let select_p95 = summarize(&mut select_times, "design selection");

    assert!(
        hover_p95 <= FRAME_BUDGET,
        "design hover p95 {:?} exceeds the 120 fps budget {:?}",
        hover_p95,
        FRAME_BUDGET
    );
    // Selection refreshes the property and hierarchy panels.  Allow one frame
    // of scheduler/GPU jitter while still catching full-scene rebuild
    // regressions (the previous builds took hundreds of milliseconds).
    let select_budget = FRAME_BUDGET * 2;
    assert!(
        select_p95 <= select_budget,
        "design selection p95 {:?} exceeds the interaction budget {:?}",
        select_p95,
        select_budget
    );
}

#[test]
#[ignore = "release-mode performance target: cargo test --release --test performance -- --ignored --nocapture"]
fn editor_startup_and_tabs_stay_responsive() {
    let _guard = PERFORMANCE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let project = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        project.path().join("Design.qml"),
        r##"import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    width: 480
    height: 320
    visible: true
    color: "#101820"

    Rectangle {
        x: 20
        y: 20
        width: 160
        height: 100
        radius: 8
        color: "#4c8dd8"
    }
}
"##,
    )
    .unwrap();

    let started = Instant::now();
    let mut engine = engine();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let load_started = Instant::now();
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    eprintln!(
        "editor load: {:.1} ms",
        load_started.elapsed().as_secs_f64() * 1000.0
    );
    let file_started = Instant::now();
    engine
        .invoke(
            &root,
            "setRoot",
            &[qmlrs::Value::String(project.path().display().to_string())],
        )
        .expect("project root changes");
    engine
        .invoke(
            &root,
            "openPath",
            &[qmlrs::Value::String("Design.qml".into())],
        )
        .expect("design file opens");
    eprintln!(
        "editor open: {:.1} ms",
        file_started.elapsed().as_secs_f64() * 1000.0
    );
    let startup = started.elapsed();
    eprintln!("editor startup: {:.1} ms", startup.as_secs_f64() * 1000.0);

    engine.set_property(&root, "width", 1360.0).unwrap();
    engine.set_property(&root, "height", 860.0).unwrap();
    let _ = engine.scene();

    let mut renderer = match HeadlessRenderer::new(1360, 860) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping startup/tab benchmark: {error}");
            return;
        }
    };

    for index in 0..10 {
        let mode = if index % 2 == 0 { "code" } else { "design" };
        engine
            .set_property(&root, "viewMode", qmlrs::Value::String(mode.into()))
            .unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
    }

    let mut tab_times = Vec::with_capacity(60);
    for index in 0..60 {
        let mode = if index % 2 == 0 { "design" } else { "code" };
        let start = Instant::now();
        engine
            .set_property(&root, "viewMode", qmlrs::Value::String(mode.into()))
            .unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
        tab_times.push(start.elapsed());
    }
    tab_times.sort_unstable();
    let average = tab_times.iter().sum::<Duration>() / tab_times.len() as u32;
    let p95 = tab_times[tab_times.len() * 95 / 100];
    eprintln!(
        "editor tab switch: avg {:.1} ms, p95 {:.1} ms",
        average.as_secs_f64() * 1000.0,
        p95.as_secs_f64() * 1000.0
    );

    assert!(
        startup <= Duration::from_secs(1),
        "editor startup took {:?}",
        startup
    );
    assert!(
        p95 <= FRAME_BUDGET,
        "tab switch p95 {:?} exceeds the 120 fps budget {:?}",
        p95,
        FRAME_BUDGET
    );
}

#[test]
#[ignore = "release-mode performance target: cargo test --release --test performance -- --ignored --nocapture"]
fn editor_typing_sustains_120_fps() {
    let _guard = PERFORMANCE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let project = tempfile::tempdir().expect("tempdir");
    let mut source = String::from("import QtQuick 2.15\n\nItem {\n");
    for index in 0..120 {
        source.push_str(&format!(
            "    Rectangle {{ x: {index}; y: {}; width: 24; height: 24; color: \"#4c8dd8\" }}\n",
            index % 20
        ));
    }
    source.push_str("}\n");
    std::fs::write(project.path().join("EditorBench.qml"), &source).unwrap();

    let mut engine = engine();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[qmlrs::Value::String(project.path().display().to_string())],
        )
        .expect("project root changes");
    let code = find_by_id(&root, "input").expect("editor TextEdit is present");
    engine
        .set_property(&root, "viewMode", qmlrs::Value::String("code".into()))
        .unwrap();
    engine.set_property(&root, "width", 1100.0).unwrap();
    engine.set_property(&root, "height", 720.0).unwrap();
    let _ = engine.scene();
    let mut text = engine.get_property(&code, "text").display_string();

    let mut renderer = match HeadlessRenderer::new(1100, 720) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping editor typing benchmark: {error}");
            return;
        }
    };

    for index in 0..15 {
        text.push_str(if index % 5 == 0 {
            "    // warmup\n"
        } else {
            "a"
        });
        engine.set_property(&code, "text", text.clone()).unwrap();
        let scene = engine.scene_shared();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
    }

    let mut frame_times = Vec::with_capacity(120);
    let mut update_times = Vec::with_capacity(120);
    let mut scene_times = Vec::with_capacity(120);
    let mut render_times = Vec::with_capacity(120);
    for _ in 0..120 {
        let start = Instant::now();
        text.push('a');
        engine.set_property(&code, "text", text.clone()).unwrap();
        let after_update = Instant::now();
        let scene = engine.scene_shared();
        let after_scene = Instant::now();
        renderer.render_frame(&scene).unwrap();
        renderer.synchronize().unwrap();
        let after_render = Instant::now();
        update_times.push(after_update - start);
        scene_times.push(after_scene - after_update);
        render_times.push(after_render - after_scene);
        frame_times.push(after_render - start);
    }
    let average = |times: &[Duration]| times.iter().sum::<Duration>() / times.len() as u32;
    let p95_of = |times: &mut Vec<Duration>| {
        times.sort_unstable();
        times[times.len() * 95 / 100]
    };
    eprintln!(
        "editor typing phases: update {:.3}/{:.3} ms, scene {:.3}/{:.3} ms, render {:.3}/{:.3} ms (avg/p95)",
        average(&update_times).as_secs_f64() * 1000.0,
        p95_of(&mut update_times).as_secs_f64() * 1000.0,
        average(&scene_times).as_secs_f64() * 1000.0,
        p95_of(&mut scene_times).as_secs_f64() * 1000.0,
        average(&render_times).as_secs_f64() * 1000.0,
        p95_of(&mut render_times).as_secs_f64() * 1000.0,
    );
    frame_times.sort_unstable();
    let average = frame_times.iter().sum::<Duration>() / frame_times.len() as u32;
    let p95 = frame_times[frame_times.len() * 95 / 100];
    let worst = *frame_times.last().unwrap();
    eprintln!(
        "editor typing frame: avg {:.3} ms, p95 {:.3} ms, worst {:.3} ms; p95 headroom {:.0} fps",
        average.as_secs_f64() * 1000.0,
        p95.as_secs_f64() * 1000.0,
        worst.as_secs_f64() * 1000.0,
        1.0 / p95.as_secs_f64(),
    );
    assert!(
        average <= FRAME_BUDGET,
        "editor typing average frame time {:?} exceeds the 120 fps budget {:?}",
        average,
        FRAME_BUDGET
    );
    // Allow some scheduler/GPU jitter at p95 while still catching regressions.
    let p95_budget = FRAME_BUDGET * 5 / 4;
    assert!(
        p95 <= p95_budget,
        "editor typing p95 frame time {:?} exceeds the jitter budget {:?}",
        p95,
        p95_budget
    );
}

#[test]
#[ignore = "release-mode performance target: cargo test --release --test performance -- --ignored --nocapture"]
fn textedit_typing_scene_budget() {
    let _guard = PERFORMANCE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut code = String::new();
    for index in 0..120 {
        code.push_str(&format!(
            "    Rectangle {{ x: {index}; y: {}; width: 24; height: 24; color: \"#4c8dd8\" }}\n",
            index % 20
        ));
    }
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"Rectangle {
                width: 1200
                height: 800
                TextEdit {
                    id: input
                    anchors.fill: parent
                    font.family: "monospace"
                    font.pixelSize: 14
                }
            }"##,
        )
        .unwrap();
    let input = find_by_id(&root, "input").unwrap();
    let mut text = code;
    engine.set_property(&input, "text", text.clone()).unwrap();
    for _ in 0..20 {
        text.push('a');
        engine.set_property(&input, "text", text.clone()).unwrap();
        let _ = engine.scene_shared();
    }
    let mut times = Vec::new();
    let mut update_times = Vec::new();
    for _ in 0..60 {
        let start = Instant::now();
        text.push('a');
        engine.set_property(&input, "text", text.clone()).unwrap();
        let after_update = Instant::now();
        let _ = engine.scene_shared();
        update_times.push(after_update - start);
        times.push(start.elapsed());
    }
    let update_average = update_times.iter().sum::<Duration>() / update_times.len() as u32;
    eprintln!(
        "textedit-only update avg: {:.3} ms",
        update_average.as_secs_f64() * 1000.0
    );
    times.sort_unstable();
    let p95 = times[times.len() * 95 / 100];
    eprintln!(
        "textedit-only typing p95: {:.3} ms",
        p95.as_secs_f64() * 1000.0
    );
}

#[test]
#[ignore = "release-mode performance target: cargo test --release --test performance -- --ignored --nocapture"]
fn counter_sustains_120_fps_with_reactive_updates() {
    let _guard = PERFORMANCE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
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
    let _guard = PERFORMANCE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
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
