#![cfg(feature = "engine")]

use qmlrs::{QmlEngine, Value};

#[test]
fn qml_functions_with_lexical_declarations_run_from_handlers() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r#"
            import QtQuick 2.15
            Item {
                id: root
                property int value: 0
                function combine() {
                    const base = 20;
                    let extra = 22;
                    return base + extra;
                }
                Component.onCompleted: root.value = combine()
            }
            "#,
        )
        .expect("QML loads");
    assert_eq!(engine.get_property(&root, "value"), Value::Number(42.0));
}

#[test]
fn simple_bindings_and_tree() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            Rectangle {
                id: root
                width: 200
                height: 100
                color: "red"
                property int count: 2
                Rectangle {
                    id: child
                    width: root.width / 2
                    height: parent.height
                    color: "#00ff00"
                    Text {
                        id: label
                        text: "Count: " + root.count
                        color: "blue"
                        anchors.centerIn: parent
                    }
                }
            }
            "##,
        )
        .expect("QML loads");

    assert_eq!(engine.get_property(&root, "width"), Value::Number(200.0));
    let child = root.children()[0].clone();
    assert_eq!(engine.get_property(&child, "width"), Value::Number(100.0));
    let label = child.children()[0].clone();
    assert_eq!(
        engine.get_property(&label, "text"),
        Value::String("Count: 2".into())
    );

    engine.set_property(&root, "count", 5).unwrap();
    assert_eq!(
        engine.get_property(&label, "text"),
        Value::String("Count: 5".into())
    );
}

#[test]
fn window_icon_resolves_relative_to_qml_file() {
    let directory = tempfile::tempdir().unwrap();
    let entry = directory.path().join("Main.qml");
    std::fs::write(
        &entry,
        r#"import QtQuick.Window 2.15
Window {
    title: "Icon test"
    icon: "icons/app.png"
}
"#,
    )
    .unwrap();
    let mut engine = QmlEngine::new();
    let root = engine.load_file(&entry).expect("QML loads");
    assert_eq!(
        engine.get_property(&root, "icon"),
        Value::String("icons/app.png".into())
    );
    assert_eq!(
        engine.window_properties().icon,
        Some(directory.path().join("icons/app.png"))
    );

    engine
        .set_property(&root, "icon", "other.png")
        .expect("icon is writable");
    assert_eq!(
        engine.window_properties().icon,
        Some(directory.path().join("other.png"))
    );

    engine
        .set_property(&root, "icon", "")
        .expect("icon can be cleared");
    assert_eq!(engine.window_properties().icon, None);
}

#[test]
fn signal_handler_updates_property() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r#"
            Rectangle {
                id: root
                property int count: 0
                signal increment()
                onIncrement: count += 1
                Component.onCompleted: increment()
            }
            "#,
        )
        .expect("QML loads");
    assert_eq!(engine.get_property(&root, "count"), Value::Number(1.0));
    engine.emit_signal(&root, "increment", vec![]).unwrap();
    assert_eq!(engine.get_property(&root, "count"), Value::Number(2.0));
}
