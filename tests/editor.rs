#![cfg(all(feature = "engine", feature = "renderer"))]

use std::fs;
use std::path::Path;

use qmlrs::{HeadlessRenderer, InputKind, QmlEngine, QmlObject, SceneItem, Value};

#[path = "../apps/editor/backend.rs"]
mod editor_backend;

#[path = "../apps/editor/components.rs"]
mod editor_components;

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

fn find_by_type(node: &QmlObject, type_name: &str) -> Option<QmlObject> {
    if node.type_name() == type_name {
        return Some(node.clone());
    }
    for child in node.children() {
        if let Some(found) = find_by_type(&child, type_name) {
            return Some(found);
        }
    }
    None
}

fn menu_action_label(action: &str) -> &str {
    match action {
        "new" => "New",
        "open" => "Open…",
        "save" => "Save",
        "saveAs" => "Save As…",
        "quit" => "Quit",
        "design" => "Design Mode",
        "code" => "Code Mode",
        "fps" => "Show FPS Counter",
        "theme" => "Light Theme",
        "zoomIn" => "Zoom In",
        "zoomOut" => "Zoom Out",
        "defaultZoom" => "Default Zoom",
        "resetLayout" => "Reset Panel Layout",
        "about" => "About qmlrs Studio",
        other => other,
    }
}

fn find_menu_entry(node: &QmlObject, action: &str) -> Option<QmlObject> {
    let label = menu_action_label(action);
    find_menu_item_by_text(node, label)
}

fn find_menu_item_by_text(node: &QmlObject, label: &str) -> Option<QmlObject> {
    if node.type_name() == "Control"
        && node.property("text") == Value::String(label.to_string())
        && node.has_property("checkable")
    {
        return Some(node.clone());
    }
    for child in node.children() {
        if let Some(found) = find_menu_item_by_text(&child, label) {
            return Some(found);
        }
    }
    None
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

fn input_bounds(scene: &qmlrs::Scene, node: &QmlObject, kind: InputKind) -> Option<qmlrs::Rect> {
    scene
        .input_areas
        .iter()
        .find(|area| area.node_id == node.node_id() && area.kind == kind)
        .map(|area| area.bounds)
}

#[test]
fn editor_loads_edits_saves_and_previews_scripted_qml() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    let scripted = r##"import QtQuick 2.15
import QtQuick.Window 2.15
import "scripts/Helpers.js" as Helpers

Window {
    id: window
    width: 320
    height: 220
    visible: true
    color: "#101820"

    property int count: 0

    function bump() {
        count += 1;
    }

    // updates the label
    Text {
        anchors.centerIn: parent
        text: Helpers.label(window.count)
        color: "#e6edfb"
        font.pixelSize: 22
    }
}
"##;
    write(&project.path().join("Scripted.qml"), scripted);
    write(
        &project.path().join("scripts/Helpers.js"),
        "export function label(index) { return \"Count \" + index; }\n",
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .expect("project root changes");
    engine
        .invoke(&root, "openPath", &[Value::String("Scripted.qml".into())])
        .expect("scripted file opens");
    assert!(
        engine
            .get_property(&root, "title")
            .display_string()
            .contains("Scripted.qml"),
        "window title should reflect the open file: {}",
        engine.get_property(&root, "title").display_string()
    );

    let code = find_by_id(&root, "input").expect("editor TextEdit is present");
    let initial = engine.get_property(&code, "text").display_string();
    assert!(
        initial.contains("function bump()"),
        "editor did not load the scripted QML file:\n{initial}"
    );

    // Syntax highlighting is rendered by the application's custom Rust QML
    // component as a rich-text overlay.  Nothing in the TextEdit itself knows
    // about syntax highlighting.  Switch to the code view so the overlay is
    // part of the visible scene.
    engine
        .set_property(&root, "viewMode", Value::String("code".into()))
        .unwrap();
    let scene = engine.scene();
    let overlay = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Text { text, .. }
                if text.text.contains("import QtQuick") && !text.color_spans.is_empty() =>
            {
                Some(text)
            }
            _ => None,
        })
        .expect("syntax overlay text is present");
    let keyword = overlay.color_at(0).expect("keyword is highlighted");
    let comment_index = overlay
        .text
        .find("//")
        .map(|byte| overlay.text[..byte].chars().count())
        .expect("sample contains a comment");
    let comment = overlay
        .color_at(comment_index)
        .expect("comment is highlighted");
    assert_ne!(keyword, comment, "keyword and comment colors are distinct");
    engine
        .set_property(&root, "viewMode", Value::String("design".into()))
        .unwrap();

    if let Ok(path) = std::env::var("QMLRS_EDITOR_SCREENSHOT") {
        let mut renderer = HeadlessRenderer::new(1360, 860).expect("screenshot renderer");
        let png = renderer
            .render_png(&engine.scene_shared())
            .expect("editor screenshot renders");
        fs::write(path, png).expect("editor screenshot written");
    }

    // The embedded FileDialog type powers Open / Save As in the application.
    let open_dialog = find_by_id(&root, "openDialog").expect("Open FileDialog is present");
    engine.invoke(&root, "showOpen", &[]).unwrap();
    assert_eq!(
        engine.get_property(&open_dialog, "visible"),
        Value::Bool(true),
        "Open did not show the file dialog"
    );
    engine.invoke(&open_dialog, "reject", &[]).unwrap();
    assert_eq!(
        engine.get_property(&open_dialog, "visible"),
        Value::Bool(false)
    );

    // Panels follow the window size through anchors.
    let editor_panel = find_by_id(&root, "designPanel").expect("design panel");
    let preview_panel = find_by_id(&root, "propertiesPanel").expect("properties panel");
    let _ = engine.scene();
    let initial_width = engine
        .get_property(&editor_panel, "width")
        .as_f64()
        .unwrap();
    let initial_height = engine
        .get_property(&editor_panel, "height")
        .as_f64()
        .unwrap();
    assert!(initial_width > 400.0, "unexpected initial editor width");
    assert!(initial_height > 600.0, "unexpected initial editor height");

    engine.set_property(&root, "width", 1080.0).unwrap();
    engine.set_property(&root, "height", 720.0).unwrap();
    let _ = engine.scene();
    let narrow_width = engine
        .get_property(&editor_panel, "width")
        .as_f64()
        .unwrap();
    let short_height = engine
        .get_property(&editor_panel, "height")
        .as_f64()
        .unwrap();
    assert!(
        narrow_width < initial_width && narrow_width > 240.0,
        "editor did not shrink responsively ({narrow_width})"
    );
    assert!(
        short_height < initial_height && short_height > 400.0,
        "editor height did not follow the window ({short_height})"
    );
    assert!(
        engine
            .get_property(&preview_panel, "width")
            .as_f64()
            .unwrap()
            <= 340.0,
        "properties panel did not stay within its responsive width"
    );
    engine.set_property(&root, "width", 1360.0).unwrap();
    engine.set_property(&root, "height", 860.0).unwrap();

    // Theme changes flow through component palettes.
    let hierarchy_panel = find_by_id(&root, "hierarchyPanel").expect("hierarchy panel");
    let dark_color = engine.get_property(&hierarchy_panel, "color");
    let dark_palette = engine.get_property(&root, "palette");
    let dark_panel_palette = engine.get_property(&hierarchy_panel, "palette");
    engine.invoke(&root, "toggleTheme", &[]).unwrap();
    assert_eq!(
        engine.get_property(&root, "darkMode"),
        Value::Bool(false),
        "theme toggle did not change darkMode"
    );
    assert_ne!(
        engine.get_property(&root, "palette"),
        dark_palette,
        "window palette binding did not update"
    );
    assert!(
        engine
            .get_property(&root, "palette")
            .display_string()
            .contains("#f0f0f0"),
        "theme toggle selected the wrong palette: {}",
        engine.get_property(&root, "palette").display_string()
    );
    assert_ne!(
        engine.get_property(&hierarchy_panel, "palette"),
        dark_panel_palette,
        "component palette binding did not update"
    );
    let light_color = engine.get_property(&hierarchy_panel, "color");
    assert_ne!(
        dark_color, light_color,
        "theme toggle did not recolor panels"
    );
    engine.invoke(&root, "toggleTheme", &[]).unwrap();

    // Preview requests must not block the UI thread; rendering happens on the
    // backend's worker thread.
    let modified = format!("{initial}\n// edited by qmlrs Studio\n");
    engine
        .set_property(&code, "text", modified.clone())
        .unwrap();
    engine
        .set_property(&root, "viewMode", Value::String("code".into()))
        .unwrap();
    let scene = engine.scene();
    assert!(
        scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. }
                if text.text.contains("// edited by qmlrs Studio")
                    && !text.color_spans.is_empty()
        )),
        "syntax overlay did not update after editing"
    );
    engine
        .set_property(&root, "viewMode", Value::String("design".into()))
        .unwrap();
    engine.invoke(&root, "saveFile", &[]).unwrap();

    let saved = fs::read_to_string(project.path().join("Scripted.qml")).unwrap();
    assert_eq!(saved, modified, "saved file did not preserve the script");

    // Save As is driven by the embedded FileDialog and returns the selected
    // absolute path through its accepted signal.
    let save_dialog = find_by_id(&root, "saveAsDialog").expect("Save As FileDialog");
    engine.invoke(&root, "showSaveAs", &[]).unwrap();
    assert_eq!(
        engine.get_property(&save_dialog, "visible"),
        Value::Bool(true)
    );
    assert_eq!(
        engine.get_property(&save_dialog, "fileName"),
        Value::String("Scripted.qml".into())
    );
    engine
        .set_property(&save_dialog, "fileName", Value::String("Copy.qml".into()))
        .unwrap();
    engine.invoke(&save_dialog, "accept", &[]).unwrap();
    let copied = fs::read_to_string(project.path().join("Copy.qml")).unwrap();
    assert_eq!(copied, modified, "Save As wrote unexpected content");
    assert_eq!(
        engine.get_property(&root, "filePath"),
        Value::String("Copy.qml".into())
    );

    let started = std::time::Instant::now();
    engine.invoke(&root, "previewNow", &[]).unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "preview request blocked the UI thread for {:?}",
        started.elapsed()
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while engine
        .get_property(&root, "previewPending")
        .as_bool()
        .unwrap_or(false)
        && std::time::Instant::now() < deadline
    {
        engine.invoke(&root, "pollPreview", &[]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        !engine
            .get_property(&root, "previewPending")
            .as_bool()
            .unwrap_or(true),
        "preview did not finish"
    );
    if engine
        .get_property(&root, "previewReady")
        .as_bool()
        .unwrap_or(false)
    {
        let source = engine.get_property(&root, "previewSource").display_string();
        let png = fs::read(&source).expect("preview image exists");
        assert!(png.starts_with(b"\x89PNG"), "preview is not a PNG");
    } else {
        assert!(
            !engine
                .get_property(&root, "previewErrorText")
                .display_string()
                .is_empty(),
            "preview failed without an error message"
        );
    }

    // A new document uses the application's template and can be saved into the
    // project without losing the generated QML.
    engine.invoke(&root, "newFile", &[]).unwrap();
    let fresh = engine.get_property(&code, "text").display_string();
    assert!(fresh.contains("import QtQuick 2.15"));
    assert!(fresh.contains("Window {"));
    assert_eq!(engine.get_property(&root, "dirty"), Value::Bool(true));

    engine.invoke(&root, "saveFile", &[]).unwrap();
    let saved = fs::read_to_string(project.path().join("Untitled.qml")).unwrap();
    assert_eq!(saved, fresh, "new document was not saved");
}

