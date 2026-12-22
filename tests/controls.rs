#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{Color, InputKind, QmlEngine, QmlObject, SceneItem, Value};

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

fn find_child_of_type(node: &QmlObject, type_name: &str) -> Option<QmlObject> {
    node.children()
        .into_iter()
        .find(|child| child.type_name() == type_name)
}

fn scene_text(engine: &mut QmlEngine, value: &str) -> Option<qmlrs::SceneText> {
    engine.scene().items.iter().find_map(|item| match item {
        SceneItem::Text { text, .. } if text.text == value => Some(text.clone()),
        _ => None,
    })
}

fn input_center(engine: &mut QmlEngine, node: &QmlObject) -> (f32, f32, qmlrs::Rect) {
    let scene = engine.scene();
    let area = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == node.node_id())
        .expect("input area");
    let bounds = area.bounds;
    (bounds.center_x(), bounds.center_y(), bounds)
}

fn click_node(engine: &mut QmlEngine, node: &QmlObject) {
    let (x, y, _) = input_center(engine, node);
    engine.pointer_pressed(x, y).unwrap();
    engine.pointer_released(x, y).unwrap();
}

#[test]
fn controls_render_and_respond_to_input() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Rectangle {
                id: page
                width: 420
                height: 260
                color: "#202326"
                property int clicks: 0
                property bool checkboxChecked: false
                property string acceptedText: ""

                Column {
                    x: 20
                    y: 20
                    spacing: 8
                    Label { id: title; text: "Hello Controls" }
                    Button {
                        id: button
                        text: "Run"
                        onClicked: page.clicks += 1
                    }
                    CheckBox {
                        id: check
                        text: "Enable"
                        onToggled: page.checkboxChecked = checked
                    }
                    TextField {
                        id: field
                        width: 180
                        placeholderText: "Name"
                        onAccepted: page.acceptedText = text
                    }
                }
            }
            "##,
        )
        .unwrap();

    let title = find_by_id(&root, "title").unwrap();
    let button = find_by_id(&root, "button").unwrap();
    let check = find_by_id(&root, "check").unwrap();
    let field = find_by_id(&root, "field").unwrap();

    assert_eq!(
        engine.get_property(&title, "text"),
        Value::String("Hello Controls".into())
    );
    assert!(scene_text(&mut engine, "Hello Controls").is_some());
    assert!(scene_text(&mut engine, "Run").is_some());
    assert!(scene_text(&mut engine, "Enable").is_some());
    assert!(
        scene_text(&mut engine, "Name").is_some(),
        "placeholder text was not painted"
    );

    let button_mouse = find_child_of_type(&button, "MouseArea").unwrap();
    let (_, _, bounds) = input_center(&mut engine, &button_mouse);
    assert!(
        bounds.width >= 80.0 && bounds.height >= 32.0,
        "button did not use its implicit size: {bounds:?}"
    );

    click_node(&mut engine, &button_mouse);
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(1.0));

    let check_mouse = find_child_of_type(&check, "MouseArea").unwrap();
    click_node(&mut engine, &check_mouse);
    assert_eq!(engine.get_property(&check, "checked"), Value::Bool(true));
    assert_eq!(
        engine.get_property(&root, "checkboxChecked"),
        Value::Bool(true)
    );
    click_node(&mut engine, &check_mouse);
    assert_eq!(engine.get_property(&check, "checked"), Value::Bool(false));

    let input = find_child_of_type(&field, "TextInput").unwrap();
    let (x, y, _) = input_center(&mut engine, &input);
    engine.pointer_pressed(x, y).unwrap();
    engine.pointer_released(x, y).unwrap();
    assert_eq!(
        engine.get_property(&input, "activeFocus"),
        Value::Bool(true)
    );
    assert!(engine.insert_text("Ada").unwrap());
    assert_eq!(
        engine.get_property(&field, "text"),
        Value::String("Ada".into())
    );
    assert!(engine.handle_key("Return").unwrap());
    assert_eq!(
        engine.get_property(&root, "acceptedText"),
        Value::String("Ada".into())
    );

    engine.invoke(&field, "clear", &[]).unwrap();
    assert_eq!(
        engine.get_property(&field, "text"),
        Value::String(String::new())
    );
}

#[test]
fn disabled_controls_do_not_receive_pointer_input() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            Item {
                width: 200
                height: 80
                property int clicks: 0
                Button {
                    id: button
                    x: 20
                    y: 20
                    enabled: false
                    text: "Disabled"
                    onClicked: clicks += 1
                }
            }
            "##,
        )
        .unwrap();
    let button = find_by_id(&root, "button").unwrap();
    let mouse = find_child_of_type(&button, "MouseArea").unwrap();
    let scene = engine.scene();
    assert!(
        !scene
            .input_areas
            .iter()
            .any(|area| area.node_id == mouse.node_id() && area.kind == InputKind::MouseArea),
        "disabled button still registered a MouseArea input area"
    );
    assert!(!engine.pointer_pressed(30.0, 30.0).unwrap());
    assert!(!engine.pointer_released(30.0, 30.0).unwrap());
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(0.0));
}

