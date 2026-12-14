//! Application-defined QML components.
//!
//! A [`CustomComponent`] builds a tree of built-in QML types in Rust.  The
//! same component source is used by the native runtime and by the generated
//! WebAssembly host, where the tree is serialised as JSON and instantiated by
//! the browser runtime.  Cross-platform components therefore have to emit only
//! built-in QML types and literal values.

use indexmap::IndexMap;

use crate::error::Result;
use crate::value::Value;

/// A declarative subtree produced by an application-defined component.
#[derive(Clone, Debug)]
pub struct CustomNode {
    type_name: String,
    properties: IndexMap<String, Value>,
    children: Vec<CustomNode>,
}

impl CustomNode {
    /// Creates a node for a built-in QML type such as `Rectangle` or `Text`.
    pub fn new(type_name: impl Into<String>) -> Self {
        Self {
            type_name: type_name.into(),
            properties: IndexMap::new(),
            children: Vec::new(),
        }
    }

    /// Adds a literal property value.
    pub fn property(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.properties.insert(name.into(), value.into());
        self
    }

    /// Appends a child node.
    pub fn child(mut self, child: CustomNode) -> Self {
        self.children.push(child);
        self
    }

    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    pub fn properties(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.properties
            .iter()
            .map(|(name, value)| (name.as_str(), value))
    }

    pub fn children(&self) -> &[CustomNode] {
        &self.children
    }
}

/// Values exposed to a [`CustomComponent`] when it is instantiated.
pub struct CustomComponentContext<'a> {
    name: &'a str,
    properties: &'a IndexMap<String, Value>,
}

impl<'a> CustomComponentContext<'a> {
    pub fn name(&self) -> &str {
        self.name
    }

    pub fn property(&self, name: &str) -> Option<&Value> {
        self.properties.get(name)
    }

    pub fn number(&self, name: &str) -> f64 {
        self.property(name).and_then(Value::as_f64).unwrap_or(0.0)
    }

    pub fn boolean(&self, name: &str) -> bool {
        self.property(name)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn string(&self, name: &str) -> &str {
        self.property(name).and_then(Value::as_str).unwrap_or("")
    }

    /// The component's current width (a normal `Item` property).
    pub fn width(&self) -> f64 {
        self.number("width")
    }

    /// The component's current height (a normal `Item` property).
    pub fn height(&self) -> f64 {
        self.number("height")
    }
}

type Builder = Box<dyn for<'a> FnMut(&CustomComponentContext<'a>) -> Result<CustomNode>>;

/// A QML type implemented by an application in Rust.
///
/// Register it with [`ComponentHost::register_component`].  The component is a
/// regular `Item`-like QML object: geometry, anchors, visibility, opacity and
/// the other item properties work as usual, and the generated tree is rendered
/// as its children.
pub struct CustomComponent {
    name: String,
    defaults: IndexMap<String, Value>,
    builder: Builder,
}

impl CustomComponent {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            defaults: IndexMap::new(),
            builder: Box::new(|_| {
                Err(crate::error::Error::runtime(
                    "custom component has no builder",
                ))
            }),
        }
    }

    /// Declares a default value for one of the component's QML properties.
    pub fn property(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.defaults.insert(name.into(), value.into());
        self
    }

    /// Installs the function that builds the component's QML subtree.
    pub fn build<F>(mut self, builder: F) -> Self
    where
        F: for<'a> FnMut(&CustomComponentContext<'a>) -> Result<CustomNode> + 'static,
    {
        self.builder = Box::new(builder);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn defaults(&self) -> &IndexMap<String, Value> {
        &self.defaults
    }

    /// Instantiates the component with the given QML property values.
    ///
    /// Values not present in `properties` keep their declared defaults.
    pub fn create(
        &mut self,
        properties: impl IntoIterator<Item = (String, Value)>,
    ) -> Result<CustomNode> {
        let mut values = self.defaults.clone();
        for (name, value) in properties {
            values.insert(name, value);
        }
        let context = CustomComponentContext {
            name: &self.name,
            properties: &values,
        };
        (self.builder)(&context)
    }

    pub(crate) fn instantiate(
        &mut self,
        properties: &IndexMap<String, Value>,
    ) -> Result<CustomNode> {
        self.create(
            properties
                .iter()
                .map(|(name, value)| (name.clone(), value.clone())),
        )
    }
}

impl std::fmt::Debug for CustomComponent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomComponent")
            .field("name", &self.name)
            .field("defaults", &self.defaults.keys())
            .finish()
    }
}

/// Hosts application-defined QML components.
///
/// Implemented by [`crate::QmlEngine`] for native applications and by the
/// WebAssembly bridge host for web builds.
pub trait ComponentHost {
    fn register_component(&mut self, component: CustomComponent);
}
