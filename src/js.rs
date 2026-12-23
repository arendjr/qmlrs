//! The JavaScript bridge between Boa and QML objects.
//!
//! QML objects are not materialized as JavaScript snapshots.  Instead, each
//! object is represented by an object whose properties are native accessors.
//! Reads call back into the runtime (and record binding dependencies), writes
//! update the QML property, and methods/signals are native functions.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use boa_engine::builtins::promise::PromiseState;
use boa_engine::gc::{empty_trace, Finalize, Trace};
use boa_engine::module::{ModuleLoader, Referrer};
use boa_engine::object::builtins::{JsArray, JsFunction};
use boa_engine::property::{PropertyDescriptor, PropertyKey};
use boa_engine::{
    js_string, Context, JsError, JsNativeError, JsObject, JsResult, JsString, JsValue, Module,
    NativeFunction, Source,
};
use indexmap::IndexMap;

use crate::engine::{EngineState, TimerCommand};
use crate::error::{Error, Result};
use crate::model::{model_from_value, ModelHandle};
use crate::object::{ComponentInstance, ExternalObject, QmlObject, WeakExternalObject};
use crate::value::Value;

#[derive(Clone)]
struct StateCapture(Rc<RefCell<EngineState>>);

impl Finalize for StateCapture {}
unsafe impl Trace for StateCapture {
    empty_trace!();
}

#[derive(Clone)]
struct PropertyCapture {
    state: StateCapture,
    node: u64,
    property: String,
}

impl Finalize for PropertyCapture {}
unsafe impl Trace for PropertyCapture {
    empty_trace!();
}

#[derive(Clone)]
struct TimerMethodCapture {
    state: StateCapture,
    node: u64,
    method: String,
}

impl Finalize for TimerMethodCapture {}
unsafe impl Trace for TimerMethodCapture {
    empty_trace!();
}

#[derive(Clone)]
struct WebViewMethodCapture {
    state: StateCapture,
    node: u64,
    method: String,
}

impl Finalize for WebViewMethodCapture {}
unsafe impl Trace for WebViewMethodCapture {
    empty_trace!();
}

#[derive(Clone)]
struct TextInputMethodCapture {
    state: StateCapture,
    node: u64,
    method: String,
}

impl Finalize for TextInputMethodCapture {}
unsafe impl Trace for TextInputMethodCapture {
    empty_trace!();
}

#[derive(Clone)]
enum ScopeSource {
    Property {
        node: u64,
        property: String,
    },
    /// Look up a context value by name at access time.  Capturing the value
    /// itself would keep Rust host objects (and their graphics resources)
    /// alive inside Boa's thread-local GC closures after the engine is gone.
    Context(String),
    /// A Rust object referenced by its engine-assigned id.
    External(u64),
    /// A value from the node's generated extra scope.
    Extra {
        node: u64,
        name: String,
    },
    Constant(Value),
    Object(u64),
    Function {
        node: u64,
        name: String,
    },
    Signal {
        node: u64,
        name: String,
    },
}

impl ScopeSource {
    fn from_value(value: Value) -> Self {
        match value {
            Value::External(external) => Self::External(external.id),
            other => Self::Constant(other),
        }
    }
}

#[derive(Clone)]
struct ScopeCapture {
    state: StateCapture,
    source: ScopeSource,
}

impl Finalize for ScopeCapture {}
unsafe impl Trace for ScopeCapture {
    empty_trace!();
}

#[derive(Clone)]
struct FunctionCapture {
    state: StateCapture,
    node: u64,
    name: String,
}

impl Finalize for FunctionCapture {}
unsafe impl Trace for FunctionCapture {
    empty_trace!();
}

#[derive(Clone)]
struct SignalCapture {
    state: StateCapture,
    node: u64,
    signal: String,
}

impl Finalize for SignalCapture {}
unsafe impl Trace for SignalCapture {
    empty_trace!();
}

#[derive(Clone)]
struct ExternalPropertyCapture {
    state: StateCapture,
    external: WeakExternalObject,
    property: String,
}

impl Finalize for ExternalPropertyCapture {}
unsafe impl Trace for ExternalPropertyCapture {
    empty_trace!();
}

#[derive(Clone)]
struct ExternalMethodCapture {
    state: StateCapture,
    external: WeakExternalObject,
    method: String,
}

impl Finalize for ExternalMethodCapture {}
unsafe impl Trace for ExternalMethodCapture {
    empty_trace!();
}

#[derive(Clone)]
enum ModelOwner {
    Node(u64),
    Handle(u64),
}

#[derive(Clone)]
struct ModelCapture {
    state: StateCapture,
    owner: ModelOwner,
    method: String,
}

impl Finalize for ModelCapture {}
unsafe impl Trace for ModelCapture {
    empty_trace!();
}

#[derive(Clone)]
struct ModelIdCapture {
    state: StateCapture,
    model: u64,
}

impl Finalize for ModelIdCapture {}
unsafe impl Trace for ModelIdCapture {
    empty_trace!();
}

pub(crate) fn install_prelude(context: &mut Context) -> Result<()> {
    const PRELUDE: &str = r#"
(function () {
    const Qt = {};
    Qt.AlignLeft = 0x1;
    Qt.AlignRight = 0x2;
    Qt.AlignHCenter = 0x4;
    Qt.AlignJustify = 0x8;
    Qt.AlignTop = 0x20;
    Qt.AlignBottom = 0x40;
    Qt.AlignVCenter = 0x80;
    Qt.AlignCenter = 0x84;
    Qt.LeftButton = 0x1;
    Qt.RightButton = 0x2;
    Qt.MiddleButton = 0x4;
    Qt.NoButton = 0;
    Qt.ArrowCursor = 0;
    Qt.UpArrowCursor = 1;
    Qt.CrossCursor = 2;
    Qt.WaitCursor = 3;
    Qt.IBeamCursor = 4;
    Qt.SizeVerCursor = 5;
    Qt.SizeHorCursor = 6;
    Qt.SizeBDiagCursor = 7;
    Qt.SizeFDiagCursor = 8;
    Qt.SizeAllCursor = 9;
    Qt.BlankCursor = 10;
    Qt.SplitVCursor = 11;
    Qt.SplitHCursor = 12;
    Qt.PointingHandCursor = 13;
    Qt.ForbiddenCursor = 14;
    Qt.WhatsThisCursor = 15;
    Qt.BusyCursor = 16;
    Qt.OpenHandCursor = 17;
    Qt.ClosedHandCursor = 18;
    Qt.DragCopyCursor = 19;
    Qt.DragMoveCursor = 20;
    Qt.DragLinkCursor = 21;
    Qt.Horizontal = 1;
    Qt.Vertical = 2;
    Qt.NoModifier = 0;
    Qt.ShiftModifier = 0x02000000;
    Qt.ControlModifier = 0x04000000;
    Qt.AltModifier = 0x08000000;
    Qt.MetaModifier = 0x10000000;
    Qt.Key_Escape = 0x01000000;
    Qt.Key_Return = 0x01000004;
    Qt.Key_Enter = 0x01000005;
    Qt.Key_Backspace = 0x01000003;
    Qt.Key_Tab = 0x01000001;
    Qt.Key_Left = 0x01000012;
    Qt.Key_Right = 0x01000014;
    Qt.Key_Up = 0x01000013;
    Qt.Key_Down = 0x01000015;
    Qt.WidgetShortcut = 0;
    Qt.WidgetWithChildrenShortcut = 1;
    Qt.WindowShortcut = 2;
    Qt.ApplicationShortcut = 3;

    function byte(v) {
        return Math.max(0, Math.min(255, Math.round(v * 255)));
    }
    Qt.rgba = function (r, g, b, a) {
        if (a === undefined) a = 1;
        return "rgba(" + byte(r) + "," + byte(g) + "," + byte(b) + "," + Math.max(0, Math.min(1, a)) + ")";
    };
    Qt.hsla = function (h, s, l, a) {
        if (a === undefined) a = 1;
        h = ((h % 360) + 360) % 360 / 360;
        function hue(t) {
            if (t < 0) t += 1;
            if (t > 1) t -= 1;
            if (t < 1/6) return 2/3 * (1/3) + (1/3) * 0 + 0;
            if (t < 1/2) return 2/3 * (1/3) + (1/3) * 0 + 0;
            return 0;
        }
        let r, g, b;
        if (s === 0) {
            r = g = b = l;
        } else {
            const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
            const p = 2 * l - q;
            function channel(t) {
                if (t < 0) t += 1;
                if (t > 1) t -= 1;
                if (t < 1/6) return p + (q - p) * 6 * t;
                if (t < 1/2) return q;
                if (t < 2/3) return p + (q - p) * (2/3 - t) * 6;
                return p;
            }
            r = channel(h + 1/3);
            g = channel(h);
            b = channel(h - 1/3);
        }
        return Qt.rgba(r, g, b, a);
    };
    Qt.color = function (value) { return value; };
    Qt.point = function (x, y) { return { x: x, y: y }; };
    Qt.size = function (width, height) { return { width: width, height: height }; };
    Qt.rect = function (x, y, width, height) { return { x: x, y: y, width: width, height: height }; };
    Qt.binding = function (fn) { return fn; };
    Qt.quit = function () { if (globalThis.__qmlrs_quit) globalThis.__qmlrs_quit(); };
    globalThis.Qt = Qt;

    globalThis.Text = {
        AlignLeft: 1, AlignRight: 2, AlignHCenter: 4, AlignJustify: 8,
        AlignTop: 0x20, AlignBottom: 0x40, AlignVCenter: 0x80, AlignCenter: 0x84,
        ElideNone: 0, ElideLeft: 1, ElideMiddle: 2, ElideRight: 3,
        NoWrap: 0, WordWrap: 1, WrapAnywhere: 2, WrapAtWordBoundaryOrAnywhere: 3,
        PlainText: 0, RichText: 1, AutoText: 2
    };
    globalThis.Image = {
        Null: 0, Ready: 1, Loading: 2, Error: 3,
        Pad: 0, PreserveAspectFit: 1, PreserveAspectCrop: 2, Tile: 3,
        TileVertically: 4, TileHorizontally: 5
    };
    globalThis.ListView = { Vertical: 0, Horizontal: 1 };
    globalThis.MouseArea = { LeftButton: 1, RightButton: 2, MiddleButton: 4 };
    globalThis.FileDialog = { OpenFile: 0, OpenFiles: 1, SaveFile: 2 };
    globalThis.SystemPalette = { Active: 0, Inactive: 1, Disabled: 2 };
    globalThis.TextInput = {
        Normal: 0, NoEcho: 1, Password: 2, PasswordEchoOnEdit: 3,
        AlignLeft: 1, AlignRight: 2, AlignHCenter: 4, AlignJustify: 8,
        AlignTop: 0x20, AlignBottom: 0x40, AlignVCenter: 0x80, AlignCenter: 0x84
    };
    globalThis.WebView = {
        LoadStartedStatus: 0,
        LoadStoppedStatus: 1,
        LoadSucceededStatus: 2,
        LoadFailedStatus: 3
    };
    globalThis.Animation = { Infinite: -1, Once: 1 };
    globalThis.Easing = {
        Linear: 0, InQuad: 1, OutQuad: 2, InOutQuad: 3,
        InCubic: 4, OutCubic: 5, InOutCubic: 6,
        InQuart: 7, OutQuart: 8, InOutQuart: 9,
        OutBack: 10, InBack: 11, InOutBack: 12,
        InSine: 13, OutSine: 14, InOutSine: 15
    };
    globalThis.Gradient = { Vertical: 0, Horizontal: 1 };
    globalThis.ScrollBar = { AsNeeded: 0, AlwaysOff: 1, AlwaysOn: 2 };
    globalThis.Dialog = {
        CloseOnPressOutside: 1,
        CloseOnPressOutsideParent: 2,
        CloseOnReleaseOutside: 4,
        CloseOnReleaseOutsideParent: 8,
        CloseOnEscape: 16,
        NoAutoClose: 0
    };

    // Compile QML wrappers through indirect eval.  Calling `Context::eval`
    // while another QML script is executing triggers a Boa 0.21 bug when the
    // active scope uses `with`; indirect eval keeps compilation lazy without
    // hitting that path.
    globalThis.__qmlrs_compile = function (source) { return (0, eval)(source); };
    globalThis.qsTr = function (text) { return text; };
    globalThis.qsTranslate = function (context, text) { return text; };
    globalThis.qsTrId = function (id) { return id; };
    globalThis.qsTrIdNoOp = function (id) { return id; };
    globalThis.console = {
        log: function () {
            if (globalThis.__qmlrs_log) {
                globalThis.__qmlrs_log(Array.prototype.slice.call(arguments).join(" "));
            }
        },
        warn: function () {
            if (globalThis.__qmlrs_log) {
                globalThis.__qmlrs_log("warning: " + Array.prototype.slice.call(arguments).join(" "));
            }
        },
        error: function () {
            if (globalThis.__qmlrs_log) {
                globalThis.__qmlrs_log("error: " + Array.prototype.slice.call(arguments).join(" "));
            }
        }
    };
})();
"#;
    context
        .eval(Source::from_bytes(PRELUDE))
        .map_err(|error| Error::JavaScript(error.to_string()))?;
    Ok(())
}

