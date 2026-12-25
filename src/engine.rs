use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use boa_engine::{Context, JsObject};
use indexmap::IndexMap;

use crate::builtins;
use crate::component::Component;
use crate::components::{ComponentHost, CustomComponent, CustomNode};
use crate::error::{Error, Result};
use crate::js;
use crate::model::{model_from_value, ModelHandle, QmlListModel};
use crate::object::{
    Binding, ComponentInstance, DeclaredProperty, Dependency, ExternalObject, ExtraScope, Handler,
    InstantiationSite, ObjectData, PendingAssignment, PropertySlot, QObject, QmlFunction,
    QmlObject, RustObject, WeakExternalObject,
};
use crate::parser::{self, Assignment, ObjectDecl, PropertyDeclaration, PropertyKind, ValueExpr};
use crate::value::{coerce, Color, Value};

#[derive(Debug, Clone)]
pub(crate) struct SignalCall {
    pub node: u64,
    pub signal: String,
    pub args: Vec<Value>,
}

#[derive(Default, Clone)]
struct AnimationState {
    elapsed_ms: f64,
    cycle: u64,
    started: bool,
}

#[derive(Clone)]
struct PendingBehavior {
    node: u64,
    property: String,
    value: Value,
    from_binding: bool,
}

enum DynamicEvent {
    StateChange(u64),
    Behavior(PendingBehavior),
}

#[derive(Clone)]
struct StateRestore {
    target: QmlObject,
    property: String,
    value: Value,
    binding: Option<Binding>,
}

struct StateEntry {
    target: QmlObject,
    property: String,
    value: Value,
    restore_entry_values: bool,
    state_binding: Option<Binding>,
}

struct AnimationBindingCapture {
    binding: Option<Binding>,
    owners: HashSet<u64>,
}

struct PropertyTween {
    target: QmlObject,
    property: String,
    from: Value,
    to: Value,
    elapsed_ms: f64,
    delay_ms: f64,
    duration_ms: f64,
    easing: i32,
    from_binding: bool,
    restore_binding: Option<Binding>,
    activate_binding: Option<Binding>,
}

#[cfg(feature = "renderer")]
#[derive(Clone, Copy)]
struct FlickDrag {
    node: u64,
    start_x: f32,
    start_y: f32,
    content_x: f64,
    content_y: f64,
}

enum TransitionAnimation {
    Default,
    Animated {
        duration: f64,
        delay: f64,
        easing: i32,
    },
    None,
}

#[derive(Clone)]
pub(crate) struct Tracking {
    pub target: (u64, String),
    pub dependencies: Vec<Dependency>,
}

/// A command sent from QML to a native `WebView`.
#[allow(dead_code)]
#[derive(Clone)]
pub(crate) enum WebViewCommand {
    Navigate {
        node: u64,
        url: String,
    },
    LoadHtml {
        node: u64,
        html: String,
        base_url: String,
    },
    Reload {
        node: u64,
    },
    Stop {
        node: u64,
    },
    GoBack {
        node: u64,
    },
    GoForward {
        node: u64,
    },
    RunJavaScript {
        node: u64,
        script: String,
        callback: Option<u64>,
    },
    SetZoom {
        node: u64,
        zoom: f32,
    },
}

/// A `Timer.start()`/`Timer.restart()` call made from JavaScript.
///
/// The timer's timing state lives on [`QmlEngine`], so the JS bridge records
/// the request here and the engine applies it at the start of the next
/// `advance`.  `was_running` captures the state *before* `running` was set so
/// that `triggeredOnStart` only fires when the timer starts from a stopped
/// state, matching Qt's `Timer` semantics.
#[derive(Clone, Copy)]
pub(crate) struct TimerCommand {
    pub node: u64,
    pub was_running: bool,
}

/// Host-side clipboard used by text inputs when one is available.
pub(crate) trait ClipboardBackend {
    fn get_text(&mut self) -> Option<String>;
    fn set_text(&mut self, text: &str);
}

/// Host objects use a separate ID range so their dependency keys cannot
/// collide with QML object IDs in the shared reverse-dependency map.
const EXTERNAL_ID_BASE: u64 = 1 << 32;

pub(crate) struct EngineState {
    pub nodes: HashMap<u64, QmlObject>,
    pub context_values: IndexMap<String, Value>,
    pub externals: HashMap<u64, ExternalObject>,
    pub nested_externals: HashMap<u64, WeakExternalObject>,
    pub models: HashMap<u64, ModelHandle>,
    pub components: HashMap<u64, Component>,
    pub timer_commands: Vec<TimerCommand>,
    pub webview_commands: Vec<WebViewCommand>,
    pub js_callbacks: HashMap<u64, JsObject>,
    next_callback_id: u64,
    pub suppress_webview_commands: bool,
    pub compiled_js: HashMap<String, JsObject>,
    next_node_id: u64,
    next_external_id: u64,
    next_model_id: u64,
    dirty_bindings: VecDeque<(u64, String)>,
    dirty_set: HashSet<(u64, String)>,
    reverse_dependencies: HashMap<(u64, String), HashSet<(u64, String)>>,
    pub tracking: Option<Tracking>,
    pub pending_signals: VecDeque<SignalCall>,
    pending_dynamic: VecDeque<DynamicEvent>,
    pub suppress_animation: bool,
    pub dirty_views: HashSet<u64>,
    pub all_views_dirty: bool,
    pub quit_requested: bool,
    pub clipboard_text: String,
    clipboard_backend: Option<Box<dyn ClipboardBackend>>,
    pub selection_anchors: HashMap<u64, usize>,
    pub scope_cache: HashMap<(u64, usize), JsObject>,
    pub bridge_cache: HashMap<u64, JsObject>,
    pub group_bridge_cache: HashMap<(u64, String), JsObject>,
    pub external_bridge_cache: HashMap<u64, JsObject>,
    pub function_cache: HashMap<(u64, String), JsObject>,
    pub signal_cache: HashMap<(u64, String), JsObject>,
    pub property_js_cache: HashMap<(u64, String), (u64, JsObject)>,
    pub when_cache_dirty: bool,
    custom_dirty: BTreeSet<u64>,
    revision: u64,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            nodes: HashMap::new(),
            context_values: IndexMap::new(),
            externals: HashMap::new(),
            nested_externals: HashMap::new(),
            models: HashMap::new(),
            components: HashMap::new(),
            timer_commands: Vec::new(),
            webview_commands: Vec::new(),
            js_callbacks: HashMap::new(),
            next_callback_id: 1,
            suppress_webview_commands: false,
            compiled_js: HashMap::new(),
            next_node_id: 1,
            next_external_id: EXTERNAL_ID_BASE,
            next_model_id: 1,
            dirty_bindings: VecDeque::new(),
            dirty_set: HashSet::new(),
            reverse_dependencies: HashMap::new(),
            tracking: None,
            pending_signals: VecDeque::new(),
            pending_dynamic: VecDeque::new(),
            suppress_animation: false,
            dirty_views: HashSet::new(),
            all_views_dirty: false,
            quit_requested: false,
            clipboard_text: String::new(),
            clipboard_backend: None,
            selection_anchors: HashMap::new(),
            scope_cache: HashMap::new(),
            bridge_cache: HashMap::new(),
            group_bridge_cache: HashMap::new(),
            external_bridge_cache: HashMap::new(),
            function_cache: HashMap::new(),
            signal_cache: HashMap::new(),
            property_js_cache: HashMap::new(),
            when_cache_dirty: true,
            custom_dirty: BTreeSet::new(),
            revision: 0,
        }
    }
}

impl EngineState {
    #[cfg(feature = "renderer")]
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn allocate_node_id(&mut self) -> u64 {
        let id = self.next_node_id;
        self.next_node_id += 1;
        id
    }

    pub fn allocate_external_id(&mut self) -> u64 {
        let id = self.next_external_id;
        self.next_external_id += 1;
        id
    }

    pub fn allocate_model_id(&mut self) -> u64 {
        let id = self.next_model_id;
        self.next_model_id += 1;
        id
    }

    pub fn store_js_callback(&mut self, callback: JsObject) -> u64 {
        let id = self.next_callback_id;
        self.next_callback_id += 1;
        self.js_callbacks.insert(id, callback);
        id
    }

    #[allow(dead_code)]
    pub fn take_js_callback(&mut self, id: u64) -> Option<JsObject> {
        self.js_callbacks.remove(&id)
    }

    pub fn node(&self, id: u64) -> Option<QmlObject> {
        self.nodes.get(&id).cloned()
    }

    pub fn mark_custom_dirty(&mut self, node: u64) {
        self.custom_dirty.insert(node);
    }

    fn pop_custom_dirty(&mut self) -> Option<u64> {
        self.custom_dirty.pop_first()
    }

    pub fn mark_dirty(&mut self, node: u64, property: impl Into<String>) {
        let key = (node, property.into());
        if self.dirty_set.insert(key.clone()) {
            self.dirty_bindings.push_back(key);
        }
    }

    pub fn pop_dirty(&mut self) -> Option<(u64, String)> {
        let key = self.dirty_bindings.pop_front()?;
        self.dirty_set.remove(&key);
        Some(key)
    }

