//! The loaded race: how it is made, goes on, stops, is drawn and heard, and taken down.

use std::collections::BTreeSet;

use fr3_api::draw::{RaceDraw, View};
use fr3_api::ui2d::DrawList;
use fr3_audio::original::RaceSetup;
use fr3_audio::original::music::List;
use fr3_base::{Mat, vec3};
use fr3_career::race_setup;
use fr3_career::race_setup::Flow;
use fr3_input::Context as Keys;
use fr3_sim::camera::between::Between;
use fr3_sim::camera::free;
use fr3_sim::collision::props;
use fr3_sim::draw::{picture, race_draw};
use fr3_sim::effects::{self, Before};
use fr3_sim::replay::mode;
use fr3_sim::sound::race_sound;
use fr3_sim::world::race::{PlayerSettings, race_state};
use fr3_sim::world::{Car, CarId, World};
use fr3_sim::{create, session, tick};
use fr3_ui::Module;
use fr3_ui::hud::{Hud, HudSettings};

use super::flow::{Show, Stage, kind};
use super::load::{self, Around, Loader};
use super::pacing::{COUNTS, counts};
use super::{Game, Page};
use crate::host::Force;

/// Keys of the free camera (the shipped ini), by DirectInput number.
mod key {
    pub const TOGGLE: usize = 0x44;
    pub const RESET: usize = 0x57;
    pub const HUD: usize = 0x43;
    pub const PAUSE: usize = 0x41;
    pub const WIDER: usize = 0xc9;
    pub const NARROWER: usize = 0xd1;
    pub const ROLL: [usize; 3] = [0x2c, 0x2e, 0x2d];
    pub const MOVE: [usize; 4] = [0x11, 0x1f, 0x1e, 0x20];
    pub const UP: usize = 0x10;
    pub const DOWN: usize = 0x12;
    /// MapVirtualKey gives the left ones of Ctrl, Shift and Alt, and those are up in the exe's list of keys (0x47824c): these three do nothing.
    pub const ALSO_DOWN: usize = 0x1d;
    pub const FAST: usize = 0x2a;
    pub const SLOW: usize = 0x38;
}

/// Seconds that the original sleeps while it loads the models of a car or a track.
const SET_WAIT: f64 = 0.045;

/// A race and its pictures.
pub struct Live {
    /// The simulation.
    pub world: World,
    /// The HUD.
    pub hud: Hud,
    /// The race after the last tick.
    pub draw: RaceDraw,
    before: Between,
    /// Where the last picture shows the cars.
    shown: Vec<(usize, Mat)>,
}

impl Live {
    /// A race that [`create::create_undrawn`] has made, before its first tick.
    pub fn new(mut world: World, hud: Hud) -> Self {
        let first = RaceDraw {
            views: std::mem::take(&mut world.output.first_views),
            ..race_draw(&world)
        };
        Self {
            draw: first,
            world,
            hud,
            before: Between::default(),
            shown: Vec::new(),
        }
    }

    /// A tick. `then` comes before the race is taken for the next pictures.
    pub fn tick(&mut self, then: impl FnOnce(&mut World)) {
        let w = &mut self.world;
        // a view that the input of this pass has switched off (F1) is off already, one that it has switched on is not yet on
        let on = |v: &View| {
            w.directors
                .iter()
                .any(|d| d.player == i32::from(v.player) && d.enabled == 1)
        };
        self.draw.views.retain(on);
        self.before.before_tick(&self.draw, w.clock.frozen == 0);
        tick::game_tick(w);
        if w.clock.rate_index == 0 {
            self.before.stood();
        }
        then(w);
        self.draw = race_draw(w);
    }

    /// The race as a picture shows it: at a part of the way between the last two ticks, or as it stands. `dt`: the time of the ticks since the
    /// picture before.
    pub fn picture(&mut self, between: Option<(f32, u32)>, camera: &mut free::FreeCamera, dt: f32) -> RaceDraw {
        let mut seen = self.draw.clone();
        if let Some((part, wait)) = between {
            self.before.place(&mut seen, part, wait);
        }
        seen.paused = self.world.session.paused != 0;
        seen.views.iter_mut().for_each(|view| camera.place(view));
        let cars = seen.cars.iter().filter(|c| !c.ghost);
        self.shown = cars.map(|c| (usize::from(c.car), c.matrix)).collect();
        picture(&mut self.world, &seen, dt)
    }

