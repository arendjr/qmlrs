use std::fs;

use qmlrs::{QmlEngine, Value};

#[test]
fn aliased_javascript_import_exposes_functions_and_live_variables() {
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
fn unqualified_javascript_import_adds_top_level_names_to_the_scope() {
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
fn file_based_components_can_import_their_own_javascript_modules() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("widget.js"),
        r#"
        function compute(value) {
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