    pub fn mark_all_bindings_dirty(&mut self) {
        let keys: Vec<_> = self
            .nodes
            .values()
            .flat_map(|node| {
                let data = node.data();
                data.bindings
                    .keys()
                    .map(|property| (data.id, property.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for key in keys {
            self.mark_dirty(key.0, key.1);
        }
    }

    pub fn record_dependency(&mut self, node: u64, property: impl Into<String>) {
        let Some(tracking) = self.tracking.as_mut() else {
            return;
        };
        let property = property.into();
        let dependency = (node, property.clone());
        if dependency == tracking.target {
            return;
        }
        if !tracking
            .dependencies
            .iter()
            .any(|d| d.node == node && d.property == property)
        {
            tracking.dependencies.push(Dependency { node, property });
        }
    }

    pub fn replace_dependencies(&mut self, target: (u64, String), dependencies: Vec<Dependency>) {
        // The key `(node, property)` in `reverse_dependencies` identifies
        // properties that were read.  Its value is the set of bindings that
        // consume that property.  To replace a binding's dependencies we must
        // remove only the edges originating from *this* binding, never the
        // edges of unrelated bindings that read the same target property.
        let old_dependencies = self
            .nodes
            .get(&target.0)
            .and_then(|node| {
                node.data()
                    .bindings
                    .get(&target.1)
                    .map(|binding| binding.dependencies.clone())
            })
            .unwrap_or_default();
        for dependency in old_dependencies {
            let key = (dependency.node, dependency.property);
            if let Some(set) = self.reverse_dependencies.get_mut(&key) {
                set.remove(&target);
            }
        }
        for dependency in &dependencies {
            self.reverse_dependencies
                .entry((dependency.node, dependency.property.clone()))
                .or_default()
                .insert(target.clone());
        }

        if let Some(node) = self.node(target.0) {
            if let Some(binding) = node.data_mut().bindings.get_mut(&target.1) {
                binding.dependencies = dependencies;
            }
        }
    }

    pub fn mark_dependents_dirty(&mut self, node: u64, property: &str) {
        let key = (node, property.to_string());
        if let Some(dependents) = self.reverse_dependencies.remove(&key) {
            for dependent in dependents {
                self.mark_dirty(dependent.0, dependent.1);
            }
        }
    }

    /// Mark views bound to `model` dirty so their delegates are rebuilt.
    ///
    /// Host objects report a model property as changed when its contents were
    /// mutated behind the handle; re-evaluating the binding yields the same
    /// handle, so the view must be refreshed explicitly.
    /// Resolve an external host object by its engine-assigned id.
    pub fn external(&self, id: u64) -> Option<ExternalObject> {
        if let Some(external) = self.externals.get(&id) {
            return Some(external.clone());
        }
        self.nested_externals
            .get(&id)
            .and_then(WeakExternalObject::upgrade)
    }

    /// Remove nested-object entries whose owners are gone.
    pub fn prune_nested_externals(&mut self) {
        let dead: Vec<u64> = self
            .nested_externals
            .iter()
            .filter(|(_, weak)| weak.upgrade().is_none())
            .map(|(id, _)| *id)
            .collect();
        for id in dead {
            self.nested_externals.remove(&id);
            self.external_bridge_cache.remove(&id);
        }
    }

    /// Intern a nested host object and return its stable external view.
    ///
    /// Roots keep a strong reference in `externals`, while nested objects are
    /// only weakly tracked here; their owning Rust fields (or QML values) keep
    /// them alive.
    pub fn register_nested_external(&mut self, object: Rc<RefCell<dyn QObject>>) -> ExternalObject {
        self.prune_nested_externals();
        if let Some(external) = self
            .externals
            .values()
            .find(|external| Rc::ptr_eq(&external.inner, &object))
        {
            return external.clone();
        }
        if let Some(external) = self
            .nested_externals
            .values()
            .filter_map(WeakExternalObject::upgrade)
            .find(|external| Rc::ptr_eq(&external.inner, &object))
        {
            return external;
        }
        let id = self.allocate_external_id();
        let external = ExternalObject { id, inner: object };
        self.nested_externals.insert(id, external.downgrade());
        external
    }

    /// Drain changed properties from every live host object and invalidate only
    /// the bindings that depend on them.
    pub fn apply_external_changes(&mut self) {
        self.prune_nested_externals();
        let mut externals: Vec<(u64, ExternalObject)> = self
            .externals
            .iter()
            .map(|(id, external)| (*id, external.clone()))
            .collect();
        externals.extend(
            self.nested_externals
                .iter()
                .filter_map(|(id, weak)| weak.upgrade().map(|external| (*id, external))),
        );
        for (_, external) in externals {
            self.apply_external_object_changes(&external, None);
        }
    }

    /// Drain changed properties from one host object. When `fallback_property`
    /// is supplied and the object did not report it through its change bitmask
    /// (for example a manual `QObject::set_property` implementation), the
    /// property is still invalidated directly.
    pub fn apply_external_object_changes(
        &mut self,
        external: &ExternalObject,
        fallback_property: Option<&str>,
    ) {
        let mut fallback_seen = false;
        for name in external.take_changed_properties() {
            if fallback_property == Some(name) {
                fallback_seen = true;
            }
            self.mark_dependents_dirty(external.id, name);
            if let Some(Value::Model(model)) = external.get_property(name) {
                self.mark_model_views_dirty(&model);
            }
        }
        if let Some(property) = fallback_property {
            if !fallback_seen {
                self.mark_dependents_dirty(external.id, property);
            }
        }
    }

    pub fn mark_model_views_dirty(&mut self, model: &ModelHandle) {
        let views: Vec<u64> = self
            .nodes
            .iter()
            .filter(|(_, node)| {
                matches!(
                    node.type_name().as_str(),
                    "Repeater" | "ListView" | "TreeView"
                )
            })
            .filter(|(_, node)| {
                model_from_value(&node.property("model"))
                    .map(|view_model| view_model.same_model(model))
                    .unwrap_or(false)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in views {
            self.dirty_views.insert(id);
        }
    }

    pub fn set_property_value(
        &mut self,
        object: &QmlObject,
        name: &str,
        value: Value,
        from_binding: bool,
        notify: bool,
    ) -> Result<()> {
        self.set_property_value_impl(object, name, value, from_binding, notify, false)
    }

    /// Write a property without letting a `Behavior` intercept it.  Used by
    /// animations and state transitions, which own the property while active.
    pub(crate) fn write_property_value(
        &mut self,
        object: &QmlObject,
        name: &str,
        value: Value,
        from_binding: bool,
        notify: bool,
    ) -> Result<()> {
        self.set_property_value_impl(object, name, value, from_binding, notify, true)
    }

    fn set_property_value_impl(
        &mut self,
        object: &QmlObject,
        name: &str,
        value: Value,
        from_binding: bool,
        notify: bool,
        bypass_behavior: bool,
    ) -> Result<()> {
        let (node_id, readonly, old_value, had_binding, old_deps, is_custom, type_name) = {
            let data = object.inner.borrow();
            let Some(slot) = data.properties.get(name) else {
                return Err(Error::runtime(format!(
                    "{} has no property '{name}'",
                    data.type_name
                )));
            };
            (
                data.id,
                slot.readonly,
                slot.value.clone(),
                data.bindings.contains_key(name),
                data.bindings
                    .get(name)
                    .map(|binding| binding.dependencies.clone())
                    .unwrap_or_default(),
                data.custom_component.is_some(),
                data.type_name.clone(),
            )
        };
        if readonly && !from_binding {
            return Err(Error::runtime(format!("property '{name}' is read-only")));
        }

        let value = coerce(value, &old_value);
        if value == old_value && (from_binding || !had_binding) {
            return Ok(());
        }

        if !bypass_behavior
            && name != "state"
            && !self.suppress_animation
            && self.has_behavior(node_id, name)
        {
            if !from_binding {
                self.detach_binding(object, name);
            }
            if value != old_value {
                self.pending_dynamic
                    .push_back(DynamicEvent::Behavior(PendingBehavior {
                        node: node_id,
                        property: name.to_string(),
                        value,
                        from_binding,
                    }));
            }
            return Ok(());
        }

        {
            let mut data = object.inner.borrow_mut();
            if !from_binding {
                data.bindings.remove(name);
            }
            let slot = data
                .properties
                .get_mut(name)
                .expect("property checked above");
            slot.value = value.clone();
            slot.version = slot.version.wrapping_add(1);
        }
        if name == "states" {
            self.when_cache_dirty = true;
        }
        if !self.suppress_webview_commands && type_name == "WebView" {
            match name {
                "url" => {
                    if let Some(url) = value.as_str() {
                        self.webview_commands.push(WebViewCommand::Navigate {
                            node: node_id,
                            url: url.to_string(),
                        });
                    }
                }
                "zoomFactor" => {
                    if let Some(zoom) = value.as_f64() {
                        self.webview_commands.push(WebViewCommand::SetZoom {
                            node: node_id,
                            zoom: zoom as f32,
                        });
                    }
                }
                _ => {}
            }
        }

        if had_binding && !from_binding {
            for dependency in old_deps {
                if let Some(set) = self
                    .reverse_dependencies
                    .get_mut(&(dependency.node, dependency.property))
                {
                    set.remove(&(node_id, name.to_string()));
                }
            }
        }

        self.bump_revision();
        if is_custom {
            self.mark_custom_dirty(node_id);
        }
        self.mark_dependents_dirty(node_id, name);
        if name == "model" || name == "delegate" || name == "sourceComponent" {
            self.dirty_views.insert(node_id);
        }
        if !bypass_behavior && name == "state" {
            self.pending_dynamic
                .push_back(DynamicEvent::StateChange(node_id));
        }
        if notify {
            self.pending_signals.push_back(SignalCall {
                node: node_id,
                signal: format!("{name}Changed"),
                args: vec![value],
            });
        }
        Ok(())
    }

    fn has_behavior(&self, node_id: u64, property: &str) -> bool {
        let Some(node) = self.nodes.get(&node_id) else {
            return false;
        };
        node.children().iter().any(|child| {
            child.type_name() == "Behavior"
                && child.property("property").as_str() == Some(property)
                && child.property("enabled").as_bool().unwrap_or(true)
        })
    }

    fn detach_binding(&mut self, object: &QmlObject, name: &str) {
        let _ = self.take_binding(object, name);
    }

    pub(crate) fn take_binding(&mut self, object: &QmlObject, name: &str) -> Option<Binding> {
        let (node_id, binding) = {
            let mut data = object.inner.borrow_mut();
            let binding = data.bindings.remove(name)?;
            (data.id, binding)
        };
        for dependency in &binding.dependencies {
            if let Some(set) = self
                .reverse_dependencies
                .get_mut(&(dependency.node, dependency.property.clone()))
            {
                set.remove(&(node_id, name.to_string()));
            }
        }
        Some(binding)
    }

    pub fn queue_signal(&mut self, node: u64, signal: impl Into<String>, args: Vec<Value>) {
        self.pending_signals.push_back(SignalCall {
            node,
            signal: signal.into(),
            args,
        });
    }

    fn pop_dynamic(&mut self) -> Option<DynamicEvent> {
        self.pending_dynamic.pop_front()
    }

    pub fn remove_subtree(&mut self, node: &QmlObject) {
        let children = node.children();
        for child in children {
            self.remove_subtree(&child);
        }
        let data = node.inner.borrow();
        let id = data.id;
        self.scope_cache.retain(|(node, _), _| *node != id);
        self.bridge_cache.remove(&id);
        self.group_bridge_cache.retain(|(node, _), _| *node != id);
        self.function_cache.retain(|(node, _), _| *node != id);
        self.signal_cache.retain(|(node, _), _| *node != id);
        self.property_js_cache.retain(|(node, _), _| *node != id);
        self.when_cache_dirty = true;
        for property in data.bindings.keys() {
            self.reverse_dependencies.remove(&(id, property.clone()));
        }
        // Remove this node's bindings as consumers of other properties, but
        // keep other bindings that read those same source properties.
        for dependents in self.reverse_dependencies.values_mut() {
            dependents.retain(|dependent| dependent.0 != id);
        }
        drop(data);
        if let Some(parent) = node.parent() {
            parent
                .inner
                .borrow_mut()
                .children
                .retain(|child| child != node);
        }
        self.nodes.remove(&id);
    }

    pub(crate) fn set_clipboard_text(&mut self, text: &str) {
        self.clipboard_text = text.to_string();
        if let Some(backend) = self.clipboard_backend.as_mut() {
            backend.set_text(text);
        }
    }

    pub(crate) fn clipboard_text(&mut self) -> String {
        if let Some(backend) = self.clipboard_backend.as_mut() {
            if let Some(text) = backend.get_text() {
                self.clipboard_text = text.clone();
                return text;
            }
        }
        self.clipboard_text.clone()
    }

    pub(crate) fn set_clipboard_backend(&mut self, backend: Box<dyn ClipboardBackend>) {
        self.clipboard_backend = Some(backend);
    }

    pub(crate) fn update_text_selection(
        &mut self,
        node: &QmlObject,
        start: usize,
        end: usize,
        cursor: usize,
    ) -> Result<()> {
        let text = node.property("text").display_string();
        let char_count = text.chars().count();
        let start = start.min(char_count);
        let end = end.min(char_count).max(start);
        let cursor = cursor.min(char_count);
        let selected = if start < end {
            let start_byte = char_byte_index(&text, start);
            let end_byte = char_byte_index(&text, end);
            text[start_byte..end_byte].to_string()
        } else {
            String::new()
        };
        let has_selection = start < end;
        self.set_property_value(
            node,
            "cursorPosition",
            Value::Number(cursor as f64),
            false,
            true,
        )?;
        self.set_property_value(
            node,
            "selectionStart",
            Value::Number(if has_selection { start as f64 } else { -1.0 }),
            false,
            true,
        )?;
        self.set_property_value(
            node,
            "selectionEnd",
            Value::Number(if has_selection { end as f64 } else { -1.0 }),
            false,
            true,
        )?;
        self.set_property_value(node, "selectedText", Value::String(selected), false, true)?;
        Ok(())
    }

    pub(crate) fn set_text_cursor(
        &mut self,
        node: &QmlObject,
        cursor: usize,
        extend: bool,
    ) -> Result<()> {
        let char_count = node.property("text").display_string().chars().count();
        let cursor = cursor.min(char_count);
        let old_cursor = node
            .property("cursorPosition")
            .as_i64()
            .unwrap_or(cursor as i64)
            .clamp(0, char_count as i64) as usize;
        if extend {
            let anchor = *self
                .selection_anchors
                .entry(node.node_id())
                .or_insert(old_cursor);
            let (start, end) = (anchor.min(cursor), anchor.max(cursor));
            self.update_text_selection(node, start, end, cursor)
        } else {
            self.selection_anchors.remove(&node.node_id());
            self.update_text_selection(node, cursor, cursor, cursor)
        }
    }

    pub(crate) fn edit_text(
        &mut self,
        node: &QmlObject,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<()> {
        let mut text = node.property("text").display_string();
        let char_count = text.chars().count();
        let start = start.min(char_count);
        let end = end.min(char_count).max(start);
        let start_byte = char_byte_index(&text, start);
        let end_byte = char_byte_index(&text, end);
        text.replace_range(start_byte..end_byte, replacement);
        let cursor = start + replacement.chars().count();
        let node_id = node.node_id();
        self.set_property_value(node, "text", Value::String(text), false, true)?;
        self.selection_anchors.remove(&node_id);
        self.update_text_selection(node, cursor, cursor, cursor)?;
        Ok(())
    }

    pub(crate) fn replace_selection(&mut self, node: &QmlObject, text: &str) -> Result<()> {
        let value = node.property("text").display_string();
        let cursor = node
            .property("cursorPosition")
            .as_i64()
            .unwrap_or(value.chars().count() as i64)
            .clamp(0, value.chars().count() as i64) as usize;
        let (start, end) = text_selection_range(node).unwrap_or((cursor, cursor));
        self.edit_text(node, start, end, text)
    }

    pub(crate) fn select_all_text(&mut self, node: &QmlObject) -> Result<()> {
        let char_count = node.property("text").display_string().chars().count();
        self.selection_anchors.insert(node.node_id(), 0);
        self.set_text_cursor(node, char_count, true)
    }

    pub(crate) fn copy_selection(&mut self, node: &QmlObject) -> bool {
        let Some((start, end)) = text_selection_range(node) else {
            return false;
        };
        let text = node.property("text").display_string();
        let char_count = text.chars().count();
        let start = start.min(char_count);
        let end = end.min(char_count);
        if start >= end {
            return false;
        }
        let start_byte = char_byte_index(&text, start);
        let end_byte = char_byte_index(&text, end);
        self.set_clipboard_text(&text[start_byte..end_byte]);
        true
    }

    pub(crate) fn cut_selection(&mut self, node: &QmlObject) -> Result<bool> {
        if node.property("readOnly").as_bool().unwrap_or(false) {
            return Ok(false);
        }
        let Some((start, end)) = text_selection_range(node) else {
            return Ok(false);
        };
        let text = node.property("text").display_string();
        let char_count = text.chars().count();
        let start = start.min(char_count);
        let end = end.min(char_count);
        if start >= end {
            return Ok(false);
        }
        let start_byte = char_byte_index(&text, start);
        let end_byte = char_byte_index(&text, end);
        let selected = text[start_byte..end_byte].to_string();
        self.set_clipboard_text(&selected);
        self.edit_text(node, start, end, "")?;
        Ok(true)
    }

    pub(crate) fn paste_clipboard(&mut self, node: &QmlObject) -> Result<bool> {
        if node.property("readOnly").as_bool().unwrap_or(false) {
            return Ok(false);
        }
        let clipboard = self.clipboard_text();
        let text = sanitize_pasted_text(node, &clipboard);
        if text.is_empty() {
            return Ok(false);
        }
        self.replace_selection(node, &text)?;
        Ok(true)
    }
}

type WhenOwnerCache = Vec<(QmlObject, Vec<(QmlObject, String)>)>;

#[cfg(feature = "renderer")]
struct SceneCache {
    revision: u64,
    width: f32,
    height: f32,
    scene: Rc<crate::scene::Scene>,
}

struct ComponentFile {
    decl: Rc<ObjectDecl>,
    imports: Vec<parser::Import>,
}

struct PrecompiledRuntime {
    components: HashMap<PathBuf, Rc<ComponentFile>>,
    embedded: HashMap<String, Rc<ComponentFile>>,
    resolutions_by_source: HashMap<(PathBuf, String), PathBuf>,
    resolutions_by_dir: HashMap<(PathBuf, String), PathBuf>,
}

/// The QML engine.  It owns a Boa JavaScript context and the QML object tree.
///
/// A `QmlEngine` is intentionally single-threaded.  Load a component, bind
/// Rust state through context properties, render frames with [`QmlEngine::scene`]
/// (or call [`QmlEngine::run`] to open a window), and optionally emit signals or
/// mutate properties through the returned object handles.
pub struct QmlEngine {
    pub(crate) state: Rc<RefCell<EngineState>>,
    root: Option<QmlObject>,
    base_dir: PathBuf,
    source_file: Option<PathBuf>,
    search_paths: Vec<PathBuf>,
    hot_reload: crate::hot_reload::HotReloadState,
    #[cfg(debug_assertions)]
    source_overrides: HashMap<PathBuf, String>,
    component_cache: HashMap<PathBuf, Rc<ComponentFile>>,
    embedded_components: HashMap<String, Rc<ComponentFile>>,
    theme: crate::theme::Theme,
    precompiled: Option<Rc<PrecompiledRuntime>>,
    custom_components: HashMap<String, CustomComponent>,
    js_module_cache: HashMap<PathBuf, JsObject>,
    js_module_loader: Rc<js::QmlModuleLoader>,
    js_bundle_loaded: bool,
    js_import_mode: js::JsImportMode,
    unknown_type_placeholders: bool,
    timer_elapsed: HashMap<u64, f64>,
    timer_started: HashMap<u64, bool>,
    animation_states: HashMap<u64, AnimationState>,
    animation_from: HashMap<(u64, String), Value>,
    property_tweens: Vec<PropertyTween>,
    active_states: HashMap<u64, String>,
    state_restores: HashMap<u64, Vec<StateRestore>>,
    state_owned: HashMap<u64, Vec<(QmlObject, String)>>,
    when_states: HashMap<u64, Option<String>>,
    when_owner_cache: Option<WhenOwnerCache>,
    when_owner_count: usize,
    animation_bindings: HashMap<(u64, String), AnimationBindingCapture>,
    text_drag: Option<u64>,
    frame_counters: HashMap<u64, (f64, u32)>,
    #[cfg(feature = "renderer")]
    pub(crate) pointer_target: Option<u64>,
    #[cfg(feature = "renderer")]
    flick_drag: Option<FlickDrag>,
    #[cfg(feature = "renderer")]
    pub(crate) keyboard_focus: Option<u64>,
    pub(crate) status_message: Option<String>,
    initializing_tree: bool,
    #[cfg(feature = "renderer")]
    pub(crate) text_measurer: crate::scene::TextMeasurer,
    #[cfg(feature = "renderer")]
    pub(crate) image_cache: crate::scene::ImageCache,
    #[cfg(feature = "renderer")]
    scene_cache: Option<SceneCache>,
    #[cfg(feature = "webview")]
    webview_runtime: Option<crate::webview::WebViewRuntime>,
    #[cfg(feature = "webview")]
    webview_images: HashMap<u64, Rc<crate::scene::ImageData>>,
    #[cfg(feature = "webview")]
    webview_waker: crate::webview::SharedWaker,
    #[cfg(feature = "webview")]
    webview_failed: bool,
    #[cfg(feature = "webview")]
    webview_pointer: Option<u64>,
    #[cfg(feature = "webview")]
    webview_scale_factor: f64,
    // Dropped last: JS module namespaces and component instances can hold Boa
    // GC handles, so the context must outlive them.
    pub(crate) context: Context,
}

impl ComponentHost for QmlEngine {
    fn register_component(&mut self, component: CustomComponent) {
        QmlEngine::register_component(self, component);
    }
}

impl crate::object::BackendHost for QmlEngine {
    fn set_context_object<O: QObject + 'static>(&mut self, name: &str, object: O) {
        QmlEngine::set_context_object(self, name, object);
    }

    fn set_context_model<M: crate::model::ListModel + 'static>(
        &mut self,
        name: &str,
        model: Rc<RefCell<M>>,
    ) {
        QmlEngine::set_context_model(self, name, model);
    }
}

impl Default for QmlEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for QmlEngine {
    fn drop(&mut self) {
        // Rust host objects and models may own graphics resources (for example
        // a `HeadlessRenderer` held by a preview backend).  Boa's GC is
        // thread-local and may outlive the engine, so dropping those resources
        // from a GC destructor would run wgpu teardown after its own
        // thread-local state has been destroyed, which panics.  Release every
        // engine-owned value deterministically while the engine is still
        // alive.  JS closures only hold weak references to host objects.
        #[cfg(feature = "webview")]
        {
            self.webview_runtime = None;
            self.webview_images.clear();
        }
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.context_values.clear();
            state.externals.clear();
            state.nested_externals.clear();
            state.models.clear();
            state.pending_signals.clear();
            state.pending_dynamic.clear();
            state.nodes.clear();
            state.components.clear();
            state.timer_commands.clear();
            state.webview_commands.clear();
            state.js_callbacks.clear();
            state.compiled_js.clear();
            state.external_bridge_cache.clear();
            state.property_js_cache.clear();
        }
    }
}

impl QmlEngine {
    pub fn new() -> Self {
        let loader = Rc::new(js::QmlModuleLoader::default());
        let mut context = Context::builder()
            .module_loader(loader.clone())
            .build()
            .expect("JavaScript context");
        js::install_prelude(&mut context).expect("QML JavaScript prelude is valid");
        let state = Rc::new(RefCell::new(EngineState::default()));
        js::install_globals(&mut context, state.clone());
        #[allow(unused_mut)]
        let mut engine = Self {
            context,
            state,
            root: None,
            base_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            source_file: None,
            search_paths: Vec::new(),
            hot_reload: crate::hot_reload::HotReloadState::new(),
            #[cfg(debug_assertions)]
            source_overrides: HashMap::new(),
            component_cache: HashMap::new(),
            embedded_components: HashMap::new(),
            theme: crate::theme::system_theme(),
            precompiled: None,
            custom_components: HashMap::new(),
            js_module_cache: HashMap::new(),
            js_module_loader: loader,
            js_bundle_loaded: false,
            js_import_mode: js::JsImportMode::default(),
            unknown_type_placeholders: false,
            timer_elapsed: HashMap::new(),
            timer_started: HashMap::new(),
            animation_states: HashMap::new(),
            animation_from: HashMap::new(),
            property_tweens: Vec::new(),
            active_states: HashMap::new(),
            state_restores: HashMap::new(),
            state_owned: HashMap::new(),
            when_states: HashMap::new(),
            when_owner_cache: None,
            when_owner_count: 0,
            animation_bindings: HashMap::new(),
            text_drag: None,
            frame_counters: HashMap::new(),
            #[cfg(feature = "renderer")]
            pointer_target: None,
            #[cfg(feature = "renderer")]
            flick_drag: None,
            #[cfg(feature = "renderer")]
            keyboard_focus: None,
            status_message: None,
            initializing_tree: false,
            #[cfg(feature = "renderer")]
            text_measurer: crate::scene::TextMeasurer::new(),
            #[cfg(feature = "renderer")]
            image_cache: HashMap::new(),
            #[cfg(feature = "renderer")]
            scene_cache: None,
            #[cfg(feature = "webview")]
            webview_runtime: None,
            #[cfg(feature = "webview")]
            webview_images: HashMap::new(),
            #[cfg(feature = "webview")]
            webview_waker: crate::webview::SharedWaker::default(),
            #[cfg(feature = "webview")]
            webview_failed: false,
            #[cfg(feature = "webview")]
            webview_pointer: None,
            #[cfg(feature = "webview")]
            webview_scale_factor: 1.0,
        };
        // Internal bridge used by the embedded `FileDialog` component.
        #[cfg(feature = "file-dialog")]
        engine.set_context_object("__qmlFileSystem", crate::fs::FileSystemApi::new());
        engine
    }

    /// Selects how `.js` files imported by QML documents are evaluated.
    ///
    /// [`JsImportMode::Esm`] is the default: imported files are parsed as
    /// ECMAScript modules, only names marked with `export` are visible to QML,
    /// and modules may import other JavaScript files with standard `import`
    /// statements.
    ///
    /// [`JsImportMode::QtStyle`] emulates Qt's JavaScript imports, where every
    /// top-level variable, function and class declaration is exposed through
    /// the import.
    pub fn set_js_import_mode(&mut self, mode: js::JsImportMode) {
        self.js_import_mode = mode;
    }

    /// Returns the current JavaScript import mode.
    pub fn js_import_mode(&self) -> js::JsImportMode {
        self.js_import_mode
    }

    /// Controls how unresolved QML component types are handled.
    ///
    /// When enabled, declarations whose type cannot be resolved are
    /// instantiated as placeholder items and unsupported module imports are
    /// ignored, so tooling such as design previews can still render the rest
    /// of a document that references native or third-party components.
    /// Loading remains strict by default.
    pub fn set_unknown_type_placeholders(&mut self, enabled: bool) {
        self.unknown_type_placeholders = enabled;
    }

    /// Build (or reuse) the current scene.
    ///
    /// Scenes are cached by the runtime revision, so a static UI does not
    /// repeat layout and text measurement on every frame.  Prefer
    /// [`QmlEngine::scene_shared`] in render loops to avoid cloning the scene.
    #[cfg(feature = "renderer")]
    pub fn scene(&mut self) -> crate::scene::Scene {
        (*self.scene_shared()).clone()
    }

    /// Return a shared scene, rebuilding only after a QML property, model, or
    /// structural change.
    #[cfg(feature = "renderer")]
    pub fn scene_shared(&mut self) -> Rc<crate::scene::Scene> {
        #[cfg(debug_assertions)]
        self.hot_reload_before_frame();
        #[cfg(feature = "webview")]
        self.pump_webviews();
        let _ = self.flush();
        let (width, height) = self.root_visual_size();
        let width = width as f32;
        let height = height as f32;
        let revision = self.state.borrow().revision();
        if let Some(cache) = &self.scene_cache {
            if cache.revision == revision && cache.width == width && cache.height == height {
                return cache.scene.clone();
            }
        }
        let mut scene = Rc::new(self.build_scene(width, height));

        // Anchors are geometry constraints in QtQuick, not purely visual
        // offsets.  Resolve them back into the QML width/height properties so
        // child bindings such as `width: parent.width` observe the anchored
        // size.  Most scenes need one pass; nested anchored containers can
        // take a few.
        for _ in 0..8 {
            let mut changed = false;
            for geometry in scene.anchor_geometry.clone() {
                let node = self.state.borrow().node(geometry.node_id);
                let Some(node) = node else {
                    continue;
                };
                if geometry.constrain_width {
                    let current = node.property("width").as_f64().unwrap_or(0.0) as f32;
                    if (current - geometry.width).abs() > 0.01 {
                        let _ = self.state.borrow_mut().set_property_value(
                            &node,
                            "width",
                            Value::Number(geometry.width as f64),
                            false,
                            true,
                        );
                        changed = true;
                    }
                }
                if geometry.constrain_height {
                    let current = node.property("height").as_f64().unwrap_or(0.0) as f32;
                    if (current - geometry.height).abs() > 0.01 {
                        let _ = self.state.borrow_mut().set_property_value(
                            &node,
                            "height",
                            Value::Number(geometry.height as f64),
                            false,
                            true,
                        );
                        changed = true;
                    }
                }
            }
            for (node_id, (implicit_width, implicit_height)) in scene.implicit_sizes.clone() {
                let node = self.state.borrow().node(node_id);
                let Some(node) = node else {
                    continue;
                };
                for (name, value) in [
                    ("implicitWidth", implicit_width),
                    ("implicitHeight", implicit_height),
                ] {
                    let current = node.property(name).as_f64().unwrap_or(0.0) as f32;
                    if (current - value).abs() > 0.01 {
                        let _ = self.state.borrow_mut().set_property_value(
                            &node,
                            name,
                            Value::Number(value as f64),
                            false,
                            true,
                        );
                        changed = true;
                    }
                }
            }
            for (node_id, (content_width, content_height)) in scene.view_content_sizes.clone() {
                let node = self.state.borrow().node(node_id);
                let Some(node) = node else {
                    continue;
                };
                if !matches!(node.type_name().as_str(), "ListView" | "TreeView") {
                    continue;
                }
                for (name, value) in [
                    ("contentWidth", content_width),
                    ("contentHeight", content_height),
                ] {
                    let current = node.property(name).as_f64().unwrap_or(0.0) as f32;
                    if (current - value).abs() > 0.01 {
                        let _ = self.state.borrow_mut().set_property_value(
                            &node,
                            name,
                            Value::Number(value as f64),
                            false,
                            true,
                        );
                        changed = true;
                    }
                }
            }
            if !changed || self.flush().is_err() {
                break;
            }
            scene = Rc::new(self.build_scene(width, height));
        }

        #[cfg(feature = "webview")]
        self.sync_webview_geometry(&scene);

        let revision = self.state.borrow().revision();
        self.scene_cache = Some(SceneCache {
            revision,
            width,
            height,
            scene: scene.clone(),
        });
        scene
    }

    #[cfg(feature = "renderer")]
    fn build_scene(&mut self, width: f32, height: f32) -> crate::scene::Scene {
        #[cfg(feature = "webview")]
        let webview_images = &self.webview_images;
        #[cfg(not(feature = "webview"))]
        let empty = HashMap::new();
        #[cfg(not(feature = "webview"))]
        let webview_images = &empty;
        crate::scene::build(
            self.root.as_ref(),
            &mut self.text_measurer,
            &mut self.image_cache,
            webview_images,
            width,
            height,
        )
    }

    pub fn root(&self) -> Option<QmlObject> {
        self.root.clone()
    }

    pub fn source_file(&self) -> Option<&Path> {
        self.source_file.as_deref()
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn add_import_path(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref().to_path_buf();
        if !self.search_paths.contains(&path) {
            self.search_paths.push(path);
        }
    }

    /// Registers an application-defined QML type implemented in Rust.
    ///
    /// Custom components are regular item-like objects in QML.  Their
    /// generated trees use built-in QML types so the same implementation can
    /// run on the native and web targets.
    pub fn register_component(&mut self, component: CustomComponent) {
        self.custom_components
            .insert(component.name().to_string(), component);
    }

    pub fn quit_requested(&self) -> bool {
        self.state.borrow().quit_requested
    }

    pub fn take_status_message(&mut self) -> Option<String> {
        self.status_message.take()
    }

    pub fn set_context_property(&mut self, name: impl Into<String>, value: impl Into<Value>) {
        {
            let mut state = self.state.borrow_mut();
            state.context_values.insert(name.into(), value.into());
            state.bump_revision();
        }
        self.invalidate_all();
    }

    pub fn context_property(&self, name: &str) -> Value {
        self.state
            .borrow()
            .context_values
            .get(name)
            .cloned()
            .unwrap_or(Value::Undefined)
    }

    /// Expose a Rust object as `name` in every QML expression.
    pub fn set_context_object<T: QObject>(&mut self, name: &str, value: T) -> RustObject<T> {
        let typed = Rc::new(RefCell::new(value));
        let dynamic: Rc<RefCell<dyn QObject>> = typed.clone();
        let external = self.install_external(dynamic);
        {
            let mut state = self.state.borrow_mut();
            state
                .context_values
                .insert(name.to_string(), Value::External(external.clone()));
            state.bump_revision();
        }
        self.invalidate_all();
        RustObject {
            inner: typed,
            external,
        }
    }

    pub fn set_context_model<M: crate::model::ListModel + 'static>(
        &mut self,
        name: &str,
        model: Rc<RefCell<M>>,
    ) -> ModelHandle {
        let handle = ModelHandle::from_model(model);
        self.state
            .borrow_mut()
            .context_values
            .insert(name.to_string(), Value::Model(handle.clone()));
        self.notify_models_changed();
        handle
    }

    // Kept private so all external objects receive a stable bridge id.
    fn install_external(&self, object: Rc<RefCell<dyn QObject>>) -> ExternalObject {
        let mut state = self.state.borrow_mut();
        let id = state.allocate_external_id();
        let external = ExternalObject { id, inner: object };
        state.externals.insert(id, external.clone());
        external
    }

    pub fn notify_external_changed(&mut self) {
        {
            let mut state = self.state.borrow_mut();
            state.apply_external_changes();
            state.bump_revision();
        }
        self.flush().ok();
    }

    pub fn notify_models_changed(&mut self) {
        {
            let mut state = self.state.borrow_mut();
            state.all_views_dirty = true;
            state.bump_revision();
        }
        self.invalidate_all();
    }

    pub fn invalidate_all(&mut self) {
        {
            let mut state = self.state.borrow_mut();
            state.mark_all_bindings_dirty();
        }
        self.flush().ok();
    }

    /// Enables or disables development hot reloading for this engine.
    ///
    /// Hot reloading is only compiled into development builds (with
    /// `debug_assertions` enabled).  In release builds this is a no-op and
    /// [`QmlEngine::hot_reload_enabled`] always returns `false`.
    pub fn set_hot_reload(&mut self, enabled: bool) {
        self.hot_reload.set_enabled(enabled);
    }

    /// Alias for [`QmlEngine::set_hot_reload`].
    pub fn set_hot_reload_enabled(&mut self, enabled: bool) {
        self.set_hot_reload(enabled);
    }

    /// Returns whether development hot reloading is active for this engine.
    pub fn hot_reload_enabled(&self) -> bool {
        self.hot_reload.is_enabled() && self.source_file.is_some() && self.precompiled.is_none()
    }

    /// Checks the loaded QML and JavaScript source files for changes and
    /// reloads the root document when they differ from the last successful
    /// load.  Returns `true` when the document was reloaded.
    ///
    /// Only available in development builds; release builds always return
    /// `Ok(false)`.
    pub fn poll_hot_reload(&mut self) -> Result<bool> {
        if !self.hot_reload.is_enabled() {
            return Ok(false);
        }
        if self.hot_reload.changed_sources().is_empty() {
            return Ok(false);
        }
        self.apply_hot_reload()
    }

    /// Alias for [`QmlEngine::poll_hot_reload`].
    pub fn check_hot_reload(&mut self) -> Result<bool> {
        self.poll_hot_reload()
    }

    /// Alias for [`QmlEngine::poll_hot_reload`].
    pub fn hot_reload(&mut self) -> Result<bool> {
        self.poll_hot_reload()
    }

    /// Reloads the loaded QML document from disk immediately.
    ///
    /// Only available in development builds; release builds return an error.
    pub fn reload(&mut self) -> Result<()> {
        if !self.hot_reload.is_supported() {
            return Err(Error::runtime(
                "hot reloading is only available in development builds",
            ));
        }
        if self.precompiled.is_some() {
            return Err(Error::runtime(
                "precompiled projects cannot be hot reloaded",
            ));
        }
        if self.source_file.is_none() {
            return Err(Error::runtime("no QML source file is loaded"));
        }
        self.apply_hot_reload()?;
        Ok(())
    }

    fn read_source_file(&self, path: &Path) -> std::io::Result<String> {
        #[cfg(debug_assertions)]
        if !self.source_overrides.is_empty() && !path.to_string_lossy().starts_with('<') {
            if let Some(source) = self
                .source_overrides
                .get(&crate::hot_reload::watch_key(path))
            {
                return Ok(source.clone());
            }
        }
        fs::read_to_string(path)
    }

    fn source_available(&self, path: &Path) -> bool {
        if path.is_file() {
            return true;
        }
        #[cfg(debug_assertions)]
        if !self.source_overrides.is_empty() {
            return self
                .source_overrides
                .contains_key(&crate::hot_reload::watch_key(path));
        }
        false
    }

    fn commit_hot_reload(&mut self) {
        self.hot_reload.commit_load();
        for path in self.hot_reload.source_paths() {
            let source = self.read_source_file(&path).ok();
            self.hot_reload.set_good_source(path, source);
        }
    }

    fn validate_hot_reload_sources(&self) -> Result<()> {
        #[cfg(feature = "qml-parser")]
        {
            for path in self.hot_reload.source_paths() {
                if path.extension().and_then(|ext| ext.to_str()) != Some("qml") {
                    continue;
                }
                let source = self
                    .read_source_file(&path)
                    .map_err(|error| Error::io(&path, error))?;
                parser::parse_document(&source)?;
            }
        }
        Ok(())
    }

    fn apply_hot_reload(&mut self) -> Result<bool> {
        let Some(entry) = self.source_file.clone() else {
            self.hot_reload.mark_seen();
            return Ok(false);
        };
        if self.precompiled.is_some() {
            self.hot_reload.mark_seen();
            return Ok(false);
        }
        if let Err(error) = self.validate_hot_reload_sources() {
            self.hot_reload.mark_seen();
            self.status_message = Some(format!("hot reload failed: {error}"));
            return Err(error);
        }
        #[cfg(debug_assertions)]
        let saved_sources = self.hot_reload.good_sources();
        match self.load_file(&entry) {
            Ok(_) => Ok(true),
            Err(error) => {
                // A runtime error can occur after the old tree has been torn
                // down.  Restore the last known-good sources so a mistake in
                // one edit does not leave the application blank.
                #[cfg(debug_assertions)]
                {
                    self.source_overrides = saved_sources;
                }
                let restored = self.load_file(&entry);
                #[cfg(debug_assertions)]
                {
                    self.source_overrides.clear();
                }
                self.hot_reload.mark_seen();
                let message = match restored {
                    Ok(_) => format!("hot reload failed: {error}"),
                    Err(restore_error) => format!(
                        "hot reload failed: {error}; could not restore previous component: {restore_error}"
                    ),
                };
                self.status_message = Some(message.clone());
                Err(Error::runtime(message))
            }
        }
    }

    #[cfg(debug_assertions)]
    fn hot_reload_before_frame(&mut self) {
        if !self.hot_reload.is_enabled() {
            return;
        }
        if let Err(error) = self.poll_hot_reload() {
            if self.status_message.is_none() {
                self.status_message = Some(error.to_string());
            }
        }
    }

    pub fn load_file(&mut self, path: impl AsRef<Path>) -> Result<QmlObject> {
        let path = path.as_ref();
        self.hot_reload.track_source(path);
        let source = self
            .read_source_file(path)
            .map_err(|error| Error::io(path, error))?;
        let base = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        self.load_source_with_file(&source, base, Some(path.to_path_buf()))
    }

    pub fn load_str(&mut self, source: &str) -> Result<QmlObject> {
        self.load_source(source)
    }

    pub fn load_source(&mut self, source: &str) -> Result<QmlObject> {
        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        self.load_source_with_file(source, base, None)
    }

    pub fn load_str_with_base(
        &mut self,
        source: &str,
        base_dir: impl AsRef<Path>,
    ) -> Result<QmlObject> {
        self.load_source_with_file(source, base_dir.as_ref().to_path_buf(), None)
    }

    fn load_source_with_file(
        &mut self,
        source: &str,
        base_dir: PathBuf,
        source_file: Option<PathBuf>,
    ) -> Result<QmlObject> {
        #[cfg(feature = "qml-parser")]
        {
            self.load_source_with_parser(source, base_dir, source_file)
        }
        #[cfg(not(feature = "qml-parser"))]
        {
            let _ = (source, base_dir, source_file);
            Err(Error::runtime(
                "QML source parsing is disabled in this build; use load_precompiled()",
            ))
        }
    }

    #[cfg(feature = "qml-parser")]
    fn load_source_with_parser(
        &mut self,
        source: &str,
        base_dir: PathBuf,
        source_file: Option<PathBuf>,
    ) -> Result<QmlObject> {
        let document = parser::parse_document(source)?;
        for import in &document.imports {
            if import.is_file {
                if !is_js_script_import(import) {
                    self.add_import_path(base_dir.join(&import.uri));
                }
            } else if !builtins::accepts_module(&import.uri) && !self.unknown_type_placeholders {
                return Err(Error::runtime(format!(
                    "unsupported module import '{}'",
                    import.uri
                )));
            }
        }
        self.add_import_path(base_dir.clone());
        self.reset_for_load(base_dir.clone(), source_file);
        if let Some(file) = self.source_file.clone() {
            self.hot_reload.track_source(&file);
        }

        let component = ComponentInstance::new(base_dir.clone(), self.source_file.clone(), None);
        self.install_js_imports(&document.imports, &base_dir, &component)?;
        let extra = ExtraScope::new(IndexMap::new());
        let root = self.create_object(&document.root, &component, extra, None)?;
        self.root = Some(root.clone());
        self.initialize_tree(&root)?;
        self.commit_hot_reload();
        Ok(root)
    }

    fn reset_for_load(&mut self, base_dir: PathBuf, source_file: Option<PathBuf>) {
        self.hot_reload.begin_load();
        if let Some(root) = self.root.take() {
            self.state.borrow_mut().remove_subtree(&root);
        }
        {
            // Keep the state handle: the native functions installed in Boa's
            // global object capture it.  Rust context values and external
            // objects therefore survive reloading a QML component.
            let mut state = self.state.borrow_mut();
            state.nodes.clear();
            state.dirty_bindings.clear();
            state.dirty_set.clear();
            state.reverse_dependencies.clear();
            state.pending_signals.clear();
            state.pending_dynamic.clear();
            state.custom_dirty.clear();
            state.timer_commands.clear();
            state.webview_commands.clear();
            state.js_callbacks.clear();
            state.suppress_webview_commands = false;
            state.compiled_js.clear();
            state.dirty_views.clear();
            state.all_views_dirty = false;
            state.scope_cache.clear();
            state.bridge_cache.clear();
            state.group_bridge_cache.clear();
            state.external_bridge_cache.clear();
            state.nested_externals.clear();
            state.function_cache.clear();
            state.signal_cache.clear();
            state.property_js_cache.clear();
            state.tracking = None;
            state.quit_requested = false;
            state.suppress_animation = false;
            state.bump_revision();
        }
        #[cfg(feature = "renderer")]
        {
            self.scene_cache = None;
        }

        self.base_dir = base_dir.clone();
        self.source_file = source_file;
        self.component_cache.clear();
        self.embedded_components.clear();
        self.precompiled = None;
        self.js_module_cache.clear();
        self.js_bundle_loaded = false;
        self.js_module_loader.set_root(base_dir);
        self.js_module_loader.clear();
        self.timer_elapsed.clear();
        self.timer_started.clear();
        self.when_owner_cache = None;
        self.when_owner_count = 0;
        self.animation_states.clear();
        self.animation_from.clear();
        self.property_tweens.clear();
        self.active_states.clear();
        self.state_restores.clear();
        self.state_owned.clear();
        self.when_states.clear();
        self.animation_bindings.clear();
        self.state.borrow_mut().selection_anchors.clear();
        self.text_drag = None;
        #[cfg(feature = "renderer")]
        {
            self.pointer_target = None;
            self.flick_drag = None;
        }
        self.frame_counters.clear();
        #[cfg(feature = "webview")]
        {
            self.webview_runtime = None;
            self.webview_images.clear();
            self.webview_failed = false;
            self.webview_pointer = None;
        }
    }

    /// Loads a QML project precompiled by `qmlproject native-precompiled`.
    ///
    /// The embedded data already contains the parsed QML declarations and
    /// JavaScript module sources, so no QML files are read or parsed at
    /// runtime.  Components that were unreachable from the entry document at
    /// build time are absent from the data entirely.
    pub fn load_precompiled(&mut self, data: &[u8]) -> Result<QmlObject> {
        let project = crate::precompile::decode_precompiled(data)?;
        let entry_path = crate::precompile::normalize_path(&project.entry);
        let base_dir = entry_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        self.reset_for_load(base_dir.clone(), Some(entry_path.clone()));
        let mut components = HashMap::new();
        let mut embedded = HashMap::new();
        let mut resolutions_by_source = HashMap::new();
        let mut resolutions_by_dir = HashMap::new();
        for component in project.components {
            let path = crate::precompile::normalize_path(&component.path);
            let file = Rc::new(ComponentFile {
                decl: Rc::new(component.document.root),
                imports: component.document.imports,
            });
            let directory = path.parent().map(Path::to_path_buf).unwrap_or_default();
            for (type_name, target) in component.resolved {
                let target = crate::precompile::normalize_path(&target);
                resolutions_by_source.insert((path.clone(), type_name.clone()), target.clone());
                resolutions_by_dir.insert((directory.clone(), type_name), target);
            }
            if let Some(name) = component.embedded_name {
                embedded.insert(name, file.clone());
            }
            components.insert(path, file);
        }
        let runtime = Rc::new(PrecompiledRuntime {
            components,
            embedded,
            resolutions_by_source,
            resolutions_by_dir,
        });
        let root_file = runtime
            .components
            .get(&entry_path)
            .cloned()
            .ok_or_else(|| Error::runtime("precompiled project is missing its entry component"))?;
        self.precompiled = Some(runtime);
        if let Some(bundle) = project.js_bundle {
            self.js_module_loader
                .set_bundle(bundle.source, bundle.modules);
        }
        let component = ComponentInstance::new(base_dir.clone(), Some(entry_path), None);
        self.install_js_imports(&root_file.imports, &base_dir, &component)?;
        let extra = ExtraScope::new(IndexMap::new());
        let root = self.create_object(&root_file.decl, &component, extra, None)?;
        self.root = Some(root.clone());
        self.initialize_tree(&root)?;
        Ok(root)
    }

    fn create_object(
        &mut self,
        decl: &ObjectDecl,
        component: &Rc<ComponentInstance>,
        extra: Rc<ExtraScope>,
        parent: Option<&QmlObject>,
    ) -> Result<QmlObject> {
        let type_name = decl.type_name.clone();
        let builtin = builtins::is_builtin(&type_name);
        let custom_defaults = if builtin {
            None
        } else {
            self.custom_components
                .get(&type_name)
                .map(|component| component.defaults().clone())
        };
        // Application-provided components take precedence over the embedded
        // QtQuick.Controls fallbacks so apps can define their own `Button`,
        // `ToolButton`, and similar components.
        if !builtin && custom_defaults.is_none() {
            if let Some((file_decl, path)) = self.resolve_component_type(&type_name, component)? {
                let file_component = ComponentInstance::new(
                    path.parent().unwrap_or(Path::new(".")).to_path_buf(),
                    Some(path.clone()),
                    Some(component.clone()),
                );
                self.install_js_imports(
                    &file_decl.imports,
                    path.parent().unwrap_or(Path::new(".")),
                    &file_component,
                )?;
                let object =
                    self.create_object(&file_decl.decl, &file_component, extra.clone(), parent)?;
                self.apply_instance_declaration(decl, &object, component, extra)?;
                return Ok(object);
            }
        }
        if let Some((file_decl, embedded_path)) = self.resolve_embedded_type(&type_name)? {
            let file_component = ComponentInstance::new(
                component.base_dir.clone(),
                Some(embedded_path),
                Some(component.clone()),
            );
            self.install_js_imports(&file_decl.imports, &component.base_dir, &file_component)?;
            let object =
                self.create_object(&file_decl.decl, &file_component, extra.clone(), parent)?;
            self.apply_instance_declaration(decl, &object, component, extra)?;
            return Ok(object);
        }
        if !builtin && custom_defaults.is_none() && !self.unknown_type_placeholders {
            return Err(Error::UnknownType(type_name));
        }

        let qml_model =
            (type_name == "ListModel").then(|| Rc::new(RefCell::new(QmlListModel::default())));
        let is_custom = custom_defaults.is_some();
        let is_placeholder = !builtin && !is_custom;
        let mut properties = if is_placeholder {
            let mut properties = builtins::default_properties("Rectangle");
            for (name, value) in [
                ("width", 120.0),
                ("height", 32.0),
                ("implicitWidth", 120.0),
                ("implicitHeight", 32.0),
            ] {
                properties.insert(
                    name.into(),
                    PropertySlot::new(Value::Number(value), PropertyKind::Real),
                );
            }
            properties
        } else if is_custom {
            builtins::item_default_properties()
        } else {
            builtins::default_properties(&type_name)
        };
        if let Some(defaults) = &custom_defaults {
            for (name, value) in defaults {
                properties.insert(
                    name.clone(),
                    PropertySlot::new(value.clone(), builtins::kind_for_value(value)),
                );
            }
        }
        if !is_placeholder && !is_custom {
            self.apply_theme_defaults(&type_name, &mut properties);
        }

        let id = self.state.borrow_mut().allocate_node_id();
        let mut data = ObjectData {
            id,
            qml_id: None,
            type_name: type_name.clone(),
            source_line: decl.line,
            instantiation_site: None,
            properties,
            declared_properties: Vec::new(),
            bindings: HashMap::new(),
            handlers: HashMap::new(),
            declared_signals: IndexMap::new(),
            functions: IndexMap::new(),
            children: Vec::new(),
            parent: parent.map(|parent| Rc::downgrade(&parent.inner)),
            component: component.clone(),
            extra_scope: extra.clone(),
            qml_model,
            component_template: None,

            default_property: None,
            pending_assignments: Vec::new(),
            generated_children: Vec::new(),
            model_node: None,
            custom_component: is_custom.then(|| type_name.clone()),
            placeholder: is_placeholder,
        };

        for (name, parameters) in builtins::builtin_signals(&type_name) {
            data.declared_signals.insert(
                (*name).to_string(),
                parameters.iter().map(|name| (*name).to_string()).collect(),
            );
        }

        // Property declarations before assignments, matching QML's shadowing
        // rules for custom properties.
        for declaration in &decl.properties {
            self.apply_property_declaration(&mut data, declaration);
        }
        for signal in &decl.signals {
            data.declared_signals
                .insert(signal.name.clone(), signal.parameters.clone());
        }
        for function in &decl.functions {
            data.functions.insert(
                function.name.clone(),
                QmlFunction {
                    parameters: function.parameters.clone(),
                    body: function.body.clone(),
                },
            );
        }

        if type_name == "ListElement" {
            // ListElement roles are dynamic.  Every assignment defines a role.
            for assignment in &decl.assignments {
                if assignment.name != "id" && handler_signal_name(&assignment.name).is_none() {
                    data.properties
                        .entry(assignment.name.clone())
                        .or_insert_with(|| PropertySlot::new(Value::Undefined, PropertyKind::Var));
                }
            }
        }

        if is_custom || is_placeholder {
            // Custom component and placeholder properties are dynamic: every
            // assignment names a property declared by the factory or unknown
            // component, and must evaluate instead of failing the load.
            for assignment in &decl.assignments {
                if assignment.name != "id" && handler_signal_name(&assignment.name).is_none() {
                    data.properties
                        .entry(assignment.name.clone())
                        .or_insert_with(|| PropertySlot::new(Value::Undefined, PropertyKind::Var));
                }
            }
        }

        if type_name == "PropertyChanges" {
            // PropertyChanges assignments name the target properties, so they
            // are dynamic in the same way as ListElement roles.
            for assignment in &decl.assignments {
                if assignment.name != "id"
                    && !is_property_change_reserved(&assignment.name)
                    && handler_signal_name(&assignment.name).is_none()
                {
                    data.properties
                        .entry(assignment.name.clone())
                        .or_insert_with(|| PropertySlot::new(Value::Undefined, PropertyKind::Var));
                }
            }
        }

        // Extract the ID before children are created so references from those
        // children resolve during evaluation.
        if let Some(assignment) = decl.assignment("id") {
            if let ValueExpr::Binding(source) = &assignment.value {
                let candidate = source.trim();
                if is_identifier(candidate) {
                    data.qml_id = Some(candidate.to_string());
                }
            }
        }

        let object = QmlObject::new(Rc::new(RefCell::new(data)));
        if let Some(parent) = parent {
            parent.inner.borrow_mut().children.push(object.clone());
        }
        self.state.borrow_mut().nodes.insert(id, object.clone());
        if is_custom {
            self.state.borrow_mut().mark_custom_dirty(id);
        }

        let qml_id = object.data().qml_id.clone();
        if let Some(qml_id) = qml_id {
            component.register_id(qml_id, &object);
        }

        if type_name == "Component" {
            if let Some(child) = decl.children.first() {
                let template = Component::new(
                    child.clone(),
                    Some(component.clone()),
                    component.base_dir.clone(),
                    child.type_name.clone(),
                );
                object.inner.borrow_mut().component_template = Some(template);
            }
        }

        for assignment in &decl.assignments {
            if assignment.name == "id" {
                continue;
            }
            if let Some(signal) = handler_signal_name(&assignment.name) {
                let parameters = decl
                    .signals
                    .iter()
                    .find(|signal_decl| {
                        signal_name(&signal_decl.name) == signal || signal_decl.name == signal
                    })
                    .map(|s| s.parameters.clone())
                    .unwrap_or_default();
                let source = match &assignment.value {
                    ValueExpr::Binding(source) => source.clone(),
                    _ => {
                        return Err(Error::runtime(format!(
                            "signal handler '{}' must be JavaScript",
                            assignment.name
                        )))
                    }
                };
                object
                    .inner
                    .borrow_mut()
                    .handlers
                    .entry(signal)
                    .or_default()
                    .push(Handler {
                        source,
                        line: assignment.line,
                        parameters,
                        signal: assignment.name.clone(),
                        scope_node: None,
                        scope_component: None,
                    });
                continue;
            }

            if let ValueExpr::Object(nested) = &assignment.value {
                let wants_component =
                    matches!(assignment.name.as_str(), "delegate" | "sourceComponent")
                        || decl
                            .properties
                            .iter()
                            .find(|p| p.name == assignment.name)
                            .is_some_and(|p| p.type_name == "Component")
                        || nested.type_name == "Component";

                if wants_component {
                    let child_decl = if nested.type_name == "Component" {
                        nested.children.first().cloned()
                    } else {
                        Some((**nested).clone())
                    };
                    if let Some(child_decl) = child_decl {
                        let template = Component::new(
                            child_decl,
                            Some(component.clone()),
                            component.base_dir.clone(),
                            nested.type_name.clone(),
                        );
                        let slot = PropertySlot::new(Value::Component(template), PropertyKind::Var);
                        object
                            .inner
                            .borrow_mut()
                            .properties
                            .insert(assignment.name.clone(), slot);
                    }
                    continue;
                }

                let child = self.create_object(nested, component, extra.clone(), Some(&object))?;
                let kind = object
                    .inner
                    .borrow()
                    .kind(&assignment.name)
                    .unwrap_or(PropertyKind::Var);
                object.inner.borrow_mut().properties.insert(
                    assignment.name.clone(),
                    PropertySlot::new(Value::Object(child), kind),
                );
                continue;
            }

            object
                .inner
                .borrow_mut()
                .pending_assignments
                .push(PendingAssignment {
                    assignment: assignment.clone(),
                    scope_node: None,
                    scope_component: None,
                });
        }

        if type_name != "Component" {
            for child_decl in &decl.children {
                if type_name == "ListModel" && child_decl.type_name != "ListElement" {
                    // Non-ListElement children have no meaning inside ListModel.
                    continue;
                }
                let child =
                    self.create_object(child_decl, component, extra.clone(), Some(&object))?;
                if type_name == "ListModel" {
                    child.inner.borrow_mut().model_node = Some(object.clone());
                }
            }
        }

        Ok(object)
    }

    fn apply_instance_declaration(
        &mut self,
        decl: &ObjectDecl,
        object: &QmlObject,
        component: &Rc<ComponentInstance>,
        extra: Rc<ExtraScope>,
    ) -> Result<()> {
        object.inner.borrow_mut().instantiation_site = Some(InstantiationSite {
            source_file: component.source_file.clone(),
            source_line: decl.line,
            type_name: decl.type_name.clone(),
        });
        if let Some(assignment) = decl.assignment("id") {
            if let ValueExpr::Binding(source) = &assignment.value {
                let candidate = source.trim();
                if is_identifier(candidate) {
                    object.inner.borrow_mut().qml_id = Some(candidate.to_string());
                    component.register_id(candidate, object);
                    // Existing scope objects in this component may not know about
                    // the new id yet; object bridges remain valid.
                    self.state.borrow_mut().scope_cache.clear();
                }
            }
        }
        let instance_scope = Some(object.node_id());
        for assignment in &decl.assignments {
            if assignment.name == "id" {
                continue;
            }
            if let Some(signal) = handler_signal_name(&assignment.name) {
                let parameters = {
                    let data = object.data();
                    data.declared_signals
                        .get(&signal_name(&signal))
                        .or_else(|| data.declared_signals.get(&signal))
                        .cloned()
                        .unwrap_or_default()
                };
                let source = match &assignment.value {
                    ValueExpr::Binding(source) => source.clone(),
                    _ => {
                        return Err(Error::runtime(format!(
                            "signal handler '{}' must be JavaScript",
                            assignment.name
                        )))
                    }
                };
                object
                    .inner
                    .borrow_mut()
                    .handlers
                    .entry(signal)
                    .or_default()
                    .push(Handler {
                        source,
                        line: assignment.line,
                        parameters,
                        signal: assignment.name.clone(),
                        scope_node: instance_scope,
                        scope_component: Some(component.clone()),
                    });
                continue;
            }
            if let ValueExpr::Object(nested) = &assignment.value {
                let wants_component =
                    matches!(assignment.name.as_str(), "delegate" | "sourceComponent")
                        || nested.type_name == "Component";
                if wants_component {
                    let child_decl = if nested.type_name == "Component" {
                        nested.children.first().cloned()
                    } else {
                        Some((**nested).clone())
                    };
                    if let Some(child_decl) = child_decl {
                        let template = Component::new(
                            child_decl,
                            Some(component.clone()),
                            component.base_dir.clone(),
                            nested.type_name.clone(),
                        );
                        object.inner.borrow_mut().properties.insert(
                            assignment.name.clone(),
                            PropertySlot::new(Value::Component(template), PropertyKind::Var),
                        );
                    }
                    continue;
                }
                let child = self.create_object(nested, component, extra.clone(), Some(object))?;
                let kind = object
                    .data()
                    .kind(&assignment.name)
                    .unwrap_or(PropertyKind::Var);
                object.inner.borrow_mut().properties.insert(
                    assignment.name.clone(),
                    PropertySlot::new(Value::Object(child), kind),
                );
                continue;
            }
            object
                .inner
                .borrow_mut()
                .pending_assignments
                .push(PendingAssignment {
                    assignment: assignment.clone(),
                    scope_node: instance_scope,
                    scope_component: Some(component.clone()),
                });
        }
        for child_decl in &decl.children {
            self.create_object(child_decl, component, extra.clone(), Some(object))?;
        }
        Ok(())
    }

    fn apply_property_declaration(&self, data: &mut ObjectData, declaration: &PropertyDeclaration) {
        let value = declaration
            .default
            .as_ref()
            .and_then(|default| match default {
                ValueExpr::Binding(source) => parse_simple_literal(source),
                _ => None,
            })
            .unwrap_or_else(|| builtins::default_value(declaration.kind));
        let mut slot = PropertySlot::new(value, declaration.kind);
        slot.readonly = declaration.readonly;
        slot.required = declaration.required;
        data.properties.insert(declaration.name.clone(), slot);
        data.declared_properties.push(DeclaredProperty {
            name: declaration.name.clone(),
            type_name: declaration.type_name.clone(),
            kind: declaration.kind,
            default: declaration
                .default
                .as_ref()
                .and_then(|default| match default {
                    ValueExpr::Binding(source) => Some(source.trim().to_string()),
                    _ => None,
                }),
            readonly: declaration.readonly,
            required: declaration.required,
            line: declaration.line,
        });
        if declaration.is_default {
            data.default_property = Some(declaration.name.clone());
        }
        if let Some(default) = &declaration.default {
            data.pending_assignments.push(PendingAssignment {
                assignment: Assignment {
                    name: declaration.name.clone(),
                    value: default.clone(),
                    line: declaration.line,
                },
                scope_node: None,
                scope_component: None,
            });
        }
    }

    fn install_js_imports(
        &mut self,
        imports: &[parser::Import],
        base_dir: &Path,
        component: &Rc<ComponentInstance>,
    ) -> Result<()> {
        for import in imports {
            if !is_js_script_import(import) {
                continue;
            }
            let path = base_dir.join(&import.uri);
            self.hot_reload.track_source(&path);
            let module = self.load_js_module(&path)?;
            component.add_js_import(import.qualifier.clone(), module);
        }
        Ok(())
    }

    fn load_bundled_js_modules(&mut self) -> Result<()> {
        if self.js_bundle_loaded {
            return Ok(());
        }
        let Some(bundle) = self.js_module_loader.bundle() else {
            return Ok(());
        };
        let modules = js::eval_bundled_modules(&mut self.context, &bundle.source)?;
        if modules.len() != bundle.modules.len() {
            return Err(Error::JavaScript(format!(
                "bundled JavaScript module count mismatch: expected {}, got {}",
                bundle.modules.len(),
                modules.len()
            )));
        }
        for (path, module) in bundle.modules.iter().zip(modules) {
            self.js_module_cache
                .insert(crate::precompile::normalize_path(path), module);
        }
        self.js_bundle_loaded = true;
        Ok(())
    }

    fn load_js_module(&mut self, path: &Path) -> Result<JsObject> {
        let key = crate::precompile::normalize_path(
            &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()),
        );
        if let Some(module) = self.js_module_cache.get(&key) {
            return Ok(module.clone());
        }
        if self.js_module_loader.bundle().is_some() {
            self.load_bundled_js_modules()?;
            return self.js_module_cache.get(&key).cloned().ok_or_else(|| {
                Error::JavaScript(format!(
                    "precompiled JavaScript module `{}` is unavailable",
                    key.display()
                ))
            });
        }
        self.hot_reload.track_source(path);
        let module = match self.js_import_mode {
            js::JsImportMode::Esm => {
                js::eval_esm_module(&mut self.context, &self.js_module_loader, &key)?
            }
            js::JsImportMode::QtStyle => {
                let source = self
                    .read_source_file(path)
                    .map_err(|error| Error::io(path, error))?;
                js::eval_script_module(&mut self.context, &source, &key)?
            }
        };
        for module_path in self.js_module_loader.paths() {
            self.hot_reload.track_source(&module_path);
        }
        self.js_module_cache.insert(key, module.clone());
        Ok(module)
    }

    /// Resolve runtime-provided components such as `FileDialog` and the
    /// embedded Qt Quick Controls subset.
    ///
    /// These are compiled into the qmlrs binary so applications can use the
    /// type without shipping (or importing) an extra QML file.
    fn resolve_embedded_type(
        &mut self,
        type_name: &str,
    ) -> Result<Option<(Rc<ComponentFile>, PathBuf)>> {
        if let Some(precompiled) = &self.precompiled {
            return Ok(precompiled.embedded.get(type_name).cloned().map(|file| {
                (
                    file,
                    PathBuf::from("<qmlrs>").join(format!("{type_name}.qml")),
                )
            }));
        }
        #[cfg(feature = "file-dialog")]
        if type_name == "FileDialog" {
            let key = "FileDialog";
            if let Some(file) = self.embedded_components.get(key) {
                return Ok(Some((
                    file.clone(),
                    PathBuf::from("<qmlrs>/FileDialog.qml"),
                )));
            }
            let document = parser::parse_document(include_str!("qml/FileDialog.qml"))?;
            let file = Rc::new(ComponentFile {
                decl: Rc::new(document.root),
                imports: document.imports,
            });
            self.embedded_components
                .insert(key.to_string(), file.clone());
            return Ok(Some((file, PathBuf::from("<qmlrs>/FileDialog.qml"))));
        }
        #[cfg(feature = "qml-parser")]
        if let Some(source) = crate::embedded::controls_source(type_name) {
            if let Some(file) = self.embedded_components.get(type_name) {
                return Ok(Some((
                    file.clone(),
                    crate::embedded::controls_path(type_name),
                )));
            }
            let document = parser::parse_document(source)?;
            let file = Rc::new(ComponentFile {
                decl: Rc::new(document.root),
                imports: document.imports,
            });
            self.embedded_components
                .insert(type_name.to_string(), file.clone());
            return Ok(Some((file, crate::embedded::controls_path(type_name))));
        }
        let _ = type_name;
        Ok(None)
    }

    fn apply_theme_defaults(&self, type_name: &str, properties: &mut crate::object::PropertyMap) {
        let palette = &self.theme.palette;
        match type_name {
            "SystemPalette" => {
                for role in crate::theme::PALETTE_ROLES {
                    if let Some(value) = palette.role(role) {
                        properties.insert(
                            (*role).to_string(),
                            PropertySlot::new(Value::Color(value), PropertyKind::Color),
                        );
                    }
                }
            }
            "Control" => {
                for role in crate::theme::PALETTE_ROLES {
                    if let Some(value) = palette.role(role) {
                        properties.insert(
                            format!("palette.{role}"),
                            PropertySlot::new(Value::Color(value), PropertyKind::Color),
                        );
                    }
                }
                self.apply_theme_font_defaults(properties);
            }
            "Text" | "TextInput" | "TextEdit" => {
                self.apply_theme_font_defaults(properties);
            }
            _ => {}
        }
    }

    fn apply_theme_font_defaults(&self, properties: &mut crate::object::PropertyMap) {
        if properties.contains_key("font.family") {
            properties.insert(
                "font.family".into(),
                PropertySlot::new(
                    Value::String(self.theme.font.family.clone()),
                    PropertyKind::String,
                ),
            );
        }
        if properties.contains_key("font.pixelSize") {
            properties.insert(
                "font.pixelSize".into(),
                PropertySlot::new(
                    Value::Number(self.theme.font.pixel_size as f64),
                    PropertyKind::Real,
                ),
            );
        }
    }

    fn resolve_component_type(
        &mut self,
        type_name: &str,
        component: &Rc<ComponentInstance>,
    ) -> Result<Option<(Rc<ComponentFile>, PathBuf)>> {
        if let Some(precompiled) = self.precompiled.clone() {
            let mut target = component.source_file.as_ref().and_then(|source| {
                let source = crate::precompile::normalize_path(source);
                precompiled
                    .resolutions_by_source
                    .get(&(source, type_name.to_string()))
                    .cloned()
            });
            if target.is_none() {
                let base_dir = crate::precompile::normalize_path(&component.base_dir);
                target = precompiled
                    .resolutions_by_dir
                    .get(&(base_dir, type_name.to_string()))
                    .cloned();
            }
            return Ok(target.and_then(|path| {
                precompiled
                    .components
                    .get(&path)
                    .cloned()
                    .map(|file| (file, path))
            }));
        }
        #[cfg(feature = "qml-parser")]
        {
            let base_dir = &component.base_dir;
            let relative = type_name.replace('.', "/") + ".qml";
            let mut candidates = Vec::new();
            candidates.push(base_dir.join(&relative));
            for path in &self.search_paths {
                candidates.push(path.join(&relative));
            }
            for candidate in candidates {
                if !self.source_available(&candidate) {
                    continue;
                }
                self.hot_reload.track_source(&candidate);
                if let Some(file) = self.component_cache.get(&candidate) {
                    return Ok(Some((file.clone(), candidate)));
                }
                let source = self
                    .read_source_file(&candidate)
                    .map_err(|e| Error::io(&candidate, e))?;
                let document = parser::parse_document(&source)?;
                let file = Rc::new(ComponentFile {
                    decl: Rc::new(document.root),
                    imports: document.imports,
                });
                self.component_cache.insert(candidate.clone(), file.clone());
                return Ok(Some((file, candidate)));
            }
            Ok(None)
        }
        #[cfg(not(feature = "qml-parser"))]
        {
            let _ = (type_name, component);
            Ok(None)
        }
    }

    fn initialize_tree(&mut self, root: &QmlObject) -> Result<()> {
        self.initializing_tree = true;
        self.state.borrow_mut().suppress_animation = true;
        let result = (|| {
            let nodes = collect_subtree(root);
            for node in &nodes {
                self.install_pending_assignments(node)?;
            }
            self.flush()?;
            self.rebuild_list_models();
            self.state.borrow_mut().all_views_dirty = true;
            self.flush()?;
            self.queue_completed(root);
            self.flush()
        })();
        self.state.borrow_mut().suppress_animation = false;
        self.initializing_tree = false;
        result
    }

    fn queue_completed(&mut self, root: &QmlObject) {
        for node in collect_subtree(root) {
            let has_completed = node.data().handlers.contains_key("completed");
            if has_completed {
                self.state
                    .borrow_mut()
                    .queue_signal(node.node_id(), "completed", Vec::new());
            }
        }
    }

    fn install_pending_assignments(&mut self, node: &QmlObject) -> Result<()> {
        let assignments = std::mem::take(&mut node.inner.borrow_mut().pending_assignments);
        for pending in assignments {
            let assignment = pending.assignment;
            let binding_scope = pending.scope_node;
            let binding_component = pending.scope_component;
            if node.type_name() == "StateChangeScript"
                && (assignment.name == "script" || assignment.name == "source")
            {
                // `script` and `source` contain code, not expressions to bind.
                // Keep the raw text so it can be evaluated when the state is
                // entered rather than during tree initialization.
                if let ValueExpr::Binding(source) = &assignment.value {
                    node.inner.borrow_mut().properties.insert(
                        assignment.name.clone(),
                        PropertySlot::new(Value::String(source.clone()), PropertyKind::Var),
                    );
                }
                continue;
            }
            if let ValueExpr::Binding(source) = &assignment.value {
                if source.trim().is_empty() {
                    continue;
                }
                let mut data = node.inner.borrow_mut();
                data.bindings.insert(
                    assignment.name.clone(),
                    crate::object::Binding {
                        source: source.clone(),
                        line: assignment.line,
                        dependencies: Vec::new(),
                        evaluating: false,
                        scope_node: binding_scope,
                        scope_component: binding_component.clone(),
                        state_owner: None,
                    },
                );
                drop(data);
                self.state
                    .borrow_mut()
                    .mark_dirty(node.node_id(), assignment.name);
            } else if let ValueExpr::Array(items) = &assignment.value {
                if items
                    .iter()
                    .all(|item| matches!(item, ValueExpr::Binding(_)))
                {
                    let mut source = String::from("[");
                    for (index, item) in items.iter().enumerate() {
                        if index > 0 {
                            source.push(',');
                        }
                        if let ValueExpr::Binding(item) = item {
                            source.push_str(item);
                        }
                    }
                    source.push(']');
                    node.inner.borrow_mut().bindings.insert(
                        assignment.name.clone(),
                        crate::object::Binding {
                            source,
                            line: assignment.line,
                            dependencies: Vec::new(),
                            evaluating: false,
                            scope_node: binding_scope,
                            scope_component: binding_component.clone(),
                            state_owner: None,
                        },
                    );
                    self.state
                        .borrow_mut()
                        .mark_dirty(node.node_id(), assignment.name);
                } else {
                    let mut values = Vec::new();
                    for item in items {
                        match item {
                            ValueExpr::Binding(source) => {
                                let scope_node = binding_scope
                                    .and_then(|scope| self.state.borrow().node(scope))
                                    .unwrap_or_else(|| node.clone());
                                let value = self.evaluate_expression_with_component(
                                    &scope_node,
                                    binding_component.as_ref(),
                                    source,
                                    &[],
                                )?;
                                values.push(value);
                            }
                            ValueExpr::Object(decl) => {
                                let (component, extra) = {
                                    let data = node.inner.borrow();
                                    (data.component.clone(), data.extra_scope.clone())
                                };
                                let child =
                                    self.create_object(decl, &component, extra, Some(node))?;
                                self.initialize_generated(&child)?;
                                values.push(Value::Object(child));
                            }
                            ValueExpr::Array(_) => {}
                        }
                    }
                    node.inner.borrow_mut().properties.insert(
                        assignment.name.clone(),
                        PropertySlot::new(Value::List(values), PropertyKind::List),
                    );
                }
            }
        }
        Ok(())
    }

    fn initialize_generated(&mut self, root: &QmlObject) -> Result<()> {
        for node in collect_subtree(root) {
            self.install_pending_assignments(&node)?;
        }
        Ok(())
    }

    /// Rebuilds the declarative subtree of an application-defined component.
    fn rebuild_custom_component(&mut self, node: &QmlObject) -> Result<()> {
        let Some(name) = node.data().custom_component.clone() else {
            return Ok(());
        };
        let properties: IndexMap<String, Value> = {
            let data = node.data();
            data.properties
                .iter()
                .map(|(name, slot)| (name.clone(), slot.value.clone()))
                .collect()
        };
        let Some(component) = self.custom_components.get_mut(&name) else {
            return Err(Error::runtime(format!(
                "custom component '{name}' is no longer registered"
            )));
        };
        let built = component.instantiate(&properties)?;

        let previous = node.data().generated_children.clone();
        for child in &previous {
            self.state.borrow_mut().remove_subtree(child);
        }
        node.inner.borrow_mut().generated_children.clear();

        let (instance, extra) = {
            let data = node.data();
            (data.component.clone(), data.extra_scope.clone())
        };
        let declaration = custom_node_declaration(&built)?;
        let child = self.create_object(&declaration, &instance, extra, Some(node))?;
        self.apply_custom_literals(&child, &built)?;
        self.initialize_generated(&child)?;
        node.inner.borrow_mut().generated_children.push(child);
        self.state.borrow_mut().bump_revision();
        Ok(())
    }

    /// Writes literal values directly instead of routing them through Boa.
    /// Custom component trees are rebuilt on every tracked property change, so
    /// avoiding a JavaScript parse per node keeps typing responsive.
    fn apply_custom_literals(&mut self, object: &QmlObject, node: &CustomNode) -> Result<()> {
        for (name, value) in node.properties() {
            if matches!(value, Value::Undefined) {
                continue;
            }
            self.state.borrow_mut().set_property_value(
                object,
                name,
                value.clone(),
                false,
                false,
            )?;
        }
        let children = object.children();
        for (child, node) in children.iter().zip(node.children()) {
            self.apply_custom_literals(child, node)?;
        }
        Ok(())
    }

    fn rebuild_list_models(&mut self) {
        let list_models: Vec<_> = self
            .state
            .borrow()
            .nodes
            .values()
            .filter(|node| node.type_name() == "ListModel")
            .cloned()
            .collect();
        for model_node in list_models {
            let children = model_node.children();
            let mut rows = Vec::new();
            for child in children {
                if child.type_name() != "ListElement" {
                    continue;
                }
                let data = child.data();
                let mut row = IndexMap::new();
                for (name, slot) in &data.properties {
                    row.insert(name.clone(), slot.value.clone());
                }
                rows.push(row);
            }
            let qml_model = model_node
                .data()
                .qml_model
                .clone()
                .expect("ListModel has model storage");
            let count = rows.len();
            qml_model.borrow_mut().rows = rows;
            if let Err(error) = self.state.borrow_mut().set_property_value(
                &model_node,
                "count",
                Value::Number(count as f64),
                true,
                true,
            ) {
                self.status_message = Some(error.to_string());
            }
        }
    }

    pub(crate) fn flush(&mut self) -> Result<()> {
        let mut iterations = 0usize;
        loop {
            iterations += 1;
            if iterations > 100_000 {
                return Err(Error::runtime(
                    "binding evaluation did not converge (possible binding loop)",
                ));
            }

            let dirty = self.state.borrow_mut().pop_dirty();
            if let Some((node, property)) = dirty {
                self.evaluate_binding(node, &property)?;
                continue;
            }

            let dynamic = self.state.borrow_mut().pop_dynamic();
            if let Some(event) = dynamic {
                self.handle_dynamic_event(event)?;
                continue;
            }

            let signal = self.state.borrow_mut().pending_signals.pop_front();
            if let Some(signal) = signal {
                self.dispatch_signal(signal)?;
                continue;
            }

            let refresh = {
                let mut state = self.state.borrow_mut();
                if state.all_views_dirty {
                    state.all_views_dirty = false;
                    Some(true)
                } else if state.dirty_views.is_empty() {
                    None
                } else {
                    Some(false)
                }
            };
            if let Some(all) = refresh {
                self.refresh_views(all)?;
                continue;
            }

            if self.update_when_states()? {
                continue;
            }

            let custom = self.state.borrow_mut().pop_custom_dirty();
            if let Some(id) = custom {
                let node = self.state.borrow().node(id);
                if let Some(node) = node {
                    self.rebuild_custom_component(&node)?;
                }
                continue;
            }

            break;
        }
        Ok(())
    }

    fn update_when_states(&mut self) -> Result<bool> {
        let node_count = self.state.borrow().nodes.len();
        let needs_refresh = self.when_owner_cache.is_none()
            || self.when_owner_count != node_count
            || self.state.borrow().when_cache_dirty;
        if needs_refresh {
            let owners = {
                let state = self.state.borrow();
                state
                    .nodes
                    .values()
                    .filter_map(|node| {
                        let data = node.data();
                        let Value::List(items) = data.property("states")? else {
                            return None;
                        };
                        let mut conditions = Vec::new();
                        for item in items {
                            let Some(candidate) = item.as_object() else {
                                continue;
                            };
                            if candidate.data().type_name != "State" {
                                continue;
                            }
                            let name = candidate
                                .data()
                                .property("name")
                                .map(Value::display_string)
                                .unwrap_or_default();
                            conditions.push((candidate.clone(), name));
                        }
                        (!conditions.is_empty()).then(|| (node.clone(), conditions))
                    })
                    .collect()
            };
            self.when_owner_cache = Some(owners);
            self.when_owner_count = node_count;
            self.state.borrow_mut().when_cache_dirty = false;
        }
        let Some(owners) = self.when_owner_cache.clone() else {
            return Ok(false);
        };
        if owners.is_empty() {
            return Ok(false);
        }

        let mut changed = false;
        for (owner, conditions) in owners {
            let desired = conditions
                .iter()
                .find(|(candidate, _)| {
                    candidate
                        .data()
                        .property("when")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                })
                .map(|(_, name)| name.clone());
            let previous = self.when_states.get(&owner.node_id()).cloned();
            if previous == Some(desired.clone()) {
                continue;
            }
            if let Some(name) = desired.clone() {
                let current = owner
                    .data()
                    .property("state")
                    .map(Value::display_string)
                    .unwrap_or_default();
                if current != name {
                    self.state.borrow_mut().set_property_value(
                        &owner,
                        "state",
                        Value::String(name.clone()),
                        false,
                        true,
                    )?;
                    changed = true;
                }
                self.when_states.insert(owner.node_id(), Some(name));
            } else {
                let current = owner
                    .data()
                    .property("state")
                    .map(Value::display_string)
                    .unwrap_or_default();
                let reset = previous.flatten().is_some_and(|name| current == name);
                if reset {
                    self.state.borrow_mut().set_property_value(
                        &owner,
                        "state",
                        Value::String(String::new()),
                        false,
                        true,
                    )?;
                    changed = true;
                }
                self.when_states.insert(owner.node_id(), None);
            }
        }
        Ok(changed)
    }

    fn evaluate_binding(&mut self, node_id: u64, property: &str) -> Result<()> {
        let Some(node) = self.state.borrow().node(node_id) else {
            return Ok(());
        };
        let binding = {
            let mut data = node.inner.borrow_mut();
            let Some(binding) = data.bindings.get_mut(property) else {
                return Ok(());
            };
            if binding.evaluating {
                return Ok(());
            }
            binding.evaluating = true;
            binding.clone()
        };

        let target = (node_id, property.to_string());
        {
            let mut state = self.state.borrow_mut();
            state.replace_dependencies(target.clone(), Vec::new());
            state.tracking = Some(Tracking {
                target: target.clone(),
                dependencies: Vec::new(),
            });
        }

        let scope_node = binding
            .scope_node
            .and_then(|scope| self.state.borrow().node(scope))
            .unwrap_or_else(|| node.clone());
        let result = self.evaluate_expression_inner_with_component(
            &scope_node,
            binding.scope_component.clone(),
            &binding.source,
            &[],
        );
        let dependencies = {
            let mut state = self.state.borrow_mut();
            state
                .tracking
                .take()
                .map(|tracking| tracking.dependencies)
                .unwrap_or_default()
        };

        {
            let mut data = node.inner.borrow_mut();
            if let Some(current) = data.bindings.get_mut(property) {
                current.evaluating = false;
            }
        }

        match result {
            Ok(value) => {
                if !value.is_undefined() {
                    self.state
                        .borrow_mut()
                        .set_property_value(&node, property, value, true, true)?;
                }
                self.state
                    .borrow_mut()
                    .replace_dependencies(target, dependencies);
                Ok(())
            }
            Err(error) => {
                let message = format!(
                    "{}:{} binding '{property}' failed: {error}",
                    node.source_label(),
                    binding.line
                );
                self.status_message = Some(message);
                // Keep the property's default or previous value, and remember
                // the dependencies read so far so the binding can recover if
                // they change later.
                self.state
                    .borrow_mut()
                    .replace_dependencies(target, dependencies);
                Ok(())
            }
        }
    }

    fn handle_dynamic_event(&mut self, event: DynamicEvent) -> Result<()> {
        match event {
            DynamicEvent::StateChange(node) => self.apply_state_change(node),
            DynamicEvent::Behavior(request) => self.start_behavior(request),
        }
    }

    fn start_behavior(&mut self, request: PendingBehavior) -> Result<()> {
        let Some(target) = self.state.borrow().node(request.node) else {
            return Ok(());
        };
        let current = target.property(&request.property);
        if current == request.value {
            return Ok(());
        }
        let behavior = target.children().into_iter().find(|child| {
            child.type_name() == "Behavior"
                && child.property("property").as_str() == Some(request.property.as_str())
                && child.property("enabled").as_bool().unwrap_or(true)
        });
        let animation = behavior.as_ref().and_then(first_animation_leaf);
        let Some(animation) = animation else {
            return self.write_behavior_value(&target, request);
        };
        let duration = animation
            .property("duration")
            .as_f64()
            .unwrap_or(250.0)
            .max(0.0);
        let delay = animation.property("delay").as_f64().unwrap_or(0.0).max(0.0);
        let easing = animation.property("easing").as_i64().unwrap_or(0) as i32;
        if duration <= 0.0 || interpolate_animation_value(&current, &request.value, 0.0).is_none() {
            return self.write_behavior_value(&target, request);
        }
        self.property_tweens.retain(|tween| {
            tween.target.node_id() != request.node || tween.property != request.property
        });
        self.property_tweens.push(PropertyTween {
            target,
            property: request.property,
            from: current,
            to: request.value,
            elapsed_ms: 0.0,
            delay_ms: delay,
            duration_ms: duration,
            easing,
            from_binding: request.from_binding,
            restore_binding: None,
            activate_binding: None,
        });
        Ok(())
    }

    fn write_behavior_value(&mut self, target: &QmlObject, request: PendingBehavior) -> Result<()> {
        self.state.borrow_mut().write_property_value(
            target,
            &request.property,
            request.value,
            request.from_binding,
            true,
        )
    }

    fn apply_state_change(&mut self, owner_id: u64) -> Result<()> {
        let Some(owner) = self.state.borrow().node(owner_id) else {
            return Ok(());
        };
        let new_name = owner.property("state").display_string();
        let old_name = self
            .active_states
            .get(&owner_id)
            .cloned()
            .unwrap_or_default();
        if new_name == old_name {
            return Ok(());
        }

        let old_restores = self.state_restores.remove(&owner_id).unwrap_or_default();
        let old_owned = self.state_owned.remove(&owner_id).unwrap_or_default();
        let (new_entries, new_scripts) = if let Some(state) = find_state(&owner, &new_name) {
            (
                self.collect_state_entries(&owner, &state),
                self.collect_state_scripts(&owner, &state),
            )
        } else {
            (IndexMap::new(), Vec::new())
        };
        let old_map: HashMap<(u64, String), StateRestore> = old_restores
            .into_iter()
            .map(|restore| {
                (
                    (restore.target.node_id(), restore.property.clone()),
                    restore,
                )
            })
            .collect();
        let transition = if self.state.borrow().suppress_animation {
            None
        } else {
            find_transition(&owner, &old_name, &new_name)
        };

        // Remember what is currently displayed before reverting or applying anything.
        let mut current: HashMap<(u64, String), Value> = HashMap::new();
        for restore in old_map.values() {
            current.insert(
                (restore.target.node_id(), restore.property.clone()),
                restore.target.property(&restore.property),
            );
        }
        for (key, entry) in &new_entries {
            current
                .entry(key.clone())
                .or_insert_with(|| entry.target.property(&entry.property));
        }

        // Bindings that must resume once a state no longer controls the property.
        let mut bindings: HashMap<(u64, String), Option<Binding>> = HashMap::new();
        for (key, restore) in &old_map {
            bindings.insert(key.clone(), restore.binding.clone());
        }
        for (key, entry) in &new_entries {
            bindings.entry(key.clone()).or_insert_with(|| {
                entry
                    .target
                    .data()
                    .bindings
                    .get(&entry.property)
                    .filter(|binding| binding.state_owner.is_none())
                    .cloned()
            });
        }

        // A property previously owned by this state must stop updating before a
        // new state or the base configuration takes over.
        let affected: HashSet<(u64, String)> = old_owned
            .iter()
            .map(|(target, property)| (target.node_id(), property.clone()))
            .chain(new_entries.keys().cloned())
            .collect();
        self.property_tweens
            .retain(|tween| !affected.contains(&(tween.target.node_id(), tween.property.clone())));
        for (target, property) in &old_owned {
            self.take_state_binding(target, property, owner_id);
        }

        let mut next_restores = Vec::new();
        let new_owned: Vec<(QmlObject, String)> = new_entries
            .values()
            .map(|entry| (entry.target.clone(), entry.property.clone()))
            .collect();
        self.state_owned.insert(owner_id, new_owned);
        let mut final_values: IndexMap<(u64, String), (QmlObject, String, Value)> = IndexMap::new();
        for (key, entry) in &new_entries {
            if entry.restore_entry_values {
                let (value, binding) = if let Some(old) = old_map.get(key) {
                    (old.value.clone(), old.binding.clone())
                } else {
                    (
                        current.get(key).cloned().unwrap_or(entry.value.clone()),
                        bindings.get(key).cloned().flatten(),
                    )
                };
                next_restores.push(StateRestore {
                    target: entry.target.clone(),
                    property: entry.property.clone(),
                    value,
                    binding,
                });
            }
            final_values.insert(
                key.clone(),
                (
                    entry.target.clone(),
                    entry.property.clone(),
                    entry.value.clone(),
                ),
            );
        }
        let new_keys: HashSet<(u64, String)> = new_entries.keys().cloned().collect();
        for (key, restore) in &old_map {
            if !new_keys.contains(key) {
                final_values.insert(
                    key.clone(),
                    (
                        restore.target.clone(),
                        restore.property.clone(),
                        restore.value.clone(),
                    ),
                );
            }
        }

        for (key, (target, property, entry_value)) in final_values {
            let new_entry = new_entries.get(&key);
            let from = current
                .get(&key)
                .cloned()
                .unwrap_or_else(|| target.property(&property));
            let resume_binding = if new_entry.is_some() {
                None
            } else {
                bindings.get(&key).cloned().flatten()
            };

            // The state owns the property while active; any previous binding was
            // captured above and will be restored on exit.
            if new_entry.is_some() {
                let _ = self.state.borrow_mut().take_binding(&target, &property);
            }

            let mut value = entry_value;
            let mut state_binding = None;
            if let Some(entry) = new_entry {
                if let Some(binding) = entry.state_binding.clone() {
                    let scope = self
                        .state
                        .borrow()
                        .node(binding.scope_node.unwrap_or_else(|| target.node_id()))
                        .unwrap_or_else(|| target.clone());
                    if let Ok(current_value) =
                        self.evaluate_expression(&scope, &binding.source, &[])
                    {
                        value = current_value;
                    }
                    state_binding = Some(binding);
                }
            }

            let configuration = transition
                .as_ref()
                .map(|transition| transition_animation(transition, target.node_id(), &property))
                .unwrap_or(TransitionAnimation::None);
            let animation = match configuration {
                TransitionAnimation::Default => Some((250.0, 0.0, 0)),
                TransitionAnimation::Animated {
                    duration,
                    delay,
                    easing,
                } => Some((duration, delay, easing)),
                TransitionAnimation::None => None,
            };
            let animated = if let Some((duration, delay, easing)) = animation {
                if duration > 0.0
                    && from != value
                    && interpolate_animation_value(&from, &value, 0.0).is_some()
                {
                    self.property_tweens.push(PropertyTween {
                        target: target.clone(),
                        property: property.clone(),
                        from: from.clone(),
                        to: value.clone(),
                        elapsed_ms: 0.0,
                        delay_ms: delay,
                        duration_ms: duration,
                        easing,
                        from_binding: false,
                        restore_binding: resume_binding.clone(),
                        activate_binding: state_binding.clone(),
                    });
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if !animated {
                if let Some(binding) = state_binding {
                    self.install_state_binding(&target, &property, binding);
                } else {
                    self.state
                        .borrow_mut()
                        .write_property_value(&target, &property, value, false, true)?;
                    if let Some(binding) = resume_binding {
                        self.restore_binding(&target, &property, binding);
                    }
                }
            }
        }

        self.state_restores.insert(owner_id, next_restores);
        self.active_states.insert(owner_id, new_name);
        for script in new_scripts {
            self.run_state_change_script(&script)?;
        }
        Ok(())
    }

    fn take_state_binding(&mut self, target: &QmlObject, property: &str, owner_id: u64) {
        let owned = target
            .data()
            .bindings
            .get(property)
            .is_some_and(|binding| binding.state_owner == Some(owner_id));
        if owned {
            let _ = self.state.borrow_mut().take_binding(target, property);
        }
    }

    fn install_state_binding(&mut self, target: &QmlObject, property: &str, binding: Binding) {
        let Some(owner_id) = binding.state_owner else {
            return;
        };
        let still_owned = self.state_owned.get(&owner_id).is_some_and(|keys| {
            keys.iter()
                .any(|(candidate, name)| candidate == target && name == property)
        });
        if !still_owned {
            return;
        }
        let _ = self.state.borrow_mut().take_binding(target, property);
        target
            .inner
            .borrow_mut()
            .bindings
            .insert(property.to_string(), binding);
        self.state
            .borrow_mut()
            .mark_dirty(target.node_id(), property);
    }

    fn collect_state_entries(
        &self,
        owner: &QmlObject,
        state: &QmlObject,
    ) -> IndexMap<(u64, String), StateEntry> {
        let mut entries = IndexMap::new();
        for state in state_chain(owner, state) {
            for changes in state
                .children()
                .into_iter()
                .filter(|child| child.type_name() == "PropertyChanges")
            {
                let target = changes
                    .property("target")
                    .as_object()
                    .cloned()
                    .unwrap_or_else(|| owner.clone());
                let restore_entry_values = changes
                    .property("restoreEntryValues")
                    .as_bool()
                    .unwrap_or(true);
                let data = changes.data();
                for (name, slot) in &data.properties {
                    if is_property_change_reserved(name) || slot.value.is_undefined() {
                        continue;
                    }
                    let state_binding = data.bindings.get(name).cloned().map(|mut binding| {
                        binding.dependencies.clear();
                        binding.evaluating = false;
                        binding.scope_node = Some(changes.node_id());
                        binding.state_owner = Some(owner.node_id());
                        binding
                    });
                    entries.insert(
                        (target.node_id(), name.clone()),
                        StateEntry {
                            target: target.clone(),
                            property: name.clone(),
                            value: slot.value.clone(),
                            restore_entry_values,
                            state_binding,
                        },
                    );
                }
            }
        }
        entries
    }

    fn collect_state_scripts(&self, owner: &QmlObject, state: &QmlObject) -> Vec<QmlObject> {
        let mut scripts = Vec::new();
        for state in state_chain(owner, state) {
            for child in state.children() {
                if child.type_name() == "StateChangeScript" {
                    scripts.push(child);
                }
            }
        }
        scripts
    }

    fn run_state_change_script(&mut self, script: &QmlObject) -> Result<()> {
        if let Value::String(code) = script.property("script") {
            if !code.trim().is_empty() {
                self.eval_statements(script, &code)?;
            }
            return Ok(());
        }
        if let Value::String(expression) = script.property("source") {
            if expression.trim().is_empty() {
                return Ok(());
            }
            let code = self.evaluate_expression(script, &expression, &[])?;
            if let Value::String(code) = code {
                if !code.trim().is_empty() {
                    self.eval_statements(script, &code)?;
                }
            }
        }
        Ok(())
    }

    fn eval_statements(&mut self, node: &QmlObject, source: &str) -> Result<()> {
        let previous = self.state.borrow_mut().tracking.take();
        let result = js::eval_handler(&mut self.context, &self.state, node, source, &[]);
        self.state.borrow_mut().tracking = previous;
        result.map(|_| ())
    }

    fn restore_binding(&mut self, target: &QmlObject, property: &str, binding: Binding) {
        let node_id = target.node_id();
        let _ = self.state.borrow_mut().take_binding(target, property);
        target
            .inner
            .borrow_mut()
            .bindings
            .insert(property.to_string(), binding);
        self.state.borrow_mut().mark_dirty(node_id, property);
    }

    pub(crate) fn evaluate_expression(
        &mut self,
        node: &QmlObject,
        source: &str,
        extra_args: &[(String, Value)],
    ) -> Result<Value> {
        self.evaluate_expression_with_component(node, None, source, extra_args)
    }

    fn evaluate_expression_with_component(
        &mut self,
        node: &QmlObject,
        component: Option<&Rc<ComponentInstance>>,
        source: &str,
        extra_args: &[(String, Value)],
    ) -> Result<Value> {
        let previous = self.state.borrow_mut().tracking.take();
        let result = self.evaluate_expression_inner_with_component(
            node,
            component.cloned(),
            source,
            extra_args,
        );
        self.state.borrow_mut().tracking = previous;
        result
    }

    fn evaluate_expression_inner_with_component(
        &mut self,
        node: &QmlObject,
        component: Option<Rc<ComponentInstance>>,
        source: &str,
        extra_args: &[(String, Value)],
    ) -> Result<Value> {
        js::eval_expression_with_component(
            &mut self.context,
            &self.state,
            node,
            component,
            source,
            extra_args,
        )
    }

    fn dispatch_signal(&mut self, call: SignalCall) -> Result<()> {
        let Some(node) = self.state.borrow().node(call.node) else {
            return Ok(());
        };
        let (handlers, declared_params) = {
            let data = node.inner.borrow();
            let handlers = data.handlers.get(&call.signal).cloned().unwrap_or_default();
            let params = data
                .declared_signals
                .get(&signal_decl_name(&call.signal))
                .cloned()
                .or_else(|| data.declared_signals.get(&call.signal).cloned())
                .unwrap_or_else(|| {
                    builtins::builtin_signal_parameters(&data.type_name, &call.signal)
                        .map(|parameters| {
                            parameters.iter().map(|name| (*name).to_string()).collect()
                        })
                        .unwrap_or_default()
                });
            (handlers, params)
        };
        for handler in handlers {
            let parameters = if handler.parameters.is_empty() {
                declared_params.clone()
            } else {
                handler.parameters.clone()
            };
            let mut args = Vec::new();
            for (index, argument) in call.args.iter().enumerate() {
                let name = parameters
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| format!("arg{index}"));
                args.push((name, argument.clone()));
            }
            if call.signal.ends_with("Changed") && args.is_empty() {
                if let Some(value) = call.args.first() {
                    args.push(("value".to_string(), value.clone()));
                }
            }
            let source = strip_block(&handler.source);
            let scope_node = handler
                .scope_node
                .and_then(|id| self.state.borrow().node(id))
                .unwrap_or_else(|| node.clone());
            js::eval_handler_scoped_with_component(
                &mut self.context,
                &self.state,
                &scope_node,
                handler.scope_component.clone(),
                &node,
                &source,
                &args,
            )
            .map_err(|error| {
                Error::runtime(format!(
                    "{}:{} handler '{}' failed: {error}",
                    node.source_label(),
                    handler.line,
                    handler.signal
                ))
            })?;
        }
        Ok(())
    }

    fn refresh_views(&mut self, all: bool) -> Result<()> {
        // Process views in tree order. A rebuilt ListView replaces its generated
        // children, so stale nested views are skipped by the attachment check
        // and their replacements are handled in the next flush.
        let dirty: HashSet<u64> = if all {
            let mut state = self.state.borrow_mut();
            state.dirty_views.clear();
            HashSet::new()
        } else {
            self.state.borrow_mut().dirty_views.drain().collect()
        };
        let views: Vec<QmlObject> = self
            .root
            .as_ref()
            .map(collect_subtree)
            .unwrap_or_default()
            .into_iter()
            .filter(|node| {
                matches!(
                    node.type_name().as_str(),
                    "Repeater" | "ListView" | "TreeView"
                )
            })
            .collect();
        for view in views {
            if !all && !dirty.contains(&view.node_id()) {
                continue;
            }
            if self.state.borrow().node(view.node_id()).is_none() {
                continue;
            }
            self.refresh_view(&view)?;
        }
        Ok(())
    }

    fn refresh_view(&mut self, view: &QmlObject) -> Result<()> {
        {
            let is_list_view = matches!(view.type_name().as_str(), "ListView" | "TreeView");
            let old = view.data().generated_children.clone();
            let old_count = old.len();
            for child in &old {
                self.state.borrow_mut().remove_subtree(child);
            }
            view.inner.borrow_mut().generated_children.clear();

            let (model, delegate) = {
                let data = view.data();
                (
                    data.property("model").cloned().unwrap_or(Value::Undefined),
                    data.property("delegate")
                        .cloned()
                        .unwrap_or(Value::Undefined),
                )
            };
            let rows = self.model_rows(&model);
            let row_count = rows.len();
            let Some(template) = self.component_from_value(&delegate) else {
                if !rows.is_empty() {
                    self.status_message = Some(format!(
                        "{} {} has a model but no delegate",
                        view.type_name(),
                        view.id().unwrap_or_default()
                    ));
                }
                self.set_view_count(view, 0);
                return Ok(());
            };

            let parent = if is_list_view {
                Some(view.clone())
            } else {
                view.parent()
            };

            let mut generated = Vec::new();
            for (index, row) in rows.into_iter().enumerate() {
                let mut values = IndexMap::new();
                values.insert("index".to_string(), Value::Number(index as f64));
                match &row {
                    RowSource::Model(handle) => {
                        for role in handle.role_names() {
                            values.insert(role.clone(), handle.data(index, &role));
                        }
                        if !values.contains_key("modelData") {
                            values.insert("modelData".to_string(), handle.row_value(index));
                        }
                    }
                    RowSource::Value(value) => {
                        values.insert("modelData".to_string(), value.clone());
                    }
                }
                let extra = ExtraScope::new(values);
                let component_instance = ComponentInstance::new(
                    template.base_dir.clone(),
                    None,
                    template.parent_component.clone(),
                );
                let object = self.create_object(
                    &template.decl,
                    &component_instance,
                    extra,
                    parent.as_ref(),
                )?;
                self.initialize_generated(&object)?;
                if !self.initializing_tree && index >= old_count {
                    self.queue_completed(&object);
                }
                generated.push(object);
            }

            if !is_list_view {
                if let Some(parent) = parent {
                    let mut parent_data = parent.inner.borrow_mut();
                    let repeater_position = parent_data
                        .children
                        .iter()
                        .position(|child| child == view)
                        .map(|position| position + 1)
                        .unwrap_or(parent_data.children.len());
                    for child in &generated {
                        parent_data.children.retain(|existing| existing != child);
                    }
                    for (offset, child) in generated.iter().enumerate() {
                        parent_data
                            .children
                            .insert(repeater_position + offset, child.clone());
                    }
                }
            }
            view.inner.borrow_mut().generated_children = generated;
            self.set_view_count(view, row_count);
            self.state.borrow_mut().bump_revision();
        }
        Ok(())
    }

    fn set_view_count(&mut self, view: &QmlObject, count: usize) {
        let has_count = view.data().properties.contains_key("count");
        if has_count {
            let _ = self.state.borrow_mut().set_property_value(
                view,
                "count",
                Value::Number(count as f64),
                false,
                true,
            );
        }
        if matches!(view.type_name().as_str(), "ListView" | "TreeView") {
            let children = view.data().generated_children.clone();
            if !children.is_empty() {
                let spacing = view.property("spacing").as_f64().unwrap_or(0.0);
                let rows = children.len();
                let total = children
                    .iter()
                    .map(|child| child.property("height").as_f64().unwrap_or(0.0))
                    .sum::<f64>()
                    + rows.saturating_sub(1) as f64 * spacing;
                let _ = self.state.borrow_mut().set_property_value(
                    view,
                    "contentHeight",
                    Value::Number(total),
                    false,
                    true,
                );
                let width = view.property("width").as_f64().unwrap_or(0.0);
                let _ = self.state.borrow_mut().set_property_value(
                    view,
                    "contentWidth",
                    Value::Number(width),
                    false,
                    true,
                );
            }
        }
    }

    fn model_rows(&self, value: &Value) -> Vec<RowSource> {
        if let Some(model) = model_from_value(value) {
            return (0..model.row_count())
                .map(|_| RowSource::Model(model.clone()))
                .collect();
        }
        match value {
            Value::Number(count) => (0..(*count as usize))
                .map(|index| RowSource::Value(Value::Number(index as f64)))
                .collect(),
            Value::List(values) => values.iter().cloned().map(RowSource::Value).collect(),
            Value::String(value) => value
                .chars()
                .map(|ch| RowSource::Value(Value::String(ch.to_string())))
                .collect(),
            Value::Null | Value::Undefined => Vec::new(),
            other => vec![RowSource::Value(other.clone())],
        }
    }

    fn component_from_value(&self, value: &Value) -> Option<Component> {
        match value {
            Value::Component(component) => Some(component.clone()),
            Value::Object(object) => object.data().component_template.clone(),
            _ => None,
        }
    }

    pub fn get_property(&self, object: &QmlObject, name: &str) -> Value {
        object.property(name)
    }

    pub fn set_property(
        &mut self,
        object: &QmlObject,
        name: &str,
        value: impl Into<Value>,
    ) -> Result<()> {
        self.state
            .borrow_mut()
            .set_property_value(object, name, value.into(), false, true)?;
        self.flush()
    }

    pub fn invoke(&mut self, object: &QmlObject, method: &str, args: &[Value]) -> Result<Value> {
        if matches!(object.type_name().as_str(), "TextInput" | "TextEdit")
            && matches!(method, "copy" | "cut" | "paste" | "selectAll")
        {
            {
                let mut state = self.state.borrow_mut();
                match method {
                    "copy" => {
                        state.copy_selection(object);
                    }
                    "cut" => {
                        state.cut_selection(object)?;
                    }
                    "paste" => {
                        state.paste_clipboard(object)?;
                    }
                    "selectAll" => state.select_all_text(object)?,
                    _ => unreachable!(),
                }
            }
            self.flush()?;
            return Ok(Value::Undefined);
        }
        let function = object
            .data()
            .functions
            .get(method)
            .cloned()
            .ok_or_else(|| Error::runtime(format!("unknown method '{method}'")))?;
        let args: Vec<_> = function
            .parameters
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    name.clone(),
                    args.get(index).cloned().unwrap_or(Value::Undefined),
                )
            })
            .collect();
        let result = js::eval_handler(
            &mut self.context,
            &self.state,
            object,
            &strip_block(&function.body),
            &args,
        )
        .map_err(|error| Error::runtime(format!("method '{method}' failed: {error}")))?;
        self.flush()?;
        Ok(result)
    }

    pub fn emit_signal(
        &mut self,
        object: &QmlObject,
        signal: &str,
        args: Vec<Value>,
    ) -> Result<()> {
        self.state
            .borrow_mut()
            .queue_signal(object.node_id(), signal, args);
        self.flush()
    }

    fn advance_animations(&mut self, delta_ms: f64) -> Result<bool> {
        let nodes: Vec<QmlObject> = self
            .state
            .borrow()
            .nodes
            .values()
            .filter(|node| builtins::is_animation_type(&node.type_name()))
            .cloned()
            .collect();
        let mut changed = false;

        for node in &nodes {
            if node.type_name() != "FrameAnimation" {
                continue;
            }
            let id = node.node_id();
            let running = node.property("running").as_bool().unwrap_or(false);
            if !running {
                self.frame_counters.remove(&id);
                continue;
            }
            let (elapsed, frames) = self.frame_counters.entry(id).or_insert((0.0, 0));
            *elapsed += delta_ms;
            *frames += 1;
            if *elapsed >= 1000.0 {
                let fps = *frames as f64 * 1000.0 / *elapsed;
                *elapsed = 0.0;
                *frames = 0;
                let _ = self.state.borrow_mut().set_property_value(
                    node,
                    "fps",
                    Value::Number(fps),
                    false,
                    true,
                );
                changed = true;
            }
            let has_handler = node.data().handlers.contains_key("triggered");
            if has_handler {
                self.state
                    .borrow_mut()
                    .queue_signal(id, "triggered", Vec::new());
                changed = true;
            }
        }

        for node in &nodes {
            if !builtins::is_animation_type(&node.type_name())
                || node.type_name() == "FrameAnimation"
            {
                continue;
            }
            if node
                .parent()
                .is_some_and(|parent| builtins::is_animation_group(&parent.type_name()))
            {
                continue;
            }
            let running = node.property("running").as_bool().unwrap_or(false);
            if !running {
                changed |= self.release_animation_bindings(node.node_id());
                self.clear_animation_captures(node);
                continue;
            }
            if node.property("paused").as_bool().unwrap_or(false) {
                continue;
            }
            changed |= self.advance_animation_node(node, delta_ms)?;
        }
        Ok(changed)
    }

    fn advance_animation_node(&mut self, node: &QmlObject, delta_ms: f64) -> Result<bool> {
        let id = node.node_id();
        let is_group = builtins::is_animation_group(&node.type_name());
        let total = if is_group {
            animation_total_duration(node)
        } else {
            animation_leaf_duration(node)
        };
        let loops = node.property("loops").as_i64().unwrap_or(1);
        let mut state = self.animation_states.remove(&id).unwrap_or_default();
        state.started = true;
        state.elapsed_ms += delta_ms;
        let mut changed = false;

        if total <= 0.0 {
            if is_group {
                let _ = self.apply_group_at(node, 0.0, id)?;
            } else {
                let _ = self.apply_leaf_at(node, 0.0, id)?;
            }
            self.release_animation_bindings(id);
            self.clear_animation_captures(node);
            let _ = self.state.borrow_mut().set_property_value(
                node,
                "running",
                Value::Bool(false),
                false,
                true,
            );
            return Ok(true);
        }

        let cycle = (state.elapsed_ms / total).floor() as u64;
        if cycle != state.cycle {
            state.cycle = cycle;
            self.clear_animation_captures(node);
        }
        let finite_loops = loops.max(1) as u64;
        if loops >= 0 && cycle >= finite_loops {
            if is_group {
                let _ = self.apply_group_at(node, total, id)?;
            } else {
                let _ = self.apply_leaf_at(node, total, id)?;
            }
            self.release_animation_bindings(id);
            self.clear_animation_captures(node);
            let _ = self.state.borrow_mut().set_property_value(
                node,
                "running",
                Value::Bool(false),
                false,
                true,
            );
            return Ok(true);
        }

        let local = state.elapsed_ms - cycle as f64 * total;
        changed |= if is_group {
            self.apply_group_at(node, local, id)?
        } else {
            self.apply_leaf_at(node, local, id)?
        };
        self.animation_states.insert(id, state);
        Ok(changed)
    }

    fn apply_group_at(&mut self, group: &QmlObject, local_ms: f64, owner_id: u64) -> Result<bool> {
        let sequential = group.type_name() == "SequentialAnimation";
        let children: Vec<QmlObject> = group
            .children()
            .into_iter()
            .filter(|child| builtins::is_animation_type(&child.type_name()))
            .collect();
        let mut changed = false;
        let mut offset = 0.0;
        for child in children {
            let total = animation_total_duration(&child);
            if sequential {
                if local_ms >= offset {
                    changed |=
                        self.apply_animation_at(&child, (local_ms - offset).min(total), owner_id)?;
                }
                offset += total;
            } else {
                changed |= self.apply_animation_at(&child, local_ms.min(total), owner_id)?;
            }
        }
        Ok(changed)
    }

    fn apply_animation_at(
        &mut self,
        node: &QmlObject,
        local_ms: f64,
        owner_id: u64,
    ) -> Result<bool> {
        if builtins::is_animation_group(&node.type_name()) {
            self.apply_group_at(node, local_ms, owner_id)
        } else {
            self.apply_leaf_at(node, local_ms, owner_id)
        }
    }

    fn apply_leaf_at(&mut self, node: &QmlObject, local_ms: f64, owner_id: u64) -> Result<bool> {
        let Some(target) = node
            .property("target")
            .as_object()
            .cloned()
            .or_else(|| node.parent())
        else {
            return Ok(false);
        };
        let property = node.property("property").display_string();
        if property.is_empty() {
            return Ok(false);
        }
        self.acquire_animation_binding(owner_id, &target, &property);
        let duration = node.property("duration").as_f64().unwrap_or(250.0).max(0.0);
        let delay = node.property("delay").as_f64().unwrap_or(0.0).max(0.0);
        let mut progress = if duration <= 0.0 {
            if local_ms >= delay {
                1.0
            } else {
                0.0
            }
        } else {
            ((local_ms - delay) / duration).clamp(0.0, 1.0)
        };
        progress = apply_easing(
            node.property("easing").as_i64().unwrap_or(0) as i32,
            progress,
        );

        let current = target.property(&property);
        let from = node.property("from");
        let from = if !from.is_undefined() {
            from
        } else {
            self.animation_from
                .entry((node.node_id(), property.clone()))
                .or_insert_with(|| current.clone())
                .clone()
        };
        let to = node.property("to");
        let to = if to.is_undefined() { current } else { to };
        let Some(value) = interpolate_animation_value(&from, &to, progress) else {
            return Ok(false);
        };
        self.state
            .borrow_mut()
            .write_property_value(&target, &property, value, true, true)?;
        Ok(true)
    }

    fn clear_animation_captures(&mut self, node: &QmlObject) {
        let id = node.node_id();
        self.animation_from.retain(|(node_id, _), _| *node_id != id);
        self.animation_states.remove(&id);
        for child in node.children() {
            self.clear_animation_captures(&child);
        }
    }

    fn acquire_animation_binding(&mut self, owner_id: u64, target: &QmlObject, property: &str) {
        let key = (target.node_id(), property.to_string());
        if let Some(capture) = self.animation_bindings.get_mut(&key) {
            capture.owners.insert(owner_id);
            return;
        }
        let binding = self.state.borrow_mut().take_binding(target, property);
        let mut owners = HashSet::new();
        owners.insert(owner_id);
        self.animation_bindings
            .insert(key, AnimationBindingCapture { binding, owners });
    }

    fn release_animation_bindings(&mut self, owner_id: u64) -> bool {
        let mut changed = false;
        let keys: Vec<(u64, String)> = self
            .animation_bindings
            .iter()
            .filter(|(_, capture)| capture.owners.contains(&owner_id))
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            let finished = {
                let Some(capture) = self.animation_bindings.get_mut(&key) else {
                    continue;
                };
                capture.owners.remove(&owner_id);
                capture.owners.is_empty()
            };
            if !finished {
                continue;
            }
            let Some(capture) = self.animation_bindings.remove(&key) else {
                continue;
            };
            let Some(binding) = capture.binding else {
                continue;
            };
            let Some(target) = self.state.borrow().node(key.0) else {
                continue;
            };
            // A state or binding installed while the animation was running
            // owns the property now; do not clobber it with the old binding.
            if target.data().bindings.contains_key(&key.1) {
                continue;
            }
            if let Some(owner) = binding.state_owner {
                if !self.state_owns(owner, &target, &key.1) {
                    continue;
                }
            }
            self.restore_binding(&target, &key.1, binding);
            changed = true;
        }
        changed
    }