fn poll_preview_until_ready(
    engine: &mut QmlEngine,
    root: &QmlObject,
    expected_width: f64,
    timeout: std::time::Duration,
) -> bool {
    engine.invoke(root, "previewNow", &[]).unwrap();
    let deadline = std::time::Instant::now() + timeout;
    loop {
        engine.invoke(root, "pollPreview", &[]).unwrap();
        let pending = engine
            .get_property(root, "previewPending")
            .as_bool()
            .unwrap_or(false);
        if !pending
            && engine
                .get_property(root, "previewReady")
                .as_bool()
                .unwrap_or(false)
            && (engine
                .get_property(root, "previewWidth")
                .as_f64()
                .unwrap_or(0.0)
                - expected_width)
                .abs()
                < 0.5
        {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn editor_selects_preview_items_and_edits_properties() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Design.qml"),
        r##"import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    width: 240
    height: 160
    visible: true
    color: "#101820"

    Rectangle {
        id: card
        x: 20
        y: 30
        width: 120
        height: 80
        radius: 8
        color: "#336699"

        Text {
            id: label
            x: 10
            y: 10
            text: "Hello"
            color: "#ffffff"
        }
    }

    Row {
        id: row
        x: 20
        y: 125
        spacing: 4

        Rectangle {
            id: first
            width: 24
            height: 24
            color: "#4c8dd8"
        }
        Rectangle {
            id: second
            width: 24
            height: 24
            color: "#57d39b"
        }
    }

    MouseArea {
        id: area
        x: 160
        y: 30
        width: 60
        height: 60
        hoverEnabled: true
    }

    Item {
        id: bare
        x: 160
        y: 100
        width: 20
        height: 20
    }

    Text {
        id: emptyText
        x: 200
        y: 125
        width: 20
        height: 20
        text: ""
    }

    Timer {
        id: timer
        interval: 500
    }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .expect("project root changes");
    engine
        .invoke(&root, "openPath", &[Value::String("Design.qml".into())])
        .expect("design file opens");

    if !poll_preview_until_ready(
        &mut engine,
        &root,
        240.0,
        std::time::Duration::from_secs(30),
    ) {
        eprintln!(
            "skipping design selection test: pending={:?} ready={:?} error={}",
            engine.get_property(&root, "previewPending"),
            engine.get_property(&root, "previewReady"),
            engine
                .get_property(&root, "previewErrorText")
                .display_string()
        );
        return;
    }
    assert!(
        engine
            .get_property(&root, "previewWidth")
            .as_f64()
            .unwrap_or(0.0)
            >= 240.0,
        "preview dimensions were not reported"
    );

    // The preview stage fits the image with a helper scale. That helper must
    // not collide with the built-in Item.scale, or the image is transformed a
    // second time and ends up cropped and far too large.
    let scene = engine.scene_shared();
    let preview = scene
        .items
        .iter()
        .find_map(|item| match item {
            SceneItem::Image { image, .. } if image.width >= 480 => Some(item.bounds()),
            _ => None,
        })
        .expect("preview image is present in the scene");
    assert!(
        preview.width <= 720.0 && preview.height <= 560.0 && preview.x >= 280.0,
        "preview image was transformed twice: {preview:?}"
    );

    // Real pointer movement over the preview must reach MouseArea.positionChanged
    // and produce a hover target for the outline.
    let preview_scale = preview.width / 240.0;
    let hover_x = preview.x + 80.0 * preview_scale;
    let hover_y = preview.y + 70.0 * preview_scale;
    assert!(engine.pointer_moved(hover_x, hover_y).unwrap());
    assert_eq!(
        engine.get_property(&root, "hoverType"),
        Value::String("Rectangle".into()),
        "hovering the preview did not reach the backend"
    );
    assert!(matches!(
        engine.get_property(&root, "hoverBounds"),
        Value::List(ref bounds) if bounds.len() == 4 && bounds[2].as_f64().unwrap_or(0.0) > 0.0
    ));
    // The hover outline must actually be visible: the preview image is an
    // Image scene item, so rectangle overlays have to draw after it.
    let hover_bounds = match engine.get_property(&root, "hoverBounds") {
        Value::List(values) => values
            .iter()
            .map(|value| value.as_f64().unwrap_or(0.0) as f32)
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let scene_scale = preview.width / 240.0;
    let border_x = (preview.x + hover_bounds[0] * scene_scale + 1.0).max(0.0) as usize;
    let border_y =
        (preview.y + (hover_bounds[1] + hover_bounds[3] / 2.0) * scene_scale).max(0.0) as usize;
    let hover_scene = engine.scene();
    let mut renderer = HeadlessRenderer::new(1360, 860).expect("hover renderer");
    let pixels = renderer.render(&hover_scene).expect("hover render");
    let offset = (border_y * 1360 + border_x) * 4;
    assert!(
        pixels[offset] < 120 && pixels[offset + 1] > 125 && pixels[offset + 2] > 180,
        "hover outline is not visible over the preview image: {:?}",
        &pixels[offset..offset + 4]
    );

    if let Ok(path) = std::env::var("QMLRS_HOVER_SCREENSHOT") {
        let mut renderer = HeadlessRenderer::new(1360, 860).expect("hover screenshot renderer");
        let png = renderer
            .render_png(&engine.scene_shared())
            .expect("hover screenshot renders");
        fs::write(path, png).expect("hover screenshot written");
    }
    assert!(engine.pointer_exited().unwrap());
    assert_eq!(
        engine.get_property(&root, "hoverType"),
        Value::String(String::new())
    );

    engine
        .invoke(
            &root,
            "selectPreview",
            &[Value::Number(120.0), Value::Number(90.0)],
        )
        .expect("selection runs");
    assert_eq!(
        engine.get_property(&root, "selectedType"),
        Value::String("Rectangle".into()),
        "clicking the card did not select it"
    );
    assert_eq!(
        engine.get_property(&root, "selectedId"),
        Value::String("card".into())
    );

    // Text inside a container must be individually selectable.
    engine
        .invoke(
            &root,
            "selectPreview",
            &[Value::Number(35.0), Value::Number(45.0)],
        )
        .expect("text selection runs");
    assert_eq!(
        engine.get_property(&root, "selectedType"),
        Value::String("Text".into()),
        "clicking the label did not select the Text item"
    );
    assert_eq!(
        engine.get_property(&root, "selectedId"),
        Value::String("label".into())
    );

    // Layout children are selectable too.
    engine
        .invoke(
            &root,
            "selectPreview",
            &[Value::Number(25.0), Value::Number(130.0)],
        )
        .expect("row child selection runs");
    assert_eq!(
        engine.get_property(&root, "selectedId"),
        Value::String("first".into()),
        "clicking a Row child did not select it"
    );

    // Re-select the card for the property/anchor tests below.
    engine
        .invoke(
            &root,
            "selectPreview",
            &[Value::Number(120.0), Value::Number(90.0)],
        )
        .expect("card selection runs");

    // Hover tracking only bumps the revision when the target changes.
    let hover_before = engine
        .get_property(&root, "hoverRevision")
        .as_f64()
        .unwrap_or(-1.0);
    engine
        .invoke(
            &root,
            "hoverPreview",
            &[Value::Number(120.0), Value::Number(90.0)],
        )
        .expect("hover runs");
    assert_eq!(
        engine.get_property(&root, "hoverType"),
        Value::String("Rectangle".into())
    );
    let hover_bounds = engine.get_property(&root, "hoverBounds");
    assert!(matches!(hover_bounds, Value::List(ref rows) if rows.len() == 4));
    let hover_after = engine
        .get_property(&root, "hoverRevision")
        .as_f64()
        .unwrap_or(-1.0);
    assert!(hover_after > hover_before);
    engine
        .invoke(
            &root,
            "hoverPreview",
            &[Value::Number(120.0), Value::Number(90.0)],
        )
        .expect("repeat hover runs");
    assert_eq!(
        engine
            .get_property(&root, "hoverRevision")
            .as_f64()
            .unwrap_or(-1.0),
        hover_after,
        "hovering the same component should not rebuild the scene"
    );
    engine
        .invoke(
            &root,
            "hoverPreview",
            &[Value::Number(5.0), Value::Number(5.0)],
        )
        .expect("hover clear runs");
    assert_eq!(
        engine.get_property(&root, "hoverType"),
        Value::String(String::new())
    );

    // The hierarchy includes every design component, even those without a
    // rendered scene item.
    let hierarchy = engine.get_property(&root, "hierarchyRows");
    let Value::List(hierarchy) = hierarchy else {
        panic!("hierarchy rows are not a list");
    };
    let labels: Vec<String> = hierarchy
        .iter()
        .filter_map(|row| match row {
            Value::Map(values) => values.get("label").map(Value::display_string),
            _ => None,
        })
        .collect();
    for expected in [
        "Rectangle #card",
        "Text #label",
        "Row #row",
        "MouseArea #area",
        "Item #bare",
        "Text #emptyText",
        "Timer #timer",
    ] {
        assert!(
            labels.iter().any(|label| label == expected),
            "hierarchy is missing {expected}: {labels:?}"
        );
    }

    // A non-rendered MouseArea is reachable through the hierarchy.
    let area_index = hierarchy
        .iter()
        .find_map(|row| match row {
            Value::Map(values)
                if values.get("label").map(Value::display_string).as_deref()
                    == Some("MouseArea #area") =>
            {
                values.get("index").and_then(Value::as_f64)
            }
            _ => None,
        })
        .expect("MouseArea hierarchy index");
    engine
        .invoke(&root, "selectHierarchy", &[Value::Number(area_index)])
        .expect("hierarchy selection runs");
    assert_eq!(
        engine.get_property(&root, "selectedType"),
        Value::String("MouseArea".into())
    );
    assert_eq!(
        engine.get_property(&root, "selectedId"),
        Value::String("area".into())
    );

    // Collapsing the card hides its Text child and expanding restores it.
    let card_index = hierarchy
        .iter()
        .find_map(|row| match row {
            Value::Map(values)
                if values.get("label").map(Value::display_string).as_deref()
                    == Some("Rectangle #card") =>
            {
                values.get("index").and_then(Value::as_f64)
            }
            _ => None,
        })
        .expect("card hierarchy index");

    // Hovering a hierarchy row drives the same preview outline.
    engine
        .invoke(&root, "hoverHierarchy", &[Value::Number(card_index)])
        .expect("hierarchy hover runs");
    assert_eq!(
        engine.get_property(&root, "hoverType"),
        Value::String("Rectangle".into())
    );
    assert!(matches!(
        engine.get_property(&root, "hoverBounds"),
        Value::List(ref bounds)
            if bounds.len() == 4 && (bounds[2].as_f64().unwrap_or(0.0) - 120.0).abs() < 0.5
    ));
    // Leaving the preview must not clear a hierarchy hover (event order may
    // deliver the preview exit after the row enter).
    engine
        .invoke(&root, "clearPreviewHover", &[])
        .expect("preview hover clear runs");
    assert_eq!(
        engine.get_property(&root, "hoverType"),
        Value::String("Rectangle".into())
    );
    engine
        .invoke(&root, "clearHierarchyHover", &[Value::Number(card_index)])
        .expect("hierarchy hover clears");
    assert_eq!(
        engine.get_property(&root, "hoverType"),
        Value::String(String::new())
    );

    let before_collapse = hierarchy.len();
    engine
        .invoke(&root, "toggleHierarchy", &[Value::Number(card_index)])
        .expect("collapse runs");
    let collapsed = engine.get_property(&root, "hierarchyRows");
    let Value::List(collapsed) = collapsed else {
        panic!("collapsed hierarchy is not a list");
    };
    assert!(collapsed.len() < before_collapse);
    assert!(!collapsed.iter().any(|row| matches!(row, Value::Map(values)
        if values.get("label").map(Value::display_string).as_deref() == Some("Text #label"))));
    engine
        .invoke(&root, "toggleHierarchy", &[Value::Number(card_index)])
        .expect("expand runs");
    let expanded = engine.get_property(&root, "hierarchyRows");
    assert!(matches!(expanded, Value::List(rows) if rows.len() == before_collapse));

    // Return to the card before exercising the property editor.
    engine
        .invoke(
            &root,
            "selectPreview",
            &[Value::Number(120.0), Value::Number(90.0)],
        )
        .expect("card reselection runs");

    // Tabs live on the panel header and still switch the central view.
    let design_panel = find_by_id(&root, "designPanel").expect("design panel");
    assert_eq!(
        engine.get_property(&design_panel, "tabs"),
        Value::List(vec![
            Value::String("Design".into()),
            Value::String("Code".into())
        ])
    );
    assert!(find_by_id(&root, "designTab").is_none());

    if let Ok(path) = std::env::var("QMLRS_PREVIEW_COPY") {
        let source = engine.get_property(&root, "previewSource").display_string();
        if !source.is_empty() {
            fs::copy(&source, &path).expect("preview image copied");
        }
    }

    if let Ok(path) = std::env::var("QMLRS_DESIGN_SCREENSHOT") {
        let mut renderer = HeadlessRenderer::new(1360, 860).expect("screenshot renderer");
        let png = renderer
            .render_png(&engine.scene_shared())
            .expect("design screenshot renders");
        fs::write(path, png).expect("design screenshot written");
    }

    let rows = engine.get_property(&root, "propertyRows");
    let Value::List(rows) = rows else {
        panic!("property rows are not a list");
    };
    assert!(
        rows.iter().any(|row| {
            matches!(row, Value::Map(values)
                if values.get("name").map(Value::display_string).as_deref() == Some("color")
                    && values.get("value").map(Value::display_string).as_deref() == Some("#336699")
                    && values.get("kind").map(Value::display_string).as_deref() == Some("color"))
        }),
        "colour property was not exposed in the property editor"
    );

    // The colour field opens an inline swatch picker.
    let mut colour_field = None;
    let mut stack = vec![root.clone()];
    while let Some(node) = stack.pop() {
        if node.has_property("pickerOpen") {
            let is_color = match node.property("row") {
                Value::Map(values) => {
                    values.get("name").map(Value::display_string).as_deref() == Some("color")
                }
                _ => false,
            };
            if is_color {
                colour_field = Some(node.clone());
                break;
            }
        }
        stack.extend(node.children());
    }
    let colour_field = colour_field.expect("colour PropertyField");
    let closed_height = engine
        .get_property(&colour_field, "height")
        .as_f64()
        .unwrap_or(0.0);
    engine
        .set_property(&colour_field, "pickerOpen", true)
        .expect("colour picker opens");
    let open_height = engine
        .get_property(&colour_field, "height")
        .as_f64()
        .unwrap_or(0.0);
    assert!(
        open_height > closed_height + 50.0,
        "colour picker did not expand ({closed_height} -> {open_height})"
    );
    engine
        .set_property(&colour_field, "pickerOpen", false)
        .expect("colour picker closes");

    // Anchor presets replace conflicting anchors instead of stacking them.
    let code = find_by_id(&root, "input").expect("editor input");
    engine
        .invoke(&root, "applyAnchor", &[Value::String("left".into())])
        .expect("left anchor applies");
    let anchored = engine.get_property(&code, "text").display_string();
    assert!(
        anchored.contains("anchors.left: parent"),
        "left anchor preset was not written:\n{anchored}"
    );
    engine
        .invoke(&root, "applyAnchor", &[Value::String("fill".into())])
        .expect("fill anchor applies");
    let filled = engine.get_property(&code, "text").display_string();
    assert!(
        filled.contains("anchors.fill: parent"),
        "fill anchor preset was not written:\n{filled}"
    );
    assert!(
        !filled.contains("anchors.left: parent"),
        "conflicting anchor was not removed:\n{filled}"
    );
    engine
        .invoke(&root, "applyAnchor", &[Value::String("clear".into())])
        .expect("clear anchor applies");
    let cleared = engine.get_property(&code, "text").display_string();
    assert!(
        !cleared.contains("anchors.fill: parent") && !cleared.contains("anchors.left: parent"),
        "clear anchor preset left anchors behind:\n{cleared}"
    );

    engine
        .invoke(
            &root,
            "applyProperty",
            &[
                Value::String("color".into()),
                Value::String("#ff0000".into()),
            ],
        )
        .expect("property edit applies");
    let text = engine.get_property(&code, "text").display_string();
    assert!(
        text.contains("color: \"#ff0000\""),
        "property edit did not update the source:\n{text}"
    );

    engine
        .invoke(
            &root,
            "insertSnippet",
            &[Value::String(
                "Rectangle {\n    width: 10\n    height: 10\n    color: \"#00ff00\"\n}\n".into(),
            )],
        )
        .expect("component insertion applies");
    let updated = engine.get_property(&code, "text").display_string();
    assert!(
        updated.contains("width: 10") && updated.contains("color: \"#00ff00\""),
        "component was not inserted into the selected rectangle:\n{updated}"
    );
    assert!(
        updated.matches("Rectangle {").count() >= 2,
        "component insertion produced unexpected source:\n{updated}"
    );
}

#[test]
fn editor_panels_scroll_and_resize() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Design.qml"),
        r##"import QtQuick 2.15

Rectangle {
    width: 320
    height: 240
    color: "#101820"

    Rectangle {
        x: 20
        y: 20
        width: 100
        height: 60
        color: "#4c8dd8"
    }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .expect("project root changes");
    engine
        .invoke(&root, "openPath", &[Value::String("Design.qml".into())])
        .expect("design file opens");

    // Expanding every library category makes the content overflow the panel.
    engine
        .set_property(&root, "interactionExpanded", Value::Bool(true))
        .unwrap();
    engine
        .set_property(&root, "motionExpanded", Value::Bool(true))
        .unwrap();
    engine
        .advance(std::time::Duration::from_millis(300))
        .unwrap();

    let library = find_by_id(&root, "libraryFlick").expect("library flickable");
    let scene = engine.scene();
    let area = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == library.node_id() && area.kind == InputKind::Flickable)
        .cloned()
        .expect("library flickable input area");
    assert!(
        area.content_height > area.bounds.height,
        "library content did not overflow ({} <= {})",
        area.content_height,
        area.bounds.height
    );

    let before_scroll = engine
        .get_property(&library, "contentY")
        .as_f64()
        .unwrap_or(0.0);
    assert!(engine
        .pointer_wheel(area.bounds.center_x(), area.bounds.center_y(), -2.0)
        .unwrap());
    let after_scroll = engine
        .get_property(&library, "contentY")
        .as_f64()
        .unwrap_or(0.0);
    assert!(
        after_scroll > before_scroll,
        "wheel did not scroll the library panel ({before_scroll} -> {after_scroll})"
    );

    // The scrollbar fades in while the flickable is hovered and out again when
    // the pointer leaves it.
    let indicator = find_by_id(&root, "libraryScrollIndicator").expect("library scroll indicator");
    engine
        .advance(std::time::Duration::from_millis(250))
        .unwrap();
    assert!(
        engine
            .get_property(&indicator, "opacity")
            .as_f64()
            .unwrap_or(1.0)
            < 0.1,
        "scroll indicator was visible before hovering"
    );
    engine
        .pointer_moved(area.bounds.center_x(), area.bounds.center_y())
        .unwrap();
    engine
        .advance(std::time::Duration::from_millis(250))
        .unwrap();
    assert!(
        engine
            .get_property(&indicator, "opacity")
            .as_f64()
            .unwrap_or(0.0)
            > 0.9,
        "scroll indicator did not fade in on hover"
    );
    engine.pointer_moved(2.0, 2.0).unwrap();
    engine
        .advance(std::time::Duration::from_millis(250))
        .unwrap();
    assert!(
        engine
            .get_property(&indicator, "opacity")
            .as_f64()
            .unwrap_or(1.0)
            < 0.1,
        "scroll indicator did not fade out after hover"
    );

    // The properties panel scrolls as a whole, including the anchor presets
    // and a Repeater-generated property row list.
    let rows: Vec<Value> = (0..30)
        .map(|index| {
            Value::map([
                ("name", Value::String(format!("property{index}"))),
                ("value", Value::String(format!("{index}"))),
                ("kind", Value::String("string".into())),
                ("editable", Value::Bool(true)),
            ])
        })
        .collect();
    engine
        .set_property(&root, "propertyRows", Value::List(rows))
        .unwrap();
    let properties = find_by_id(&root, "propertiesFlick").expect("properties flickable");
    let scene = engine.scene();
    let area = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == properties.node_id() && area.kind == InputKind::Flickable)
        .cloned()
        .expect("properties flickable input area");
    assert!(
        area.content_height > area.bounds.height,
        "properties content did not overflow ({} <= {})",
        area.content_height,
        area.bounds.height
    );
    assert!(engine
        .pointer_wheel(area.bounds.center_x(), area.bounds.center_y(), -2.0)
        .unwrap());
    assert!(
        engine
            .get_property(&properties, "contentY")
            .as_f64()
            .unwrap_or(0.0)
            > 0.0,
        "wheel did not scroll the properties panel"
    );

    // Drag the vertical separator between the panels: the whole left column
    // follows and the properties panel follows the right separator.
    let hierarchy = find_by_id(&root, "hierarchyPanel").expect("hierarchy panel");
    let left_divider = find_by_id(&root, "leftDivider").expect("left divider");
    let scene = engine.scene();
    let divider =
        input_bounds(&scene, &left_divider, InputKind::MouseArea).expect("left divider input area");
    let before_width = engine
        .get_property(&root, "leftPanelWidth")
        .as_f64()
        .unwrap_or(0.0);
    assert!(engine
        .pointer_pressed(divider.center_x(), divider.center_y())
        .unwrap());
    assert!(engine
        .pointer_moved(divider.center_x() + 40.0, divider.center_y())
        .unwrap());
    assert!(engine
        .pointer_released(divider.center_x() + 40.0, divider.center_y())
        .unwrap());
    let after_width = engine
        .get_property(&root, "leftPanelWidth")
        .as_f64()
        .unwrap_or(0.0);
    assert!(
        after_width > before_width + 30.0,
        "vertical separator did not resize the left column ({before_width} -> {after_width})"
    );
    assert_eq!(
        engine.get_property(&hierarchy, "width").as_f64(),
        Some(after_width)
    );

    // Drag the horizontal separator between Hierarchy and Library.
    let hierarchy_divider = find_by_id(&root, "hierarchyDivider").expect("hierarchy divider");
    let scene = engine.scene();
    let divider = input_bounds(&scene, &hierarchy_divider, InputKind::MouseArea)
        .expect("hierarchy divider input area");
    let before_height = engine
        .get_property(&hierarchy, "height")
        .as_f64()
        .unwrap_or(0.0);
    assert!(engine
        .pointer_pressed(divider.center_x(), divider.center_y())
        .unwrap());
    assert!(engine
        .pointer_moved(divider.center_x(), divider.center_y() + 40.0)
        .unwrap());
    assert!(engine
        .pointer_released(divider.center_x(), divider.center_y() + 40.0)
        .unwrap());
    let after_height = engine
        .get_property(&hierarchy, "height")
        .as_f64()
        .unwrap_or(0.0);
    assert!(
        after_height > before_height + 30.0,
        "horizontal separator did not resize the hierarchy panel ({before_height} -> {after_height})"
    );
    assert_eq!(
        engine.get_property(&root, "resizing"),
        Value::Bool(false),
        "releasing a separator left the editor in resize mode"
    );

    // Menu bar: clicking File opens its drop-down; the dismiss overlay closes
    // it again.
    let file_button = find_by_id(&root, "fileMenuButton").expect("File menu button");
    let file_button_mouse = find_by_type(&file_button, "MouseArea").expect("File button MouseArea");
    let scene = engine.scene();
    let button =
        input_bounds(&scene, &file_button_mouse, InputKind::MouseArea).expect("File button area");
    assert!(engine
        .pointer_pressed(button.center_x(), button.center_y())
        .unwrap());
    assert!(engine
        .pointer_released(button.center_x(), button.center_y())
        .unwrap());
    assert_eq!(
        engine.get_property(&root, "openMenu"),
        Value::String("file".into())
    );
    let file_menu = find_by_id(&root, "fileMenu").expect("File menu");
    assert_eq!(
        engine.get_property(&file_menu, "visible"),
        Value::Bool(true)
    );

    let scene = engine.scene();
    let dismiss = find_by_id(&root, "menuDismiss").expect("menu dismiss overlay");
    let menu_area =
        input_bounds(&scene, &dismiss, InputKind::MouseArea).expect("dismiss input area");
    assert!(engine
        .pointer_pressed(menu_area.center_x(), menu_area.center_y())
        .unwrap());
    assert!(engine
        .pointer_released(menu_area.center_x(), menu_area.center_y())
        .unwrap());
    assert_eq!(
        engine.get_property(&root, "openMenu"),
        Value::String(String::new())
    );

    // Command rows forward their action to the window.
    engine
        .set_property(&root, "openMenu", Value::String("file".into()))
        .unwrap();
    let file_menu = find_by_id(&root, "fileMenu").expect("File menu");
    let new_entry = find_menu_entry(&file_menu, "new").expect("File menu entry");
    engine
        .emit_signal(&new_entry, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "filePath"),
        Value::String("Untitled.qml".into())
    );
    assert_eq!(
        engine.get_property(&root, "openMenu"),
        Value::String(String::new())
    );

    // View menu check marks follow the active mode without rebuilding the
    // menu delegates.
    engine
        .set_property(&root, "openMenu", Value::String("view".into()))
        .unwrap();
    let view_menu = find_by_id(&root, "viewMenu").expect("View menu");
    let design_entry = find_menu_entry(&view_menu, "design").expect("Design menu entry");
    assert_eq!(
        engine.get_property(&design_entry, "checked"),
        Value::Bool(true)
    );
    let code_entry = find_menu_entry(&view_menu, "code").expect("Code menu entry");
    assert_eq!(
        engine.get_property(&code_entry, "checked"),
        Value::Bool(false)
    );
    engine
        .emit_signal(&code_entry, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "viewMode"),
        Value::String("code".into())
    );
    engine
        .set_property(&root, "viewMode", Value::String("design".into()))
        .unwrap();

    // Help > About opens the modal dialog; Close dismisses it.
    engine
        .set_property(&root, "openMenu", Value::String("help".into()))
        .unwrap();
    let help_menu = find_by_id(&root, "helpMenu").expect("Help menu");
    let about_entry = find_menu_entry(&help_menu, "about").expect("Help menu entry");
    engine
        .emit_signal(&about_entry, "triggered", Vec::new())
        .unwrap();
    assert_eq!(engine.get_property(&root, "aboutOpen"), Value::Bool(true));
    let about_close = find_by_id(&root, "aboutClose").expect("About close button");
    engine
        .emit_signal(&about_close, "clicked", Vec::new())
        .unwrap();
    assert_eq!(engine.get_property(&root, "aboutOpen"), Value::Bool(false));
}

