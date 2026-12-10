#![cfg(feature = "engine")]

use std::time::Duration;

use qmlrs::{QmlEngine, Value};

#[test]
fn number_animation_interpolates_and_stops() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 200
                height: 100
                Rectangle {
                    id: box
                    width: 10
                    height: 10
                    NumberAnimation {
                        target: box
                        property: "x"
                        from: 0
                        to: 100
                        duration: 1000
                        easing: Easing.Linear
                        running: true
                    }
                }
            }
            "##,
        )
        .unwrap();
    let box_ = root.children()[0].clone();
    engine.advance(Duration::from_millis(500)).unwrap();
    let x = engine.get_property(&box_, "x").as_f64().unwrap();
    assert!((x - 50.0).abs() < 1.0, "expected x≈50, got {x}");
    engine.advance(Duration::from_millis(600)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(100.0));
}

#[test]
fn color_animation_interpolates_color() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                Rectangle {
                    id: swatch
                    width: 10
                    height: 10
                    color: "#000000"
                    ColorAnimation {
                        target: swatch
                        property: "color"
                        from: "#000000"
                        to: "#ffffff"
                        duration: 100
                        running: true
                    }
                }
            }
            "##,
        )
        .unwrap();
    let swatch = root.children()[0].clone();
    engine.advance(Duration::from_millis(50)).unwrap();
    let color = engine.get_property(&swatch, "color");
    let qmlrs::Value::Color(color) = color else {
        panic!("expected a color");
    };
    assert!(
        (color.r - 0.5).abs() < 0.05,
        "expected mid gray, got {color:?}"
    );
}

#[test]
fn sequential_animations_run_in_order() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                Rectangle {
                    id: box
                    width: 10
                    height: 10
                    SequentialAnimation {
                        running: true
                        NumberAnimation {
                            target: box
                            property: "x"
                            from: 0
                            to: 100
                            duration: 100
                        }
                        NumberAnimation {
                            target: box
                            property: "y"
                            from: 0
                            to: 100
                            duration: 100
                        }
                    }
                }
            }
            "##,
        )
        .unwrap();
    let box_ = root.children()[0].clone();
    engine.advance(Duration::from_millis(150)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(100.0));
    let y = engine.get_property(&box_, "y").as_f64().unwrap();
    assert!((y - 50.0).abs() < 1.0, "expected y≈50, got {y}");
}

#[test]
fn parallel_animations_run_together() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                Rectangle {
                    id: box
                    width: 10
                    height: 10
                    ParallelAnimation {
                        running: true
                        NumberAnimation {
                            target: box
                            property: "x"
                            from: 0
                            to: 100
                            duration: 100
                            easing: Easing.Linear
                        }
                        NumberAnimation {
                            target: box
                            property: "y"
                            from: 0
                            to: 200
                            duration: 100
                            easing: Easing.Linear
                        }
                    }
                }
            }
            "##,
        )
        .unwrap();
    let box_ = root.children()[0].clone();
    engine.advance(Duration::from_millis(50)).unwrap();
    let x = engine.get_property(&box_, "x").as_f64().unwrap();
    let y = engine.get_property(&box_, "y").as_f64().unwrap();
    assert!((x - 50.0).abs() < 1.0, "expected x≈50, got {x}");
    assert!((y - 100.0).abs() < 1.0, "expected y≈100, got {y}");
    engine.advance(Duration::from_millis(60)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(100.0));
    assert_eq!(engine.get_property(&box_, "y"), Value::Number(200.0));
}

#[test]
fn frame_animation_reports_measured_fps() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                FrameAnimation { id: frames; running: true }
            }
            "##,
        )
        .unwrap();
    let frame_animation = root.children()[0].clone();
    for _ in 0..20 {
        engine.advance(Duration::from_millis(50)).unwrap();
    }
    assert_eq!(
        engine.get_property(&frame_animation, "fps"),
        Value::Number(20.0)
    );
    #[cfg(feature = "renderer")]
    assert!(engine.has_running_timers());
}