    fn state_owns(&self, owner_id: u64, target: &QmlObject, property: &str) -> bool {
        self.state_owned.get(&owner_id).is_some_and(|keys| {
            keys.iter()
                .any(|(candidate, name)| candidate == target && name == property)
        })
    }

    fn advance_tweens(&mut self, delta_ms: f64) -> Result<bool> {
        if self.property_tweens.is_empty() {
            return Ok(false);
        }
        let mut remaining = Vec::with_capacity(self.property_tweens.len());
        let mut changed = false;
        for mut tween in std::mem::take(&mut self.property_tweens) {
            tween.elapsed_ms += delta_ms;
            let local = (tween.elapsed_ms - tween.delay_ms).max(0.0);
            let progress = if tween.duration_ms <= 0.0 {
                1.0
            } else {
                (local / tween.duration_ms).clamp(0.0, 1.0)
            };
            let value = interpolate_animation_value(
                &tween.from,
                &tween.to,
                apply_easing(tween.easing, progress),
            );
            if let Some(value) =
                value.filter(|value| *value != tween.target.property(&tween.property))
            {
                self.state.borrow_mut().write_property_value(
                    &tween.target,
                    &tween.property,
                    value,
                    tween.from_binding,
                    true,
                )?;
                changed = true;
            }
            if local >= tween.duration_ms {
                if tween.to != tween.target.property(&tween.property) {
                    self.state.borrow_mut().write_property_value(
                        &tween.target,
                        &tween.property,
                        tween.to.clone(),
                        tween.from_binding,
                        true,
                    )?;
                    changed = true;
                }
                if let Some(binding) = tween.restore_binding.take() {
                    self.restore_binding(&tween.target, &tween.property, binding);
                }
                if let Some(binding) = tween.activate_binding.take() {
                    self.install_state_binding(&tween.target, &tween.property, binding);
                }
            } else {
                remaining.push(tween);
            }
        }
        self.property_tweens = remaining;
        Ok(changed)
    }

