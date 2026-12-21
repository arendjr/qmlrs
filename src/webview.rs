//! Native `WebView` support backed by the Servo web engine.
//!
//! Servo renders into an offscreen software OpenGL context.  Every rendered
//! frame is read back and exposed as an [`crate::scene::ImageData`] that the
//! normal wgpu renderer composites into the QML scene.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use dpi::PhysicalSize;
use euclid::{Point2D, Scale};
use servo::{
    CSSPixel, Code, ConsoleLogLevel, Cursor, DeviceIndependentPixel, DeviceIntPoint, DeviceIntRect,
    DevicePixel, EventLoopWaker, InputEvent, JSValue, Key, KeyState, KeyboardEvent, LoadStatus,
    Location, Modifiers, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent,
    RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder,
    WebViewDelegate, WebViewPoint, WheelDelta, WheelEvent, WheelMode,
};
use url::Url;

use crate::error::{Error, Result};
use crate::value::Value;

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

/// A waker shared between Servo and the host event loop.
///
/// Servo may be created while a QML document is loaded, before the winit event
/// loop exists.  The callback can therefore be installed later; until then
/// wake requests are ignored.
pub(crate) struct SharedWaker {
    callback: Arc<Mutex<Option<WakeCallback>>>,
}

impl Default for SharedWaker {
    fn default() -> Self {
        Self {
            callback: Arc::new(Mutex::new(None)),
        }
    }
}

impl Clone for SharedWaker {
    fn clone(&self) -> Self {
        Self {
            callback: self.callback.clone(),
        }
    }
}

impl SharedWaker {
    pub fn set_callback(&self, callback: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.callback.lock() {
            *slot = Some(Arc::new(callback));
        }
    }
}

impl EventLoopWaker for SharedWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        let callback = self
            .callback
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().cloned());
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// Events reported by a Servo web view to the QML engine.
pub(crate) enum WebViewEvent {
    NewFrameReady {
        node: u64,
    },
    UrlChanged {
        node: u64,
        url: String,
    },
    TitleChanged {
        node: u64,
        title: String,
    },
    Progress {
        node: u64,
        progress: i64,
    },
    Loading {
        node: u64,
        status: i64,
        url: String,
        error: String,
    },
    History {
        node: u64,
        can_back: bool,
        can_forward: bool,
    },
    Cursor {
        node: u64,
        shape: u32,
    },
    JavaScriptResult {
        callback: Option<u64>,
        value: Value,
    },
    Console {
        node: u64,
        message: String,
    },
}

/// A rendered frame read back from a web view.
pub(crate) struct WebViewFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

struct WebViewEntry {
    // Field order matters: the web view must be released before the rendering
    // context and Servo.
    view: WebView,
    context: Rc<SoftwareRenderingContext>,
    size: (u32, u32),
    scale: f32,
    visible: bool,
    focused: bool,
    zoom: f32,
    cursor_shape: u32,
    frame_ready: bool,
    /// URL of the `data:` document created by `loadHtml`, while that document
    /// is the one loaded in Servo.
    html_url: Option<String>,
    html_base_url: String,
}

struct ViewDelegate {
    node: u64,
    events: Rc<RefCell<Vec<WebViewEvent>>>,
}

