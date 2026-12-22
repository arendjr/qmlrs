#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{HeadlessRenderer, QmlEngine};

struct TextStats {
    pixels: Vec<u8>,
    lit: usize,
    solid: usize,
    max_gradient: u32,
    bbox: (usize, usize, usize, usize),
}

fn render_text(qml: &str, logical_width: u32, logical_height: u32, scale: f32) -> TextStats {
    let mut engine = QmlEngine::new();
    engine.load_str(qml).expect("text scene loads");
    let scene = engine.scene();
    let width = (logical_width as f32 * scale).round() as u32;
    let height = (logical_height as f32 * scale).round() as u32;
    let mut renderer = match HeadlessRenderer::new(width, height) {
        Ok(renderer) => renderer,
        Err(error) => panic!("headless renderer unavailable: {error}"),
    };
    let pixels = renderer
        .render_scaled(&scene, scale)
        .expect("text render succeeds");
    let luminance = |x: usize, y: usize| -> u32 {
        let offset = (y * width as usize + x) * 4;
        pixels[offset] as u32 + pixels[offset + 1] as u32 + pixels[offset + 2] as u32
    };
    let max_luminance = 255 * 3;
    let mut lit = 0usize;
    let mut solid = 0usize;
    let mut min_x = width as usize;
    let mut min_y = height as usize;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut max_gradient = 0u32;
    for y in 0..height as usize {
        for x in 0..width as usize {
            let value = luminance(x, y);
            if value > 24 {
                lit += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            if value >= max_luminance - 24 {
                solid += 1;
            }
            if x + 1 < width as usize {
                let next = luminance(x + 1, y);
                max_gradient = max_gradient.max(next.abs_diff(value));
            }
        }
    }
    let bbox = if lit == 0 {
        (0, 0, 0, 0)
    } else {
        (min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
    };
    TextStats {
        pixels,
        lit,
        solid,
        max_gradient,
        bbox,
    }
}

const TEXT_SCENE: &str = r##"
import QtQuick 2.15
Item {
    width: 280
    height: 90
    Rectangle {
        anchors.fill: parent
        color: "#000000"
    }
    Text {
        x: 12
        y: 16
        text: "Hamburgefonstiv"
        color: "#ffffff"
        font.family: "sans-serif"
        font.pixelSize: 32
    }
}
"##;

#[test]
fn text_rendering_has_crisp_full_coverage_pixels_at_one_and_fractional_scale() {
    let one = render_text(TEXT_SCENE, 280, 90, 1.0);
    assert!(one.lit > 300, "text did not render: lit={}", one.lit);
    assert!(
        one.solid > 40,
        "text has no fully covered glyph interiors: solid={}",
        one.solid
    );
    assert!(
        one.max_gradient >= 400,
        "text edges are too soft: max gradient={}",
        one.max_gradient
    );

    let scaled = render_text(TEXT_SCENE, 280, 90, 1.5);
    assert!(scaled.lit > one.lit, "1.5x text did not grow");
    assert!(
        scaled.solid > one.solid,
        "1.5x text lost solid coverage: {} <= {}",
        scaled.solid,
        one.solid
    );
    assert!(
        scaled.max_gradient >= 400,
        "1.5x text edges are too soft: max gradient={}",
        scaled.max_gradient
    );
    let ratio = scaled.bbox.2 as f32 / one.bbox.2 as f32;
    assert!(
        (ratio - 1.5).abs() < 0.15,
        "fractional scale changed text metrics: ratio={ratio}, bbox={:?}/{:?}",
        scaled.bbox,
        one.bbox
    );
}

#[test]
fn scaled_text_is_rasterized_at_its_effective_size_instead_of_being_resampled() {
    let scaled_scene = r##"
import QtQuick 2.15
Item {
    width: 280
    height: 150
    Rectangle {
        anchors.fill: parent
        color: "#000000"
    }
    Text {
        x: 12
        y: 16
        width: 128
        height: 56
        text: "Hamburge"
        color: "#ffffff"
        font.family: "sans-serif"
        font.pixelSize: 24
        scale: 2
    }
}
"##;
    let plain_scene = r##"
import QtQuick 2.15
Item {
    width: 280
    height: 150
    Rectangle {
        anchors.fill: parent
        color: "#000000"
    }
    Text {
        x: 12
        y: 16
        text: "Hamburge"
        color: "#ffffff"
        font.family: "sans-serif"
        font.pixelSize: 24
    }
}
"##;
    let plain = render_text(plain_scene, 280, 150, 1.0);
    let scaled = render_text(scaled_scene, 280, 150, 1.0);
    assert!(
        scaled.solid > 20,
        "scaled text has no crisp interiors: solid={}",
        scaled.solid
    );
    assert!(
        scaled.max_gradient >= 350,
        "scaled text was resampled instead of rasterized at scale: max gradient={}",
        scaled.max_gradient
    );
    assert!(
        scaled.bbox.2 > plain.bbox.2,
        "scaled text did not grow: {:?} vs {:?}",
        scaled.bbox,
        plain.bbox
    );
    let _ = scaled.pixels;
}

#[test]
fn aligned_text_stays_inside_its_bounds_at_fractional_scale() {
    const RIGHT_ALIGNED_SCENE: &str = r##"
import QtQuick 2.15
Item {
    width: 300
    height: 90
    Rectangle {
        anchors.fill: parent
        color: "#000000"
    }
    Text {
        x: 20
        y: 16
        width: 200
        height: 50
        horizontalAlignment: Text.AlignRight
        text: "Hamburge"
        color: "#ffffff"
        font.family: "sans-serif"
        font.pixelSize: 24
    }
}
"##;
    for scale in [1.0f32, 1.5] {
        let stats = render_text(RIGHT_ALIGNED_SCENE, 300, 90, scale);
        assert!(stats.lit > 100, "text did not render at scale {scale}");
        let (_min_x, _min_y, width, _height) = stats.bbox;
        let right = stats.bbox.0 + width;
        let expected_right = (220.0 * scale).round() as usize;
        assert!(
            right <= expected_right + 2 && right + 16 >= expected_right,
            "right edge at {right}, expected near {expected_right} at scale {scale}: bbox={:?}",
            stats.bbox
        );
    }
}