    /// The HUD of that picture. The plugin puts the cars back behind it (P:8590): the dots of the map and the turn-round sign go by the places
    /// that the picture shows.
    pub fn draw_hud(&mut self, settings: HudSettings, dt: f32, list: &mut DrawList) {
        let mut swap = |cars: &mut [Car]| {
            for (car, matrix) in &mut self.shown {
                std::mem::swap(&mut cars[*car].matrix, matrix);
            }
        };
        swap(&mut self.world.cars);
        self.hud.draw(&mut self.world, settings, dt, list);
        swap(&mut self.world.cars);
    }
}

impl Game {
    /// What the race reads of the profile (0x8d9960).
    fn settings(&self) -> [PlayerSettings; 2] {
        let Some(p) = self.career.profile() else {
            return [PlayerSettings::default(); 2];
        };
        std::array::from_fn(|i| PlayerSettings {
            automatic: p.automatic != 0,
            camera: p.camera[i],
            catch_up: p.catch_up != 0,
            wheel_strength: p.feedback_strength[i],
            wheel_linearity: p.wheel_linearity[i],
            controller: p.controller[i],
            vibration: p.vibration[i] != 0,
        })
    }

    /// 0x49f610. The loading picture is on the screen.
    pub(super) async fn make_race(&mut self) -> Result<(), String> {
        let demo = self.demo.runs();
        let flow = if demo { Flow::Demo } else { self.flow.flow() };
        if self.again {
            race_setup::restart(&self.career, &mut self.flow.race, flow);
        }
        let race = self.flow.race.clone();
        self.flow.choose(&race);
        let files = Loader::wanted(&self.career, &race);
        // 0x4388a0 looks nine times, with 5 ms between, until a set of models is there; a race made again has them
        let sets = files.iter().collect::<BTreeSet<_>>().len();
        let loaded = self.host.now() + if self.again { 0.0 } else { sets as f64 * SET_WAIT };
        self.files.prepare(&files).await;
        self.sound.load_music(List::Race, &mut self.generators.engine)?;

        let (window, refresh_rate) = {
            let state = self.host.state();
            (state.window, state.refresh_rate)
        };
        let mut rng = self.generators.clone();
        rng.game = self.career.rng;
        let last = self.last.take();
        let around = Around {
            flow: (if demo { 1 } else { self.flow.flow().numbers().0 }, self.flow.single),
            settings: self.settings(),
            menu_liveries: self.flow.menu_liveries,
            rng,
            game_time: self.game_time,
            refresh_rate,
            segment_limits: last.as_ref().map_or(props::FIRST_LIMITS, |w| create::segment_limits(w)),
            window,
            tick_dt: self.tick_dt,
            demo,
            before: Some(Before {
                effects: self.effects.clone(),
                again: self.again,
            }),
            replay: if std::mem::take(&mut self.watch) {
                self.recording.clone()
            } else {
                None
            },
        };
        let setup = self.loader.setup(&self.career, &race, flow, around)?;
        let mut world = create::create_undrawn(setup);
        self.standing = false;
        if let Some(last) = &last {
            create::carry_on(&mut world, last);
            if self.again && last.clock.replay_mode == mode::RECORDING {
                // the recording of a race that RESTART has cut off ends when the next one begins, with the countdown
                world.clock.replay_mode = mode::RECORDING;
            }
        }
        self.clear_new_records();

        let track = world.flow.race.track.clone();
        let humans = world.flow.race.humans.max(0) as usize;
        let cars = load::drawn_cars(&self.career, &race);
        let kinds: Vec<i32> = {
            let renderer = &mut self.host.state_mut().renderer;
            // 0x49f672: the track stays when the race is made again
            if self.again {
                renderer.restart_race(&cars)?;
            } else {
                renderer.load_race(&track, humans.max(1), &cars)?;
            }
            renderer.moving_objects().iter().map(|m| m.0).collect()
        };
        let heard = load::by_grid(&race, |e| {
            let name = &self.career.content.cars[e.car].name;
            let record = world.db.cars.iter().find(|c| c.name == *name);
            (record.map_or(0, |c| c.index as u16), e.player >= 0)
        });
        self.sound.load_race(RaceSetup {
            track: &track,
            cars: &heard,
            humans,
            mode: race.mode,
            animated: &kinds,
        })?;
        self.sound
            .first_listeners(&std::mem::take(&mut world.output.first_listeners));
        let hud = match self.hud.take().filter(|_| self.again) {
            Some(hud) => hud,
            None => Hud::new(&self.files.get, &self.career.content, &world),
        };
        self.live = Some(Live::new(world, hud));
        self.enter_network_race();
        (self.unseen, self.new_step) = (0.0, true);
        self.wait_until(loaded).await;
        Ok(())
    }

