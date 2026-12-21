#![cfg(all(feature = "webview", not(target_arch = "wasm32")))]

use qmlrs::{QmlEngine, Value};

fn find_child(engine: &QmlEngine, parent: &qmlrs::QmlObject, id: &str) -> qmlrs::QmlObject {
    let _ = engine;
    parent
        .children()
        .into_iter()
        .find(|child| child.id().as_deref() == Some(id))
        .unwrap_or_else(|| panic!("child with id {id} exists"))
}

#[test]
fn webview_exposes_qtwebview_properties_and_settings() {
    let mut engine = QmlEngine::new();
    let root = engine
        .load_str(
            r##"import QtQuick 2.15
import QtWebView 1.15
Item {
    id: root
    width: 400
    height: 300
    property bool fileAccess: web.settings.allowFileAccess
    property bool scripts: web.settings.javaScriptEnabled
    property int statusSeen: -1
    property string urlSeen: ""
    property string titleSeen: ""

    WebView {
        id: web
        x: 10
        y: 20
        width: 320
        height: 200
        backgroundColor: "#112233"
        settings.allowFileAccess: false
        settings.javaScriptEnabled: true
        onUrlChanged: root.urlSeen = url
        onTitleChanged: root.titleSeen = title
        onLoadingChanged: {
            root.statusSeen = loadRequest.status;
            root.urlSeen = loadRequest.url;
        }
    }
}"##,
        )
        .expect("WebView document loads");
    let web = find_child(&engine, &root, "web");

    assert_eq!(engine.get_property(&web, "url"), Value::String("".into()));
    assert_eq!(engine.get_property(&web, "loading"), Value::Bool(false));
    assert_eq!(
        engine.get_property(&web, "loadProgress"),
        Value::Number(0.0)
    );
    assert_eq!(engine.get_property(&web, "title"), Value::String("".into()));
    assert_eq!(engine.get_property(&web, "canGoBack"), Value::Bool(false));
    assert_eq!(
        engine.get_property(&web, "canGoForward"),
        Value::Bool(false)
    );
    assert_eq!(engine.get_property(&web, "zoomFactor"), Value::Number(1.0));
    match engine.get_property(&web, "backgroundColor") {
        Value::Color(color) => {
            assert_eq!(color.to_rgba8(), [0x11, 0x22, 0x33, 0xff]);
        }
        other => panic!("unexpected backgroundColor: {other:?}"),
    }
    assert_eq!(engine.get_property(&root, "fileAccess"), Value::Bool(false));
    assert_eq!(engine.get_property(&root, "scripts"), Value::Bool(true));

    engine
        .emit_signal(
            &web,
            "urlChanged",
            vec![Value::String("https://example.test/loaded".into())],
        )
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "urlSeen"),
        Value::String("https://example.test/loaded".into())
    );

    engine
        .emit_signal(
            &web,
            "titleChanged",
            vec![Value::String("Example Title".into())],
        )
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "titleSeen"),
        Value::String("Example Title".into())
    );

    engine
        .emit_signal(
            &web,
            "loadingChanged",
            vec![Value::map([
                ("url", Value::String("https://example.test/next".into())),
                ("status", Value::Number(2.0)),
                ("errorString", Value::String(String::new())),
            ])],
        )
        .unwrap();
    assert_eq!(engine.get_property(&root, "statusSeen"), Value::Number(2.0));
    assert_eq!(
        engine.get_property(&root, "urlSeen"),
        Value::String("https://example.test/next".into())
    );
}
