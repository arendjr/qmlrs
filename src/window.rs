//! Window hosting for QML applications using winit.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Icon, Window, WindowId};

use crate::engine::{ClipboardBackend, QmlEngine, WindowProperties};
use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Default window icon (PNG, JPEG or ICO), used when the QML root does not
    /// set `Window.icon`.  Relative paths are resolved against the engine's
    /// QML base directory.
    pub icon: Option<PathBuf>,
    /// Application ID used for Wayland `app_id` and X11 `WM_CLASS`.  Desktop
    /// environments match this against `<app_id>.desktop` to find the icon on
    /// Wayland.
    pub app_id: Option<String>,
    /// Redraw cadence while timers or animations are active.  Defaults to 120.
    pub target_fps: Option<u32>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            title: None,
            width: None,
            height: None,
            icon: None,
            app_id: None,
            target_fps: Some(120),
        }
    }
}

const DEFAULT_TARGET_FPS: u32 = 120;

/// Resolves the display scale factor.  Winit reports the platform scale on
/// Windows, macOS and Wayland (including fractional scales).  Some X11
/// desktops only expose their scaling through GDK/Qt environment variables,
/// so use those as a fallback when winit does not report a scale.
fn effective_scale_factor(window_scale: f64) -> f64 {
    let env_number = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value > 0.0)
    };
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let reported = (window_scale.is_finite() && window_scale > 0.0).then_some(window_scale);
    let scale = env_number("QMLRS_SCALE_FACTOR")
        .or(if wayland { reported } else { None })
        .or_else(|| reported.filter(|scale| *scale > 1.01))
        .or_else(|| {
            let scale = env_number("GDK_SCALE").unwrap_or(1.0);
            let dpi = env_number("GDK_DPI_SCALE").unwrap_or(1.0);
            (scale * dpi > 1.0).then_some(scale * dpi)
        })
        .or_else(|| env_number("QT_SCALE_FACTOR"))
        .or_else(xft_scale_factor)
        .unwrap_or(1.0);
    scale.clamp(0.5, 8.0)
}

/// X11 desktops commonly express fractional scaling through `Xft.dpi` rather
/// than an environment variable.  Winit's X11 backend does not read it, so use
/// the standard resource database as a last resort.
#[cfg(target_os = "linux")]
fn xft_scale_factor() -> Option<f64> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_none() {
        return None;
    }
    let output = std::process::Command::new("xrdb")
        .arg("-query")
        .output()
        .ok()?;
    let resources = String::from_utf8_lossy(&output.stdout);
    let dpi = resources
        .lines()
        .find_map(|line| line.strip_prefix("Xft.dpi:")?.trim().parse::<f64>().ok())?;
    (dpi > 0.0).then(|| dpi / 96.0)
}

#[cfg(not(target_os = "linux"))]
fn xft_scale_factor() -> Option<f64> {
    None
}

