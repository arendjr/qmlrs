#![cfg(all(feature = "engine", debug_assertions))]

use std::fs;
use std::path::Path;

use qmlrs::{Color, QmlEngine, Value};

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

#[test]
fn poll_hot_reload_reloads_changed_file_components() {
    let directory = tempfile::tempdir().unwrap();
    write(
        &directory.path().join("Card.qml"),
        r##"import QtQuick 2.15
Rectangle {
    property string label: "first"
    width: 120
    height: 40
    color: "#ff0000"
}"##,
    );
    write(
        &directory.path().join("Main.qml"),
        r##"import QtQuick 2.15
Item {
    width: 200
    height: 100
    Card { id: card }
}"##,
    );

    let mut engine = QmlEngine::new();
    engine
        .load_file(directory.path().join("Main.qml"))
        .expect("QML loads");
    let root = engine.root().unwrap();
    let card = root.children()[0].clone();
    assert_eq!(
        engine.get_property(&card, "label"),
        Value::String("first".into())
    );
    assert_eq!(
        engine.get_property(&card, "color"),
        Value::Color(Color::from_rgba8(255, 0, 0, 255))
    );

    write(
        &directory.path().join("Card.qml"),
        r##"import QtQuick 2.15
Rectangle {
    property string label: "second"
    width: 120
    height: 40
    color: "#00ff00"
}"##,
    );
    assert!(
        engine.poll_hot_reload().expect("hot reload succeeds"),
        "changed component should trigger a reload"
    );
    let root = engine.root().unwrap();
    let card = root.children()[0].clone();
    assert_eq!(
        engine.get_property(&card, "label"),
        Value::String("second".into())
    );
    assert_eq!(
        engine.get_property(&card, "color"),
        Value::Color(Color::from_rgba8(0, 255, 0, 255))
    );
    assert!(!engine.poll_hot_reload().expect("unchanged poll"));
}

#[test]
fn scene_refresh_picks_up_edited_root_file_automatically() {
    let directory = tempfile::tempdir().unwrap();
    let main = directory.path().join("Main.qml");
    write(
        &main,
        r##"import QtQuick 2.15
Item {
    width: 160
    height: 80
    property string label: "one"
    Rectangle { width: 40; height: 40; color: "#123456" }
}"##,
    );

    let mut engine = QmlEngine::new();
    engine.load_file(&main).expect("QML loads");
    assert_eq!(
        engine.get_property(&engine.root().unwrap(), "label"),
        Value::String("one".into())
    );

    write(
        &main,
        r##"import QtQuick 2.15
Item {
    width: 160
    height: 80
    property string label: "two words"
    Rectangle { width: 80; height: 80; color: "#654321" }
}"##,
    );
    let scene = engine.scene_shared();
    assert!(
        scene.items.iter().any(|item| matches!(
            item,
            qmlrs::SceneItem::Rect { color, .. } if color.r > 0.3
        )),
        "scene did not rebuild after a source edit"
    );
    assert_eq!(
        engine.get_property(&engine.root().unwrap(), "label"),
        Value::String("two words".into())
    );

    // An unchanged document is not reloaded again on the next frame.
    let root = engine.root().unwrap();
    let _ = engine.scene_shared();
    assert_eq!(engine.root().unwrap().node_id(), root.node_id());
}

#[test]
fn invalid_hot_reload_preserves_the_running_tree() {
    let directory = tempfile::tempdir().unwrap();
    let main = directory.path().join("Main.qml");
    write(
        &main,
        r##"import QtQuick 2.15
Item {
    width: 100
    height: 60
    property string label: "good"
}"##,
    );

    let mut engine = QmlEngine::new();
    engine.load_file(&main).expect("QML loads");
    let original = engine.root().unwrap();

    write(
        &main,
        r##"import QtQuick 2.15
Item {
    width: 100
    broken syntax here
"##,
    );
    assert!(
        engine.poll_hot_reload().is_err(),
        "syntax errors should fail the reload"
    );
    let root = engine.root().expect("old tree is preserved");
    assert_eq!(root.node_id(), original.node_id());
    assert_eq!(
        engine.get_property(&root, "label"),
        Value::String("good".into())
    );
    assert!(engine.take_status_message().is_some());

    // Fixing the file triggers another reload.
    write(
        &main,
        r##"import QtQuick 2.15
Item {
    width: 100
    height: 60
    property string label: "fixed"
}"##,
    );
    assert!(engine.poll_hot_reload().expect("fixed reload succeeds"));
    assert_eq!(
        engine.get_property(&engine.root().unwrap(), "label"),
        Value::String("fixed".into())
    );
}

#[test]
fn runtime_reload_errors_restore_the_last_good_components() {
    let directory = tempfile::tempdir().unwrap();
    write(
        &directory.path().join("Card.qml"),
        r##"import QtQuick 2.15
Rectangle {
    property string label: "good"
    width: 50
    height: 20
}"##,
    );
    write(
        &directory.path().join("Main.qml"),
        r##"import QtQuick 2.15
Item {
    width: 100
    height: 60
    Card { id: card }
}"##,
    );

    let mut engine = QmlEngine::new();
    engine
        .load_file(directory.path().join("Main.qml"))
        .expect("QML loads");
    let root = engine.root().unwrap();
    let card = root.children()[0].clone();
    assert_eq!(
        engine.get_property(&card, "label"),
        Value::String("good".into())
    );

    write(
        &directory.path().join("Card.qml"),
        r##"import QtQuick 2.15
Rectangle {
    property string label: "new"
    width: 50
    height: 20
    UnknownTypeThatCannotLoad { }
}"##,
    );
    assert!(
        engine.poll_hot_reload().is_err(),
        "unknown types should fail the reload"
    );
    let root = engine.root().expect("previous tree restored");
    let card = root.children()[0].clone();
    assert_eq!(
        engine.get_property(&card, "label"),
        Value::String("good".into())
    );
}

#[test]
fn hot_reload_can_be_disabled_and_forced() {
    let directory = tempfile::tempdir().unwrap();
    let main = directory.path().join("Main.qml");
    write(
        &main,
        r##"import QtQuick 2.15
Item {
    width: 100
    height: 60
    property string label: "one"
}"##,
    );

    let mut engine = QmlEngine::new();
    engine.load_file(&main).expect("QML loads");
    assert!(engine.hot_reload_enabled());
    engine.set_hot_reload(false);
    assert!(!engine.hot_reload_enabled());

    write(
        &main,
        r##"import QtQuick 2.15
Item {
    width: 100
    height: 60
    property string label: "two"
}"##,
    );
    assert!(!engine.poll_hot_reload().expect("disabled poll"));
    assert_eq!(
        engine.get_property(&engine.root().unwrap(), "label"),
        Value::String("one".into())
    );
    engine.reload().expect("forced reload succeeds");
    assert_eq!(
        engine.get_property(&engine.root().unwrap(), "label"),
        Value::String("two".into())
    );
}

#[test]
fn hot_reload_requires_a_source_file() {
    let mut engine = QmlEngine::new();
    engine.load_str("import QtQuick 2.15\nItem { }").unwrap();
    assert!(!engine.hot_reload_enabled());
    assert!(!engine.poll_hot_reload().unwrap());
    assert!(engine.reload().is_err());
}
