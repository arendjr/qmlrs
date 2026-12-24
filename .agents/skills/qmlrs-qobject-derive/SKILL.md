---
name: qmlrs-qobject-derive
description: Use when adding, changing, or converting a Rust backend object exposed to QML. Covers `#[derive(QObject)]` conventions, the private `changed_properties` bitmask, generated setters, and binding invalidation.
---

# Exposing Rust objects to QML with `#[derive(QObject)]`

Prefer `#[derive(QObject)]` over a manual `QObject` implementation. The derive
keeps property names, method dispatch, and change notification consistent across
native and web builds.

## Struct and field attributes

```rust
use qmlrs::{QObject, Value};

#[derive(QObject)]
#[qobject(methods(increment, reset = "resetAll"))]
struct Backend {
    #[qobject(changed_properties)]
    changes: u32,
    count: i64,
    #[qobject(name = "title")]
    label: String,
    #[qobject(readonly)]
    version: String,
    #[qobject(skip)]
    inner: InnerState,
}

impl Backend {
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
```

- Every field is a writable property by default. Use `#[qobject(readonly)]` or
  `#[qobject(skip)]` to exclude it from writes or from QML entirely.
- Field and method names are camel-cased for QML by default (`item_count` →
  `itemCount`, `set_root` → `setRoot`). Rename a property with
  `#[qobject(name = "qmlName")]` or a method with `rust_name = "qmlName"`.
- Use `#[qobject(handle = "todos")]` on an `Rc<RefCell<T>>` field
  (`T: ListModel`) to expose it as a `ModelHandle` property named `todos`. The
  macro generates `mark_todos_changed()`, which directly sets the property's
  change bit. Do not also store a separate `ModelHandle` field.
- Use `#[qobject(object = "child")]` (or bare `#[qobject(object)]`) on an
  `Rc<RefCell<T>>` field (`T: QObject`) to expose it as a read-only nested QML
  object. Bindings through the child depend on the child's own properties, so
  changing `backend.child.qux` does not re-evaluate `backend.child.bar`. The
  generated `set_<field>` replaces the nested object and invalidates bindings
  traversing it; both the native engine and the wasm bridge track nested objects
  weakly so replacing or releasing them drops old children, while QML-held
  references keep the old object alive until released.
- Set the struct-level `name = "..."` only when the QML type name differs from
  the Rust struct name. Never repeat an identical name.
- Expose inherent methods through `methods(rust_name, other = "qmlName")`. Each
  listed method takes `(&mut self, args: &[Value])` and returns
  `Result<Value, String>`.

## `changed_properties` and generated setters

- A struct with at least one writable, object, or handle property must have
  exactly one private unsigned-integer field annotated with
  `#[qobject(changed_properties)]`. By convention this is `changes: u32`; use
  `u64` when more than 32 tracked fields are needed. The field must never be
  public.
- A struct with no writable, object, or handle properties may omit the field,
  but then every field must be `readonly` or `skip`.
- The macro treats the field as a bitmask with one bit per tracked property and
  generates `take_changed_properties()` to return and clear the changed names.
- For every writable field `foo`, the macro generates an `#[inline]` setter
  `set_foo(&mut self, value: T)` that assigns the field and sets its bit.
- **Always mutate exposed fields through the generated setters** in Rust methods
  and helpers. Direct assignment (`self.foo = value`) does not update the
  bitmask, so the engine will not invalidate bindings that read `foo`. Call
  `mark_<qml_name>_changed()` after mutating a handle property's model
  contents.
- After mutating a backend directly from Rust, call
  `engine.notify_external_changed()` so the changed properties are flushed.

## Property types

Readable fields must implement `Clone + Into<Value>`. Writable fields must also
implement `qmlrs::FromValue`. qmlrs implements these for booleans, integers,
floats, strings, `Color`, `Option<T>`, `Vec<T>`, `QmlObject`, and `ModelHandle`.
Implement `FromValue` for application-specific value types.

## Validation

Run at least:

```sh
cargo test --test derive
cargo test --test bindings
cargo test --test nested_objects
cargo test --test web nested_object_web_bundle_invalidates_leaf_properties
cargo test --test editor
cargo clippy --all-targets --all-features -- -D warnings
```