pub(crate) fn run(engine: QmlEngine, options: RunOptions) -> Result<()> {
    #[cfg(feature = "webview")]
    let mut engine = engine;
    let mut event_loop = EventLoop::with_user_event()
        .build()
        .map_err(|error| Error::Window(error.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    #[cfg(feature = "webview")]
    {
        let proxy = Arc::new(std::sync::Mutex::new(event_loop.create_proxy()));
        engine.set_webview_wake_callback(move || {
            if let Ok(proxy) = proxy.lock() {
                let _ = proxy.send_event(());
            }
        });
    }
    let target_fps = options
        .target_fps
        .unwrap_or(DEFAULT_TARGET_FPS)
        .clamp(1, 1000);
    let mut app = App {
        engine: Some(engine),
        options,
        gpu: None,
        cursor: (0.0, 0.0),
        modifiers: ModifiersState::default(),
        last_frame: Instant::now(),
        frame_interval: Duration::from_secs_f64(1.0 / target_fps as f64),
        window_title: String::new(),
        window_icon: None,
        #[cfg(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        ))]
        wayland_icon: None,
        error: None,
    };
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    {
        use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
        event_loop
            .run_app_on_demand(&mut app)
            .map_err(|error| Error::Window(error.to_string()))?;
    }
    #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
    {
        event_loop
            .run_app(&mut app)
            .map_err(|error| Error::Window(error.to_string()))?;
    }
    if let Some(error) = app.error {
        return Err(error);
    }
    Ok(())
}

struct SystemClipboard(arboard::Clipboard);

impl ClipboardBackend for SystemClipboard {
    fn get_text(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    fn set_text(&mut self, text: &str) {
        let _ = self.0.set_text(text.to_string());
    }
}

struct App {
    engine: Option<QmlEngine>,
    options: RunOptions,
    gpu: Option<GpuState>,
    cursor: (f32, f32),
    modifiers: ModifiersState,
    last_frame: Instant,
    frame_interval: Duration,
    window_title: String,
    window_icon: Option<PathBuf>,
    #[cfg(all(
        unix,
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            target_os = "emscripten",
            target_os = "redox"
        ))
    ))]
    wayland_icon: Option<crate::wayland_icon::WaylandIcon>,
    error: Option<Error>,
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Error) {
        self.error = Some(error);
        event_loop.exit();
    }

    fn sync_root_size(&mut self) {
        let Some(gpu) = &self.gpu else {
            return;
        };
        // QML coordinates are logical pixels.  The surface stays at physical
        // resolution and the renderer scales geometry by the display's DPR.
        // Derive the logical viewport from the configured surface dimensions so
        // the scene always matches the frame that is actually rendered.
        let scale = gpu.scale_factor.max(f64::EPSILON);
        let size = (gpu.config.width as f64 / scale).max(1.0);
        let height = (gpu.config.height as f64 / scale).max(1.0);
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        let Some(root) = engine.root() else {
            return;
        };
        if engine.get_property(&root, "width").as_f64() != Some(size) {
            let _ = engine.set_property(&root, "width", size);
        }
        if engine.get_property(&root, "height").as_f64() != Some(height) {
            let _ = engine.set_property(&root, "height", height);
        }
    }

    fn sync_window_title(&mut self, window: &Window) {
        if self.options.title.is_some() {
            return;
        }
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        let title = engine.window_properties().title;
        if title.is_empty() || title == self.window_title {
            return;
        }
        self.window_title = title.clone();
        window.set_title(&title);
    }

    fn sync_window_icon(&mut self, window: &Window) {
        let effective = {
            let Some(engine) = self.engine.as_ref() else {
                return;
            };
            let properties = engine.window_properties();
            resolve_effective_icon(&properties, &self.options, engine.base_dir())
        };
        if effective == self.window_icon {
            return;
        }
        let loaded = effective.as_deref().and_then(load_window_icon);
        #[cfg(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        ))]
        {
            self.wayland_icon = apply_window_icon(window, loaded.as_ref());
        }
        #[cfg(not(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        )))]
        apply_window_icon(window, loaded.as_ref());
        self.window_icon = effective;
    }
}

struct LoadedWindowIcon {
    icon: Icon,
    #[cfg(target_os = "macos")]
    encoded: Vec<u8>,
    #[cfg(all(
        unix,
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            target_os = "emscripten",
            target_os = "redox"
        ))
    ))]
    rgba: Vec<u8>,
    #[cfg(all(
        unix,
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            target_os = "emscripten",
            target_os = "redox"
        ))
    ))]
    width: u32,
    #[cfg(all(
        unix,
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            target_os = "emscripten",
            target_os = "redox"
        ))
    ))]
    height: u32,
}

fn resolve_effective_icon(
    properties: &WindowProperties,
    options: &RunOptions,
    base_dir: &Path,
) -> Option<PathBuf> {
    if let Some(icon) = &properties.icon {
        return Some(icon.clone());
    }
    options.icon.as_ref().map(|path| {
        if path.is_absolute() {
            path.clone()
        } else {
            base_dir.join(path)
        }
    })
}

