# WebView

`qmlrs` implements the Qt WebView QML surface on top of two very different web
engines:

- **Native builds** embed [Servo](https://servo.org/) through the optional
  `webview` Cargo feature. Servo renders each `WebView` into an offscreen
  software OpenGL context, and qmlrs reads the resulting frames back into the
  QML scene.
- **Web builds** (`qmlproject web`) render a `WebView` as an HTML `<iframe>`.

Both backends expose the same QML object tree and the same generated
JavaScript API. The example in `examples/webview` runs on both targets.

```qml
import QtQuick 2.15
import QtWebView 1.15

WebView {
    width: 640
    height: 480
    url: "https://example.com/"
    onLoadingChanged: console.log(loadRequest.status, loadRequest.url)
}
```

`import QtWebView` (any version) and `import QtWebEngine` (any version) are
accepted; `WebView` is provided by the QtQuick scene and input layers.

## Supported QML API

Properties:

- `url`, `loading`, `loadProgress`, `title`
- `canGoBack`, `canGoForward`
- `backgroundColor`, `zoomFactor`, `httpUserAgent`
- `activeFocus`, `activeFocusOnPress`
- `settings.allowFileAccess`, `settings.javaScriptEnabled`,
  `settings.localContentCanAccessFileUrls`, `settings.localStorageEnabled`

Methods:

- `goBack()`, `goForward()`, `reload()`, `stop()`
- `loadHtml(html, baseUrl)`
- `runJavaScript(script, callback)`

Signals:

- `loadingChanged(loadRequest)` (with `url`, `status`, `errorString`)
- `titleChanged(title)`
- `urlChanged(url)`
- `loadProgressChanged(loadProgress)`
- `httpUserAgentChanged(userAgent)`
- `cookieAdded(domain, name)`, `cookieRemoved(domain, name)`

The `WebView` global object exposes `LoadStartedStatus = 0`,
`LoadStoppedStatus = 1`, `LoadSucceededStatus = 2`, and
`LoadFailedStatus = 3`.

## Enabling the native backend

Servo is intentionally not a default feature: it pulls in a large dependency
tree, increases build time substantially, and grows the binary.

- Generated native hosts (`qmlproject run`, `qmlproject build`,
  `qmlproject native-precompiled`) detect `WebView` in the project QML and
  enable the `webview` feature automatically.
- When hosting `qmlrs` directly from Rust, enable it explicitly:

```toml
[dependencies]
qmlrs = { path = "...", features = ["webview"] }
```

- Runtime-free web builds do **not** link Servo; the browser runtime always
  uses `<iframe>`.
- `webview` is only available for non-`wasm32` targets. Application Rust code
  that constructs a `WebView` dynamically at runtime (for example by type name
  in a component or backend) is not detectable by the manifest scanner; enable
  the `webview` feature manually for such hosts.

## Behavioral differences and limitations

The two engines cannot be made perfectly identical. These are the known
differences.

### Rendering and input

| Aspect                    | Native (Servo)                                                                 | Web (`<iframe>`)                                                               |
| ------------------------- | ------------------------------------------------------------------------------ | ------------------------------------------------------------------------------ |
| Compositing               | Offscreen software rendering, read back and uploaded as a QML image each frame | Composited by the browser's own renderer                                       |
| Performance               | CPU-heavy, especially for video/animations; each frame is copied               | Native browser compositing; subject to browser behaviour                       |
| CSS transforms / clipping | Applied by qmlrs to the frame image                                            | Applied by the browser to the iframe element                                   |
| Mouse and wheel input     | Forwarded to Servo; coordinates converted through item transforms              | Handled by the iframe inside the browser DOM                                   |
| Keyboard input            | Basic key press/release forwarded while the WebView has focus                  | Handled by the browser when the iframe has focus                               |
| Cursor shape              | Servo cursor mapped to Qt cursor shapes                                        | Controlled by the browser/iframe content                                       |
| Zoom                      | `zoomFactor` applied by Servo                                                  | `zoomFactor` is not applied to browser iframes (CSS scaling is not equivalent) |

The native backend forwards mouse movement, buttons, wheel deltas, basic key
events and cursor shape changes. IME composition, accessibility trees, native
context menus, downloads, JavaScript dialogs (`alert`/`confirm`/`prompt`
bridges to the host), popup windows, permission prompts, geolocation, devtools
and clipboard integration are not implemented. On the web target those
behaviours come from the surrounding browser, so they may work or prompt the
user.

### Embedding and security

- **`X-Frame-Options` and CSP `frame-ancestors`:** sites that forbid being
  framed load in the native Servo backend but are blocked in a web build's
  `<iframe>`. This is a normal browser security restriction and cannot be
  bypassed by qmlrs.
- **Cross-origin restrictions on the web:** browsers prevent a parent document
  from reading a cross-origin iframe's DOM. As a result, on the web target:
  - `title` is only updated for same-origin documents;
  - `runJavaScript` only works for same-origin documents and otherwise logs a
    warning and returns `undefined`;
  - in-page navigation inside a cross-origin iframe is not visible to the
    `url` property;
  - `win.history.back()`/`forward()` calls can be ignored for cross-origin
    frames. qmlrs maintains its own history stack for URLs assigned through
    QML, `loadHtml`, and `goBack`/`goForward`, but navigations initiated inside
    the embedded page are not added to that stack.
- **`loadHtml` origin semantics:** the web backend assigns HTML to
  `iframe.srcdoc`, so the document inherits the embedding page's origin and
  can access the parent DOM, same-origin storage and cookies. The native
  backend loads a `data:text/html` URL, which gives the document an opaque
  origin. Do not render untrusted HTML with `loadHtml` on the web target.
- **Top-level navigation:** the web iframe is not sandboxed, so embedded pages
  may navigate the top-level browser window. Native Servo cannot navigate the
  host QML window.
- **Network and storage:** native Servo has its own cookie/storage/cache
  handling and does not share them with the regular browser. The web target
  shares cookies and storage with the host origin according to browser rules.
- **Native rendering isolation:** native pages are rendered offscreen and
  only receive the input events forwarded by qmlrs; host clipboard, file
  system, media devices and OS permissions are not bridged.

### `loadHtml`

`loadHtml(html, baseUrl)` renders the supplied HTML immediately. The native
backend encodes it as a `data:text/html` document for Servo, while the web
backend assigns it to `iframe.srcdoc`. Relative URLs are resolved against
`baseUrl` (injected as a `<base>` element) in both backends. The internal
`data:` URL is never exposed through the `url` property; navigating to a new
URL clears the HTML document state.

### `runJavaScript` return values

The native backend converts Servo's JavaScript values into QML values
(`Bool`, `Number`, `String`, `List`, `Map`, `Null`, `Undefined`). On the web
target the callback receives whatever `window.eval` returns in the browser;
DOM objects are live browser objects rather than plain QML maps/strings, and
cross-origin access fails as described above.

### `settings.*` and `httpUserAgent`

These properties are accepted and readable so QML written against Qt WebView
does not fail to load, but their enforcement is engine-dependent:

- The browser backend cannot disable JavaScript, disable storage or change the
  iframe user agent through these properties. Content runs with the browser's
  normal rules for its origin.
- The native Servo backend uses shared Servo preferences. Per-view settings
  such as disabling JavaScript, local storage or file access are not yet
  enforced, and `httpUserAgent` is not forwarded to Servo requests. `cookies`
  signals (`cookieAdded`/`cookieRemoved`) and `httpUserAgentChanged` are
  declared for API compatibility but are not emitted by the current backends.

### Graphics and media support

The native backend builds Servo with a minimal feature set. Complex web
applications relying on WebGL/WebGPU, media playback/codecs, web workers,
service workers, IndexedDB, or advanced WebRTC features may not work natively
even though they work in a full browser iframe. Conversely, browser-only
integration (extensions, native browser UI, page zoom controls) is not
available in Servo.

### Focus and lifecycle

- Clicking a `WebView` with `activeFocusOnPress` (default `true`) gives it
  keyboard focus and emits QML focus updates; clicking other items releases
  it. On the web target focus may also move inside the iframe according to
  browser rules.
- Native web views are created when a `WebView` is present in the scene and
  released when the item is destroyed. The Servo engine is owned by the
  `QmlEngine` and is dropped when the engine is dropped; Servo shutdown runs
  through its own event loop.
- `WebView` frames are not available in headless unit tests without a working
  software OpenGL/Servo environment. Tests can still verify QML properties,
  signal dispatch, generated commands, scene input areas and web `<iframe>`
  behaviour through the Node harness.

## Testing

- `tests/web.rs` feeds a WebView project through the Node DOM harness and
  checks iframe creation, sizing, load status, `loadHtml`, `runJavaScript`,
  stop, history and title updates. It also verifies that generated native and
  precompiled hosts enable the `webview` feature only when needed.
- `tests/webview.rs` covers QML properties, grouped `settings`, signals and
  parameter naming on native builds when the `webview` feature is enabled.
- Unit tests in `src/engine.rs` verify that QML method calls queue the right
  native commands and invoke `runJavaScript` callbacks, and that the scene
  paints the WebView background, frame image and input area.
- The `examples/webview` project is built and smoke-tested for web as part of
  the regular example test suite.
