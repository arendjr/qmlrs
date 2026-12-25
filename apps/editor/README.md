# qmlrs Studio

`qmlrs Studio` is the first-party QML editor application built with qmlrs. The window, component library, editor surface and live preview
are all implemented in QML and hosted by the qmlrs runtime. The interface
uses the runtime's embedded `QtQuick.Controls` components (`ToolButton`,
`TabBar`/`TabButton`, `TextField`, `Menu`/`MenuItem`/`MenuSeparator`,
`ScrollBar`, `Dialog` and friends) rather than bespoke menu, tab and scrollbar
widgets.

## Features

- live previews of QML documents, inferring a preview canvas from child content for components without an explicit size
- code editor for manual control, including syntax highlighting
- hierarchy panel for navigating every component, including zero-size, invisible, as well as non-rendered items such as `MouseArea`
- property editor for geometry, colours, text, fonts and other common properties; edits are applied to the QML source and the preview is refreshed
- custom properties shown above inherited properties with their declared defaults, preview-only value overrides, and a Set default action to commit an updated value to the QML declaration
- component library that inserts into the selected container in the Design view (or at the cursor in Code view)
- light and dark theme
- zoomable design preview with fit-to-view, zoom in/out and default zoom

## Running

From the repository root:

```sh
cargo run -- run apps/editor
```

The application starts empty. Use `File > Open…` (Ctrl+O) to browse with the
runtime-provided `FileDialog`. `File > New` (Ctrl+N) starts an untitled
document. The preview updates automatically as you edit; there is no separate
refresh action.

### Keyboard shortcuts

| Command            | Shortcut     |
| ------------------ | ------------ |
| New                | Ctrl+N       |
| Open…              | Ctrl+O       |
| Save               | Ctrl+S       |
| Save As…           | Ctrl+Shift+S |
| Quit               | Ctrl+Q       |
| Design Mode        | Ctrl+1       |
| Code Mode          | Ctrl+2       |
| Show FPS Counter   | Ctrl+Shift+F |
| Light Theme        | Ctrl+Shift+L |
| Zoom In            | Ctrl+=       |
| Zoom Out           | Ctrl+-       |
| Default Zoom       | Ctrl+Shift+0 |
| Reset Panel Layout | Ctrl+0       |
| About qmlrs Studio | F1           |
| Close open menu    | Escape       |

## Web build

The editor also compiles to a web application. Its shared `backend.rs` and
`components.rs` are built into a wasm bundle by the project compiler:

```sh
cargo run -- web apps/editor --output target/editor-web
```

Live preview rendering requires a native GPU context and is reported as
unavailable in the browser build. The embedded `FileDialog` uses the browser
runtime’s virtual root there, while native builds get full file-system access;
the editor UI, syntax highlighting and editing keep working in both targets.

## Tests

`tests/editor.rs` loads the application, opens a scripted QML file, edits and
saves it, exercises `FileDialog` Open/Save As, switches themes, resizes the
window, renders a preview when a GPU is available, selects nested/layout items
and non-rendered components through the hierarchy, checks hover bounds, applies
anchor presets, opens the colour picker, edits properties and inserts a
component into the selected container. `tests/web.rs` builds the application for
the web target and boots the generated bundle when `wasm32-unknown-unknown` is
installed.

Native development hosts are built with an optimized dev profile, so the
editor stays interactive without a release build. The release-mode benchmarks
in `tests/performance.rs` keep startup, tab switching, editor typing, design
hover and design selection inside the interaction budget. Hover updates only
rebuild when the target component changes:

```sh
cargo test --release --test performance editor_startup_and_tabs_stay_responsive -- --ignored --nocapture
cargo test --release --test performance editor_design_interactions_stay_responsive -- --ignored --nocapture
cargo test --release --test performance editor_typing_sustains_120_fps -- --ignored --nocapture
```

Set `QMLRS_EDITOR_SCREENSHOT=/tmp/editor.png` while running `tests/editor.rs` to
capture a headless PNG of the current application layout. Set
`QMLRS_DESIGN_SCREENSHOT=/tmp/design.png` and
`QMLRS_HOVER_SCREENSHOT=/tmp/hover.png` (while running
`editor_selects_preview_items_and_edits_properties`) to capture the design view
with an active selection or an active preview hover.