fn load_window_icon(path: &Path) -> Option<LoadedWindowIcon> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!(
                "qmlrs: failed to read window icon '{}': {error}",
                path.display()
            );
            return None;
        }
    };
    let decoded = match image::load_from_memory(&bytes) {
        Ok(image) => image.to_rgba8(),
        Err(error) => {
            eprintln!(
                "qmlrs: failed to decode window icon '{}': {error}",
                path.display()
            );
            return None;
        }
    };
    let (width, height) = decoded.dimensions();
    if width == 0 || height == 0 {
        eprintln!(
            "qmlrs: window icon '{}' has zero dimensions",
            path.display()
        );
        return None;
    }
    let rgba = decoded.into_raw();
    #[cfg(all(
        unix,
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            target_os = "emscripten",
            target_os = "redox"
        ))
    ))]
    let wayland_rgba = rgba.clone();
    let icon = match Icon::from_rgba(rgba, width, height) {
        Ok(icon) => icon,
        Err(error) => {
            eprintln!(
                "qmlrs: failed to create window icon from '{}': {error}",
                path.display()
            );
            return None;
        }
    };
    Some(LoadedWindowIcon {
        icon,
        #[cfg(target_os = "macos")]
        encoded: bytes,
        #[cfg(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        ))]
        rgba: wayland_rgba,
        #[cfg(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        ))]
        width,
        #[cfg(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        ))]
        height,
    })
}

#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
))]
fn apply_window_icon(
    window: &Window,
    loaded: Option<&LoadedWindowIcon>,
) -> Option<crate::wayland_icon::WaylandIcon> {
    window.set_window_icon(loaded.map(|loaded| loaded.icon.clone()));
    loaded.and_then(|loaded| {
        crate::wayland_icon::set_wayland_icon(window, &loaded.rgba, loaded.width, loaded.height)
    })
}

#[cfg(not(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
)))]
fn apply_window_icon(window: &Window, loaded: Option<&LoadedWindowIcon>) {
    window.set_window_icon(loaded.map(|loaded| loaded.icon.clone()));
    #[cfg(target_os = "macos")]
    set_macos_application_icon(loaded.map(|loaded| loaded.encoded.as_slice()));
}

#[cfg(target_os = "macos")]
fn set_macos_application_icon(bytes: Option<&[u8]>) {
    use objc2::ClassType;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let image = bytes.and_then(|bytes| {
        let data = NSData::with_bytes(bytes);
        NSImage::initWithData(NSImage::alloc(), &data)
    });
    // SAFETY: winit owns the shared NSApplication on the main thread.
    unsafe { app.setApplicationIconImage(image.as_deref()) };
}

#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
))]
fn apply_app_id(
    attributes: winit::window::WindowAttributes,
    app_id: &str,
) -> winit::window::WindowAttributes {
    use winit::platform::x11::WindowAttributesExtX11;
    let instance = app_id.to_ascii_lowercase();
    WindowAttributesExtX11::with_name(attributes, app_id.to_string(), instance)
}