impl WebViewDelegate for ViewDelegate {
    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        self.events.borrow_mut().push(WebViewEvent::UrlChanged {
            node: self.node,
            url: url.to_string(),
        });
    }

    fn notify_page_title_changed(&self, _webview: WebView, title: Option<String>) {
        self.events.borrow_mut().push(WebViewEvent::TitleChanged {
            node: self.node,
            title: title.unwrap_or_default(),
        });
    }

    fn notify_load_status_changed(&self, webview: WebView, status: LoadStatus) {
        let url = webview.url().map(|url| url.to_string()).unwrap_or_default();
        let mut events = self.events.borrow_mut();
        match status {
            LoadStatus::Started => events.push(WebViewEvent::Loading {
                node: self.node,
                status: 0,
                url,
                error: String::new(),
            }),
            LoadStatus::HeadParsed => events.push(WebViewEvent::Progress {
                node: self.node,
                progress: 50,
            }),
            LoadStatus::Complete => events.push(WebViewEvent::Loading {
                node: self.node,
                status: 2,
                url,
                error: String::new(),
            }),
            LoadStatus::Stopped => events.push(WebViewEvent::Loading {
                node: self.node,
                status: 1,
                url,
                error: String::new(),
            }),
        }
    }

    fn notify_history_changed(&self, _webview: WebView, entries: Vec<Url>, current: usize) {
        self.events.borrow_mut().push(WebViewEvent::History {
            node: self.node,
            can_back: current > 0,
            can_forward: current + 1 < entries.len(),
        });
    }

    fn notify_cursor_changed(&self, _webview: WebView, cursor: Cursor) {
        self.events.borrow_mut().push(WebViewEvent::Cursor {
            node: self.node,
            shape: cursor_shape(cursor),
        });
    }

    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.events
            .borrow_mut()
            .push(WebViewEvent::NewFrameReady { node: self.node });
    }

    fn show_console_message(&self, _webview: WebView, _level: ConsoleLogLevel, message: String) {
        self.events.borrow_mut().push(WebViewEvent::Console {
            node: self.node,
            message,
        });
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        self.events.borrow_mut().push(WebViewEvent::Loading {
            node: self.node,
            status: 3,
            url: String::new(),
            error: reason,
        });
    }
}

/// Owns the Servo instance shared by all native web views.
pub(crate) struct WebViewRuntime {
    // Drop order: web views first, then Servo.  Servo's `Drop` spins the event
    // loop until its backend threads shut down.
    entries: HashMap<u64, WebViewEntry>,
    events: Rc<RefCell<Vec<WebViewEvent>>>,
    servo: Servo,
    _waker: SharedWaker,
}

impl WebViewRuntime {
    pub fn new(waker: SharedWaker) -> Result<Self> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        // Let the QML `backgroundColor` show through transparent documents.
        let preferences = servo::Preferences {
            shell_background_color_rgba: [0.0, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        let servo = ServoBuilder::default()
            .preferences(preferences)
            .event_loop_waker(Box::new(waker.clone()))
            .build();
        Ok(Self {
            entries: HashMap::new(),
            events: Rc::new(RefCell::new(Vec::new())),
            servo,
            _waker: waker,
        })
    }

    pub fn spin_event_loop(&self) {
        self.servo.spin_event_loop();
    }

    pub fn create_view(
        &mut self,
        node: u64,
        scale: f32,
        initial_url: &str,
        base_dir: &Path,
    ) -> Result<()> {
        if self.entries.contains_key(&node) {
            return Ok(());
        }
        let context = SoftwareRenderingContext::new(PhysicalSize::new(1, 1)).map_err(|error| {
            Error::runtime(format!(
                "failed to create WebView rendering context: {error:?}"
            ))
        })?;
        let context = Rc::new(context);
        let delegate = Rc::new(ViewDelegate {
            node,
            events: self.events.clone(),
        });
        let rendering_context: Rc<dyn RenderingContext> = context.clone();
        let builder = WebViewBuilder::new(&self.servo, rendering_context)
            .delegate(delegate)
            .hidpi_scale_factor(Scale::<f32, DeviceIndependentPixel, DevicePixel>::new(
                scale,
            ));
        let builder = if let Some(url) = (!initial_url.trim().is_empty())
            .then(|| resolve_url(initial_url, base_dir))
            .flatten()
        {
            builder.url(url)
        } else {
            builder
        };
        let view = builder.build();
        self.entries.insert(
            node,
            WebViewEntry {
                view,
                context,
                size: (1, 1),
                scale,
                visible: true,
                focused: false,
                zoom: 1.0,
                cursor_shape: 0,
                frame_ready: false,
                html_url: None,
                html_base_url: String::new(),
            },
        );
        Ok(())
    }

    pub fn remove_view(&mut self, node: u64) {
        self.entries.remove(&node);
    }

    pub fn has_view(&self, node: u64) -> bool {
        self.entries.contains_key(&node)
    }

    pub fn nodes(&self) -> Vec<u64> {
        self.entries.keys().copied().collect()
    }

    pub fn mark_frame_ready(&mut self, node: u64) {
        if let Some(entry) = self.entries.get_mut(&node) {
            entry.frame_ready = true;
        }
    }

    pub fn paint_ready_frames(&mut self) -> Vec<(u64, WebViewFrame)> {
        let nodes: Vec<u64> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.frame_ready)
            .map(|(node, _)| *node)
            .collect();
        let mut frames = Vec::new();
        for node in nodes {
            if let Some(frame) = self.paint_frame(node) {
                frames.push((node, frame));
            }
        }
        frames
    }

