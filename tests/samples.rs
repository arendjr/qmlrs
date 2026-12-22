#![cfg(all(feature = "engine", feature = "renderer"))]

use std::cell::RefCell;
use std::rc::Rc;

use qmlrs::{
    HeadlessRenderer, ListModel, ModelHandle, QObject, QmlEngine, QmlObject, Rect, Scene, Value,
};

fn engine() -> QmlEngine {
    let mut engine = QmlEngine::new();
    engine.add_import_path("examples/common");
    engine
}

fn text_bounds(scene: &Scene, value: &str) -> Option<Rect> {
    scene.items.iter().find_map(|item| match item {
        qmlrs::SceneItem::Text { text, .. } if text.text == value => Some(text.bounds),
        _ => None,
    })
}

fn text_bounds_containing(scene: &Scene, value: &str) -> Option<Rect> {
    scene.items.iter().find_map(|item| match item {
        qmlrs::SceneItem::Text { text, .. } if text.text.contains(value) => Some(text.bounds),
        _ => None,
    })
}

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

fn find_text_with_value(node: &QmlObject, value: &str) -> Option<QmlObject> {
    if node.type_name() == "Text" && node.property("text").display_string() == value {
        return Some(node.clone());
    }
    for child in node.children() {
        if let Some(found) = find_text_with_value(&child, value) {
            return Some(found);
        }
    }
    None
}

#[test]
fn counter_example_loads_and_renders() {
    let mut engine = engine();
    let root = engine
        .load_file("examples/counter/Main.qml")
        .expect("counter sample loads");
    assert_eq!(root.type_name(), "Window");
    assert_eq!(engine.get_property(&root, "count"), Value::Number(0.0));
    let scene = engine.scene();
    assert!(scene.items.len() >= 10);
    assert!(scene.input_areas.len() >= 3);
}

#[test]
fn counter_mood_text_rerenders_when_count_changes() {
    let mut engine = engine();
    let root = engine
        .load_file("examples/counter/Main.qml")
        .expect("counter sample loads");
    let mood_text =
        find_text_with_value(&root, "Ready when you are").expect("initial mood text is visible");
    let initial_scene = engine.scene();
    let initial_bounds =
        text_bounds(&initial_scene, "Ready when you are").expect("initial mood scene item");

    engine.set_property(&root, "count", 1).unwrap();

    assert_eq!(
        engine.get_property(&root, "mood"),
        Value::String("Keep going!".into())
    );
    assert_eq!(
        engine.get_property(&mood_text, "text"),
        Value::String("Keep going!".into())
    );
    let updated_scene = engine.scene();
    let updated_bounds =
        text_bounds(&updated_scene, "Keep going!").expect("updated mood scene item");
    assert!(!updated_scene.items.iter().any(|item| matches!(
        item,
        qmlrs::SceneItem::Text { text, .. } if text.text == "Ready when you are"
    )));

    let mut renderer = match HeadlessRenderer::new(520, 600) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping pixel comparison: {error}");
            return;
        }
    };
    let before = renderer.render(&initial_scene).expect("initial frame");
    let after = renderer.render(&updated_scene).expect("updated frame");
    let left = initial_bounds.x.min(updated_bounds.x).floor().max(0.0) as usize;
    let top = initial_bounds.y.min(updated_bounds.y).floor().max(0.0) as usize;
    let right = initial_bounds
        .right()
        .max(updated_bounds.right())
        .ceil()
        .min(520.0) as usize;
    let bottom = initial_bounds
        .bottom()
        .max(updated_bounds.bottom())
        .ceil()
        .min(600.0) as usize;
    let changed_pixels = (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .filter(|(x, y)| {
            let index = (y * 520 + x) * 4;
            before[index..index + 4] != after[index..index + 4]
        })
        .count();
    assert!(
        changed_pixels > 20,
        "the displayed mood text did not change ({changed_pixels} pixels changed)"
    );
}

