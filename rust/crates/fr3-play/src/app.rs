//! The window, event loop and GPU setup, shared by the native build and the browser build (winit + wgpu). The GPU
//! comes up asynchronously (the browser's WebGPU and WebGL2 adapters only exist behind promises), then the race
//! loads and every redraw advances it by the real time elapsed and draws a frame.

use std::sync::Arc;

use fr3_render::Renderer;
use fr3_render::wgpu;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

use crate::audio::GameAudio;
use crate::front::{Files, Front, Request};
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

/// A position in physical pixels as a share of the surface (0 to 1 across and down).
fn normalized(config: &wgpu::SurfaceConfiguration, x: f64, y: f64) -> (f64, f64) {
    (x / f64::from(config.width.max(1)), y / f64::from(config.height.max(1)))
}

/// What a running window holds.
pub struct Running {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    pub renderer: Renderer,
    pub front: Front,
    pub adapter: String,
}

pub enum UserEvent {
    Ready(Box<Running>),
    Failed(String),
    /// Packs fetched for the race about to load (browser).
    Packs(FetchedPacks),
    /// Late packs, fetched while a race runs (browser).
    LatePacks(FetchedPacks),
    /// Packs the menus asked for (browser).
    MenuPacks(FetchedPacks),
}

/// Fetched packs by name, or the first error.
pub type FetchedPacks = Result<Vec<(String, Vec<u8>)>, String>;

/// Renderer settings, and how long to run (for unattended runs).
#[derive(Clone, Debug)]
pub struct RunOptions {
    pub quit_after: Option<f64>,
    /// Anisotropic filtering, 1 to 16 (see `Renderer::new`).
    pub anisotropy: u16,
    /// Start racing the setup at once instead of showing the menu.
    pub race: bool,
    /// ROPT.UI FIELD for that race: its AI picked as the menus pick them, `opponent_count` of them; `None` races the
    /// sweep lineup.
    pub field: Option<crate::ui::menu::FieldType>,
    /// A COMP.DAT cup round to race instead of the setup (`?cup=&round=`, `--cup --round`).
    pub cup: Option<crate::cup::CupLaunch>,
    /// Natively, where the cup in progress is saved (`--save-dir`); `None` is the per-user data directory
    /// ([`crate::cup_progress::default_save_dir`]). The browser saves in `localStorage`.
    pub save_dir: Option<std::path::PathBuf>,
}

impl Default for RunOptions {
    fn default() -> Self {
        RunOptions {
            quit_after: None,
            anisotropy: 1,
            race: false,
            field: None,
            cup: None,
            save_dir: None,
        }
    }
}

pub struct App {
    files: Option<Files>,
    setup: RaceSetup,
    limits: RunOptions,
    proxy: EventLoopProxy<UserEvent>,
    window: Option<Arc<Window>>,
    running: Option<Box<Running>>,
    last: Option<Instant>,
    started: Option<Instant>,
    frames: u64,
    /// Where the pointer is, in normalized window coordinates (for clicks).
    cursor: Option<(f64, f64)>,
    #[cfg(target_arch = "wasm32")]
    pub canvas: Option<web_sys::HtmlCanvasElement>,
}

/// Creates the GPU objects for a window and loads the race.
async fn start(window: Arc<Window>, files: Files, setup: RaceSetup, options: RunOptions) -> Result<Running, String> {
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
    let audio = GameAudio::open();
    let mut front = Front::new(
        files,
        &mut renderer,
        audio,
        setup,
        options.race,
        options.field,
        options.cup.as_ref(),
    )?;
    front.set_cup_store(crate::cup_progress::default_store(options.save_dir.clone()));
    Ok(Running {
        window,
        surface,
        device,
        queue,
        config,
        renderer,
        front,
        adapter: adapter_name,
    })
}

impl App {
    pub fn new(files: Files, setup: RaceSetup, limits: RunOptions, proxy: EventLoopProxy<UserEvent>) -> Self {
        App {
            files: Some(files),
            setup,
            limits,
            proxy,
            window: None,
            running: None,
            last: None,
            started: None,
            frames: 0,
            cursor: None,
            #[cfg(target_arch = "wasm32")]
            canvas: None,
        }
    }