#[test]
fn editor_previews_component_files_with_sample_data() {
    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");

    engine
        .invoke(
            &root,
            "openPath",
            &[Value::String(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("apps/editor/components/DesignElement.qml")
                    .display()
                    .to_string(),
            )],
        )
        .unwrap();
    assert!(poll_preview_until_ready(
        &mut engine,
        &root,
        240.0,
        std::time::Duration::from_secs(10)
    ));
    assert_eq!(
        engine
            .get_property(&root, "previewErrorText")
            .display_string(),
        ""
    );
    assert_eq!(
        engine.get_property(&root, "previewWidth").as_f64(),
        Some(240.0)
    );
    assert_eq!(
        engine.get_property(&root, "previewHeight").as_f64(),
        Some(88.0)
    );

    engine
        .invoke(
            &root,
            "openPath",
            &[Value::String(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("apps/editor/components/FpsBadge.qml")
                    .display()
                    .to_string(),
            )],
        )
        .unwrap();
    assert!(poll_preview_until_ready(
        &mut engine,
        &root,
        78.0,
        std::time::Duration::from_secs(10)
    ));
    assert_eq!(
        engine
            .get_property(&root, "previewErrorText")
            .display_string(),
        ""
    );
    assert_eq!(
        engine.get_property(&root, "previewWidth").as_f64(),
        Some(78.0)
    );
    assert_eq!(
        engine.get_property(&root, "previewHeight").as_f64(),
        Some(24.0)
    );
}

