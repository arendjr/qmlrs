#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{QmlEngine, Value};

#[test]
fn mouse_area_click_drives_qml_state() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                id: root
                width: 120
                height: 80
                property int clicks: 0
                property bool sawPress: false
                MouseArea {
                    anchors.fill: parent
                    hoverEnabled: true
                    onPressed: root.sawPress = true
                    onClicked: root.clicks += 1
                }
            }
            "##,
        )
        .unwrap();
    assert!(engine.pointer_pressed(20.0, 20.0).unwrap());
    assert_eq!(engine.get_property(&root, "sawPress"), Value::Bool(true));
    assert!(engine.pointer_released(20.0, 20.0).unwrap());
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(1.0));

    let _ = engine.pointer_moved(30.0, 30.0).unwrap();
    assert!(engine
        .scene()
        .input_at(30.0, 30.0, qmlrs::InputKind::MouseArea)
        .is_some());
}

#[test]
fn clicking_a_text_input_focuses_it_and_typing_updates_text() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                width: 220
                height: 50
                TextInput {
                    id: input
                    anchors.fill: parent
                    placeholderText: "Type here"
                }
            }
            "##,
        )
        .unwrap();
    let input = root.children()[0].clone();
    assert!(engine.pointer_pressed(10.0, 10.0).unwrap());
    let _ = engine.pointer_released(10.0, 10.0).unwrap();
    assert_eq!(
        engine.get_property(&input, "activeFocus"),
        Value::Bool(true)
    );
    assert!(engine.insert_text("Hello").unwrap());
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("Hello".into())
    );
    assert!(engine.handle_key("Backspace").unwrap());
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("Hell".into())
    );
    assert!(engine.handle_key("Escape").unwrap());
    assert_eq!(
        engine.get_property(&input, "activeFocus"),
        Value::Bool(false)
    );
}

#[test]
fn rotated_mouse_area_hit_tests_through_inverse_transform() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                id: root
                width: 200
                height: 200
                property int clicks: 0
                MouseArea {
                    x: 70
                    y: 70
                    width: 60
                    height: 60
                    rotation: 45
                    hoverEnabled: true
                    onClicked: root.clicks += 1
                }
            }
            "##,
        )
        .unwrap();
    let area = root.children()[0].clone();

    // (100, 60) is outside the unrotated bounds but inside the square
    // rotated by 45 degrees about its center.
    assert!(engine.scene().hit_test(100.0, 60.0).is_some());
    assert!(engine.pointer_pressed(100.0, 60.0).unwrap());
    assert!(engine.pointer_released(100.0, 60.0).unwrap());
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(1.0));

    // (72, 72) is inside the axis-aligned bounds but outside the rotated
    // square, so it must not hit the MouseArea.
    assert!(engine.scene().hit_test(72.0, 72.0).is_none());
    assert!(!engine.pointer_pressed(72.0, 72.0).unwrap());

    // Hover uses the same inverse transform.
    assert!(engine.pointer_moved(100.0, 60.0).unwrap());
    assert_eq!(
        engine.get_property(&area, "containsMouse"),
        Value::Bool(true)
    );
    assert!(engine.pointer_moved(72.0, 72.0).unwrap());
    assert_eq!(
        engine.get_property(&area, "containsMouse"),
        Value::Bool(false)
    );
}

#[test]
fn timer_advances_and_emits_triggered() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                property int ticks: 0
                Timer {
                    interval: 100
                    running: true
                    repeat: false
                    onTriggered: ticks += 1
                }
            }
            "##,
        )
        .unwrap();
    engine
        .advance(std::time::Duration::from_millis(150))
        .unwrap();
    assert_eq!(engine.get_property(&root, "ticks"), Value::Number(1.0));
    assert!(!engine.has_running_timers());
}
