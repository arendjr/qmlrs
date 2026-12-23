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
fn mouse_area_hover_reports_position_and_enter_exit() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                id: root
                width: 120
                height: 80
                property int entered: 0
                property int exited: 0
                property real pointerX: -1
                MouseArea {
                    id: area
                    anchors.fill: parent
                    hoverEnabled: true
                    onEntered: root.entered += 1
                    onExited: root.exited += 1
                    onPositionChanged: root.pointerX = mouseX
                }
            }
            "##,
        )
        .unwrap();
    let area = root.children()[0].clone();

    assert!(engine.pointer_moved(40.0, 30.0).unwrap());
    assert_eq!(
        engine.get_property(&area, "containsMouse"),
        Value::Bool(true)
    );
    assert_eq!(engine.get_property(&area, "mouseX"), Value::Number(40.0));
    assert_eq!(engine.get_property(&root, "entered"), Value::Number(1.0));
    assert_eq!(engine.get_property(&root, "pointerX"), Value::Number(40.0));

    assert!(engine.pointer_moved(55.0, 35.0).unwrap());
    assert_eq!(engine.get_property(&area, "mouseX"), Value::Number(55.0));
    assert_eq!(engine.get_property(&root, "entered"), Value::Number(1.0));

    assert!(engine.pointer_exited().unwrap());
    assert_eq!(
        engine.get_property(&area, "containsMouse"),
        Value::Bool(false)
    );
    assert_eq!(engine.get_property(&root, "exited"), Value::Number(1.0));

    assert!(engine.pointer_moved(10.0, 10.0).unwrap());
    assert_eq!(engine.get_property(&root, "entered"), Value::Number(2.0));
}

#[test]
fn mouse_area_coordinates_are_local_to_the_item() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                width: 120
                height: 80
                property real pointerX: -1
                property real pointerY: -1
                property int clicks: 0
                MouseArea {
                    x: 40
                    y: 30
                    width: 50
                    height: 30
                    hoverEnabled: true
                    onPositionChanged: {
                        pointerX = mouseX;
                        pointerY = mouseY;
                    }
                    onClicked: clicks += 1
                }
            }
            "##,
        )
        .unwrap();

    assert!(engine.pointer_moved(55.0, 45.0).unwrap());
    assert_eq!(engine.get_property(&root, "pointerX"), Value::Number(15.0));
    assert_eq!(engine.get_property(&root, "pointerY"), Value::Number(15.0));
    assert!(engine.pointer_pressed(55.0, 45.0).unwrap());
    assert!(engine.pointer_released(55.0, 45.0).unwrap());
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(1.0));
}

#[test]
fn mouse_area_position_changed_can_emit_a_signal_with_arguments() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                id: root
                width: 120
                height: 80
                property real hoverX: -1
                property real hoverY: -1
                signal hovered(real localX, real localY)
                onHovered: {
                    root.hoverX = localX;
                    root.hoverY = localY;
                }
                MouseArea {
                    anchors.fill: parent
                    hoverEnabled: true
                    onPositionChanged: root.hovered(mouseX, mouseY)
                }
            }
            "##,
        )
        .unwrap();

    assert!(engine.pointer_moved(35.0, 25.0).unwrap());
    assert_eq!(engine.get_property(&root, "hoverX"), Value::Number(35.0));
    assert_eq!(engine.get_property(&root, "hoverY"), Value::Number(25.0));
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
fn read_only_text_input_ignores_editing_keys() {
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
                    text: "Hello"
                    readOnly: true
                }
            }
            "##,
        )
        .unwrap();
    let input = root.children()[0].clone();
    engine.focus_node(input.node_id()).unwrap();
    assert!(!engine.insert_text("!").unwrap());
    assert!(!engine.handle_key("Backspace").unwrap());
    assert!(!engine.handle_key("Delete").unwrap());
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("Hello".into())
    );
    // Navigation remains available in a read-only field.
    engine
        .set_property(&input, "cursorPosition", Value::Number(5.0))
        .unwrap();
    assert!(engine.handle_key("Left").unwrap());
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(4.0)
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
fn arrow_keys_move_between_lines_in_text_edit() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                width: 220
                height: 100
                TextEdit {
                    id: editor
                    anchors.fill: parent
                    text: "ab\ncd\n\nef"
                }
            }
            "##,
        )
        .unwrap();
    let editor = root.children()[0].clone();
    engine.focus_node(editor.node_id()).unwrap();

    engine.set_property(&editor, "cursorPosition", 1.0).unwrap();
    engine.handle_key("Down").unwrap();
    assert_eq!(
        engine.get_property(&editor, "cursorPosition"),
        Value::Number(4.0),
        "down should keep the column while moving lines"
    );
    engine.handle_key("Down").unwrap();
    assert_eq!(
        engine.get_property(&editor, "cursorPosition"),
        Value::Number(6.0)
    );
    engine.handle_key("Down").unwrap();
    assert_eq!(
        engine.get_property(&editor, "cursorPosition"),
        Value::Number(7.0)
    );
    engine.handle_key("Up").unwrap();
    assert_eq!(
        engine.get_property(&editor, "cursorPosition"),
        Value::Number(6.0)
    );
    engine.handle_key("Up").unwrap();
    assert_eq!(
        engine.get_property(&editor, "cursorPosition"),
        Value::Number(3.0)
    );
    engine.handle_key("End").unwrap();
    assert_eq!(
        engine.get_property(&editor, "cursorPosition"),
        Value::Number(5.0)
    );
    engine.handle_key("Home").unwrap();
    assert_eq!(
        engine.get_property(&editor, "cursorPosition"),
        Value::Number(3.0)
    );
}

