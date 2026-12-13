use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use indexmap::IndexMap;

#[cfg(feature = "engine")]
use boa_engine::JsObject;

use crate::component::Component;
use crate::model::QmlListModel;
use crate::parser::PropertyKind;
use crate::value::Value;

pub(crate) type ObjectRc = Rc<RefCell<ObjectData>>;

#[derive(Debug, Clone)]
pub(crate) struct PropertySlot {
    pub value: Value,
    pub kind: PropertyKind,
    pub readonly: bool,
    pub required: bool,
}

impl PropertySlot {
    pub fn new(value: Value, kind: PropertyKind) -> Self {
        Self {
            value,
            kind,
            readonly: false,
            required: false,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Dependency {
    pub node: u64,
    pub property: String,
}

#[derive(Debug, Clone)]
pub(crate) struct Binding {
    pub source: String,
    pub line: usize,
    pub dependencies: Vec<Dependency>,
    pub evaluating: bool,
    /// Node whose JavaScript scope evaluates the expression. `None` means the
    /// binding target's own scope.
    pub scope_node: Option<u64>,
    /// Set while a state temporarily owns the property. The value is the state
    /// group's node id.
    pub state_owner: Option<u64>,
}

#[derive(Debug, Clone)]
pub(crate) struct Handler {
    pub source: String,
    pub line: usize,
    pub parameters: Vec<String>,
    pub signal: String,
}

#[derive(Debug, Clone)]
pub(crate) struct QmlFunction {
    pub parameters: Vec<String>,
    pub body: String,
}

#[derive(Debug, Default)]
pub(crate) struct ExtraScope {
    pub values: RefCell<IndexMap<String, Value>>,
}

impl ExtraScope {
    pub fn new(values: IndexMap<String, Value>) -> Rc<Self> {
        Rc::new(Self {
            values: RefCell::new(values),
        })
    }
}

#[derive(Debug, Clone)]
#[cfg(feature = "engine")]
pub(crate) struct JsImport {
    pub alias: Option<String>,
    pub module: JsObject,
}

/// Identifies an instantiation of a component.  IDs declared in QML are
/// scoped to one component instance.
#[derive(Debug)]
pub(crate) struct ComponentInstance {
    pub ids: RefCell<HashMap<String, Weak<RefCell<ObjectData>>>>,
    pub parent: Option<Rc<ComponentInstance>>,
    pub base_dir: PathBuf,
    pub source_file: Option<PathBuf>,
    #[cfg(feature = "engine")]
    pub js_imports: RefCell<Vec<JsImport>>,
}

impl ComponentInstance {
    pub fn new(
        base_dir: PathBuf,
        source_file: Option<PathBuf>,
        parent: Option<Rc<ComponentInstance>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            ids: RefCell::new(HashMap::new()),
            parent,
            base_dir,
            source_file,
            #[cfg(feature = "engine")]
            js_imports: RefCell::new(Vec::new()),
        })
    }

    #[cfg(feature = "engine")]
    pub fn add_js_import(&self, alias: Option<String>, module: JsObject) {
        self.js_imports
            .borrow_mut()
            .push(JsImport { alias, module });
    }

    pub fn register_id(&self, name: impl Into<String>, object: &QmlObject) {
        self.ids
            .borrow_mut()
            .insert(name.into(), Rc::downgrade(&object.inner));
    }

    pub fn id_entries(&self) -> Vec<(String, QmlObject)> {
        let mut entries: Vec<_> = self
            .ids
            .borrow()
            .iter()
            .filter_map(|(name, weak)| {
                weak.upgrade()
                    .map(|inner| (name.clone(), QmlObject { inner }))
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    pub fn source_label(&self) -> String {
        self.source_file
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "<inline QML>".to_string())
    }
}

pub(crate) struct ObjectData {
    pub id: u64,
    pub qml_id: Option<String>,
    pub type_name: String,
    pub properties: IndexMap<String, PropertySlot>,
    pub bindings: HashMap<String, Binding>,
    pub handlers: HashMap<String, Vec<Handler>>,
    pub declared_signals: IndexMap<String, Vec<String>>,
    pub functions: IndexMap<String, QmlFunction>,
    pub children: Vec<QmlObject>,
    pub parent: Option<Weak<RefCell<ObjectData>>>,
    pub component: Rc<ComponentInstance>,
    pub extra_scope: Rc<ExtraScope>,
    pub qml_model: Option<Rc<RefCell<QmlListModel>>>,
    pub component_template: Option<Component>,
    pub default_property: Option<String>,
    pub pending_assignments: Vec<crate::parser::Assignment>,
    pub generated_children: Vec<QmlObject>,
    pub model_node: Option<QmlObject>,
}

impl ObjectData {
    pub fn property(&self, name: &str) -> Option<&Value> {
        self.properties.get(name).map(|slot| &slot.value)
    }

    pub fn kind(&self, name: &str) -> Option<PropertyKind> {
        self.properties.get(name).map(|slot| slot.kind)
    }

    pub fn parent_object(&self) -> Option<QmlObject> {
        self.parent
            .as_ref()
            .and_then(Weak::upgrade)
            .map(|inner| QmlObject { inner })
    }
}

impl fmt::Debug for ObjectData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObjectData")
            .field("id", &self.id)
            .field("qml_id", &self.qml_id)
            .field("type", &self.type_name)
            .field("properties", &self.properties.keys())
            .field("children", &self.children.len())
            .finish()
    }
}

/// Public handle to a QML object.
#[derive(Clone)]
pub struct QmlObject {
    pub(crate) inner: ObjectRc,
}

impl fmt::Debug for QmlObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let data = self.inner.borrow();
        f.debug_struct("QmlObject")
            .field("id", &data.qml_id)
            .field("type", &data.type_name)
            .finish()
    }
}