    /// Acts on what the front end asked for.
    fn handle(&mut self, event_loop: &ActiveEventLoop, request: Request) {
        match request {
            Request::None => {}
            Request::Quit => {
                #[cfg(not(target_arch = "wasm32"))]
                event_loop.exit();
            }
            Request::Fetch(names) => self.fetch(names, UserEvent::Packs),
            Request::FetchLate(names) => self.fetch(names, UserEvent::LatePacks),
            // One fetch per pack, so a pack that fails does not take the others asked for with it down too.
            Request::FetchMenu(names) => {
                for name in names {
                    self.fetch(vec![name], UserEvent::MenuPacks);
                }
            }
        }
        let _ = event_loop;
    }

    /// Fetches `names` all at once, then sends the packs in order (or the first error) back as `event` (browser).
    fn fetch(&self, names: Vec<String>, event: fn(FetchedPacks) -> UserEvent) {
        #[cfg(target_arch = "wasm32")]
        {
            use std::cell::RefCell;
            use std::rc::Rc;
            type Slots = Vec<Option<Result<Vec<u8>, String>>>;
            if names.is_empty() {
                let _ = self.proxy.send_event(event(Ok(Vec::new())));
                return;
            }
            let slots: Rc<RefCell<Slots>> = Rc::new(RefCell::new(names.iter().map(|_| None).collect()));
            for (index, name) in names.iter().enumerate() {
                let (proxy, slots, names, name) = (self.proxy.clone(), slots.clone(), names.clone(), name.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    let bytes = crate::fetch_bytes(&name).await;
                    let mut slots = slots.borrow_mut();
                    slots[index] = Some(bytes);
                    if slots.iter().all(Option::is_some) {
                        let packs = names
                            .into_iter()
                            .zip(slots.drain(..).flatten())
                            .map(|(name, bytes)| bytes.map(|bytes| (name, bytes)))
                            .collect();
                        let _ = proxy.send_event(event(packs));
                    }
                });
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (names, event);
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
        let aspect = f64::from(running.config.width) / f64::from(running.config.height.max(1));
        let request = running.front.update(&mut running.renderer, elapsed, aspect);
        self.handle(event_loop, request);
        let Some(running) = self.running.as_mut() else {
            return;
        };
        if !running.front.needs_draw(running.config.width, running.config.height) {
            return;
        }
        let texture = match running.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                running.surface.configure(&running.device, &running.config);
                running.front.draw_again();
                return;
            }
            _ => {
                running.front.draw_again();
                return;
            }
        };
        let view = texture.texture.create_view(&Default::default());
        let (width, height) = (running.config.width, running.config.height);
        running.front.render(&mut running.renderer, &view, width, height);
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
        let Some(files) = self.files.take() else {
            return;
        };
        let setup = self.setup.clone();
        let proxy = self.proxy.clone();
        let options = self.limits.clone();
        let task = async move {
            let event = match start(window, files, setup, options).await {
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
            UserEvent::Packs(packs) => {
                if let Some(running) = self.running.as_mut() {
                    running.front.packs_arrived(packs);
                }
            }
            UserEvent::LatePacks(packs) => {
                if let Some(running) = self.running.as_mut() {
                    running.front.late_packs_arrived(packs);
                }
            }
            UserEvent::MenuPacks(packs) => {
                if let Some(running) = self.running.as_mut() {
                    running.front.menu_packs_arrived(packs);
                }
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
                    running.front.focus_lost();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some(running), PhysicalKey::Code(code)) = (self.running.as_mut(), event.physical_key) {
                    let request = running.front.key(code, event.state == ElementState::Pressed);
                    self.handle(event_loop, request);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(running) = self.running.as_mut() {
                    let (x, y) = normalized(&running.config, position.x, position.y);
                    self.cursor = Some((x, y));
                    running.front.pointer(x, y);
                }
            }
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if let (Some(running), Some((x, y))) = (self.running.as_mut(), self.cursor) {
                    running.front.click(x, y);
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