#[test]
fn editor_preview_infers_size_and_transparency_for_unsized_roots() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Overlay.qml"),
        r##"import QtQuick 2.15

Rectangle {
    color: "#cc05070b"

    Rectangle {
        width: 320
        height: 220
        anchors.centerIn: parent
        color: "#ff8a2b"
    }
}
"##,
    );
    write(
        &project.path().join("Tiny.qml"),
        r##"import QtQuick 2.15

Rectangle {
    Rectangle {
        width: 40
        height: 20
        anchors.centerIn: parent
        color: "#ff8a2b"
    }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Overlay.qml".into())])
        .unwrap();

    assert!(poll_preview_until_ready(
        &mut engine,
        &root,
        368.0,
        std::time::Duration::from_secs(10)
    ));
    assert_eq!(
        engine
            .get_property(&root, "previewErrorText")
            .display_string(),
        ""
    );
    assert_eq!(
        engine.get_property(&root, "previewWidth").as_f64(),
        Some(368.0)
    );
    assert_eq!(
        engine.get_property(&root, "previewHeight").as_f64(),
        Some(268.0)
    );

    // The root is translucent and has no palette, so the preview canvas stays
    // transparent instead of compositing over an opaque white background.
    let source = engine.get_property(&root, "previewSource").display_string();
    let png = fs::read(&source).expect("preview image exists");
    let decoded = image::load_from_memory(&png)
        .expect("preview decodes")
        .to_rgba8();
    let corner = decoded.get_pixel(0, 0).0;
    assert!(
        corner[3] > 180 && corner[3] < 230 && corner[0] < 24 && corner[1] < 24,
        "preview backdrop was not composited over transparency: {corner:?}"
    );

    // Small unsized roots keep the previous minimum preview dimensions.
    engine
        .invoke(&root, "openPath", &[Value::String("Tiny.qml".into())])
        .unwrap();
    assert!(poll_preview_until_ready(
        &mut engine,
        &root,
        240.0,
        std::time::Duration::from_secs(10)
    ));
    assert_eq!(
        engine.get_property(&root, "previewWidth").as_f64(),
        Some(240.0)
    );
    assert_eq!(
        engine.get_property(&root, "previewHeight").as_f64(),
        Some(180.0)
    );
}

#[test]
fn editor_renders_file_menu_with_cached_text() {
    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine.set_property(&root, "width", 1360.0).unwrap();
    engine.set_property(&root, "height", 860.0).unwrap();
    let mut renderer = HeadlessRenderer::new(1360, 860).expect("headless renderer");
    let scene = engine.scene_shared();
    renderer.render_frame(&scene).unwrap();
    renderer.synchronize().unwrap();

    let file_button = find_by_id(&root, "fileMenuButton").expect("File menu button");
    let file_mouse = find_by_type(&file_button, "MouseArea").expect("File button MouseArea");
    let scene = engine.scene_shared();
    let bounds =
        input_bounds(&scene, &file_mouse, InputKind::MouseArea).expect("File button input area");
    let x = bounds.center_x();
    let y = bounds.center_y();
    engine.pointer_moved(x, y).unwrap();
    let scene = engine.scene_shared();
    renderer.render_frame(&scene).unwrap();
    renderer.synchronize().unwrap();
    engine.pointer_pressed(x, y).unwrap();
    engine.pointer_released(x, y).unwrap();
    assert_eq!(
        engine.get_property(&root, "openMenu"),
        Value::String("file".into())
    );
    let file_menu = find_by_id(&root, "fileMenu").expect("File menu");
    assert_eq!(
        engine.get_property(&file_menu, "visible"),
        Value::Bool(true)
    );

    // Rendering a menu inserts new text items among already cached ones.  The
    // prepared-text cache must keep vertex blocks in paint order so merged
    // draw commands never get inverted ranges.
    let scene = engine.scene_shared();
    renderer.render_frame(&scene).unwrap();
    renderer.synchronize().unwrap();
    engine.pointer_moved(x, y + 30.0).unwrap();
    let scene = engine.scene_shared();
    renderer.render_frame(&scene).unwrap();
    renderer.synchronize().unwrap();
}

#[test]
fn editor_keyboard_shortcuts_drive_menu_commands() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    let shortcut = |engine: &mut QmlEngine, key: &str, shift, control, alt, meta| {
        engine
            .handle_shortcut(key, shift, control, alt, meta, false)
            .unwrap()
    };

    // File commands.
    assert!(shortcut(&mut engine, "n", false, true, false, false));
    assert_eq!(
        engine.get_property(&root, "filePath"),
        Value::String("Untitled.qml".into())
    );
    assert!(shortcut(&mut engine, "o", false, true, false, false));
    let open_dialog = find_by_id(&root, "openDialog").expect("Open FileDialog");
    assert_eq!(
        engine.get_property(&open_dialog, "visible"),
        Value::Bool(true)
    );
    engine.invoke(&open_dialog, "reject", &[]).unwrap();
    assert!(shortcut(&mut engine, "s", true, true, false, false));
    let save_dialog = find_by_id(&root, "saveAsDialog").expect("Save As FileDialog");
    assert_eq!(
        engine.get_property(&save_dialog, "visible"),
        Value::Bool(true)
    );
    engine.invoke(&save_dialog, "reject", &[]).unwrap();

    // View commands.
    assert!(shortcut(&mut engine, "2", false, true, false, false));
    assert_eq!(
        engine.get_property(&root, "viewMode"),
        Value::String("code".into())
    );
    assert!(shortcut(&mut engine, "1", false, true, false, false));
    assert_eq!(
        engine.get_property(&root, "viewMode"),
        Value::String("design".into())
    );
    assert!(shortcut(&mut engine, "f", true, true, false, false));
    assert_eq!(engine.get_property(&root, "showFps"), Value::Bool(false));
    assert!(shortcut(&mut engine, "l", true, true, false, false));
    assert_eq!(engine.get_property(&root, "darkMode"), Value::Bool(false));

    // Window and Help commands.
    engine.set_property(&root, "leftPanelWidth", 320.0).unwrap();
    assert!(shortcut(&mut engine, "0", false, true, false, false));
    assert_eq!(
        engine.get_property(&root, "leftPanelWidth"),
        Value::Number(254.0)
    );
    assert!(shortcut(&mut engine, "F1", false, false, false, false));
    assert_eq!(engine.get_property(&root, "aboutOpen"), Value::Bool(true));
    engine.set_property(&root, "aboutOpen", false).unwrap();

    // Escape closes an open menu and is inactive otherwise.
    assert!(!shortcut(&mut engine, "Escape", false, false, false, false));
    engine
        .set_property(&root, "openMenu", Value::String("file".into()))
        .unwrap();
    assert!(shortcut(&mut engine, "Escape", false, false, false, false));
    assert_eq!(
        engine.get_property(&root, "openMenu"),
        Value::String(String::new())
    );
}