#[test]
fn animations_example_runs_and_updates_properties() {
    use std::time::Duration;

    let mut engine = engine();
    let root = engine
        .load_file("examples/animations/Main.qml")
        .expect("animations sample loads");
    let traveler = find_by_id(&root, "traveler").expect("traveler exists");
    let initial_x = engine.get_property(&traveler, "x").as_f64().unwrap();
    engine.advance(Duration::from_millis(400)).unwrap();
    let moved_x = engine.get_property(&traveler, "x").as_f64().unwrap();
    assert!(
        (moved_x - initial_x).abs() > 1.0,
        "traveler did not animate"
    );

    for _ in 0..20 {
        engine.advance(Duration::from_millis(50)).unwrap();
    }
    let fps = root
        .children()
        .iter()
        .flat_map(|child| child.children())
        .find(|child| child.type_name() == "FrameAnimation")
        .map(|frame| engine.get_property(&frame, "fps").as_f64().unwrap_or(0.0))
        .unwrap_or(0.0);
    assert!(fps > 0.0, "FPS counter did not update");
    assert!(engine.has_running_timers());
    assert!(!engine.scene().items.is_empty());
}

#[test]
fn transforms_example_builds_non_identity_transforms() {
    use std::time::Duration;

    let mut engine = engine();
    engine
        .load_file("examples/transforms/Main.qml")
        .expect("transforms sample loads");
    engine.advance(Duration::from_millis(250)).unwrap();
    let scene = engine.scene();
    assert!(scene.items.iter().any(|item| matches!(
        item,
        qmlrs::SceneItem::Rect { transform, .. } if !transform.is_identity()
    )));
}

#[test]
fn texttransforms_example_transforms_glyphs_and_supports_selection() {
    use std::time::Duration;

    let mut engine = engine();
    let root = engine
        .load_file("examples/texttransforms/Main.qml")
        .expect("text transforms sample loads");

    let text_transform = |scene: &Scene, value: &str| {
        scene
            .items
            .iter()
            .find_map(|item| match item {
                qmlrs::SceneItem::Text { text, .. } if text.text == value => Some(text.transform),
                _ => None,
            })
            .unwrap_or_else(|| panic!("text item {value:?}"))
    };

    let scene = engine.scene();
    let initial = text_transform(&scene, "GLYPHS");
    assert!(
        !initial.is_identity(),
        "direct text rotation/scale was not applied to glyphs"
    );
    let inherited = text_transform(&scene, "inherited transform");
    assert!(
        !inherited.is_identity(),
        "text did not inherit its rotated container transform"
    );
    assert!(!text_transform(&scene, "SCALED").is_identity());

    engine.advance(Duration::from_millis(300)).unwrap();
    let animated = text_transform(&engine.scene(), "GLYPHS");
    assert_ne!(
        animated, initial,
        "animating the text rotation did not update its glyph transform"
    );

    let input = find_by_id(&root, "selectionInput").expect("selection input exists");
    let content = engine.get_property(&input, "text").display_string();
    let count = content.chars().count();
    engine.focus_node(input.node_id()).unwrap();
    engine.handle_key_with_modifiers("a", false, true).unwrap();
    assert_eq!(
        engine.get_property(&input, "selectionStart"),
        Value::Number(0.0)
    );
    assert_eq!(
        engine.get_property(&input, "selectionEnd"),
        Value::Number(count as f64)
    );
    assert_eq!(
        engine.get_property(&input, "selectedText"),
        Value::String(content.clone())
    );
    let scene = engine.scene();
    let text = scene
        .items
        .iter()
        .find_map(|item| match item {
            qmlrs::SceneItem::Text { node_id, text }
                if *node_id == input.node_id() && text.selection.is_some() =>
            {
                Some(text)
            }
            _ => None,
        })
        .expect("selection is painted for the input");
    assert_eq!(text.selection, Some((0, count)));

    let mut renderer = match HeadlessRenderer::new(960, 640) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping text transforms example render: {error}");
            return;
        }
    };
    renderer
        .render(&scene)
        .expect("text transforms example renders");
}

#[test]
fn gradients_example_contains_gradient_fills() {
    let mut engine = engine();
    engine
        .load_file("examples/gradients/Main.qml")
        .expect("gradients sample loads");
    let scene = engine.scene();
    let gradient_count = scene
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                qmlrs::SceneItem::Rect {
                    gradient: Some(_),
                    ..
                }
            )
        })
        .count();
    assert!(
        gradient_count >= 4,
        "expected gradient cards, got {gradient_count}"
    );
}

#[test]
fn shaders_example_compiles_and_renders() {
    let mut engine = engine();
    engine
        .load_file("examples/shaders/Main.qml")
        .expect("shaders sample loads");
    let scene = engine.scene();
    assert_eq!(
        scene
            .items
            .iter()
            .filter(|item| matches!(item, qmlrs::SceneItem::ShaderEffect { .. }))
            .count(),
        2
    );
    let mut renderer = match HeadlessRenderer::new(960, 640) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping shader example render: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("shader example renders");
    let sample = 250 * 960 * 4 + 260 * 4;
    assert!(
        pixels[sample] as u32 + pixels[sample + 1] as u32 + pixels[sample + 2] as u32 > 120,
        "plasma shader produced no visible color"
    );
}

