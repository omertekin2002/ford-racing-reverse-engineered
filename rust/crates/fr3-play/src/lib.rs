//! The playable Rust build of Ford Racing 3: one race on a real track, the player's car on the keyboard against five
//! AI rivals, natively (`fr3-play`) or in the browser (this crate built for `wasm32-unknown-unknown`, see `web/`).

pub mod app;
pub mod assets;
pub mod audio;
pub mod camera;
#[cfg(not(target_arch = "wasm32"))]
pub mod capture;
pub mod cup;
pub mod cup_progress;
pub mod field;
pub mod front;
pub mod game;
pub mod gameflow;
pub mod hud;
pub mod menu;
#[cfg(not(target_arch = "wasm32"))]
pub mod pack;
pub mod session;
pub mod turntable;
pub mod ui;

use app::Running;

#[cfg(not(target_arch = "wasm32"))]
mod report {
    use super::Running;

    pub fn ready(running: &Running) {
        println!(
            "ready: {} on {}, audio {}",
            running.front.screen_name(),
            running.adapter,
            if running.front.audio.has_device() {
                "on"
            } else {
                "unavailable"
            }
        );
    }

    pub fn frame(_running: &Running, _frames: u64) {}

    pub fn exit(running: &Running, frames: u64) {
        let front = &running.front;
        let s = front.frame_times.summary().unwrap_or_default();
        print!(
            "{frames} frames: mean {:.2} ms, p50 {:.2}, p95 {:.2}, p99 {:.2}; {}",
            s[0],
            s[1],
            s[2],
            s[3],
            front.screen_name()
        );
        match &front.game {
            Some(game) => println!(
                ", {} on {} in the {}: {:?} at {:.1} s, player {:.0} mph",
                game.session.setup.mode.name(),
                game.session.track.id,
                game.session.player().car_id,
                game.session.race.phase(),
                game.session.race.elapsed_race_time(),
                game.session.player().step.physics.state.speed_mph
            ),
            None => println!(),
        }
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
        web_sys::console::log_1(&format!("fr3: ready, {} on {}", running.front.screen_name(), running.adapter).into());
    }

    pub fn frame(running: &Running, frames: u64) {
        let front = &running.front;
        let s = front.frame_times.summary().unwrap_or_default();
        let stats = running.renderer.stats();
        let mut json = format!(
            "{{\"adapter\":\"{}\",\"frames\":{frames},\"screen\":\"{}\",\"ui\":\"{}\",\"meanMs\":{:.3},\"p50Ms\":{:.3},\"p95Ms\":{:.3},\"p99Ms\":{:.3},\"draws\":{},\"triangles\":{},\"size\":[{},{}],\"audio\":{}",
            running.adapter,
            front.screen_name(),
            front.state_name(),
            s[0],
            s[1],
            s[2],
            s[3],
            stats.draws,
            stats.triangles,
            running.config.width,
            running.config.height,
            front.audio.has_device(),
        );
        if let Some(message) = &front.menu.message {
            json.push_str(&format!(",\"message\":{message:?}"));
        }
        if let Some(ui) = &front.ui {
            // The cup kept between rounds (`fr3.cupProgress.v1`), and on CMPSL the selected cup's text.
            if let Some(saved) = ui.menu.saved_cup() {
                json.push_str(&format!(
                    ",\"savedCup\":{{\"cupId\":{},\"roundIndex\":{}}}",
                    serde_json::Value::from(saved.definition.id.as_str()),
                    saved.round_index()
                ));
            }
            if ui.state() == crate::ui::menu::State::CupSelect {
                let text = (ui.menu.draw_items(&ui.assets).into_iter())
                    .find(|item| item.id.eq_ignore_ascii_case("COMP_DESC_TEXT") && item.list_row.is_none())
                    .and_then(|item| item.text);
                if let Some(text) = text {
                    json.push_str(&format!(",\"cupText\":{}", serde_json::Value::from(text)));
                }
            }
        }
        if let Some(game) = &front.game {
            let race = &game.session.race;
            let state = &game.session.player().step.physics.state;
            let standing = game.session.player_standing();
            json.push_str(&format!(
                ",\"steps\":{},\"mode\":\"{}\",\"laps\":{},\"difficulty\":{},\"track\":\"{}\",\"car\":\"{}\",\"phase\":\"{:?}\",\"raceSeconds\":{:.3},\"mph\":{:.2},\"gear\":{},\"place\":{},\"lap\":{},\"progress\":{:.4},\"stillRacing\":{}",
                game.session.steps,
                game.session.setup.mode.name(),
                // The laps raced: OVERTAKE and DRAFTING fix theirs whatever ?laps= asked.
                race.laps(),
                game.session.setup.difficulty,
                game.session.track.id,
                game.session.player().car_id,
                race.phase(),
                race.elapsed_race_time(),
                state.speed_mph,
                state.gear,
                standing.as_ref().map_or(0, |s| s.place),
                standing.as_ref().map_or(0.0, |s| s.lap),
                standing.as_ref().map_or(0.0, |s| s.progress),
                (0..game.session.racers.len()).filter(|&i| game.session.is_racing(i)).count(),
            ));
            let opponents: Vec<String> = (game.session.racers[1..].iter())
                .map(|r| format!("{:?}", r.car_id))
                .collect();
            json.push_str(&format!(",\"opponents\":[{}]", opponents.join(",")));
            if let Some(o) = race.overtake() {
                json.push_str(&format!(
                    ",\"overtakes\":{},\"required\":{},\"timeLeft\":{:.2}",
                    o.overtakes, o.required, o.time_left
                ));
            }
            if let Some(d) = race.drafting() {
                json.push_str(&format!(
                    ",\"caught\":{},\"rivals\":{},\"timeLeft\":{:.2},\"targetPower\":{}",
                    d.caught,
                    d.rivals,
                    d.time_left,
                    d.target
                        .as_ref()
                        .map_or("null".to_owned(), |t| format!("{:.3}", t.power))
                ));
            }
        }
        json.push('}');
        set(json);
    }