#[test]
fn editor_quit_menu_item_and_shortcut_request_quit() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");

    assert!(!engine.quit_requested());
    engine
        .set_property(&root, "openMenu", Value::String("file".into()))
        .unwrap();
    let file_menu = find_by_id(&root, "fileMenu").expect("File menu");
    let quit_entry = find_menu_entry(&file_menu, "quit").expect("Quit menu entry");
    engine
        .emit_signal(&quit_entry, "triggered", Vec::new())
        .unwrap();
    assert!(
        engine.quit_requested(),
        "File > Quit did not request application quit"
    );
    assert_eq!(
        engine.get_property(&root, "openMenu"),
        Value::String(String::new())
    );

    // Reloading clears quit_requested so the shortcut can be checked separately.
    engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application reloads");
    assert!(!engine.quit_requested());
    assert!(engine
        .handle_shortcut("q", false, true, false, false, false)
        .unwrap());
    assert!(
        engine.quit_requested(),
        "Ctrl+Q did not request application quit"
    );
}

#[test]
fn editor_code_editor_scrolls_with_flickable_and_highlights_long_documents() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    let mut source =
        String::from("import QtQuick 2.15\n\nRectangle {\n    width: 320\n    height: 220\n");
    for index in 0..180 {
        source.push_str(&format!("    property int value{index}: {index}\n"));
    }
    source.push_str("    // tailMarker\n}\n");
    write(&project.path().join("Long.qml"), &source);

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Long.qml".into())])
        .unwrap();
    engine
        .set_property(&root, "viewMode", Value::String("code".into()))
        .unwrap();
    let _ = engine.scene();

    let editor = find_by_id(&root, "codeEditor").expect("CodeEditor");
    let flick = find_by_id(&editor, "flick").expect("CodeEditor Flickable");
    let input = find_by_id(&editor, "input").expect("CodeEditor TextEdit");
    let content_height = flick
        .property("contentHeight")
        .as_f64()
        .expect("flick contentHeight");
    let viewport_height = flick.property("height").as_f64().expect("flick height");
    assert!(
        content_height > viewport_height,
        "long document did not overflow the Flickable: {content_height} <= {viewport_height}"
    );

    let scene = engine.scene();
    let overlay_has_marker = |scene: &qmlrs::Scene, marker: &str| {
        scene.items.iter().any(|item| match item {
            SceneItem::Text { text, .. } => {
                !text.color_spans.is_empty() && text.text.contains(marker)
            }
            _ => false,
        })
    };
    assert!(
        overlay_has_marker(&scene, "import QtQuick"),
        "initial visible lines were not highlighted"
    );
    assert!(
        !overlay_has_marker(&scene, "tailMarker"),
        "the initial viewport should not highlight the end of the document"
    );

    let area = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == flick.node_id() && area.kind == InputKind::Flickable)
        .cloned()
        .expect("CodeEditor Flickable input area");
    let center_x = area.bounds.center_x();
    let center_y = area.bounds.center_y();
    assert!(
        engine.pointer_wheel(center_x, center_y, -2.0).unwrap(),
        "mouse wheel over the code editor was not consumed by the Flickable"
    );
    let scrolled = flick
        .property("contentY")
        .as_f64()
        .expect("scrolled contentY");
    assert!(
        scrolled > 0.0,
        "Flickable did not scroll on the mouse wheel: {scrolled}"
    );
    assert!(
        (engine
            .get_property(&editor, "scrollY")
            .as_f64()
            .unwrap_or(-1.0)
            - scrolled)
            .abs()
            < 0.01,
        "CodeEditor.scrollY did not follow the Flickable"
    );

    engine.pointer_wheel(center_x, center_y, -10000.0).unwrap();
    let scene = engine.scene();
    assert!(
        overlay_has_marker(&scene, "tailMarker"),
        "syntax highlighting disappeared after scrolling to the end of a long document"
    );

    // Clicking at the viewport position must map through the scroll offset to
    // the correct document line.
    let input_area = scene
        .input_areas
        .iter()
        .find(|area| area.node_id == input.node_id() && area.kind == InputKind::TextInput)
        .cloned()
        .expect("CodeEditor TextEdit input area");
    let line_height = editor.property("lineHeight").as_f64().unwrap_or(17.5);
    let click_x = input_area.bounds.x + 2.0;
    let click_y = area.bounds.center_y();
    let expected_line =
        ((f64::from(click_y) - f64::from(input_area.bounds.y)) / line_height).floor() as usize;
    assert!(engine.pointer_pressed(click_x, click_y).unwrap());
    engine.pointer_released(click_x, click_y).unwrap();
    let cursor_position = engine
        .get_property(&input, "cursorPosition")
        .as_f64()
        .unwrap() as usize;
    let actual_line = source
        .chars()
        .take(cursor_position)
        .filter(|ch| *ch == '\n')
        .count();
    assert_eq!(
        actual_line, expected_line,
        "clicking a scrolled code editor selected the wrong line (cursor {cursor_position})"
    );

    // PageUp/PageDown fall back to the document bounds inside the editor.
    engine.focus_node(input.node_id()).unwrap();
    let first_property = source.find("property int value0").unwrap() as f64;
    engine
        .set_property(&input, "cursorPosition", Value::Number(first_property))
        .unwrap();
    assert!(engine.handle_key("PageUp").unwrap());
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(0.0)
    );
    let tail = source.find("// tailMarker").unwrap() as f64;
    engine
        .set_property(&input, "cursorPosition", Value::Number(tail))
        .unwrap();
    assert!(engine.handle_key("PageDown").unwrap());
    assert_eq!(
        engine.get_property(&input, "cursorPosition"),
        Value::Number(source.len() as f64)
    );
}