    pub fn resize(&mut self, node: u64, width: u32, height: u32) {
        let Some(entry) = self.entries.get_mut(&node) else {
            return;
        };
        let width = width.max(1);
        let height = height.max(1);
        if entry.size == (width, height) {
            return;
        }
        entry.size = (width, height);
        entry.view.resize(PhysicalSize::new(width, height));
        // Servo will notify us when the relayouted frame is ready, but marking
        // the view as paint-ready ensures the renderer has a frame at the new
        // dimensions promptly (the old image would otherwise be stretched).
        entry.frame_ready = true;
    }

    pub fn set_visible(&mut self, node: u64, visible: bool) {
        let Some(entry) = self.entries.get_mut(&node) else {
            return;
        };
        if entry.visible == visible {
            return;
        }
        entry.visible = visible;
        if visible {
            entry.view.show();
        } else {
            entry.view.hide();
        }
    }

    pub fn set_focused(&mut self, node: u64, focused: bool) {
        let Some(entry) = self.entries.get_mut(&node) else {
            return;
        };
        if entry.focused == focused {
            return;
        }
        entry.focused = focused;
        entry.view.set_focused(focused);
    }

    pub fn set_zoom(&mut self, node: u64, zoom: f32) {
        let Some(entry) = self.entries.get_mut(&node) else {
            return;
        };
        let zoom = zoom.clamp(0.25, 5.0);
        if (entry.zoom - zoom).abs() < f32::EPSILON {
            return;
        }
        entry.zoom = zoom;
        entry.view.set_page_zoom(zoom);
    }

    pub fn set_scale(&mut self, node: u64, scale: f32) {
        let Some(entry) = self.entries.get_mut(&node) else {
            return;
        };
        if (entry.scale - scale).abs() < f32::EPSILON {
            return;
        }
        entry.scale = scale;
        entry
            .view
            .set_hidpi_scale_factor(Scale::<f32, DeviceIndependentPixel, DevicePixel>::new(
                scale,
            ));
    }

    pub fn set_cursor_shape(&mut self, node: u64, shape: u32) {
        if let Some(entry) = self.entries.get_mut(&node) {
            entry.cursor_shape = shape;
        }
    }

    pub fn load_url(&mut self, node: u64, url: &str, base_dir: &Path) {
        let Some(entry) = self.entries.get_mut(&node) else {
            return;
        };
        let Some(url) = resolve_url(url, base_dir) else {
            return;
        };
        entry.html_url = None;
        entry.html_base_url.clear();
        entry.view.load(url);
    }

    pub fn load_html(&mut self, node: u64, html: &str, base_url: &str) {
        let Some(entry) = self.entries.get_mut(&node) else {
            return;
        };
        let Some(url) = Url::parse(&html_data_url(html, base_url)).ok() else {
            return;
        };
        entry.html_url = Some(url.to_string());
        entry.html_base_url = base_url.trim().to_string();
        entry.view.load(url);
    }

    fn matches_html_document(&self, node: u64, url: &str) -> bool {
        self.entries.get(&node).is_some_and(|entry| {
            entry.html_url.as_deref().is_some_and(|html| {
                html == url
                    || (url.starts_with("data:text/html") && html.starts_with("data:text/html"))
            })
        })
    }

