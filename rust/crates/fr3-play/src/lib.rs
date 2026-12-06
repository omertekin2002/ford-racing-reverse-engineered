//! The playable Rust build of Ford Racing 3: one race on a real track, the player's car on the keyboard against five
//! AI rivals, natively (`fr3-play`) or in the browser (this crate built for `wasm32-unknown-unknown`, see `web/`).

pub mod app;
pub mod assets;
pub mod camera;
#[cfg(not(target_arch = "wasm32"))]
pub mod capture;
pub mod game;
pub mod hud;
pub mod session;

use app::Running;

#[cfg(not(target_arch = "wasm32"))]
mod report {
    use super::Running;

    pub fn ready(running: &Running) {
        println!("ready: {} on {}", running.game.session.track.id, running.adapter);
    }

    pub fn frame(_running: &Running, _frames: u64) {}

    pub fn exit(running: &Running, frames: u64) {
        let game = &running.game;
        let s = game.frame_times.summary().unwrap_or_default();
        let state = &game.session.player().step.physics.state;
        println!(
            "{frames} frames: mean {:.2} ms, p50 {:.2}, p95 {:.2}, p99 {:.2}; race {:?} at {:.1} s, player {:.0} mph",
            s[0],
            s[1],
            s[2],
            s[3],
            game.session.race.phase(),
            game.session.race.elapsed_race_time(),
            state.speed_mph
        );
    }

    pub fn error(message: &str) {
        eprintln!("fr3-play: {message}");
    }
}

#[cfg(target_arch = "wasm32")]
mod report {
    use std::cell::RefCell;

    use super::Running;

    thread_local! {
        pub static STATS: RefCell<String> = const { RefCell::new(String::new()) };
    }

    fn set(text: String) {
        STATS.with(|s| *s.borrow_mut() = text);
    }

    pub fn ready(running: &Running) {
        web_sys::console::log_1(
            &format!("fr3: ready, {} on {}", running.game.session.track.id, running.adapter).into(),
        );
    }

    pub fn frame(running: &Running, frames: u64) {
        let game = &running.game;
        let s = game.frame_times.summary().unwrap_or_default();
        let race = &game.session.race;
        let state = &game.session.player().step.physics.state;
        let standing = game.session.player_standing();
        let stats = running.renderer.stats();
        set(format!(
            "{{\"adapter\":\"{}\",\"frames\":{frames},\"steps\":{},\"meanMs\":{:.3},\"p50Ms\":{:.3},\"p95Ms\":{:.3},\"p99Ms\":{:.3},\"phase\":\"{:?}\",\"raceSeconds\":{:.3},\"mph\":{:.2},\"gear\":{},\"place\":{},\"lap\":{},\"progress\":{:.4},\"draws\":{},\"triangles\":{},\"size\":[{},{}]}}",
            running.adapter,
            game.session.steps,
            s[0],
            s[1],
            s[2],
            s[3],
            race.phase(),
            race.elapsed_race_time(),
            state.speed_mph,
            state.gear,
            standing.as_ref().map_or(0, |s| s.place),
            standing.as_ref().map_or(0.0, |s| s.lap),
            standing.as_ref().map_or(0.0, |s| s.progress),
            stats.draws,
            stats.triangles,
            running.config.width,
            running.config.height,
        ));
    }

    pub fn exit(_running: &Running, _frames: u64) {}

    pub fn error(message: &str) {
        web_sys::console::error_1(&format!("fr3: {message}").into());
        set(format!("{{\"error\":{message:?}}}"));
    }
}

fn report_ready(running: &Running) {
    report::ready(running);
}

fn report_frame(running: &Running, frames: u64) {
    report::frame(running, frames);
}

fn report_exit(running: &Running, frames: u64) {
    report::exit(running, frames);
}

fn report_error(message: &str) {
    report::error(message);
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;
    use winit::event_loop::EventLoop;
    use winit::platform::web::EventLoopExtWebSys;

    use crate::app::{App, RunOptions, UserEvent};
    use crate::assets::MemVfs;
    use crate::session::RaceSetup;

    /// The latest frame's statistics as JSON, for tests and the page.
    #[wasm_bindgen]
    pub fn fr3_stats() -> String {
        super::report::STATS.with(|s| s.borrow().clone())
    }

    async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
        let window = web_sys::window().ok_or("no window")?;
        let response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(url))
            .await
            .map_err(|e| format!("fetch {url}: {e:?}"))?;
        let response: web_sys::Response = response.dyn_into().map_err(|_| "not a Response")?;
        if !response.ok() {
            return Err(format!("fetch {url}: HTTP {}", response.status()));
        }
        let buffer = wasm_bindgen_futures::JsFuture::from(response.array_buffer().map_err(|e| format!("{e:?}"))?)
            .await
            .map_err(|e| format!("{e:?}"))?;
        Ok(js_sys::Uint8Array::new(&buffer).to_vec())
    }

    #[wasm_bindgen(start)]
    pub fn start() {
        console_error_panic_hook::set_once();
        wasm_bindgen_futures::spawn_local(async {
            if let Err(error) = run().await {
                super::report_error(&error);
            }
        });
    }

    async fn run() -> Result<(), String> {
        let window = web_sys::window().ok_or("no window")?;
        let params = web_sys::UrlSearchParams::new_with_str(&window.location().search().unwrap_or_default())
            .map_err(|e| format!("{e:?}"))?;
        let param = |name: &str| params.get(name);
        let pack_url = param("pack").unwrap_or_else(|| "race.pak".to_owned());
        let pack = fetch_bytes(&pack_url).await?;
        let vfs = MemVfs::from_pack(&pack)?;
        let mut setup = RaceSetup::default();
        if let Some(track) = param("track") {
            setup.track = track;
        }
        if let Some(car) = param("car") {
            setup.car = car;
        }
        if let Some(laps) = param("laps").and_then(|l| l.parse().ok()) {
            setup.laps = laps;
        }
        setup.autopilot = param("autopilot").is_some();
        let canvas = window
            .document()
            .and_then(|d| d.get_element_by_id("fr3"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
        let event_loop = EventLoop::<UserEvent>::with_user_event()
            .build()
            .map_err(|e| e.to_string())?;
        let options = RunOptions {
            anisotropy: param("aniso").and_then(|a| a.parse().ok()).unwrap_or(1),
            ..RunOptions::default()
        };
        let mut app = App::new(Box::new(vfs), setup, options, event_loop.create_proxy());
        app.canvas = canvas;
        event_loop.spawn_app(app);
        Ok(())
    }
}
