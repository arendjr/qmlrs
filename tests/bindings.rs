#![cfg(feature = "engine")]

use std::cell::RefCell;
use std::rc::Rc;

use qmlrs::{ListModel, QObject, QmlEngine, Value};

struct StringModel {
    rows: Vec<String>,
}

impl ListModel for StringModel {
    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn role_names(&self) -> Vec<String> {
        vec!["modelData".to_string()]
    }

    fn data(&self, row: usize, _role: &str) -> Value {
        Value::String(self.rows.get(row).cloned().unwrap_or_default())
    }
}

#[test]
fn rust_model_drives_repeater_and_index() {
    let mut engine = QmlEngine::new();
    let model = Rc::new(RefCell::new(StringModel {
        rows: vec!["one".into(), "two".into()],
    }));
    engine.set_context_model("items", model.clone());
    let root = engine
        .load_str(
            r#"
            Column {
                id: root
                property int generated: 0
                Repeater {
                    model: items
                    delegate: Text {
                        text: index + ":" + modelData
                        Component.onCompleted: root.generated += 1
                    }
                }
            }
            "#,
        )
        .expect("QML loads with a Rust model");

    let texts: Vec<String> = root
        .children()
        .iter()
        .filter(|child| child.type_name() == "Text")
        .map(|child| engine.get_property(child, "text").display_string())
        .collect();
    assert_eq!(texts, vec!["0:one", "1:two"]);
    assert_eq!(engine.get_property(&root, "generated"), Value::Number(2.0));

    model.borrow_mut().rows.push("three".into());
    engine.notify_models_changed();
    let texts: Vec<String> = root
        .children()
        .iter()
        .filter(|child| child.type_name() == "Text")
        .map(|child| engine.get_property(child, "text").display_string())
        .collect();
    assert_eq!(texts, vec!["0:one", "1:two", "2:three"]);
    assert_eq!(engine.get_property(&root, "generated"), Value::Number(3.0));
}

#[derive(QObject)]
#[qobject(methods(increment))]
struct Backend {
    #[qobject(changed_properties)]
    changes: u32,
    value: i64,
}

impl Backend {
    fn increment(&mut self, args: &[Value]) -> Result<Value, String> {
        let value = self.value + args.first().and_then(Value::as_i64).unwrap_or(1);
        self.set_value(value);
        Ok(Value::Number(self.value as f64))
    }
}

#[test]
fn rust_object_properties_and_methods() {
    let mut engine = QmlEngine::new();
    let backend = engine.set_context_object(
        "backend",
        Backend {
            changes: 0,
            value: 10,
        },
    );
    let root = engine
        .load_str(
            r#"
            Rectangle {
                id: root
                property int mirrored: backend.value
                Text { id: label; text: "Value: " + backend.value }
                Component.onCompleted: backend.increment(5)
            }
            "#,
        )
        .expect("QML loads with a Rust object");
    assert_eq!(backend.borrow().value, 15);
    assert_eq!(engine.get_property(&root, "mirrored"), Value::Number(15.0));
    let label = root.children()[0].clone();
    assert_eq!(
        engine.get_property(&label, "text"),
        Value::String("Value: 15".into())
    );

    backend.borrow_mut().set_value(40);
    engine.notify_external_changed();
    assert_eq!(engine.get_property(&root, "mirrored"), Value::Number(40.0));
    assert_eq!(
        engine.get_property(&label, "text"),
        Value::String("Value: 40".into())
    );
}

#[test]
fn qml_functions_and_list_model() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r#"
            Rectangle {
                id: root
                property int base: 3
                property int result: 0
                function triple(value) { return value * 3; }
                ListModel {
                    id: model
                    ListElement { name: "alpha" }
                    ListElement { name: "beta" }
                }
                Repeater {
                    model: model
                    delegate: Text { text: name }
                }
                Component.onCompleted: {
                    result = triple(base);
                    model.append({ name: "gamma" });
                }
            }
            "#,
        )
        .expect("QML loads with a ListModel");

    assert_eq!(engine.get_property(&root, "result"), Value::Number(9.0));
    assert_eq!(
        engine
            .invoke(&root, "triple", &[Value::Number(4.0)])
            .unwrap(),
        Value::Number(12.0)
    );
    let texts: Vec<String> = root
        .children()
        .iter()
        .filter(|child| child.type_name() == "Text")
        .map(|child| engine.get_property(child, "text").display_string())
        .collect();
    assert_eq!(texts, vec!["alpha", "beta", "gamma"]);
}

