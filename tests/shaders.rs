#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{HeadlessRenderer, QmlEngine, SceneItem};

#[test]
fn shader_effect_compiles_and_renders_wgsl() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 96
                height: 96
                ShaderEffect {
                    width: 96
                    height: 96
                    fragmentShader: `
                        @fragment
                        fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
                            return vec4<f32>(in.uv.x, in.uv.y, 0.6 + 0.4 * sin(u.time), 1.0);
                        }
                    `
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    assert!(scene
        .items
        .iter()
        .any(|item| matches!(item, SceneItem::ShaderEffect { .. })));
    assert!(engine.has_running_timers());

    let mut renderer = match HeadlessRenderer::new(96, 96) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping GPU shader test: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).unwrap();
    let left = 48 * 96 * 4 + 16 * 4;
    let right = 48 * 96 * 4 + 80 * 4;
    assert!(
        pixels[left] < 160 && pixels[right] > pixels[left] + 60,
        "horizontal shader coordinate missing: left={}, right={}",
        pixels[left],
        pixels[right]
    );
    assert!(pixels[left + 1] > 100, "vertical shader coordinate missing");
}