#[test]
fn js_import_example_uses_module_functions() {
    let mut engine = engine();
    let root = engine
        .load_file("examples/jsimport/Main.qml")
        .expect("jsimport sample loads");
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(0.0));
    assert!(
        find_text_with_value(&root, "No interactions yet").is_some(),
        "initial module label was not evaluated"
    );
    assert_eq!(
        engine.get_property(&root, "accent"),
        Value::Color(qmlrs::Color::from_rgba8(0x79, 0xa8, 0xff, 255))
    );

    // The Interact button calls into the QML binding chain that uses Toolbox.
    assert!(engine.pointer_pressed(152.0, 469.0).unwrap());
    assert!(engine.pointer_released(152.0, 469.0).unwrap());
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(1.0));
    assert!(
        find_text_with_value(&root, "1 interaction").is_some(),
        "module label did not react to the button click"
    );

    // The module state button evaluates Toolbox.nextVisit() in a handler.
    assert!(engine.pointer_pressed(644.0, 361.0).unwrap());
    assert!(engine.pointer_released(644.0, 361.0).unwrap());
    assert_eq!(
        engine.get_property(&root, "moduleVisits"),
        Value::Number(1.0)
    );

    engine.set_property(&root, "clicks", 3).unwrap();
    assert!(
        find_text_with_value(&root, "3 interactions").is_some(),
        "module function did not update the label"
    );
    assert_eq!(
        engine.get_property(&root, "accent"),
        Value::Color(qmlrs::Color::from_rgba8(0xd5, 0x8c, 0xff, 255))
    );

    let scene = engine.scene();
    assert!(scene.items.len() > 20);
}

#[test]
fn states_example_animates_states_and_behaviors() {
    use std::time::Duration;

    let mut engine = engine();
    let root = engine
        .load_file("examples/states/Main.qml")
        .expect("states sample loads");
    let stage = find_by_id(&root, "stage").expect("stage exists");
    let pill = find_by_id(&root, "pill").expect("pill exists");
    let dot = find_by_id(&root, "dot").expect("dot exists");
    let behavior_card = find_by_id(&root, "behaviorCard").expect("behavior card exists");

    assert_eq!(
        engine.get_property(&stage, "state"),
        Value::String("resting".into())
    );
    assert_eq!(engine.get_property(&pill, "x"), Value::Number(26.0));

    engine.set_property(&stage, "state", "wide").unwrap();
    engine.advance(Duration::from_millis(500)).unwrap();
    assert_eq!(engine.get_property(&pill, "width"), Value::Number(330.0));
    assert_eq!(engine.get_property(&pill, "height"), Value::Number(62.0));
    assert_eq!(
        engine.get_property(&pill, "color"),
        Value::Color(qmlrs::Color::from_rgba8(0x3d, 0xdc, 0x97, 255))
    );

    engine.set_property(&stage, "state", "tall").unwrap();
    engine.advance(Duration::from_millis(500)).unwrap();
    assert_eq!(engine.get_property(&pill, "width"), Value::Number(84.0));
    assert_eq!(engine.get_property(&pill, "height"), Value::Number(202.0));

    engine.set_property(&dot, "x", 276).unwrap();
    engine.advance(Duration::from_millis(500)).unwrap();
    assert_eq!(engine.get_property(&dot, "x"), Value::Number(276.0));

    engine.set_property(&behavior_card, "hue", 1).unwrap();
    engine.advance(Duration::from_millis(400)).unwrap();
    assert_eq!(
        engine.get_property(&dot, "color"),
        Value::Color(qmlrs::Color::from_rgba8(0x3d, 0xdc, 0x97, 255))
    );

    assert!(engine.scene().items.len() > 20);

    let mut renderer = match HeadlessRenderer::new(960, 640) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping states example render: {error}");
            return;
        }
    };
    let pixels = renderer
        .render(&engine.scene())
        .expect("states example renders");
    let index = (260 * 960 + 244) * 4;
    assert!(
        pixels[index] > 150 && pixels[index + 2] > 150 && pixels[index + 1] < 150,
        "the tall state's pill was not painted"
    );
}