#[test]
fn signal_parameters_are_exposed_to_handlers() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r#"
            Rectangle {
                id: root
                property int count: 0
                signal add(int amount)
                onAdd: count += amount
            }
            "#,
        )
        .unwrap();
    engine
        .emit_signal(&root, "add", vec![Value::Number(7.0)])
        .unwrap();
    assert_eq!(engine.get_property(&root, "count"), Value::Number(7.0));
}

#[test]
fn qml_signal_can_be_emitted_from_javascript() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                id: root
                property int total: 0
                signal ping(int amount)
                onPing: total += amount
                function fire() { ping(4); }
                Component.onCompleted: fire()
            }
            "##,
        )
        .unwrap();
    assert_eq!(engine.get_property(&root, "total"), Value::Number(4.0));
    engine
        .emit_signal(&root, "ping", vec![Value::Number(3.0)])
        .unwrap();
    assert_eq!(engine.get_property(&root, "total"), Value::Number(7.0));
}

#[test]
fn model_roles_are_available_as_named_properties() {
    struct RoleModel;
    impl ListModel for RoleModel {
        fn row_count(&self) -> usize {
            1
        }
        fn role_names(&self) -> Vec<String> {
            vec!["title".into(), "done".into()]
        }
        fn data(&self, _row: usize, role: &str) -> Value {
            match role {
                "title" => Value::String("write tests".into()),
                "done" => Value::Bool(true),
                _ => Value::Undefined,
            }
        }
    }
    let mut engine = QmlEngine::new();
    engine.set_context_model("todos", Rc::new(RefCell::new(RoleModel)));
    let root = engine
        .load_str(
            r#"
            Column {
                Repeater {
                    model: todos
                    delegate: Text { text: title + (done ? " [x]" : " [ ]") }
                }
            }
            "#,
        )
        .unwrap();
    let children = root.children();
    let text = children
        .iter()
        .find(|child| child.type_name() == "Text")
        .unwrap();
    assert_eq!(
        engine.get_property(text, "text"),
        Value::String("write tests [x]".into())
    );
}

#[test]
fn dynamic_list_model_count_and_removal() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r#"
            Rectangle {
                id: root
                property int countSeen: 0
                ListModel {
                    id: model
                    ListElement { name: "one" }
                    ListElement { name: "two" }
                }
                Repeater {
                    id: repeater
                    model: model
                    delegate: Text { text: name }
                }
                Component.onCompleted: {
                    model.remove(0);
                    countSeen = repeater.count;
                }
            }
            "#,
        )
        .unwrap();
    assert_eq!(engine.get_property(&root, "countSeen"), Value::Number(1.0));
}

#[test]
fn js_objects_and_arrays_round_trip_through_qml_values() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r#"
            QtObject {
                property var values: [1, 2, 3]
                property var object: ({ name: "qml", nested: { ok: true } })
                property var joined: values.join("-")
                property var name: object.name
            }
            "#,
        )
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "joined"),
        Value::String("1-2-3".into())
    );
    assert_eq!(
        engine.get_property(&root, "name"),
        Value::String("qml".into())
    );
}

#[test]
fn trailing_line_comments_do_not_break_bindings() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                width: 120 // trailing width note
                height: 40
                color: "#123456" // trailing colour note
                Text { text: "hi" } // trailing child note
            }
            "##,
        )
        .expect("trailing comments parse and evaluate");
    assert_eq!(engine.get_property(&root, "height").as_f64(), Some(40.0));
    assert!(matches!(
        engine.get_property(&root, "color"),
        Value::Color(_)
    ));
}

#[test]
fn failed_binding_evaluations_keep_defaults_and_report_warnings() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            Rectangle {
                width: 200
                height: 100
                property int fallback: 12
                property int broken: missingSymbol + 1
                property int healthy: fallback + 1
                Rectangle {
                    id: child
                    width: missingWidth + 10
                    height: 20
                }
            }
            "##,
        )
        .expect("binding errors should not fail the document load");
    assert_eq!(
        engine.get_property(&root, "broken").as_f64().unwrap_or(0.0),
        0.0,
        "failed binding should keep its declared default"
    );
    assert_eq!(
        engine.get_property(&root, "healthy"),
        Value::Number(13.0),
        "unrelated bindings should still evaluate"
    );
    let child = root.children()[0].clone();
    assert_eq!(engine.get_property(&child, "width").as_f64(), Some(0.0));
    let warning = engine.take_status_message().expect("binding warning");
    assert!(
        warning.contains("binding") && warning.contains("failed"),
        "unexpected warning: {warning}"
    );
}
