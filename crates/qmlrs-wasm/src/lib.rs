//! WebAssembly bridge for shared qmlrs backend code.
//!
//! A project backend implements [`qmlrs::QObject`] / [`qmlrs::ListModel`] and
//! exposes a target-independent `install<H: BackendHost>(&mut H)` function.
//! The generated wasm crate includes that source and invokes
//! [`export_backend!`]; this crate supplies the JSON ABI used by the browser
//! runtime.

use std::cell::RefCell;
use std::rc::Rc;

use qmlrs::Value as QmlValue;
use qmlrs::{
    BackendHost, ComponentHost, CustomComponent, CustomNode, ListModel, ModelHandle, QObject,
};
use serde_json::{json, Value as Json};

type DynamicObject = Rc<RefCell<dyn QObject>>;

#[derive(Default)]
pub struct Host {
    objects: Vec<(String, DynamicObject)>,
    models: Vec<(String, ModelHandle)>,
    components: Vec<CustomComponent>,
}

impl Host {
    fn object(&self, name: &str) -> Option<DynamicObject> {
        self.objects
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, object)| object.clone())
    }

    fn model(&self, name: &str) -> Option<ModelHandle> {
        self.models
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, model)| model.clone())
    }

    fn register_model(&mut self, requested: &str, model: &ModelHandle) -> String {
        if let Some((name, _)) = self
            .models
            .iter()
            .find(|(_, candidate)| candidate.same_model(model))
        {
            return name.clone();
        }
        let mut name = requested.to_string();
        let mut counter = 2;
        while self.models.iter().any(|(candidate, _)| candidate == &name) {
            name = format!("{requested}.{counter}");
            counter += 1;
        }
        self.models.push((name.clone(), model.clone()));
        name
    }

    fn discover_models(&mut self) {
        let mut discovered = Vec::new();
        for (name, object) in &self.objects {
            let properties = object.borrow().property_names();
            for property in properties {
                let value = object.borrow().get_property(&property);
                if let Some(QmlValue::Model(handle)) = value {
                    discovered.push((format!("{name}.{property}"), handle));
                }
            }
        }
        for (name, model) in discovered {
            self.register_model(&name, &model);
        }
    }
}

impl ComponentHost for Host {
    fn register_component(&mut self, component: CustomComponent) {
        if let Some(existing) = self
            .components
            .iter_mut()
            .find(|candidate| candidate.name() == component.name())
        {
            *existing = component;
        } else {
            self.components.push(component);
        }
    }
}

impl BackendHost for Host {
    fn set_context_object<O: QObject + 'static>(&mut self, name: &str, object: O) {
        let object: DynamicObject = Rc::new(RefCell::new(object));
        self.objects.push((name.to_string(), object));
    }

    fn set_context_model<M: ListModel + 'static>(&mut self, name: &str, model: Rc<RefCell<M>>) {
        let handle = ModelHandle::from_model(model);
        self.models.push((name.to_string(), handle));
    }
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn error(message: impl Into<String>) -> Json {
    json!({ "error": message.into() })
}

fn value_to_json(host: &mut Host, value: &QmlValue) -> Json {
    match value {
        QmlValue::Undefined | QmlValue::Null => Json::Null,
        QmlValue::Bool(value) => json!(value),
        QmlValue::Number(value) => json!(value),
        QmlValue::String(value) => json!(value),
        QmlValue::Color(color) => json!(color.to_css()),
        QmlValue::List(values) => Json::Array(
            values
                .iter()
                .map(|value| value_to_json(host, value))
                .collect(),
        ),
        QmlValue::Map(values) => {
            let mut object = serde_json::Map::new();
            for (key, value) in values {
                object.insert(key.clone(), value_to_json(host, value));
            }
            Json::Object(object)
        }
        QmlValue::Model(model) => {
            let name = host.register_model("model", model);
            json!({ "__model": name })
        }
        _ => Json::Null,
    }
}

