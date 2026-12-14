#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{QmlEngine, QmlObject, SceneItem};

#[path = "fixtures/components-project/components.rs"]
mod fixture_components;

fn find_by_id(node: &QmlObject, id: &str) -> Option<QmlObject> {
    if node.id().as_deref() == Some(id) {
        return Some(node.clone());
    }
    for child in node.children() {
        if let Some(found) = find_by_id(&child, id) {
            return Some(found);
        }
    }
    None
}

fn scene_text(engine: &mut QmlEngine, value: &str) -> bool {
    engine.scene().items.iter().any(|item| {
        matches!(
            item,
            SceneItem::Text { text, .. } if text.text == value
        )
    })
}

#[test]
fn custom_component_builds_and_rebuilds_its_tree() {
    let mut engine = QmlEngine::new();
    fixture_components::install(&mut engine);
    let root = engine
        .load_file("tests/fixtures/components-project/Main.qml")
        .expect("custom component project loads");
    let badge = find_by_id(&root, "badge").expect("custom component instance");
    assert_eq!(badge.type_name(), "ShowCount");
    assert_eq!(
        engine.get_property(&badge, "count").as_f64(),
        Some(2.0),
        "custom component received the QML binding"
    );

    let generated = badge.children();
    assert_eq!(generated.len(), 1, "custom component generated one root");
    assert_eq!(generated[0].type_name(), "Rectangle");
    assert!(
        scene_text(&mut engine, "count=2"),
        "custom component did not render its initial tree"
    );

    // Changing a declared property rebuilds the declarative subtree.  This is
    // what lets editor overlays track typing, scrolling and theme changes.
    engine.set_property(&badge, "count", 9.0).unwrap();
    assert!(
        scene_text(&mut engine, "count=9"),
        "custom component did not rebuild after a property change"
    );
    assert!(
        !scene_text(&mut engine, "count=2"),
        "stale custom component tree is still rendered"
    );

    engine.set_property(&badge, "label", "total").unwrap();
    assert!(
        scene_text(&mut engine, "total=9"),
        "custom component did not rebuild after a second property change"
    );
}

#[test]
fn unknown_types_still_fail_without_a_registered_component() {
    let mut engine = QmlEngine::new();
    let error = engine
        .load_str("import QtQuick 2.15\nShowCount { }\n")
        .expect_err("unregistered custom component must fail");
    assert!(error.to_string().contains("ShowCount"), "{error}");
}