    pub fn advance(&mut self, delta: Duration) -> Result<bool> {
        let mut fired = false;
        #[cfg(debug_assertions)]
        {
            if self.hot_reload.is_enabled() {
                match self.poll_hot_reload() {
                    Ok(reloaded) => fired |= reloaded,
                    Err(error) => {
                        if self.status_message.is_none() {
                            self.status_message = Some(error.to_string());
                        }
                    }
                }
            }
        }
        let delta_ms = delta.as_secs_f64() * 1000.0;
        fired |= self.advance_animations(delta_ms)?;
        fired |= self.advance_tweens(delta_ms)?;
        let timer_commands = std::mem::take(&mut self.state.borrow_mut().timer_commands);
        for command in timer_commands {
            // `start()` and `restart()` both reset the accumulated time.  When
            // the call starts a stopped timer, also clear the started flag so
            // `triggeredOnStart` fires for the new run.
            self.timer_elapsed.insert(command.node, 0.0);
            if !command.was_running {
                self.timer_started.insert(command.node, false);
            }
        }
        let timers: Vec<QmlObject> = self
            .state
            .borrow()
            .nodes
            .values()
            .filter(|node| node.type_name() == "Timer")
            .cloned()
            .collect();
        for timer in timers {
            let running = timer.property("running").as_bool().unwrap_or(false);
            let id = timer.node_id();
            if !running {
                self.timer_elapsed.insert(id, 0.0);
                self.timer_started.insert(id, false);
                continue;
            }
            let interval = timer
                .property("interval")
                .as_f64()
                .unwrap_or(1000.0)
                .max(1.0);
            let repeat = timer.property("repeat").as_bool().unwrap_or(false);
            let triggered_on_start = timer
                .property("triggeredOnStart")
                .as_bool()
                .unwrap_or(false);
            let started = self.timer_started.entry(id).or_insert(false);
            if !*started {
                *started = true;
                if triggered_on_start {
                    self.state
                        .borrow_mut()
                        .queue_signal(id, "triggered", Vec::new());
                    fired = true;
                }
            }
            let elapsed = self.timer_elapsed.entry(id).or_insert(0.0);
            *elapsed += delta_ms;
            while *elapsed >= interval {
                *elapsed -= interval;
                self.state
                    .borrow_mut()
                    .queue_signal(id, "triggered", Vec::new());
                fired = true;
                if !repeat {
                    let _ = self.state.borrow_mut().set_property_value(
                        &timer,
                        "running",
                        Value::Bool(false),
                        false,
                        true,
                    );
                    *elapsed = 0.0;
                    break;
                }
            }
        }
        if fired {
            self.flush()?;
        }
        #[cfg(feature = "webview")]
        {
            self.pump_webviews();
            if self
                .webview_runtime
                .as_ref()
                .is_some_and(crate::webview::WebViewRuntime::has_active)
            {
                fired = true;
            }
        }
        Ok(fired)
    }

