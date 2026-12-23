#![cfg(all(feature = "engine", feature = "renderer"))]

use qmlrs::{QmlEngine, QmlObject, Value};

#[path = "../examples/todo/backend.rs"]
mod todo_backend;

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

#[test]
fn todo_backend_refreshes_the_model_after_add() {
    let mut engine = QmlEngine::new();
    todo_backend::install(&mut engine);
    let root = engine
        .load_file("examples/todo/Main.qml")
        .expect("todo example loads");
    let input = find_by_id(&root, "input").expect("todo input");
    engine
        .set_property(&input, "text", Value::String("Ship the fix".into()))
        .unwrap();
    engine.invoke(&root, "addTodo", &[]).expect("add todo");
    let list = find_by_id(&root, "list").expect("todo list");
    let model = engine.get_property(&list, "model");
    assert_eq!(model.as_model().expect("model binding").row_count(), 4);

    let scene = engine.scene();
    assert!(
        scene.items.iter().any(|item| matches!(
            item,
            qmlrs::SceneItem::Text { text, .. } if text.text.contains("Ship the fix")
        )),
        "added todo was not rendered"
    );
    assert!(
        scene.items.iter().any(|item| matches!(
            item,
            qmlrs::SceneItem::Text { text, .. } if text.text.contains("Rust model · 4 items")
        )),
        "model count binding did not update"
    );
}
