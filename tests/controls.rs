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
fn text_field_supports_clipboard_shortcuts_and_methods() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                width: 260
                height: 80
                TextField {
                    id: field
                    x: 10
                    y: 10
                    width: 220
                    text: "hello"
                }
            }
            "##,
        )
        .unwrap();
    let field = find_by_id(&root, "field").unwrap();
    let input = find_child_of_type(&field, "TextInput").unwrap();
    engine.focus_node(input.node_id()).unwrap();

    engine.invoke(&field, "selectAll", &[]).unwrap();
    engine.invoke(&field, "copy", &[]).unwrap();
    assert_eq!(engine.clipboard_text(), "hello");
    engine.invoke(&field, "cut", &[]).unwrap();
    assert_eq!(
        engine.get_property(&field, "text"),
        Value::String(String::new())
    );
    assert!(engine.handle_key_with_modifiers("v", false, true).unwrap());
    assert_eq!(
        engine.get_property(&field, "text"),
        Value::String("hello".into())
    );
    engine.set_clipboard_text("world");
    engine.invoke(&field, "selectAll", &[]).unwrap();
    engine.invoke(&field, "paste", &[]).unwrap();
    assert_eq!(
        engine.get_property(&field, "text"),
        Value::String("world".into())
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

#[test]
fn selection_range_text_and_tool_controls_respond_to_input() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                width: 460
                height: 420
                property int choice: 0
                property bool flag: false
                property string toolClicks: ""
                property int roundClicks: 0
                Column {
                    x: 20
                    y: 20
                    spacing: 10
                    Row {
                        spacing: 8
                        RadioButton {
                            id: radioA
                            text: "Small"
                            checked: choice === 0
                            onToggled: if (checked) choice = 0
                        }
                        RadioButton {
                            id: radioB
                            text: "Large"
                            checked: choice === 1
                            onToggled: if (checked) choice = 1
                        }
                    }
                    Switch {
                        id: flagSwitch
                        text: "Flag"
                        onToggled: flag = checked
                    }
                    Slider {
                        id: slider
                        width: 200
                        from: 0
                        to: 100
                        stepSize: 10
                        value: 40
                    }
                    ProgressBar {
                        id: progress
                        width: 200
                        from: 0
                        to: 100
                        value: slider.value
                    }
                    Row {
                        spacing: 8
                        ToolButton {
                            id: tool
                            text: "Tool"
                            onClicked: toolClicks = toolClicks + "t"
                        }
                        RoundButton {
                            id: round
                            text: "+"
                            checkable: true
                            onClicked: roundClicks += 1
                        }
                    }
                    TextArea {
                        id: area
                        width: 220
                        height: 72
                        placeholderText: "Notes"
                    }
                }
                Slider {
                    id: implicitSlider
                    x: 300
                    y: 20
                    from: 0
                    to: 1
                    value: 0.25
                }
            }
            "##,
        )
        .unwrap();

    let radio_a = find_by_id(&root, "radioA").unwrap();
    let radio_b = find_by_id(&root, "radioB").unwrap();
    let switch = find_by_id(&root, "flagSwitch").unwrap();
    let slider = find_by_id(&root, "slider").unwrap();
    let progress = find_by_id(&root, "progress").unwrap();
    let tool = find_by_id(&root, "tool").unwrap();
    let round = find_by_id(&root, "round").unwrap();
    let area = find_by_id(&root, "area").unwrap();
    let implicit_slider = find_by_id(&root, "implicitSlider").unwrap();
    assert_eq!(
        engine.get_property(&implicit_slider, "width"),
        Value::Number(200.0),
        "Slider did not default to its implicit width"
    );

    assert_eq!(engine.get_property(&radio_a, "checked"), Value::Bool(true));
    let radio_b_mouse = find_child_of_type(&radio_b, "MouseArea").unwrap();
    click_node(&mut engine, &radio_b_mouse);
    assert_eq!(engine.get_property(&radio_b, "checked"), Value::Bool(true));
    assert_eq!(engine.get_property(&radio_a, "checked"), Value::Bool(false));
    assert_eq!(engine.get_property(&root, "choice"), Value::Number(1.0));

    // Clicking the first radio focuses it; Tab moves to the second and Space
    // selects it, exercising keyboard activation without toggling it back off.
    let radio_a_mouse = find_child_of_type(&radio_a, "MouseArea").unwrap();
    click_node(&mut engine, &radio_a_mouse);
    assert_eq!(engine.get_property(&root, "choice"), Value::Number(0.0));
    assert!(engine.handle_key("Tab").unwrap());
    assert_eq!(
        engine.get_property(&radio_b, "activeFocus"),
        Value::Bool(true)
    );
    assert!(engine.handle_key("Space").unwrap());
    assert_eq!(engine.get_property(&radio_b, "checked"), Value::Bool(true));
    assert_eq!(engine.get_property(&radio_a, "checked"), Value::Bool(false));
    assert_eq!(engine.get_property(&root, "choice"), Value::Number(1.0));

    let switch_mouse = find_child_of_type(&switch, "MouseArea").unwrap();
    click_node(&mut engine, &switch_mouse);
    assert_eq!(engine.get_property(&switch, "checked"), Value::Bool(true));
    assert_eq!(engine.get_property(&root, "flag"), Value::Bool(true));
    assert!(engine.handle_key("Space").unwrap());
    assert_eq!(engine.get_property(&switch, "checked"), Value::Bool(false));
    assert_eq!(engine.get_property(&root, "flag"), Value::Bool(false));

    let slider_mouse = find_child_of_type(&slider, "MouseArea").unwrap();
    let (center_x, center_y, _) = input_center(&mut engine, &slider_mouse);
    engine.pointer_pressed(center_x, center_y).unwrap();
    assert!((engine.get_property(&slider, "value").as_f64().unwrap() - 50.0).abs() < 0.01);
    engine.pointer_moved(center_x - 50.0, center_y).unwrap();
    assert!((engine.get_property(&slider, "value").as_f64().unwrap() - 20.0).abs() < 0.01);
    engine.pointer_released(center_x - 50.0, center_y).unwrap();
    assert!((engine.get_property(&slider, "value").as_f64().unwrap() - 20.0).abs() < 0.01);
    assert!(
        (engine.get_property(&progress, "value").as_f64().unwrap() - 20.0).abs() < 0.01,
        "ProgressBar did not follow the slider"
    );

    let tool_mouse = find_child_of_type(&tool, "MouseArea").unwrap();
    click_node(&mut engine, &tool_mouse);
    assert_eq!(
        engine.get_property(&root, "toolClicks"),
        Value::String("t".into())
    );
    let round_mouse = find_child_of_type(&round, "MouseArea").unwrap();
    click_node(&mut engine, &round_mouse);
    assert_eq!(
        engine.get_property(&root, "roundClicks"),
        Value::Number(1.0)
    );
    assert_eq!(engine.get_property(&round, "checked"), Value::Bool(true));

    assert!(
        scene_text(&mut engine, "Notes").is_some(),
        "TextArea placeholder was not painted"
    );
    let text_edit = find_child_of_type(&area, "TextEdit").unwrap();
    let (area_x, area_y, _) = input_center(&mut engine, &text_edit);
    engine.pointer_pressed(area_x, area_y).unwrap();
    engine.pointer_released(area_x, area_y).unwrap();
    assert!(engine.insert_text("hello").unwrap());
    assert_eq!(
        engine.get_property(&area, "text"),
        Value::String("hello".into())
    );
    let scene = engine.scene();
    let wrapped = scene.items.iter().find_map(|item| match item {
        SceneItem::Text { text, .. } if text.text == "hello" => Some(text.wrap_mode),
        _ => None,
    });
    assert_eq!(wrapped, Some(1), "TextArea did not propagate wrapMode");
}

