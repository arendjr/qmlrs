//! Shared todo backend for the native and web targets.
//!
//! This module implements only `ListModel` and `QObject`; the native host and
//! the generated wasm bridge are supplied by the qmlrs build tooling.

use std::cell::RefCell;
use std::rc::Rc;

use qmlrs::{BackendHost, ListModel, ModelHandle, QObject, Value};

#[derive(Debug, Clone)]
struct Todo {
    title: String,
    done: bool,
}

#[derive(Default)]
struct TodoModel {
    todos: Vec<Todo>,
}

impl ListModel for TodoModel {
    fn row_count(&self) -> usize {
        self.todos.len()
    }

    fn role_names(&self) -> Vec<String> {
        vec!["title".into(), "done".into()]
    }

    fn data(&self, row: usize, role: &str) -> Value {
        let Some(todo) = self.todos.get(row) else {
            return Value::Undefined;
        };
        match role {
            "title" => Value::String(todo.title.clone()),
            "done" => Value::Bool(todo.done),
            _ => Value::Undefined,
        }
    }

    fn set_data(&mut self, row: usize, role: &str, value: Value) -> bool {
        let Some(todo) = self.todos.get_mut(row) else {
            return false;
        };
        match role {
            "title" => {
                todo.title = value.display_string();
                true
            }
            "done" => {
                todo.done = value.as_bool().unwrap_or(false);
                true
            }
            _ => false,
        }
    }
}

struct TodoBackend {
    model: Rc<RefCell<TodoModel>>,
}

impl TodoBackend {
    fn new() -> Self {
        let model = TodoModel {
            todos: vec![
                Todo {
                    title: "Read the QML object tree".into(),
                    done: true,
                },
                Todo {
                    title: "Wire a Rust ListModel into ListView".into(),
                    done: true,
                },
                Todo {
                    title: "Click a row to toggle it".into(),
                    done: false,
                },
            ],
        };
        Self {
            model: Rc::new(RefCell::new(model)),
        }
    }
}

impl QObject for TodoBackend {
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

    fn invoke(&mut self, method: &str, args: &[Value]) -> std::result::Result<Value, String> {
        match method {
            "add" => {
                let title = args.first().map(Value::display_string).unwrap_or_default();
                if title.trim().is_empty() {
                    return Err("todo title cannot be empty".into());
                }
                self.model.borrow_mut().todos.push(Todo {
                    title: title.trim().to_string(),
                    done: false,
                });
                Ok(Value::Undefined)
            }
            "toggle" => {
                let index = args.first().and_then(Value::as_i64).unwrap_or(-1);
                let mut model = self.model.borrow_mut();
                let Some(todo) = usize::try_from(index)
                    .ok()
                    .and_then(|index| model.todos.get_mut(index))
                else {
                    return Err(format!("no todo at index {index}"));
                };
                todo.done = !todo.done;
                Ok(Value::Undefined)
            }
            _ => Err(format!("unknown method '{method}'")),
        }
    }
}

/// Installs the backend into a native engine or a generated wasm host.
pub fn install<H: BackendHost>(host: &mut H) {
    host.set_context_object("backend", TodoBackend::new());
}
