#![cfg(feature = "engine")]

use std::fs;

use qmlrs::{JsImportMode, QmlEngine, Value};

#[test]
fn qt_style_aliased_import_exposes_functions_and_live_variables() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("math.js"),
        r#"
        var offset = 10;
        function add(a, b) {
            return a + b + offset;
        }
        function bump() {
            offset += 1;
            return offset;
        }
        "#,
    )
    .unwrap();
    fs::write(
        directory.path().join("other.js"),
        r#"
        function add(a, b) {
            return a + b;
        }
        "#,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    engine.set_js_import_mode(JsImportMode::QtStyle);
    let root = engine
        .load_str_with_base(
            r##"
            import "math.js" as MathUtils
            import "other.js" as OtherUtils
            Item {
                property int sum: MathUtils.add(2, 3)
                property int plain: OtherUtils.add(2, 3)
                property bool leaked: typeof add !== "undefined"
                property int exportedOffset: MathUtils.offset
                function bump() { return MathUtils.bump(); }
                function readOffset() { return MathUtils.offset; }
            }
            "##,
            directory.path(),
        )
        .unwrap();

    assert_eq!(engine.get_property(&root, "sum"), Value::Number(15.0));
    assert_eq!(engine.get_property(&root, "plain"), Value::Number(5.0));
    assert_eq!(engine.get_property(&root, "leaked"), Value::Bool(false));
    assert_eq!(
        engine.get_property(&root, "exportedOffset"),
        Value::Number(10.0)
    );

    assert_eq!(
        engine.invoke(&root, "bump", &[]).unwrap(),
        Value::Number(11.0)
    );
    assert_eq!(
        engine.invoke(&root, "bump", &[]).unwrap(),
        Value::Number(12.0)
    );
    assert_eq!(
        engine.invoke(&root, "readOffset", &[]).unwrap(),
        Value::Number(12.0),
        "namespace getters should read the live module state"
    );
}

#[test]
fn qt_style_unqualified_import_adds_top_level_names_to_the_scope() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("helpers.js"),
        r#"
        const answer = 21;
        let label = "the answer";
        var first = 1 +
            2,
            second = first * 10;
        class Counter {
            constructor() { this.value = 0; }
        }
        function double(value) {
            return value * 2;
        }
        "#,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    engine.set_js_import_mode(JsImportMode::QtStyle);
    let root = engine
        .load_str_with_base(
            r##"
            import "helpers.js"
            Item {
                property int doubled: double(answer)
                property string text: label + " is " + answer
                property int counterValue: Counter ? 1 : 0
                property int multiline: first + second
            }
            "##,
            directory.path(),
        )
        .unwrap();

    assert_eq!(engine.get_property(&root, "doubled"), Value::Number(42.0));
    assert_eq!(
        engine.get_property(&root, "text"),
        Value::String("the answer is 21".into())
    );
    assert_eq!(
        engine.get_property(&root, "counterValue"),
        Value::Number(1.0)
    );
    assert_eq!(engine.get_property(&root, "multiline"), Value::Number(33.0));
}

#[test]
fn esm_is_the_default_and_only_exports_are_visible() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("math.js"),
        r#"
        export const offset = 10;
        export let counter = 0;
        export function add(a, b) {
            return a + b + offset;
        }
        export function bump() {
            counter += 1;
            return counter;
        }
        export default function scale(value) {
            return value * 2;
        }
        function hidden() {
            return 99;
        }
        let secret = 7;
        "#,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    assert_eq!(engine.js_import_mode(), JsImportMode::Esm);
    let root = engine
        .load_str_with_base(
            r##"
            import "math.js" as MathUtils
            import "math.js"
            Item {
                property int sum: MathUtils.add(2, 3)
                property int doubled: MathUtils.default(4)
                property int unqualified: add(1, 2)
                property bool hiddenLeaked: typeof hidden !== "undefined"
                property bool secretLeaked: typeof secret !== "undefined"
                property int exportedOffset: MathUtils.offset
                property int initialCounter: MathUtils.counter
                function bump() { return MathUtils.bump(); }
                function readCounter() { return MathUtils.counter; }
            }
            "##,
            directory.path(),
        )
        .unwrap();

    assert_eq!(engine.get_property(&root, "sum"), Value::Number(15.0));
    assert_eq!(engine.get_property(&root, "doubled"), Value::Number(8.0));
    assert_eq!(
        engine.get_property(&root, "unqualified"),
        Value::Number(13.0)
    );
    assert_eq!(
        engine.get_property(&root, "hiddenLeaked"),
        Value::Bool(false)
    );
    assert_eq!(
        engine.get_property(&root, "secretLeaked"),
        Value::Bool(false)
    );
    assert_eq!(
        engine.get_property(&root, "exportedOffset"),
        Value::Number(10.0)
    );
    assert_eq!(
        engine.get_property(&root, "initialCounter"),
        Value::Number(0.0)
    );

    assert_eq!(
        engine.invoke(&root, "bump", &[]).unwrap(),
        Value::Number(1.0)
    );
    assert_eq!(
        engine.invoke(&root, "readCounter", &[]).unwrap(),
        Value::Number(1.0),
        "module namespace exports should be live bindings"
    );
}

