//! The game in a web page (`web/index.html`): packs over HTTP, the save file in the page's storage, sound through an audio worklet.
//!
//! The address may have `?nointro`, `?language=N` (0 English, 2 French, 3 German, 4 Italian, 5 Spanish), `?nomusic`, `?nosound` and `?no_particles`.

use std::cell::{Cell, RefCell};

use fr3_audio::original::Off;
use js_sys::{ArrayBuffer, Map, Promise, Reflect, Uint8Array};
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use winit::event_loop::EventLoop;
use winit::platform::web::EventLoopExtWebSys;

use crate::files::packs::BASE;
use crate::files::{GameFiles, PackSet};
use crate::gameflow::saves::Saves;
use crate::gameflow::{Options, RemoteDevice, Speakers};
use crate::host::Host;
use crate::window::{App, Event, Start};

/// Key of the save file in the page's storage.
const SAVE: &str = "fr3.autosave";

#[wasm_bindgen]
extern "C" {
    /// `Fr3DeviceOutput` of `device_output.js`.
    type Output;
    #[wasm_bindgen(method)]
    fn post(this: &Output, bytes: &[u8]);
    #[wasm_bindgen(method, js_name = takeEnded)]
    fn take_ended(this: &Output) -> Vec<u8>;
    #[wasm_bindgen(method)]
    fn resume(this: &Output);

    /// `window.fr3Rumble(pad, strength)` of the page.
    #[wasm_bindgen(js_name = fr3Rumble, catch)]
    fn page_rumble(pad: u8, strength: f32) -> Result<(), JsValue>;
}

thread_local! {
    static STATUS: RefCell<String> = const { RefCell::new(String::new()) };
    static PICTURES: Cell<u32> = const { Cell::new(0) };
}

/// The state of the game as JSON, for the page and for tests.
#[wasm_bindgen]
pub fn fr3_status() -> String {
    STATUS.with_borrow(Clone::clone)
}

fn set_status(status: String) {
    STATUS.with_borrow_mut(|s| *s = status);
}

/// Notes how the game is.
pub fn note(host: &Host) {
    let state = host.state();
    let mut status = state.status.json();
    PICTURES.set(PICTURES.get() + 1);
    status["turns"] = json!(PICTURES.get());
    status["time"] = json!(state.now());
    status["window"] = json!(state.window);
    set_status(status.to_string());
}

/// EXIT TO OS: a page cannot close itself.
pub fn ended() {
    set_status(json!({ "ended": true }).to_string());
}

/// The game stopped with an error.
pub fn failed(error: &str) {
    web_sys::console::error_1(&error.into());
    set_status(json!({ "error": error }).to_string());
}

/// Browsers start sound only in the handler of a key or a click.
pub fn resume_sound() {
    if let Some(output) = output() {
        output.resume();
    }
}

fn output() -> Option<Output> {
    let window = web_sys::window()?;
    let output = Reflect::get(&window, &"fr3Output".into()).ok()?;
    output.is_object().then(|| output.unchecked_into())
}

/// Vibration of a pad.
pub fn rumble(pad: u8, strength: f32) {
    thread_local! {
        static LAST: RefCell<[f32; 4]> = const { RefCell::new([0.0; 4]) };
    }
    let before = LAST.with_borrow_mut(|l| std::mem::replace(&mut l[usize::from(pad & 3)], strength));
    if before != 0.0 || strength != 0.0 {
        // a page without the function, or a browser without motors
        let _ = page_rumble(pad, strength);
    }
}

/// Fetches packs, all at once. One that does not come is left out: it will be asked for again when it is needed.
pub async fn fetch_all(names: &[String]) -> Vec<(String, Vec<u8>)> {
    let waiting: Vec<_> = names.iter().map(|name| (name, start_fetch(name))).collect();
    let mut packs = Vec::new();
    for (name, promise) in waiting {
        match take_bytes(promise).await {
            Ok(bytes) => packs.push((name.clone(), bytes)),
            Err(error) => log::warn!("{name}: {error}"),
        }
    }
    packs
}

/// The download of a file. The page may have begun it already (`window.fr3Prefetched`).
fn start_fetch(url: &str) -> Result<Promise, String> {
    let window = web_sys::window().ok_or("no window")?;
    let early = Reflect::get(&window, &"fr3Prefetched".into()).ok();
    if let Some(map) = early.and_then(|m| m.dyn_into::<Map>().ok()) {
        let promise = map.get(&url.into()).dyn_into::<Promise>();
        map.delete(&url.into());
        if let Ok(promise) = promise {
            return Ok(promise);
        }
    }
    Ok(window.fetch_with_str(url))
}