fn literal_json(value: &QmlValue) -> Result<Json, String> {
    match value {
        QmlValue::Undefined | QmlValue::Null => Ok(Json::Null),
        QmlValue::Bool(value) => Ok(json!(value)),
        QmlValue::Number(value) => Ok(json!(value)),
        QmlValue::String(value) => Ok(json!(value)),
        QmlValue::Color(value) => Ok(json!(value.to_css())),
        QmlValue::List(values) => Ok(Json::Array(
            values
                .iter()
                .map(literal_json)
                .collect::<Result<Vec<_>, _>>()?,
        )),
        QmlValue::Map(values) => {
            let mut object = serde_json::Map::new();
            for (name, value) in values {
                object.insert(name.clone(), literal_json(value)?);
            }
            Ok(Json::Object(object))
        }
        _ => Err("custom component trees may only contain literal values".into()),
    }
}

fn custom_node_to_json(node: &CustomNode) -> Result<Json, String> {
    let assignments = node
        .properties()
        .map(|(name, value)| Ok(json!([name, { "v": literal_json(value)? }])))
        .collect::<Result<Vec<_>, String>>()?;
    let mut object = serde_json::Map::new();
    object.insert("t".into(), json!(node.type_name()));
    object.insert("a".into(), Json::Array(assignments));
    if !node.children().is_empty() {
        let children = node
            .children()
            .iter()
            .map(custom_node_to_json)
            .collect::<Result<Vec<_>, _>>()?;
        object.insert("c".into(), Json::Array(children));
    }
    Ok(Json::Object(object))
}

fn json_to_value(value: &Json) -> QmlValue {
    match value {
        Json::Null => QmlValue::Null,
        Json::Bool(value) => QmlValue::Bool(*value),
        Json::Number(value) => QmlValue::Number(value.as_f64().unwrap_or(0.0)),
        Json::String(value) => QmlValue::String(value.clone()),
        Json::Array(values) => QmlValue::List(values.iter().map(json_to_value).collect()),
        Json::Object(values) => QmlValue::Map(
            values
                .iter()
                .map(|(key, value)| (key.clone(), json_to_value(value)))
                .collect(),
        ),
    }
}

fn handle(host: &mut Host, request: &Json) -> Json {
    let operation = request.get("op").and_then(Json::as_str).unwrap_or_default();
    match operation {
        "context" => {
            let objects = host
                .objects
                .iter()
                .map(|(name, object)| {
                    let object = object.borrow();
                    json!({
                        "name": name,
                        "type": object.type_name(),
                        "properties": object.property_names(),
                        "methods": object.method_names(),
                    })
                })
                .collect::<Vec<_>>();
            let models = host
                .models
                .iter()
                .map(|(name, _)| name.clone())
                .collect::<Vec<_>>();
            let components = host
                .components
                .iter()
                .map(|component| component.name().to_string())
                .collect::<Vec<_>>();
            json!({ "objects": objects, "models": models, "components": components })
        }
        "get" => {
            let object_name = request
                .get("object")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let property = request
                .get("property")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(object) = host.object(object_name) else {
                return error(format!("unknown object '{object_name}'"));
            };
            let value = object.borrow().get_property(property);
            match value {
                Some(value) => value_to_json(host, &value),
                None => error(format!("unknown property '{property}'")),
            }
        }
        "set" => {
            let object_name = request
                .get("object")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let property = request
                .get("property")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(object) = host.object(object_name) else {
                return error(format!("unknown object '{object_name}'"));
            };
            let value = json_to_value(request.get("value").unwrap_or(&Json::Null));
            let changed = object.borrow_mut().set_property(property, value);
            json!(changed)
        }
        "call" => {
            let object_name = request
                .get("object")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let method = request
                .get("method")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(object) = host.object(object_name) else {
                return error(format!("unknown object '{object_name}'"));
            };
            let args = request
                .get("args")
                .and_then(Json::as_array)
                .map(|values| values.iter().map(json_to_value).collect::<Vec<_>>())
                .unwrap_or_default();
            let result = object.borrow_mut().invoke(method, &args);
            match result {
                Ok(value) => value_to_json(host, &value),
                Err(message) => error(message),
            }
        }
        "model_rows" => {
            let model_name = request
                .get("model")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(model) = host.model(model_name) else {
                return error(format!("unknown model '{model_name}'"));
            };
            let roles = model.role_names();
            let mut rows = Vec::with_capacity(model.row_count());
            for row in 0..model.row_count() {
                let mut object = serde_json::Map::new();
                for role in &roles {
                    object.insert(role.clone(), value_to_json(host, &model.data(row, role)));
                }
                rows.push(Json::Object(object));
            }
            Json::Array(rows)
        }
        "model_set" => {
            let model_name = request
                .get("model")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(model) = host.model(model_name) else {
                return error(format!("unknown model '{model_name}'"));
            };
            let row = request.get("row").and_then(Json::as_u64).unwrap_or(0) as usize;
            let role = request
                .get("role")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let value = json_to_value(request.get("value").unwrap_or(&Json::Null));
            json!(model.set_data(row, role, value))
        }
        "custom" => {
            let name = request
                .get("name")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(component) = host
                .components
                .iter_mut()
                .find(|component| component.name() == name)
            else {
                return error(format!("unknown custom component '{name}'"));
            };
            let properties = request
                .get("props")
                .and_then(Json::as_object)
                .map(|props| {
                    props
                        .iter()
                        .map(|(name, value)| (name.clone(), json_to_value(value)))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            match component.create(properties) {
                Ok(tree) => match custom_node_to_json(&tree) {
                    Ok(tree) => tree,
                    Err(message) => error(message),
                },
                Err(err) => error(err.to_string()),
            }
        }
        other => error(format!("unknown backend operation '{other}'")),
    }
}

/// Initializes the host and installs the project's backend.
pub fn init<F: FnOnce(&mut Host)>(install: F) {
    init_host(install, |_| {});
}

/// Initializes the host and installs only application components.
pub fn init_components<F: FnOnce(&mut Host)>(install: F) {
    init_host(|_| {}, install);
}

/// Initializes the host with a backend and application components.
pub fn init_host<B: FnOnce(&mut Host), C: FnOnce(&mut Host)>(backend: B, components: C) {
    let mut host = Host::default();
    backend(&mut host);
    components(&mut host);
    host.discover_models();
    HOST.with(|cell| *cell.borrow_mut() = Some(host));
}

pub fn alloc(len: u32) -> u32 {
    let buffer = vec![0u8; len as usize].into_boxed_slice();
    Box::into_raw(buffer) as *mut u8 as u32
}

/// # Safety
///
/// `ptr` and `len` must come from [`alloc`] (or a previous bridge response).
pub unsafe fn free(ptr: u32, len: u32) {
    if ptr != 0 {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            ptr as *mut u8,
            len as usize,
        )));
    }
}

