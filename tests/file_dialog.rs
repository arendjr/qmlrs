#![cfg(feature = "engine")]

use qmlrs::{QmlEngine, Value};

fn find_by_id(node: &qmlrs::QmlObject, id: &str) -> Option<qmlrs::QmlObject> {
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
fn file_dialog_lists_files_and_emits_accepted() {
    // Tests must exercise the embedded QML dialog even in builds that link
    // native dialogs, instead of opening a portal in CI.
    std::env::set_var("QMLRS_DISABLE_NATIVE_DIALOGS", "1");
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("nested")).unwrap();
    std::fs::write(
        directory.path().join("Main.qml"),
        "import QtQuick 2.15\nItem {}\n",
    )
    .unwrap();

    let path = directory.path().display().to_string();
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(&format!(
            r##"
            import QtQuick 2.15
            Item {{
                id: page
                property string acceptedPath: ""
                property bool wasRejected: false
                function pick(name) {{
                    for (let index = 0; index < dialog.entries.length; index += 1) {{
                        if (dialog.entries[index].name === name)
                            dialog.activate(index, dialog.entries[index]);
                    }}
                }}
                function acceptNow() {{ dialog.accept(); }}
                function saveAs(name) {{ dialog.fileName = name; dialog.accept(); }}
                FileDialog {{
                    id: dialog
                    title: "Open QML"
                    folder: "{path}"
                    onAccepted: page.acceptedPath = selectedFile
                    onRejected: page.wasRejected = true
                }}
            }}
            "##
        ))
        .unwrap();
    let dialog = find_by_id(&root, "dialog").expect("FileDialog is created");

    engine.invoke(&root, "acceptNow", &[]).unwrap();
    assert_eq!(
        engine.get_property(&root, "acceptedPath"),
        Value::String(String::new()),
        "accepting without a file must do nothing"
    );

    engine.invoke(&dialog, "open", &[]).unwrap();
    assert_eq!(engine.get_property(&dialog, "visible"), Value::Bool(true));
    let entries = engine.get_property(&dialog, "entries");
    let Value::List(entries) = entries else {
        panic!("entries is not a list: {entries:?}");
    };
    let names: Vec<String> = entries
        .iter()
        .filter_map(|entry| match entry {
            Value::Map(map) => map.get("name").map(Value::display_string),
            _ => None,
        })
        .collect();
    assert!(
        names.contains(&"nested".to_string()),
        "directory missing from {names:?}"
    );
    assert!(
        names.contains(&"Main.qml".to_string()),
        "file missing from {names:?}"
    );

    engine
        .invoke(&root, "pick", &[Value::String("Main.qml".into())])
        .unwrap();
    assert_eq!(
        engine.get_property(&dialog, "fileName"),
        Value::String("Main.qml".into()),
        "picking a file did not update the dialog"
    );
    engine.invoke(&root, "acceptNow", &[]).unwrap();
    assert_eq!(
        engine.get_property(&dialog, "selectedFile"),
        Value::String(directory.path().join("Main.qml").display().to_string())
    );
    assert_eq!(engine.get_property(&dialog, "visible"), Value::Bool(false));
    assert_eq!(
        engine.get_property(&root, "acceptedPath"),
        Value::String(directory.path().join("Main.qml").display().to_string())
    );

    // Save mode returns a new path without requiring the file to exist.
    engine
        .set_property(&dialog, "fileMode", Value::Number(2.0))
        .unwrap();
    engine.invoke(&dialog, "open", &[]).unwrap();
    engine
        .invoke(&root, "saveAs", &[Value::String("New.qml".into())])
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "acceptedPath"),
        Value::String(directory.path().join("New.qml").display().to_string())
    );

    engine.invoke(&dialog, "open", &[]).unwrap();
    engine.invoke(&dialog, "reject", &[]).unwrap();
    assert_eq!(engine.get_property(&dialog, "visible"), Value::Bool(false));
    assert_eq!(engine.get_property(&root, "wasRejected"), Value::Bool(true));
}