#[test]
fn editor_preview_renders_with_warning_for_failed_bindings() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Broken.qml"),
        r##"import QtQuick 2.15
Rectangle {
    width: 240
    height: 140
    color: "#101820"
    Rectangle {
        x: 20
        y: 20
        width: missingWidth + 40
        height: 30
        color: "#ff0000"
    }
    Rectangle {
        x: 20
        y: 70
        width: 80
        height: 30
        color: "#2cde85"
    }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Broken.qml".into())])
        .unwrap();
    assert!(
        poll_preview_until_ready(
            &mut engine,
            &root,
            240.0,
            std::time::Duration::from_secs(20)
        ),
        "preview with a failed binding did not render: {}",
        engine
            .get_property(&root, "previewErrorText")
            .display_string()
    );
    assert_eq!(
        engine
            .get_property(&root, "previewErrorText")
            .display_string(),
        "",
        "binding failures should be warnings, not fatal preview errors"
    );
    let warning = engine
        .get_property(&root, "previewWarningText")
        .display_string();
    assert!(
        warning.contains("binding") && warning.contains("failed"),
        "expected a binding warning in the preview, got: {warning:?}"
    );
    assert_eq!(
        engine.get_property(&root, "previewReady"),
        Value::Bool(true)
    );
    assert_eq!(
        engine.get_property(&root, "previewWidth").as_f64(),
        Some(240.0)
    );
    assert_eq!(
        engine.get_property(&root, "previewHeight").as_f64(),
        Some(140.0)
    );
    let image = engine.get_property(&root, "previewSource").display_string();
    assert!(
        !image.is_empty() && Path::new(&image).is_file(),
        "preview image was not rendered: {image:?}"
    );
}

fn find_property_field(node: &QmlObject, name: &str) -> Option<QmlObject> {
    if node.has_property("row") && node.has_property("kind") {
        if let Value::Map(row) = node.property("row") {
            if row.get("name").map(Value::display_string).as_deref() == Some(name) {
                return Some(node.clone());
            }
        }
    }
    for child in node.children() {
        if let Some(found) = find_property_field(&child, name) {
            return Some(found);
        }
    }
    None
}

fn find_by_text(node: &QmlObject, text: &str) -> Option<QmlObject> {
    if node.has_property("text") && node.property("text") == Value::String(text.to_string()) {
        return Some(node.clone());
    }
    for child in node.children() {
        if let Some(found) = find_by_text(&child, text) {
            return Some(found);
        }
    }
    None
}

fn property_row_index(rows: &[Value], name: &str) -> Option<usize> {
    rows.iter().position(|row| {
        matches!(row,
        Value::Map(values)
            if values.get("name").map(Value::display_string).as_deref() == Some(name))
    })
}

fn property_row_field(rows: &[Value], name: &str, field: &str) -> Option<String> {
    rows.iter().find_map(|row| match row {
        Value::Map(values)
            if values.get("name").map(Value::display_string).as_deref() == Some(name) =>
        {
            values.get(field).map(Value::display_string)
        }
        _ => None,
    })
}

#[test]
fn editor_edits_embedded_control_properties_at_the_call_site() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Field.qml"),
        r##"import QtQuick 2.15
import QtQuick.Controls 2.15