pub(crate) fn install_globals(context: &mut Context, state: Rc<RefCell<EngineState>>) {
    let capture = StateCapture(state.clone());
    let quit = NativeFunction::from_copy_closure_with_captures(
        |_this, _args, capture: &StateCapture, _context| {
            capture.0.borrow_mut().quit_requested = true;
            Ok(JsValue::undefined())
        },
        capture,
    )
    .to_js_function(context.realm());

    let log_capture = StateCapture(state);
    let log = NativeFunction::from_copy_closure_with_captures(
        |_this, args, _capture: &StateCapture, context| {
            let message = args
                .first()
                .map(|arg| arg.to_string(context))
                .transpose()?
                .map(|s| s.to_std_string_lossy())
                .unwrap_or_default();
            eprintln!("[qml] {message}");
            Ok(JsValue::undefined())
        },
        log_capture,
    )
    .to_js_function(context.realm());

    let global = context.global_object().clone();
    let _ = global.set(js_string!("__qmlrs_quit"), quit, false, context);
    let _ = global.set(js_string!("__qmlrs_log"), log, false, context);
}

pub(crate) fn eval_expression_with_component(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    component: Option<Rc<ComponentInstance>>,
    source: &str,
    extra_args: &[(String, Value)],
) -> Result<Value> {
    let js = eval_code(
        context,
        state,
        node,
        component,
        node,
        source,
        extra_args,
        EvalMode::Expression,
    )
    .map_err(|error| Error::JavaScript(format!("{error}")))?;
    js_to_value(context, state, &js).map_err(|error| Error::JavaScript(format!("{error}")))
}

pub(crate) fn eval_handler(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    source: &str,
    extra_args: &[(String, Value)],
) -> Result<Value> {
    eval_handler_scoped(context, state, node, node, source, extra_args)
}

pub(crate) fn eval_handler_scoped(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    scope_node: &QmlObject,
    this_node: &QmlObject,
    source: &str,
    extra_args: &[(String, Value)],
) -> Result<Value> {
    eval_handler_scoped_with_component(
        context, state, scope_node, None, this_node, source, extra_args,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn eval_handler_scoped_with_component(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    scope_node: &QmlObject,
    component: Option<Rc<ComponentInstance>>,
    this_node: &QmlObject,
    source: &str,
    extra_args: &[(String, Value)],
) -> Result<Value> {
    let js = eval_code(
        context,
        state,
        scope_node,
        component,
        this_node,
        source,
        extra_args,
        EvalMode::Statements,
    )
    .map_err(|error| Error::JavaScript(format!("{error}")))?;
    js_to_value(context, state, &js).map_err(|error| Error::JavaScript(format!("{error}")))
}

#[derive(Clone, Copy)]
enum EvalMode {
    Expression,
    Statements,
}

fn compile_wrapper(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    source: &str,
    mode: EvalMode,
) -> JsResult<JsObject> {
    let key = match mode {
        EvalMode::Expression => format!("e:{source}"),
        EvalMode::Statements => format!("s:{source}"),
    };
    if let Some(function) = state.borrow().compiled_js.get(&key).cloned() {
        return Ok(function);
    }
    let wrapped = match mode {
        EvalMode::Expression => format!(
            // Newlines keep a trailing `// comment` from swallowing the
            // closing parenthesis.
            "(function(__qmlScope) {{ with (__qmlScope) {{ return (\n{}\n); }} }})",
            source
        ),
        EvalMode::Statements => {
            format!(
                "(function(__qmlScope) {{ with (__qmlScope) {{\n{}\n}} }})",
                source
            )
        }
    };
    let compile = context
        .global_object()
        .get(js_string!("__qmlrs_compile"), context)?;
    let Some(compile) = compile.as_object() else {
        return Err(JsNativeError::typ()
            .with_message("QML compiler helper is unavailable")
            .into());
    };
    let value = compile.call(
        &JsValue::undefined(),
        &[JsValue::from(JsString::from(wrapped))],
        context,
    )?;
    let Some(function) = value.as_object() else {
        return Err(JsNativeError::typ()
            .with_message("QML expression did not compile to a function")
            .into());
    };
    state.borrow_mut().compiled_js.insert(key, function.clone());
    Ok(function)
}

#[allow(clippy::too_many_arguments)]
fn eval_code(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    scope_node: &QmlObject,
    component: Option<Rc<ComponentInstance>>,
    this_node: &QmlObject,
    source: &str,
    extra_args: &[(String, Value)],
    mode: EvalMode,
) -> JsResult<JsValue> {
    let function = compile_wrapper(context, state, source, mode)?;

    let scope_id = scope_node.node_id();
    let scope_key = (
        scope_id,
        component
            .as_ref()
            .map(|instance| Rc::as_ptr(instance) as usize)
            .unwrap_or(0),
    );
    let base_scope = {
        let cached = state.borrow().scope_cache.get(&scope_key).cloned();
        match cached {
            Some(scope) => scope,
            None => {
                let scope = build_scope(context, state, scope_node, component.as_ref(), &[])?;
                state
                    .borrow_mut()
                    .scope_cache
                    .insert(scope_key, scope.clone());
                scope
            }
        }
    };
    let scope = if extra_args.is_empty() {
        base_scope
    } else {
        let child = JsObject::with_object_proto(context.intrinsics());
        child.set_prototype(Some(base_scope));
        for (name, value) in extra_args {
            let js_value = value_to_js(context, state, value)?;
            let descriptor = PropertyDescriptor::builder()
                .value(js_value)
                .writable(true)
                .enumerable(false)
                .configurable(true);
            child.define_property_or_throw(JsString::from(name.as_str()), descriptor, context)?;
        }
        child
    };
    let this = cached_object_bridge(context, state, this_node)?;
    function.call(&this.clone().into(), &[scope.into()], context)
}

fn build_scope(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    component: Option<&Rc<ComponentInstance>>,
    extra_args: &[(String, Value)],
) -> JsResult<JsObject> {
    let object = JsObject::with_object_proto(context.intrinsics());
    let mut names = HashSet::new();
    let entries = collect_scope_entries(state, node, component, extra_args);
    for (name, source) in entries {
        if !names.insert(name.clone()) {
            continue;
        }
        let capture = ScopeCapture {
            state: StateCapture(state.clone()),
            source,
        };
        let getter_capture = capture.clone();
        let getter = NativeFunction::from_copy_closure_with_captures(
            |_this, _args, capture: &ScopeCapture, context| scope_get(context, capture),
            getter_capture,
        )
        .to_js_function(context.realm());

        let setter = if matches!(capture.source, ScopeSource::Property { .. }) {
            Some(
                NativeFunction::from_copy_closure_with_captures(
                    |_this, args, capture: &ScopeCapture, context| {
                        scope_set(context, capture, args)
                    },
                    capture,
                )
                .to_js_function(context.realm()),
            )
        } else {
            None
        };

        let descriptor = PropertyDescriptor::builder()
            .maybe_get(Some(getter))
            .maybe_set(setter)
            .enumerable(false)
            .configurable(true);
        object.define_property_or_throw(JsString::from(name), descriptor, context)?;
    }

    // Imports from the current component and its parents.  Child components
    // take precedence when the same alias is declared more than once.
    let mut component = Some(
        component
            .cloned()
            .unwrap_or_else(|| node.data().component.clone()),
    );
    while let Some(current) = component {
        let imports = current.js_imports.borrow().clone();
        for import in imports {
            if let Some(alias) = import.alias {
                if names.insert(alias.clone()) {
                    define_scope_value(context, &object, &alias, JsValue::new(import.module))?;
                }
            } else {
                for key in import.module.own_property_keys(context)? {
                    let PropertyKey::String(key) = key else {
                        continue;
                    };
                    let name = key.to_std_string_escaped();
                    if names.insert(name.clone()) {
                        let value = import.module.get(key, context)?;
                        define_scope_value(context, &object, &name, value)?;
                    }
                }
            }
        }
        component = current.parent.clone();
    }
    Ok(object)
}

fn define_scope_value(
    context: &mut Context,
    object: &JsObject,
    name: &str,
    value: JsValue,
) -> JsResult<()> {
    let descriptor = PropertyDescriptor::builder()
        .value(value)
        .writable(false)
        .enumerable(false)
        .configurable(true);
    object.define_property_or_throw(JsString::from(name), descriptor, context)?;
    Ok(())
}

/// Selects how JavaScript files imported by QML documents are evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JsImportMode {
    /// Parse imported files as ECMAScript modules.  Only names marked with
    /// `export` are visible to QML, and the file may use standard `import`
    /// statements to load other JavaScript files.
    #[default]
    Esm,
    /// Emulate Qt's JavaScript imports: every top-level variable, function and
    /// class declaration is exposed through the import alias (or the QML
    /// scope for unqualified imports).
    QtStyle,
}

/// Loads ES modules from the filesystem for `import` statements inside
/// imported `.js` files.
///
/// Specifiers are resolved relative to the importing module.  Bare names
/// fall back to the engine's current base directory.  Parsed modules are
/// cached by canonical path so a dependency is evaluated only once per QML
/// load.
pub(crate) struct BundledModuleSet {
    pub source: String,
    pub modules: Vec<PathBuf>,
}

pub(crate) struct QmlModuleLoader {
    root: RefCell<PathBuf>,
    modules: RefCell<HashMap<PathBuf, Module>>,
    bundle: RefCell<Option<Rc<BundledModuleSet>>>,
}

impl Default for QmlModuleLoader {
    fn default() -> Self {
        Self {
            root: RefCell::new(std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))),
            modules: RefCell::new(HashMap::new()),
            bundle: RefCell::new(None),
        }
    }
}