#[test]
fn qt_cursor_shape_constants_match_qt_values() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            Item {
                width: 100
                height: 100
                property int arrow: Qt.ArrowCursor
                property int ibeam: Qt.IBeamCursor
                property int hand: Qt.PointingHandCursor
                property int forbidden: Qt.ForbiddenCursor
                property int busy: Qt.BusyCursor
                property int openHand: Qt.OpenHandCursor
                property int closedHand: Qt.ClosedHandCursor
                property int dragCopy: Qt.DragCopyCursor
                property int dragMove: Qt.DragMoveCursor
                property int dragLink: Qt.DragLinkCursor
                MouseArea {
                    id: area
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                }
            }
            "##,
        )
        .unwrap();
    for (name, expected) in [
        ("arrow", 0.0),
        ("ibeam", 4.0),
        ("hand", 13.0),
        ("forbidden", 14.0),
        ("busy", 16.0),
        ("openHand", 17.0),
        ("closedHand", 18.0),
        ("dragCopy", 19.0),
        ("dragMove", 20.0),
        ("dragLink", 21.0),
    ] {
        assert_eq!(
            engine.get_property(&root, name),
            Value::Number(expected),
            "unexpected Qt cursor constant for {name}"
        );
    }
    let area = find_by_id(&root, "area").unwrap();
    let (x, y, _) = input_center(&mut engine, &area);
    assert_eq!(engine.cursor_shape_at(x, y), Some(13));
}
#[test]
fn extended_controls_render_and_respond_to_input() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                id: page
                width: 420
                height: 460
                property int toolEvents: 0
                property int tabIndex: 0

                Column {
                    x: 10
                    y: 10
                    spacing: 6

                    ToolButton {
                        id: tool
                        text: "Tool"
                        checkable: true
                        onClicked: page.toolEvents += 1
                        onToggled: page.toolEvents += 10
                    }

                    Row {
                        spacing: 8
                        RadioButton { id: radio1; text: "One"; checked: true }
                        RadioButton { id: radio2; text: "Two" }
                        Switch { id: toggle; text: "Enable" }
                    }

                    Slider {
                        id: slider
                        width: 200
                        height: 24
                        from: 0
                        to: 100
                        value: 0
                        stepSize: 5
                    }

                    ProgressBar {
                        id: progress
                        width: 200
                        value: 40
                    }

                    ScrollBar {
                        id: scrollBarTest
                        width: 8
                        height: 120
                        size: 0.25
                        position: 0.5
                        active: true
                    }

                    TabBar {
                        id: tabs
                        width: 200
                        height: 36
                        onCurrentIndexChanged: page.tabIndex = currentIndex
                        TabButton { id: tab1; text: "First" }
                        TabButton { id: tab2; text: "Second" }
                    }
                }
            }
            "##,
        )
        .unwrap();

    let tool = find_by_id(&root, "tool").unwrap();
    let tool_mouse = find_child_of_type(&tool, "MouseArea").unwrap();
    click_node(&mut engine, &tool_mouse);
    assert_eq!(engine.get_property(&tool, "checked"), Value::Bool(true));
    assert_eq!(
        engine.get_property(&root, "toolEvents"),
        Value::Number(11.0)
    );
    click_node(&mut engine, &tool_mouse);
    assert_eq!(engine.get_property(&tool, "checked"), Value::Bool(false));
    assert_eq!(
        engine.get_property(&root, "toolEvents"),
        Value::Number(22.0)
    );

    let radio1 = find_by_id(&root, "radio1").unwrap();
    let radio2 = find_by_id(&root, "radio2").unwrap();
    let radio2_mouse = find_child_of_type(&radio2, "MouseArea").unwrap();
    click_node(&mut engine, &radio2_mouse);
    assert_eq!(engine.get_property(&radio1, "checked"), Value::Bool(false));
    assert_eq!(engine.get_property(&radio2, "checked"), Value::Bool(true));

    let toggle = find_by_id(&root, "toggle").unwrap();
    let toggle_mouse = find_child_of_type(&toggle, "MouseArea").unwrap();
    click_node(&mut engine, &toggle_mouse);
    assert_eq!(engine.get_property(&toggle, "checked"), Value::Bool(true));

    let slider = find_by_id(&root, "slider").unwrap();
    let slider_mouse = find_child_of_type(&slider, "MouseArea").unwrap();
    let (x, y, _) = input_center(&mut engine, &slider_mouse);
    engine.pointer_pressed(x, y).unwrap();
    engine.pointer_released(x, y).unwrap();
    assert_eq!(engine.get_property(&slider, "value"), Value::Number(50.0));

    let progress = find_by_id(&root, "progress").unwrap();
    assert_eq!(engine.get_property(&progress, "value"), Value::Number(40.0));

    let bar = find_by_id(&root, "scrollBarTest").unwrap();
    assert_eq!(engine.get_property(&bar, "visible"), Value::Bool(true));
    assert_eq!(engine.get_property(&bar, "size"), Value::Number(0.25));
    assert_eq!(engine.get_property(&bar, "position"), Value::Number(0.5));

    let tabs = find_by_id(&root, "tabs").unwrap();
    let tab1 = find_by_id(&root, "tab1").unwrap();
    let tab2 = find_by_id(&root, "tab2").unwrap();
    assert_eq!(engine.get_property(&tabs, "count"), Value::Number(2.0));
    assert_eq!(engine.get_property(&tab1, "checked"), Value::Bool(true));
    assert_eq!(engine.get_property(&tab2, "checked"), Value::Bool(false));
    let tab2_mouse = find_child_of_type(&tab2, "MouseArea").unwrap();
    click_node(&mut engine, &tab2_mouse);
    assert_eq!(
        engine.get_property(&tabs, "currentIndex"),
        Value::Number(1.0)
    );
    assert_eq!(engine.get_property(&root, "tabIndex"), Value::Number(1.0));
    assert_eq!(engine.get_property(&tab1, "checked"), Value::Bool(false));
    assert_eq!(engine.get_property(&tab2, "checked"), Value::Bool(true));
}

