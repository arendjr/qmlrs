//! A pure-Rust QML runtime.
//!
//! `qmlrs` parses QML documents, evaluates their JavaScript bindings with
//! [Boa](https://github.com/boa-dev/boa), and renders a QtQuick-compatible
//! scene with wgpu.  It has no Qt dependency.
//!
//! ```no_run
//! # #[cfg(feature = "engine")] {
//! use qmlrs::QmlEngine;
//!
//! # fn main() -> qmlrs::Result<()> {
//! let mut engine = QmlEngine::new();
//! let root = engine.load_file("examples/counter/Main.qml")?;
//! assert_eq!(root.type_name(), "Window");
//! # Ok(())
//! # }
//! # }
//! ```

#![cfg_attr(not(feature = "engine"), allow(dead_code))]

mod builtins;
mod component;
mod components;
#[cfg(feature = "engine")]
mod engine;
mod error;
#[cfg(feature = "engine")]
mod fs;
#[cfg(feature = "engine")]
mod js;
mod model;
#[cfg(feature = "engine")]
mod native_dialog;
mod object;
mod parser;
mod richtext;
mod value;

#[cfg(feature = "compiler")]
pub mod web;

#[cfg(feature = "compiler")]
pub mod project;

#[cfg(feature = "renderer")]
mod scene;

#[cfg(feature = "renderer")]
mod renderer;

#[cfg(feature = "window")]
mod window;

pub use component::Component;
pub use components::{ComponentHost, CustomComponent, CustomComponentContext, CustomNode};
#[cfg(feature = "engine")]
pub use engine::{QmlEngine, WindowProperties};
pub use error::{Error, Result};
#[cfg(feature = "engine")]
pub use js::JsImportMode;
pub use model::{ListModel, ModelHandle, QmlListModel};
pub use object::{BackendHost, ExternalObject, QObject, QmlObject, RustObject};
pub use parser::{
    parse_document, parse_object, Assignment, Document, FunctionDeclaration, Import, ObjectDecl,
    PropertyDeclaration, PropertyKind, SignalDeclaration, ValueExpr,
};
pub use value::{Color, Value};

#[cfg(feature = "renderer")]
pub use renderer::{HeadlessRenderer, WgpuRenderer};
#[cfg(feature = "renderer")]
pub use scene::{
    GradientData, GradientStopData, ImageData, InputArea, InputKind, Rect, Scene, SceneItem,
    SceneText, TextColorSpan, Transform2D,
};

#[cfg(feature = "window")]
pub use window::RunOptions;