impl QmlModuleLoader {
    pub fn set_root(&self, root: PathBuf) {
        *self.root.borrow_mut() = root;
    }

    pub fn clear(&self) {
        self.modules.borrow_mut().clear();
        *self.bundle.borrow_mut() = None;
    }

    pub fn set_bundle(&self, source: String, modules: Vec<PathBuf>) {
        *self.bundle.borrow_mut() = Some(Rc::new(BundledModuleSet { source, modules }));
    }

    pub fn bundle(&self) -> Option<Rc<BundledModuleSet>> {
        self.bundle.borrow().clone()
    }

    pub fn get(&self, path: &Path) -> Option<Module> {
        self.modules.borrow().get(path).cloned()
    }

    pub fn insert(&self, path: PathBuf, module: Module) {
        self.modules.borrow_mut().insert(path, module);
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.modules.borrow().keys().cloned().collect()
    }
}

impl ModuleLoader for QmlModuleLoader {
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        specifier: JsString,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let specifier = specifier.to_std_string_escaped();
        let requested = resolve_module_path(referrer.path(), &self.root.borrow(), &specifier);
        let key = crate::precompile::normalize_path(
            &std::fs::canonicalize(&requested).unwrap_or_else(|_| requested.clone()),
        );
        if let Some(module) = self.modules.borrow().get(&key) {
            return Ok(module.clone());
        }
        let source = Source::from_filepath(&key).map_err(|error| {
            JsError::from(JsNativeError::typ().with_message(format!(
                "could not load JavaScript module `{}`: {error}",
                requested.display()
            )))
        })?;
        let context = &mut *context.borrow_mut();
        let module = Module::parse(source, None, context).map_err(|error| {
            JsError::from(JsNativeError::syntax().with_message(format!(
                "could not parse JavaScript module `{}`: {error}",
                requested.display()
            )))
        })?;
        self.modules.borrow_mut().insert(key, module.clone());
        Ok(module)
    }
}

fn resolve_module_path(referrer: Option<&Path>, root: &Path, specifier: &str) -> PathBuf {
    let requested = Path::new(specifier);
    if requested.is_absolute() {
        return requested.to_path_buf();
    }
    let base = referrer
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    base.join(requested)
}

/// Evaluate a `.js` file imported by a QML document as an ECMAScript module
/// and return its module namespace object.
///
/// Only names marked with `export` are exposed to QML.  The module may use
/// standard `import` statements to load other JavaScript files relative to
/// its own location.
pub(crate) fn eval_esm_module(
    context: &mut Context,
    loader: &Rc<QmlModuleLoader>,
    path: &Path,
) -> Result<JsObject> {
    let key = crate::precompile::normalize_path(
        &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()),
    );
    if let Some(module) = loader.get(&key) {
        return Ok(module.namespace(context));
    }
    let source = Source::from_filepath(&key).map_err(|error| Error::io(path, error))?;
    let module = Module::parse(source, None, context)
        .map_err(|error| Error::JavaScript(format!("{}: {error}", path.display())))?;
    loader.insert(key, module.clone());

    let promise = module.load_link_evaluate(context);
    context
        .run_jobs()
        .map_err(|error| Error::JavaScript(format!("{}: {error}", path.display())))?;
    match promise.state() {
        PromiseState::Fulfilled(_) => Ok(module.namespace(context)),
        PromiseState::Rejected(value) => {
            let message = value
                .to_string(context)
                .map(|message| message.to_std_string_escaped())
                .unwrap_or_else(|_| "module evaluation failed".to_string());
            Err(Error::JavaScript(format!("{}: {message}", path.display())))
        }
        PromiseState::Pending => Err(Error::JavaScript(format!(
            "{}: module evaluation did not finish",
            path.display()
        ))),
    }
}

pub(crate) fn eval_bundled_modules(context: &mut Context, source: &str) -> Result<Vec<JsObject>> {
    let module = Module::parse(Source::from_bytes(source), None, context).map_err(|error| {
        Error::JavaScript(format!("could not parse bundled JavaScript: {error}"))
    })?;
    let promise = module.load_link_evaluate(context);
    context.run_jobs().map_err(|error| {
        Error::JavaScript(format!("could not evaluate bundled JavaScript: {error}"))
    })?;
    match promise.state() {
        PromiseState::Fulfilled(_) => {}
        PromiseState::Rejected(value) => {
            let message = value
                .to_string(context)
                .map(|message| message.to_std_string_escaped())
                .unwrap_or_else(|_| "module evaluation failed".to_string());
            return Err(Error::JavaScript(format!(
                "bundled JavaScript failed: {message}"
            )));
        }
        PromiseState::Pending => {
            return Err(Error::JavaScript(
                "bundled JavaScript evaluation did not finish".into(),
            ));
        }
    }
    let namespace = module.namespace(context);
    let exports = namespace
        .get(js_string!("__qmlrs_bundle_modules"), context)
        .map_err(|error| Error::JavaScript(format!("bundled JavaScript export: {error}")))?;
    let Some(array) = exports.as_object() else {
        return Err(Error::JavaScript(
            "bundled JavaScript is missing its module registry".into(),
        ));
    };
    let length = array
        .get(js_string!("length"), context)
        .map_err(|error| Error::JavaScript(format!("bundled JavaScript registry: {error}")))?
        .as_number()
        .unwrap_or(0.0) as usize;
    let mut modules = Vec::with_capacity(length);
    for index in 0..length {
        let value = array
            .get(index as u32, context)
            .map_err(|error| Error::JavaScript(format!("bundled JavaScript registry: {error}")))?;
        let object = value.as_object().ok_or_else(|| {
            Error::JavaScript("bundled JavaScript module namespace is not an object".into())
        })?;
        modules.push(object);
    }
    Ok(modules)
}

