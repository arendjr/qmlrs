#![cfg(feature = "engine")]

use std::cell::RefCell;
use std::rc::Rc;

use qmlrs::{QObject, QmlEngine, Value};

#[derive(QObject)]
#[qobject(methods(bump_bar, bump_qux))]
struct Child {
    #[qobject(changed_properties)]
    changes: u32,
    bar: i64,
    qux: i64,
}

impl Child {
    fn new(bar: i64, qux: i64) -> Self {
        Self {
            changes: 0,
            bar,
            qux,
        }
    }

    fn bump_bar(&mut self, args: &[Value]) -> Result<Value, String> {
        let bar = self.bar + args.first().and_then(Value::as_i64).unwrap_or(1);
        self.set_bar(bar);
        Ok(Value::Number(self.bar as f64))
    }

    fn bump_qux(&mut self, args: &[Value]) -> Result<Value, String> {
        let qux = self.qux + args.first().and_then(Value::as_i64).unwrap_or(1);
        self.set_qux(qux);
        Ok(Value::Number(self.qux as f64))
    }
}

#[derive(QObject)]
#[qobject(methods(replace_child, bump_child_qux))]
struct Parent {
    #[qobject(changed_properties)]
    changes: u32,
    #[qobject(object = "child")]
    child: Rc<RefCell<Child>>,
}

impl Parent {
    fn new(child: Rc<RefCell<Child>>) -> Self {
        Self { changes: 0, child }
    }

    fn replace_child(&mut self, args: &[Value]) -> Result<Value, String> {
        let bar = args.first().and_then(Value::as_i64).unwrap_or(0);
        let qux = args.get(1).and_then(Value::as_i64).unwrap_or(0);
        self.set_child(Rc::new(RefCell::new(Child::new(bar, qux))));
        Ok(Value::Bool(true))
    }

    fn bump_child_qux(&mut self, args: &[Value]) -> Result<Value, String> {
        let amount = args.first().and_then(Value::as_i64).unwrap_or(1);
        let qux = self.child.borrow().qux + amount;
        self.child.borrow_mut().set_qux(qux);
        Ok(Value::Number(qux as f64))
    }
}

fn binding_qml() -> &'static str {
    r#"
    QtObject {
        id: root
        property int barEvals: 0
        property int quxEvals: 0
        property int bar: readBar()
        property int qux: readQux()
        function readBar() { barEvals += 1; return backend.child.bar; }
        function readQux() { quxEvals += 1; return backend.child.qux; }
        function bumpChildBar(amount) { backend.child.bumpBar(amount); }
        function setChildBar(value) { backend.child.bar = value; }
        function bumpParentChildQux(amount) { backend.bumpChildQux(amount); }
        function replaceBackendChild(bar, qux) { backend.replaceChild(bar, qux); }
    }
    "#
}

#[test]
fn nested_object_bindings_invalidate_only_the_changed_leaf_property() {
    let mut engine = QmlEngine::new();
    let child = Rc::new(RefCell::new(Child::new(10, 20)));
    let backend = engine.set_context_object("backend", Parent::new(child.clone()));
    let root = engine.load_str(binding_qml()).expect("nested QML loads");

    assert_eq!(engine.get_property(&root, "bar"), Value::Number(10.0));
    assert_eq!(engine.get_property(&root, "qux"), Value::Number(20.0));
    assert_eq!(engine.get_property(&root, "barEvals"), Value::Number(1.0));
    assert_eq!(engine.get_property(&root, "quxEvals"), Value::Number(1.0));

    // Rust-side change to one child property.
    child.borrow_mut().set_qux(25);
    engine.notify_external_changed();
    assert_eq!(engine.get_property(&root, "qux"), Value::Number(25.0));
    assert_eq!(engine.get_property(&root, "quxEvals"), Value::Number(2.0));
    assert_eq!(engine.get_property(&root, "bar"), Value::Number(10.0));
    assert_eq!(engine.get_property(&root, "barEvals"), Value::Number(1.0));

    // QML method invoked on the nested child itself.
    engine
        .invoke(&root, "bumpChildBar", &[Value::Number(3.0)])
        .expect("nested child method");
    assert_eq!(engine.get_property(&root, "bar"), Value::Number(13.0));
    assert_eq!(engine.get_property(&root, "barEvals"), Value::Number(2.0));
    assert_eq!(engine.get_property(&root, "qux"), Value::Number(25.0));
    assert_eq!(engine.get_property(&root, "quxEvals"), Value::Number(2.0));

    // QML assignment to a nested child property.
    engine
        .invoke(&root, "setChildBar", &[Value::Number(15.0)])
        .expect("set nested child property");
    assert_eq!(engine.get_property(&root, "bar"), Value::Number(15.0));
    assert_eq!(engine.get_property(&root, "barEvals"), Value::Number(3.0));
    assert_eq!(engine.get_property(&root, "quxEvals"), Value::Number(2.0));

    // Parent method mutating the nested child still reports the child's leaf.
    engine
        .invoke(&root, "bumpParentChildQux", &[Value::Number(5.0)])
        .expect("parent method mutating child");
    assert_eq!(engine.get_property(&root, "qux"), Value::Number(30.0));
    assert_eq!(engine.get_property(&root, "quxEvals"), Value::Number(3.0));
    assert_eq!(engine.get_property(&root, "bar"), Value::Number(15.0));
    assert_eq!(engine.get_property(&root, "barEvals"), Value::Number(3.0));

    assert_eq!(backend.borrow().child.borrow().bar, 15);
}

