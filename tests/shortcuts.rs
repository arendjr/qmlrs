#![cfg(feature = "engine")]

use qmlrs::{QmlEngine, Value};

fn load(source: &str) -> (QmlEngine, qmlrs::QmlObject) {
    let mut engine = QmlEngine::new();
    let root = engine.load_str_with_base(source, ".").expect("QML loads");
    (engine, root)
}

#[test]
fn shortcut_matches_sequences_modifiers_and_enabled_state() {
    let (mut engine, root) = load(
        r##"import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: root
    property int normal: 0
    property int repeated: 0
    property int disabled: 0
    property int listed: 0
    property bool allowed: true

    Shortcut {
        sequence: "Ctrl+K"
        onActivated: root.normal += 1
    }
    Shortcut {
        sequence: "Ctrl+J"
        autoRepeat: false
        onActivated: root.repeated += 1
    }
    Shortcut {
        sequence: "Ctrl+M"
        enabled: root.allowed
        onActivated: root.disabled += 1
    }
    Shortcut {
        sequences: ["Ctrl+Alt+1", "Ctrl+Alt+2"]
        onActivated: root.listed += 1
    }
}
"##,
    );

    assert!(engine
        .handle_shortcut("k", false, true, false, false, false)
        .unwrap());
    assert_eq!(engine.get_property(&root, "normal"), Value::Number(1.0));
    assert!(!engine
        .handle_shortcut("k", true, true, false, false, false)
        .unwrap());
    assert!(!engine
        .handle_shortcut("k", false, false, false, false, false)
        .unwrap());

    assert!(!engine
        .handle_shortcut("j", false, true, false, false, true)
        .unwrap());
    assert!(engine
        .handle_shortcut("j", false, true, false, false, false)
        .unwrap());
    assert_eq!(engine.get_property(&root, "repeated"), Value::Number(1.0));

    engine.set_property(&root, "allowed", false).unwrap();
    assert!(!engine
        .handle_shortcut("m", false, true, false, false, false)
        .unwrap());
    engine.set_property(&root, "allowed", true).unwrap();
    assert!(engine
        .handle_shortcut("M", false, true, false, false, false)
        .unwrap());
    assert_eq!(engine.get_property(&root, "disabled"), Value::Number(1.0));

    assert!(engine
        .handle_shortcut("1", false, true, true, false, false)
        .unwrap());
    assert!(engine
        .handle_shortcut("2", false, true, true, false, false)
        .unwrap());
    assert_eq!(engine.get_property(&root, "listed"), Value::Number(2.0));
}

#[test]
fn ambiguous_shortcuts_emit_activated_ambiguously() {
    let (mut engine, root) = load(
        r##"import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: root
    property int activated: 0
    property int ambiguous: 0

    Shortcut {
        sequence: "Ctrl+Shift+X"
        onActivated: root.activated += 1
        onActivatedAmbiguously: root.ambiguous += 1
    }
    Shortcut {
        sequence: "Ctrl+Shift+X"
        onActivated: root.activated += 1
        onActivatedAmbiguously: root.ambiguous += 1
    }
}
"##,
    );

    assert!(engine
        .handle_shortcut("x", true, true, false, false, false)
        .unwrap());
    assert_eq!(engine.get_property(&root, "activated"), Value::Number(0.0));
    assert_eq!(engine.get_property(&root, "ambiguous"), Value::Number(2.0));
}
