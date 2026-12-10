//! Window hosting for QML applications using winit.

use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use crate::engine::QmlEngine;
use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Redraw cadence while timers or animations are active.  Defaults to 120.
    pub target_fps: Option<u32>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            title: None,
            width: None,
            height: None,
            target_fps: Some(120),
        }
    }
}

const DEFAULT_TARGET_FPS: u32 = 120;

pub(crate) fn run(engine: QmlEngine, options: RunOptions) -> Result<()> {
    let event_loop = EventLoop::new().map_err(|error| Error::Window(error.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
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
        error: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|error| Error::Window(error.to_string()))?;
    if let Some(error) = app.error {
        return Err(error);
    }
    Ok(())
}

struct App {
    engine: Option<QmlEngine>,
    options: RunOptions,
    gpu: Option<GpuState>,
    cursor: (f32, f32),
    modifiers: ModifiersState,
    last_frame: Instant,
    frame_interval: Duration,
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
        let size = gpu.config.width.max(1) as f64;
        let height = gpu.config.height.max(1) as f64;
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
        let properties = engine.window_properties();
        let title = self
            .options
            .title
            .clone()
            .unwrap_or_else(|| properties.title.clone());
        let width = self.options.width.unwrap_or(properties.width).max(1);
        let height = self.options.height.unwrap_or(properties.height).max(1);
        let attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(PhysicalSize::new(width, height));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fail(event_loop, Error::Window(error.to_string()));
                return;
            }
        };
        let gpu = match GpuState::new(window.clone()) {
            Ok(gpu) => gpu,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        self.gpu = Some(gpu);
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
                let result = self.render();
                if let Err(error) = result {
                    self.fail(event_loop, error);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                if let Some(engine) = self.engine.as_mut() {
                    if let Err(error) = engine.pointer_moved(self.cursor.0, self.cursor.1) {
                        self.fail(event_loop, error);
                    }
                }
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
                let delta = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 32.0,
                };
                if let Some(engine) = self.engine.as_mut() {
                    if let Err(error) = engine.pointer_wheel(self.cursor.0, self.cursor.1, delta) {
                        self.fail(event_loop, error);
                    }
                }
                window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let control = self.modifiers.control_key();
                let key = match &event.logical_key {
                    Key::Named(NamedKey::Backspace) => Some("Backspace"),
                    Key::Named(NamedKey::Delete) => Some("Delete"),
                    Key::Named(NamedKey::ArrowLeft) => Some("Left"),
                    Key::Named(NamedKey::ArrowRight) => Some("Right"),
                    Key::Named(NamedKey::Home) => Some("Home"),
                    Key::Named(NamedKey::End) => Some("End"),
                    Key::Named(NamedKey::Enter) => Some("Enter"),
                    Key::Named(NamedKey::Escape) => Some("Escape"),
                    Key::Character(text) if control && text.as_str().eq_ignore_ascii_case("a") => {
                        Some("SelectAll")
                    }
                    _ => None,
                };
                if let Some(engine) = self.engine.as_mut() {
                    let result = if let Some(key) = key {
                        engine.handle_key_with_modifiers(key, self.modifiers.shift_key(), control)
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
                window.request_redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };
        let running = self
            .engine
            .as_ref()
            .map(QmlEngine::has_running_timers)
            .unwrap_or(false);
        if running {
            event_loop
                .set_control_flow(ControlFlow::WaitUntil(Instant::now() + self.frame_interval));
            gpu.window.request_redraw();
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
        gpu.renderer.render(
            &gpu.device,
            &gpu.queue,
            &view,
            gpu.config.width,
            gpu.config.height,
            &scene,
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
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("qmlrs device"),
            required_features: wgpu::Features::empty(),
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
        Ok(Self {
            renderer,
            queue,
            device,
            config,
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