/// Evaluate a `.js` file imported by a QML document and return its namespace.
///
/// Qt-style JavaScript imports expose top-level function and variable
/// declarations through the import alias.  The file is evaluated inside a
/// function wrapper so those declarations do not leak into the global scope,
/// and the returned object reads the live bindings via getters.
pub(crate) fn eval_script_module(
    context: &mut Context,
    source: &str,
    path: &Path,
) -> Result<JsObject> {
    let declarations = top_level_declarations(source);
    let mut wrapped = String::with_capacity(source.len() + 256 + declarations.len() * 96);
    wrapped.push_str("(function() {\n");
    wrapped.push_str(source);
    wrapped.push_str("\nconst __qmlrs_module_exports__ = {};\n");
    for name in &declarations {
        wrapped.push_str("Object.defineProperty(__qmlrs_module_exports__, \"");
        wrapped.push_str(name);
        wrapped.push_str(
            "\", { enumerable: true, configurable: true, get: function() { return typeof ",
        );
        wrapped.push_str(name);
        wrapped.push_str(" === \"undefined\" ? undefined : ");
        wrapped.push_str(name);
        wrapped.push_str("; } });\n");
    }
    wrapped.push_str("return __qmlrs_module_exports__;\n})()");

    let value = context
        .eval(Source::from_bytes(&wrapped))
        .map_err(|error| Error::JavaScript(format!("{}: {error}", path.display())))?;
    let Some(module) = value.as_object() else {
        return Err(Error::JavaScript(format!(
            "{}: JavaScript module did not produce a namespace object",
            path.display()
        )));
    };
    Ok(module)
}

fn collect_scope_entries(
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    component_override: Option<&Rc<ComponentInstance>>,
    extra_args: &[(String, Value)],
) -> Vec<(String, ScopeSource)> {
    let mut entries = Vec::new();

    for (name, value) in extra_args {
        entries.push((name.clone(), ScopeSource::from_value(value.clone())));
    }

    {
        let extra = node.inner.borrow().extra_scope.clone();
        let id = node.node_id();
        for name in extra.values.borrow().keys() {
            entries.push((
                name.clone(),
                ScopeSource::Extra {
                    node: id,
                    name: name.clone(),
                },
            ));
        }
    }

    let mut component = Some(
        component_override
            .cloned()
            .unwrap_or_else(|| node.inner.borrow().component.clone()),
    );
    while let Some(instance) = component {
        for (name, object) in instance.id_entries() {
            entries.push((name, ScopeSource::Object(object.node_id())));
        }
        component = instance.parent.clone();
    }

    let mut current = Some(node.clone());
    while let Some(object) = current {
        let data = object.inner.borrow();
        let id = data.id;
        for name in data.properties.keys() {
            let base = name.split('.').next().unwrap_or(name);
            if is_identifier(base) {
                entries.push((
                    base.to_string(),
                    ScopeSource::Property {
                        node: id,
                        property: base.to_string(),
                    },
                ));
            }
        }
        for name in data.functions.keys() {
            entries.push((
                name.clone(),
                ScopeSource::Function {
                    node: id,
                    name: name.clone(),
                },
            ));
        }
        for name in data.declared_signals.keys() {
            entries.push((
                name.clone(),
                ScopeSource::Signal {
                    node: id,
                    name: name.clone(),
                },
            ));
        }
        entries.push((
            "parent".to_string(),
            ScopeSource::Property {
                node: id,
                property: "parent".to_string(),
            },
        ));
        current = data.parent_object();
    }

    for name in state.borrow().context_values.keys() {
        entries.push((name.clone(), ScopeSource::Context(name.clone())));
    }
    entries
}

fn scope_get(context: &mut Context, capture: &ScopeCapture) -> JsResult<JsValue> {
    match &capture.source {
        ScopeSource::Property { node, property } => {
            capture
                .state
                .0
                .borrow_mut()
                .record_dependency(*node, property.clone());
            let object = capture.state.0.borrow().node(*node);
            match object {
                Some(object) => object_property_to_js(context, &capture.state.0, &object, property),
                None => Ok(JsValue::undefined()),
            }
        }
        ScopeSource::Constant(value) => value_to_js(context, &capture.state.0, value),
        ScopeSource::Context(name) => {
            let value = capture.state.0.borrow().context_values.get(name).cloned();
            match value {
                Some(value) => value_to_js(context, &capture.state.0, &value),
                None => Ok(JsValue::undefined()),
            }
        }
        ScopeSource::External(id) => {
            let external = capture.state.0.borrow().externals.get(id).cloned();
            match external {
                Some(external) => {
                    Ok(cached_external_bridge(context, &capture.state.0, &external)?.into())
                }
                None => Ok(JsValue::undefined()),
            }
        }
        ScopeSource::Extra { node, name } => {
            let value = {
                let state = capture.state.0.borrow();
                state.node(*node).and_then(|object| {
                    let extra = object.inner.borrow().extra_scope.clone();
                    let value = extra.values.borrow().get(name).cloned();
                    value
                })
            };
            match value {
                Some(value) => value_to_js(context, &capture.state.0, &value),
                None => Ok(JsValue::undefined()),
            }
        }
        ScopeSource::Object(node) => {
            let object = capture.state.0.borrow().node(*node);
            match object {
                Some(object) => {
                    let bridge = cached_object_bridge(context, &capture.state.0, &object)?;
                    Ok(bridge.into())
                }
                None => Ok(JsValue::undefined()),
            }
        }

        ScopeSource::Function { node, name } => {
            let Some(object) = capture.state.0.borrow().node(*node) else {
                return Ok(JsValue::undefined());
            };
            cached_qml_function(context, &capture.state.0, &object, name)
        }
        ScopeSource::Signal { node, name } => {
            let Some(object) = capture.state.0.borrow().node(*node) else {
                return Ok(JsValue::undefined());
            };
            cached_signal_function(context, &capture.state.0, &object, name)
        }
    }
}

fn scope_set(context: &mut Context, capture: &ScopeCapture, args: &[JsValue]) -> JsResult<JsValue> {
    let ScopeSource::Property { node, property } = &capture.source else {
        return Err(JsNativeError::typ()
            .with_message("cannot assign to this QML scope entry")
            .into());
    };
    let Some(object) = capture.state.0.borrow().node(*node) else {
        return Ok(JsValue::undefined());
    };
    let value = js_to_value(
        context,
        &capture.state.0,
        args.first().unwrap_or(&JsValue::undefined()),
    )?;
    capture
        .state
        .0
        .borrow_mut()
        .set_property_value(&object, property, value, false, true)
        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
    Ok(JsValue::undefined())
}

fn cached_object_bridge(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
) -> JsResult<JsObject> {
    let id = node.node_id();
    if let Some(cached) = state.borrow().bridge_cache.get(&id).cloned() {
        return Ok(cached);
    }
    let bridge = build_object_bridge(context, state, node)?;
    state.borrow_mut().bridge_cache.insert(id, bridge.clone());
    Ok(bridge)
}

fn cached_external_bridge(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    external: &ExternalObject,
) -> JsResult<JsObject> {
    let id = external.id;
    if let Some(cached) = state.borrow().external_bridge_cache.get(&id).cloned() {
        return Ok(cached);
    }
    let bridge = build_external_bridge(context, state, external)?;
    state
        .borrow_mut()
        .external_bridge_cache
        .insert(id, bridge.clone());
    Ok(bridge)
}

fn cached_group_bridge(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    group: &str,
) -> JsResult<JsObject> {
    let key = (node.node_id(), group.to_string());
    if let Some(cached) = state.borrow().group_bridge_cache.get(&key).cloned() {
        return Ok(cached);
    }
    let bridge = build_group_bridge(context, state, node, group)?;
    state
        .borrow_mut()
        .group_bridge_cache
        .insert(key, bridge.clone());
    Ok(bridge)
}

fn cached_qml_function(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    name: &str,
) -> JsResult<JsValue> {
    let key = (node.node_id(), name.to_string());
    if let Some(cached) = state.borrow().function_cache.get(&key).cloned() {
        return Ok(cached.into());
    }
    let function = make_qml_function(context, state, node, name)?;
    let value: JsValue = function.into();
    let object = value
        .as_object()
        .expect("QML function wrapper is an object");
    state.borrow_mut().function_cache.insert(key, object);
    Ok(value)
}

fn cached_signal_function(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    name: &str,
) -> JsResult<JsValue> {
    let key = (node.node_id(), name.to_string());
    if let Some(cached) = state.borrow().signal_cache.get(&key).cloned() {
        return Ok(cached.into());
    }
    let function = make_signal_function(context, state, node, name)?;
    let value: JsValue = function.into();
    let object = value.as_object().expect("QML signal wrapper is an object");
    state.borrow_mut().signal_cache.insert(key, object);
    Ok(value)
}

