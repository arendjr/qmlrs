#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{HeadlessRenderer, QmlEngine, SceneItem, Value};

fn child_with_id(root: &qmlrs::QmlObject, id: &str) -> qmlrs::QmlObject {
    root.children()
        .into_iter()
        .find(|child| child.id().as_deref() == Some(id))
        .unwrap_or_else(|| panic!("child with id '{id}'"))
}

fn text_item(scene: &qmlrs::Scene, node_id: u64) -> &qmlrs::SceneText {
    scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Text { node_id: id, text } if *id == node_id => Some(text),
            _ => None,
        })
        .expect("text item")
}

fn color_bounds(
    pixels: &[u8],
    width: usize,
    height: usize,
    predicate: impl Fn(&[u8]) -> bool,
) -> Option<(usize, usize, usize, usize)> {
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) * 4;
            if predicate(&pixels[index..index + 4]) {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    found.then_some((min_x, min_y, max_x, max_y))
}

#[test]
fn text_inside_a_rotated_container_is_transformed() {
    let mut engine = QmlEngine::new();
    engine
        .load_str(
            r##"
            Item {
                width: 240
                height: 240
                Rectangle {
                    x: 40
                    y: 40
                    width: 160
                    height: 160
                    color: "#000000"
                    rotation: 90
                    Text {
                        anchors.centerIn: parent
                        text: "ROTATED TEXT"
                        color: "#ff0000"
                        font.pixelSize: 24
                    }
                }
            }
            "##,
        )
        .unwrap();
    let scene = engine.scene();
    let text = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Text { text, .. } if text.text == "ROTATED TEXT" => Some(text),
            _ => None,
        })
        .expect("rotated text");
    assert!(
        !text.transform.is_identity(),
        "the text item did not inherit its container transform"
    );

    let mut renderer = match HeadlessRenderer::new(240, 240) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping transformed text render: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("frame renders");
    let (min_x, min_y, max_x, max_y) = color_bounds(&pixels, 240, 240, |pixel| {
        pixel[0] > 140 && pixel[1] < 90 && pixel[2] < 90
    })
    .expect("rotated text pixels");
    let width = max_x - min_x + 1;
    let height = max_y - min_y + 1;
    assert!(
        height > width * 2,
        "rotated text should be taller than wide, was {width}x{height}"
    );
}

#[test]
fn text_rotation_and_scale_apply_to_glyphs() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 200
                Text {
                    id: label
                    x: 40
                    y: 40
                    text: "SCALED"
                    color: "#00ff00"
                    font.pixelSize: 26
                    rotation: -35
                    scale: 1.4
                }
            }
            "##,
        )
        .unwrap();
    let label = child_with_id(&root, "label");
    let scene = engine.scene();
    let text = text_item(&scene, label.node_id());
    assert!(!text.transform.is_identity());

    let mut renderer = match HeadlessRenderer::new(300, 200) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping transformed text render: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("frame renders");
    let green = pixels
        .chunks_exact(4)
        .filter(|pixel| pixel[1] > 140 && pixel[0] < 100 && pixel[2] < 100)
        .count();
    assert!(green > 100, "transformed glyphs were not rendered: {green}");
}

#[test]
fn caret_positions_use_shaped_glyph_widths() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 60
                TextInput {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 40
                    text: "iiiiWWWW"
                    font.pixelSize: 24
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    let scene = engine.scene();
    let carets = scene.text_carets(input.node_id()).expect("carets");
    let x_for = |index: usize| {
        carets
            .iter()
            .find(|caret| caret.index == index)
            .map(|caret| caret.x)
            .unwrap_or_else(|| panic!("caret at {index}"))
    };
    let narrow = x_for(4);
    let wide = x_for(8);
    assert!(narrow > 5.0);
    assert!(wide > narrow + 30.0);
    assert!(
        narrow < wide * 0.6,
        "narrow glyphs should measure less than wide glyphs ({narrow} vs {wide})"
    );
}

#[test]
fn rich_text_produces_colored_spans() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Rectangle {
                width: 360
                height: 140
                Text {
                    id: label
                    textFormat: Text.RichText
                    text: "<span style='color:#ff0000'>red</span> plain <span style='color:#0000ff'>blue</span>"
                }
            }
            "##,
        )
        .unwrap();
    let label = child_with_id(&root, "label");
    let scene = engine.scene();
    let text = text_item(&scene, label.node_id());
    assert_eq!(text.text, "red plain blue");
    assert_eq!(text.color_spans.len(), 2);
    let red = text.color_at(0).expect("red span");
    let blue = text.color_at(10).expect("blue span");
    assert_ne!(red, text.color);
    assert_ne!(blue, text.color);
    assert_ne!(red, blue);

    // Plain text never parses markup.
    engine.set_property(&label, "textFormat", 0).unwrap();
    let scene = engine.scene();
    let text = text_item(&scene, label.node_id());
    assert!(text.color_spans.is_empty());
    assert!(text.text.contains("<span"));
}

