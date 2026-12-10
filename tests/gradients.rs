#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{HeadlessRenderer, QmlEngine, SceneItem};

#[test]
fn rectangle_gradient_produces_stops_and_pixels() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 80
                height: 80
                Rectangle {
                    width: 80
                    height: 80
                    gradient: Gradient {
                        GradientStop { position: 0.0; color: "#ff0000" }
                        GradientStop { position: 0.5; color: "#00ff00" }
                        GradientStop { position: 1.0; color: "#0000ff" }
                    }
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let gradient = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Rect { gradient, .. } => gradient.clone(),
            _ => None,
        })
        .expect("gradient rect");
    assert_eq!(gradient.stops.len(), 3);

    let mut renderer = match HeadlessRenderer::new(80, 80) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping GPU gradient test: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).unwrap();
    let top = 8 * 80 * 4 + 40 * 4;
    let middle = 40 * 80 * 4 + 40 * 4;
    let bottom = 72 * 80 * 4 + 40 * 4;
    assert!(pixels[top] > 200 && pixels[top + 1] < 80);
    assert!(pixels[middle + 1] > 200 && pixels[middle] < 80);
    assert!(pixels[bottom + 2] > 200 && pixels[bottom] < 80);
}
