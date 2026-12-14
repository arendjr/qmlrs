---
name: qmlrs-core-scope
description: Decide whether a feature belongs in the qmlrs runtime core or in an application/example. Use when adding QML types, properties, signals, rendering behaviour, editor helpers, syntax highlighting, themes, or any API that grows the runtime surface.
---

# Keeping qmlrs aligned with Qt and small

`qmlrs` is a compatibility runtime for **Qt QML, QtQuick and QtQml**, not a
framework of its own. Every type, property, signal and enum in the core must
have a counterpart in the Qt modules the project claims to support:

- Qt QML: <https://doc.qt.io/qt-6/qtqml-qmlmodule.html>
- QtQuick: <https://doc.qt.io/qt-6/qtquick-index.html>
- QtQuick.Dialogs (for `FileDialog`)

Application-specific behaviour belongs in the application source, not in
`qmlrs`. Use this skill whenever you are about to add something to
`src/builtins.rs`, `src/scene.rs`, `src/renderer.rs`, `src/engine.rs`,
`src/web/runtime.js`, or the public Rust API.

## Decision procedure

1. **Name the Qt API.** Write down the exact Qt type and property/signal/method
   you are modelling. Link the Qt documentation page. If there is no matching
   Qt API, stop: the feature does not belong in the core.
2. **Check the browser equivalent.** Native and web are both first-class
   targets. A core addition must be reproducible by `src/web/runtime.js` using
   DOM/CSS (or be explicitly documented as a native-only limitation of a Qt
   feature, like WGSL `ShaderEffect`).
3. **Prefer standard QML.** Most behaviour should be expressed in `.qml`
   components. Repetition is fine; runtime surface is not.
4. **Prefer an application backend.** Rust models, file I/O, document state,
   preview rendering and editor commands belong in the project's `backend.rs`
   and are exposed through `QObject`/`ListModel` + `BackendHost`.
5. **Prefer an application component.** A custom widget, editor, syntax
   highlighter, theme picker or design-studio tile belongs in the project's
   `components.rs`, registered through `ComponentHost` and declared as
   `components = "components.rs"` in `qml-project.toml`.
6. **When in doubt, leave it out.** A smaller core is easier to keep
   Qt-compatible, faster to start, and smaller on the web.

## Red flags

- A built-in property that Qt does not expose (for example
  `syntaxHighlighter`, `visibleTop` or `visibleHeight` on `TextEdit`).
- Editor/design-studio concepts in the runtime: themes, palettes, line
  numbers, minimaps, syntax token kinds, FPS badges.
- A new dependency in `qmlrs` that is only needed by one application.
- A native-only rendering path with no documented web fallback.
- A special case keyed on an application type name or file path.

## Adding a Qt-backed core feature

When the feature genuinely maps to Qt:

1. Update all layers together: `builtins.rs` defaults, `parser`/engine
   property handling, `scene.rs`, `renderer.rs`, `src/web/runtime.js`, and the
   public exports in `src/lib.rs`.
2. Keep the default and enum values identical to Qt. If qmlrs already uses a
   different numeric encoding, document the deviation in `README.md`.
3. Add native tests (`tests/`) and a web harness assertion when behaviour is
   observable in the bundle.
4. Add or update a benchmark when the feature runs per frame or per keystroke.
   Preserve the 120 fps budget (`tests/performance.rs`).
5. Update `README.md` support tables rather than claiming support in passing.

## Validation checklist

After any core or component change:

```sh
cargo fmt --all
cargo test
cargo test --no-default-features
cargo clippy --all-targets --all-features -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --release --test performance -- --ignored --nocapture
cargo run -- native apps/editor
cargo run -- web apps/editor --output target/editor-web
node tests/web/harness.mjs target/editor-web smoke
```

For application-only changes, at minimum run the app's native and web builds
plus the focused tests that cover it.