#[cfg(not(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "emscripten",
        target_os = "redox"
    ))
)))]
fn apply_app_id(
    attributes: winit::window::WindowAttributes,
    app_id: &str,
) -> winit::window::WindowAttributes {
    let _ = app_id;
    attributes
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let Some(engine) = self.engine.as_ref() else {
            event_loop.exit();
            return;
        };
        let (properties, base_dir) = (engine.window_properties(), engine.base_dir().to_path_buf());
        let icon_path = resolve_effective_icon(&properties, &self.options, &base_dir);
        let loaded_icon = icon_path.as_deref().and_then(load_window_icon);
        let title = self
            .options
            .title
            .clone()
            .unwrap_or_else(|| properties.title.clone());
        let width = self.options.width.unwrap_or(properties.width).max(1);
        let height = self.options.height.unwrap_or(properties.height).max(1);
        // Winit converts `LogicalSize` with its own reported scale, including
        // Wayland's fractional scale protocol.  Some X11 desktops only expose
        // scaling through GDK/Qt variables, so request the physical size
        // ourselves there so the first frame is not halved.
        let override_scale = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            1.0
        } else {
            effective_scale_factor(1.0)
        };
        let size = if (override_scale - 1.0).abs() > f64::EPSILON {
            winit::dpi::Size::Physical(PhysicalSize::new(
                (width as f64 * override_scale).round() as u32,
                (height as f64 * override_scale).round() as u32,
            ))
        } else {
            winit::dpi::Size::Logical(LogicalSize::new(width as f64, height as f64))
        };
        let mut attributes = Window::default_attributes()
            .with_title(title.clone())
            .with_inner_size(size)
            .with_window_icon(loaded_icon.as_ref().map(|icon| icon.icon.clone()));
        if let Some(app_id) = self.options.app_id.as_deref().filter(|id| !id.is_empty()) {
            attributes = apply_app_id(attributes, app_id);
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fail(event_loop, Error::Window(error.to_string()));
                return;
            }
        };
        #[cfg(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        ))]
        {
            self.wayland_icon = apply_window_icon(&window, loaded_icon.as_ref());
        }
        #[cfg(not(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                target_os = "emscripten",
                target_os = "redox"
            ))
        )))]
        apply_window_icon(&window, loaded_icon.as_ref());
        let gpu = match GpuState::new(window.clone()) {
            Ok(gpu) => gpu,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        #[cfg(feature = "webview")]
        if let Some(engine) = self.engine.as_mut() {
            engine.set_scale_factor(gpu.scale_factor);
        }
        if let Some(engine) = self.engine.as_mut() {
            if let Ok(clipboard) = arboard::Clipboard::new() {
                engine.set_clipboard_backend(Box::new(SystemClipboard(clipboard)));
            }
        }
        self.gpu = Some(gpu);
        self.window_title = title;
        self.window_icon = icon_path;
        self.sync_root_size();
        window.request_redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.gpu.as_ref().map(|gpu| gpu.window.clone()) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    if let Some(gpu) = self.gpu.as_mut() {
                        gpu.resize(size);
                    }
                    self.sync_root_size();
                    window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.scale_factor = effective_scale_factor(scale_factor);
                    // A scale change rescales the physical surface size; keep the
                    // swapchain in sync even if no separate Resized event follows.
                    gpu.resize(window.inner_size());
                }
                #[cfg(feature = "webview")]
                {
                    let scale = self.gpu.as_ref().map(|gpu| gpu.scale_factor);
                    if let (Some(scale), Some(engine)) = (scale, self.engine.as_mut()) {
                        engine.set_scale_factor(scale);
                    }
                }
                self.sync_root_size();
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let delta = now.duration_since(self.last_frame);
                self.last_frame = now;
                if let Some(engine) = self.engine.as_mut() {
                    if let Err(error) = engine.advance(delta) {
                        self.fail(event_loop, error);
                        return;
                    }
                    if let Some(message) = engine.take_status_message() {
                        eprintln!("{message}");
                    }
                    if engine.quit_requested() {
                        event_loop.exit();
                        return;
                    }
                }
                self.sync_window_title(&window);
                self.sync_window_icon(&window);
                let result = self.render();
                if let Err(error) = result {
                    self.fail(event_loop, error);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self
                    .gpu
                    .as_ref()
                    .map(|gpu| gpu.scale_factor as f32)
                    .filter(|scale| *scale > 0.0)
                    .unwrap_or(1.0);
                self.cursor = (position.x as f32 / scale, position.y as f32 / scale);
                let mut failure = None;
                let mut hover_changed = false;
                if let Some(engine) = self.engine.as_mut() {
                    match engine.pointer_moved(self.cursor.0, self.cursor.1) {
                        Ok(changed) => hover_changed = changed,
                        Err(error) => failure = Some(error),
                    }
                    let shape = engine.cursor_shape_at(self.cursor.0, self.cursor.1);
                    window.set_cursor(cursor_icon(shape.unwrap_or(0)));
                }
                if hover_changed {
                    window.request_redraw();
                }
                if let Some(error) = failure {
                    self.fail(event_loop, error);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                window.set_cursor(CursorIcon::Default);
                if let Some(engine) = self.engine.as_mut() {
                    if let Err(error) = engine.pointer_exited() {
                        self.fail(event_loop, error);
                    }
                }
                window.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(engine) = self.engine.as_mut() {
                    let result = match state {
                        ElementState::Pressed => engine.pointer_pressed_with_modifiers(
                            self.cursor.0,
                            self.cursor.1,
                            self.modifiers.shift_key(),
                        ),
                        ElementState::Released => {
                            engine.pointer_released(self.cursor.0, self.cursor.1)
                        }
                    };
                    if let Err(error) = result {
                        self.fail(event_loop, error);
                    }
                }
                window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (delta_x, delta_y, pixel) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y, false),
                    MouseScrollDelta::PixelDelta(position) => {
                        (position.x as f32, position.y as f32, true)
                    }
                };
                if let Some(engine) = self.engine.as_mut() {
                    if let Err(error) = engine.pointer_wheel_xy(
                        self.cursor.0,
                        self.cursor.1,
                        delta_x,
                        delta_y,
                        pixel,
                    ) {
                        self.fail(event_loop, error);
                    }
                }
                window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Released => {
                #[cfg(feature = "webview")]
                {
                    let focused = self
                        .engine
                        .as_ref()
                        .map(QmlEngine::webview_has_focus)
                        .unwrap_or(false);
                    if focused {
                        if let Some(engine) = self.engine.as_mut() {
                            let key = webview_key_name(&event.logical_key);
                            if let Err(error) = engine.handle_webview_key(
                                &key,
                                false,
                                self.modifiers.shift_key(),
                                self.modifiers.control_key(),
                                self.modifiers.alt_key(),
                                self.modifiers.super_key(),
                                event.repeat,
                            ) {
                                self.fail(event_loop, error);
                            }
                        }
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let control = self.modifiers.control_key();
                let shift = self.modifiers.shift_key();
                let alt = self.modifiers.alt_key();
                let meta = self.modifiers.super_key();
                let shortcut_key = match &event.logical_key {
                    Key::Named(NamedKey::Backspace) => Some("Backspace".to_string()),
                    Key::Named(NamedKey::Delete) => Some("Delete".to_string()),
                    Key::Named(NamedKey::ArrowLeft) => Some("Left".to_string()),
                    Key::Named(NamedKey::ArrowRight) => Some("Right".to_string()),
                    Key::Named(NamedKey::ArrowUp) => Some("Up".to_string()),
                    Key::Named(NamedKey::ArrowDown) => Some("Down".to_string()),
                    Key::Named(NamedKey::PageUp) => Some("PageUp".to_string()),
                    Key::Named(NamedKey::PageDown) => Some("PageDown".to_string()),
                    Key::Named(NamedKey::Tab) => Some("Tab".to_string()),
                    Key::Named(NamedKey::Home) => Some("Home".to_string()),
                    Key::Named(NamedKey::End) => Some("End".to_string()),
                    Key::Named(NamedKey::Enter) => Some("Enter".to_string()),
                    Key::Named(NamedKey::Escape) => Some("Escape".to_string()),
                    Key::Named(NamedKey::Space) => Some("Space".to_string()),
                    Key::Named(NamedKey::F1) => Some("F1".to_string()),
                    Key::Named(NamedKey::F2) => Some("F2".to_string()),
                    Key::Named(NamedKey::F3) => Some("F3".to_string()),
                    Key::Named(NamedKey::F4) => Some("F4".to_string()),
                    Key::Named(NamedKey::F5) => Some("F5".to_string()),
                    Key::Named(NamedKey::F6) => Some("F6".to_string()),
                    Key::Named(NamedKey::F7) => Some("F7".to_string()),
                    Key::Named(NamedKey::F8) => Some("F8".to_string()),
                    Key::Named(NamedKey::F9) => Some("F9".to_string()),
                    Key::Named(NamedKey::F10) => Some("F10".to_string()),
                    Key::Named(NamedKey::F11) => Some("F11".to_string()),
                    Key::Named(NamedKey::F12) => Some("F12".to_string()),
                    Key::Character(text) => {
                        let mut chars = text.chars();
                        match (chars.next(), chars.next()) {
                            (Some(ch), None) if !ch.is_control() => {
                                Some(ch.to_uppercase().to_string())
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let shortcut_result = match (shortcut_key.as_deref(), self.engine.as_mut()) {
                    (Some(key), Some(engine)) => {
                        engine.handle_shortcut(key, shift, control, alt, meta, event.repeat)
                    }
                    _ => Ok(false),
                };
                let shortcut_handled = match shortcut_result {
                    Ok(handled) => handled,
                    Err(error) => {
                        self.fail(event_loop, error);
                        return;
                    }
                };
                if !shortcut_handled {
                    #[cfg(feature = "webview")]
                    {
                        let focused = self
                            .engine
                            .as_ref()
                            .map(QmlEngine::webview_has_focus)
                            .unwrap_or(false);
                        if focused {
                            if let Some(engine) = self.engine.as_mut() {
                                let key = webview_key_name(&event.logical_key);
                                if let Err(error) = engine.handle_webview_key(
                                    &key,
                                    true,
                                    shift,
                                    control,
                                    alt,
                                    meta,
                                    event.repeat,
                                ) {
                                    self.fail(event_loop, error);
                                }
                            }
                            window.request_redraw();
                            return;
                        }
                    }
                    let key = match &event.logical_key {
                        Key::Named(NamedKey::Backspace) => Some("Backspace"),
                        Key::Named(NamedKey::Delete) => Some("Delete"),
                        Key::Named(NamedKey::ArrowLeft) => Some("Left"),
                        Key::Named(NamedKey::ArrowRight) => Some("Right"),
                        Key::Named(NamedKey::ArrowUp) => Some("Up"),
                        Key::Named(NamedKey::ArrowDown) => Some("Down"),
                        Key::Named(NamedKey::PageUp) => Some("PageUp"),
                        Key::Named(NamedKey::PageDown) => Some("PageDown"),
                        Key::Named(NamedKey::Tab) => Some("Tab"),
                        Key::Named(NamedKey::Home) => Some("Home"),
                        Key::Named(NamedKey::End) => Some("End"),
                        Key::Named(NamedKey::Enter) => Some("Enter"),
                        Key::Named(NamedKey::Escape) => Some("Escape"),
                        Key::Character(text) if control || meta => {
                            if text.as_str().eq_ignore_ascii_case("a") {
                                Some("SelectAll")
                            } else if text.as_str().eq_ignore_ascii_case("c") {
                                Some("Copy")
                            } else if text.as_str().eq_ignore_ascii_case("x") {
                                Some("Cut")
                            } else if text.as_str().eq_ignore_ascii_case("v") {
                                Some("Paste")
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    if let Some(engine) = self.engine.as_mut() {
                        let result = if let Some(key) = key {
                            engine.handle_key_with_modifiers(key, shift, control)
                        } else if !control {
                            if let Some(text) = event.text.as_ref() {
                                if text.chars().any(|c| !c.is_control()) {
                                    engine.insert_text(text)
                                } else {
                                    Ok(false)
                                }
                            } else {
                                Ok(false)
                            }
                        } else {
                            Ok(false)
                        };
                        if let Err(error) = result {
                            self.fail(event_loop, error);
                        }
                    }
                }
                window.request_redraw();
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {
        #[cfg(feature = "webview")]
        if let Some(engine) = self.engine.as_mut() {
            engine.pump_webviews();
            if let Some(message) = engine.take_status_message() {
                eprintln!("{message}");
            }
        }
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.gpu.as_ref().map(|gpu| gpu.window.clone()) else {
            return;
        };
        let mut reloaded = false;
        if let Some(engine) = self.engine.as_mut() {
            if engine.hot_reload_enabled() {
                match engine.poll_hot_reload() {
                    Ok(changed) => reloaded = changed,
                    Err(error) => eprintln!("qmlrs: {error}"),
                }
            }
        }
        if reloaded {
            self.sync_root_size();
            self.sync_window_title(&window);
            window.request_redraw();
        }
        let running = self
            .engine
            .as_ref()
            .map(QmlEngine::has_running_timers)
            .unwrap_or(false);
        let hot_reload = self
            .engine
            .as_ref()
            .map(QmlEngine::hot_reload_enabled)
            .unwrap_or(false);
        if running {
            event_loop
                .set_control_flow(ControlFlow::WaitUntil(Instant::now() + self.frame_interval));
            window.request_redraw();
        } else if hot_reload {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + crate::hot_reload::POLL_INTERVAL,
            ));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

impl App {
    fn render(&mut self) -> Result<()> {
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(());
        };
        let Some(engine) = self.engine.as_mut() else {
            return Ok(());
        };
        let scene = engine.scene_shared();
        let frame = match gpu.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gpu.reconfigure();
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(error) => return Err(Error::Renderer(error.to_string())),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        gpu.renderer.render_scaled(
            &gpu.device,
            &gpu.queue,
            &view,
            gpu.config.width,
            gpu.config.height,
            &scene,
            gpu.scale_factor as f32,
        )?;
        frame.present();
        Ok(())
    }
}

struct GpuState {
    // Field order is deliberate: Rust drops fields in declaration order.  All
    // wgpu resources must be released before the winit window, and the EGL
    // surface must be destroyed before the `wgpu::Instance` terminates the EGL
    // display.  Otherwise dropping the last pipeline after the window/display
    // is already gone crashes inside libwayland during `eglTerminate`.
    renderer: crate::renderer::WgpuRenderer,
    queue: wgpu::Queue,
    device: wgpu::Device,
    config: wgpu::SurfaceConfiguration,
    scale_factor: f64,
    surface: wgpu::Surface<'static>,
    _instance: wgpu::Instance,
    window: Arc<Window>,
}

impl Drop for GpuState {
    fn drop(&mut self) {
        // Drain submitted work before pipelines and the swapchain are torn down.
        let _ = self.device.poll(wgpu::PollType::Wait);
    }
}

impl GpuState {
    fn new(window: Arc<Window>) -> Result<Self> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| Error::Renderer(error.to_string()))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .map_err(|error| Error::Renderer(format!("no suitable GPU adapter: {error}")))?;
        let required_features = if adapter
            .features()
            .contains(wgpu::Features::DUAL_SOURCE_BLENDING)
        {
            wgpu::Features::DUAL_SOURCE_BLENDING
        } else {
            wgpu::Features::empty()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("qmlrs device"),
            required_features,
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|error| Error::Renderer(format!("could not create GPU device: {error}")))?;
        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or_else(|| Error::Renderer("surface has no supported format".to_string()))?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: capabilities
                .alpha_modes
                .first()
                .copied()
                .unwrap_or_default(),
            view_formats: vec![],
        };
        surface.configure(&device, &config);
        let renderer = crate::renderer::WgpuRenderer::new(&device, &queue, format)?;
        let scale_factor = effective_scale_factor(window.scale_factor());
        Ok(Self {
            renderer,
            queue,
            device,
            config,
            scale_factor,
            surface,
            _instance: instance,
            window,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
    }

    fn reconfigure(&self) {
        self.surface.configure(&self.device, &self.config);
    }
}

/// Map a winit logical key to the string form accepted by the WebView runtime.
#[cfg(feature = "webview")]
fn webview_key_name(key: &Key) -> String {
    match key {
        Key::Character(text) => text.to_string(),
        Key::Named(NamedKey::Space) => " ".to_string(),
        Key::Named(NamedKey::ArrowLeft) => "ArrowLeft".to_string(),
        Key::Named(NamedKey::ArrowRight) => "ArrowRight".to_string(),
        Key::Named(NamedKey::ArrowUp) => "ArrowUp".to_string(),
        Key::Named(NamedKey::ArrowDown) => "ArrowDown".to_string(),
        Key::Named(NamedKey::Super) => "Meta".to_string(),
        Key::Named(NamedKey::Enter) => "Enter".to_string(),
        Key::Named(NamedKey::Tab) => "Tab".to_string(),
        Key::Named(NamedKey::Escape) => "Escape".to_string(),
        Key::Named(NamedKey::Backspace) => "Backspace".to_string(),
        Key::Named(NamedKey::Delete) => "Delete".to_string(),
        Key::Named(NamedKey::Home) => "Home".to_string(),
        Key::Named(NamedKey::End) => "End".to_string(),
        Key::Named(NamedKey::PageUp) => "PageUp".to_string(),
        Key::Named(NamedKey::PageDown) => "PageDown".to_string(),
        Key::Named(named) => format!("{named:?}"),
        Key::Unidentified(_) | Key::Dead(_) => String::new(),
    }
}

/// Map the Qt `Qt::CursorShape` enum to a winit cursor icon.
fn cursor_icon(shape: u32) -> CursorIcon {
    match shape {
        1 => CursorIcon::NResize,
        2 => CursorIcon::Crosshair,
        3 => CursorIcon::Wait,
        4 => CursorIcon::Text,
        5 | 11 => CursorIcon::NsResize,
        6 | 12 => CursorIcon::EwResize,
        7 => CursorIcon::NwseResize,
        8 => CursorIcon::NeswResize,
        9 => CursorIcon::AllScroll,
        10 => CursorIcon::Default,
        13 => CursorIcon::Pointer,
        14 => CursorIcon::NotAllowed,
        15 => CursorIcon::Help,
        16 => CursorIcon::Progress,
        17 => CursorIcon::Grab,
        18 => CursorIcon::Grabbing,
        19 => CursorIcon::Copy,
        20 => CursorIcon::Move,
        21 => CursorIcon::Alias,
        _ => CursorIcon::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_png_window_icon() {
        let mut bytes = Vec::new();
        let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]));
        image::DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        let path = std::env::temp_dir().join(format!("qmlrs-icon-test-{}.png", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let loaded = load_window_icon(&path).expect("PNG icon decodes");
        let _ = loaded.icon;
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn qml_icon_overrides_manifest_icon() {
        let properties = WindowProperties {
            icon: Some(PathBuf::from("/qml/icon.png")),
            ..WindowProperties::default()
        };
        let options = RunOptions {
            icon: Some(PathBuf::from("manifest.png")),
            ..RunOptions::default()
        };
        assert_eq!(
            resolve_effective_icon(&properties, &options, Path::new("/project")),
            Some(PathBuf::from("/qml/icon.png"))
        );

        let properties = WindowProperties::default();
        assert_eq!(
            resolve_effective_icon(&properties, &options, Path::new("/project")),
            Some(PathBuf::from("/project/manifest.png"))
        );
        let absolute = RunOptions {
            icon: Some(PathBuf::from("/opt/icon.png")),
            ..RunOptions::default()
        };
        assert_eq!(
            resolve_effective_icon(&properties, &absolute, Path::new("/project")),
            Some(PathBuf::from("/opt/icon.png"))
        );
    }
}