#[test]
fn replacing_a_nested_object_invalidates_traversing_bindings_and_drops_the_old_child() {
    let mut engine = QmlEngine::new();
    let old_child = Rc::new(RefCell::new(Child::new(10, 20)));
    let old_weak = Rc::downgrade(&old_child);
    let backend = engine.set_context_object("backend", Parent::new(old_child.clone()));
    drop(old_child);

    let root = engine.load_str(binding_qml()).expect("nested QML loads");
    assert_eq!(engine.get_property(&root, "bar"), Value::Number(10.0));

    let new_child = Rc::new(RefCell::new(Child::new(100, 200)));
    let new_weak = Rc::downgrade(&new_child);
    backend.borrow_mut().set_child(new_child.clone());
    drop(new_child);
    assert!(
        old_weak.upgrade().is_none(),
        "replaced child should be released once no Rust or QML reference remains"
    );
    engine.notify_external_changed();

    assert_eq!(engine.get_property(&root, "bar"), Value::Number(100.0));
    assert_eq!(engine.get_property(&root, "qux"), Value::Number(200.0));
    assert_eq!(engine.get_property(&root, "barEvals"), Value::Number(2.0));
    assert_eq!(engine.get_property(&root, "quxEvals"), Value::Number(2.0));
    assert!(new_weak.upgrade().is_some());

    // Replacing through the parent's QML method works as well.
    engine
        .invoke(
            &root,
            "replaceBackendChild",
            &[Value::Number(7.0), Value::Number(8.0)],
        )
        .expect("replace child via QML");
    assert_eq!(engine.get_property(&root, "bar"), Value::Number(7.0));
    assert_eq!(engine.get_property(&root, "qux"), Value::Number(8.0));
    assert!(new_weak.upgrade().is_none());
}

#[test]
fn qml_references_keep_nested_objects_alive_until_released() {
    let mut engine = QmlEngine::new();
    let child = Rc::new(RefCell::new(Child::new(10, 20)));
    let old_weak = Rc::downgrade(&child);
    let backend = engine.set_context_object("backend", Parent::new(child.clone()));
    drop(child);

    let root = engine
        .load_str(
            r#"
            QtObject {
                id: root
                property var heldChild: null
                property int heldBar: heldChild ? heldChild.bar : -1
                function captureChild() { heldChild = backend.child; }
                function releaseChild() { heldChild = null; }
                function heldBarValue() { return heldChild ? heldChild.bar : -1; }
            }
            "#,
        )
        .expect("nested QML loads");
    engine
        .invoke(&root, "captureChild", &[])
        .expect("capture nested child");
    assert!(old_weak.upgrade().is_some());
    assert_eq!(
        engine
            .invoke(&root, "heldBarValue", &[])
            .expect("read held child"),
        Value::Number(10.0)
    );

    // Replacing the parent's child must not invalidate a live QML reference to
    // the old object.
    let new_child = Rc::new(RefCell::new(Child::new(100, 200)));
    backend.borrow_mut().set_child(new_child);
    engine.notify_external_changed();
    assert!(old_weak.upgrade().is_some());
    assert_eq!(engine.get_property(&root, "heldBar"), Value::Number(10.0));

    // The old nested object still reports its own fine-grained changes.
    let old_child = old_weak.upgrade().expect("QML holds old child");
    old_child.borrow_mut().set_bar(77);
    drop(old_child);
    engine.notify_external_changed();
    assert_eq!(engine.get_property(&root, "heldBar"), Value::Number(77.0));

    engine
        .invoke(&root, "releaseChild", &[])
        .expect("release nested child");
    engine.notify_external_changed();
    assert!(
        old_weak.upgrade().is_none(),
        "released nested child should be dropped by the engine"
    );
}

