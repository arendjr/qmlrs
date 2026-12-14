#![cfg(feature = "engine")]

use qmlrs::{QmlEngine, Value};

#[test]
fn resolves_file_based_qml_components() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("Card.qml"),
        r##"
        Rectangle {
            id: card
            width: 180
            height: 64
            radius: 8
            color: "#223344"
            property string label: "Card"
            Text {
                anchors.centerIn: parent
                text: card.label
            }
        }
        "##,
    )
    .unwrap();
    std::fs::write(
        directory.path().join("main.qml"),
        r##"
        Item {
            width: 300
            height: 200
            Card {
                id: myCard
                label: "From a file"
                anchors.centerIn: parent
            }
        }
        "##,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    let root = engine.load_file(directory.path().join("main.qml")).unwrap();
    let card = root.children()[0].clone();
    assert_eq!(card.type_name(), "Rectangle");
    assert_eq!(
        engine.get_property(&card, "label"),
        Value::String("From a file".into())
    );
    let label = card.children()[0].clone();
    assert_eq!(
        engine.get_property(&label, "text"),
        Value::String("From a file".into())
    );
}

#[test]
fn file_component_instances_see_enclosing_ids() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("Badge.qml"),
        r##"
        Rectangle {
            width: 160
            height: 36
            property string label: ""
            Text {
                text: window.prefix + label
            }
            Timer {
                interval: 50
                running: true
                repeat: false
                onTriggered: window.clicks += 1
            }
        }
        "##,
    )
    .unwrap();
    std::fs::write(
        directory.path().join("main.qml"),
        r##"
        Item {
            id: window
            property string prefix: ">> "
            property int clicks: 0
            Badge { label: "alpha" }
        }
        "##,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    let root = engine.load_file(directory.path().join("main.qml")).unwrap();
    let badge = root.children()[0].clone();
    let label = badge.children()[0].clone();
    assert_eq!(
        engine.get_property(&label, "text"),
        Value::String(">> alpha".into()),
        "component binding could not resolve the enclosing id"
    );

    engine
        .advance(std::time::Duration::from_millis(60))
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "clicks"),
        Value::Number(1.0),
        "component handler could not resolve the enclosing id"
    );
}
#[test]
fn supports_inline_component_delegates() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Column {
                id: root
                Repeater {
                    model: 3
                    delegate: Component {
                        Rectangle {
                            width: 120
                            height: 24
                            property int rowIndex: index
                            Text { text: "row " + index }
                        }
                    }
                }
            }
            "##,
        )
        .unwrap();
    let generated: Vec<_> = root
        .children()
        .iter()
        .filter(|child| child.type_name() == "Rectangle")
        .cloned()
        .collect();
    assert_eq!(generated.len(), 3);
    assert_eq!(
        engine.get_property(&generated[2], "rowIndex"),
        Value::Number(2.0)
    );
}

#[test]
fn primitive_context_properties_are_visible() {
    let mut engine = QmlEngine::new();
    engine.set_context_property("appName", "qmlrs");
    let root = engine
        .load_str(
            r#"
            Item {
                property string label: "App: " + appName
            }
            "#,
        )
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "label"),
        Value::String("App: qmlrs".into())
    );
}