#[test]
fn keyboard_selection_and_replacement() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 60
                TextInput {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 40
                    text: "hello"
                    font.pixelSize: 20
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    engine.focus_node(input.node_id()).unwrap();

    engine.handle_key("Right").unwrap();
    engine.handle_key("Right").unwrap();
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(2.0)
    );

    engine
        .handle_key_with_modifiers("Right", true, false)
        .unwrap();
    engine
        .handle_key_with_modifiers("Right", true, false)
        .unwrap();
    assert_eq!(
        engine.get_property(&input, "selectionStart"),
        Value::Number(2.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectionEnd"),
        Value::Number(4.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String("ll".into())
    );

    engine.insert_text("X").unwrap();
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("heXo".into())
    );
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(3.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String(String::new())
    );

    engine.handle_key_with_modifiers("a", false, true).unwrap();
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String("heXo".into())
    );
    engine.handle_key("Backspace").unwrap();
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String(String::new())
    );
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(0.0)
    );
}

#[test]
fn mouse_click_and_drag_select_shaped_text() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 60
                TextInput {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 40
                    text: "abcdef"
                    font.pixelSize: 24
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    let scene = engine.scene();
    let carets = scene.text_carets(input.node_id()).expect("carets");
    let caret_x = |index: usize| {
        carets
            .iter()
            .find(|caret| caret.index == index)
            .map(|caret| caret.x)
            .unwrap_or_else(|| panic!("caret at {index}"))
    };
    let bounds = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == input.node_id())
        .map(|area| area.bounds)
        .expect("input area");
    let y = bounds.y + bounds.height / 2.0;
    let x3 = bounds.x + caret_x(3) + 1.0;
    let x5 = bounds.x + caret_x(5) + 1.0;

    assert!(engine.pointer_pressed(x3, y).unwrap());
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(3.0)
    );
    assert!(engine.pointer_moved(x5, y).unwrap());
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String("de".into())
    );
    assert!(engine.pointer_released(x5, y).unwrap());

    // A plain click resets the anchor, then Shift-click selects across it.
    assert!(engine.pointer_pressed(x5, y).unwrap());
    assert!(engine.pointer_released(x5, y).unwrap());
    let x1 = bounds.x + caret_x(1) + 1.0;
    assert!(engine.pointer_pressed_with_modifiers(x1, y, true).unwrap());
    assert_eq!(
        engine.get_property(&input, "selectionStart"),
        Value::Number(1.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectionEnd"),
        Value::Number(5.0)
    );
}

#[test]
fn select_by_mouse_false_moves_the_caret_without_selecting() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 60
                TextInput {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 40
                    text: "abcdef"
                    font.pixelSize: 24
                    selectByMouse: false
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    let scene = engine.scene();
    let carets = scene.text_carets(input.node_id()).expect("carets");
    let caret_x = |index: usize| {
        carets
            .iter()
            .find(|caret| caret.index == index)
            .map(|caret| caret.x)
            .unwrap_or_else(|| panic!("caret at {index}"))
    };
    let bounds = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == input.node_id())
        .map(|area| area.bounds)
        .expect("input area");
    let y = bounds.y + bounds.height / 2.0;
    let x3 = bounds.x + caret_x(3) + 1.0;
    let x5 = bounds.x + caret_x(5) + 1.0;

    assert!(engine.pointer_pressed(x3, y).unwrap());
    engine.pointer_moved(x5, y).unwrap();
    engine.pointer_released(x5, y).unwrap();
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(3.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String(String::new())
    );
    assert_eq!(
        engine.get_property(&input, "selectionStart"),
        Value::Number(-1.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectionEnd"),
        Value::Number(-1.0)
    );
}

#[test]
fn selection_is_painted_in_the_scene() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 260
                height: 60
                TextInput {
                    id: input
                    x: 10
                    y: 10
                    width: 240
                    height: 40
                    text: "selection"
                    font.pixelSize: 22
                    selectionColor: "#ff0000"
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    engine.focus_node(input.node_id()).unwrap();
    engine.handle_key_with_modifiers("a", false, true).unwrap();
    let scene = engine.scene();
    let text = text_item(&scene, input.node_id());
    assert_eq!(text.selection, Some((0, 9)));

    let mut renderer = match HeadlessRenderer::new(260, 60) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping selection render: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("frame renders");
    let bounds = text.bounds;
    let red_pixels = (bounds.y.max(0.0) as usize..bounds.bottom().min(60.0) as usize)
        .flat_map(|y| {
            (bounds.x.max(0.0) as usize..bounds.right().min(260.0) as usize).map(move |x| (x, y))
        })
        .filter(|(x, y)| {
            let index = (y * 260 + x) * 4;
            pixels[index] > 100 && pixels[index] as u32 > pixels[index + 1] as u32 + 30
        })
        .count();
    assert!(red_pixels > 50, "selection was not painted: {red_pixels}");
}

