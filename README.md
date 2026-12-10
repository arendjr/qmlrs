# qmlrs

A pure-Rust QML runtime and QtQuick-style UI toolkit. It parses `.qml` files,
evaluates JavaScript bindings with [Boa](https://github.com/boa-dev/boa), and
renders a scene with [wgpu](https://wgpu.rs/). **No Qt libraries or Qt-backed
crates are used.**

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

| Type                                                                                                                   | Support                                                                                     |
| ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| `Item`, `FocusScope`                                                                                                   | geometry, visibility, opacity, z-order, clipping, anchors, `rotation`, `scale`, `transform` |
| `Rectangle`                                                                                                            | color, radius, border color/width, linear gradients                                         |
| `Text`                                                                                                                 | shaping, wrapping, alignment, font size/family/bold/italic, color, transforms               |
| `Image`                                                                                                                | PNG/JPEG decoding, aspect fit/crop                                                          |
| `MouseArea`                                                                                                            | press/release/click, hover, containsMouse, pressed (transform-aware)                        |
| `Row`, `Column`, `Grid`                                                                                                | spacing, implicit sizing and child placement                                                |
| `Repeater`                                                                                                             | number, array, QML `ListModel`, and Rust models                                             |
| `ListView`                                                                                                             | vertical delegates, spacing, contentY, clipping, wheel scrolling                            |
| `TextInput`, `TextEdit`                                                                                                | text, placeholder, focus, typing, shaped caret measurement, mouse/keyboard selection        |
| `Timer`                                                                                                                | interval, repeat, running, `onTriggered`                                                    |
| `Window` / `ApplicationWindow`                                                                                         | native window, title, size, background color                                                |
| `Component`                                                                                                            | inline delegate and reusable object templates                                               |
| `Image`                                                                                                                | images loaded relative to the QML component                                                 |
| `NumberAnimation`, `PropertyAnimation`, `ColorAnimation`, `SequentialAnimation`, `ParallelAnimation`, `FrameAnimation` | property animation with easing, delays, loops and measured-FPS helper                       |
| `Rotation`, `Scale`, `Translate`                                                                                       | item transforms, singular or in a `transform` list                                          |
| `Gradient`, `GradientStop`                                                                                             | vertical/horizontal multi-stop rectangle fills                                              |
| `ShaderEffect`                                                                                                         | WGSL fragment shaders with `u.time` and `u.resolution` uniforms                             |
| `State`, `PropertyChanges`, `Transition`, `Behavior`                                                                   | named states, animated state transitions and per-property behavior animations               |
| `QtObject`, `Loader`, `Connections`                                                                                    | registered types; only `QtObject` is behavioral today                                       |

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
properties. When the state changes, previous property changes are restored
(including any bindings that were replaced), and `restoreEntryValues: false`
keeps a change instead.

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
press, release, click, hover and `containsMouse` events in their local space.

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

Implement `QObject` and install an instance as a context object. QML sees live
accessor properties and callable methods:

```rust
use qmlrs::{QObject, QmlEngine, Value};

struct Backend { count: i64 }

impl QObject for Backend {
    fn type_name(&self) -> &'static str { "Backend" }
    fn property_names(&self) -> Vec<String> { vec!["count".into()] }
    fn get_property(&self, name: &str) -> Option<Value> {
        (name == "count").then_some(Value::Number(self.count as f64))
    }
    fn method_names(&self) -> Vec<String> { vec!["increment".into()] }
    fn invoke(&mut self, method: &str, _: &[Value]) -> Result<Value, String> {
        if method == "increment" {
            self.count += 1;
            Ok(Value::Number(self.count as f64))
        } else {
            Err("unknown method".into())
        }
    }
}

let mut engine = QmlEngine::new();
let backend = engine.set_context_object("backend", Backend { count: 0 });
engine.load_str(r#"
    import QtQuick 2.15
    Text { text: "Count: " + backend.count }
"#)?;
```

Mutations made through QML automatically invalidate bindings. Mutations made
directly from Rust should be followed by `engine.notify_external_changed()`.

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

### Rendering and hosting

- `QmlEngine::scene()` builds a renderer-independent scene graph. It is useful
  for tests and custom renderers.
- `HeadlessRenderer` renders a scene into tightly packed RGBA bytes using wgpu.
- `WgpuRenderer` can be embedded in an existing wgpu application.
- `QmlEngine::run()` creates a winit window and runs the event loop.
- Mouse, wheel and basic keyboard input are routed back into QML.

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
  timers, input and the public hosting API.
- `js.rs`: bidirectional QML/JavaScript object bridge, dependency recording
  and ES/Qt-style JavaScript module loading.
- `scene.rs`: layout, anchors, text measurement and scene generation.
- `renderer.rs`: wgpu pipelines, glyph atlas, images and headless readback.
- `window.rs`: winit event loop and surface management.

## Examples

```sh
cargo run --example animations
cargo run --example counter
cargo run --example gallery
cargo run --example gradients
cargo run --example jsimport
cargo run --example shaders
cargo run --example states
cargo run --example texttransforms
cargo run --example todo
cargo run --example transforms
```

The todo example uses a Rust-based `ListModel`
behind a QML `ListView`.

## Performance

The target is a **120 fps frame budget of 8.33 ms**. The runtime keeps that
budget measurable and enforceable:

```sh
# Detailed Criterion benchmarks (static, GPU frame, readback, reactive updates)
cargo bench --bench frame

# Release-mode regression test; fails if p95 exceeds 8.33 ms
cargo test --release --test performance -- --ignored --nocapture
```

The following are measurements from an Intel-based Framework laptop with an i7-1370P processor and integrated graphics:

| Measurement                                        | Time        |
| -------------------------------------------------- | ----------- |
| Reactive full frame (counter + advance + GPU wait) | ~1–2 ms     |
| Reactive p95 in the budget test                    | ~2.8 ms     |
| Feature-example p95 range (release run)            | ~1.3–2.8 ms |
| 120 fps budget                                     | 8.33 ms     |

That leaves substantial headroom at p95; the exact numbers vary with GPU,
driver and system load.

### Binary size

Release builds use a size-oriented profile: fat LTO, a single codegen unit,
`opt-level = "s"`, abort-on-panic, and symbol stripping. On Linux x86-64 the
`jsimport` example is about **12 MB**, down from roughly 30 MB with the previous
thin-LTO profile, while all feature examples still run well inside the 120 fps
budget.

```sh
cargo build --release --example jsimport
ls -lh target/release/examples/jsimport
```

The wgpu dependency enables the native backends (`vulkan`, `gles`, `dx12`,
`metal`) plus the WGSL frontend; the wasm-only `webgpu` feature is not compiled.
Winit keeps its normal X11 and Wayland support. `panic = "abort"` means
release binaries cannot catch panics; downstream workspaces that need
unwinding can override the release profile.

## Tests

There is extensive test coverage in `tests/`.

You can run tests using one of the following commands:

```sh
cargo test
cargo test --no-default-features # excludes renderer
```

## Compatibility status

This is a significant subset of QML, but **not** a full drop-in replacement
for Qt. Full QtQuick compatibility is a very large surface area. In
particular, the following are not yet implemented:

- automatic `State.when` activation (use the `state` property to select states)
- `AnchorChanges`, `ParentChange`, `StateChangeScript` and `State.extend`
- re-applying `PropertyChanges` bindings when their dependencies change while
  the state is already active (they are evaluated when the state is entered)
- `ShaderEffect` clipping (the clip rectangle is stored in the scene but not
  applied to shader output)
- Qt-style binding restoration after an animation ends; animations write to the
  target binding permanently
- `QtQuick.Controls`, `QtQuick.Layouts`, and most specialized QtQuick types
- `qmldir`/plugin modules, package-style bare specifier resolution, and the
  legacy `Qt.include()` function
- reactive QML bindings on imported JavaScript module variables (namespace
  reads are live, but module mutations do not dirty QML bindings)
- model grouping in `DelegateModel`, `ObjectModel` rows, and virtualized
  ListView item reuse
- accessibility, focus traversal, drag/drop, and platform-native dialogs
- rich text, copy/paste clipboard integration, IME input, word double-click
  selection, vertical caret movement, and bidirectional text/grapheme editing

The API and QML coverage are structured to grow without replacing the core
architecture.

## License

[MIT](LICENSE-MIT).