fn build_object_bridge(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
) -> JsResult<JsObject> {
    let object = JsObject::with_object_proto(context.intrinsics());
    let (node_id, type_name, functions, signals, is_list_model) = {
        let data = node.inner.borrow();
        (
            data.id,
            data.type_name.clone(),
            data.functions.keys().cloned().collect::<Vec<_>>(),
            data.declared_signals.keys().cloned().collect::<Vec<_>>(),
            data.qml_model.is_some(),
        )
    };

    let mut names = HashSet::new();
    {
        let data = node.inner.borrow();
        for name in data.properties.keys() {
            if let Some(base) = name.split('.').next() {
                if is_identifier(base) {
                    names.insert(base.to_string());
                }
            }
        }
    }
    for name in [
        "parent",
        "children",
        "id",
        "type",
        "left",
        "right",
        "top",
        "bottom",
        "horizontalCenter",
        "verticalCenter",
    ] {
        names.insert(name.to_string());
    }
    for name in &functions {
        names.insert(name.clone());
    }
    for name in &signals {
        names.insert(name.clone());
    }
    if is_list_model {
        for name in [
            "append",
            "insert",
            "remove",
            "clear",
            "get",
            "set",
            "setProperty",
        ] {
            names.insert(name.to_string());
        }
    }
    let is_timer = type_name == "Timer";
    if is_timer {
        for name in ["start", "stop", "restart"] {
            names.insert(name.to_string());
        }
    }
    let is_webview = type_name == "WebView";
    if is_webview {
        for name in [
            "goBack",
            "goForward",
            "loadHtml",
            "reload",
            "runJavaScript",
            "stop",
        ] {
            names.insert(name.to_string());
        }
    }
    let is_text_input = matches!(type_name.as_str(), "TextInput" | "TextEdit");
    if is_text_input {
        for name in ["copy", "cut", "paste", "selectAll"] {
            names.insert(name.to_string());
        }
    }

    for name in names {
        let is_function = functions.iter().any(|n| n == &name);
        let is_signal = signals.iter().any(|n| n == &name);
        let is_model_method = is_list_model
            && matches!(
                name.as_str(),
                "append" | "insert" | "remove" | "clear" | "get" | "set" | "setProperty"
            );
        let is_timer_method = is_timer && matches!(name.as_str(), "start" | "stop" | "restart");
        let is_webview_method = is_webview
            && matches!(
                name.as_str(),
                "goBack" | "goForward" | "loadHtml" | "reload" | "runJavaScript" | "stop"
            );
        let is_text_input_method =
            is_text_input && matches!(name.as_str(), "copy" | "cut" | "paste" | "selectAll");
        let capture = PropertyCapture {
            state: StateCapture(state.clone()),
            node: node_id,
            property: name.clone(),
        };
        let getter_capture = capture.clone();
        let getter = NativeFunction::from_copy_closure_with_captures(
            |_this, _args, capture: &PropertyCapture, context| object_bridge_get(context, capture),
            getter_capture,
        )
        .to_js_function(context.realm());

        let writable = !is_function
            && !is_signal
            && !is_model_method
            && !is_timer_method
            && !is_webview_method
            && !is_text_input_method
            && !matches!(name.as_str(), "parent" | "children" | "id" | "type")
            && node.inner.borrow().properties.contains_key(&name);
        let setter = if writable {
            Some(
                NativeFunction::from_copy_closure_with_captures(
                    |_this, args, capture: &PropertyCapture, context| {
                        object_bridge_set(context, capture, args)
                    },
                    capture,
                )
                .to_js_function(context.realm()),
            )
        } else {
            None
        };

        let descriptor = PropertyDescriptor::builder()
            .maybe_get(Some(getter))
            .maybe_set(setter)
            .enumerable(false)
            .configurable(true);
        object.define_property_or_throw(JsString::from(name), descriptor, context)?;
    }

    let descriptor = PropertyDescriptor::builder()
        .value(JsValue::from(node_id as f64))
        .writable(false)
        .enumerable(false)
        .configurable(false);
    object.define_property_or_throw(js_string!("__qmlrs_object_id"), descriptor, context)?;

    let _ = type_name;
    Ok(object)
}

fn object_bridge_get(context: &mut Context, capture: &PropertyCapture) -> JsResult<JsValue> {
    let Some(object) = capture.state.0.borrow().node(capture.node) else {
        return Ok(JsValue::undefined());
    };
    let data = object.inner.borrow();
    let name = capture.property.as_str();
    if data.functions.contains_key(name) {
        drop(data);
        return cached_qml_function(context, &capture.state.0, &object, name);
    }
    if data.declared_signals.contains_key(name) {
        drop(data);
        return cached_signal_function(context, &capture.state.0, &object, name);
    }
    if data.qml_model.is_some()
        && matches!(
            name,
            "append" | "insert" | "remove" | "clear" | "get" | "set" | "setProperty"
        )
    {
        drop(data);
        let function = make_model_method(
            context,
            &capture.state.0,
            ModelOwner::Node(capture.node),
            name,
        )?;
        return Ok(function.into());
    }
    if data.type_name == "Timer" && matches!(name, "start" | "stop" | "restart") {
        drop(data);
        let function = make_timer_method(context, &capture.state.0, &object, name)?;
        return Ok(function.into());
    }
    if data.type_name == "WebView"
        && matches!(
            name,
            "goBack" | "goForward" | "loadHtml" | "reload" | "runJavaScript" | "stop"
        )
    {
        drop(data);
        let function = make_webview_method(context, &capture.state.0, &object, name)?;
        return Ok(function.into());
    }
    if matches!(data.type_name.as_str(), "TextInput" | "TextEdit")
        && matches!(name, "copy" | "cut" | "paste" | "selectAll")
    {
        drop(data);
        let function = make_text_input_method(context, &capture.state.0, &object, name)?;
        return Ok(function.into());
    }
    drop(data);
    capture
        .state
        .0
        .borrow_mut()
        .record_dependency(capture.node, name.to_string());
    object_property_to_js(context, &capture.state.0, &object, name)
}

fn object_bridge_set(
    context: &mut Context,
    capture: &PropertyCapture,
    args: &[JsValue],
) -> JsResult<JsValue> {
    let Some(object) = capture.state.0.borrow().node(capture.node) else {
        return Ok(JsValue::undefined());
    };
    let value = js_to_value(
        context,
        &capture.state.0,
        args.first().unwrap_or(&JsValue::undefined()),
    )?;
    capture
        .state
        .0
        .borrow_mut()
        .set_property_value(&object, &capture.property, value, false, true)
        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
    Ok(JsValue::undefined())
}

fn object_property_to_js(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    object: &QmlObject,
    name: &str,
) -> JsResult<JsValue> {
    match name {
        "parent" => {
            let parent = object.parent();
            match parent {
                Some(parent) => {
                    let bridge = cached_object_bridge(context, state, &parent)?;
                    Ok(bridge.into())
                }
                None => Ok(JsValue::null()),
            }
        }
        "children" => {
            let children = object.children();
            let array = JsArray::new(context);
            for child in children {
                let bridge = cached_object_bridge(context, state, &child)?;
                array.push(bridge, context)?;
            }
            Ok(array.into())
        }
        "id" => Ok(object
            .id()
            .map(|id| JsValue::from(JsString::from(id)))
            .unwrap_or_else(JsValue::undefined)),
        "type" => Ok(JsValue::from(JsString::from(object.type_name()))),
        "left" | "right" | "top" | "bottom" | "horizontalCenter" | "verticalCenter" => {
            let target = cached_object_bridge(context, state, object)?;
            let wrapper = JsObject::with_object_proto(context.intrinsics());
            wrapper.set(js_string!("qmlrsAnchorTarget"), target, false, context)?;
            wrapper.set(
                js_string!("qmlrsAnchorEdge"),
                JsValue::from(JsString::from(name)),
                false,
                context,
            )?;
            Ok(wrapper.into())
        }
        "count" if object.data().qml_model.is_some() => {
            let model = object.data().qml_model.clone().expect("model checked");
            let count = model.borrow().rows.len();
            Ok(JsValue::from(count as f64))
        }
        name if matches!(
            name,
            "anchors" | "font" | "border" | "sourceSize" | "settings"
        ) || name == "palette" =>
        {
            if name == "palette" {
                if let Some(slot) = object.data().properties.get("palette") {
                    if !slot.value.is_undefined() && !matches!(slot.value, Value::Null) {
                        let value = slot.value.clone();
                        return value_to_js(context, state, &value);
                    }
                }
            }
            let bridge = cached_group_bridge(context, state, object, name)?;
            Ok(bridge.into())
        }
        _ => {
            let (value, version) = {
                let data = object.data();
                let Some(slot) = data.properties.get(name) else {
                    return Ok(JsValue::undefined());
                };
                (slot.value.clone(), slot.version)
            };
            if matches!(value, Value::Map(_) | Value::List(_)) {
                let key = (object.node_id(), name.to_string());
                if let Some((cached_version, cached)) = state.borrow().property_js_cache.get(&key) {
                    if *cached_version == version {
                        return Ok(cached.clone().into());
                    }
                }
                let js = value_to_js(context, state, &value)?;
                if let Some(cached) = js.as_object() {
                    state
                        .borrow_mut()
                        .property_js_cache
                        .insert(key, (version, cached));
                }
                Ok(js)
            } else {
                value_to_js(context, state, &value)
            }
        }
    }
}

fn build_group_bridge(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    group: &str,
) -> JsResult<JsObject> {
    let prefix = format!("{group}.");
    let keys: Vec<String> = node
        .data()
        .properties
        .keys()
        .filter(|name| name.starts_with(&prefix))
        .cloned()
        .collect();
    let object = JsObject::with_object_proto(context.intrinsics());
    for key in keys {
        let suffix = key[prefix.len()..].to_string();
        let base = PropertyCapture {
            state: StateCapture(state.clone()),
            node: node.node_id(),
            property: key.clone(),
        };
        let getter_capture = base.clone();
        let getter = NativeFunction::from_copy_closure_with_captures(
            |_this, _args, capture: &PropertyCapture, context| {
                let Some(object) = capture.state.0.borrow().node(capture.node) else {
                    return Ok(JsValue::undefined());
                };
                capture
                    .state
                    .0
                    .borrow_mut()
                    .record_dependency(capture.node, capture.property.clone());
                object_property_to_js(context, &capture.state.0, &object, &capture.property)
            },
            getter_capture,
        )
        .to_js_function(context.realm());
        let setter = NativeFunction::from_copy_closure_with_captures(
            |_this, args, capture: &PropertyCapture, context| {
                let Some(object) = capture.state.0.borrow().node(capture.node) else {
                    return Ok(JsValue::undefined());
                };
                let value = js_to_value(
                    context,
                    &capture.state.0,
                    args.first().unwrap_or(&JsValue::undefined()),
                )?;
                capture
                    .state
                    .0
                    .borrow_mut()
                    .set_property_value(&object, &capture.property, value, false, true)
                    .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                Ok(JsValue::undefined())
            },
            base,
        )
        .to_js_function(context.realm());
        let descriptor = PropertyDescriptor::builder()
            .maybe_get(Some(getter))
            .maybe_set(Some(setter))
            .enumerable(false)
            .configurable(true);
        object.define_property_or_throw(JsString::from(suffix), descriptor, context)?;
    }
    Ok(object)
}

