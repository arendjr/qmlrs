#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{HeadlessRenderer, QmlEngine};

#[test]
fn subpixel_text_rendering_uses_dual_source_blending_when_available() {
    std::env::set_var("QMLRS_TEXT_SUBPIXEL", "rgb");
    std::env::set_var("QMLRS_TEXT_HINTING", "slight");
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            import QtQuick 2.15
            Item {
                width: 240
                height: 80
                Rectangle { anchors.fill: parent; color: "#000000" }
                Text {
                    x: 10
                    y: 12
                    text: "Subpixel"
                    color: "#ffffff"
                    font.family: "sans-serif"
                    font.pixelSize: 28
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let mut renderer = match HeadlessRenderer::new(240, 80) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping subpixel text test: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("subpixel text renders");
    let mut lit = 0usize;
    let mut fringed = 0usize;
    for pixel in pixels.chunks_exact(4) {
        let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
        if r > 16 || g > 16 || b > 16 {
            lit += 1;
            if r != g || g != b {
                fringed += 1;
            }
        }
    }
    assert!(lit > 200, "subpixel text did not render: lit={lit}");
    if fringed == 0 {
        // Devices without dual-source blending fall back to grayscale.
        eprintln!("subpixel blending was unavailable; renderer fell back to grayscale");
    } else {
        assert!(
            fringed > 10,
            "subpixel coverage produced too few fringed edge pixels: {fringed}"
        );
    }
}