impl PartialEq for QmlObject {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for QmlObject {}

impl QmlObject {
    pub(crate) fn new(inner: ObjectRc) -> Self {
        Self { inner }
    }

    pub(crate) fn data(&self) -> std::cell::Ref<'_, ObjectData> {
        self.inner.borrow()
    }

    pub(crate) fn data_mut(&self) -> std::cell::RefMut<'_, ObjectData> {
        self.inner.borrow_mut()
    }

    pub fn node_id(&self) -> u64 {
        self.inner.borrow().id
    }

    pub fn type_name(&self) -> String {
        self.inner.borrow().type_name.clone()
    }

    /// The QML `id`, if one was assigned.
    pub fn id(&self) -> Option<String> {
        self.inner.borrow().qml_id.clone()
    }

    pub fn property(&self, name: &str) -> Value {
        if name == "parent" {
            return self
                .inner
                .borrow()
                .parent_object()
                .map(Value::Object)
                .unwrap_or(Value::Null);
        }
        if name == "children" {
            return Value::List(
                self.inner
                    .borrow()
                    .children
                    .iter()
                    .cloned()
                    .map(Value::Object)
                    .collect(),
            );
        }
        if name == "id" {
            return self
                .inner
                .borrow()
                .qml_id
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Undefined);
        }
        self.inner
            .borrow()
            .properties
            .get(name)
            .map(|slot| slot.value.clone())
            .unwrap_or(Value::Undefined)
    }

    pub fn property_names(&self) -> Vec<String> {
        self.inner
            .borrow()
            .properties
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    }

    pub fn children(&self) -> Vec<QmlObject> {
        self.inner.borrow().children.clone()
    }

    pub fn parent(&self) -> Option<QmlObject> {
        self.inner.borrow().parent_object()
    }

    pub fn is_visual(&self) -> bool {
        !matches!(
            self.inner.borrow().type_name.as_str(),
            "QtObject"
                | "Timer"
                | "Component"
                | "Connections"
                | "Repeater"
                | "ListModel"
                | "ListElement"
                | "ObjectModel"
                | "DelegateModel"
                | "Binding"
                | "State"
                | "PropertyChanges"
                | "Transition"
                | "Behavior"
        )
    }

    pub fn source_label(&self) -> String {
        self.inner.borrow().component.source_label()
    }
}

/// Trait implemented by Rust types exposed to QML.
///
/// QML reads the names returned by [`QObject::property_names`] and can call the
/// names returned by [`QObject::method_names`].  Changes should be followed by
/// [`crate::QmlEngine::notify_external_changed`] so bindings are re-evaluated.
pub trait QObject: 'static {
    fn type_name(&self) -> &'static str;

    fn property_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_property(&self, _name: &str) -> Option<Value> {
        None
    }

    fn set_property(&mut self, _name: &str, _value: Value) -> bool {
        false
    }

    fn method_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn invoke(&mut self, method: &str, _args: &[Value]) -> std::result::Result<Value, String> {
        Err(format!("unknown method '{method}'"))
    }
}

/// Host used by shared backend modules to register context objects and models.
///
/// `QmlEngine` implements this for native programs; the generated wasm host
/// implements it for web builds, so backend source is target-independent.
pub trait BackendHost {
    fn set_context_object<O: QObject + 'static>(&mut self, name: &str, object: O);
    fn set_context_model<M: crate::model::ListModel + 'static>(
        &mut self,
        name: &str,
        model: Rc<RefCell<M>>,
    );
}

/// A Rust object exposed through an engine context property.
#[derive(Clone)]
pub struct ExternalObject {
    pub(crate) id: u64,
    pub(crate) inner: Rc<RefCell<dyn QObject>>,
}

impl fmt::Debug for ExternalObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ExternalObject({})", self.inner.borrow().type_name())
    }
}

impl ExternalObject {
    pub fn type_name(&self) -> &'static str {
        // The borrow is temporary; the returned string is static.
        let name = self.inner.borrow().type_name();
        name
    }

    pub fn get_property(&self, name: &str) -> Option<Value> {
        self.inner.borrow().get_property(name)
    }

    pub fn set_property(&self, name: &str, value: Value) -> bool {
        self.inner.borrow_mut().set_property(name, value)
    }

    pub fn invoke(&self, method: &str, args: &[Value]) -> std::result::Result<Value, String> {
        self.inner.borrow_mut().invoke(method, args)
    }

    pub fn property_names(&self) -> Vec<String> {
        self.inner.borrow().property_names()
    }

    pub fn method_names(&self) -> Vec<String> {
        self.inner.borrow().method_names()
    }
}

/// Typed handle returned by [`crate::QmlEngine::set_context_object`].
pub struct RustObject<T: QObject> {
    pub(crate) inner: Rc<RefCell<T>>,
    pub(crate) external: ExternalObject,
}

impl<T: QObject> Clone for RustObject<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            external: self.external.clone(),
        }
    }
}

impl<T: QObject> RustObject<T> {
    pub fn borrow(&self) -> std::cell::Ref<'_, T> {
        self.inner.borrow()
    }

    pub fn borrow_mut(&self) -> std::cell::RefMut<'_, T> {
        self.inner.borrow_mut()
    }

    pub fn as_value(&self) -> Value {
        Value::External(self.external.clone())
    }
}
