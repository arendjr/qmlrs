#![cfg(feature = "engine")]

use std::path::PathBuf;

use qmlrs::{Color, FromValue, QObject, QmlEngine, Value};

#[derive(QObject)]
#[qobject(methods(increment, reset_all))]
struct Counter {
    #[qobject(changed_properties)]
    changes: u32,
    #[qobject(name = "value")]
    count: i64,
    #[qobject(readonly)]
    label: String,
    items: Vec<String>,
    optional_note: Option<String>,
    #[qobject(skip)]
    ignored: PathBuf,
}

impl Counter {
    fn increment(&mut self, args: &[Value]) -> Result<Value, String> {
        let count = self.count + args.first().and_then(Value::as_i64).unwrap_or(1);
        self.set_count(count);
        Ok(Value::Number(self.count as f64))
    }

    fn reset_all(&mut self, _args: &[Value]) -> Result<Value, String> {
        self.set_count(0);
        Ok(Value::Undefined)
    }
}

fn counter() -> Counter {
    Counter {
        changes: 0,
        count: 10,
        label: "Count".into(),
        items: vec!["a".into()],
        optional_note: Some("x".into()),
        ignored: PathBuf::new(),
    }
}

#[test]
fn derive_qobject_exposes_properties_and_methods() {
    let mut engine = QmlEngine::new();
    let counter = engine.set_context_object("counter", counter());
    let Value::External(external) = counter.as_value() else {
        panic!("context object is not external");
    };

    assert_eq!(external.type_name(), "Counter");
    assert_eq!(
        external.property_names(),
        ["value", "label", "items", "optionalNote"]
    );
    assert_eq!(external.method_names(), ["increment", "resetAll"]);
    assert_eq!(external.get_property("value"), Some(Value::Number(10.0)));
    assert_eq!(
        external.get_property("label"),
        Some(Value::String("Count".into()))
    );
    assert_eq!(external.get_property("missing"), None);

    assert!(!external.set_property("label", Value::String("changed".into())));
    assert!(external.set_property("value", Value::Number(5.0)));
    assert!(external.set_property("items", Value::List(vec![Value::String("b".into())])));
    assert!(external.set_property("optionalNote", Value::Null));
    assert_eq!(
        external.take_changed_properties(),
        ["value", "items", "optionalNote"]
    );
    {
        let borrowed = counter.borrow();
        assert_eq!(borrowed.count, 5);
        assert_eq!(borrowed.label, "Count");
        assert_eq!(borrowed.items, ["b"]);
        assert_eq!(borrowed.optional_note, None);
        assert!(borrowed.ignored.as_os_str().is_empty());
    }

    assert_eq!(
        external.invoke("increment", &[Value::Number(7.0)]).unwrap(),
        Value::Number(12.0)
    );
    assert_eq!(external.take_changed_properties(), ["value"]);
    external.invoke("resetAll", &[]).unwrap();
    assert_eq!(counter.borrow().count, 0);
    assert_eq!(external.take_changed_properties(), ["value"]);
    assert!(external.invoke("missing", &[]).is_err());

    counter.borrow_mut().set_count(7);
    assert_eq!(counter.borrow().count, 7);
    assert_eq!(external.take_changed_properties(), ["value"]);
}

#[test]
fn derive_qobject_works_from_qml() {
    let mut engine = QmlEngine::new();
    engine.set_context_object("counter", counter());
    let root = engine
        .load_str(
            r#"
            Rectangle {
                id: root
                property int mirrored: counter.value
                property string caption: counter.label
                Component.onCompleted: {
                    counter.value = 21;
                    counter.resetAll();
                    counter.increment(4);
                }
            }
            "#,
        )
        .expect("QML loads with a derived QObject");

    assert_eq!(engine.get_property(&root, "mirrored"), Value::Number(4.0));
    assert_eq!(
        engine.get_property(&root, "caption"),
        Value::String("Count".into())
    );

    let mut engine = QmlEngine::new();
    engine.set_context_object("counter", counter());
    let error = engine
        .load_str(
            r#"
            QtObject {
                Component.onCompleted: counter.label = "cant write"
            }
            "#,
        )
        .expect_err("readonly property accepts writes");
    assert!(error.to_string().contains("not writable"), "{error}");
}

#[test]
fn from_value_conversions() {
    assert_eq!(i32::from_value(Value::Number(12.0)), Some(12));
    assert_eq!(u8::from_value(Value::Number(300.0)), None);
    assert_eq!(bool::from_value(Value::String("yes".into())), Some(true));
    assert_eq!(
        Color::from_value(Value::String("#ff0000".into())),
        Some(Color::rgb(1.0, 0.0, 0.0))
    );
    assert_eq!(Option::<i64>::from_value(Value::Null), Some(None));
    assert_eq!(
        Vec::<i64>::from_value(Value::List(vec![Value::Number(1.0), Value::Number(2.0)])),
        Some(vec![1, 2])
    );
    assert_eq!(Vec::<i64>::from_value(Value::Number(1.0)), None);
}