#[test]
fn controls_support_palette_overrides_and_system_palette() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                width: 260
                height: 120
                SystemPalette { id: systemPalette }
                Button {
                    id: button
                    text: "Themed"
                    palette.buttonText: "#ff0000"
                    palette.button: "#00ff00"
                }
                property color systemWindow: systemPalette.window
                property color systemText: systemPalette.windowText
                property color buttonWindow: button.palette.window
            }
            "##,
        )
        .unwrap();
    let button = find_by_id(&root, "button").unwrap();
    let Value::Color(button_window) = engine.get_property(&root, "buttonWindow") else {
        panic!("buttonWindow is not a color");
    };
    let Value::Color(system_window) = engine.get_property(&root, "systemWindow") else {
        panic!("systemWindow is not a color");
    };
    assert_eq!(
        button_window, system_window,
        "Control palette should default to the system palette"
    );
    let Value::Color(system_text) = engine.get_property(&root, "systemText") else {
        panic!("systemText is not a color");
    };
    assert_ne!(
        system_window, system_text,
        "system palette should have contrasting window text"
    );

    let text = scene_text(&mut engine, "Themed").expect("button label");
    assert_eq!(
        text.color,
        Color::from_rgba8(0xff, 0x00, 0x00, 255),
        "palette.buttonText override did not reach the label"
    );
    let scene = engine.scene();
    let background = scene.items.iter().find_map(|item| match item {
        SceneItem::Rect { color, .. } if *color == Color::from_rgba8(0x00, 0xff, 0x00, 255) => {
            Some(*color)
        }
        _ => None,
    });
    assert_eq!(
        background,
        Some(Color::from_rgba8(0x00, 0xff, 0x00, 255)),
        "palette.button override did not reach the background"
    );
    let _ = button;
}

#[test]
fn tab_traversal_focuses_controls_and_space_activates_them() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                width: 300
                height: 180
                property int clicks: 0
                Button {
                    id: button
                    x: 10
                    y: 10
                    text: "First"
                    onClicked: clicks += 1
                }
                CheckBox {
                    id: check
                    x: 10
                    y: 50
                    text: "Second"
                }
                TextField {
                    id: field
                    x: 10
                    y: 90
                    width: 160
                }
            }
            "##,
        )
        .unwrap();
    let button = find_by_id(&root, "button").unwrap();
    let check = find_by_id(&root, "check").unwrap();
    let field = find_by_id(&root, "field").unwrap();
    let input = find_child_of_type(&field, "TextInput").unwrap();

    assert!(engine.handle_key("Tab").unwrap());
    assert_eq!(
        engine.get_property(&button, "activeFocus"),
        Value::Bool(true),
        "Tab did not focus the first button"
    );
    assert!(engine.handle_key("Space").unwrap());
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(1.0));

    assert!(engine.handle_key("Tab").unwrap());
    assert_eq!(
        engine.get_property(&check, "activeFocus"),
        Value::Bool(true),
        "Tab did not move focus to the check box"
    );
    assert!(engine.handle_key("Space").unwrap());
    assert_eq!(engine.get_property(&check, "checked"), Value::Bool(true));

    assert!(engine.handle_key("Tab").unwrap());
    assert_eq!(
        engine.get_property(&input, "activeFocus"),
        Value::Bool(true),
        "Tab did not move focus to the text field"
    );
    assert!(engine.insert_text("x").unwrap());
    assert_eq!(
        engine.get_property(&field, "text"),
        Value::String("x".into())
    );

    assert!(engine
        .handle_key_with_modifiers("Tab", true, false)
        .unwrap());
    assert_eq!(
        engine.get_property(&check, "activeFocus"),
        Value::Bool(true),
        "Shift+Tab did not move focus backwards"
    );
}

#[test]
fn checkbox_internal_layout_follows_its_implicit_size() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                width: 240
                height: 80
                CheckBox {
                    id: check
                    x: 20
                    y: 20
                    text: "Accent border"
                }
            }
            "##,
        )
        .unwrap();
    let check = find_by_id(&root, "check").unwrap();
    let indicator = find_child_of_type(&check, "Rectangle").unwrap();
    let scene = engine.scene();
    let indicator_bounds = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Rect {
                node_id, bounds, ..
            } if *node_id == indicator.node_id() => Some(*bounds),
            _ => None,
        })
        .expect("checkbox indicator rectangle");
    let label_bounds = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Text { text, .. } if text.text == "Accent border" => Some(text.bounds),
            _ => None,
        })
        .expect("checkbox label text");
    assert!(
        (indicator_bounds.center_y() - 33.0).abs() < 1.0,
        "indicator was not centered in the checkbox: {indicator_bounds:?}"
    );
    assert!(
        (indicator_bounds.center_y() - label_bounds.center_y()).abs() < 1.0,
        "indicator and label are not vertically centered: {indicator_bounds:?} vs {label_bounds:?}"
    );
}
