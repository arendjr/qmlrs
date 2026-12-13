#![cfg(feature = "engine")]

use std::time::Duration;

use qmlrs::{Color, QmlEngine, Value};

fn child_with_id(root: &qmlrs::QmlObject, id: &str) -> qmlrs::QmlObject {
    root.children()
        .into_iter()
        .find(|child| child.id().as_deref() == Some(id))
        .unwrap_or_else(|| panic!("child with id '{id}'"))
}

#[test]
fn state_when_applies_the_first_matching_state_and_reverts() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                id: root
                width: 300
                height: 200
                property bool flag: false
                Rectangle {
                    id: box
                    width: 10
                    height: 10
                    color: "red"
                }
                states: [
                    State {
                        name: "first"
                        when: root.flag
                        PropertyChanges { target: box; width: 100 }
                    },
                    State {
                        name: "second"
                        when: root.flag
                        PropertyChanges { target: box; width: 200 }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");
    assert_eq!(
        engine.get_property(&root, "state"),
        Value::String(String::new())
    );
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(10.0));

    engine.set_property(&root, "flag", true).unwrap();
    assert_eq!(
        engine.get_property(&root, "state"),
        Value::String("first".into())
    );
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(100.0));

    engine.set_property(&root, "flag", false).unwrap();
    assert_eq!(
        engine.get_property(&root, "state"),
        Value::String(String::new())
    );
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(10.0));
}

#[test]
fn state_extend_inherits_and_overrides_changes() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Rectangle {
                    id: box
                    width: 10
                    height: 10
                    color: "red"
                }
                states: [
                    State {
                        name: "base"
                        PropertyChanges {
                            target: box
                            width: 100
                            color: "green"
                        }
                    },
                    State {
                        name: "child"
                        extend: "base"
                        PropertyChanges {
                            target: box
                            height: 50
                            color: "blue"
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "state", "child").unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(100.0));
    assert_eq!(engine.get_property(&box_, "height"), Value::Number(50.0));
    assert_eq!(
        engine.get_property(&box_, "color"),
        Value::Color(Color::from_rgba8(0, 0, 255, 255))
    );

    engine.set_property(&root, "state", "").unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(10.0));
    assert_eq!(engine.get_property(&box_, "height"), Value::Number(10.0));
    assert_eq!(
        engine.get_property(&box_, "color"),
        Value::Color(Color::from_rgba8(255, 0, 0, 255))
    );

    engine.set_property(&root, "state", "base").unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(100.0));
    assert_eq!(engine.get_property(&box_, "height"), Value::Number(10.0));
}

