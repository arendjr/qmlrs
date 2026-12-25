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

extern crate self as qmlrs;

mod builtins;
mod component;
mod components;
mod embedded;
#[cfg(feature = "engine")]
mod engine;
mod error;
#[cfg(all(feature = "engine", feature = "file-dialog"))]
mod fs;
#[cfg(feature = "engine")]
mod hot_reload;
#[cfg(feature = "engine")]
mod js;
#[cfg(feature = "compiler")]
mod js_bundle;
mod model;
#[cfg(all(feature = "engine", feature = "file-dialog"))]
mod native_dialog;
mod object;
mod parser;
#[cfg(feature = "engine")]
mod precompile;
mod richtext;
mod theme;
mod value;

#[cfg(feature = "compiler")]
pub mod web;

#[cfg(feature = "compiler")]
pub mod project;

#[cfg(feature = "renderer")]
mod font;
#[cfg(feature = "renderer")]
mod scene;

#[cfg(feature = "renderer")]
mod renderer;

#[cfg(feature = "window")]
mod window;

#[cfg(all(
    feature = "window",
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
))]
mod wayland_icon;

#[cfg(all(feature = "webview", not(target_arch = "wasm32")))]
mod webview;

pub use component::Component;
pub use components::{ComponentHost, CustomComponent, CustomComponentContext, CustomNode};
#[cfg(feature = "engine")]
pub use engine::{QmlEngine, WindowProperties};
pub use error::{Error, Result};
#[cfg(feature = "engine")]
pub use js::JsImportMode;
pub use model::{ListModel, ModelHandle, QmlListModel};
pub use object::{
    BackendHost, DeclaredProperty, ExternalObject, InstantiationSite, QObject, QObjectRef,
    QmlObject, RustObject,
};
#[cfg(feature = "qml-parser")]
pub use parser::{parse_document, parse_object};
pub use parser::{
    Assignment, Document, FunctionDeclaration, Import, ObjectDecl, PropertyDeclaration,
    PropertyKind, SignalDeclaration, ValueExpr,
};
pub use qmlrs_macros::QObject;
pub use value::{Color, FromValue, Value};

#[cfg(feature = "renderer")]
pub use renderer::{HeadlessRenderer, WgpuRenderer};
#[cfg(feature = "renderer")]
pub use scene::{
    GradientData, GradientStopData, ImageData, InputArea, InputKind, Rect, Scene, SceneItem,
    SceneText, TextColorSpan, Transform2D,
};

#[cfg(feature = "window")]
pub use window::RunOptions;