#[test]
fn page_keys_fall_back_to_document_bounds() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 60
                TextEdit {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 40
                    font.pixelSize: 14
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    engine.focus_node(input.node_id()).unwrap();
    let cursor = |engine: &QmlEngine| {
        engine
            .get_property(&input, "cursorPosition")
            .as_i64()
            .unwrap_or(-1)
    };

    let mut text = String::new();
    for line in 0..24 {
        text.push_str(&format!("L{line:02}\n"));
    }
    let char_count = text.chars().count();
    engine
        .set_property(&input, "text", Value::String(text))
        .unwrap();

    // A full page of 16 lines moves normally.
    engine
        .set_property(&input, "cursorPosition", Value::Number(0.0))
        .unwrap();
    assert!(engine.handle_key("PageDown").unwrap());
    assert_eq!(cursor(&engine), 16 * 4);
    assert!(engine.handle_key("PageUp").unwrap());
    assert_eq!(cursor(&engine), 0);

    // A partial page falls back to the start/end of the document instead of
    // refusing to move.
    engine
        .set_property(&input, "cursorPosition", Value::Number(5.0 * 4.0 + 1.0))
        .unwrap();
    assert!(engine.handle_key("PageUp").unwrap());
    assert_eq!(cursor(&engine), 0);

    engine
        .set_property(&input, "cursorPosition", Value::Number(20.0 * 4.0 + 2.0))
        .unwrap();
    assert!(engine.handle_key("PageDown").unwrap());
    assert_eq!(cursor(&engine), char_count as i64);

    // Short documents jump straight to the bounds too.
    let short = "one\ntwo\nthree";
    engine
        .set_property(&input, "text", Value::String(short.into()))
        .unwrap();
    engine
        .set_property(&input, "cursorPosition", Value::Number(4.0))
        .unwrap();
    assert!(engine.handle_key("PageUp").unwrap());
    assert_eq!(cursor(&engine), 0);
    engine
        .set_property(&input, "cursorPosition", Value::Number(4.0))
        .unwrap();
    assert!(engine.handle_key("PageDown").unwrap());
    assert_eq!(cursor(&engine), short.chars().count() as i64);
}

#[test]
fn copy_cut_and_paste_edit_text_input() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 60
                TextInput {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 40
                    text: "hello world"
                    font.pixelSize: 20
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    engine.focus_node(input.node_id()).unwrap();

    // Ctrl+C copies the selection without modifying the text.
    assert!(engine.handle_key_with_modifiers("a", false, true).unwrap());
    assert!(engine.handle_key_with_modifiers("c", false, true).unwrap());
    assert_eq!(engine.clipboard_text(), "hello world");
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("hello world".into())
    );

    // Ctrl+X copies and removes the selected range.
    assert!(engine.handle_key_with_modifiers("x", false, true).unwrap());
    assert_eq!(engine.clipboard_text(), "hello world");
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String(String::new())
    );
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(0.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String(String::new())
    );

    // Ctrl+V inserts the clipboard at the caret.
    assert!(engine.handle_key_with_modifiers("v", false, true).unwrap());
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("hello world".into())
    );
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(11.0)
    );

    // Pasting over a selection replaces it.
    engine
        .handle_key_with_modifiers("Left", false, true)
        .unwrap();
    assert!(engine
        .handle_key_with_modifiers("End", true, false)
        .unwrap());
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String("world".into())
    );
    engine.set_clipboard_text("there");
    assert!(engine.handle_key_with_modifiers("v", false, true).unwrap());
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("hello there".into())
    );

    // Cut with no selection is a no-op.
    assert!(!engine.handle_key_with_modifiers("x", false, true).unwrap());
    assert_eq!(engine.clipboard_text(), "there");
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("hello there".into())
    );
}

#[test]
fn copy_paste_respects_read_only_and_preserves_newlines_in_text_edit() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 100
                TextEdit {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 80
                    text: "one\ntwo"
                    font.pixelSize: 16
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    engine.focus_node(input.node_id()).unwrap();

    engine.invoke(&input, "selectAll", &[]).unwrap();
    engine.invoke(&input, "copy", &[]).unwrap();
    assert_eq!(engine.clipboard_text(), "one\ntwo");
    engine.invoke(&input, "cut", &[]).unwrap();
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String(String::new())
    );
    engine.invoke(&input, "paste", &[]).unwrap();
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("one\ntwo".into())
    );

    engine
        .set_property(&input, "readOnly", Value::Bool(true))
        .unwrap();
    engine.invoke(&input, "selectAll", &[]).unwrap();
    engine.invoke(&input, "copy", &[]).unwrap();
    assert_eq!(engine.clipboard_text(), "one\ntwo");
    engine.set_clipboard_text("changed");
    assert!(!engine.handle_key_with_modifiers("x", false, true).unwrap());
    assert!(!engine.handle_key_with_modifiers("v", false, true).unwrap());
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("one\ntwo".into())
    );
}

#[test]
fn text_input_paste_flattens_line_breaks() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"
            Item {
                width: 300
                height: 60
                TextInput {
                    id: input
                    x: 10
                    y: 10
                    width: 280
                    height: 40
                }
            }
            "##,
        )
        .unwrap();
    let input = child_with_id(&root, "input");
    engine.focus_node(input.node_id()).unwrap();
    engine.set_clipboard_text("first\r\nsecond");
    assert!(engine.handle_key_with_modifiers("v", false, true).unwrap());
    assert_eq!(
        engine.get_property(&input, "text"),
        Value::String("first second".into())
    );
}