#[test]
fn esm_modules_can_import_other_javascript_files() {
    let directory = tempfile::tempdir().unwrap();
    fs::create_dir(directory.path().join("lib")).unwrap();
    fs::write(
        directory.path().join("lib/scale.js"),
        r#"
        export default function scale(value) {
            return value * 4;
        }
        "#,
    )
    .unwrap();
    fs::write(
        directory.path().join("counter.js"),
        r#"
        export let value = 0;
        export function bump() {
            value += 1;
            return value;
        }
        "#,
    )
    .unwrap();
    fs::write(
        directory.path().join("helpers.js"),
        r#"
        import scale from "./lib/scale.js";
        import { bump as bumpCounter } from "./counter.js";

        export { default as exportedScale } from "./lib/scale.js";

        export function scaledTwice(value) {
            return scale(scale(value));
        }

        export function helperBump() {
            return bumpCounter();
        }
        "#,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    let root = engine
        .load_str_with_base(
            r##"
            import "helpers.js" as Helpers
            import "counter.js" as Counter
            Item {
                property int direct: Helpers.exportedScale(3)
                property int twice: Helpers.scaledTwice(3)
                property int initialCount: Counter.value
                function bumpViaHelper() { return Helpers.helperBump(); }
                function readCounter() { return Counter.value; }
            }
            "##,
            directory.path(),
        )
        .unwrap();

    assert_eq!(engine.get_property(&root, "direct"), Value::Number(12.0));
    assert_eq!(engine.get_property(&root, "twice"), Value::Number(48.0));
    assert_eq!(
        engine.get_property(&root, "initialCount"),
        Value::Number(0.0)
    );

    assert_eq!(
        engine.invoke(&root, "bumpViaHelper", &[]).unwrap(),
        Value::Number(1.0)
    );
    assert_eq!(
        engine.invoke(&root, "readCounter", &[]).unwrap(),
        Value::Number(1.0),
        "QML imports and transitive JS imports should share one module instance"
    );
}

#[test]
fn file_based_components_can_import_their_own_javascript_modules() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("widget.js"),
        r#"
        export function compute(value) {
            return value * 3 + 1;
        }
        "#,
    )
    .unwrap();
    fs::write(
        directory.path().join("Widget.qml"),
        r#"
        import QtQuick 2.15
        import "widget.js" as WidgetMath
        Item {
            property int result: WidgetMath.compute(4)
        }
        "#,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    let root = engine
        .load_str_with_base(
            r#"
            import QtQuick 2.15
            Item {
                Widget { id: child }
            }
            "#,
            directory.path(),
        )
        .unwrap();
    let child = root.children()[0].clone();
    assert_eq!(engine.get_property(&child, "result"), Value::Number(13.0));
}

#[test]
fn missing_javascript_import_reports_the_file() {
    let directory = tempfile::tempdir().unwrap();
    let mut engine = QmlEngine::new();
    let error = engine
        .load_str_with_base(
            r#"
            import "missing.js" as Missing
            Item { }
            "#,
            directory.path(),
        )
        .unwrap_err();
    assert!(
        error.to_string().contains("missing.js"),
        "unexpected error: {error}"
    );
}

#[test]
fn esm_import_of_missing_dependency_reports_the_module() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("broken.js"),
        r#"
        import { helper } from "./does-not-exist.js";
        export function run() { return helper(); }
        "#,
    )
    .unwrap();

    let mut engine = QmlEngine::new();
    let error = engine
        .load_str_with_base(
            r#"
            import "broken.js" as Broken
            Item { }
            "#,
            directory.path(),
        )
        .unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("does-not-exist.js"),
        "unexpected error: {message}"
    );
}