#[test]
fn state_change_scripts_run_on_entry_and_follow_extend() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                id: root
                width: 300
                height: 200
                property int runs: 0
                property string log: ""
                states: [
                    State {
                        name: "one"
                        StateChangeScript {
                            name: "first"
                            script: {
                                root.runs += 1
                            }
                        }
                    },
                    State {
                        name: "two"
                        extend: "one"
                        StateChangeScript {
                            name: "second"
                            source: "root.log = 'two'; root.runs += 10"
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();

    assert_eq!(engine.get_property(&root, "runs"), Value::Number(0.0));
    engine.set_property(&root, "state", "one").unwrap();
    assert_eq!(engine.get_property(&root, "runs"), Value::Number(1.0));

    engine.set_property(&root, "state", "two").unwrap();
    assert_eq!(engine.get_property(&root, "runs"), Value::Number(12.0));
    assert_eq!(
        engine.get_property(&root, "log"),
        Value::String("two".into())
    );

    engine.set_property(&root, "state", "").unwrap();
    assert_eq!(engine.get_property(&root, "runs"), Value::Number(12.0));
}

#[test]
fn property_changes_stay_reactive_while_the_state_is_active() {
    use std::time::Duration;

    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                id: root
                width: 300
                height: 200
                property int baseWidth: 40
                property bool wide: false
                Rectangle {
                    id: box
                    width: root.baseWidth
                    height: 10
                }
                states: [
                    State {
                        name: "wide"
                        when: root.wide
                        PropertyChanges { target: box; width: root.baseWidth * 2 }
                    }
                ]
                transitions: [
                    Transition {
                        from: "*"
                        to: "wide"
                        NumberAnimation {
                            property: "width"
                            duration: 100
                            easing: Easing.Linear
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    assert_eq!(engine.get_property(&box_, "width"), Value::Number(40.0));
    engine.set_property(&root, "wide", true).unwrap();
    engine.advance(Duration::from_millis(120)).unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(80.0));

    engine.set_property(&root, "baseWidth", 60).unwrap();
    assert_eq!(
        engine.get_property(&box_, "width"),
        Value::Number(120.0),
        "PropertyChanges must re-evaluate while the state is active"
    );

    engine.set_property(&root, "wide", false).unwrap();
    assert_eq!(
        engine.get_property(&box_, "width"),
        Value::Number(60.0),
        "leaving the state must restore the original binding"
    );
    engine.set_property(&root, "baseWidth", 25).unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(25.0));
}

#[test]
fn property_changes_can_restore_without_keeping_a_binding() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                id: root
                width: 300
                height: 200
                property int baseWidth: 40
                Rectangle {
                    id: box
                    width: root.baseWidth
                    height: 10
                }
                states: [
                    State {
                        name: "pinned"
                        PropertyChanges {
                            target: box
                            width: root.baseWidth * 3
                            restoreEntryValues: false
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "state", "pinned").unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(120.0));
    engine.set_property(&root, "baseWidth", 50).unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(150.0));

    engine.set_property(&root, "state", "").unwrap();
    assert_eq!(
        engine.get_property(&box_, "width"),
        Value::Number(150.0),
        "restoreEntryValues: false must keep the value and stop state updates"
    );
    engine.set_property(&root, "baseWidth", 10).unwrap();
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(150.0));
}

#[test]
fn state_changes_apply_and_restore_properties() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Rectangle {
                    id: box
                    x: 10
                    y: 10
                    width: 50
                    height: 50
                    color: "#ff0000"
                }
                states: [
                    State {
                        name: "moved"
                        PropertyChanges {
                            target: box
                            x: 120
                            width: 90
                            color: "#00ff00"
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(10.0));

    engine.set_property(&root, "state", "moved").unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(120.0));
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(90.0));
    assert_eq!(
        engine.get_property(&box_, "color"),
        Value::Color(Color::from_rgba8(0, 255, 0, 255))
    );

    engine.set_property(&root, "state", "").unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(10.0));
    assert_eq!(engine.get_property(&box_, "width"), Value::Number(50.0));
    assert_eq!(
        engine.get_property(&box_, "color"),
        Value::Color(Color::from_rgba8(255, 0, 0, 255))
    );
}

#[test]
fn transition_animates_between_states() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Rectangle {
                    id: box
                    x: 0
                    width: 50
                    height: 50
                    color: "#ff0000"
                }
                states: [
                    State {
                        name: "moved"
                        PropertyChanges {
                            target: box
                            x: 100
                            color: "#0000ff"
                        }
                    }
                ]
                transitions: [
                    Transition {
                        from: "*"
                        to: "moved"
                        NumberAnimation {
                            property: "x"
                            duration: 100
                            easing: Easing.Linear
                        }
                        ColorAnimation {
                            property: "color"
                            duration: 100
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "state", "moved").unwrap();
    assert_eq!(
        engine.get_property(&box_, "x"),
        Value::Number(0.0),
        "the transition should start at the current value"
    );

    engine.advance(Duration::from_millis(50)).unwrap();
    let x = engine.get_property(&box_, "x").as_f64().unwrap();
    assert!(x > 10.0 && x < 90.0, "expected an intermediate x, got {x}");
    let Value::Color(color) = engine.get_property(&box_, "color") else {
        panic!("expected a color");
    };
    assert!(color.b > 0.2 && color.r > 0.2, "expected a blended color");

    engine.advance(Duration::from_millis(80)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(100.0));
    let Value::Color(color) = engine.get_property(&box_, "color") else {
        panic!("expected a color");
    };
    assert!(color.b > 0.95 && color.r < 0.05, "expected the end color");
}

#[test]
fn transition_animates_back_to_the_base_state() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Rectangle {
                    id: box
                    x: 20
                    width: 50
                    height: 50
                    color: "red"
                }
                states: [
                    State {
                        name: "moved"
                        PropertyChanges { target: box; x: 180 }
                    }
                ]
                transitions: [
                    Transition {
                        from: "*"
                        to: "*"
                        NumberAnimation {
                            property: "x"
                            duration: 100
                            easing: Easing.Linear
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "state", "moved").unwrap();
    engine.advance(Duration::from_millis(120)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(180.0));

    engine.set_property(&root, "state", "").unwrap();
    assert_eq!(
        engine.get_property(&box_, "x"),
        Value::Number(180.0),
        "the return transition should start at the state value"
    );
    engine.advance(Duration::from_millis(50)).unwrap();
    let x = engine.get_property(&box_, "x").as_f64().unwrap();
    assert!(x > 30.0 && x < 170.0, "expected an intermediate x, got {x}");
    engine.advance(Duration::from_millis(80)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(20.0));
}

#[test]
fn behavior_animates_property_assignments() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Rectangle {
                    id: box
                    x: 0
                    width: 50
                    height: 50
                    color: "red"
                    Behavior on x {
                        NumberAnimation {
                            duration: 100
                            easing: Easing.Linear
                        }
                    }
                }
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&box_, "x", 80).unwrap();
    assert_eq!(
        engine.get_property(&box_, "x"),
        Value::Number(0.0),
        "Behavior should defer the assignment"
    );
    engine.advance(Duration::from_millis(50)).unwrap();
    let x = engine.get_property(&box_, "x").as_f64().unwrap();
    assert!(x > 10.0 && x < 70.0, "expected an intermediate x, got {x}");
    engine.advance(Duration::from_millis(80)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(80.0));
}