#[test]
fn states_example_covers_when_extend_and_change_scripts() {
    use std::time::Duration;

    let mut engine = engine();
    let root = engine
        .load_file("examples/states/Main.qml")
        .expect("states sample loads");
    let when_stage = find_by_id(&root, "whenStage").expect("when stage exists");
    let when_pill = find_by_id(&root, "whenPill").expect("when pill exists");
    let extend_stage = find_by_id(&root, "extendStage").expect("extend stage exists");
    let extend_box = find_by_id(&root, "extendBox").expect("extend box exists");

    assert_eq!(
        engine.get_property(&when_stage, "state"),
        Value::String(String::new())
    );
    assert_eq!(
        engine.get_property(&when_pill, "width"),
        Value::Number(80.0)
    );
    assert_eq!(engine.get_property(&root, "scriptRuns"), Value::Number(0.0));

    engine.invoke(&root, "toggleWhen", &[]).unwrap();
    engine.advance(Duration::from_millis(320)).unwrap();
    assert_eq!(
        engine.get_property(&when_stage, "state"),
        Value::String("whenActive".into())
    );
    assert_eq!(
        engine.get_property(&when_pill, "width"),
        Value::Number(180.0)
    );
    assert_eq!(engine.get_property(&when_pill, "y"), Value::Number(150.0));

    engine.invoke(&root, "toggleWhen", &[]).unwrap();
    engine.advance(Duration::from_millis(320)).unwrap();
    assert_eq!(
        engine.get_property(&when_stage, "state"),
        Value::String(String::new())
    );
    assert_eq!(
        engine.get_property(&when_pill, "width"),
        Value::Number(80.0)
    );
    assert_eq!(engine.get_property(&when_pill, "y"), Value::Number(18.0));

    engine
        .invoke(&root, "setExtendState", &[Value::String("derived".into())])
        .unwrap();
    engine.advance(Duration::from_millis(320)).unwrap();
    assert_eq!(
        engine.get_property(&extend_stage, "state"),
        Value::String("derived".into())
    );
    assert_eq!(
        engine.get_property(&extend_box, "width"),
        Value::Number(160.0)
    );
    assert_eq!(
        engine.get_property(&extend_box, "height"),
        Value::Number(120.0)
    );
    assert_eq!(
        engine.get_property(&extend_box, "color"),
        Value::Color(qmlrs::Color::from_rgba8(0xd5, 0x8c, 0xff, 255))
    );

    engine
        .invoke(&root, "runScript", &[Value::String("baseScript".into())])
        .unwrap();
    assert_eq!(engine.get_property(&root, "scriptRuns"), Value::Number(1.0));
    assert_eq!(
        engine.get_property(&root, "scriptLog"),
        Value::String("Base state entered".into())
    );

    engine
        .invoke(
            &root,
            "runScript",
            &[Value::String("extendedScript".into())],
        )
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "scriptRuns"),
        Value::Number(12.0)
    );
    assert_eq!(
        engine.get_property(&root, "scriptLog"),
        Value::String("Extended script chain".into())
    );

    engine.invoke(&root, "resetScripts", &[]).unwrap();
    assert_eq!(engine.get_property(&root, "scriptRuns"), Value::Number(0.0));
    assert!(engine.scene().items.len() > 20);
}