    #[cfg(feature = "renderer")]
    pub fn pointer_pressed(&mut self, x: f32, y: f32) -> Result<bool> {
        self.pointer_pressed_with_modifiers(x, y, false)
    }

    #[cfg(feature = "renderer")]
    pub fn pointer_pressed_with_modifiers(&mut self, x: f32, y: f32, shift: bool) -> Result<bool> {
        use crate::scene::InputKind;
        let hit = self.scene().hit_test(x, y).cloned();
        let Some(area) = hit else {
            self.text_drag = None;
            self.clear_focus()?;
            return Ok(false);
        };
        match area.kind {
            InputKind::MouseArea => {
                let Some(node) = self.state.borrow().node(area.node_id) else {
                    return Ok(false);
                };
                match focusable_control_ancestor(&node) {
                    Some(control) => self.focus_node(control.node_id())?,
                    None => self.clear_focus()?,
                }
                let (local_x, local_y) = area.transform.inverse().apply(x, y);
                self.set_mouse_position(&node, local_x - area.bounds.x, local_y - area.bounds.y)?;
                self.pointer_target = Some(area.node_id);
                self.state.borrow_mut().set_property_value(
                    &node,
                    "pressed",
                    Value::Bool(true),
                    false,
                    true,
                )?;
                self.state
                    .borrow_mut()
                    .queue_signal(area.node_id, "pressed", Vec::new());
                self.flush()?;
                Ok(true)
            }
            InputKind::TextInput => {
                self.focus_node(area.node_id)?;
                let Some(node) = self.state.borrow().node(area.node_id) else {
                    return Ok(false);
                };
                let index = text_index_in_scene(&self.scene(), &area, x, y);
                self.state
                    .borrow_mut()
                    .set_text_cursor(&node, index, shift)?;
                if node.property("selectByMouse").as_bool().unwrap_or(true) {
                    self.state
                        .borrow_mut()
                        .selection_anchors
                        .entry(area.node_id)
                        .or_insert(index);
                    self.text_drag = Some(area.node_id);
                } else {
                    self.text_drag = None;
                }
                self.flush()?;
                Ok(true)
            }
            InputKind::ListView => Ok(false),
            InputKind::Flickable => {
                self.clear_focus()?;
                let Some(node) = self.state.borrow().node(area.node_id) else {
                    return Ok(false);
                };
                if !node.property("interactive").as_bool().unwrap_or(true) {
                    return Ok(false);
                }
                self.pointer_target = None;
                self.flick_drag = Some(FlickDrag {
                    node: area.node_id,
                    start_x: x,
                    start_y: y,
                    content_x: node.property("contentX").as_f64().unwrap_or(0.0),
                    content_y: node.property("contentY").as_f64().unwrap_or(0.0),
                });
                Ok(true)
            }
            InputKind::WebView => {
                let Some(node) = self.state.borrow().node(area.node_id) else {
                    return Ok(false);
                };
                if node
                    .property("activeFocusOnPress")
                    .as_bool()
                    .unwrap_or(true)
                {
                    self.focus_node(area.node_id)?;
                }
                let (local_x, local_y) = area.transform.inverse().apply(x, y);
                let local_x = local_x - area.bounds.x;
                let local_y = local_y - area.bounds.y;
                #[cfg(feature = "webview")]
                {
                    if let Some(runtime) = self.webview_runtime.as_ref() {
                        runtime.pointer_button(area.node_id, true, local_x, local_y);
                    }
                    self.webview_pointer = Some(area.node_id);
                    self.pump_webviews();
                }
                let _ = (local_x, local_y);
                self.flush()?;
                Ok(true)
            }
        }
    }