    /// 0x532460: the marks of new times go when a race is made and when it is taken down.
    fn clear_new_records(&mut self) {
        if let Some(slot) = self.career.current {
            self.career.records[slot].clear_new();
        }
    }

    /// 0x49f8f0. Some of the race goes on in the next one.
    pub(super) fn destroy_race(&mut self) {
        let Some(live) = self.live.take() else { return };
        let elapsed = self.since_mix();
        self.sound.release(elapsed);
        let Live { world, hud, .. } = live;
        self.career.rng = world.rng.game;
        self.generators = world.rng.clone();
        self.game_time = world.clock.game_time;
        self.standing = world.clock.time_scale == 0.0;
        self.effects = effects::taken_down(&world, self.again);
        self.last = Some(Box::new(world));
        self.hud = Some(hud);
        self.input.race_destroyed();
        self.clear_new_records();
        self.stopped_by_focus = false;
    }

    /// A tick of the race (0x49a6a0 with step 1), with this row of the frame table.
    pub(super) fn tick(&mut self, row: i32) {
        let settings = self.settings();
        let state = self.host.state();
        let (window, refresh_rate) = (state.window, state.refresh_rate);
        drop(state);
        let Some(live) = &mut self.live else { return };
        let w = &mut live.world;
        (w.clock.rate_index, w.clock.replay_rate_index) = (row, 0);
        (w.clock.refresh_rate, w.clock.frame_dt) = (refresh_rate, self.pacing.frame_dt);
        (w.window, w.settings) = (window, settings);
        w.speaking = self.sound.is_speaking();
        let counting = w.session.flags & 1 != 0;
        let raced = w.flow.stage != session::stage::RACE_OVER;
        live.tick(|w| self.online.game.after_ticks(w));
        let w = &mut live.world;
        self.tick_dt = w.clock.tick_dt;
        // P:ba99 with SSE, which rounds to the nearest
        self.unseen += w.clock.tick_dt;
        self.new_step = true;
        // 0x4d3610: a change of the view stays in the profile, and does not count as a change of the settings
        if let Some(p) = self.career.profile_mut().filter(|_| w.clock.attract_demo == 0) {
            p.camera = w.settings.each_ref().map(|s| s.camera);
        }
        let started = !counting && w.session.flags & 1 != 0;
        let over = raced && w.flow.stage == session::stage::RACE_OVER;
        self.take_output();
        if started {
            self.set_race_keys();
        }
        if over {
            self.close_pause_menu();
            self.flow.go(Stage::RaceOver);
            self.set_keys(Keys::None);
        }
    }

    /// A network race has ended behind the pause menu or the options that were opened from it: the results take its place.
    fn close_pause_menu(&mut self) {
        if self.flow.kind == kind::OPTIONS {
            self.flow.restore_kind();
        }
        self.page = Page::Wanted;
    }

    /// The demo has come to the end of its race.
    pub(super) fn demo_is_over(&self) -> bool {
        self.demo.runs() && (self.live.as_ref()).is_some_and(|l| l.world.output.demo_over)
    }

