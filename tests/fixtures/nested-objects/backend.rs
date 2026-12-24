use std::cell::RefCell;
use std::rc::Rc;

use qmlrs::{BackendHost, QObject, Value};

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

pub fn install<H: BackendHost>(host: &mut H) {
    let child = Rc::new(RefCell::new(Child::new(10, 20)));
    host.set_context_object("backend", Parent::new(child));
}