    #[cfg(feature = "renderer")]
    pub fn pointer_released(&mut self, x: f32, y: f32) -> Result<bool> {
        #[cfg(feature = "webview")]
        if let Some(node_id) = self.webview_pointer.take() {
            let area = self
                .scene()
                .input_areas
                .iter()
                .find(|area| {
                    area.node_id == node_id && area.kind == crate::scene::InputKind::WebView
                })
                .cloned();
            let (local_x, local_y) = match area {
                Some(area) => {
                    let (local_x, local_y) = area.transform.inverse().apply(x, y);
                    (local_x - area.bounds.x, local_y - area.bounds.y)
                }
                None => (0.0, 0.0),
            };
            if let Some(runtime) = self.webview_runtime.as_ref() {
                runtime.pointer_button(node_id, false, local_x, local_y);
            }
            self.pump_webviews();
            return Ok(true);
        }
        if self.flick_drag.take().is_some() {
            return Ok(true);
        }
        if self.text_drag.take().is_some() {
            return Ok(true);
        }
        let Some(target) = self.pointer_target.take() else {
            return Ok(false);
        };
        let Some(node) = self.state.borrow().node(target) else {
            return Ok(false);
        };
        if let Some(area) = self
            .scene()
            .input_areas
            .iter()
            .find(|area| area.node_id == target)
            .cloned()
        {
            let (local_x, local_y) = area.transform.inverse().apply(x, y);
            self.set_mouse_position(&node, local_x - area.bounds.x, local_y - area.bounds.y)?;
        }
        self.state.borrow_mut().set_property_value(
            &node,
            "pressed",
            Value::Bool(false),
            false,
            true,
        )?;
        self.state
            .borrow_mut()
            .queue_signal(target, "released", Vec::new());
        let inside = self.scene().input_areas.iter().any(|area| {
            if area.node_id != target {
                return false;
            }
            let (local_x, local_y) = area.transform.inverse().apply(x, y);
            area.bounds.contains(local_x, local_y)
                && area.clip.map(|clip| clip.contains(x, y)).unwrap_or(true)
        });
        if inside {
            self.state
                .borrow_mut()
                .queue_signal(target, "clicked", Vec::new());
        }
        self.flush()?;
        Ok(true)
    }

    #[cfg(feature = "renderer")]
    fn set_mouse_position(&mut self, node: &QmlObject, x: f32, y: f32) -> Result<()> {
        if node.has_property("mouseX") {
            self.state.borrow_mut().set_property_value(
                node,
                "mouseX",
                Value::Number(x as f64),
                false,
                true,
            )?;
        }
        if node.has_property("mouseY") {
            self.state.borrow_mut().set_property_value(
                node,
                "mouseY",
                Value::Number(y as f64),
                false,
                true,
            )?;
        }
        Ok(())
    }

    #[cfg(feature = "renderer")]
    pub fn pointer_moved(&mut self, x: f32, y: f32) -> Result<bool> {
        use crate::scene::InputKind;
        let scene = self.scene();
        #[cfg(feature = "webview")]
        {
            let area = if let Some(node_id) = self.webview_pointer {
                scene
                    .input_areas
                    .iter()
                    .find(|area| area.node_id == node_id && area.kind == InputKind::WebView)
                    .cloned()
            } else {
                scene
                    .hit_test(x, y)
                    .filter(|area| area.kind == InputKind::WebView)
                    .cloned()
            };
            if let Some(area) = area {
                let (local_x, local_y) = area.transform.inverse().apply(x, y);
                if let Some(runtime) = self.webview_runtime.as_ref() {
                    runtime.pointer_move(
                        area.node_id,
                        local_x - area.bounds.x,
                        local_y - area.bounds.y,
                    );
                }
            }
        }
        let mut text_update = None;
        if let Some(drag_id) = self.text_drag {
            if let Some(area) = scene
                .input_areas
                .iter()
                .find(|area| area.node_id == drag_id && area.kind == InputKind::TextInput)
                .cloned()
            {
                let index = text_index_in_scene(&scene, &area, x, y);
                text_update = Some((drag_id, index));
            }
        }
        let mut changed = false;
        if let Some((id, index)) = text_update {
            let node = { self.state.borrow().node(id) };
            if let Some(node) = node {
                self.state
                    .borrow_mut()
                    .set_text_cursor(&node, index, true)?;
                changed = true;
            }
        }
        if let Some(drag) = self.flick_drag {
            let area = scene
                .input_areas
                .iter()
                .find(|area| area.node_id == drag.node && area.kind == InputKind::Flickable)
                .cloned();
            let node = { self.state.borrow().node(drag.node) };
            if let (Some(area), Some(node)) = (area, node) {
                let room_x = (area.content_width - area.bounds.width).max(0.0) as f64;
                let room_y = (area.content_height - area.bounds.height).max(0.0) as f64;
                let content_x = (drag.content_x - (x - drag.start_x) as f64).clamp(0.0, room_x);
                let content_y = (drag.content_y - (y - drag.start_y) as f64).clamp(0.0, room_y);
                let previous_x = node.property("contentX").as_f64().unwrap_or(0.0);
                let previous_y = node.property("contentY").as_f64().unwrap_or(0.0);
                if (content_x - previous_x).abs() > f64::EPSILON {
                    self.state.borrow_mut().set_property_value(
                        &node,
                        "contentX",
                        Value::Number(content_x),
                        false,
                        true,
                    )?;
                    changed = true;
                }
                if (content_y - previous_y).abs() > f64::EPSILON {
                    self.state.borrow_mut().set_property_value(
                        &node,
                        "contentY",
                        Value::Number(content_y),
                        false,
                        true,
                    )?;
                    changed = true;
                }
            }
        }
        let mut updates = Vec::new();
        let mut seen = HashSet::new();
        let pointer_target = self.pointer_target;
        for area in &scene.input_areas {
            if area.kind != InputKind::MouseArea || !seen.insert(area.node_id) {
                continue;
            }
            let (local_x, local_y) = area.transform.inverse().apply(x, y);
            let inside = area.bounds.contains(local_x, local_y)
                && area.clip.map(|clip| clip.contains(x, y)).unwrap_or(true);
            updates.push((
                area.node_id,
                inside,
                local_x - area.bounds.x,
                local_y - area.bounds.y,
                pointer_target == Some(area.node_id),
            ));
        }
        for (id, inside, local_x, local_y, is_pressed) in updates {
            let Some(node) = self.state.borrow().node(id) else {
                continue;
            };
            let previous = node.property("containsMouse").as_bool();
            let hover_enabled = node.property("hoverEnabled").as_bool().unwrap_or(false);
            if inside || is_pressed {
                if let Some(mouse_x) = node.property("mouseX").as_f64() {
                    if (mouse_x - local_x as f64).abs() > f64::EPSILON {
                        self.state.borrow_mut().set_property_value(
                            &node,
                            "mouseX",
                            Value::Number(local_x as f64),
                            false,
                            true,
                        )?;
                        changed = true;
                    }
                }
                if let Some(mouse_y) = node.property("mouseY").as_f64() {
                    if (mouse_y - local_y as f64).abs() > f64::EPSILON {
                        self.state.borrow_mut().set_property_value(
                            &node,
                            "mouseY",
                            Value::Number(local_y as f64),
                            false,
                            true,
                        )?;
                        changed = true;
                    }
                }
                if hover_enabled || is_pressed {
                    if inside && previous != Some(true) {
                        self.state
                            .borrow_mut()
                            .queue_signal(id, "entered", Vec::new());
                    }
                    self.state
                        .borrow_mut()
                        .queue_signal(id, "positionChanged", Vec::new());
                    changed = true;
                }
            }
            if previous != Some(inside) {
                self.state.borrow_mut().set_property_value(
                    &node,
                    "containsMouse",
                    Value::Bool(inside),
                    false,
                    true,
                )?;
                if hover_enabled && !inside {
                    self.state
                        .borrow_mut()
                        .queue_signal(id, "exited", Vec::new());
                }
                changed = true;
            }
        }
        if changed {
            self.flush()?;
        }
        Ok(changed)
    }