    /// The countdown of the race has begun.
    pub(super) fn is_counting(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.world.session.flags & 1 != 0)
    }

    /// The driving keys, or those of a replay (0x4ecc80).
    pub(super) fn set_race_keys(&mut self) {
        let Some(live) = &self.live else { return };
        let w = &live.world;
        let keys = if w.clock.replay_mode == mode::PLAYING {
            Keys::Replay
        } else {
            Keys::Race {
                humans: w.flow.race.humans.clamp(0, 2) as u8,
            }
        };
        if w.clock.attract_demo == 0 {
            self.set_keys(keys);
        }
    }

    /// Takes sounds, forces and lap records out of the race.
    pub(super) fn take_output(&mut self) {
        let Some(live) = &mut self.live else { return };
        let output = &mut live.world.output;
        let sounds = std::mem::take(&mut output.sounds);
        let forces = std::mem::take(&mut output.wheel_forces);
        let records = std::mem::take(&mut output.records);
        let offers: Vec<_> = (records.iter())
            .map(|r| (live.world.db.cars[r.car.i()].name.clone(), r.time_ms))
            .collect();
        self.hear(&sounds);
        let now = (self.host.now() * 1000.0) as u64 as u32;
        for (player, force) in forces {
            self.input.wheel_force(usize::from(player), force, now);
        }
        // 0x4ec810
        for (car, time) in offers {
            let (Some(slot), Some(car)) = (self.career.current, self.career.content.car_by_name(&car)) else {
                continue;
            };
            let car = &self.career.content.cars[car];
            let name = self.career.profiles[slot].high_score_name.to_string();
            self.career.records[slot].insert(self.flow.race.track, car.class as usize, time, car.text, &name);
        }
    }

    pub(super) fn draw_hud(&mut self, dt: f32, list: &mut DrawList) {
        let settings = self.career.profile().map_or(
            HudSettings {
                units: 1,
                track_map: true,
            },
            |p| HudSettings {
                units: p.units,
                track_map: p.track_map != 0,
            },
        );
        let Some(live) = self.live.as_mut().filter(|_| !self.camera.hud_hidden) else {
            return;
        };
        live.draw_hud(settings, dt, list);
        let bests = live.hud.take_bests();
        if let Some(p) = self.career.profile_mut() {
            for (best, new) in [&mut p.best_drift, &mut p.best_air, &mut p.best_wheelspin]
                .into_iter()
                .zip(bests)
            {
                *best = new.unwrap_or(*best);
            }
        }
        self.take_output();
    }

    /// Engines, tyres and ambience after the pass (0x4948d0). `ticked`: it had a tick.
    pub(super) fn race_sounds(&mut self, ticked: bool) {
        let Some(live) = &self.live else { return };
        let mut race = race_sound(&live.world);
        race.ticked = ticked;
        let objects = self.host.state().renderer.moving_objects();
        race.animated = objects.iter().map(|(_, [x, y, z])| vec3(*x, *y, *z)).collect();
        self.sound.race(&race);
    }

    /// Carries out [`Force::Put`] and [`Force::Way`], before the pictures of the pass: they turn the wheels.
    pub(super) fn put_cars(&mut self) {
        let mut state = self.host.state_mut();
        let Some(live) = &mut self.live else { return };
        let own = live.world.session.players[0];
        state.forced.retain(|&force| {
            let (car, laps, speed) = match force {
                Force::Put(car, laps, speed) => (Some(CarId::new(car)), laps, speed),
                Force::Way(laps, speed) => (own, laps, speed),
                _ => return true,
            };
            if let Some(car) = car {
                create::place_car(&mut live.world, car, laps, 0.0, speed);
                // the pictures until the next tick show it there
                live.draw = race_draw(&live.world);
            }
            false
        });
    }

    /// Carries out [`Force`].
    pub(super) fn force_results(&mut self) {
        let mut state = self.host.state_mut();
        if let (Some(live), Some(&Force::Left(left))) = (&mut self.live, state.forced.first()) {
            live.world.network.time_left = left;
            state.forced.clear();
        }
        // the cars race on behind the results and change places: the result holds as long as that page is open
        let Some(live) = self
            .live
            .as_mut()
            .filter(|_| self.flow.module == Some(Module::RaceResults))
        else {
            // a car that was asked for while this pass waited for the display is put there in the next one
            let raced = self.live.is_some();
            return (state.forced).retain(|f| raced && matches!(f, Force::Way(..) | Force::Put(..)));
        };
        let w = &mut live.world;
        for force in state.forced.iter().copied() {
            match force {
                Force::Won(won) => w.flow.results.won = won,
                Force::Finished(finished) => w.flow.results.finished[0] = finished,
                Force::Way(..) | Force::Put(..) | Force::Left(_) => {}
                Force::Place(place) => {
                    let Some(own) = w.session.players[0].map(|c| c.i()) else {
                        continue;
                    };
                    let place = place as u8;
                    if let Some(other) = w
                        .cars
                        .iter()
                        .position(|c| c.place == place && w.cars[own].place != place)
                    {
                        w.cars[other].place = w.cars[own].place;
                    }
                    w.cars[own].place = place;
                }
            }
        }
    }

    /// The pause menu of a player. `stop` is [`session::pause`] or [`session::stop`].
    pub(super) fn pause(&mut self, player: usize, stop: fn(&mut World) -> bool) {
        let Some(live) = &mut self.live else { return };
        if !stop(&mut live.world) {
            return;
        }
        self.flow.show = Show::RaceAndPage;
        self.flow.open(if player == 1 {
            Module::PauseOptionsPlayer2
        } else {
            Module::PauseOptionsPlayer1
        });
        self.page = Page::Wanted;
        self.tell_network();
        self.take_output();
    }

    /// Lets `f` start the time of the race again. Until its next tick the last measured time counts as its tick (0x4f8f4f).
    fn go_on(&mut self, f: impl FnOnce(&mut World)) {
        if let Some(live) = &mut self.live {
            live.world.clock.frame_dt = self.pacing.frame_dt;
            f(&mut live.world);
        }
        self.tell_network();
        self.take_output();
    }

    /// 0x49f000: CONTINUE.
    pub(super) fn resume(&mut self) {
        self.go_on(session::resume);
        self.flow.show = Show::Race;
        self.flow.go(Stage::Race);
        self.set_race_keys();
    }

    /// END RACE and EXIT REPLAY.
    pub(super) fn give_up(&mut self) {
        self.go_on(session::request_end);
        self.flow.show = Show::Race;
        self.flow.go(Stage::Race);
    }

    /// 0x4f01a0, before RESTART: the race has a result, and its laps count for the records.
    pub(super) fn write_results(&mut self) {
        self.go_on(session::write_results);
    }

    /// 0x49f0e0: RESTART and RETRY.
    pub(super) fn restart(&mut self) {
        self.set_keys(Keys::None);
        self.flow.go(Stage::Restart);
    }

    /// 0x499eb0, 0x499ea0: without the window's focus a race opens its pause menu; an intro, a countdown and the race behind the results only stop.
    pub(super) async fn follow_focus(&mut self, focused: bool) -> Result<(), String> {
        if std::mem::replace(&mut self.focused, focused) == focused {
            return Ok(());
        }
        if focused {
            if std::mem::take(&mut self.stopped_by_focus) {
                self.go_on(|w| session::set_time_scale(w, 1.0));
            }
            return Ok(());
        }
        if self.demo.runs() {
            return self.end_demo().await;
        }
        let Some(live) = &mut self.live else { return Ok(()) };
        if live.world.session.paused != 0 {
            return Ok(());
        }
        if live.world.flow.race_state == race_state::RACING {
            self.pause(0, session::stop);
        } else {
            session::set_time_scale(&mut live.world, 0.0);
            self.stopped_by_focus = true;
        }
        Ok(())
    }

    /// The free camera asks for its keys itself (P:1ee0).
    pub(super) fn free_camera(&mut self, keys: &[bool; 256], mouse: [f32; 2]) {
        let held = free::Keys {
            toggle: keys[key::TOGGLE],
            reset: keys[key::RESET],
            hud: keys[key::HUD],
            pause: keys[key::PAUSE],
            wider: keys[key::WIDER],
            narrower: keys[key::NARROWER],
            roll_left: keys[key::ROLL[0]],
            roll_right: keys[key::ROLL[1]],
            roll_reset: keys[key::ROLL[2]],
            forward: keys[key::MOVE[0]],
            back: keys[key::MOVE[1]],
            left: keys[key::MOVE[2]],
            right: keys[key::MOVE[3]],
            up: keys[key::UP],
            down: keys[key::DOWN] || keys[key::ALSO_DOWN],
            fast: keys[key::FAST],
            slow: keys[key::SLOW],
        };
        // P:1f37 by the clock itself, not by the length of a pass or tick: at 60 Hz mostly 1/60 s, and now and then two passes at the same time
        let now = counts(self.host.now());
        let seconds = self
            .camera_moved
            .map_or(0.0, |last| (now - last) as f32 / COUNTS as f32);
        self.camera_moved = Some(now);
        let outcome = self.camera.update(&free::Input {
            keys: held,
            mouse,
            seconds,
            in_race: self.live.is_some(),
        });
        self.host.state_mut().mouse_held = self.camera.on;
        if let Some(freeze) = outcome.freeze {
            self.go_on(|w| session::set_time_scale(w, if freeze { 0.0 } else { 1.0 }));
            if !freeze {
                self.pacing.restart(self.host.now());
            }
        }
    }
}