#[test]
fn behavior_keeps_bindings_reactive() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                property int targetX: 0
                Rectangle {
                    id: box
                    x: targetX
                    width: 50
                    height: 50
                    color: "red"
                    Behavior on x {
                        NumberAnimation {
                            duration: 100
                            easing: Easing.Linear
                        }
                    }
                }
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "targetX", 90).unwrap();
    engine.advance(Duration::from_millis(120)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(90.0));

    engine.set_property(&root, "targetX", 30).unwrap();
    engine.advance(Duration::from_millis(120)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(30.0));
}

#[test]
fn leaving_a_state_restores_a_binding() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                property int baseX: 10
                Rectangle {
                    id: box
                    x: baseX
                    width: 50
                    height: 50
                    color: "red"
                }
                states: [
                    State {
                        name: "moved"
                        PropertyChanges { target: box; x: 150 }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "state", "moved").unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(150.0));

    engine.set_property(&root, "state", "").unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(10.0));

    engine.set_property(&root, "baseX", 55).unwrap();
    assert_eq!(
        engine.get_property(&box_, "x"),
        Value::Number(55.0),
        "the binding should be reactive again after leaving the state"
    );
}

#[test]
fn transition_property_lists_and_sequential_groups() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Rectangle {
                    id: box
                    x: 0
                    y: 0
                    width: 50
                    height: 50
                    color: "red"
                }
                states: [
                    State {
                        name: "moved"
                        PropertyChanges { target: box; x: 100; y: 100 }
                    }
                ]
                transitions: [
                    Transition {
                        SequentialAnimation {
                            NumberAnimation {
                                properties: "x"
                                duration: 100
                                easing: Easing.Linear
                            }
                            NumberAnimation {
                                properties: "y"
                                duration: 100
                                easing: Easing.Linear
                            }
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "state", "moved").unwrap();
    engine.advance(Duration::from_millis(50)).unwrap();
    let x = engine.get_property(&box_, "x").as_f64().unwrap();
    assert!(x > 10.0 && x < 90.0, "expected x to animate first, got {x}");
    assert_eq!(
        engine.get_property(&box_, "y"),
        Value::Number(0.0),
        "the sequential y animation must not start yet"
    );

    engine.advance(Duration::from_millis(100)).unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(100.0));
    let y = engine.get_property(&box_, "y").as_f64().unwrap();
    assert!(y > 10.0 && y < 90.0, "expected y to animate next, got {y}");

    engine.advance(Duration::from_millis(100)).unwrap();
    assert_eq!(engine.get_property(&box_, "y"), Value::Number(100.0));
}

#[test]
fn state_changes_can_target_other_items_and_skip_restoration() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Rectangle {
                    id: box
                    x: 0
                    width: 50
                    height: 50
                    color: "red"
                }
                states: [
                    State {
                        name: "pinned"
                        PropertyChanges {
                            target: box
                            x: 75
                            restoreEntryValues: false
                        }
                    }
                ]
            }
            "##,
        )
        .unwrap();
    let box_ = child_with_id(&root, "box");

    engine.set_property(&root, "state", "pinned").unwrap();
    assert_eq!(engine.get_property(&box_, "x"), Value::Number(75.0));
    engine.set_property(&root, "state", "").unwrap();
    assert_eq!(
        engine.get_property(&box_, "x"),
        Value::Number(75.0),
        "restoreEntryValues: false should keep the state value"
    );
}