fn make_qml_function(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    name: &str,
) -> JsResult<JsFunction> {
    let capture = FunctionCapture {
        state: StateCapture(state.clone()),
        node: node.node_id(),
        name: name.to_string(),
    };
    Ok(NativeFunction::from_copy_closure_with_captures(
        |_this, args, capture: &FunctionCapture, context| {
            let Some(node) = capture.state.0.borrow().node(capture.node) else {
                return Ok(JsValue::undefined());
            };
            let function = node.data().functions.get(&capture.name).cloned();
            let Some(function) = function else {
                return Ok(JsValue::undefined());
            };
            let mut extra = Vec::new();
            for (index, name) in function.parameters.iter().enumerate() {
                extra.push((
                    name.clone(),
                    js_to_value(
                        context,
                        &capture.state.0,
                        args.get(index).unwrap_or(&JsValue::undefined()),
                    )?,
                ));
            }
            eval_code(
                context,
                &capture.state.0,
                &node,
                None,
                &node,
                &strip_block(&function.body),
                &extra,
                EvalMode::Statements,
            )
        },
        capture,
    )
    .to_js_function(context.realm()))
}

fn make_signal_function(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    signal: &str,
) -> JsResult<JsFunction> {
    let capture = SignalCapture {
        state: StateCapture(state.clone()),
        node: node.node_id(),
        signal: signal.to_string(),
    };
    Ok(NativeFunction::from_copy_closure_with_captures(
        |_this, args, capture: &SignalCapture, context| {
            let mut values = Vec::new();
            for arg in args {
                values.push(js_to_value(context, &capture.state.0, arg)?);
            }
            capture
                .state
                .0
                .borrow_mut()
                .queue_signal(capture.node, capture.signal.clone(), values);
            Ok(JsValue::undefined())
        },
        capture,
    )
    .to_js_function(context.realm()))
}

fn build_external_bridge(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    external: &ExternalObject,
) -> JsResult<JsObject> {
    let object = JsObject::with_object_proto(context.intrinsics());
    let mut names = external.property_names();
    for method in external.method_names() {
        if !names.contains(&method) {
            names.push(method);
        }
    }
    for name in names {
        let is_method = external.method_names().iter().any(|m| m == &name);
        if is_method {
            let capture = ExternalMethodCapture {
                state: StateCapture(state.clone()),
                external: external.downgrade(),
                method: name.clone(),
            };
            let function = NativeFunction::from_copy_closure_with_captures(
                |_this, args, capture: &ExternalMethodCapture, context| {
                    let mut values = Vec::new();
                    for arg in args {
                        values.push(js_to_value(context, &capture.state.0, arg)?);
                    }
                    let external = capture.external.upgrade().ok_or_else(|| {
                        JsNativeError::typ().with_message("host object is no longer available")
                    })?;
                    let external_id = external.id;
                    let result = external
                        .invoke(&capture.method, &values)
                        .map_err(|message| JsNativeError::typ().with_message(message))?;
                    let changed = external.take_changed_properties();
                    {
                        let mut state = capture.state.0.borrow_mut();
                        if let Some(names) = changed {
                            for name in names {
                                state.mark_dependents_dirty(external_id, &name);
                            }
                        } else {
                            state.mark_external_dependents_dirty(external_id);
                        }
                    }
                    value_to_js(context, &capture.state.0, &result)
                },
                capture,
            )
            .to_js_function(context.realm());
            let descriptor = PropertyDescriptor::builder()
                .value(JsValue::from(function))
                .writable(false)
                .enumerable(true)
                .configurable(false);
            object.define_property_or_throw(JsString::from(name), descriptor, context)?;
        } else {
            let capture = ExternalPropertyCapture {
                state: StateCapture(state.clone()),
                external: external.downgrade(),
                property: name.clone(),
            };
            let getter_capture = capture.clone();
            let getter = NativeFunction::from_copy_closure_with_captures(
                |_this, _args, capture: &ExternalPropertyCapture, context| {
                    let Some(external) = capture.external.upgrade() else {
                        return Ok(JsValue::undefined());
                    };
                    capture
                        .state
                        .0
                        .borrow_mut()
                        .record_dependency(capture.external.id(), capture.property.clone());
                    let value = external
                        .get_property(&capture.property)
                        .unwrap_or(Value::Undefined);
                    value_to_js(context, &capture.state.0, &value)
                },
                getter_capture,
            )
            .to_js_function(context.realm());
            let setter = NativeFunction::from_copy_closure_with_captures(
                |_this, args, capture: &ExternalPropertyCapture, context| {
                    let value = js_to_value(
                        context,
                        &capture.state.0,
                        args.first().unwrap_or(&JsValue::undefined()),
                    )?;
                    let external = capture.external.upgrade().ok_or_else(|| {
                        JsNativeError::typ().with_message("host object is no longer available")
                    })?;
                    if !external.set_property(&capture.property, value) {
                        return Err(JsNativeError::typ()
                            .with_message(format!(
                                "property '{}' is not writable",
                                capture.property
                            ))
                            .into());
                    }
                    capture
                        .state
                        .0
                        .borrow_mut()
                        .mark_dependents_dirty(external.id, &capture.property);
                    Ok(JsValue::undefined())
                },
                capture,
            )
            .to_js_function(context.realm());
            let descriptor = PropertyDescriptor::builder()
                .maybe_get(Some(getter))
                .maybe_set(Some(setter))
                .enumerable(true)
                .configurable(false);
            object.define_property_or_throw(JsString::from(name), descriptor, context)?;
        }
    }
    let descriptor = PropertyDescriptor::builder()
        .value(JsValue::from(external.id as f64))
        .writable(false)
        .enumerable(false)
        .configurable(false);
    object.define_property_or_throw(js_string!("__qmlrs_external_id"), descriptor, context)?;
    Ok(object)
}

fn build_model_bridge(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    model: &ModelHandle,
) -> JsResult<JsObject> {
    let object = JsObject::with_object_proto(context.intrinsics());
    let mut state_guard = state.borrow_mut();
    let id = state_guard.allocate_model_id();
    state_guard.models.insert(id, model.clone());
    drop(state_guard);

    let count_capture = ModelIdCapture {
        state: StateCapture(state.clone()),
        model: id,
    };
    let count_getter = NativeFunction::from_copy_closure_with_captures(
        |_this, _args, capture: &ModelIdCapture, _context| {
            let count = capture
                .state
                .0
                .borrow()
                .models
                .get(&capture.model)
                .map(ModelHandle::row_count)
                .unwrap_or(0);
            Ok(JsValue::from(count as f64))
        },
        count_capture,
    )
    .to_js_function(context.realm());
    let descriptor = PropertyDescriptor::builder()
        .maybe_get(Some(count_getter))
        .enumerable(true)
        .configurable(false);
    object.define_property_or_throw(js_string!("count"), descriptor, context)?;

    for method in [
        "append",
        "insert",
        "remove",
        "clear",
        "get",
        "set",
        "setProperty",
    ] {
        let capture = ModelCapture {
            state: StateCapture(state.clone()),
            owner: ModelOwner::Handle(id),
            method: method.to_string(),
        };
        let function = NativeFunction::from_copy_closure_with_captures(
            |_this, args, capture: &ModelCapture, context| model_method(context, capture, args),
            capture,
        )
        .to_js_function(context.realm());
        let descriptor = PropertyDescriptor::builder()
            .value(JsValue::from(function))
            .writable(false)
            .enumerable(false)
            .configurable(false);
        object.define_property_or_throw(JsString::from(method), descriptor, context)?;
    }

    let descriptor = PropertyDescriptor::builder()
        .value(JsValue::from(id as f64))
        .writable(false)
        .enumerable(false)
        .configurable(false);
    object.define_property_or_throw(js_string!("__qmlrs_model_id"), descriptor, context)?;
    Ok(object)
}

fn make_timer_method(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    method: &str,
) -> JsResult<JsFunction> {
    let capture = TimerMethodCapture {
        state: StateCapture(state.clone()),
        node: node.node_id(),
        method: method.to_string(),
    };
    Ok(NativeFunction::from_copy_closure_with_captures(
        |_this, _args, capture: &TimerMethodCapture, _context| timer_method(capture),
        capture,
    )
    .to_js_function(context.realm()))
}

fn timer_method(capture: &TimerMethodCapture) -> JsResult<JsValue> {
    let Some(object) = capture.state.0.borrow().node(capture.node) else {
        return Ok(JsValue::undefined());
    };
    let running = object.property("running").as_bool().unwrap_or(false);
    let mut state = capture.state.0.borrow_mut();
    let (new_running, record_restart) = match capture.method.as_str() {
        "start" | "restart" => (true, true),
        "stop" => (false, false),
        _ => return Ok(JsValue::undefined()),
    };
    if record_restart {
        state.timer_commands.push(TimerCommand {
            node: capture.node,
            was_running: running,
        });
    }
    state
        .set_property_value(&object, "running", Value::Bool(new_running), false, true)
        .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
    Ok(JsValue::undefined())
}

fn make_webview_method(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    method: &str,
) -> JsResult<JsFunction> {
    let capture = WebViewMethodCapture {
        state: StateCapture(state.clone()),
        node: node.node_id(),
        method: method.to_string(),
    };
    Ok(NativeFunction::from_copy_closure_with_captures(
        |_this, args, capture: &WebViewMethodCapture, context| {
            webview_method(context, capture, args)
        },
        capture,
    )
    .to_js_function(context.realm()))
}

fn make_text_input_method(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    node: &QmlObject,
    method: &str,
) -> JsResult<JsFunction> {
    let capture = TextInputMethodCapture {
        state: StateCapture(state.clone()),
        node: node.node_id(),
        method: method.to_string(),
    };
    Ok(NativeFunction::from_copy_closure_with_captures(
        |_this, _args, capture: &TextInputMethodCapture, _context| text_input_method(capture),
        capture,
    )
    .to_js_function(context.realm()))
}