#[derive(QObject)]
#[qobject(methods(bump_other))]
struct Leaf {
    #[qobject(changed_properties)]
    changes: u32,
    value: i64,
    other: i64,
}

impl Leaf {
    fn bump_other(&mut self, args: &[Value]) -> Result<Value, String> {
        let other = self.other + args.first().and_then(Value::as_i64).unwrap_or(1);
        self.set_other(other);
        Ok(Value::Number(self.other as f64))
    }
}

#[derive(QObject)]
struct Middle {
    #[qobject(changed_properties)]
    changes: u32,
    #[qobject(object)]
    leaf: Rc<RefCell<Leaf>>,
}

#[derive(QObject)]
struct NestedRoot {
    #[qobject(changed_properties)]
    changes: u32,
    #[qobject(object = "middle")]
    middle: Rc<RefCell<Middle>>,
}

#[test]
fn deeply_nested_objects_keep_per_property_invalidation() {
    let mut engine = QmlEngine::new();
    let leaf = Rc::new(RefCell::new(Leaf {
        changes: 0,
        value: 1,
        other: 2,
    }));
    let middle = Rc::new(RefCell::new(Middle {
        changes: 0,
        leaf: leaf.clone(),
    }));
    let backend = engine.set_context_object("backend", NestedRoot { changes: 0, middle });
    let root = engine
        .load_str(
            r#"
            QtObject {
                id: root
                property int valueEvals: 0
                property int otherEvals: 0
                property int value: readValue()
                property int other: readOther()
                function readValue() { valueEvals += 1; return backend.middle.leaf.value; }
                function readOther() { otherEvals += 1; return backend.middle.leaf.other; }
                function bumpLeafOther() { backend.middle.leaf.bumpOther(1); }
            }
            "#,
        )
        .expect("deeply nested QML loads");
    assert_eq!(engine.get_property(&root, "value"), Value::Number(1.0));
    assert_eq!(engine.get_property(&root, "other"), Value::Number(2.0));

    leaf.borrow_mut().set_other(5);
    engine.notify_external_changed();
    assert_eq!(engine.get_property(&root, "other"), Value::Number(5.0));
    assert_eq!(engine.get_property(&root, "otherEvals"), Value::Number(2.0));
    assert_eq!(engine.get_property(&root, "value"), Value::Number(1.0));
    assert_eq!(engine.get_property(&root, "valueEvals"), Value::Number(1.0));

    engine
        .invoke(&root, "bumpLeafOther", &[])
        .expect("deep leaf method");
    assert_eq!(engine.get_property(&root, "other"), Value::Number(6.0));
    assert_eq!(engine.get_property(&root, "otherEvals"), Value::Number(3.0));
    assert_eq!(engine.get_property(&root, "valueEvals"), Value::Number(1.0));

    leaf.borrow_mut().set_value(9);
    engine.notify_external_changed();
    assert_eq!(engine.get_property(&root, "value"), Value::Number(9.0));
    assert_eq!(engine.get_property(&root, "valueEvals"), Value::Number(2.0));
    assert_eq!(engine.get_property(&root, "otherEvals"), Value::Number(3.0));
    assert_eq!(backend.borrow().middle.borrow().leaf.borrow().value, 9);
}

#[test]
fn dropping_the_engine_releases_nested_objects() {
    let weak = {
        let child = Rc::new(RefCell::new(Child::new(1, 2)));
        let weak = Rc::downgrade(&child);
        let mut engine = QmlEngine::new();
        let backend = engine.set_context_object("backend", Parent::new(child.clone()));
        drop(child);
        let root = engine
            .load_str(
                r#"
                QtObject {
                    property int bar: backend.child.bar
                }
                "#,
            )
            .expect("nested QML loads");
        assert_eq!(engine.get_property(&root, "bar"), Value::Number(1.0));
        assert!(weak.upgrade().is_some());

        drop(backend);
        assert!(weak.upgrade().is_some());
        drop(engine);
        weak
    };
    assert!(weak.upgrade().is_none());
}
