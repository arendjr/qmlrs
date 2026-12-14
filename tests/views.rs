#![cfg(feature = "engine")]

use qmlrs::{InputKind, QmlEngine, SceneItem};

fn wheel_sample() -> (QmlEngine, qmlrs::QmlObject) {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"import QtQuick 2.15
Rectangle {
    id: root
    width: 120
    height: 80

    Flickable {
        id: flick
        width: 100
        height: 60
        Column {
            width: 100
            Repeater {
                model: 6
                delegate: Rectangle {
                    width: 100
                    height: 30
                    color: "#336699"
                }
            }
        }
    }
}"##,
        )
        .unwrap();
    let flick = root
        .children()
        .into_iter()
        .find(|child| child.id().as_deref() == Some("flick"))
        .expect("flickable");
    (engine, flick)
}

fn blue_row_top(engine: &mut QmlEngine) -> f32 {
    engine
        .scene()
        .items
        .iter()
        .filter_map(|item| match item {
            SceneItem::Rect { color, bounds, .. } if color.b > 0.5 => Some(bounds.y),
            _ => None,
        })
        .fold(f32::INFINITY, f32::min)
}

#[test]
fn positioners_report_implicit_sizes() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"import QtQuick 2.15
Rectangle {
    width: 100
    height: 100

    Column {
        id: column
        spacing: 10
        Rectangle { width: 40; height: 20 }
        Rectangle { width: 30; height: 20 }
        Rectangle { width: 50; height: 20 }
    }

    Row {
        id: row
        spacing: 5
        Rectangle { width: 10; height: 40 }
        Rectangle { width: 20; height: 30 }
    }
}"##,
        )
        .unwrap();
    let _ = engine.scene();
    let column = root
        .children()
        .into_iter()
        .find(|child| child.id().as_deref() == Some("column"))
        .expect("column");
    let row = root
        .children()
        .into_iter()
        .find(|child| child.id().as_deref() == Some("row"))
        .expect("row");
    assert_eq!(
        engine.get_property(&column, "implicitHeight").as_f64(),
        Some(80.0)
    );
    assert_eq!(
        engine.get_property(&column, "implicitWidth").as_f64(),
        Some(50.0)
    );
    assert_eq!(
        engine.get_property(&row, "implicitWidth").as_f64(),
        Some(35.0)
    );
    assert_eq!(
        engine.get_property(&row, "implicitHeight").as_f64(),
        Some(40.0)
    );

    // Implicit sizes follow content changes on subsequent layouts.
    engine.set_property(&column, "spacing", 20.0).unwrap();
    let _ = engine.scene();
    assert_eq!(
        engine.get_property(&column, "implicitHeight").as_f64(),
        Some(100.0)
    );
}

#[test]
fn flickable_wheel_scrolls_children_and_clamps_to_content() {
    let (mut engine, flick) = wheel_sample();
    let scene = engine.scene();
    let area = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == flick.node_id() && area.kind == InputKind::Flickable)
        .cloned()
        .expect("flickable input area");
    assert_eq!(area.content_height, 180.0);
    assert_eq!(blue_row_top(&mut engine), 0.0);

    assert!(engine.pointer_wheel(50.0, 30.0, -2.0).unwrap());
    assert_eq!(engine.get_property(&flick, "contentY").as_f64(), Some(96.0));
    assert_eq!(blue_row_top(&mut engine), -96.0);

    // Further scrolling clamps at the content extent, then reports that it
    // could not consume the wheel event so an enclosing scroller can.
    assert!(engine.pointer_wheel(50.0, 30.0, -10.0).unwrap());
    assert_eq!(
        engine.get_property(&flick, "contentY").as_f64(),
        Some(120.0)
    );
    assert!(!engine.pointer_wheel(50.0, 30.0, -1.0).unwrap());
}

