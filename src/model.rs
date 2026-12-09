use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use indexmap::IndexMap;

use crate::value::Value;

/// Trait for storing list data in a native Rust data type.
///
/// It's the equivalent of Qt's `QAbstractListModel`.
///
/// Roles are addressed by name.  A view may also expose a synthetic
/// `modelData` role; by default a one-role model uses the value of the first
/// role as both the named role and `modelData`.
pub trait ListModel {
    fn row_count(&self) -> usize;

    /// All roles this model exposes.  The order is used for implicit role
    /// assignment and `modelData`.
    fn role_names(&self) -> Vec<String> {
        vec!["modelData".to_string()]
    }

    fn data(&self, row: usize, role: &str) -> Value;

    /// Return true when the value changed.  Setting data is optional; the
    /// default is a read-only model.
    fn set_data(&mut self, _row: usize, _role: &str, _value: Value) -> bool {
        false
    }
}

#[derive(Clone)]
pub(crate) enum ModelInner {
    Rust(Rc<RefCell<dyn ListModel>>),
    Qml(Rc<RefCell<QmlListModel>>),
}

impl fmt::Debug for ModelInner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rust(_) => f.write_str("RustModel"),
            Self::Qml(_) => f.write_str("QmlListModel"),
        }
    }
}

/// A handle to either a Rust [`ListModel`] or a QML `ListModel`.
#[derive(Clone, Debug)]
pub struct ModelHandle {
    pub(crate) inner: ModelInner,
}

impl ModelHandle {
    pub fn from_model<T: ListModel + 'static>(model: Rc<RefCell<T>>) -> Self {
        let model: Rc<RefCell<dyn ListModel>> = model;
        Self {
            inner: ModelInner::Rust(model),
        }
    }

    pub(crate) fn from_qml(model: Rc<RefCell<QmlListModel>>) -> Self {
        Self {
            inner: ModelInner::Qml(model),
        }
    }

    pub fn same_model(&self, other: &Self) -> bool {
        match (&self.inner, &other.inner) {
            (ModelInner::Rust(a), ModelInner::Rust(b)) => Rc::ptr_eq(a, b),
            (ModelInner::Qml(a), ModelInner::Qml(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn row_count(&self) -> usize {
        match &self.inner {
            ModelInner::Rust(model) => model.borrow().row_count(),
            ModelInner::Qml(model) => model.borrow().rows.len(),
        }
    }

    pub fn role_names(&self) -> Vec<String> {
        match &self.inner {
            ModelInner::Rust(model) => model.borrow().role_names(),
            ModelInner::Qml(model) => {
                let model = model.borrow();
                let mut roles = Vec::new();
                for row in &model.rows {
                    for key in row.keys() {
                        if !roles.contains(key) {
                            roles.push(key.clone());
                        }
                    }
                }
                roles
            }
        }
    }

    pub fn data(&self, row: usize, role: &str) -> Value {
        match &self.inner {
            ModelInner::Rust(model) => {
                let model = model.borrow();
                let value = model.data(row, role);
                if role == "modelData" && value.is_undefined() {
                    let roles = model.role_names();
                    if let Some(first) = roles.iter().find(|r| r.as_str() != "modelData") {
                        return model.data(row, first);
                    }
                }
                value
            }
            ModelInner::Qml(model) => {
                let model = model.borrow();
                let Some(row) = model.rows.get(row) else {
                    return Value::Undefined;
                };
                if let Some(value) = row.get(role) {
                    return value.clone();
                }
                if role == "modelData" {
                    for (key, value) in row {
                        if key != "index" {
                            return value.clone();
                        }
                    }
                }
                Value::Undefined
            }
        }
    }

    pub fn set_data(&self, row: usize, role: &str, value: Value) -> bool {
        match &self.inner {
            ModelInner::Rust(model) => model.borrow_mut().set_data(row, role, value),
            ModelInner::Qml(model) => {
                let mut model = model.borrow_mut();
                let Some(row) = model.rows.get_mut(row) else {
                    return false;
                };
                row.insert(role.to_string(), value);
                true
            }
        }
    }

    pub fn append_row(&self, values: IndexMap<String, Value>) -> bool {
        match &self.inner {
            ModelInner::Qml(model) => {
                model.borrow_mut().rows.push(values);
                true
            }
            ModelInner::Rust(_) => false,
        }
    }

    pub fn insert_row(&self, index: usize, values: IndexMap<String, Value>) -> bool {
        match &self.inner {
            ModelInner::Qml(model) => {
                let mut model = model.borrow_mut();
                if index <= model.rows.len() {
                    model.rows.insert(index, values);
                    true
                } else {
                    false
                }
            }
            ModelInner::Rust(_) => false,
        }
    }

    pub fn remove_rows(&self, index: usize, count: usize) -> bool {
        match &self.inner {
            ModelInner::Qml(model) => {
                let mut model = model.borrow_mut();
                if index >= model.rows.len() {
                    return false;
                }
                let end = (index + count.max(1)).min(model.rows.len());
                model.rows.drain(index..end);
                true
            }
            ModelInner::Rust(_) => false,
        }
    }

    pub fn clear_rows(&self) -> bool {
        match &self.inner {
            ModelInner::Qml(model) => {
                model.borrow_mut().rows.clear();
                true
            }
            ModelInner::Rust(_) => false,
        }
    }

    /// A list view of primitive models: a number produces indices, a list
    /// produces its values, and a model produces per-row values.
    pub fn row_value(&self, row: usize) -> Value {
        let roles = self.role_names();
        if roles.len() == 1 && roles[0] == "modelData" {
            self.data(row, "modelData")
        } else {
            Value::Number(row as f64)
        }
    }
}

/// Storage backing the QML `ListModel` type.
#[derive(Debug, Default, Clone)]
pub struct QmlListModel {
    pub(crate) rows: Vec<IndexMap<String, Value>>,
}

impl QmlListModel {
    pub fn rows(&self) -> &[IndexMap<String, Value>] {
        &self.rows
    }

    pub fn append(&mut self, values: IndexMap<String, Value>) {
        self.rows.push(values);
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index < self.rows.len() {
            self.rows.remove(index);
            true
        } else {
            false
        }
    }

    pub fn insert(&mut self, index: usize, values: IndexMap<String, Value>) -> bool {
        if index <= self.rows.len() {
            self.rows.insert(index, values);
            true
        } else {
            false
        }
    }

    pub fn set(&mut self, index: usize, values: IndexMap<String, Value>) -> bool {
        if let Some(row) = self.rows.get_mut(index) {
            for (key, value) in values {
                row.insert(key, value);
            }
            true
        } else {
            false
        }
    }

    pub fn get(&self, index: usize) -> Option<&IndexMap<String, Value>> {
        self.rows.get(index)
    }
}

pub(crate) fn model_from_value(value: &Value) -> Option<ModelHandle> {
    match value {
        Value::Model(model) => Some(model.clone()),
        Value::Object(object) => {
            let data = object.data();
            let model = data.qml_model.clone()?;
            drop(data);
            Some(ModelHandle::from_qml(model))
        }
        _ => None,
    }
}
