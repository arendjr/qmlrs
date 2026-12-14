# Custom Rust QML components

Applications can define their own QML types without touching the runtime:

```toml
[project]
name = "my-app"
entry = "Main.qml"
backend = "backend.rs"        # optional
components = "components.rs"  # optional
```

```rust
use qmlrs::{ComponentHost, CustomComponent, CustomNode};

pub fn install<H: ComponentHost>(host: &mut H) {
    host.register_component(
        CustomComponent::new("MyWidget")
            .property("title", "Hello")
            .property("width", 200.0)
            .property("height", 80.0)
            .build(|ctx| {
                Ok(CustomNode::new("Rectangle")
                    .property("width", ctx.number("width"))
                    .property("height", ctx.number("height"))
                    .property("color", "#1f6feb")
                    .child(
                        CustomNode::new("Text")
                            .property("x", 8.0)
                            .property("y", 8.0)
                            .property("color", "#ffffff")
                            .property("text", ctx.string("title")),
                    ))
            }),
    );
}
```

See `.agents/skills/qmlrs-core-scope/SKILL.md` for the decision process that
separates Qt-compatible runtime features from application components.

Rules for custom components:

- Emit a tree of **built-in QML types only** (`Item`, `Rectangle`, `Text`,
  `TextEdit`, `Row`, `Column`, `Grid`, `Image`, `MouseArea`, ...). The web
  runtime materialises the same JSON tree, so a custom native renderer or a
  wgpu/WGSL drawing hook cannot be shared cross-platform.
- Property values must be literals (`bool`, number, string, color, list, map).
  They are serialised to JSON and installed directly by the web runtime. Do
  not emit QML objects, models or external handles.
- The component's geometry is a normal `Item`; read it with
  `ctx.number("width")` / `ctx.number("height")` and size the generated root
  explicitly.
- The tree is rebuilt whenever one of the component's QML properties changes.
  Keep builds cheap and render only the visible part of large documents.
- Dynamic QML behaviour (signals, editing state, persistence) belongs in the
  surrounding QML component or the Rust backend, not in the generated tree.
- If the same feature can be written directly in QML with acceptable
  performance, write QML instead.
