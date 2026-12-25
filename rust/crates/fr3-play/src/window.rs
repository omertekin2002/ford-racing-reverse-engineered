//! The window: one that covers the monitor, as FR3AddOns makes it (`addons-plugin.md` 1), or one of a given size; in the browser a canvas.

use std::sync::Arc;

use fr3_render::pipeline::OriginalRenderer;
use fr3_render::wgpu;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, NamedKey, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use crate::files::Files;
use crate::gameflow::Options;
use crate::host::{Host, Program, Time};
use crate::keyboard;
use crate::pads::Pads;

/// Makes the options of the game when the devices are known.
pub type MakeOptions = Box<dyn FnOnce(&Pads) -> Result<Options, String>>;

/// What the window must know of the game.
pub struct Start {
    /// For the renderer.
    pub files: Files,
    /// See [`MakeOptions`].
    pub options: MakeOptions,
    /// Size of the window; `None` covers the monitor.
    pub size: Option<[u32; 2]>,
    /// The page's canvas.
    #[cfg(target_arch = "wasm32")]
    pub canvas: Option<web_sys::HtmlCanvasElement>,
}

/// The device and queue with the features this build uses.
pub async fn request_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let limits = if adapter.get_info().backend == wgpu::Backend::Gl {
        wgpu::Limits::downlevel_webgl2_defaults()
    } else {
        wgpu::Limits::default()
    };
    adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("fr3"),
            required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
            required_limits: limits.using_resolution(adapter.limits()),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("no GPU device: {e}"))
}

/// The graphics card and its picture on the window.
struct Screen {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
}

/// What starts later than the window.
pub enum Event {
    /// The graphics card is ready.
    Ready(Box<Ready>),
    /// It is not.
    Failed(String),
}

/// See [`Event::Ready`].
pub struct Ready {
    screen: Screen,
    renderer: OriginalRenderer,
    adapter: String,
}

/// The program around the game.
pub struct App {
    proxy: EventLoopProxy<Event>,
    start: Option<Start>,
    window: Option<Arc<Window>>,
    running: Option<Running>,
    /// Why it ended.
    pub error: Option<String>,
}

struct Running {
    screen: Screen,
    program: Program,
    pads: Pads,
    mouse_held: bool,
}

async fn open_screen(window: Arc<Window>, files: Files) -> Result<Ready, String> {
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
    let (device, queue) = request_device(&adapter).await?;
    let caps = surface.get_capabilities(&adapter);
    // the colours of the game are written as they are, without a conversion
    let plain = caps.formats.iter().copied().find(|f| f.remove_srgb_suffix() == *f);
    let format = plain.unwrap_or(caps.formats[0]);
    let size = window.inner_size();
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 1,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        color_space: Default::default(),
    };
    surface.configure(&device, &config);
    Ok(Ready {
        renderer: OriginalRenderer::new(&device, &queue, format, files),
        screen: Screen {
            window,
            surface,
            device,
            queue,
            config,
        },
        adapter: format!("{} ({:?})", info.name, info.backend),
    })
}

/// Refresh rate of the display in whole Hz, 0 when nobody knows it.
fn refresh_rate(window: &Window) -> i32 {
    let monitor = window.current_monitor().and_then(|m| m.refresh_rate_millihertz());
    monitor.map_or(0, |rate| (rate as i32 + 500) / 1000)
}

impl Running {
    fn new(ready: Ready, options: MakeOptions) -> Result<Self, String> {
        let Ready {
            screen,
            renderer,
            adapter,
        } = ready;
        log::info!("graphics: {adapter}");
        let pads = Pads::new();
        let size = [screen.config.width, screen.config.height];
        let clock = Time::Real(Instant::now());
        let host = Host::new(renderer, size, clock, refresh_rate(&screen.window));
        Ok(Self {
            program: Program::new(host, options(&pads)?),
            screen,
            pads,
            mouse_held: false,
        })
    }