    /// Returns the URL to store in the QML `url` property after Servo reports
    /// a navigation.  Internal `data:` URLs created by `loadHtml` are ignored
    /// so the property keeps its previous value and never exposes the encoded
    /// HTML document.
    pub fn observe_url(&mut self, node: u64, url: &str) -> Option<String> {
        let entry = self.entries.get_mut(&node)?;
        if entry.html_url.as_deref().is_some_and(|html| {
            html == url || (url.starts_with("data:text/html") && html.starts_with("data:text/html"))
        }) {
            return None;
        }
        entry.html_url = None;
        entry.html_base_url.clear();
        Some(url.to_string())
    }

    /// Maps an engine-reported load URL to the QML-visible URL.  For documents
    /// loaded with `loadHtml` this is the supplied base URL (or empty, which
    /// callers fall back to the current `url` property).
    pub fn display_url(&self, node: u64, url: &str) -> String {
        if self.matches_html_document(node, url) {
            return self
                .entries
                .get(&node)
                .map(|entry| entry.html_base_url.clone())
                .unwrap_or_default();
        }
        url.to_string()
    }

    pub fn reload(&self, node: u64) {
        if let Some(entry) = self.entries.get(&node) {
            entry.view.reload();
        }
    }

    pub fn stop(&self, node: u64) {
        if let Some(entry) = self.entries.get(&node) {
            entry.view.evaluate_javascript("window.stop()", |_| {});
        }
    }

    pub fn go_back(&self, node: u64) {
        if let Some(entry) = self.entries.get(&node) {
            if entry.view.can_go_back() {
                let _ = entry.view.go_back(1);
            }
        }
    }

    pub fn go_forward(&self, node: u64) {
        if let Some(entry) = self.entries.get(&node) {
            if entry.view.can_go_forward() {
                let _ = entry.view.go_forward(1);
            }
        }
    }

    pub fn run_javascript(&self, node: u64, script: String, callback: Option<u64>) {
        let Some(entry) = self.entries.get(&node) else {
            return;
        };
        let events = self.events.clone();
        entry.view.evaluate_javascript(script, move |result| {
            let value = match result {
                Ok(value) => servo_js_to_value(value),
                Err(_) => Value::Undefined,
            };
            events
                .borrow_mut()
                .push(WebViewEvent::JavaScriptResult { callback, value });
        });
    }

    pub fn pointer_move(&self, node: u64, x: f32, y: f32) {
        let Some(entry) = self.entries.get(&node) else {
            return;
        };
        entry
            .view
            .notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(page_point(x, y))));
    }

    pub fn pointer_button(&self, node: u64, pressed: bool, x: f32, y: f32) {
        let Some(entry) = self.entries.get(&node) else {
            return;
        };
        let action = if pressed {
            MouseButtonAction::Down
        } else {
            MouseButtonAction::Up
        };
        entry
            .view
            .notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                action,
                MouseButton::Primary,
                page_point(x, y),
            )));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn wheel(&self, node: u64, x: f32, y: f32, dx: f32, dy: f32, pixel: bool) {
        let Some(entry) = self.entries.get(&node) else {
            return;
        };
        let mode = if pixel {
            WheelMode::DeltaPixel
        } else {
            WheelMode::DeltaLine
        };
        let delta = WheelDelta {
            x: dx as f64,
            y: dy as f64,
            z: 0.0,
            mode,
        };
        entry
            .view
            .notify_input_event(InputEvent::Wheel(WheelEvent::new(
                delta,
                page_point(x, y),
                Modifiers::empty(),
            )));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn key_event(
        &self,
        node: u64,
        key: &str,
        pressed: bool,
        shift: bool,
        control: bool,
        alt: bool,
        meta: bool,
        repeat: bool,
    ) {
        let Some(entry) = self.entries.get(&node) else {
            return;
        };
        let logical_key = match key {
            " " | "Space" => Key::Character(" ".to_string()),
            key if key.chars().count() == 1 => Key::Character(key.to_string()),
            key => Key::from_str(key).unwrap_or_else(|_| Key::Character(key.to_string())),
        };
        let mut modifiers = Modifiers::empty();
        if shift {
            modifiers |= Modifiers::SHIFT;
        }
        if control {
            modifiers |= Modifiers::CONTROL;
        }
        if alt {
            modifiers |= Modifiers::ALT;
        }
        if meta {
            modifiers |= Modifiers::META;
        }
        let state = if pressed {
            KeyState::Down
        } else {
            KeyState::Up
        };
        let event = KeyboardEvent::new_without_event(
            state,
            logical_key,
            Code::Unidentified,
            Location::Standard,
            modifiers,
            repeat,
            false,
        );
        entry.view.notify_input_event(InputEvent::Keyboard(event));
    }

    pub fn paint_frame(&mut self, node: u64) -> Option<WebViewFrame> {
        let entry = self.entries.get_mut(&node)?;
        if !entry.frame_ready {
            return None;
        }
        entry.frame_ready = false;
        entry.view.paint();
        let size = entry.context.size();
        let width = size.width.max(1);
        let height = size.height.max(1);
        let rect = DeviceIntRect::new(
            DeviceIntPoint::new(0, 0),
            DeviceIntPoint::new(width as i32, height as i32),
        );
        let image = entry.context.read_to_image(rect);
        entry.context.present();
        image.map(|image| WebViewFrame {
            width: image.width(),
            height: image.height(),
            pixels: image.into_raw(),
        })
    }

    pub fn take_events(&mut self) -> Vec<WebViewEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }

    pub fn cursor_shape(&self, node: u64) -> Option<u32> {
        self.entries.get(&node).map(|entry| entry.cursor_shape)
    }

    pub fn has_active(&self) -> bool {
        self.entries.values().any(|entry| {
            entry.frame_ready
                || entry.view.animating()
                || !matches!(
                    entry.view.load_status(),
                    LoadStatus::Complete | LoadStatus::Stopped
                )
        })
    }
}