    pub fn exit(_running: &Running, _frames: u64) {}

    pub fn error(message: &str) {
        web_sys::console::error_1(&format!("fr3: {message}").into());
        set(format!("{{\"error\":{message:?}}}"));
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::fetch_bytes;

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
    use crate::front::{Files, MANIFEST, Manifest};
    use crate::session::{self, RaceSetup};

    /// The latest frame's statistics as JSON, for tests and the page.
    #[wasm_bindgen]
    pub fn fr3_stats() -> String {
        super::report::STATS.with(|s| s.borrow().clone())
    }

    /// Fetches `url`'s bytes, taking the download the page started early if it started one: `index.html` puts a
    /// promise of the `ArrayBuffer` for each file it prefetches in `window.fr3Prefetched` (a `Map` by URL). A
    /// prefetch that failed is fetched again.
    pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
        let window = web_sys::window().ok_or("no window")?;
        if let Some(buffer) = take_prefetched(&window, url).await {
            return Ok(js_sys::Uint8Array::new(&buffer).to_vec());
        }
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

    async fn take_prefetched(window: &web_sys::Window, url: &str) -> Option<JsValue> {
        let map: js_sys::Map = js_sys::Reflect::get(window, &"fr3Prefetched".into())
            .ok()?
            .dyn_into()
            .ok()?;
        let key = JsValue::from_str(url);
        let promise: js_sys::Promise = map.get(&key).dyn_into().ok()?;
        map.delete(&key);
        let buffer = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
        buffer.is_instance_of::<js_sys::ArrayBuffer>().then_some(buffer)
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
        let pack_url = param("pack").unwrap_or_else(|| "base.pak".to_owned());
        let pack = fetch_bytes(&pack_url).await?;
        // Any race option skips the menu, unless `menu` asks for it.
        let race = [
            "track",
            "car",
            "laps",
            "mode",
            "autopilot",
            "race",
            "opponents",
            "field",
            "cup",
            "round",
        ]
        .iter()
        .any(|name| param(name).is_some())
            && param("menu").is_none();
        // A COMP.DAT cup round (`cup=COMPETITIONn&round=k`), raced instead of the options above.
        let cup = crate::cup::CupLaunch::parse(param("cup").as_deref(), param("round").as_deref())?;
        let mut vfs = MemVfs::from_pack(&pack)?;
        let mut loaded = std::collections::BTreeSet::new();
        // The front end's pack, fetched with the base (the page starts both), with the title's background when the
        // page opens on the menus; the other backgrounds come once the title is up. Without it the simple menu runs.
        if param("pack").is_none() {
            let mut packs = vec![crate::front::UI_PACK];
            if !race {
                packs.push(crate::front::UI_TITLE_PACK);
            }
            for name in packs {
                match fetch_bytes(name).await.and_then(|bytes| MemVfs::from_pack(&bytes)) {
                    Ok(ui) => {
                        vfs.extend(ui);
                        loaded.insert(name.to_owned());
                    }
                    Err(error) => log::warn!("{error}"),
                }
            }
        }
        let manifest = fr3_vfs::Vfs::read(&vfs, MANIFEST)
            .map(|bytes| Manifest::parse(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        let files = Files::Packs { vfs, manifest, loaded };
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
        if let Some(mode) = param("mode") {
            setup.mode = session::playable_mode(&mode.to_uppercase()).ok_or(format!("unknown mode {mode}"))?;
        }
        if let Some(level) = param("difficulty").and_then(|d| d.parse().ok()) {
            setup.difficulty = level;
        }
        if let Some(count) = param("opponents") {
            setup.opponent_count = (count.parse().ok())
                .filter(|n| *n <= crate::field::MAX_FIELD)
                .ok_or(format!("opponents={count}: 0 to 5"))?;
        }
        let field = param("field")
            .map(|name| crate::ui::menu::FieldType::parse(&name).ok_or(format!("field={name}: same or mixed")))
            .transpose()?;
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
            race: race || cup.is_some(),
            field,
            cup,
            ..RunOptions::default()
        };
        let mut app = App::new(files, setup, options, event_loop.create_proxy());
        app.canvas = canvas;
        event_loop.spawn_app(app);
        Ok(())
    }
}