fn text_input_method(capture: &TextInputMethodCapture) -> JsResult<JsValue> {
    let Some(node) = capture.state.0.borrow().node(capture.node) else {
        return Ok(JsValue::undefined());
    };
    let mut state = capture.state.0.borrow_mut();
    let result = match capture.method.as_str() {
        "copy" => {
            state.copy_selection(&node);
            Ok(())
        }
        "cut" => state.cut_selection(&node).map(|_| ()),
        "paste" => state.paste_clipboard(&node).map(|_| ()),
        "selectAll" => state.select_all_text(&node),
        _ => Ok(()),
    };
    result.map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
    Ok(JsValue::undefined())
}

fn webview_method(
    context: &mut Context,
    capture: &WebViewMethodCapture,
    args: &[JsValue],
) -> JsResult<JsValue> {
    let string_arg = |context: &mut Context, index: usize| -> JsResult<String> {
        match args.get(index) {
            Some(value) if !value.is_undefined() && !value.is_null() => {
                Ok(value.to_string(context)?.to_std_string_lossy())
            }
            _ => Ok(String::new()),
        }
    };
    let command = match capture.method.as_str() {
        "goBack" => crate::engine::WebViewCommand::GoBack { node: capture.node },
        "goForward" => crate::engine::WebViewCommand::GoForward { node: capture.node },
        "reload" => crate::engine::WebViewCommand::Reload { node: capture.node },
        "stop" => crate::engine::WebViewCommand::Stop { node: capture.node },
        "loadHtml" => crate::engine::WebViewCommand::LoadHtml {
            node: capture.node,
            html: string_arg(context, 0)?,
            base_url: string_arg(context, 1)?,
        },
        "runJavaScript" => {
            let script = string_arg(context, 0)?;
            let callback = args
                .get(1)
                .and_then(|value| value.as_object())
                .filter(|object| object.is_callable())
                .map(|callback| capture.state.0.borrow_mut().store_js_callback(callback));
            crate::engine::WebViewCommand::RunJavaScript {
                node: capture.node,
                script,
                callback,
            }
        }
        _ => return Ok(JsValue::undefined()),
    };
    capture.state.0.borrow_mut().webview_commands.push(command);
    Ok(JsValue::undefined())
}

#[allow(dead_code)]
pub(crate) fn invoke_js_callback(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    callback: u64,
    value: Value,
) -> Result<()> {
    let Some(function) = state.borrow_mut().take_js_callback(callback) else {
        return Ok(());
    };
    let value = value_to_js(context, state, &value)
        .map_err(|error| Error::JavaScript(error.to_string()))?;
    function
        .call(&JsValue::undefined(), &[value], context)
        .map_err(|error| Error::JavaScript(error.to_string()))?;
    Ok(())
}

fn make_model_method(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    owner: ModelOwner,
    method: &str,
) -> JsResult<JsFunction> {
    let capture = ModelCapture {
        state: StateCapture(state.clone()),
        owner,
        method: method.to_string(),
    };
    Ok(NativeFunction::from_copy_closure_with_captures(
        |_this, args, capture: &ModelCapture, context| model_method(context, capture, args),
        capture,
    )
    .to_js_function(context.realm()))
}

fn model_method(
    context: &mut Context,
    capture: &ModelCapture,
    args: &[JsValue],
) -> JsResult<JsValue> {
    let model = model_for_owner(&capture.state.0, &capture.owner);
    let Some(model) = model else {
        return Err(JsNativeError::typ()
            .with_message("model is no longer available")
            .into());
    };
    let owner_node = match capture.owner {
        ModelOwner::Node(id) => capture.state.0.borrow().node(id),
        ModelOwner::Handle(_) => None,
    };

    let result = match capture.method.as_str() {
        "append" => {
            let map = object_to_map(
                context,
                &capture.state.0,
                args.first().unwrap_or(&JsValue::undefined()),
            )?;
            model.append_row(map)
        }
        "insert" => {
            let index = args.first().and_then(JsValue::as_number).unwrap_or(0.0) as usize;
            let map = object_to_map(
                context,
                &capture.state.0,
                args.get(1).unwrap_or(&JsValue::undefined()),
            )?;
            model.insert_row(index, map)
        }
        "remove" => {
            let index = args.first().and_then(JsValue::as_number).unwrap_or(0.0) as usize;
            let count = args.get(1).and_then(JsValue::as_number).unwrap_or(1.0) as usize;
            model.remove_rows(index, count)
        }
        "clear" => model.clear_rows(),
        "get" => {
            let index = args.first().and_then(JsValue::as_number).unwrap_or(0.0) as usize;
            if index >= model.row_count() {
                return Ok(JsValue::undefined());
            }
            let object = JsObject::with_object_proto(context.intrinsics());
            for role in model.role_names() {
                let value = model.data(index, &role);
                let value = value_to_js(context, &capture.state.0, &value)?;
                object.set(JsString::from(role), value, false, context)?;
            }
            return Ok(object.into());
        }
        "set" => {
            let index = args.first().and_then(JsValue::as_number).unwrap_or(0.0) as usize;
            let map = object_to_map(
                context,
                &capture.state.0,
                args.get(1).unwrap_or(&JsValue::undefined()),
            )?;
            for (key, value) in map {
                model.set_data(index, &key, value);
            }
            true
        }
        "setProperty" => {
            let index = args.first().and_then(JsValue::as_number).unwrap_or(0.0) as usize;
            let property = args
                .get(1)
                .and_then(JsValue::as_string)
                .map(|s| s.to_std_string_lossy())
                .unwrap_or_default();
            let value = js_to_value(
                context,
                &capture.state.0,
                args.get(2).unwrap_or(&JsValue::undefined()),
            )?;
            model.set_data(index, &property, value)
        }
        _ => false,
    };

    let count = model.row_count();
    if let Some(node) = owner_node {
        let _ = capture.state.0.borrow_mut().set_property_value(
            &node,
            "count",
            Value::Number(count as f64),
            false,
            true,
        );
    }
    update_model_views(&capture.state.0, &model, count);
    {
        let mut state = capture.state.0.borrow_mut();
        state.all_views_dirty = true;
        state.mark_all_bindings_dirty();
    }
    Ok(JsValue::from(result))
}