async fn take_bytes(promise: Result<Promise, String>) -> Result<Vec<u8>, String> {
    let text = |e: JsValue| format!("{e:?}");
    let value = JsFuture::from(promise?).await.map_err(text)?;
    let buffer = match value.dyn_into::<ArrayBuffer>() {
        Ok(buffer) => buffer.into(),
        Err(value) => {
            let response: web_sys::Response = value.dyn_into().map_err(text)?;
            if !response.ok() {
                return Err(format!("HTTP {}", response.status()));
            }
            JsFuture::from(response.array_buffer().map_err(text)?)
                .await
                .map_err(text)?
        }
    };
    Ok(Uint8Array::new(&buffer).to_vec())
}

/// Reads a pack at once: the page stands still meanwhile, as the original does while it reads its disk. A request of this kind may only give
/// text; in this character set each byte is one letter.
fn read_now(name: &str) -> Option<Vec<u8>> {
    let request = web_sys::XmlHttpRequest::new().ok()?;
    request.open_with_async("GET", name, false).ok()?;
    request.override_mime_type("text/plain; charset=x-user-defined").ok()?;
    request.send().ok()?;
    if request.status().ok()? != 200 {
        log::warn!("{name}: HTTP {}", request.status().unwrap_or(0));
        return None;
    }
    let text = request.response_text().ok()??;
    Some(text.chars().map(|c| c as u32 as u8).collect())
}

/// The save file in the storage of the page, as base 64.
struct PageStorage;

fn storage() -> Result<web_sys::Storage, String> {
    let window = web_sys::window().ok_or("no window")?;
    let storage = window.local_storage().map_err(|e| format!("{e:?}"))?;
    storage.ok_or_else(|| "no storage".to_owned())
}

impl Saves for PageStorage {
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        let text = |e: JsValue| format!("{e:?}");
        let Some(saved) = storage()?.get_item(SAVE).map_err(text)? else {
            return Ok(None);
        };
        let window = web_sys::window().ok_or("no window")?;
        let bytes = window.atob(&saved).map_err(text)?;
        Ok(Some(bytes.chars().map(|c| c as u8).collect()))
    }

    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let text = |e: JsValue| format!("{e:?}");
        let window = web_sys::window().ok_or("no window")?;
        let letters: String = bytes.iter().map(|&b| char::from(b)).collect();
        let saved = window.btoa(&letters).map_err(text)?;
        storage()?.set_item(SAVE, &saved).map_err(text)
    }
}

/// The mixer in the worklet.
struct Worklet(Output);

impl RemoteDevice for Worklet {
    fn send(&mut self, message: &[u8]) {
        self.0.post(message);
    }

    fn ended(&mut self) -> Vec<u8> {
        self.0.take_ended()
    }
}

/// Warnings go to the console of the browser.
struct Console;

impl log::Log for Console {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn && metadata.target().starts_with("fr3")
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            web_sys::console::warn_1(&record.args().to_string().into());
        }
    }

    fn flush(&self) {}
}

/// Starts the game when the page has loaded the module.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    if log::set_logger(&Console).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    wasm_bindgen_futures::spawn_local(async {
        if let Err(error) = run().await {
            failed(&error);
        }
    });
}

async fn run() -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    let search = window.location().search().unwrap_or_default();
    let search = web_sys::UrlSearchParams::new_with_str(&search).map_err(|e| format!("{e:?}"))?;
    let base = take_bytes(start_fetch(BASE))
        .await
        .map_err(|e| format!("{BASE}: {e}"))?;
    let files = GameFiles::from_packs(PackSet::new(&base, Box::new(read_now))?);
    drop(base);
    let canvas = window.document().and_then(|d| d.get_element_by_id("fr3"));
    let get = files.get.clone();
    let language = search.get("language").and_then(|l| l.parse().ok()).unwrap_or(0);
    let off = match (search.has("nosound"), search.has("nomusic")) {
        (true, _) => Some(Off::Everything),
        (_, true) => Some(Off::Music),
        _ => None,
    };
    let skip_intro = search.has("nointro");
    let search_particles = search.has("no_particles");
    let output = output().ok_or("the page has no sound output")?;
    let start = Start {
        files: get,
        size: None,
        canvas: canvas.and_then(|c| c.dyn_into().ok()),
        options: Box::new(move |pads| {
            Ok(Options {
                files,
                saves: Box::new(PageStorage),
                speakers: Speakers::Elsewhere(Box::new(Worklet(output))),
                language,
                off,
                particles: !search_particles,
                skip_intro,
                seed: js_sys::Date::now() as u64 as u32,
                devices: pads.list(),
                online: crate::gameflow::network::Settings::default(),
            })
        }),
    };
    let event_loop = EventLoop::<Event>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    let app = App::new(start, event_loop.create_proxy());
    event_loop.spawn_app(app);
    Ok(())
}