#[test]
fn flickable_drag_scrolls_content_and_clamps() {
    let (mut engine, flick) = wheel_sample();
    assert!(engine.pointer_pressed(50.0, 30.0).unwrap());
    assert!(engine.pointer_moved(50.0, 10.0).unwrap());
    assert_eq!(engine.get_property(&flick, "contentY").as_f64(), Some(20.0));

    // Dragging far past the end clamps instead of leaving a gap.
    assert!(engine.pointer_moved(50.0, -500.0).unwrap());
    assert_eq!(
        engine.get_property(&flick, "contentY").as_f64(),
        Some(120.0)
    );
    assert!(engine.pointer_released(50.0, -500.0).unwrap());

    // Releasing ends the drag: further movement must not scroll.
    engine.pointer_moved(50.0, 100.0).unwrap();
    assert_eq!(
        engine.get_property(&flick, "contentY").as_f64(),
        Some(120.0)
    );
}

#[test]
fn repeater_delegates_see_enclosing_component_ids() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"import QtQuick 2.15
Rectangle {
    id: root
    width: 100
    height: 100
    property var values: [1, 2]
    property string shade: "#ff0000"
    Repeater {
        model: root.values
        delegate: Rectangle {
            width: 10
            height: 10
            color: root.shade
        }
    }
}"##,
        )
        .unwrap();
    let scene = engine.scene_shared();
    assert!(scene.items.iter().any(|item| matches!(
        item,
        qmlrs::SceneItem::Rect { color, .. } if color.r > 0.5 && color.g < 0.1
    )));
}

#[test]
fn tree_view_renders_depth_first_rows() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"import QtQuick 2.15
Rectangle {
    width: 200
    height: 100
    TreeView {
        anchors.fill: parent
        indentation: 12
        model: [
            { label: "root", depth: 0 },
            { label: "child", depth: 1 }
        ]
        delegate: Rectangle {
            width: 200
            height: 20
            color: "#00000000"
            Text {
                x: modelData.depth * 12
                text: modelData.label
            }
        }
    }
}"##,
        )
        .unwrap();
    let scene = engine.scene_shared();
    let texts: Vec<(&str, f32, f32)> = scene
        .items
        .iter()
        .filter_map(|item| match item {
            qmlrs::SceneItem::Text { text, .. } => {
                Some((text.text.as_str(), text.bounds.x, text.bounds.y))
            }
            _ => None,
        })
        .collect();
    let root = texts
        .iter()
        .find(|(text, _, _)| *text == "root")
        .expect("root row");
    let child = texts
        .iter()
        .find(|(text, _, _)| *text == "child")
        .expect("child row");
    assert_eq!(root.1, 0.0);
    assert_eq!(child.1, 12.0);
    assert!(child.2 > root.2, "rows were not stacked vertically");
}

#[test]
fn file_component_used_as_delegate_keeps_nested_repeater_scope() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("Widget.qml"),
        r##"import QtQuick 2.15
Rectangle {
    id: root
    width: 100
    height: 30
    property string shade: "#ff0000"
    property var values: [1, 2]
    Repeater {
        model: root.values
        delegate: Rectangle {
            width: 10
            height: 10
            color: root.shade
        }
    }
}"##,
    )
    .unwrap();
    std::fs::write(
        directory.path().join("Main.qml"),
        r##"import QtQuick 2.15
Rectangle {
    width: 200
    height: 100
    ListView {
        width: 200
        height: 100
        model: [1]
        delegate: Widget { }
    }
}"##,
    )
    .unwrap();
    let mut engine = QmlEngine::new();
    engine.add_import_path(directory.path());
    let result = engine.load_file(directory.path().join("Main.qml"));
    assert!(result.is_ok(), "load failed: {:?}", result.err());
    let scene = engine.scene_shared();
    assert!(scene.items.iter().any(|item| matches!(
        item,
        qmlrs::SceneItem::Rect { color, .. } if color.r > 0.5 && color.g < 0.1
    )));
}