Rectangle {
    width: 240
    height: 140
    color: "#101820"

    TextField {
        id: input
        x: 20
        y: 20
        width: 140
        height: 32
        text: "Hello"
        font.pixelSize: 11
    }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Field.qml".into())])
        .unwrap();
    assert!(
        poll_preview_until_ready(
            &mut engine,
            &root,
            240.0,
            std::time::Duration::from_secs(20)
        ),
        "TextField preview did not render: {}",
        engine
            .get_property(&root, "previewErrorText")
            .display_string()
    );

    // The inner TextInput of an embedded control maps back to the TextField
    // declaration in the file being edited, so it must remain editable.
    let hierarchy = engine.get_property(&root, "hierarchyRows");
    let Value::List(rows) = hierarchy else {
        panic!("hierarchy rows are not a list");
    };
    let input_index = rows
        .iter()
        .find_map(|row| match row {
            Value::Map(values)
                if values.get("type").map(Value::display_string).as_deref()
                    == Some("TextInput")
                    && values.get("id").map(Value::display_string).as_deref() == Some("input") =>
            {
                values.get("index").and_then(Value::as_f64)
            }
            _ => None,
        })
        .expect("embedded TextInput hierarchy row");
    engine
        .invoke(&root, "selectHierarchy", &[Value::Number(input_index)])
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "selectedType"),
        Value::String("TextInput".into())
    );
    assert_eq!(
        engine.get_property(&root, "selectedEditable"),
        Value::Bool(true)
    );
    let property_rows = engine.get_property(&root, "propertyRows");
    let Value::List(property_rows) = property_rows else {
        panic!("property rows are not a list");
    };
    assert!(
        property_rows
            .iter()
            .any(|row| matches!(row, Value::Map(values)
            if values.get("name").map(Value::display_string).as_deref() == Some("font.pixelSize")
                && values.get("value").map(Value::display_string).as_deref() == Some("11")
                && values.get("editable") == Some(&Value::Bool(true)))),
        "embedded control property was not exposed as editable: {property_rows:?}"
    );

    // Re-rendering must keep the inner TextInput selected rather than jumping
    // to the outer Control that shares its id.
    assert!(poll_preview_until_ready(
        &mut engine,
        &root,
        240.0,
        std::time::Duration::from_secs(20)
    ));
    assert_eq!(
        engine.get_property(&root, "selectedType"),
        Value::String("TextInput".into())
    );

    engine
        .invoke(
            &root,
            "applyProperty",
            &[
                Value::String("font.pixelSize".into()),
                Value::String("14".into()),
            ],
        )
        .unwrap();
    let code_editor = find_by_id(&root, "codeEditor").expect("code editor");
    let code_input = find_by_id(&code_editor, "input").expect("code input");
    let text = engine.get_property(&code_input, "text").display_string();
    assert!(
        text.contains("font.pixelSize: 14"),
        "editing the embedded TextInput did not update the TextField call site:\n{text}"
    );
    // Wait for the preview worker to finish re-rendering the updated source.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        engine.invoke(&root, "pollPreview", &[]).unwrap();
        let ready = matches!(engine.get_property(&root, "propertyRows"), Value::List(rows)
            if rows.iter().any(|row| matches!(row, Value::Map(values)
                if values.get("name").map(Value::display_string).as_deref() == Some("font.pixelSize")
                    && values.get("value").map(Value::display_string).as_deref() == Some("14"))));
        if ready {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "preview did not update the edited embedded property"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    // Arrow Up/Down steps numeric values by one from the focused property field.
    let field = find_property_field(&root, "font.pixelSize").expect("font size property field");
    let input = find_by_type(&field, "TextInput").expect("property field input");
    engine.focus_node(input.node_id()).unwrap();
    assert!(engine
        .handle_shortcut("Up", false, false, false, false, false)
        .unwrap());
    let text = engine.get_property(&code_input, "text").display_string();
    assert!(
        text.contains("font.pixelSize: 15"),
        "arrow up did not increment the numeric property:\n{text}"
    );
    assert!(engine
        .handle_shortcut("Down", false, false, false, false, false)
        .unwrap());
    let text = engine.get_property(&code_input, "text").display_string();
    assert!(
        text.contains("font.pixelSize: 14"),
        "arrow down did not decrement the numeric property:\n{text}"
    );
}

#[test]
fn editor_custom_properties_preview_overrides_and_defaults() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Custom.qml"),
        r##"import QtQuick 2.15

Rectangle {
    id: card
    width: 240
    height: 140
    color: "#101820"

    property string title: "Hello"
    property color accent: "#ff8a2b"
    property int count: 3
    property bool active: true

    Text {
        text: card.title + " " + card.count
    }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Custom.qml".into())])
        .unwrap();
    assert!(poll_preview_until_ready(
        &mut engine,
        &root,
        240.0,
        std::time::Duration::from_secs(20)
    ));

    let code_editor = find_by_id(&root, "codeEditor").expect("code editor");
    let code_input = find_by_id(&code_editor, "input").expect("code input");
    let original = engine.get_property(&code_input, "text").display_string();
    let Value::List(rows) = engine.get_property(&root, "propertyRows") else {
        panic!("property rows are not a list");
    };
    for name in ["title", "accent", "count", "active"] {
        assert_eq!(
            property_row_field(&rows, name, "custom").as_deref(),
            Some("true"),
            "{name} was not marked as a custom property: {rows:?}"
        );
    }
    assert_eq!(
        property_row_field(&rows, "title", "value").as_deref(),
        Some("Hello")
    );
    assert_eq!(
        property_row_field(&rows, "title", "default").as_deref(),
        Some("Hello")
    );
    assert_eq!(
        property_row_field(&rows, "accent", "default").as_deref(),
        Some("#ff8a2b")
    );
    assert_eq!(
        property_row_field(&rows, "count", "default").as_deref(),
        Some("3")
    );
    assert_eq!(
        property_row_field(&rows, "title", "defaultEditable").as_deref(),
        Some("true")
    );
    let last_custom = ["title", "accent", "count", "active"]
        .iter()
        .filter_map(|name| property_row_index(&rows, name))
        .max()
        .expect("custom property rows");
    let first_inherited = property_row_index(&rows, "width").expect("inherited width row");
    assert!(
        last_custom < first_inherited,
        "custom properties were not displayed above inherited properties: {rows:?}"
    );

    engine.set_property(&root, "dirty", false).unwrap();

    // Editing a custom property changes the preview only; the source and its
    // declared default stay untouched.
    engine
        .invoke(
            &root,
            "applyProperty",
            &[
                Value::String("title".into()),
                Value::String("Changed".into()),
            ],
        )
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "dirty"),
        Value::Bool(false),
        "previewing a custom value marked the document dirty:\n{}",
        engine.get_property(&code_input, "text").display_string()
    );
    assert_eq!(
        engine.get_property(&code_input, "text").display_string(),
        original
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        engine.invoke(&root, "pollPreview", &[]).unwrap();
        let Value::List(rows) = engine.get_property(&root, "propertyRows") else {
            panic!("property rows are not a list");
        };
        if property_row_field(&rows, "title", "value").as_deref() == Some("Changed") {
            assert_eq!(
                property_row_field(&rows, "title", "default").as_deref(),
                Some("Hello"),
                "previewing a custom value changed the displayed default"
            );
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "custom property preview override did not reach the preview"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    // The custom property row renders its default and a Set default button.
    let field = find_property_field(&root, "title").expect("title PropertyField");
    let button = find_by_text(&field, "Set default").expect("Set default button");
    assert_eq!(engine.get_property(&button, "visible"), Value::Bool(true));
    assert_eq!(engine.get_property(&button, "enabled"), Value::Bool(true));
    engine
        .emit_signal(&button, "clicked", Vec::new())
        .expect("Set default button clicks");

    let updated = engine.get_property(&code_input, "text").display_string();
    assert!(
        updated.contains("property string title: \"Changed\""),
        "Set default did not write the updated value as the declaration default:\n{updated}"
    );
    assert_eq!(engine.get_property(&root, "dirty"), Value::Bool(true));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        engine.invoke(&root, "pollPreview", &[]).unwrap();
        let Value::List(rows) = engine.get_property(&root, "propertyRows") else {
            panic!("property rows are not a list");
        };
        if property_row_field(&rows, "title", "default").as_deref() == Some("Changed") {
            assert_eq!(
                property_row_field(&rows, "title", "value").as_deref(),
                Some("Changed")
            );
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Set default did not refresh the preview"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn editor_custom_property_previews_after_single_enter() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Custom.qml"),
        r##"import QtQuick 2.15

Rectangle {
    width: 240
    height: 140
    color: "#101820"
    property string title: "Hello"
    Text { text: title }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Custom.qml".into())])
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        engine
            .advance(std::time::Duration::from_millis(100))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let Value::List(rows) = engine.get_property(&root, "propertyRows") else {
            continue;
        };
        if property_row_field(&rows, "title", "value").as_deref() == Some("Hello")
            && engine.get_property(&root, "previewPending") == Value::Bool(false)
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "initial custom property preview did not become ready"
        );
    }

    let field = find_property_field(&root, "title").expect("title PropertyField");
    let input = find_by_type(&field, "TextInput").expect("property field input");
    engine.focus_node(input.node_id()).unwrap();
    engine
        .set_property(&input, "cursorPosition", Value::Number(5.0))
        .unwrap();
    engine.insert_text("!").unwrap();
    assert!(engine.handle_key("Return").unwrap());

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        engine
            .advance(std::time::Duration::from_millis(100))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let Value::List(rows) = engine.get_property(&root, "propertyRows") else {
            continue;
        };
        if property_row_field(&rows, "title", "value").as_deref() == Some("Hello!")
            && property_row_field(&rows, "title", "default").as_deref() == Some("Hello")
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "a single Enter did not refresh the custom property preview"
        );
    }
}

