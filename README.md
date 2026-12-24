# qmlrs

> A pure-Rust QML runtime and web compiler.

This provides a QtQuick-style UI toolkit **without relying on Qt or any C++ code**. UI is defined in `.qml` files and applications can run either natively (using [Boa](https://github.com/boa-dev/boa) for JavaScript interpretation and [wgpu](https://wgpu.rs/) for rendering) or in the browser as a single-page JavaScript application (with an optional WebAssembly bundle if the application contains custom Rust code).

```qml
import QtQuick 2.15

Window {
    width: 480
    height: 320
    color: "#0b1020"

    Text {
        anchors.centerIn: parent
        text: "Hello from QML on Rust"
        color: "white"
        font.pixelSize: 28
    }
}
```

```rust
use qmlrs::{QmlEngine, Result};

fn main() -> Result<()> {
    let mut engine = QmlEngine::new();
    engine.load_file("hello.qml")?;
    engine.run()
}
```

## What is implemented

### QML language

- `import` declarations (QtQuick, QtQml, local component directories and
  JavaScript modules; ES modules by default, Qt-style imports optional)
- Nested object declarations, IDs, child objects, inline `Component` objects
- Property declarations (`property int`, `real`, `bool`, `string`, `color`,
  `url`, `var`, lists, `readonly`, `required`, `default`)
- JavaScript bindings with **dependency tracking**, so only affected bindings
  are re-evaluated
- `id.prop`, `parent`, `children`, grouped properties such as
  `anchors.centerIn`, `font.pixelSize` and `border.width`
- Signal declarations, `onSignal` handlers, property-change handlers, signal
  parameters, and signal emission from JavaScript
- QML functions with parameters and return values
- Inline and file-based components (lookup of `MyType.qml`)
- JS literals, arrays, objects, string methods, `Math`, `JSON`, and the usual
  ECMAScript built-ins provided by Boa
- `Component.onCompleted`
- Multiline bindings and ternary expressions
- Local `ListElement` rows and dynamic `ListModel` methods

### QtQuick surface

| Type                                                                                                                                                                                                                             | Support                                                                                                                                                                                                                                                                                                                                                     |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Item`, `FocusScope`                                                                                                                                                                                                             | geometry, visibility, opacity, z-order, clipping, anchors, `rotation`, `scale`, `transform`                                                                                                                                                                                                                                                                 |
| `Rectangle`                                                                                                                                                                                                                      | color, radius, border color/width, linear gradients                                                                                                                                                                                                                                                                                                         |
| `Text`                                                                                                                                                                                                                           | shaping, wrapping, alignment, font size/family/bold/italic, color, rich-text color spans, transforms                                                                                                                                                                                                                                                        |
| `Image`                                                                                                                                                                                                                          | PNG/JPEG decoding, aspect fit/crop                                                                                                                                                                                                                                                                                                                          |
| `MouseArea`                                                                                                                                                                                                                      | press/release/click, hover, entered/exited, positionChanged, containsMouse, mouseX/mouseY, pressed, cursorShape with `Qt.*Cursor` constants (transform-aware)                                                                                                                                                                                               |
| `Row`, `Column`, `Grid`                                                                                                                                                                                                          | spacing, implicit sizing and child placement                                                                                                                                                                                                                                                                                                                |
| `Repeater`                                                                                                                                                                                                                       | number, array, QML `ListModel`, and Rust models                                                                                                                                                                                                                                                                                                             |
| `ListView`                                                                                                                                                                                                                       | vertical delegates, spacing, contentY, clipping, wheel scrolling                                                                                                                                                                                                                                                                                            |
| `TreeView`                                                                                                                                                                                                                       | vertical tree rows over a flat depth-first model, `indentation`, spacing, clipping, wheel scrolling                                                                                                                                                                                                                                                         |
| `Flickable`                                                                                                                                                                                                                      | `contentX`/`contentY` with clamping, implicit or explicit content extent, drag and wheel scrolling, clipping                                                                                                                                                                                                                                                |
| `TextInput`, `TextEdit`                                                                                                                                                                                                          | text, placeholder, focus, typing, wrapping, shaped caret measurement, mouse/keyboard selection, copy/cut/paste, viewport-limited shaping                                                                                                                                                                                                                    |
| `FileDialog`                                                                                                                                                                                                                     | XDG portal dialog when available, embedded modal browser fallback, `OpenFile`/`SaveFile`                                                                                                                                                                                                                                                                    |
| `WebView`                                                                                                                                                                                                                        | Servo-backed native web view (optional `webview` feature) and `<iframe>` on web; navigation, `loadHtml`, `runJavaScript`, zoom and signals; see [`docs/WEBVIEW.md`](docs/WEBVIEW.md)                                                                                                                                                                        |
| `Timer`                                                                                                                                                                                                                          | interval, repeat, running, `triggeredOnStart`, `start()` / `stop()` / `restart()`                                                                                                                                                                                                                                                                           |
| `Shortcut`                                                                                                                                                                                                                       | `sequence`/`sequences` (Ctrl/Alt/Shift/F-keys), `enabled`, `autoRepeat`, `activated`/`activatedAmbiguously`                                                                                                                                                                                                                                                 |
| `Window` / `ApplicationWindow`                                                                                                                                                                                                   | native window, title, icon, size, background color                                                                                                                                                                                                                                                                                                          |
| `Control`, `Label`, `Button`, `ToolButton`, `RoundButton`, `CheckBox`, `RadioButton`, `Switch`, `Slider`, `ProgressBar`, `ScrollBar`, `TabBar`/`TabButton`, `Menu`/`MenuItem`/`MenuSeparator`, `Dialog`, `TextField`, `TextArea` | embedded Basic-style `QtQuick.Controls` subset: `palette` (including palette maps), `font`, padding, hover/press/checked state, auto-exclusive radio groups, slider drag/step snapping, progress values, scrollbars, tabs, menus and modal dialogs, multiline text area, `clicked`/`toggled`/`moved`/`triggered`/`accepted`/`rejected`, Tab focus traversal |
| `SystemPalette`                                                                                                                                                                                                                  | system colours from KDE `kdeglobals` on native Linux, neutral light fallback elsewhere and `prefers-color-scheme` on web                                                                                                                                                                                                                                    |
| `Component`                                                                                                                                                                                                                      | inline delegate and reusable object templates                                                                                                                                                                                                                                                                                                               |
| `Image`                                                                                                                                                                                                                          | images loaded relative to the QML component                                                                                                                                                                                                                                                                                                                 |
| `NumberAnimation`, `PropertyAnimation`, `ColorAnimation`, `SequentialAnimation`, `ParallelAnimation`, `FrameAnimation`                                                                                                           | property animation with easing, delays, loops and measured-FPS helper                                                                                                                                                                                                                                                                                       |
| `Rotation`, `Scale`, `Translate`                                                                                                                                                                                                 | item transforms, singular or in a `transform` list                                                                                                                                                                                                                                                                                                          |
| `Gradient`, `GradientStop`                                                                                                                                                                                                       | vertical/horizontal multi-stop rectangle fills                                                                                                                                                                                                                                                                                                              |
| `ShaderEffect`                                                                                                                                                                                                                   | WGSL fragment shaders with `u.time` and `u.resolution` uniforms (not yet supported in web builds)                                                                                                                                                                                                                                                           |
| `State`, `PropertyChanges`, `StateChangeScript`, `Transition`, `Behavior`                                                                                                                                                        | named states with `when`/`extend`/scripts, animated transitions and behaviors                                                                                                                                                                                                                                                                               |
| `QtObject`, `Loader`, `Connections`                                                                                                                                                                                              | registered types; only `QtObject` is behavioral today                                                                                                                                                                                                                                                                                                       |

### System theme and QtQuick.Controls

`Control` and `SystemPalette` are built-in types. The embedded
`QtQuick.Controls` types (in `src/qml/controls/`) are plain QML built on
`Control` and use the same palette, font and padding properties as Qt. Native
builds read the active KDE colours and UI font from `kdeglobals` (with
`QMLRS_KDE_CONFIG` overriding the path and `.colors` scheme files used when
only a scheme name is present); other systems get a neutral light palette. The
web runtime selects a dark palette when `prefers-color-scheme: dark` matches.
Controls also accept a palette map (`palette: somePaletteObject`) whose keys
use the Qt panel role names such as `window`, `windowText`, `base`, `button`,
`buttonText`, `text`, `highlight`, `highlightedText` and `accent`.

`RadioButton` buttons sharing a parent are automatically exclusive by default
(`autoExclusive: true`), `Slider` supports horizontal or vertical orientation
with optional `stepSize` snapping, `ProgressBar` is determinate via
`from`/`to`/`value`, and `TextArea` wraps the multiline `TextEdit` with
`placeholderText`, `wrapMode` and selection support. `TabBar`/`TabButton`,
`Menu`/`MenuItem`/`MenuSeparator`, `Dialog` and `ScrollBar` cover the editor
UI, including `open()`/`close()` and dialog `accept()`/`reject()`.

The Controls subset is intentionally small for now. Generic `Popup`, `MenuBar`,
`ComboBox`, `SpinBox`, `ScrollView`, `QtQuick.Layouts`, style injection through
`background`/`contentItem`, attached properties such as `ScrollBar.vertical`,
and icon themes are not implemented; buttons expose `pressed`/`hovered`/`checked`
properties and `clicked`/`toggled` signals, but do not yet expose Qt's separate
`pressed()` and `released()` signals. Theme changes are read when an engine is
created; live reloading and matching KDE's Breeze QML style plugin and window
decorations are follow-up work.

### Font rendering

The native renderer follows the desktop's text configuration so text stays as
crisp as KDE's own UI:

- **Font selection:** the UI font is read from `kdeglobals [General] font`, then
  `kdedefaults/kdeglobals`, Qt's `Trolltech.conf`, XSETTINGS `Gtk/FontName` and
  GTK `gtk-font-name`. `QMLRS_KDE_CONFIG` overrides the `kdeglobals` path and
  `QMLRS_FONT_DPI` overrides the logical DPI (default 96) used to convert point
  sizes to pixels. The runtime generic families (`sans-serif`, `serif`,
  `monospace`) resolve to the desktop's configured fonts with sensible
  fallbacks.
- **Rasterization settings:** hinting, hint style, antialiasing, subpixel order
  and gamma are read from Fontconfig (`/etc/fonts/fonts.conf`, `conf.d`,
  `~/.config/fontconfig/fonts.conf`, `~/.fonts.conf`), XSETTINGS and GTK
  settings. They can be overridden with `QMLRS_TEXT_HINTING` (`none`, `slight`,
  `medium`, `full`), `QMLRS_TEXT_SUBPIXEL` (`none`, `rgb`, `bgr`),
  `QMLRS_TEXT_ANTIALIAS` (`0`/`1`) and `QMLRS_TEXT_GAMMA`.
- **Crisp glyphs:** glyphs are rasterized with swash at their effective physical
  size (display device-pixel ratio multiplied by the item's scale) rather than
  stretched from a smaller bitmap. The glyph atlas stores linear coverage and is
  sampled nearest-neighbour so edges are not blurred by bilinear filtering.
- **Subpixel text:** RGB subpixel antialiasing uses dual-source blending when the
  GPU adapter supports it; otherwise the renderer falls back to grayscale
  antialiasing. Hint styles currently map to swash hinting enabled/disabled,
  because swash does not expose FreeType's separate slight/medium/full hinting
  modes.
- **Fractional scaling:** Wayland fractional scales reported by winit are used
  directly. On X11, `QMLRS_SCALE_FACTOR` takes precedence, followed by
  `GDK_SCALE`/`GDK_DPI_SCALE`, `QT_SCALE_FACTOR` and `Xft.dpi`.

### Animations

`NumberAnimation`, `PropertyAnimation`, `ColorAnimation`, `SequentialAnimation`,
`ParallelAnimation` and `FrameAnimation` are available from QML. They support
`target`, `property`, `from`, `to`, `duration`, `delay`, `loops`
(`Animation.Infinite`), `running`, `paused`, and the common easing curves
(`Easing.Linear`, `InQuad`, `OutCubic`, `InOutBack`, `InOutSine`, and friends).
`FrameAnimation` reports the measured frames per second in its `fps` property,
which is what the animated examples use for their FPS counters.

```qml
Rectangle {
    id: card
    NumberAnimation {
        target: card
        property: "rotation"
        from: -18; to: 18
        duration: 1800
        loops: Animation.Infinite
        easing: Easing.InOutBack
        running: true
    }
}
```

### States, transitions and Behavior

Items have a built-in `state` string. The default state is `""`; assigning a
state name applies the matching `State` from the item's `states` list. Each
`State` contains `PropertyChanges` entries that temporarily override target
properties. While a state is active, its `PropertyChanges` expressions remain
live bindings and re-evaluate when their dependencies change. When the state
changes, previous property changes are restored (including any bindings that
were replaced), and `restoreEntryValues: false` keeps a change instead.

`transitions` select a `Transition` by `from`/`to` (exact names, comma lists,
`"*"`, or `""` for the base state). Changed properties are animated with the
transition's `NumberAnimation`/`ColorAnimation` entries, or with a default
250 ms animation when the transition has no animations. `properties: "x,y"`
and `property: "x"` select which changed properties an animation drives;
animations may also target another object explicitly, and steps inside a
`SequentialAnimation` start after the previous step completes.

`Behavior on <property> { ... }` intercepts assignments to a property, both
from JavaScript and from bindings, and animates from the current value to the
new value using the behavior's animation. Bindings remain intact when the
behavior is triggered by a binding update.

```qml
Rectangle {
    id: box
    x: 10
    Behavior on x {
        NumberAnimation { duration: 250; easing: Easing.OutCubic }
    }

    states: [
        State {
            name: "expanded"
            PropertyChanges { target: box; x: 120; color: "#3ddc97" }
        }
    ]
    transitions: [
        Transition {
            from: "*"; to: "expanded"
            NumberAnimation { property: "x"; duration: 300 }
            ColorAnimation { property: "color"; duration: 300 }
        }
    ]
}
```

### Transforms, gradients and shaders

Items accept `rotation` and `scale` directly, or a singular/list transform:

```qml
Rectangle {
    transform: [
        Rotation { angle: 20; origin.x: 85; origin.y: 85 },
        Translate { x: 12; y: 0 }
    ]
}
```

Scene hit-testing applies the inverse transform, so rotated `MouseArea`s receive
press, release, click, hover, `containsMouse` and `mouseX`/`mouseY` events in
their local space.

`Rectangle` fills may use a `Gradient` with `GradientStop` children; set
`orientation: Gradient.Horizontal` for horizontal gradients. Stops can be
animated with `ColorAnimation`.

`ShaderEffect` renders a rectangle with a WGSL fragment shader supplied through
`fragmentShader`. The runtime provides the vertex entry point `vs_main` and a
prelude with `VsOut { uv, color }`, `u.time`, and `u.resolution` (use
`u.resolution.xy`). User shaders only implement `fs_main`. Pipelines are cached
by shader source.

```qml
ShaderEffect {
    width: 400; height: 300
    fragmentShader: `
        @fragment
        fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
            let wave = 0.5 + 0.5 * sin(in.uv.x * 20.0 + u.time * 2.0);
            return vec4<f32>(in.uv.x, wave, in.uv.y, 1.0);
        }
    `
}
```

### QtQml.Models and Rust models

`ListModel` and `ListElement` work entirely in QML. Rust models implement the
`ListModel` trait, which is the equivalent of `QAbstractListModel`:

```rust
use std::cell::RefCell;
use std::rc::Rc;
use qmlrs::{ListModel, QmlEngine, Value};

struct Todos(Vec<String>);

impl ListModel for Todos {
    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn role_names(&self) -> Vec<String> {
        vec!["title".into()]
    }

    fn data(&self, row: usize, role: &str) -> Value {
        match role {
            "title" => Value::String(self.0[row].clone()),
            _ => Value::Undefined,
        }
    }

    fn set_data(&mut self, row: usize, role: &str, value: Value) -> bool {
        if role == "title" {
            self.0[row] = value.display_string();
            true
        } else {
            false
        }
    }
}

let mut engine = QmlEngine::new();
let todos = Rc::new(RefCell::new(Todos(vec!["Ship it".into()])));
engine.set_context_model("todos", todos.clone());

engine.load_str(r#"
    import QtQuick 2.15
    ListView {
        width: 320; height: 400
        model: todos
        delegate: Text { text: title }
    }
"#)?;

// After mutating the model outside QML:
todos.borrow_mut().0.push("Write docs".into());
engine.notify_models_changed();
```

Roles are available by name in delegates, alongside `index` and `modelData`.

### Rust objects

Derive `QObject` for an annotated struct and install an instance as a context
object. QML sees live accessor properties and callable methods:

```rust
use qmlrs::{QObject, QmlEngine, Value};

#[derive(Default, QObject)]
#[qobject(methods(increment, reset = "resetAll"))]
struct Backend {
    #[qobject(changed_properties)]
    changes: u32,              // private change bitmask
    count: i64,                // property "count"
    #[qobject(name = "title")]
    label: String,             // property "title"
    #[qobject(readonly)]
    version: String,           // visible to QML, but not writable
    #[qobject(skip)]
    inner: InnerState,         // kept private
}

impl Backend {
    // Methods listed in `methods(...)` match `QObject::invoke`.
    fn increment(&mut self, args: &[Value]) -> Result<Value, String> {
        let count = self.count + args.first().and_then(Value::as_i64).unwrap_or(1);
        self.set_count(count);
        Ok(Value::Number(count as f64))
    }

    fn reset(&mut self, _: &[Value]) -> Result<Value, String> {
        self.set_count(0);
        Ok(Value::Undefined)
    }
}

let mut engine = QmlEngine::new();
let backend = engine.set_context_object("backend", Backend::default());
engine.load_str(r#"
    import QtQuick 2.15
    Text { text: "Count: " + backend.count }
"#)?;
```

Every field is exposed unless marked `#[qobject(skip)]`. Rust snake_case field
and method names are camel-cased for QML by default (`item_count` becomes
`itemCount`, `reset_all` becomes `resetAll`); use the explicit rename forms to
override this. Property types must
implement `Clone + Into<Value>` and, when writable, `FromValue`; implementations
for booleans, numbers, strings, colors, options, lists, QML objects and models
are provided. A field annotated with `#[qobject(handle = "todos")]` is exposed
under that property name as a `ModelHandle` built from its `Rc<RefCell<T>>`
value, and gets a generated `mark_todos_changed()` method that sets its change
bit. Similarly, `#[qobject(object = "child")]` exposes an `Rc<RefCell<T>>`
nested `QObject` as a read-only QML object while preserving per-property
binding invalidation through the child; its generated `set_child` setter
replaces the nested object and invalidates bindings that traverse it. Nested
object handles are tracked by both the native engine and the wasm backend
bridge; both keep the same per-property binding invalidation and weak-reference
lifetime semantics.

A struct with any writable, object, or handle property must declare exactly one
private unsigned integer field annotated with `#[qobject(changed_properties)]`; by convention it
is `changes: u32` (use `u64` if more than 32 writable properties are needed).
This field is used as a bitmask by the macro to keep track of changed
properties. For each writable property the macro also generates an `#[inline]`
setter named `set_<field>`; Rust code must use these setters instead of
assigning the field directly so the engine can invalidate the affected bindings.
Structs with only `readonly` and `skip` fields do not need a
`changed_properties` field and do not have an associated setter.

Rust must also call `engine.notify_external_changed()` at some point after
calling any of the setters.

### JavaScript modules

QML documents can import JavaScript files:

```qml
import "js/toolbox.js" as Toolbox
import "js/format.js"

Text { text: Toolbox.describe(count) + formatLabel(count) }
```

Imports are **ES modules by default**. The file may use standard `export` and
`import` statements, and modules can import other JavaScript files relative to
their own location:

```js
// js/curve.js
export function wave(seed) {
  return 0.5 + 0.5 * Math.sin(seed * 0.7);
}

// js/toolbox.js
import { wave } from "./curve.js";
export { wave as phase } from "./curve.js";
export function describe(count) {
  /* ... */
}
```

Only exported names are visible through the alias; omitting `as Alias` adds the
module's exports directly to the component scope. Namespace reads are live, so
state mutated through exported functions is visible immediately.

Qt's script-style imports remain available by switching the engine mode:

```rust
use qmlrs::{JsImportMode, QmlEngine};

let mut engine = QmlEngine::new();
engine.set_js_import_mode(JsImportMode::QtStyle);
```

In `QtStyle` mode every top-level `function`, `class`, `var`, `let` and `const`
declaration is exposed through the alias with live getters, whether or not the
file contains `export` statements.

## Projects

QML projects can be defined using a `qml-project.toml` manifest. The manifest
declares the entry point, import paths and an optional Rust backend:

```toml
[project]
name = "todo"
entry = "Main.qml"
title = "qmlrs — Todo"
icon = "assets/icon.png"     # optional window icon (PNG/JPEG/ICO)
backend = "backend.rs"       # optional shared Rust source
components = "components.rs" # optional application QML types in Rust

[imports]
paths = ["../common"]    # extra QML component search paths

[web]
output = "dist"
minify = false
js-imports = "esm"       # or "qt"
```

This setup allows a QML project to be compiled into a native application as
well as built into a web application. Projects that use `FileDialog` in their
QML automatically enable the `native-dialogs` feature, which links the XDG
Desktop Portal client on Linux; projects without `FileDialog` do not pay for
that dependency.

### Window icons

Window icons can be configured in two places:

- `Window.icon` on the root QML item (for example `Window { icon: "assets/icon.png" }`).
  Relative paths resolve against the QML file's directory and the binding may
  change at runtime.
- `[project] icon` in `qml-project.toml` as the default icon when the QML root does
  not set `Window.icon`. Relative paths resolve against the project directory.

PNG, JPEG and ICO formats are supported.

### Hot reload

Development builds (`debug_assertions` enabled, as used by `qmlproject run`)
watch the entry document, imported QML components and JavaScript modules while
the window is running. Saving a change reloads the QML document in place
without restarting the process; Rust context objects, models and the window
surface are kept. Runtime QML state is rebuilt from the edited files.

Hot reloading is compiled out of release builds (including `--release`) and is
disabled on the web target. Code can also opt out with
`engine.set_hot_reload(false)` or `QMLRS_HOT_RELOAD=0`, poll explicitly with
`engine.poll_hot_reload()`, or force a reload with `engine.reload()`.
Precompiled native builds (see below) embed their QML and are not watched.

Invalid edits are rejected without tearing down the running tree, with the parse
or load error reported through `take_status_message()`/stderr.

### Precompiled native builds

`cargo run -- native-precompiled <project> [--release]` builds the same
generated native host as `native`, but parses every reachable QML file at build
time. All QML components reachable from the entry document, as well as the
reachable JavaScript modules are bundled into a single module and written into a
compact `precompiled.qmlrs` blob, which is included in the executable. This blob
is loaded at runtime without need for any QML parsing.

The generated host also enables only the optional runtime features it needs:
the runtime QML parser is omitted unless a Rust backend can load source at
runtime, and the embedded `FileDialog`/XDG portal bridge and image codecs are
only linked when reachable QML uses `FileDialog` or `Image` (or when the project
provides custom Rust components, which may construct those scene nodes
directly). For example, a precompiled counter executable does not contain the
QML parser, dialog bridge, image decoders or portal client.

### Custom Rust QML components

`components.rs` registers application-defined QML types. A component is an
ordinary item-like object whose declarative subtree is built in Rust:

```rust
use qmlrs::{ComponentHost, CustomComponent, CustomNode};

pub fn install<H: ComponentHost>(host: &mut H) {
    host.register_component(
        CustomComponent::new("Badge")
            .property("count", 0)
            .property("label", "Count")
            .build(|ctx| {
                Ok(CustomNode::new("Rectangle")
                    .property("width", ctx.width())
                    .property("height", ctx.height())
                    .property("color", "#1f6feb")
                    .child(
                        CustomNode::new("Text")
                            .property("x", 8)
                            .property("y", 8)
                            .property("color", "#ffffff")
                            .property("text", format!("{}={}", ctx.string("label"), ctx.number("count"))),
                    ))
            }),
    );
}
```

The same Rust source is compiled into the native host and the wasm host, so
the web build can materialise the same tree with DOM elements. Generated trees
may only contain built-in QML types and literal values; native-only drawing
(such as custom WGSL) is not shareable with the web runtime. The tree is
rebuilt whenever one of the component's properties changes. See
[`docs/CUSTOM_COMPONENTS.md`](docs/CUSTOM_COMPONENTS.md) for the API rules.

When compiling for the web target, the compiler parses every QML file at build
time, resolves file-based components, bundles JavaScript modules into
`project.js`, and emits static files. The web runtime
covers everything except `ShaderEffect`, which falls back to its `color` because
WGSL is not executed by the DOM backend.

Passing `--minify` to the `cargo run -- web` command (or specifying
`minify = true` in the manifest) shrinks the runtime, and the project's
JavaScript and CSS files. Literal `Image.source` paths are copied into the
bundle at build time, preserving their project-relative locations.

Run `cargo run -- --help` for all options.

## Applications

The first-party applications live under `apps/` and are built with the same
`qml-project.toml` toolchain as any other project.

### qmlrs Studio (`apps/editor`)

`qmlrs Studio` is a Qt Design Studio–style QML editor and live previewer built
entirely in QML on top of qmlrs. It includes:

- a Design/Code surface switch with the live preview as the centre view
- click-to-select components in the rendered preview, with selection outlines
- a property editor for geometry, colours, text, fonts and other common Qt properties; edits are written back to the QML source
- component-library tiles that insert into the selected container in Design view (or at the cursor in Code view)
- a project file browser and a collapsible, preview-tile component library
- a line-numbered code editor with QML/JavaScript syntax highlighting, implemented as an application custom component (`apps/editor/components.rs`)
- new/open/save/save-as flows using the runtime-provided `FileDialog`; native builds use the XDG Desktop Portal when present and fall back to the embedded QML dialog
- light and dark themes that flow through every component palette
- a responsive anchored layout that follows the window size
- live preview through `HeadlessRenderer` on a dedicated worker thread, rendered at 2× for crisp HiDPI previews
- an optional FPS counter and a debounced preview while typing

Run it with:

```sh
cargo run -- run apps/editor
```

Its shared `backend.rs` also compiles into a wasm bundle for the web target:

```sh
cargo run -- web apps/editor --output target/editor-web
```

Live preview rendering is native-only; the web build reports that preview is
unavailable and uses a virtual file-system root for `FileDialog`, while the
editor UI and code editing keep working. See
[`apps/editor/README.md`](apps/editor/README.md) for details.

## Examples

Each example directory is a project. You can run them directly as a native app
or build them for web:

```sh
cargo run -- run examples/counter
cargo run -- web examples/counter
```

Available projects: `animations`, `counter`, `gallery`, `gradients`, `jsimport`,
`ownership`, `shaders`, `states`, `texttransforms`, `todo`, `transforms`, and
`webview`.

The todo example uses a Rust `ListModel` and `QObject` backend behind a QML
`ListView`; the same `backend.rs` drives the native engine and the wasm bundle.

The webview example renders an inline HTML page in a `WebView` and demonstrates
navigation, progress, titles, `loadHtml` and `runJavaScript`. Native builds use
Servo; web builds use an `<iframe>`. See
[`docs/WEBVIEW.md`](docs/WEBVIEW.md) for the feature-gating details and the
behavioral differences between the two engines.

## Architecture

```mermaid
graph TD
    A[".qml source"] --> B["QML parser"]
    B --> C["Object tree"]
    C --> D["Boa JavaScript context"]
    D -->|"native accessors"| C
    C --> E["Dependency graph"]
    E --> D
    C --> F["Scene + layout"]
    F --> G["wgpu rectangle/image/shader pipelines"]
    F --> H["cosmic-text shaping + glyph atlas"]
    G --> I["Window or headless texture"]
    H --> I
```

The Rust layers are:

- `parser.rs`: QML declaration parser; JavaScript bodies are preserved as
  source for Boa.
- `engine.rs`: object construction, binding evaluation, signals, repeaters,
  timers, input, application components and the public hosting API.
- `components.rs`: the `CustomComponent`/`CustomNode` API used by
  `components.rs` project sources on native and wasm hosts.
- `richtext.rs`: the small rich-text subset used by `Text` colour spans.
- `js.rs`: bidirectional QML/JavaScript object bridge, dependency recording
  and ES/Qt-style JavaScript module loading.
- `scene.rs`: layout, anchors, text measurement and scene generation.
- `renderer.rs`: wgpu pipelines, glyph atlas, images and headless readback.
- `webview.rs`: native `WebView` runtime backed by Servo and offscreen software
  rendering (optional `webview` feature).
- `window.rs`: winit event loop and surface management.
- `project.rs`: `qml-project.toml` loading plus native/wasm host generation.
- `precompile.rs`: native build-time QML precompiler and embedded-data decoder.
- `web.rs`: build-time QML-to-web compiler and bundle emission.
- `src/web/runtime.js`: the shared browser runtime used by generated bundles.
- `crates/qmlrs-wasm`: generic JSON bridge used by generated wasm backends and
  application components.

### Rendering and hosting

- `QmlEngine::scene()` builds a renderer-independent scene graph. It is useful
  for tests and custom renderers.
- `HeadlessRenderer` renders a scene into tightly packed RGBA bytes using wgpu.
- `WgpuRenderer` can be embedded in an existing wgpu application.
- `QmlEngine::run()` creates a winit window and runs the event loop.
- Mouse, wheel and basic keyboard input are routed back into QML.

## Performance

The target is a **120 fps frame budget of 8.33 ms**. The runtime keeps that
budget measurable and enforceable:

```sh
# Detailed Criterion benchmarks (static, GPU frame, readback, reactive updates)
cargo bench --bench frame

# Release-mode regression test; fails if p95 exceeds 8.33 ms
cargo test --release --test performance -- --ignored --nocapture
```

The following are measurements from an Intel-based Framework laptop with an
i7-1370P processor and integrated graphics:

| Measurement                                        | Time        |
| -------------------------------------------------- | ----------- |
| Reactive full frame (counter + advance + GPU wait) | ~1–2 ms     |
| Reactive p95 in the budget test                    | ~2.8 ms     |
| Feature-example p95 range (release run)            | ~1.3–2.8 ms |
| Editor typing p95 (1100×720, release)              | ~6.8–7.9 ms |
| 120 fps budget                                     | 8.33 ms     |

That leaves substantial headroom at p95; the exact numbers vary with GPU,
driver and system load.

## Tests

There is extensive test coverage in `tests/`.

You can run tests using one of the following commands:

```sh
cargo test
```

The web tests compile real bundles and drive them through a Node-based DOM
harness. They are skipped gracefully when Node is unavailable, and the
Rust-backed web tests (including nested object invalidation and lifetimes) are
skipped when the `wasm32-unknown-unknown` target is not installed.

## Compatibility status

This is a significant subset of QML, but **not** a full drop-in replacement
for Qt. Full QtQuick compatibility is a very large surface area. In
particular, the following are not yet implemented:

- `AnchorChanges` and `ParentChange`
- `ShaderEffect` clipping (the clip rectangle is stored in the scene but not
  applied to shader output)
- full coverage of `QtQuick.Controls` and `QtQuick.Layouts` (only the embedded
  `Control`/`Label`/`Button`/`ToolButton`/`RoundButton`/`CheckBox`/`RadioButton`/
  `Switch`/`Slider`/`ProgressBar`/`ScrollBar`/`TabBar`/`Menu`/`Dialog`/`TextField`/
  `TextArea` subset is available), plus generic popups, `MenuBar`, `ComboBox`,
  icon themes and most specialized QtQuick types
- `qmldir`/plugin modules, package-style bare specifier resolution, and the
  legacy `Qt.include()` function
- reactive QML bindings on imported JavaScript module variables (namespace
  reads are live, but module mutations do not dirty QML bindings)
- model grouping in `DelegateModel`, `ObjectModel` rows, and virtualized
  ListView item reuse
- accessibility, general focus traversal (Tab traversal covers buttons, menus,
  tabs, check boxes, radio buttons, switches and text inputs), drag/drop, and
  platform-native dialogs
- rich text, IME input, word double-click selection, vertical caret movement,
  and bidirectional text/grapheme editing
- web `ShaderEffect` execution (the DOM backend falls back to the declared
  color) and cosmic-text shaping parity in the browser (the web target uses
  browser text measurement and layout)

The API and QML coverage are structured to grow without replacing the core
architecture.

## License

[MIT](LICENSE-MIT).