#[test]
fn menus_and_dialogs_open_trigger_and_close() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                id: page
                width: 400
                height: 300
                property string action: ""
                property int accepted: 0
                property int opened: 0

                Menu {
                    id: menu
                    width: 200
                    onOpened: page.opened += 1
                    MenuItem {
                        id: item
                        text: "Do Thing"
                        onTriggered: page.action = "done"
                    }
                    MenuSeparator {}
                    MenuItem {
                        id: checkItem
                        text: "Toggle"
                        checkable: true
                    }
                }

                Dialog {
                    id: dialog
                    width: 240
                    height: 160
                    title: "Test Dialog"
                    onAccepted: page.accepted += 1
                }
            }
            "##,
        )
        .unwrap();

    let menu = find_by_id(&root, "menu").unwrap();
    let item = find_by_id(&root, "item").unwrap();
    let check_item = find_by_id(&root, "checkItem").unwrap();
    assert_eq!(engine.get_property(&menu, "visible"), Value::Bool(false));
    engine.invoke(&menu, "open", &[]).unwrap();
    assert_eq!(engine.get_property(&menu, "visible"), Value::Bool(true));
    assert_eq!(engine.get_property(&root, "opened"), Value::Number(1.0));
    assert!(
        engine
            .get_property(&menu, "implicitHeight")
            .as_f64()
            .unwrap_or(0.0)
            > 60.0,
        "Menu did not size to its items"
    );
    let item_mouse = find_child_of_type(&item, "MouseArea").unwrap();
    click_node(&mut engine, &item_mouse);
    assert_eq!(
        engine.get_property(&root, "action"),
        Value::String("done".into())
    );
    let check_mouse = find_child_of_type(&check_item, "MouseArea").unwrap();
    click_node(&mut engine, &check_mouse);
    assert_eq!(
        engine.get_property(&check_item, "checked"),
        Value::Bool(true)
    );
    engine.invoke(&menu, "close", &[]).unwrap();
    assert_eq!(engine.get_property(&menu, "visible"), Value::Bool(false));

    let dialog = find_by_id(&root, "dialog").unwrap();
    assert_eq!(engine.get_property(&dialog, "visible"), Value::Bool(false));
    engine.invoke(&dialog, "open", &[]).unwrap();
    assert_eq!(engine.get_property(&dialog, "visible"), Value::Bool(true));
    assert_eq!(
        engine.get_property(&dialog, "x").as_f64(),
        Some(80.0),
        "Dialog was not centered in its parent"
    );
    engine.invoke(&dialog, "accept", &[]).unwrap();
    assert_eq!(engine.get_property(&dialog, "visible"), Value::Bool(false));
    assert_eq!(engine.get_property(&root, "accepted"), Value::Number(1.0));
}

#[test]
fn controls_accept_a_palette_map() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            import QtQuick 2.15
            import QtQuick.Controls 2.15
            Item {
                width: 240
                height: 100
                property var theme: {
                    window: "#101010",
                    windowText: "#eeeeee",
                    base: "#111111",
                    text: "#eeeeee",
                    button: "#00ff00",
                    buttonText: "#ff0000",
                    placeholderText: "#888888",
                    mid: "#333333",
                    midlight: "#444444",
                    highlight: "#0000ff",
                    highlightedText: "#ffffff",
                    accent: "#00ffff"
                }
                Button {
                    id: button
                    x: 20
                    y: 20
                    text: "Themed"
                    palette: theme
                }
            }
            "##,
        )
        .unwrap();
    let text = scene_text(&mut engine, "Themed").expect("button label");
    assert_eq!(text.color, Color::from_rgba8(0xff, 0x00, 0x00, 255));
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
        "palette map did not reach the button background"
    );
}