#[test]
fn ownership_example_covers_live_state_bindings_and_animation_restoration() {
    use std::time::Duration;

    let mut engine = engine();
    let root = engine
        .load_file("examples/ownership/Main.qml")
        .expect("ownership sample loads");
    let live_box = find_by_id(&root, "liveBox").expect("live box exists");
    let animation_box = find_by_id(&root, "animationBox").expect("animation box exists");

    assert_eq!(engine.get_property(&live_box, "width"), Value::Number(40.0));
    engine.invoke(&root, "toggleWide", &[]).unwrap();
    engine.advance(Duration::from_millis(300)).unwrap();
    assert_eq!(engine.get_property(&live_box, "width"), Value::Number(80.0));

    engine.invoke(&root, "increaseBaseWidth", &[]).unwrap();
    assert_eq!(
        engine.get_property(&live_box, "width"),
        Value::Number(100.0),
        "PropertyChanges must stay live while the state is active"
    );
    engine.invoke(&root, "toggleWide", &[]).unwrap();
    engine.advance(Duration::from_millis(300)).unwrap();
    assert_eq!(engine.get_property(&live_box, "width"), Value::Number(50.0));
    engine.invoke(&root, "increaseBaseWidth", &[]).unwrap();
    assert_eq!(
        engine.get_property(&live_box, "width"),
        Value::Number(60.0),
        "the base binding must be restored after leaving the state"
    );

    assert_eq!(
        engine.get_property(&animation_box, "x"),
        Value::Number(20.0)
    );
    engine.invoke(&root, "startSlide", &[]).unwrap();
    engine.advance(Duration::from_millis(300)).unwrap();
    let mid_x = engine.get_property(&animation_box, "x").as_f64().unwrap();
    assert!((mid_x - 150.0).abs() < 3.0, "expected x≈150, got {mid_x}");

    engine.invoke(&root, "increaseBaseX", &[]).unwrap();
    assert_eq!(
        engine.get_property(&animation_box, "x"),
        Value::Number(mid_x),
        "the baseX binding must be suspended while the animation runs"
    );
    engine.advance(Duration::from_millis(400)).unwrap();
    assert_eq!(
        engine.get_property(&animation_box, "x"),
        Value::Number(30.0),
        "completing the animation must restore the baseX binding"
    );
    engine.invoke(&root, "increaseBaseX", &[]).unwrap();
    assert_eq!(
        engine.get_property(&animation_box, "x"),
        Value::Number(40.0)
    );

    engine.invoke(&root, "startSlide", &[]).unwrap();
    engine.advance(Duration::from_millis(100)).unwrap();
    engine.invoke(&root, "stopSlide", &[]).unwrap();
    engine.advance(Duration::from_millis(1)).unwrap();
    assert_eq!(
        engine.get_property(&animation_box, "x"),
        Value::Number(40.0),
        "stopping the animation must restore the baseX binding"
    );
    assert!(engine.scene().items.len() > 20);
}

#[test]
fn gallery_example_loads_image_and_repeater_grid() {
    let mut engine = engine();
    let root = engine
        .load_file("examples/gallery/Main.qml")
        .expect("gallery sample loads");
    let scene = engine.scene();
    assert!(scene
        .items
        .iter()
        .any(|item| matches!(item, qmlrs::SceneItem::Image { .. })));
    assert!(scene.items.len() > 20);
    assert!(text_bounds(&scene, "High-level controls").is_some());
    assert!(text_bounds(&scene, "Low-level primitives").is_some());
    assert!(text_bounds(&scene, "Selection controls").is_some());
    assert!(text_bounds(&scene, "Range and text controls").is_some());
    assert!(text_bounds(&scene, "Grid + Repeater").is_some());
    assert!(text_bounds(&scene, "Hover me").is_some());
    assert!(text_bounds(&scene, "Click me").is_some());
    assert!(text_bounds(&scene, "Small").is_some());
    assert!(text_bounds(&scene, "Notifications").is_some());
    assert!(text_bounds(&scene, "Type a message…").is_some());
    assert!(find_by_id(&root, "volumeSlider").is_some());
    assert!(find_by_id(&root, "notesArea").is_some());

    let button = find_by_id(&root, "clickButton").expect("gallery Button exists");
    let mouse = button
        .children()
        .into_iter()
        .find(|child| child.type_name() == "MouseArea")
        .expect("gallery Button MouseArea exists");
    let area = engine
        .scene()
        .input_areas
        .iter()
        .find(|area| area.node_id == mouse.node_id())
        .cloned()
        .expect("gallery Button input area exists");
    let x = area.bounds.center_x();
    let y = area.bounds.center_y();
    engine.pointer_pressed(x, y).unwrap();
    engine.pointer_released(x, y).unwrap();
    assert_eq!(engine.get_property(&root, "clicks"), Value::Number(1.0));
    assert!(
        text_bounds_containing(&engine.scene(), "Clicked 1×").is_some(),
        "gallery Button label did not update"
    );
}

