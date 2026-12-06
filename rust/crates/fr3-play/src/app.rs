//! The window, event loop and GPU setup, shared by the native build and the browser build (winit + wgpu). The GPU
//! comes up asynchronously (the browser's WebGPU and WebGL2 adapters only exist behind promises), then the race
//! loads and every redraw advances it by the real time elapsed and draws a frame.

use std::sync::Arc;

use fr3_render::Renderer;
use fr3_render::wgpu;
use fr3_vfs::Vfs;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

use crate::game::Game;
use crate::session::RaceSetup;

/// The device and queue with the features this build uses.
pub async fn request_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let mut features = wgpu::Features::empty();
    if adapter.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        features |= wgpu::Features::TEXTURE_COMPRESSION_BC;
    }
    let limits = if adapter.get_info().backend == wgpu::Backend::Gl {
        wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
    } else {
        wgpu::Limits::default().using_resolution(adapter.limits())
    };
    adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("fr3"),
            required_features: features,
            required_limits: limits,
            ..Default::default()
        })
        .await
        .map_err(|e| format!("no GPU device: {e}"))
}

/// What a running window holds.
pub struct Running {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    pub renderer: Renderer,
    pub game: Game,
    pub adapter: String,
}

pub enum UserEvent {
    Ready(Box<Running>),
    Failed(String),
}

/// Renderer settings, and how long to run (for unattended runs).
#[derive(Clone, Copy, Debug)]
pub struct RunOptions {
    pub quit_after: Option<f64>,
    /// Anisotropic filtering, 1 to 16 (see `Renderer::new`).
    pub anisotropy: u16,
}

impl Default for RunOptions {
    fn default() -> Self {
        RunOptions {
            quit_after: None,
            anisotropy: 1,
        }
    }
}

pub struct App {
    vfs: Option<Box<dyn Vfs>>,
    setup: RaceSetup,
    limits: RunOptions,
    proxy: EventLoopProxy<UserEvent>,
    window: Option<Arc<Window>>,
    running: Option<Box<Running>>,
    last: Option<Instant>,
    started: Option<Instant>,
    frames: u64,
    #[cfg(target_arch = "wasm32")]
    pub canvas: Option<web_sys::HtmlCanvasElement>,
}

/// Creates the GPU objects for a window and loads the race.
async fn start(
    window: Arc<Window>,
    vfs: Box<dyn Vfs>,
    setup: RaceSetup,
    options: RunOptions,
) -> Result<Running, String> {
    #[cfg(target_arch = "wasm32")]
    let instance = wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
    .await;
    #[cfg(not(target_arch = "wasm32"))]
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let surface = instance
        .create_surface(window.clone())
        .map_err(|e| format!("no surface: {e}"))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .map_err(|e| format!("no GPU adapter: {e}"))?;
    let info = adapter.get_info();
    let adapter_name = format!("{} ({:?})", info.name, info.backend);
    log::info!("adapter: {adapter_name}");
    let (device, queue) = request_device(&adapter).await?;
    let caps = surface.get_capabilities(&adapter);
    // A non-sRGB target, as the WebGL build draws: its colours are the game's bytes, unconverted.
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| f.remove_srgb_suffix() == *f)
        .unwrap_or(caps.formats[0]);
    let size = window.inner_size();
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 2,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        color_space: Default::default(),
    };
    surface.configure(&device, &config);
    let mut renderer = Renderer::new(&device, &queue, format, options.anisotropy);
    let game = Game::load(vfs.as_ref(), &mut renderer, setup)?;
    Ok(Running {
        window,
        surface,
        device,
        queue,
        config,
        renderer,
        game,
        adapter: adapter_name,
    })
}

impl App {
    pub fn new(vfs: Box<dyn Vfs>, setup: RaceSetup, limits: RunOptions, proxy: EventLoopProxy<UserEvent>) -> Self {
        App {
            vfs: Some(vfs),
            setup,
            limits,
            proxy,
            window: None,
            running: None,
            last: None,
            started: None,
            frames: 0,
            #[cfg(target_arch = "wasm32")]
            canvas: None,
        }
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let now = Instant::now();
        let elapsed = self.last.map_or(0.0, |last| (now - last).as_secs_f64());
        self.last = Some(now);
        let started = *self.started.get_or_insert(now);
        if elapsed > 0.0 {
            running.game.frame_times.push(elapsed);
        }
        let aspect = f64::from(running.config.width) / f64::from(running.config.height.max(1));
        running.game.update(elapsed.min(0.1), aspect);
        let texture = match running.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                running.surface.configure(&running.device, &running.config);
                return;
            }
            _ => return,
        };
        let view = texture.texture.create_view(&Default::default());
        let (width, height) = (running.config.width, running.config.height);
        running.game.render(&mut running.renderer, &view, width, height);
        running.window.pre_present_notify();
        running.queue.present(texture);
        self.frames += 1;
        crate::report_frame(running, self.frames);
        if let Some(limit) = self.limits.quit_after
            && (now - started).as_secs_f64() >= limit
        {
            crate::report_exit(running, self.frames);
            event_loop.exit();
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[allow(unused_mut)]
        let mut attributes = Window::default_attributes().with_title("Ford Racing 3 (Rust)");
        // The page sizes the canvas; a native window opens at 1280×720.
        #[cfg(not(target_arch = "wasm32"))]
        {
            attributes = attributes.with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        }
        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::WindowAttributesExtWebSys;
            attributes = attributes
                .with_canvas(self.canvas.clone())
                .with_prevent_default(true)
                .with_focusable(true);
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                crate::report_error(&format!("no window: {error}"));
                event_loop.exit();
                return;
            }
        };
        self.window = Some(window.clone());
        let Some(vfs) = self.vfs.take() else {
            return;
        };
        let setup = self.setup.clone();
        let proxy = self.proxy.clone();
        let options = self.limits;
        let task = async move {
            let event = match start(window, vfs, setup, options).await {
                Ok(running) => UserEvent::Ready(Box::new(running)),
                Err(error) => UserEvent::Failed(error),
            };
            let _ = proxy.send_event(event);
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(task);
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(task);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Ready(running) => {
                crate::report_ready(&running);
                running.window.request_redraw();
                self.running = Some(running);
            }
            UserEvent::Failed(error) => {
                crate::report_error(&error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(running) = self.running.as_mut()
                    && size.width > 0
                    && size.height > 0
                {
                    running.config.width = size.width;
                    running.config.height = size.height;
                    running.surface.configure(&running.device, &running.config);
                }
            }
            WindowEvent::Focused(false) => {
                if let Some(running) = self.running.as_mut() {
                    running.game.keys.clear();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some(running), PhysicalKey::Code(code)) = (self.running.as_mut(), event.physical_key) {
                    if code == winit::keyboard::KeyCode::Escape && event.state == ElementState::Pressed {
                        #[cfg(not(target_arch = "wasm32"))]
                        event_loop.exit();
                    }
                    running.game.key(code, event.state == ElementState::Pressed);
                }
            }
            WindowEvent::RedrawRequested => self.frame(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(running) = &self.running {
            running.window.request_redraw();
        }
    }
}