    /// Lets the game go on until it has made a picture, and shows it. The result says when to go on; `None` when the game is over.
    fn turn(&mut self) -> Result<Option<ControlFlow>, String> {
        let host = self.program.host.clone();
        self.pads.read(&mut host.state_mut().devices);
        if let Some(end) = self.program.poll() {
            return end.map(|_| None);
        }
        let motors = std::mem::take(&mut host.state_mut().motors);
        self.pads.drive(&motors);
        self.hold_mouse(host.state().mouse_held);
        let Some(picture) = host.take_picture() else {
            let left = host.wake() - host.now();
            return Ok(Some(if left > 0.0 {
                ControlFlow::WaitUntil(Instant::now() + web_time::Duration::from_secs_f64(left))
            } else {
                ControlFlow::Poll
            }));
        };
        let screen = &self.screen;
        match screen.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                let size = texture.texture.size();
                // a picture made for the size before a change is left out
                if [size.width, size.height] == host.state().window {
                    host.draw(&picture, &texture.texture.create_view(&Default::default()));
                }
                screen.window.pre_present_notify();
                screen.queue.present(texture);
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                screen.surface.configure(&screen.device, &screen.config);
            }
            // nothing of the window is seen: no display makes the game wait
            _ => {
                let next = Instant::now() + web_time::Duration::from_millis(16);
                return Ok(Some(ControlFlow::WaitUntil(next)));
            }
        }
        Ok(Some(ControlFlow::Poll))
    }

    /// The free camera takes the mouse for itself.
    fn hold_mouse(&mut self, held: bool) {
        if std::mem::replace(&mut self.mouse_held, held) == held {
            return;
        }
        let window = &self.screen.window;
        let mode = if held {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        if window.set_cursor_grab(mode).is_err() && held {
            let _ = window.set_cursor_grab(CursorGrabMode::Confined);
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        (self.screen.config.width, self.screen.config.height) = (width, height);
        self.screen.surface.configure(&self.screen.device, &self.screen.config);
        self.program.host.state_mut().window = [width, height];
    }

    fn key(&mut self, event: &KeyEvent) {
        let state = &mut *self.program.host.state_mut();
        let down = event.state == ElementState::Pressed;
        if let (PhysicalKey::Code(code), false) = (event.physical_key, event.repeat)
            && let Some(key) = keyboard::number(code)
        {
            state.key(key, down);
        }
        if down {
            match (&event.logical_key, &event.text) {
                (Key::Named(NamedKey::Backspace), _) => state.character('\u{8}'),
                (_, Some(text)) => text.chars().for_each(|c| state.character(c)),
                _ => {}
            }
        }
    }
}

impl App {
    /// A program that opens its window when the event loop runs.
    pub fn new(start: Start, proxy: EventLoopProxy<Event>) -> Self {
        Self {
            proxy,
            start: Some(start),
            window: None,
            running: None,
            error: None,
        }
    }

    fn stop(&mut self, event_loop: &ActiveEventLoop, error: String) {
        log::error!("{error}");
        #[cfg(target_arch = "wasm32")]
        crate::web::failed(&error);
        self.error = Some(error);
        self.running = None;
        event_loop.exit();
    }

    fn turn(&mut self, event_loop: &ActiveEventLoop) {
        let Some(running) = &mut self.running else { return };
        match running.turn() {
            Ok(Some(flow)) => {
                #[cfg(target_arch = "wasm32")]
                {
                    // the browser calls once per picture of the display, whatever the game waits for
                    let _ = flow;
                    crate::web::note(&running.program.host);
                    running.screen.window.request_redraw();
                }
                #[cfg(not(target_arch = "wasm32"))]
                event_loop.set_control_flow(flow);
            }
            Ok(None) => {
                self.running = None;
                #[cfg(target_arch = "wasm32")]
                crate::web::ended();
                event_loop.exit();
            }
            Err(error) => self.stop(event_loop, error),
        }
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(start) = self.start.as_ref().filter(|_| self.window.is_none()) else {
            return;
        };
        let mut attributes = Window::default_attributes().with_title("Ford Racing 3");
        #[cfg(not(target_arch = "wasm32"))]
        {
            attributes = match start.size {
                Some([w, h]) => attributes
                    .with_inner_size(winit::dpi::PhysicalSize::new(w, h))
                    .with_resizable(true),
                None => {
                    // a system without a window manager only knows the size
                    if let Some(monitor) = event_loop.available_monitors().next() {
                        attributes = attributes.with_inner_size(monitor.size());
                    }
                    attributes
                        .with_decorations(false)
                        .with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)))
                }
            };
        }
        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::WindowAttributesExtWebSys;
            attributes = attributes
                .with_canvas(start.canvas.clone())
                .with_prevent_default(true)
                .with_focusable(true);
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => return self.stop(event_loop, format!("no window: {error}")),
        };
        // the arrow of the system is never drawn over the game (`addons-plugin.md` 2.4)
        window.set_cursor_visible(false);
        self.window = Some(window.clone());
        let (files, proxy) = (start.files.clone(), self.proxy.clone());
        let task = async move {
            let event = match open_screen(window, files).await {
                Ok(ready) => Event::Ready(Box::new(ready)),
                Err(error) => Event::Failed(error),
            };
            let _ = proxy.send_event(event);
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(task);
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(task);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        let started = match event {
            Event::Failed(error) => Err(error),
            Event::Ready(ready) => match self.start.take() {
                Some(start) => Running::new(*ready, start.options),
                None => return,
            },
        };
        match started {
            Ok(running) => {
                self.running = Some(running);
                self.turn(event_loop);
            }
            Err(error) => self.stop(event_loop, error),
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(running), DeviceEvent::MouseMotion { delta }) = (&self.running, event)
            && running.mouse_held
        {
            let way = &mut running.program.host.state_mut().mouse;
            *way = [way[0] + delta.0 as f32, way[1] + delta.1 as f32];
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(running) = &mut self.running else { return };
        match event {
            WindowEvent::CloseRequested => {
                self.running = None;
                event_loop.exit();
            }
            WindowEvent::Resized(size) => running.resize(size.width, size.height),
            WindowEvent::Moved(_) => {
                let rate = refresh_rate(&running.screen.window);
                running.program.host.state_mut().refresh_rate = rate;
            }
            WindowEvent::Focused(focused) => running.program.host.state_mut().focus(focused),
            WindowEvent::KeyboardInput { event, .. } => {
                #[cfg(target_arch = "wasm32")]
                crate::web::resume_sound();
                running.key(&event);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                running.program.host.state_mut().wheel += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(way) => way.y as f32 / 120.0,
                };
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                #[cfg(target_arch = "wasm32")]
                crate::web::resume_sound();
                let clicks = &mut running.program.host.state_mut().devices.clicks;
                match button {
                    MouseButton::Left => clicks[0] = true,
                    MouseButton::Right => clicks[1] = true,
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested if cfg!(target_arch = "wasm32") => self.turn(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !cfg!(target_arch = "wasm32") {
            self.turn(event_loop);
        }
    }
}
