#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{Color, QmlEngine, SceneItem};

fn rect_bounds(item: &SceneItem) -> qmlrs::Rect {
    match item {
        SceneItem::Rect { bounds, .. }
        | SceneItem::Image { bounds, .. }
        | SceneItem::ShaderEffect { bounds, .. } => *bounds,
        SceneItem::Text { text, .. } => text.bounds,
    }
}

#[test]
fn anchors_and_rectangle_painting() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Rectangle {
                width: 400
                height: 300
                color: "#102030"
                Rectangle {
                    width: 100
                    height: 50
                    color: "#ff0000"
                    anchors.centerIn: parent
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    assert_eq!(scene.width, 400.0);
    assert_eq!(scene.height, 300.0);
    assert_eq!(scene.items.len(), 2);
    let child = &scene.items[1];
    let bounds = rect_bounds(child);
    assert_eq!((bounds.x, bounds.y), (150.0, 125.0));
    assert_eq!((bounds.width, bounds.height), (100.0, 50.0));
}

#[test]
fn scene_cache_is_reused_until_the_runtime_changes() {
    use std::rc::Rc;

    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle { width: 100; height: 50; color: "red" }
            "##,
        )
        .unwrap();
    let first = engine.scene_shared();
    let second = engine.scene_shared();
    assert!(Rc::ptr_eq(&first, &second));

    engine.set_property(&root, "width", 240).unwrap();
    let third = engine.scene_shared();
    assert!(!Rc::ptr_eq(&first, &third));
    assert_eq!(third.width, 240.0);
}

#[test]
fn rotation_and_scale_are_baked_into_scene_transforms() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 240
                height: 160
                Rectangle {
                    x: 60
                    y: 40
                    width: 100
                    height: 60
                    rotation: 90
                    scale: 1.5
                    color: "red"
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let (bounds, transform) = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Rect {
                bounds, transform, ..
            } => Some((*bounds, *transform)),
            _ => None,
        })
        .expect("transformed rectangle");
    assert!(!transform.is_identity());
    let (center_x, center_y) = transform.apply(bounds.center_x(), bounds.center_y());
    assert!((center_x - bounds.center_x()).abs() < 0.01);
    assert!((center_y - bounds.center_y()).abs() < 0.01);
    let (right_x, right_y) = transform.apply(bounds.right(), bounds.center_y());
    assert!(right_x - bounds.center_x() < 1.0);
    assert!(right_y - bounds.center_y() > 50.0);

    let input = qmlrs::Transform2D::IDENTITY.then(qmlrs::Transform2D::translation(10.0, 20.0));
    let (x, y) = input.apply(0.0, 0.0);
    assert_eq!((x, y), (10.0, 20.0));
}

#[test]
fn singular_translate_transform_is_applied() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 200
                height: 200
                Rectangle {
                    x: 20
                    y: 30
                    width: 50
                    height: 50
                    color: "red"
                    transform: Translate { x: 40; y: 10 }
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let (bounds, transform) = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Rect {
                bounds, transform, ..
            } => Some((*bounds, *transform)),
            _ => None,
        })
        .expect("translated rectangle");
    assert_eq!(transform.m[4], 40.0);
    assert_eq!(transform.m[5], 10.0);
    let (center_x, center_y) = transform.apply(bounds.center_x(), bounds.center_y());
    assert!((center_x - (bounds.center_x() + 40.0)).abs() < 0.01);
    assert!((center_y - (bounds.center_y() + 10.0)).abs() < 0.01);
}

#[test]
fn row_layout_uses_spacing_and_implicit_size() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Row {
                    x: 20
                    y: 10
                    spacing: 10
                    Rectangle { width: 40; height: 30; color: "red" }
                    Rectangle { width: 60; height: 20; color: "green" }
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let rects: Vec<_> = scene
        .items
        .iter()
        .filter_map(|item| match item {
            SceneItem::Rect { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(rects.len(), 2);
    assert_eq!((rects[0].x, rects[0].y), (20.0, 10.0));
    assert_eq!((rects[1].x, rects[1].y), (70.0, 10.0));
}

#[test]
fn text_is_measured_and_rendered() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 100
                Text {
                    x: 5
                    y: 7
                    text: "Hello, QML"
                    font.pixelSize: 24
                    color: "#112233"
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let text = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Text { text, .. } => Some(text),
            _ => None,
        })
        .expect("text item");
    assert_eq!(text.text, "Hello, QML");
    assert!(text.bounds.width > 20.0);
    assert!(text.bounds.height >= 24.0);
    assert_eq!(text.color, Color::from_rgba8(0x11, 0x22, 0x33, 255));
}

#[test]
fn list_view_positions_and_clips_delegates() {
    use qmlrs::ListModel;
    use qmlrs::Value;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Numbers;
    impl ListModel for Numbers {
        fn row_count(&self) -> usize {
            3
        }
        fn role_names(&self) -> Vec<String> {
            vec!["modelData".into()]
        }
        fn data(&self, row: usize, _role: &str) -> Value {
            Value::Number(row as f64)
        }
    }

    let mut engine = QmlEngine::new();
    engine.set_context_model("numbers", Rc::new(RefCell::new(Numbers)));
    engine
        .load_str(
            r##"
            Item {
                width: 240
                height: 100
                ListView {
                    id: list
                    width: 200
                    height: 90
                    model: numbers
                    spacing: 5
                    delegate: Rectangle {
                        width: list.width
                        height: 30
                        color: index % 2 === 0 ? "#eeeeee" : "#cccccc"
                        Text { text: modelData }
                    }
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let delegates: Vec<_> = scene
        .items
        .iter()
        .filter_map(|item| match item {
            SceneItem::Rect { bounds, .. } if bounds.height == 30.0 => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(delegates.len(), 3);
    assert_eq!(delegates[0].y, 0.0);
    assert_eq!(delegates[1].y, 35.0);
    assert_eq!(delegates[2].y, 70.0);
    assert!(scene
        .items
        .iter()
        .filter(|item| matches!(item, SceneItem::Rect { .. }))
        .all(|item| match item {
            SceneItem::Rect { clip, .. } => clip.map(|clip| clip.height <= 90.0).unwrap_or(true),
            _ => true,
        }));
}

#[test]
fn headless_wgpu_renders_shaped_text() {
    use qmlrs::HeadlessRenderer;

    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 320
                height: 80
                Text {
                    x: 10
                    y: 10
                    text: "Hello from glyphon"
                    font.pixelSize: 32
                    color: "#101010"
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let mut renderer = match HeadlessRenderer::new(320, 80) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping GPU text test: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("text render succeeds");
    let dark_pixels = pixels
        .chunks_exact(4)
        .filter(|pixel| pixel[0] < 120 && pixel[1] < 120 && pixel[2] < 120)
        .count();
    assert!(
        dark_pixels > 100,
        "glyphs were not rasterized: {dark_pixels}"
    );
}

#[test]
fn headless_wgpu_renders_a_rectangle() {
    use qmlrs::HeadlessRenderer;

    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Rectangle { width: 64; height: 48; color: "#ff0000" }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let mut renderer = match HeadlessRenderer::new(64, 48) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping GPU test: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("render succeeds");
    assert_eq!(pixels.len(), 64 * 48 * 4);
    let center = (24 * 64 + 32) * 4;
    assert!(pixels[center] > 200);
    assert!(pixels[center + 1] < 40);
    assert!(pixels[center + 2] < 40);
}
