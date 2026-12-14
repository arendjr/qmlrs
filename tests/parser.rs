#![cfg(feature = "qml-parser")]

use qmlrs::{parse_document, ValueExpr};

#[test]
fn parses_imports_ids_bindings_and_children() {
    let document = parse_document(
        r##"
        import QtQuick 2.15
        import QtQml.Models 2.15

        Rectangle {
            id: root
            width: 400
            height: width / 2
            color: "#334455"

            property int count: 0
            readonly property string title: "Parser"
            signal add(int amount)
            function double(value) { return value * 2; }

            Rectangle {
                id: child
                anchors.centerIn: parent
            }
        }
        "##,
    )
    .unwrap();
    assert_eq!(document.imports.len(), 2);
    assert_eq!(document.root.type_name, "Rectangle");
    assert_eq!(document.root.children.len(), 1);
    assert_eq!(document.root.properties.len(), 2);
    assert_eq!(document.root.signals[0].parameters, vec!["amount"]);
    assert_eq!(document.root.functions[0].name, "double");
    assert_eq!(
        document.root.assignment("height").unwrap().value,
        ValueExpr::Binding("width / 2".into())
    );
    assert_eq!(document.root.children[0].type_name, "Rectangle");
}

#[test]
fn parses_object_arrays_and_nested_components() {
    let document = parse_document(
        r##"
        Item {
            property var states: [
                State { name: "a" },
                State { name: "b" }
            ]
            Component {
                id: delegate
                Rectangle { width: 10; height: 10 }
            }
            componentHolder: Rectangle { color: "red" }
        }
        "##,
    )
    .unwrap();
    assert_eq!(document.root.children.len(), 1);
    let states = document
        .root
        .properties
        .iter()
        .find(|property| property.name == "states")
        .and_then(|property| property.default.as_ref())
        .unwrap();
    match states {
        ValueExpr::Array(items) => assert_eq!(items.len(), 2),
        other => panic!("expected array, got {other:?}"),
    }
    assert!(document
        .root
        .children
        .iter()
        .any(|child| child.type_name == "Component"));
    assert!(matches!(
        document.root.assignment("componentHolder").unwrap().value,
        ValueExpr::Object(_)
    ));
}

#[test]
fn parses_multiline_ternary_bindings() {
    let document = parse_document(
        r##"
        Rectangle {
            property color accent: count > 5 ? "green"
                                 : count < 0 ? "red"
                                 : "blue"
            property int count: 0
        }
        "##,
    )
    .unwrap();
    let binding = document
        .root
        .properties
        .iter()
        .find(|property| property.name == "accent")
        .and_then(|property| property.default.as_ref())
        .unwrap();
    match binding {
        ValueExpr::Binding(source) => {
            assert!(source.contains("count > 5"));
            assert!(source.contains("count < 0"));
            assert!(source.contains("\"blue\""));
        }
        other => panic!("expected binding, got {other:?}"),
    }
}

#[test]
fn comments_after_bindings_do_not_extend_the_expression() {
    let document = parse_document(
        r##"
        Rectangle {
            color: "#123456"

            // A comment after a binding.
            property int count: 1
        }
        "##,
    )
    .unwrap();
    assert_eq!(
        document.root.assignment("color").unwrap().value,
        ValueExpr::Binding("\"#123456\"".into())
    );
    assert_eq!(document.root.properties.len(), 1);
}

#[test]
fn trailing_comments_after_values_do_not_break_following_members() {
    let document = parse_document(
        r##"
        Rectangle {
            color: "#123456" // trailing note
            width: 120
            Text { text: "hi" } // child note
            height: 40
        }
        "##,
    )
    .unwrap();
    assert_eq!(
        document.root.assignment("color").unwrap().value,
        ValueExpr::Binding("\"#123456\" // trailing note".into())
    );
    assert_eq!(
        document.root.assignment("width").unwrap().value,
        ValueExpr::Binding("120".into())
    );
    assert_eq!(
        document.root.assignment("height").unwrap().value,
        ValueExpr::Binding("40".into())
    );
    assert_eq!(document.root.children.len(), 1);
}

#[test]
fn reports_parse_errors() {
    let error = parse_document("Rectangle { width: 10 ").unwrap_err();
    assert!(error.to_string().contains("unterminated"));
}