pub(crate) fn page_point(x: f32, y: f32) -> WebViewPoint {
    WebViewPoint::Page(Point2D::<f32, CSSPixel>::new(x, y))
}

pub(crate) fn resolve_url(input: &str, base_dir: &Path) -> Option<Url> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Url::parse("about:blank").ok();
    }
    if let Ok(url) = Url::parse(trimmed) {
        return Some(url);
    }
    let path = base_dir.join(trimmed);
    let path = if path.is_absolute() {
        path
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    Url::from_file_path(path).ok()
}

fn html_data_url(html: &str, base_url: &str) -> String {
    let mut document = String::new();
    let base_url = base_url.trim();
    if !base_url.is_empty() {
        let escaped = base_url
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        document.push_str("<base href=\"");
        document.push_str(&escaped);
        document.push_str("\">");
    }
    document.push_str(html);
    let mut url = String::from("data:text/html;charset=utf-8,");
    for byte in document.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

fn servo_js_to_value(value: JSValue) -> Value {
    match value {
        JSValue::Undefined => Value::Undefined,
        JSValue::Null => Value::Null,
        JSValue::Boolean(value) => Value::Bool(value),
        JSValue::Number(value) => Value::Number(value),
        JSValue::String(value)
        | JSValue::Element(value)
        | JSValue::ShadowRoot(value)
        | JSValue::Frame(value)
        | JSValue::Window(value) => Value::String(value),
        JSValue::Array(items) => Value::List(items.into_iter().map(servo_js_to_value).collect()),
        JSValue::Object(map) => Value::Map(
            map.into_iter()
                .map(|(key, value)| (key, servo_js_to_value(value)))
                .collect(),
        ),
    }
}

fn cursor_shape(cursor: Cursor) -> u32 {
    match cursor {
        Cursor::Text | Cursor::VerticalText => 4,
        Cursor::Pointer => 13,
        Cursor::Wait | Cursor::Progress => 3,
        Cursor::Crosshair => 2,
        Cursor::Move => 17,
        Cursor::Grab => 14,
        Cursor::Grabbing => 15,
        Cursor::EwResize | Cursor::EResize | Cursor::WResize | Cursor::ColResize => 6,
        Cursor::NsResize | Cursor::NResize | Cursor::SResize | Cursor::RowResize => 5,
        Cursor::NwseResize | Cursor::SeResize | Cursor::NwResize => 7,
        Cursor::NeswResize | Cursor::NeResize | Cursor::SwResize => 8,
        Cursor::AllScroll => 9,
        _ => 0,
    }
}