pub fn call(ptr: u32, len: u32) -> u64 {
    let request = unsafe {
        let bytes = std::slice::from_raw_parts(ptr as *const u8, len as usize);
        serde_json::from_slice::<Json>(bytes).unwrap_or(Json::Null)
    };
    let response = HOST.with(|cell| {
        let mut cell = cell.borrow_mut();
        let host = cell.get_or_insert_with(Host::default);
        handle(host, &request)
    });
    let bytes = serde_json::to_vec(&response).unwrap_or_else(|_| b"null".to_vec());
    let buffer = bytes.into_boxed_slice();
    let pointer = buffer.as_ptr() as u32;
    let length = buffer.len() as u32;
    let _ = Box::into_raw(buffer);
    ((pointer as u64) << 32) | length as u64
}

/// Exports the bridge ABI from a generated wasm crate.
#[macro_export]
macro_rules! export_backend {
    ($install:path) => {
        $crate::export_abi!(|| $crate::init($install));
    };
}

/// Exports the bridge ABI with only application components installed.
#[macro_export]
macro_rules! export_components {
    ($install:path) => {
        $crate::export_abi!(|| $crate::init_components($install));
    };
}

/// Exports the bridge ABI with a backend and application components.
#[macro_export]
macro_rules! export_host {
    ($backend:path, $components:path) => {
        $crate::export_abi!(|| $crate::init_host($backend, $components));
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! export_abi {
    ($init:expr) => {
        #[no_mangle]
        pub extern "C" fn qmlrs_init() {
            ($init)();
        }

        #[no_mangle]
        pub extern "C" fn qmlrs_alloc(len: u32) -> u32 {
            $crate::alloc(len)
        }

        /// # Safety
        ///
        /// The pointer must have been returned by `qmlrs_alloc`.
        #[no_mangle]
        pub unsafe extern "C" fn qmlrs_free(ptr: u32, len: u32) {
            $crate::free(ptr, len)
        }

        #[no_mangle]
        pub extern "C" fn qmlrs_call(ptr: u32, len: u32) -> u64 {
            $crate::call(ptr, len)
        }
    };
}