    /// Clears hover state when the pointer leaves the window.
    #[cfg(feature = "renderer")]
    pub fn pointer_exited(&mut self) -> Result<bool> {
        use crate::scene::InputKind;
        let ids: Vec<u64> = self
            .scene()
            .input_areas
            .iter()
            .filter(|area| area.kind == InputKind::MouseArea)
            .map(|area| area.node_id)
            .collect();
        let mut changed = false;
        let mut seen = HashSet::new();
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            let Some(node) = self.state.borrow().node(id) else {
                continue;
            };
            if node.property("containsMouse").as_bool() == Some(true) {
                self.state.borrow_mut().set_property_value(
                    &node,
                    "containsMouse",
                    Value::Bool(false),
                    false,
                    true,
                )?;
                if node.property("hoverEnabled").as_bool() == Some(true) {
                    self.state
                        .borrow_mut()
                        .queue_signal(id, "exited", Vec::new());
                }
                changed = true;
            }
        }
        if changed {
            self.flush()?;
        }
        Ok(changed)
    }

    #[cfg(feature = "renderer")]
    pub fn pointer_wheel(&mut self, x: f32, y: f32, delta: f32) -> Result<bool> {
        self.pointer_wheel_xy(x, y, 0.0, delta, false)
    }

    /// Routes a wheel event with full horizontal/vertical deltas.  `pixel`
    /// selects pixel-based deltas (`MouseScrollDelta::PixelDelta`) instead of
    /// line-based deltas (`MouseScrollDelta::LineDelta`).
    #[cfg(feature = "renderer")]
    pub fn pointer_wheel_xy(
        &mut self,
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
        pixel: bool,
    ) -> Result<bool> {
        use crate::scene::InputKind;
        let scene = self.scene();
        if let Some(area) = scene.hit_test(x, y).cloned() {
            if area.kind == InputKind::WebView {
                #[cfg(feature = "webview")]
                {
                    let (local_x, local_y) = area.transform.inverse().apply(x, y);
                    if let Some(runtime) = self.webview_runtime.as_ref() {
                        runtime.wheel(
                            area.node_id,
                            local_x - area.bounds.x,
                            local_y - area.bounds.y,
                            delta_x,
                            delta_y,
                            pixel,
                        );
                    }
                    self.pump_webviews();
                }
                return Ok(true);
            }
        }
        #[cfg(not(feature = "webview"))]
        let _ = delta_x;
        let delta = if pixel { delta_y / 32.0 } else { delta_y };
        let candidates: Vec<_> = scene
            .input_areas
            .iter()
            .rev()
            .filter(|area| matches!(area.kind, InputKind::ListView | InputKind::Flickable))
            .filter(|area| {
                let (local_x, local_y) = area.transform.inverse().apply(x, y);
                area.bounds.contains(local_x, local_y)
                    && area.clip.map(|clip| clip.contains(x, y)).unwrap_or(true)
            })
            .cloned()
            .collect();
        for area in candidates {
            let Some(node) = self.state.borrow().node(area.node_id) else {
                continue;
            };
            let content_y = node.property("contentY").as_f64().unwrap_or(0.0);
            let content_height = node
                .property("contentHeight")
                .as_f64()
                .unwrap_or(0.0)
                .max(area.content_height as f64);
            let height = node
                .property("height")
                .as_f64()
                .unwrap_or(area.bounds.height as f64);
            let max = (content_height - height).max(0.0);
            let next = (content_y - delta as f64 * 48.0).clamp(0.0, max);
            if (next - content_y).abs() < f64::EPSILON {
                // At the bounds: fall through so an enclosing Flickable can
                // continue scrolling, like Qt's wheel propagation.
                continue;
            }
            self.state.borrow_mut().set_property_value(
                &node,
                "contentY",
                Value::Number(next),
                false,
                true,
            )?;
            self.flush()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Cursor shape of the topmost mouse-aware item, using the Qt
    /// `Qt::CursorShape` enum.  `None` leaves the platform cursor unchanged.
    #[cfg(feature = "renderer")]
    pub fn cursor_shape_at(&mut self, x: f32, y: f32) -> Option<u32> {
        use crate::scene::InputKind;
        let scene = self.scene();
        let area = scene.hit_test(x, y)?;
        match area.kind {
            InputKind::MouseArea => {
                let node = self.state.borrow().node(area.node_id)?;
                let shape = node.property("cursorShape").as_i64().unwrap_or(0);
                (shape != 0).then_some(shape as u32)
            }
            InputKind::TextInput => Some(4),
            InputKind::WebView => {
                #[cfg(feature = "webview")]
                {
                    self.webview_runtime
                        .as_ref()
                        .and_then(|runtime| runtime.cursor_shape(area.node_id))
                }
                #[cfg(not(feature = "webview"))]
                {
                    None
                }
            }
            _ => None,
        }
    }

    #[cfg(feature = "renderer")]
    pub fn focus_node(&mut self, node_id: u64) -> Result<()> {
        if let Some(previous) = self.keyboard_focus {
            self.set_active_focus_chain(previous, false)?;
            #[cfg(feature = "webview")]
            self.set_webview_focus(previous, false);
        }
        self.keyboard_focus = Some(node_id);
        #[cfg(feature = "webview")]
        self.set_webview_focus(node_id, true);
        self.set_active_focus_chain(node_id, true)?;
        self.flush()
    }

    #[cfg(feature = "renderer")]
    fn set_active_focus_chain(&mut self, node_id: u64, focused: bool) -> Result<()> {
        let mut current = self.state.borrow().node(node_id);
        while let Some(node) = current {
            let has_active_focus = node.data().properties.contains_key("activeFocus");
            if has_active_focus && node.property("activeFocus").as_bool() != Some(focused) {
                self.state.borrow_mut().set_property_value(
                    &node,
                    "activeFocus",
                    Value::Bool(focused),
                    false,
                    true,
                )?;
            }
            current = node.parent();
        }
        Ok(())
    }

    #[cfg(feature = "renderer")]
    fn focus_next(&mut self, backwards: bool) -> Result<bool> {
        let Some(root) = self.root.clone() else {
            return Ok(false);
        };
        let mut nodes = Vec::new();
        collect_focusable(&root, true, &mut nodes);
        if nodes.is_empty() {
            self.clear_focus()?;
            return Ok(false);
        }
        let current = self
            .keyboard_focus
            .and_then(|id| nodes.iter().position(|node| node.node_id() == id));
        let next = match current {
            Some(index) if backwards => (index + nodes.len() - 1) % nodes.len(),
            Some(index) => (index + 1) % nodes.len(),
            None if backwards => nodes.len() - 1,
            None => 0,
        };
        self.focus_node(nodes[next].node_id())?;
        Ok(true)
    }

    #[cfg(feature = "renderer")]
    fn activate_control(&mut self, node: &QmlObject) -> Result<()> {
        let (checkable, checked, auto_exclusive, has_clicked, has_toggled) = {
            let data = node.data();
            (
                data.property("checkable")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                data.property("checked")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                data.property("autoExclusive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                data.declared_signals.contains_key("clicked"),
                data.declared_signals.contains_key("toggled"),
            )
        };
        if checkable && !auto_exclusive {
            self.state.borrow_mut().set_property_value(
                node,
                "checked",
                Value::Bool(!checked),
                false,
                true,
            )?;
            if has_toggled {
                self.state
                    .borrow_mut()
                    .queue_signal(node.node_id(), "toggled", Vec::new());
            }
        }
        if has_clicked {
            self.state
                .borrow_mut()
                .queue_signal(node.node_id(), "clicked", Vec::new());
        }
        self.flush()
    }

    #[cfg(feature = "renderer")]
    pub fn clear_focus(&mut self) -> Result<()> {
        let Some(node_id) = self.keyboard_focus.take() else {
            return Ok(());
        };
        #[cfg(feature = "webview")]
        self.set_webview_focus(node_id, false);
        self.set_active_focus_chain(node_id, false)?;
        self.flush()
    }

    /// Returns the current text clipboard contents.
    ///
    /// The window host connects this to the OS clipboard; headless engines keep
    /// an in-process clipboard so copy/paste can be exercised in tests and
    /// embedded usage.
    pub fn clipboard_text(&self) -> String {
        self.state.borrow_mut().clipboard_text()
    }

    /// Replaces the clipboard contents used by text inputs.
    pub fn set_clipboard_text(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.state.borrow_mut().set_clipboard_text(&text);
    }

    pub(crate) fn set_clipboard_backend(&mut self, backend: Box<dyn ClipboardBackend>) {
        self.state.borrow_mut().set_clipboard_backend(backend);
    }

    #[cfg(feature = "renderer")]
    pub fn insert_text(&mut self, text: &str) -> Result<bool> {
        let Some(node_id) = self.keyboard_focus else {
            return Ok(false);
        };
        let Some(node) = self.state.borrow().node(node_id) else {
            return Ok(false);
        };
        if node.type_name() != "TextInput" && node.type_name() != "TextEdit" {
            return Ok(false);
        }
        if node.property("readOnly").as_bool().unwrap_or(false) {
            return Ok(false);
        }
        self.state.borrow_mut().replace_selection(&node, text)?;
        self.flush()?;
        Ok(true)
    }

    #[cfg(feature = "renderer")]
    pub fn copy_selection(&mut self) -> Result<bool> {
        let Some(node) = self.focused_text_input() else {
            return Ok(false);
        };
        Ok(self.state.borrow_mut().copy_selection(&node))
    }

    #[cfg(feature = "renderer")]
    pub fn cut_selection(&mut self) -> Result<bool> {
        let Some(node) = self.focused_text_input() else {
            return Ok(false);
        };
        let changed = self.state.borrow_mut().cut_selection(&node)?;
        if changed {
            self.flush()?;
        }
        Ok(changed)
    }

    #[cfg(feature = "renderer")]
    pub fn paste_clipboard(&mut self) -> Result<bool> {
        let Some(node) = self.focused_text_input() else {
            return Ok(false);
        };
        let changed = self.state.borrow_mut().paste_clipboard(&node)?;
        if changed {
            self.flush()?;
        }
        Ok(changed)
    }

    #[cfg(feature = "renderer")]
    fn focused_text_input(&self) -> Option<QmlObject> {
        let node_id = self.keyboard_focus?;
        let node = self.state.borrow().node(node_id)?;
        matches!(node.type_name().as_str(), "TextInput" | "TextEdit").then_some(node)
    }

    #[cfg(feature = "renderer")]
    pub fn handle_key(&mut self, key: &str) -> Result<bool> {
        self.handle_key_with_modifiers(key, false, false)
    }

    #[cfg(feature = "renderer")]
    pub fn handle_key_with_modifiers(
        &mut self,
        key: &str,
        shift: bool,
        control: bool,
    ) -> Result<bool> {
        if key == "Tab" {
            let editor_focused = self
                .keyboard_focus
                .and_then(|node_id| self.state.borrow().node(node_id))
                .is_some_and(|node| node.type_name() == "TextEdit");
            if !editor_focused {
                return self.focus_next(shift);
            }
        }
        let Some(node_id) = self.keyboard_focus else {
            return Ok(false);
        };
        let Some(node) = self.state.borrow().node(node_id) else {
            return Ok(false);
        };
        if key == "Escape" {
            self.clear_focus()?;
            return Ok(true);
        }
        if node.type_name() == "Control" {
            if matches!(key, "Space" | "Return" | "Enter") {
                self.activate_control(&node)?;
                return Ok(true);
            }
            return Ok(false);
        }
        let text = node.property("text").display_string();
        let char_count = text.chars().count();
        let read_only = node.property("readOnly").as_bool().unwrap_or(false);
        let cursor = node
            .property("cursorPosition")
            .as_i64()
            .unwrap_or(char_count as i64)
            .clamp(0, char_count as i64) as usize;
        let selection = text_selection_range(&node);

        if key == "SelectAll" || (control && key.eq_ignore_ascii_case("a")) {
            self.state.borrow_mut().select_all_text(&node)?;
            self.flush()?;
            return Ok(true);
        }

        let is_text_input = matches!(node.type_name().as_str(), "TextInput" | "TextEdit");
        if is_text_input {
            let copy = key == "Copy" || (control && key.eq_ignore_ascii_case("c"));
            let cut = key == "Cut" || (control && key.eq_ignore_ascii_case("x"));
            let paste = key == "Paste" || (control && key.eq_ignore_ascii_case("v"));
            if copy {
                let copied = self.state.borrow_mut().copy_selection(&node);
                return Ok(copied);
            }
            if cut {
                let cut = self.state.borrow_mut().cut_selection(&node)?;
                if cut {
                    self.flush()?;
                }
                return Ok(cut);
            }
            if paste {
                let pasted = self.state.borrow_mut().paste_clipboard(&node)?;
                if pasted {
                    self.flush()?;
                }
                return Ok(pasted);
            }
        }

        if control && matches!(key, "Home" | "End") {
            let target = if key == "Home" { 0 } else { char_count };
            self.state
                .borrow_mut()
                .set_text_cursor(&node, target, shift)?;
            self.flush()?;
            return Ok(true);
        }

        if matches!(key, "Tab") && node.type_name() == "TextEdit" {
            if read_only {
                return Ok(false);
            }
            let (start, end) = selection.unwrap_or((cursor, cursor));
            self.state
                .borrow_mut()
                .edit_text(&node, start, end, "    ")?;
            self.flush()?;
            return Ok(true);
        }

        let edit_range = match key {
            "Backspace" => Some(selection.unwrap_or_else(|| (cursor.saturating_sub(1), cursor))),
            "Delete" => Some(selection.unwrap_or((cursor, (cursor + 1).min(char_count)))),
            "Return" | "Enter" if node.type_name() == "TextEdit" => {
                Some(selection.unwrap_or((cursor, cursor)))
            }
            _ => None,
        };
        if let Some((start, end)) = edit_range {
            if read_only {
                return Ok(false);
            }
            if start != end || matches!(key, "Return" | "Enter") {
                let replacement = if matches!(key, "Return" | "Enter") {
                    "\n"
                } else {
                    ""
                };
                self.state
                    .borrow_mut()
                    .edit_text(&node, start, end, replacement)?;
                self.flush()?;
                return Ok(true);
            }
            return Ok(false);
        }

        let new_cursor = match key {
            "Left" if control => cursor_previous_word(&text, cursor),
            "Right" if control => cursor_next_word(&text, cursor),
            "Left" => cursor.saturating_sub(1),
            "Right" => (cursor + 1).min(char_count),
            "Up" if node.type_name() == "TextEdit" => {
                vertical_cursor_move(&text, cursor, -1, char_count)
            }
            "Down" if node.type_name() == "TextEdit" => {
                vertical_cursor_move(&text, cursor, 1, char_count)
            }
            "PageUp" if node.type_name() == "TextEdit" => {
                page_cursor_move(&text, cursor, -16, char_count)
            }
            "PageDown" if node.type_name() == "TextEdit" => {
                page_cursor_move(&text, cursor, 16, char_count)
            }
            "Home" => line_home(&text, cursor),
            "End" => line_end(&text, cursor),
            "Return" | "Enter" => {
                self.state
                    .borrow_mut()
                    .queue_signal(node_id, "accepted", Vec::new());
                self.flush()?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.state
            .borrow_mut()
            .set_text_cursor(&node, new_cursor, shift)?;
        self.flush()?;
        Ok(true)
    }

    /// Dispatches a key press to active `Shortcut` objects.
    ///
    /// Returns `true` when a shortcut matched and its `activated` (or
    /// `activatedAmbiguously`) signal was queued.  The window host calls this
    /// before routing the key to a focused text input.
    pub fn handle_shortcut(
        &mut self,
        key: &str,
        shift: bool,
        control: bool,
        alt: bool,
        meta: bool,
        repeat: bool,
    ) -> Result<bool> {
        let key = normalize_shortcut_key(key);
        if key.is_empty() {
            return Ok(false);
        }
        let primary = control || meta;
        let shortcuts: Vec<QmlObject> = {
            let state = self.state.borrow();
            state
                .nodes
                .values()
                .filter(|node| node.data().type_name == "Shortcut")
                .cloned()
                .collect()
        };
        let mut matched = Vec::new();
        for node in shortcuts {
            let data = node.data();
            if !data
                .property("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true)
            {
                continue;
            }
            if repeat
                && !data
                    .property("autoRepeat")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
            {
                continue;
            }
            let sequence_matches =
                |sequence: &str| shortcut_sequence_matches(sequence, &key, primary, shift, alt);
            let mut matches = data
                .property("sequence")
                .and_then(Value::as_str)
                .is_some_and(sequence_matches);
            if !matches {
                if let Some(Value::List(sequences)) = data.property("sequences") {
                    matches = sequences
                        .iter()
                        .filter_map(Value::as_str)
                        .any(sequence_matches);
                }
            }
            drop(data);
            if matches {
                matched.push(node);
            }
        }
        if matched.is_empty() {
            return Ok(false);
        }
        let signal = if matched.len() == 1 {
            "activated"
        } else {
            "activatedAmbiguously"
        };
        {
            let mut state = self.state.borrow_mut();
            for node in &matched {
                state.queue_signal(node.node_id(), signal.to_string(), Vec::new());
            }
        }
        self.flush()?;
        Ok(true)
    }

    #[cfg(feature = "renderer")]
    pub fn has_running_timers(&self) -> bool {
        if !self.property_tweens.is_empty() {
            return true;
        }
        #[cfg(feature = "webview")]
        if self
            .webview_runtime
            .as_ref()
            .is_some_and(crate::webview::WebViewRuntime::has_active)
        {
            return true;
        }
        self.state.borrow().nodes.values().any(|node| {
            let type_name = node.type_name();
            (type_name == "Timer" && node.property("running").as_bool().unwrap_or(false))
                || (builtins::is_animation_type(&type_name)
                    && node.property("running").as_bool().unwrap_or(false))
                || (type_name == "ShaderEffect"
                    && node.property("live").as_bool().unwrap_or(true)
                    && !node.property("fragmentShader").display_string().is_empty())
        })
    }

    #[cfg(feature = "webview")]
    pub fn set_webview_wake_callback<F>(&mut self, callback: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.webview_waker.set_callback(callback);
    }

    #[cfg(feature = "webview")]
    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        let scale = (scale_factor as f32).clamp(0.5, 8.0);
        if (self.webview_scale_factor as f32 - scale).abs() < f32::EPSILON {
            return;
        }
        self.webview_scale_factor = scale as f64;
        let ids: Vec<u64> = self
            .state
            .borrow()
            .nodes
            .values()
            .filter(|node| node.type_name() == "WebView")
            .map(QmlObject::node_id)
            .collect();
        if let Some(runtime) = self.webview_runtime.as_mut() {
            for id in ids {
                runtime.set_scale(id, scale);
            }
        }
        self.scene_cache = None;
    }

    #[cfg(feature = "webview")]
    pub fn webview_has_focus(&self) -> bool {
        self.keyboard_focus
            .and_then(|node_id| self.state.borrow().node(node_id))
            .is_some_and(|node| node.type_name() == "WebView")
    }

    #[cfg(feature = "webview")]
    #[allow(clippy::too_many_arguments)]
    pub fn handle_webview_key(
        &mut self,
        key: &str,
        pressed: bool,
        shift: bool,
        control: bool,
        alt: bool,
        meta: bool,
        repeat: bool,
    ) -> Result<bool> {
        let Some(node_id) = self.keyboard_focus else {
            return Ok(false);
        };
        let is_webview = self
            .state
            .borrow()
            .node(node_id)
            .is_some_and(|node| node.type_name() == "WebView");
        if !is_webview {
            return Ok(false);
        }
        if let Some(runtime) = self.webview_runtime.as_ref() {
            runtime.key_event(node_id, key, pressed, shift, control, alt, meta, repeat);
        }
        self.pump_webviews();
        Ok(true)
    }

    /// Spins the native web engines, applies their events to QML properties and
    /// uploads newly rendered frames to the scene image table.
    #[cfg(feature = "webview")]
    pub fn pump_webviews(&mut self) {
        if self.webview_failed {
            return;
        }
        let nodes: Vec<(u64, QmlObject, PathBuf)> = self
            .state
            .borrow()
            .nodes
            .values()
            .filter(|node| node.type_name() == "WebView")
            .map(|node| {
                let base_dir = node.data().component.base_dir.clone();
                (node.node_id(), node.clone(), base_dir)
            })
            .collect();
        let commands = std::mem::take(&mut self.state.borrow_mut().webview_commands);
        let mut runtime = self.webview_runtime.take();
        if nodes.is_empty() {
            drop(runtime);
            self.webview_runtime = None;
            self.webview_images.clear();
            self.webview_pointer = None;
            return;
        }
        if runtime.is_none() {
            match crate::webview::WebViewRuntime::new(self.webview_waker.clone()) {
                Ok(created) => runtime = Some(created),
                Err(error) => {
                    self.webview_failed = true;
                    self.status_message = Some(format!("webview: {error}"));
                    return;
                }
            }
        }
        let rt = runtime.as_mut().expect("runtime initialized");
        rt.spin_event_loop();

        let node_ids: HashSet<u64> = nodes.iter().map(|(id, _, _)| *id).collect();
        for id in rt.nodes() {
            if !node_ids.contains(&id) {
                rt.remove_view(id);
                self.webview_images.remove(&id);
            }
        }

        let mut newly_created = HashSet::new();
        let mut initial_urls = HashMap::new();
        let scale = self.webview_scale_factor as f32;
        for (id, node, base_dir) in &nodes {
            let initial_url = node.property("url").as_str().unwrap_or("").to_string();
            initial_urls.insert(*id, initial_url.clone());
            if !rt.has_view(*id) {
                match rt.create_view(*id, scale, &initial_url, base_dir) {
                    Ok(()) => {
                        newly_created.insert(*id);
                        let zoom = node.property("zoomFactor").as_f64().unwrap_or(1.0) as f32;
                        rt.set_zoom(*id, zoom);
                        let focused = node.property("activeFocus").as_bool().unwrap_or(false);
                        rt.set_focused(*id, focused);
                        rt.set_scale(*id, scale);
                    }
                    Err(error) => {
                        self.webview_failed = true;
                        self.status_message = Some(format!("webview: {error}"));
                        self.webview_runtime = runtime;
                        return;
                    }
                }
            }
        }

        for command in commands {
            match command {
                WebViewCommand::Navigate { node, url } => {
                    if newly_created.contains(&node)
                        && initial_urls
                            .get(&node)
                            .is_some_and(|initial| initial == &url)
                    {
                        continue;
                    }
                    if let Some((_, _, base_dir)) = nodes.iter().find(|(id, _, _)| *id == node) {
                        rt.load_url(node, &url, base_dir);
                    }
                }
                WebViewCommand::LoadHtml {
                    node,
                    html,
                    base_url,
                } => rt.load_html(node, &html, &base_url),
                WebViewCommand::Reload { node } => rt.reload(node),
                WebViewCommand::Stop { node } => rt.stop(node),
                WebViewCommand::GoBack { node } => rt.go_back(node),
                WebViewCommand::GoForward { node } => rt.go_forward(node),
                WebViewCommand::RunJavaScript {
                    node,
                    script,
                    callback,
                } => rt.run_javascript(node, script, callback),
                WebViewCommand::SetZoom { node, zoom } => rt.set_zoom(node, zoom),
            }
        }
        rt.spin_event_loop();

        let events = rt.take_events();
        let mut frame_nodes = Vec::new();
        let mut pending_callbacks = Vec::new();
        let mut status_error = None;
        let mut changed = false;
        {
            let mut state = self.state.borrow_mut();
            for event in events {
                match event {
                    crate::webview::WebViewEvent::NewFrameReady { node } => frame_nodes.push(node),
                    crate::webview::WebViewEvent::UrlChanged { node, url } => {
                        let Some(url) = rt.observe_url(node, &url) else {
                            // `loadHtml` creates an internal `data:` document;
                            // keep the QML-facing URL unchanged.
                            continue;
                        };
                        let Some(node_obj) = state.node(node) else {
                            continue;
                        };
                        let current = node_obj.property("url").display_string();
                        if url == "about:blank" && current.is_empty() {
                            continue;
                        }
                        state.suppress_webview_commands = true;
                        let result = state.set_property_value(
                            &node_obj,
                            "url",
                            Value::String(url),
                            true,
                            true,
                        );
                        state.suppress_webview_commands = false;
                        if let Err(error) = result {
                            status_error = Some(format!("webview: {error}"));
                        }
                        changed = true;
                    }
                    crate::webview::WebViewEvent::TitleChanged { node, title } => {
                        let Some(node_obj) = state.node(node) else {
                            continue;
                        };
                        state.suppress_webview_commands = true;
                        let _ = state.set_property_value(
                            &node_obj,
                            "title",
                            Value::String(title),
                            true,
                            true,
                        );
                        state.suppress_webview_commands = false;
                        changed = true;
                    }
                    crate::webview::WebViewEvent::Progress { node, progress } => {
                        let Some(node_obj) = state.node(node) else {
                            continue;
                        };
                        state.suppress_webview_commands = true;
                        let _ = state.set_property_value(
                            &node_obj,
                            "loadProgress",
                            Value::Number(progress as f64),
                            true,
                            true,
                        );
                        state.suppress_webview_commands = false;
                        changed = true;
                    }
                    crate::webview::WebViewEvent::Loading {
                        node,
                        status,
                        url,
                        error,
                    } => {
                        let url = rt.display_url(node, &url);
                        let Some(node_obj) = state.node(node) else {
                            continue;
                        };
                        let loading = status == 0;
                        state.suppress_webview_commands = true;
                        let _ = state.set_property_value(
                            &node_obj,
                            "loading",
                            Value::Bool(loading),
                            true,
                            false,
                        );
                        if status == 0 {
                            let _ = state.set_property_value(
                                &node_obj,
                                "loadProgress",
                                Value::Number(0.0),
                                true,
                                true,
                            );
                        } else if status == 2 {
                            let _ = state.set_property_value(
                                &node_obj,
                                "loadProgress",
                                Value::Number(100.0),
                                true,
                                true,
                            );
                        }
                        state.suppress_webview_commands = false;
                        let current_url = node_obj.property("url").display_string();
                        let request_url = if url.is_empty() { current_url } else { url };
                        let request = Value::map([
                            ("url", Value::String(request_url)),
                            ("status", Value::Number(status as f64)),
                            ("errorString", Value::String(error)),
                        ]);
                        state.queue_signal(node, "loadingChanged", vec![request]);
                        changed = true;
                    }
                    crate::webview::WebViewEvent::History {
                        node,
                        can_back,
                        can_forward,
                    } => {
                        let Some(node_obj) = state.node(node) else {
                            continue;
                        };
                        state.suppress_webview_commands = true;
                        let _ = state.set_property_value(
                            &node_obj,
                            "canGoBack",
                            Value::Bool(can_back),
                            true,
                            true,
                        );
                        let _ = state.set_property_value(
                            &node_obj,
                            "canGoForward",
                            Value::Bool(can_forward),
                            true,
                            true,
                        );
                        state.suppress_webview_commands = false;
                        changed = true;
                    }
                    crate::webview::WebViewEvent::Cursor { node, shape } => {
                        rt.set_cursor_shape(node, shape);
                    }
                    crate::webview::WebViewEvent::JavaScriptResult {
                        callback: Some(callback),
                        value,
                        ..
                    } => pending_callbacks.push((callback, value)),
                    crate::webview::WebViewEvent::JavaScriptResult { .. } => {}
                    crate::webview::WebViewEvent::Console { node, message } => {
                        eprintln!("[webview {node}] {message}");
                    }
                }
            }
        }

        for node in frame_nodes {
            rt.mark_frame_ready(node);
        }
        let frames = rt.paint_ready_frames();
        for (node, frame) in frames {
            self.webview_images.insert(
                node,
                Rc::new(crate::scene::ImageData {
                    width: frame.width,
                    height: frame.height,
                    pixels: frame.pixels,
                }),
            );
            self.state.borrow_mut().bump_revision();
            self.scene_cache = None;
            changed = true;
        }
        self.webview_runtime = runtime;
        if let Some(message) = status_error {
            self.status_message = Some(message);
        }
        let had_callbacks = !pending_callbacks.is_empty();
        for (callback, value) in pending_callbacks {
            if let Err(error) =
                js::invoke_js_callback(&mut self.context, &self.state, callback, value)
            {
                self.status_message = Some(format!("webview callback: {error}"));
            }
        }
        if changed || had_callbacks {
            let _ = self.flush();
        }
    }

    #[cfg(all(feature = "renderer", feature = "webview"))]
    fn sync_webview_geometry(&mut self, scene: &crate::scene::Scene) {
        let scale = self.webview_scale_factor as f32;
        let Some(runtime) = self.webview_runtime.as_mut() else {
            return;
        };
        let mut visible = HashSet::new();
        for area in &scene.input_areas {
            if area.kind != crate::scene::InputKind::WebView {
                continue;
            }
            visible.insert(area.node_id);
            runtime.set_scale(area.node_id, scale);
            runtime.set_visible(area.node_id, true);
            let width = (area.bounds.width * scale).ceil() as u32;
            let height = (area.bounds.height * scale).ceil() as u32;
            runtime.resize(area.node_id, width.max(1), height.max(1));
        }
        for node in runtime.nodes() {
            if !visible.contains(&node) {
                runtime.set_visible(node, false);
            }
        }
    }

    #[cfg(feature = "webview")]
    fn set_webview_focus(&mut self, node_id: u64, focused: bool) {
        if let Some(runtime) = self.webview_runtime.as_mut() {
            runtime.set_focused(node_id, focused);
        }
    }

    pub fn window_properties(&self) -> WindowProperties {
        let root = self.root.clone();
        let mut properties = WindowProperties::default();
        if let Some(root) = root {
            properties.title = root
                .property("title")
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| "qmlrs".to_string());
            properties.icon = root
                .property("icon")
                .as_str()
                .and_then(|source| resolve_window_icon(source, &self.base_dir));
            properties.width = root.property("width").as_f64().unwrap_or(640.0).max(1.0) as u32;
            properties.height = root.property("height").as_f64().unwrap_or(480.0).max(1.0) as u32;
            properties.color = match root.property("color") {
                Value::Color(color) => color,
                _ => Color::WHITE,
            };
        }
        properties
    }

    #[cfg(feature = "renderer")]
    pub(crate) fn root_visual_size(&self) -> (f64, f64) {
        self.root
            .as_ref()
            .map(|root| {
                (
                    root.property("width").as_f64().unwrap_or(640.0),
                    root.property("height").as_f64().unwrap_or(480.0),
                )
            })
            .unwrap_or((640.0, 480.0))
    }

    #[cfg(feature = "window")]
    pub fn run(self) -> Result<()> {
        self.run_with_options(crate::window::RunOptions::default())
    }

    #[cfg(feature = "window")]
    pub fn run_with_options(self, options: crate::window::RunOptions) -> Result<()> {
        crate::window::run(self, options)
    }
}

#[derive(Debug, Clone, Default)]
pub struct WindowProperties {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub color: Color,
    /// Resolved `Window.icon` path, if the root sets one.
    pub icon: Option<PathBuf>,
}

fn resolve_window_icon(source: &str, base_dir: &Path) -> Option<PathBuf> {
    let source = source.trim();
    let source = source.strip_prefix("file://").unwrap_or(source);
    let path = Path::new(source);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    if source.is_empty() || source.contains(":/") {
        return None;
    }
    Some(base_dir.join(path))
}

enum RowSource {
    Model(ModelHandle),
    Value(Value),
}

fn find_state(owner: &QmlObject, name: &str) -> Option<QmlObject> {
    if name.is_empty() {
        return None;
    }
    let Value::List(items) = owner.property("states") else {
        return None;
    };
    items.into_iter().find_map(|item| {
        let state = item.as_object()?;
        (state.type_name() == "State" && state.property("name").as_str().unwrap_or("") == name)
            .then(|| state.clone())
    })
}

/// Resolves `State.extend` links, returning base states before derived states.
fn state_chain(owner: &QmlObject, state: &QmlObject) -> Vec<QmlObject> {
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut current = Some(state.clone());
    while let Some(candidate) = current {
        let name = candidate.property("name").display_string();
        if !name.is_empty() && !seen.insert(name) {
            break;
        }
        chain.push(candidate.clone());
        let extend = candidate.property("extend").display_string();
        current = if extend.is_empty() {
            None
        } else {
            find_state(owner, &extend)
        };
    }
    chain.reverse();
    chain
}

fn find_transition(owner: &QmlObject, from: &str, to: &str) -> Option<QmlObject> {
    let Value::List(items) = owner.property("transitions") else {
        return None;
    };
    items.into_iter().find_map(|item| {
        let transition = item.as_object()?;
        if transition.type_name() != "Transition"
            || !transition.property("enabled").as_bool().unwrap_or(true)
        {
            return None;
        }
        let from_matches = transition_matches(&transition.property("from").display_string(), from);
        let to_matches = transition_matches(&transition.property("to").display_string(), to);
        (from_matches && to_matches).then(|| transition.clone())
    })
}

fn transition_matches(pattern: &str, value: &str) -> bool {
    if pattern.trim().is_empty() {
        return value.is_empty();
    }
    pattern
        .split(',')
        .map(str::trim)
        .any(|part| part == "*" || part == value)
}

fn is_property_change_reserved(name: &str) -> bool {
    matches!(
        name,
        "target" | "restoreEntryValues" | "explicit" | "isExplicit"
    )
}

fn collect_animation_leaves(node: &QmlObject, offset_ms: f64, leaves: &mut Vec<(QmlObject, f64)>) {
    let sequential = node.type_name() == "SequentialAnimation";
    let mut cursor = 0.0;
    for child in node
        .children()
        .into_iter()
        .filter(|child| builtins::is_animation_type(&child.type_name()))
    {
        let child_offset = offset_ms + cursor;
        if builtins::is_animation_group(&child.type_name()) {
            let group_delay = child.property("delay").as_f64().unwrap_or(0.0).max(0.0);
            collect_animation_leaves(&child, child_offset + group_delay, leaves);
        } else {
            leaves.push((child.clone(), child_offset));
        }
        if sequential {
            cursor += animation_total_duration(&child);
        }
    }
}

fn first_animation_leaf(node: &QmlObject) -> Option<QmlObject> {
    let mut leaves = Vec::new();
    collect_animation_leaves(node, 0.0, &mut leaves);
    leaves.into_iter().next().map(|(leaf, _)| leaf)
}

fn animation_matches_property(animation: &QmlObject, property: &str) -> bool {
    let single = animation.property("property").display_string();
    if !single.is_empty() {
        return single == property;
    }
    let multiple = animation.property("properties").display_string();
    if !multiple.is_empty() {
        return multiple
            .split(',')
            .map(str::trim)
            .any(|name| name == "*" || name == property);
    }
    true
}

fn transition_animation(
    transition: &QmlObject,
    target_id: u64,
    property: &str,
) -> TransitionAnimation {
    let mut leaves = Vec::new();
    collect_animation_leaves(transition, 0.0, &mut leaves);
    if leaves.is_empty() {
        return TransitionAnimation::Default;
    }
    for (animation, offset_ms) in leaves {
        if let Some(explicit) = animation.property("target").as_object() {
            if explicit.node_id() != target_id {
                continue;
            }
        }
        if animation_matches_property(&animation, property) {
            return TransitionAnimation::Animated {
                duration: animation
                    .property("duration")
                    .as_f64()
                    .unwrap_or(250.0)
                    .max(0.0),
                delay: offset_ms + animation.property("delay").as_f64().unwrap_or(0.0).max(0.0),
                easing: animation.property("easing").as_i64().unwrap_or(0) as i32,
            };
        }
    }
    TransitionAnimation::None
}

fn animation_leaf_duration(node: &QmlObject) -> f64 {
    let delay = node.property("delay").as_f64().unwrap_or(0.0).max(0.0);
    let duration = node.property("duration").as_f64().unwrap_or(250.0).max(0.0);
    delay + duration
}

fn animation_total_duration(node: &QmlObject) -> f64 {
    if !builtins::is_animation_group(&node.type_name()) {
        return animation_leaf_duration(node);
    }
    let sequential = node.type_name() == "SequentialAnimation";
    let mut total = 0.0;
    for child in node
        .children()
        .into_iter()
        .filter(|child| builtins::is_animation_type(&child.type_name()))
    {
        let duration = animation_total_duration(&child);
        if sequential {
            total += duration;
        } else {
            total = total.max(duration);
        }
    }
    total
}

fn apply_easing(kind: i32, value: f64) -> f64 {
    let t = value.clamp(0.0, 1.0);
    match kind {
        1 => t * t,
        2 => t * (2.0 - t),
        3 => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                -1.0 + (4.0 - 2.0 * t) * t
            }
        }
        4 => t * t * t,
        5 => 1.0 - (1.0 - t).powi(3),
        6 => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
            }
        }
        7 => t.powi(4),
        8 => 1.0 - (1.0 - t).powi(4),
        9 => {
            if t < 0.5 {
                8.0 * t.powi(4)
            } else {
                1.0 - (-2.0 * t + 2.0).powi(4) / 2.0
            }
        }
        10 => {
            let c1 = 1.70158;
            let c3 = c1 + 1.0;
            1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
        }
        11 => {
            let c1 = 1.70158;
            let c3 = c1 + 1.0;
            c3 * t * t * t - c1 * t * t
        }
        12 => {
            let c1 = 1.70158;
            let c2 = c1 * 1.525;
            if t < 0.5 {
                ((2.0 * t).powi(2) * ((c2 + 1.0) * 2.0 * t - c2)) / 2.0
            } else {
                ((2.0 * t - 2.0).powi(2) * ((c2 + 1.0) * (t * 2.0 - 2.0) + c2) + 2.0) / 2.0
            }
        }
        13 => 1.0 - (t * std::f64::consts::FRAC_PI_2).cos(),
        14 => (t * std::f64::consts::FRAC_PI_2).sin(),
        15 => -(std::f64::consts::PI * t).cos() / 2.0 + 0.5,
        _ => t,
    }
}