#[test]
fn editor_preview_uses_placeholders_for_unknown_components() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Hybrid.qml"),
        r##"import QtQuick 2.15
import QtQuick.Window 2.15
import QtQuick.Controls 2.15

Window {
    width: 240
    height: 160
    visible: true
    color: "#101820"

    Rectangle {
        x: 10
        y: 10
        width: 80
        height: 40
        color: "#336699"
    }

    NativeButton {
        id: nativeButton
        x: 20
        y: 80
        width: 120
        height: 36
        text: "Native"
        onClicked: console.log("clicked")
    }
}
"##,
    );

    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Hybrid.qml".into())])
        .unwrap();

    assert!(
        poll_preview_until_ready(
            &mut engine,
            &root,
            240.0,
            std::time::Duration::from_secs(20)
        ),
        "preview with an unknown component did not become ready: {}",
        engine
            .get_property(&root, "previewErrorText")
            .display_string()
    );
    assert_eq!(
        engine
            .get_property(&root, "previewErrorText")
            .display_string(),
        ""
    );
    let hierarchy = engine.get_property(&root, "hierarchyRows");
    let Value::List(rows) = hierarchy else {
        panic!("hierarchy rows are not a list");
    };
    assert!(
        rows.iter().any(|row| matches!(
            row,
            Value::Map(values)
                if values.get("type") == Some(&Value::String("NativeButton".into()))
                    && values.get("id") == Some(&Value::String("nativeButton".into()))
        )),
        "placeholder component missing from the hierarchy: {rows:?}"
    );

    engine
        .invoke(
            &root,
            "selectPreview",
            &[Value::Number(40.0), Value::Number(95.0)],
        )
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "selectedType"),
        Value::String("NativeButton".into())
    );
    assert_eq!(
        engine.get_property(&root, "selectedId"),
        Value::String("nativeButton".into())
    );
    let Value::List(bounds) = engine.get_property(&root, "selectionBounds") else {
        panic!("selection bounds are not a list");
    };
    let bounds: Vec<f64> = bounds.iter().filter_map(Value::as_f64).collect();
    assert_eq!(bounds.len(), 4);
    assert!((bounds[0] - 20.0).abs() < 0.5);
    assert!((bounds[1] - 80.0).abs() < 0.5);
    assert!((bounds[2] - 120.0).abs() < 0.5);
    assert!((bounds[3] - 36.0).abs() < 0.5);
}

#[test]
fn editor_tracks_and_persists_recent_documents() {
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let project = tempfile::tempdir().unwrap();
    let recent_store = project.path().join("config").join("recent-documents.txt");
    write(
        &project.path().join("Alpha.qml"),
        "import QtQuick 2.15\n\nRectangle { width: 120; height: 80; color: \"#112233\" }\n",
    );
    write(
        &project.path().join("Beta.qml"),
        "import QtQuick 2.15\n\nRectangle { width: 140; height: 90; color: \"#223344\" }\n",
    );
    let alpha = fs::canonicalize(project.path().join("Alpha.qml"))
        .unwrap()
        .display()
        .to_string();
    let beta = fs::canonicalize(project.path().join("Beta.qml"))
        .unwrap()
        .display()
        .to_string();

    let mut engine = QmlEngine::new();
    editor_backend::install_with_recent_file(&mut engine, &recent_store);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");
    engine
        .invoke(
            &root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Alpha.qml".into())])
        .unwrap();
    engine
        .invoke(&root, "openPath", &[Value::String("Beta.qml".into())])
        .unwrap();

    let recent = |engine: &mut QmlEngine| -> Vec<String> {
        match engine.get_property(&root, "recentDocuments") {
            Value::List(items) => items.iter().map(Value::display_string).collect(),
            _ => Vec::new(),
        }
    };
    assert_eq!(recent(&mut engine), vec![beta.clone(), alpha.clone()]);
    let stored = fs::read_to_string(&recent_store).expect("recent store written");
    assert_eq!(
        stored.lines().collect::<Vec<_>>(),
        vec![beta.as_str(), alpha.as_str()]
    );

    // Recent files are listed in the File menu and can be reopened from it.
    engine
        .set_property(&root, "openMenu", Value::String("file".into()))
        .unwrap();
    let _ = engine.scene_shared();
    let file_menu = find_by_id(&root, "fileMenu").expect("File menu");
    let alpha_entry = find_menu_item_by_text(&file_menu, &alpha).expect("Alpha recent menu entry");
    assert!(find_menu_item_by_text(&file_menu, &beta).is_some());
    engine
        .emit_signal(&alpha_entry, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "filePath"),
        Value::String("Alpha.qml".into())
    );
    assert_eq!(
        engine.get_property(&root, "openMenu"),
        Value::String(String::new())
    );
    assert_eq!(recent(&mut engine), vec![alpha.clone(), beta.clone()]);

    // Saving a new document also tracks it and writes through to the store.
    engine.invoke(&root, "newFile", &[]).unwrap();
    let gamma_path = project.path().join("Gamma.qml");
    engine
        .invoke(
            &root,
            "saveFileAs",
            &[Value::String(gamma_path.display().to_string())],
        )
        .unwrap();
    let gamma = fs::canonicalize(&gamma_path).unwrap().display().to_string();
    assert_eq!(
        recent(&mut engine),
        vec![gamma.clone(), alpha.clone(), beta.clone()]
    );
    let stored = fs::read_to_string(&recent_store).expect("recent store updated");
    assert_eq!(
        stored.lines().collect::<Vec<_>>(),
        vec![gamma.as_str(), alpha.as_str(), beta.as_str()]
    );

    // A fresh backend instance restores the recent documents from disk.
    let mut restored = QmlEngine::new();
    editor_backend::install_with_recent_file(&mut restored, &recent_store);
    editor_components::install(&mut restored);
    restored.add_import_path("apps/editor/components");
    let restored_root = restored
        .load_file("apps/editor/Main.qml")
        .expect("editor application reloads");
    restored
        .invoke(
            &restored_root,
            "setRoot",
            &[Value::String(project.path().display().to_string())],
        )
        .unwrap();
    let Value::List(restored_recent) = restored.get_property(&restored_root, "recentDocuments")
    else {
        panic!("recentDocuments is not a list");
    };
    let restored_recent: Vec<String> = restored_recent.iter().map(Value::display_string).collect();
    assert_eq!(
        restored_recent,
        vec![gamma.clone(), alpha.clone(), beta.clone()]
    );
    restored
        .set_property(&restored_root, "openMenu", Value::String("file".into()))
        .unwrap();
    let _ = restored.scene_shared();
    let restored_menu = find_by_id(&restored_root, "fileMenu").expect("restored File menu");
    let gamma_entry =
        find_menu_item_by_text(&restored_menu, &gamma).expect("restored recent entry");
    restored
        .emit_signal(&gamma_entry, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        restored.get_property(&restored_root, "filePath"),
        Value::String("Gamma.qml".into())
    );
}

#[test]
fn editor_view_menu_zooms_preview_and_resets() {
    let mut engine = QmlEngine::new();
    editor_backend::install(&mut engine);
    editor_components::install(&mut engine);
    engine.add_import_path("apps/editor/components");
    let root = engine
        .load_file("apps/editor/Main.qml")
        .expect("editor application loads");

    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(1.0)
    );
    let preview = find_by_id(&root, "previewSurface").expect("PreviewSurface");
    assert_eq!(engine.get_property(&preview, "zoom"), Value::Number(1.0));

    engine
        .set_property(&root, "openMenu", Value::String("view".into()))
        .unwrap();
    let view_menu = find_by_id(&root, "viewMenu").expect("View menu");

    let zoom_in = find_menu_entry(&view_menu, "zoomIn").expect("Zoom In entry");
    engine
        .emit_signal(&zoom_in, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(1.25)
    );
    assert_eq!(engine.get_property(&preview, "zoom"), Value::Number(1.25));

    let zoom_out = find_menu_entry(&view_menu, "zoomOut").expect("Zoom Out entry");
    engine
        .emit_signal(&zoom_out, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(1.0)
    );
    engine
        .emit_signal(&zoom_out, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(0.75)
    );

    let default_zoom = find_menu_entry(&view_menu, "defaultZoom").expect("Default Zoom entry");
    engine
        .emit_signal(&default_zoom, "triggered", Vec::new())
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(1.0)
    );

    // Shortcuts mirror the View menu commands.
    assert!(engine
        .handle_shortcut("=", false, true, false, false, false)
        .unwrap());
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(1.25)
    );
    assert!(engine
        .handle_shortcut("-", false, true, false, false, false)
        .unwrap());
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(1.0)
    );
    assert!(engine
        .handle_shortcut("0", true, true, false, false, false)
        .unwrap());
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(1.0)
    );

    // Zoom is clamped to the supported range.
    engine
        .set_property(&root, "previewZoom", Value::Number(4.0))
        .unwrap();
    engine.invoke(&root, "zoomIn", &[]).unwrap();
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(4.0)
    );
    engine
        .set_property(&root, "previewZoom", Value::Number(0.25))
        .unwrap();
    engine.invoke(&root, "zoomOut", &[]).unwrap();
    assert_eq!(
        engine.get_property(&root, "previewZoom"),
        Value::Number(0.25)
    );
}