#[test]
fn gallery_hover_tile_reacts_and_rows_share_a_center_line() {
    let mut engine = engine();
    let root = engine
        .load_file("examples/gallery/Main.qml")
        .expect("gallery sample loads");
    let hover_tile = find_by_id(&root, "hoverTile").expect("hover tile exists");
    let hover_area = find_by_id(&root, "hoverArea").expect("hover area exists");
    let area = engine
        .scene()
        .input_areas
        .iter()
        .find(|area| area.node_id == hover_area.node_id())
        .cloned()
        .expect("hover input area exists");
    let initial_color = engine.get_property(&hover_tile, "color");
    assert!(engine
        .pointer_moved(area.bounds.center_x(), area.bounds.center_y())
        .unwrap());
    assert_eq!(
        engine.get_property(&hover_area, "containsMouse"),
        Value::Bool(true)
    );
    assert_ne!(
        engine.get_property(&hover_tile, "color"),
        initial_color,
        "hovering the tile did not change its colour"
    );
    assert!(engine.pointer_moved(5.0, 5.0).unwrap());
    assert_eq!(
        engine.get_property(&hover_area, "containsMouse"),
        Value::Bool(false)
    );

    let scene = engine.scene();
    let check_text = text_bounds(&scene, "Accent border").expect("checkbox label");
    let clicks_text = text_bounds(&scene, "No clicks yet").expect("clicks counter label");
    let check_center = check_text.y + check_text.height / 2.0;
    let clicks_center = clicks_text.y + clicks_text.height / 2.0;
    assert!(
        (check_center - clicks_center).abs() < 1.0,
        "checkbox and counter text are not vertically aligned: {check_text:?} vs {clicks_text:?}"
    );
}

struct SampleModel;

impl ListModel for SampleModel {
    fn row_count(&self) -> usize {
        2
    }
    fn role_names(&self) -> Vec<String> {
        vec!["title".into(), "done".into()]
    }
    fn data(&self, row: usize, role: &str) -> Value {
        match (row, role) {
            (0, "title") => Value::String("Design the runtime".into()),
            (0, "done") => Value::Bool(true),
            (1, "title") => Value::String("Ship the sample".into()),
            (1, "done") => Value::Bool(false),
            _ => Value::Undefined,
        }
    }
}

struct SampleBackend {
    model: Rc<RefCell<SampleModel>>,
}

impl QObject for SampleBackend {
    fn type_name(&self) -> &'static str {
        "TodoBackend"
    }
    fn property_names(&self) -> Vec<String> {
        vec!["todos".into()]
    }
    fn get_property(&self, name: &str) -> Option<Value> {
        (name == "todos").then(|| Value::Model(ModelHandle::from_model(self.model.clone())))
    }
    fn method_names(&self) -> Vec<String> {
        vec!["add".into(), "toggle".into()]
    }
    fn invoke(&mut self, method: &str, _args: &[Value]) -> Result<Value, String> {
        match method {
            "add" | "toggle" => Ok(Value::Undefined),
            _ => Err(format!("unknown method {method}")),
        }
    }
}

#[test]
fn todo_example_loads_with_rust_backend() {
    let mut engine = engine();
    engine.set_context_object(
        "backend",
        SampleBackend {
            model: Rc::new(RefCell::new(SampleModel)),
        },
    );
    engine
        .load_file("examples/todo/Main.qml")
        .expect("todo sample loads");
    let scene = engine.scene();
    assert!(scene.items.len() > 10);
    assert!(scene
        .input_areas
        .iter()
        .any(|area| area.kind == qmlrs::InputKind::TextInput));
    let first = text_bounds_containing(&scene, "Design the runtime")
        .expect("first todo delegate was not laid out");
    let second = text_bounds_containing(&scene, "Ship the sample")
        .expect("second todo delegate was not laid out");
    assert!(first.width > 100.0);
    assert!(second.width > 100.0);
    assert!(first.x > 40.0, "delegate text ignored its left anchor");
}

#[test]
fn todo_example_renders_delegate_rows_as_pixels() {
    let mut engine = engine();
    engine.set_context_object(
        "backend",
        SampleBackend {
            model: Rc::new(RefCell::new(SampleModel)),
        },
    );
    engine
        .load_file("examples/todo/Main.qml")
        .expect("todo sample loads");
    let scene = engine.scene();
    let first = text_bounds_containing(&scene, "Design the runtime").expect("first row bounds");
    let second = text_bounds_containing(&scene, "Ship the sample").expect("second row bounds");

    let mut renderer = match HeadlessRenderer::new(720, 760) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("skipping pixel comparison: {error}");
            return;
        }
    };
    let pixels = renderer.render(&scene).expect("todo frame renders");
    for bounds in [first, second] {
        let changed = (bounds.y.max(0.0) as usize..bounds.bottom().min(760.0) as usize)
            .flat_map(|y| {
                (bounds.x.max(0.0) as usize..bounds.right().min(720.0) as usize)
                    .map(move |x| (x, y))
            })
            .filter(|(x, y)| {
                let index = (y * 720 + x) * 4;
                pixels[index] as u32 + pixels[index + 1] as u32 + pixels[index + 2] as u32 > 300
            })
            .count();
        assert!(changed > 10, "todo row text was not rendered");
    }
}