fn animation_color(value: &Value) -> Option<Color> {
    match value {
        Value::Color(color) => Some(*color),
        Value::String(value) => Color::parse(value),
        _ => None,
    }
}

fn interpolate_animation_value(from: &Value, to: &Value, progress: f64) -> Option<Value> {
    if let (Some(from), Some(to)) = (from.as_f64(), to.as_f64()) {
        return Some(Value::Number(from + (to - from) * progress));
    }
    if let (Some(from), Some(to)) = (animation_color(from), animation_color(to)) {
        let t = progress.clamp(0.0, 1.0) as f32;
        return Some(Value::Color(Color::rgba(
            from.r + (to.r - from.r) * t,
            from.g + (to.g - from.g) * t,
            from.b + (to.b - from.b) * t,
            from.a + (to.a - from.a) * t,
        )));
    }
    if let (Some(from), Some(to)) = (from.as_bool(), to.as_bool()) {
        return Some(Value::Bool(if progress >= 1.0 { to } else { from }));
    }
    Some(if progress >= 1.0 {
        to.clone()
    } else {
        from.clone()
    })
}

fn collect_subtree(root: &QmlObject) -> Vec<QmlObject> {
    fn visit(node: &QmlObject, result: &mut Vec<QmlObject>) {
        result.push(node.clone());
        for child in node.children() {
            visit(&child, result);
        }
    }
    let mut result = Vec::new();
    visit(root, &mut result);
    result
}

/// Validates a custom component tree and turns it into ordinary QML
/// declarations so it goes through the same object creation and layout paths.
fn custom_node_declaration(node: &CustomNode) -> Result<ObjectDecl> {
    if !builtins::is_builtin(node.type_name()) {
        return Err(Error::runtime(format!(
            "custom components may only emit built-in QML types, got '{}'",
            node.type_name()
        )));
    }
    let children = node
        .children()
        .iter()
        .map(custom_node_declaration)
        .collect::<Result<Vec<_>>>()?;
    Ok(ObjectDecl {
        type_name: node.type_name().to_string(),
        assignments: Vec::new(),
        properties: Vec::new(),
        signals: Vec::new(),
        functions: Vec::new(),
        children,
        line: 0,
    })
}

#[cfg(feature = "renderer")]
fn focusable_control_ancestor(node: &QmlObject) -> Option<QmlObject> {
    let mut current = node.parent();
    while let Some(node) = current {
        if node.type_name() == "Control" {
            return Some(node);
        }
        current = node.parent();
    }
    None
}

#[cfg(feature = "renderer")]
fn collect_focusable(node: &QmlObject, parent_active: bool, out: &mut Vec<QmlObject>) {
    let (active, focusable, children) = {
        let data = node.data();
        let visible = data
            .property("visible")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let enabled = data
            .property("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let active = parent_active && visible && enabled;
        let focusable = matches!(data.type_name.as_str(), "TextInput" | "WebView")
            || (data.type_name == "Control" && data.declared_signals.contains_key("clicked"));
        (active, focusable, data.children.clone())
    };
    if !active {
        return;
    }
    if focusable {
        out.push(node.clone());
    }
    for child in children {
        collect_focusable(&child, active, out);
    }
}

fn text_selection_range(node: &QmlObject) -> Option<(usize, usize)> {
    let start = node.property("selectionStart").as_i64().unwrap_or(-1);
    let end = node.property("selectionEnd").as_i64().unwrap_or(-1);
    (start >= 0 && end >= 0 && start != end)
        .then_some((start.min(end) as usize, start.max(end) as usize))
}

fn char_byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

fn sanitize_pasted_text(node: &QmlObject, text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if node.type_name() == "TextInput" {
        text.replace('\n', " ")
    } else {
        text
    }
}

#[cfg(feature = "renderer")]
fn line_home(text: &str, cursor: usize) -> usize {
    let byte = char_byte_index(text, cursor);
    let start = text[..byte].rfind('\n').map(|index| index + 1).unwrap_or(0);
    text[..start].chars().count()
}

#[cfg(feature = "renderer")]
fn line_end(text: &str, cursor: usize) -> usize {
    let byte = char_byte_index(text, cursor);
    let end = text[byte..]
        .find('\n')
        .map(|offset| byte + offset)
        .unwrap_or(text.len());
    text[..end].chars().count()
}

#[cfg(feature = "renderer")]
fn page_cursor_move(text: &str, cursor: usize, delta: i32, char_count: usize) -> usize {
    let moved = vertical_cursor_move(text, cursor, delta, char_count);
    if moved == cursor {
        if delta < 0 {
            0
        } else {
            char_count
        }
    } else {
        moved
    }
}

#[cfg(feature = "renderer")]
fn vertical_cursor_move(text: &str, cursor: usize, delta: i32, char_count: usize) -> usize {
    if delta == 0 {
        return cursor;
    }
    let mut line_start = line_home(text, cursor);
    let mut line_last = line_end(text, cursor);
    let column = cursor.saturating_sub(line_start);
    if delta < 0 {
        for _ in 0..(-delta) {
            if line_start == 0 {
                return cursor;
            }
            let previous_end = line_start - 1;
            line_start = line_home(text, previous_end);
            line_last = previous_end;
        }
    } else {
        for _ in 0..delta {
            if line_last >= char_count {
                return cursor;
            }
            let next_start = line_last + 1;
            line_start = next_start;
            line_last = line_end(text, next_start);
        }
    }
    line_start + column.min(line_last.saturating_sub(line_start))
}

#[cfg(feature = "renderer")]
fn cursor_previous_word(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut index = cursor.min(chars.len());
    while index > 0 && chars[index - 1].is_whitespace() {
        index -= 1;
    }
    while index > 0 && !chars[index - 1].is_whitespace() {
        index -= 1;
    }
    index
}

#[cfg(feature = "renderer")]
fn cursor_next_word(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut index = cursor.min(chars.len());
    while index < chars.len() && !chars[index].is_whitespace() {
        index += 1;
    }
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    index
}

#[cfg(feature = "renderer")]
fn text_index_in_scene(
    scene: &crate::scene::Scene,
    area: &crate::scene::InputArea,
    x: f32,
    y: f32,
) -> usize {
    let Some((carets, bounds, char_offset)) = scene.text_caret_layout(area.node_id) else {
        return 0;
    };
    let (local_x, local_y) = area.transform.inverse().apply(x, y);
    let relative_x = local_x - bounds.x;
    let relative_y = local_y - bounds.y;
    let mut best: Option<(f32, usize)> = None;
    for caret in carets {
        let vertical_penalty =
            if relative_y >= caret.y - 2.0 && relative_y <= caret.y + caret.line_height + 2.0 {
                0.0
            } else {
                (caret.y + caret.line_height / 2.0 - relative_y).abs() + 1000.0
            };
        let score = vertical_penalty + (caret.x - relative_x).abs();
        if best.is_none_or(|(best_score, _)| score < best_score) {
            best = Some((score, caret.index));
        }
    }
    best.map(|(_, index)| index + char_offset)
        .unwrap_or(char_offset)
}

fn is_js_script_import(import: &parser::Import) -> bool {
    import.is_file && import.uri.ends_with(".js")
}

fn handler_signal_name(name: &str) -> Option<String> {
    if name == "Component.onCompleted" {
        return Some("completed".to_string());
    }
    if name == "Component.onDestruction" {
        return Some("destruction".to_string());
    }
    let rest = name.strip_prefix("on")?;
    let mut chars = rest.chars();
    let first = chars.next()?;
    if !first.is_ascii_uppercase() {
        return None;
    }
    let mut signal = String::new();
    signal.extend(first.to_lowercase());
    signal.push_str(chars.as_str());
    Some(signal)
}

fn signal_decl_name(signal: &str) -> String {
    let mut chars = signal.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn signal_name(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some(c) if c == '_' || c == '$' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c == '$' || c.is_alphanumeric())
}

fn parse_simple_literal(source: &str) -> Option<Value> {
    let source = source.trim();
    if source == "true" {
        Some(Value::Bool(true))
    } else if source == "false" {
        Some(Value::Bool(false))
    } else if source == "null" {
        Some(Value::Null)
    } else if source == "undefined" {
        Some(Value::Undefined)
    } else if (source.starts_with('"') && source.ends_with('"')
        || source.starts_with('\'') && source.ends_with('\''))
        && source.len() >= 2
    {
        Some(Value::String(source[1..source.len() - 1].to_string()))
    } else {
        source.parse::<f64>().ok().map(Value::Number)
    }
}

fn strip_block(source: &str) -> String {
    let trimmed = source.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_shortcut_key(key: &str) -> String {
    let trimmed = key.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "esc" | "escape" => "Escape".to_string(),
        "return" | "enter" => "Enter".to_string(),
        "del" | "delete" => "Delete".to_string(),
        "bksp" | "backspace" => "Backspace".to_string(),
        "tab" => "Tab".to_string(),
        "space" | " " => "Space".to_string(),
        "left" | "arrowleft" => "Left".to_string(),
        "right" | "arrowright" => "Right".to_string(),
        "up" | "arrowup" => "Up".to_string(),
        "down" | "arrowdown" => "Down".to_string(),
        "pgup" | "pageup" => "PageUp".to_string(),
        "pgdown" | "pagedown" => "PageDown".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "ins" | "insert" => "Insert".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

fn parse_shortcut_sequence(sequence: &str) -> Option<(bool, bool, bool, String)> {
    let parts: Vec<&str> = sequence
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let (key, modifiers) = parts.split_last()?;
    let mut primary = false;
    let mut shift = false;
    let mut alt = false;
    for modifier in modifiers {
        match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "command" | "meta" | "super" | "win" => {
                primary = true;
            }
            "shift" => shift = true,
            "alt" | "option" | "opt" => alt = true,
            _ => return None,
        }
    }
    let key = normalize_shortcut_key(key);
    if key.is_empty() {
        return None;
    }
    Some((primary, shift, alt, key))
}

fn shortcut_sequence_matches(
    sequence: &str,
    key: &str,
    primary: bool,
    shift: bool,
    alt: bool,
) -> bool {
    let Some((expected_primary, expected_shift, expected_alt, expected_key)) =
        parse_shortcut_sequence(sequence)
    else {
        return false;
    };
    expected_key.eq_ignore_ascii_case(key)
        && expected_primary == primary
        && expected_shift == shift
        && expected_alt == alt
}

#[cfg(all(test, feature = "webview"))]
mod webview_tests {
    use super::*;

    fn find_child(root: &QmlObject, id: &str) -> QmlObject {
        root.children()
            .into_iter()
            .find(|child| child.id().as_deref() == Some(id))
            .unwrap_or_else(|| panic!("child with id {id} exists"))
    }

    #[test]
    fn webview_qml_methods_queue_native_commands() {
        let mut engine = QmlEngine::new();
        let root = engine
            .load_str(
                r##"import QtQuick 2.15
import QtWebView 1.15
Item {
    id: root
    width: 400
    height: 300
    property int callbackCount: 0

    WebView {
        id: web
        width: 320
        height: 200
    }

    Component.onCompleted: {
        web.url = "https://example.test/one";
        web.zoomFactor = 1.5;
        web.loadHtml("<h1>Hi</h1>", "https://example.test/base/");
        web.reload();
        web.stop();
        web.goBack();
        web.goForward();
        web.runJavaScript("1 + 1", function(value) {
            root.callbackCount = value;
        });
    }
}"##,
            )
            .expect("WebView document loads");
        let web = find_child(&root, "web");
        let commands = std::mem::take(&mut engine.state.borrow_mut().webview_commands);
        assert_eq!(commands.len(), 8, "expected one command per QML call");

        assert!(
            matches!(&commands[0], WebViewCommand::Navigate { node, url }
                if *node == web.node_id() && url == "https://example.test/one"),
            "url assignment did not queue navigation"
        );
        assert!(
            matches!(&commands[1], WebViewCommand::SetZoom { node, zoom }
                if *node == web.node_id() && (*zoom - 1.5).abs() < f32::EPSILON),
            "zoomFactor assignment did not queue a zoom update"
        );
        assert!(
            matches!(&commands[2], WebViewCommand::LoadHtml { node, html, base_url }
                if *node == web.node_id()
                    && html == "<h1>Hi</h1>"
                    && base_url == "https://example.test/base/"),
            "loadHtml arguments were not forwarded"
        );
        assert!(
            matches!(&commands[3], WebViewCommand::Reload { node } if *node == web.node_id()),
            "reload() did not queue a reload"
        );
        assert!(
            matches!(&commands[4], WebViewCommand::Stop { node } if *node == web.node_id()),
            "stop() did not queue a stop"
        );
        assert!(
            matches!(&commands[5], WebViewCommand::GoBack { node } if *node == web.node_id()),
            "goBack() did not queue history navigation"
        );
        assert!(
            matches!(&commands[6], WebViewCommand::GoForward { node } if *node == web.node_id()),
            "goForward() did not queue history navigation"
        );
        let callback = commands
            .iter()
            .find_map(|command| match command {
                WebViewCommand::RunJavaScript {
                    script, callback, ..
                } if script == "1 + 1" => *callback,
                _ => None,
            })
            .expect("runJavaScript queued a script with a callback");
        assert!(
            matches!(&commands[7], WebViewCommand::RunJavaScript { .. }),
            "runJavaScript did not queue a script"
        );

        js::invoke_js_callback(
            &mut engine.context,
            &engine.state,
            callback,
            Value::Number(2.0),
        )
        .expect("JavaScript callback runs");
        engine.flush().expect("callback binding updates");
        assert_eq!(
            engine.get_property(&root, "callbackCount"),
            Value::Number(2.0)
        );
    }

    #[test]
    fn webview_scene_paints_background_frame_and_input_area() {
        let mut engine = QmlEngine::new();
        let root = engine
            .load_str(
                r##"import QtQuick 2.15
import QtWebView 1.15
Item {
    id: root
    width: 500
    height: 400

    WebView {
        id: web
        x: 10
        y: 20
        width: 320
        height: 200
        backgroundColor: "#ff0000"
    }
}"##,
            )
            .expect("WebView document loads");
        let web = find_child(&root, "web");
        // Avoid spinning up Servo in this unit test; the scene painter works
        // from whatever frame image the runtime has published.
        engine.webview_failed = true;
        engine.webview_images.insert(
            web.node_id(),
            Rc::new(crate::scene::ImageData {
                width: 2,
                height: 2,
                pixels: [0, 255, 0, 255].repeat(4),
            }),
        );

        let scene = engine.scene();
        let expected = crate::scene::Rect::new(10.0, 20.0, 320.0, 200.0);
        let area = scene
            .input_areas
            .iter()
            .find(|area| {
                area.node_id == web.node_id() && area.kind == crate::scene::InputKind::WebView
            })
            .expect("WebView input area is present");
        assert_eq!(area.bounds, expected);
        assert!(
            scene.items.iter().any(|item| matches!(
                item,
                crate::scene::SceneItem::Rect {
                    node_id,
                    bounds,
                    color,
                    ..
                } if *node_id == web.node_id()
                    && *bounds == expected
                    && color.to_rgba8() == [255, 0, 0, 255]
            )),
            "WebView background was not painted"
        );
        assert!(
            scene.items.iter().any(|item| matches!(
                item,
                crate::scene::SceneItem::Image { node_id, bounds, .. }
                    if *node_id == web.node_id() && *bounds == expected
            )),
            "WebView frame image was not painted"
        );
    }
}