#[test]
fn timer_methods_start_stop_and_restart() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                id: root
                property int ticks: 0
                function startTimer() { timer.start(); }
                function stopTimer() { timer.stop(); }
                function restartTimer() { timer.restart(); }
                Timer {
                    id: timer
                    interval: 100
                    triggeredOnStart: true
                    onTriggered: root.ticks += 1
                }
            }
            "##,
        )
        .unwrap();
    let timer = root
        .children()
        .into_iter()
        .find(|child| child.type_name() == "Timer")
        .expect("Timer is present");

    assert_eq!(engine.get_property(&timer, "running"), Value::Bool(false));

    // start() starts a stopped timer and triggeredOnStart fires.
    engine.invoke(&root, "startTimer", &[]).unwrap();
    assert_eq!(engine.get_property(&timer, "running"), Value::Bool(true));
    engine
        .advance(std::time::Duration::from_millis(10))
        .unwrap();
    assert_eq!(engine.get_property(&root, "ticks"), Value::Number(1.0));

    // stop() clears running and accumulated time.
    engine.invoke(&root, "stopTimer", &[]).unwrap();
    assert_eq!(engine.get_property(&timer, "running"), Value::Bool(false));
    engine
        .advance(std::time::Duration::from_millis(500))
        .unwrap();
    assert_eq!(engine.get_property(&root, "ticks"), Value::Number(1.0));

    // restart() on a stopped timer behaves like start().
    engine.invoke(&root, "restartTimer", &[]).unwrap();
    engine
        .advance(std::time::Duration::from_millis(10))
        .unwrap();
    assert_eq!(engine.get_property(&root, "ticks"), Value::Number(2.0));
}

#[test]
fn timer_restart_resets_accumulated_time() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                id: root
                property int ticks: 0
                function startTimer() { timer.start(); }
                function restartTimer() { timer.restart(); }
                Timer {
                    id: timer
                    interval: 100
                    repeat: true
                    onTriggered: root.ticks += 1
                }
            }
            "##,
        )
        .unwrap();

    engine.invoke(&root, "startTimer", &[]).unwrap();
    engine
        .advance(std::time::Duration::from_millis(60))
        .unwrap();
    assert_eq!(engine.get_property(&root, "ticks"), Value::Number(0.0));

    // Restarting while running discards the 60 ms accumulated so far.
    engine.invoke(&root, "restartTimer", &[]).unwrap();
    engine
        .advance(std::time::Duration::from_millis(60))
        .unwrap();
    assert_eq!(engine.get_property(&root, "ticks"), Value::Number(0.0));

    engine
        .advance(std::time::Duration::from_millis(50))
        .unwrap();
    assert_eq!(engine.get_property(&root, "ticks"), Value::Number(1.0));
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
