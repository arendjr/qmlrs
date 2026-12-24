//! WebAssembly bridge for shared qmlrs backend code.
//!
//! A project backend implements [`qmlrs::QObject`] / [`qmlrs::ListModel`] and
//! exposes a target-independent `install<H: BackendHost>(&mut H)` function.
//! The generated wasm crate includes that source and invokes
//! [`export_backend!`]; this crate supplies the JSON ABI used by the browser
//! runtime.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use qmlrs::Value as QmlValue;
use qmlrs::{
    BackendHost, ComponentHost, CustomComponent, CustomNode, ListModel, ModelHandle, QObject,
};
use serde_json::{json, Value as Json};

type DynamicObject = Rc<RefCell<dyn QObject>>;

#[derive(Default)]
pub struct Host {
    objects: Vec<(String, DynamicObject)>,
    nested_objects: Vec<(String, Weak<RefCell<dyn QObject>>)>,
    nested_retains: HashMap<String, (DynamicObject, usize)>,
    pending_objects: HashMap<String, DynamicObject>,
    next_nested_id: u64,
    models: Vec<(String, ModelHandle)>,
    components: Vec<CustomComponent>,
}

impl Host {
    fn prune_nested_objects(&mut self) {
        self.nested_objects
            .retain(|(_, weak)| weak.upgrade().is_some());
    }

    fn root_name(&self, object: &DynamicObject) -> Option<String> {
        self.objects
            .iter()
            .find(|(_, candidate)| Rc::ptr_eq(candidate, object))
            .map(|(name, _)| name.clone())
    }

    fn nested_name(&self, object: &DynamicObject) -> Option<String> {
        self.nested_objects.iter().find_map(|(name, weak)| {
            weak.upgrade()
                .filter(|candidate| Rc::ptr_eq(candidate, object))
                .map(|_| name.clone())
        })
    }

    fn object(&self, name: &str) -> Option<DynamicObject> {
        if let Some((_, object)) = self.objects.iter().find(|(candidate, _)| candidate == name) {
            return Some(object.clone());
        }
        self.nested_objects
            .iter()
            .find(|(candidate, _)| candidate == name)
            .and_then(|(_, weak)| weak.upgrade())
    }

    fn register_nested_object(&mut self, requested: &str, object: DynamicObject) -> String {
        self.prune_nested_objects();
        if let Some(name) = self.root_name(&object) {
            return name;
        }
        if let Some(name) = self.nested_name(&object) {
            if !self.nested_retains.contains_key(&name) && !self.pending_objects.contains_key(&name)
            {
                self.pending_objects.insert(name.clone(), object);
            }
            return name;
        }
        let base = if requested.is_empty() {
            "object"
        } else {
            requested
        };
        loop {
            self.next_nested_id = self.next_nested_id.wrapping_add(1);
            let name = format!("{base}#{}", self.next_nested_id);
            if self.object(&name).is_some()
                || self.pending_objects.contains_key(&name)
                || self.nested_retains.contains_key(&name)
            {
                continue;
            }
            self.nested_objects
                .push((name.clone(), Rc::downgrade(&object)));
            self.pending_objects.insert(name.clone(), object);
            return name;
        }
    }

    fn retain_object(&mut self, name: &str) -> bool {
        if let Some((_, count)) = self.nested_retains.get_mut(name) {
            *count += 1;
            return true;
        }
        let object = self.pending_objects.remove(name).or_else(|| {
            self.nested_objects
                .iter()
                .find(|(candidate, _)| candidate == name)
                .and_then(|(_, weak)| weak.upgrade())
        });
        if let Some(object) = object {
            self.nested_retains.insert(name.to_string(), (object, 1));
            true
        } else {
            false
        }
    }

    fn release_object(&mut self, name: &str) -> bool {
        let Some((_, count)) = self.nested_retains.get_mut(name) else {
            return false;
        };
        if *count > 1 {
            *count -= 1;
        } else {
            self.nested_retains.remove(name);
        }
        true
    }

    fn take_changes(&mut self) -> Json {
        self.prune_nested_objects();
        let mut objects: Vec<(String, DynamicObject)> = self.objects.clone();
        for (name, weak) in &self.nested_objects {
            if let Some(object) = weak.upgrade() {
                objects.push((name.clone(), object));
            }
        }
        let mut changed = Vec::new();
        for (name, object) in objects {
            let mut object = object.borrow_mut();
            let properties = object.take_changed_properties();
            for property in properties {
                let is_model = matches!(object.get_property(property), Some(QmlValue::Model(_)));
                changed.push(json!({
                    "object": name,
                    "property": property,
                    "model": is_model,
                }));
            }
        }
        Json::Array(changed)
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
                let value = object.borrow().get_property(property);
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

fn object_descriptor(name: &str, object: &DynamicObject) -> Json {
    let object = object.borrow();
    json!({
        "name": name,
        "type": object.type_name(),
        "properties": object.property_names(),
        "methods": object.method_names(),
    })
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
        QmlValue::ObjectRef(object) => {
            let name = host.register_nested_object(object.type_name(), object.rc());
            json!({ "__qmlrsObject": name })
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
                .map(|(name, object)| object_descriptor(name, object))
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
        "object" => {
            let object_name = request
                .get("object")
                .and_then(Json::as_str)
                .unwrap_or_default();
            let Some(object) = host.object(object_name) else {
                return error(format!("unknown object '{object_name}'"));
            };
            object_descriptor(object_name, &object)
        }
        "retain" => {
            let object_name = request
                .get("object")
                .and_then(Json::as_str)
                .unwrap_or_default();
            json!(host.retain_object(object_name))
        }
        "release" => {
            let object_name = request
                .get("object")
                .and_then(Json::as_str)
                .unwrap_or_default();
            json!(host.release_object(object_name))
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
            let changes = host.take_changes();
            json!({ "__qmlrsSet": changed, "__qmlrsChanged": changes })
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
                Ok(value) => {
                    let value = value_to_json(host, &value);
                    let changes = host.take_changes();
                    json!({ "__qmlrsResult": value, "__qmlrsChanged": changes })
                }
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