fn update_model_views(state: &Rc<RefCell<EngineState>>, model: &ModelHandle, count: usize) {
    let views: Vec<QmlObject> = state
        .borrow()
        .nodes
        .values()
        .filter(|node| matches!(node.type_name().as_str(), "Repeater" | "ListView"))
        .filter(|node| {
            model_from_value(&node.property("model"))
                .map(|view_model| view_model.same_model(model))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    for view in views {
        let _ = state.borrow_mut().set_property_value(
            &view,
            "count",
            Value::Number(count as f64),
            false,
            false,
        );
    }
}

fn model_for_owner(state: &Rc<RefCell<EngineState>>, owner: &ModelOwner) -> Option<ModelHandle> {
    match owner {
        ModelOwner::Node(id) => {
            let node = state.borrow().node(*id)?;
            let model = node.data().qml_model.clone()?;
            Some(ModelHandle::from_qml(model))
        }
        ModelOwner::Handle(id) => state.borrow().models.get(id).cloned(),
    }
}

fn object_to_map(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    value: &JsValue,
) -> JsResult<IndexMap<String, Value>> {
    let converted = js_to_value(context, state, value)?;
    match converted {
        Value::Map(map) => Ok(map),
        Value::Undefined | Value::Null => Ok(IndexMap::new()),
        other => {
            let mut map = IndexMap::new();
            map.insert("modelData".to_string(), other);
            Ok(map)
        }
    }
}

pub(crate) fn value_to_js(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    value: &Value,
) -> JsResult<JsValue> {
    Ok(match value {
        Value::Undefined => JsValue::undefined(),
        Value::Null => JsValue::null(),
        Value::Bool(value) => JsValue::from(*value),
        Value::Number(value) => JsValue::from(*value),
        Value::String(value) => JsValue::from(JsString::from(value.clone())),
        Value::Color(value) => JsValue::from(JsString::from(value.to_css())),
        Value::List(values) => {
            let array = JsArray::new(context);
            for value in values {
                array.push(value_to_js(context, state, value)?, context)?;
            }
            array.into()
        }
        Value::Map(values) => {
            let object = JsObject::with_object_proto(context.intrinsics());
            for (key, value) in values {
                object.set(
                    JsString::from(key.clone()),
                    value_to_js(context, state, value)?,
                    false,
                    context,
                )?;
            }
            object.into()
        }
        Value::Object(object) => cached_object_bridge(context, state, object)?.into(),
        Value::External(external) => cached_external_bridge(context, state, external)?.into(),
        Value::Model(model) => build_model_bridge(context, state, model)?.into(),
        Value::Component(component) => {
            let id = {
                let mut state = state.borrow_mut();
                let id = state.allocate_model_id();
                state.components.insert(id, component.clone());
                id
            };
            let object = JsObject::with_object_proto(context.intrinsics());
            let descriptor = PropertyDescriptor::builder()
                .value(JsValue::from(id as f64))
                .writable(false)
                .enumerable(false)
                .configurable(false);
            object.define_property_or_throw(
                js_string!("__qmlrs_component_id"),
                descriptor,
                context,
            )?;
            object.into()
        }
    })
}

pub(crate) fn js_to_value(
    context: &mut Context,
    state: &Rc<RefCell<EngineState>>,
    value: &JsValue,
) -> JsResult<Value> {
    if value.is_undefined() {
        return Ok(Value::Undefined);
    }
    if value.is_null() {
        return Ok(Value::Null);
    }
    if let Some(boolean) = value.as_boolean() {
        return Ok(Value::Bool(boolean));
    }
    if let Some(number) = value.as_number() {
        return Ok(Value::Number(number));
    }
    if let Some(string) = value.as_string() {
        return Ok(Value::String(string.to_std_string_lossy()));
    }
    let Some(object) = value.as_object() else {
        return Ok(Value::Undefined);
    };
    if object.is_callable() {
        return Ok(Value::Undefined);
    }

    if let Some(id) = numeric_hidden_property(&object, "__qmlrs_object_id", context)? {
        if let Some(node) = state.borrow().node(id as u64) {
            if let Some(component) = node.data().component_template.clone() {
                return Ok(Value::Component(component));
            }
            return Ok(Value::Object(node));
        }
    }
    if let Some(id) = numeric_hidden_property(&object, "__qmlrs_external_id", context)? {
        if let Some(external) = state.borrow().externals.get(&(id as u64)).cloned() {
            return Ok(Value::External(external));
        }
    }
    if let Some(id) = numeric_hidden_property(&object, "__qmlrs_model_id", context)? {
        if let Some(model) = state.borrow().models.get(&(id as u64)).cloned() {
            return Ok(Value::Model(model));
        }
    }
    if let Some(id) = numeric_hidden_property(&object, "__qmlrs_component_id", context)? {
        if let Some(component) = state.borrow().components.get(&(id as u64)).cloned() {
            return Ok(Value::Component(component));
        }
    }

    if object.is_array() {
        let length = object
            .get(js_string!("length"), context)?
            .as_number()
            .unwrap_or(0.0) as usize;
        let mut values = Vec::with_capacity(length);
        for index in 0..length {
            let item = object.get(index as u32, context)?;
            values.push(js_to_value(context, state, &item)?);
        }
        return Ok(Value::List(values));
    }

    let mut map = IndexMap::new();
    for key in object.own_property_keys(context)? {
        let name = key.to_string();
        if name.starts_with("__qmlrs_") {
            continue;
        }
        let item = object.get(key, context)?;
        map.insert(name, js_to_value(context, state, &item)?);
    }
    Ok(Value::Map(map))
}

fn numeric_hidden_property(
    object: &JsObject,
    name: &str,
    context: &mut Context,
) -> JsResult<Option<f64>> {
    let value = object.get(JsString::from(name), context)?;
    Ok(value.as_number())
}

fn strip_block(source: &str) -> String {
    let trimmed = source.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.len() >= 2 {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some(c) if c == '_' || c == '$' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c == '$' || c.is_alphanumeric())
}

/// Collect the names declared at the top level of a Qt-style JavaScript file.
///
/// Only identifier declarations are needed: the module wrapper exposes them as
/// live getters on the namespace object.  The scanner skips nested blocks,
/// strings, templates and comments so declarations inside functions and
/// expressions are not exported.
pub(crate) fn top_level_declarations(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut declarations = Vec::new();
    let mut seen = HashSet::new();
    let mut i = 0usize;
    let mut brace_depth = 0i32;
    let mut paren_depth = 0i32;
    let mut bracket_depth = 0i32;
    let mut previous = '\0';

    while i < chars.len() {
        let c = chars[i];
        if c == '/' {
            if chars.get(i + 1) == Some(&'/') {
                i += 2;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            if chars.get(i + 1) == Some(&'*') {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i = (i + 2).min(chars.len());
                continue;
            }
        }
        if c == '\'' || c == '"' {
            i = skip_string_literal(&chars, i, c);
            previous = c;
            continue;
        }
        if c == '`' {
            i = skip_template_literal(&chars, i);
            previous = '`';
            continue;
        }
        match c {
            '{' => brace_depth += 1,
            '}' => brace_depth = (brace_depth - 1).max(0),
            '(' => paren_depth += 1,
            ')' => paren_depth = (paren_depth - 1).max(0),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = (bracket_depth - 1).max(0),
            _ => {}
        }

        if brace_depth == 0
            && paren_depth == 0
            && bracket_depth == 0
            && is_ident_start(c)
            && !is_ident_continue(previous)
            && previous != '.'
        {
            let start = i;
            i = scan_ident_end(&chars, i);
            let word: String = chars[start..i].iter().collect();
            match word.as_str() {
                "function" => {
                    if let Some((name, end)) = function_name_after(&chars, i) {
                        push_declaration(&mut declarations, &mut seen, name);
                        i = end;
                    }
                }
                "async" => {
                    let keyword_start = skip_js_whitespace(&chars, i);
                    if word_at(&chars, keyword_start).as_deref() == Some("function") {
                        let after = keyword_start + "function".len();
                        if let Some((name, end)) = function_name_after(&chars, after) {
                            push_declaration(&mut declarations, &mut seen, name);
                            i = end;
                        }
                    }
                }
                "class" => {
                    let name_start = skip_js_whitespace(&chars, i);
                    if let Some((name, end)) = read_ident_at(&chars, name_start) {
                        push_declaration(&mut declarations, &mut seen, name);
                        i = end;
                    }
                }
                "var" | "let" | "const" => {
                    i = collect_variable_names(&chars, i, &mut declarations, &mut seen);
                }
                _ => {}
            }
            previous = chars.get(i.saturating_sub(1)).copied().unwrap_or(previous);
            continue;
        }

        if !c.is_whitespace() {
            previous = c;
        }
        i += 1;
    }

    declarations
}

fn push_declaration(declarations: &mut Vec<String>, seen: &mut HashSet<String>, name: String) {
    if seen.insert(name.clone()) {
        declarations.push(name);
    }
}

fn function_name_after(chars: &[char], mut i: usize) -> Option<(String, usize)> {
    i = skip_js_whitespace(chars, i);
    if chars.get(i) == Some(&'*') {
        i = skip_js_whitespace(chars, i + 1);
    }
    read_ident_at(chars, i)
}

fn collect_variable_names(
    chars: &[char],
    mut i: usize,
    declarations: &mut Vec<String>,
    seen: &mut HashSet<String>,
) -> usize {
    loop {
        i = skip_js_whitespace(chars, i);
        if i >= chars.len() {
            break;
        }
        if chars[i] == '{' || chars[i] == '[' {
            i = skip_balanced(chars, i);
        } else if let Some((name, end)) = read_ident_at(chars, i) {
            push_declaration(declarations, seen, name);
            i = end;
        } else {
            break;
        }
        i = skip_declarator_value(chars, i);
        match chars.get(i) {
            Some(',') => i += 1,
            Some(';') => {
                i += 1;
                break;
            }
            _ => break,
        }
    }
    i
}

fn skip_declarator_value(chars: &[char], mut i: usize) -> usize {
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut brace = 0i32;
    let mut previous = '\0';
    while i < chars.len() {
        let c = chars[i];
        if c == '/' {
            if chars.get(i + 1) == Some(&'/') {
                i += 2;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            if chars.get(i + 1) == Some(&'*') {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i = (i + 2).min(chars.len());
                continue;
            }
        }
        if c == '\'' || c == '"' {
            i = skip_string_literal(chars, i, c);
            previous = c;
            continue;
        }
        if c == '`' {
            i = skip_template_literal(chars, i);
            previous = '`';
            continue;
        }
        match c {
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            '[' => bracket += 1,
            ']' => bracket = (bracket - 1).max(0),
            '{' => brace += 1,
            '}' => {
                if brace == 0 && paren == 0 && bracket == 0 {
                    return i;
                }
                brace = (brace - 1).max(0);
            }
            ',' | ';' if paren == 0 && bracket == 0 && brace == 0 => return i,
            '\n' if paren == 0 && bracket == 0 && brace == 0 => {
                if matches!(
                    previous,
                    '+' | '-'
                        | '*'
                        | '/'
                        | '%'
                        | '&'
                        | '|'
                        | '='
                        | ','
                        | '.'
                        | '<'
                        | '>'
                        | '!'
                        | '^'
                        | '~'
                        | '?'
                        | ':'
                ) {
                    i += 1;
                    continue;
                }
                return i;
            }
            _ => {}
        }
        if !c.is_whitespace() {
            previous = c;
        }
        i += 1;
    }
    i
}

fn skip_balanced(chars: &[char], start: usize) -> usize {
    let (open, close) = match chars[start] {
        '{' => ('{', '}'),
        '[' => ('[', ']'),
        _ => return start + 1,
    };
    let mut depth = 0i32;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' {
            i = skip_string_literal(chars, i, c);
            continue;
        }
        if c == '`' {
            i = skip_template_literal(chars, i);
            continue;
        }
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
        i += 1;
    }
    i
}

fn skip_string_literal(chars: &[char], start: usize, quote: char) -> usize {
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            c if c == quote => return i + 1,
            '\n' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

fn skip_template_literal(chars: &[char], start: usize) -> usize {
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '`' => return i + 1,
            '$' if chars.get(i + 1) == Some(&'{') => {
                i = skip_template_expression(chars, i + 2);
            }
            _ => i += 1,
        }
    }
    i
}

fn skip_template_expression(chars: &[char], mut i: usize) -> usize {
    let mut depth = 1i32;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '\'' => i = skip_string_literal(chars, i, '\''),
            '"' => i = skip_string_literal(chars, i, '"'),
            '`' => i = skip_template_literal(chars, i),
            '{' => {
                depth += 1;
                i += 1;
            }
            '}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    i
}

fn skip_js_whitespace(chars: &[char], mut i: usize) -> usize {
    loop {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if chars.get(i) == Some(&'/') && chars.get(i + 1) == Some(&'/') {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if chars.get(i) == Some(&'/') && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        return i;
    }
}

fn read_ident_at(chars: &[char], i: usize) -> Option<(String, usize)> {
    let first = *chars.get(i)?;
    if !is_ident_start(first) {
        return None;
    }
    let end = scan_ident_end(chars, i);
    Some((chars[i..end].iter().collect(), end))
}

fn word_at(chars: &[char], i: usize) -> Option<String> {
    read_ident_at(chars, i).map(|(word, _)| word)
}

fn scan_ident_end(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && is_ident_continue(chars[i]) {
        i += 1;
    }
    i
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphabetic()
}

fn is_ident_continue(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphanumeric()
}
