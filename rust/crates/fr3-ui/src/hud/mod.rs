//! The race HUD (`hud.md`). Task: hud.
//!
//! | file | holds |
//! |---|---|
//! | `layout` | places of the parts, one player and the two halves of a split screen |
//! | `paint` | pictures, needles, texts, digits, clipped bars |
//! | `dials` | tachometer, speedometer, gear |
//! | `map` | track map |
//! | `panels` | the panels, and which mode shows what |
//! | `queue` | countdown, banners, name lists; their clock is [`fr3_sim::overlay`] |
//!
//! Panels stay as long as the mode has its callbacks; everything but the queue disappears with the driving cameras.

mod dials;
mod layout;
mod map;
mod paint;
mod panels;
mod queue;

use crate::Files;
use fr3_api::ui2d::DrawList;
use fr3_career::content::Content;
use fr3_career::text::Texts;
use fr3_sim::modes::{self, drafting};
use fr3_sim::overlay::{self, colour, stunts};
use fr3_sim::replay;
use fr3_sim::track::progress::wrong_way;
use fr3_sim::world::camera::group;
use fr3_sim::world::overlay::{Word, Words};
use fr3_sim::world::{CarId, World};
use layout::Layout;
use map::Map;
use paint::{Kit, Painter};
use std::collections::HashMap;

/// Flow type of a split screen race.
const SPLIT_SCREEN: i32 = 3;

/// Profile settings that the HUD reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudSettings {
    /// 1 km/h, 2 mph.
    pub units: i32,
    /// The map is shown.
    pub track_map: bool,
}

/// The HUD of one race.
pub struct Hud {
    files: Files,
    kit: Kit,
    map: Map,
    names: Names,
    /// Best drift, air and wheel spin of the race that the profile has not got yet.
    bests: [Option<f32>; 3],
    /// The unit in which the distance line of DRAFTING was written last (0x4f0f10): it is written once per second, so it keeps an old unit until then.
    distance_units: i32,
}

/// Texts by id and names of cars.
struct Names {
    texts: Texts,
    /// Text ids of the short names by the type of the car (CARDATA).
    cars: HashMap<String, i32>,
}

impl Names {
    fn text(&self, id: i32) -> &str {
        self.texts.get(id)
    }

    /// Short name of a car (record +0x4c).
    fn car(&self, w: &World, car: CarId) -> &str {
        let record = w.cars[car.i()].record.map(|r| &w.db.cars[r.i()].name);
        let id = record.and_then(|name| self.cars.get(&name.to_ascii_uppercase()));
        self.text(id.copied().unwrap_or(0))
    }

    fn words(&self, w: &World, words: &Words) -> String {
        let word = |word: &Word| match word {
            Word::Id(id) => self.text(i32::from(*id)).to_owned(),
            Word::Raw(s) => s.clone(),
            Word::CarName(car) => self.car(w, *car).to_owned(),
        };
        words.iter().map(word).collect()
    }
}

/// The view of one player while it is drawn.
struct View<'a> {
    world: &'a World,
    names: &'a Names,
    layout: &'static Layout,
    settings: HudSettings,
    /// [`Hud::distance_units`].
    distance_units: i32,
    split: bool,
    player: usize,
    /// The car that the player looks at.
    car: CarId,
}

fn window(w: &World) -> [i32; 2] {
    w.window.map(|v| v as i32)
}

impl Hud {
    /// For a race that is loaded (0x52ae90, 0x52afc1, 0x52b660): reads pictures and fonts and makes the map. After RESTART the original goes on with what it
    /// has (0x49f6e9 calls 0x52b660 only, which empties the queue): keep this object then. The queue is in the new world.
    pub fn new(files: &Files, content: &Content, world: &World) -> Self {
        let cars = content.cars.iter();
        Self {
            files: files.clone(),
            kit: Kit::load(files, window(world)),
            map: Map::new(world),
            names: Names {
                texts: content.texts.clone(),
                cars: cars.map(|c| (c.name.to_ascii_uppercase(), c.short_text)).collect(),
            },
            bests: [None; 3],
            distance_units: 0,
        }
    }

    /// Draws all views and the queue (0x52bcd0), and does what belongs to that: start messages become banners, what the HUD counts goes on by `step`,
    /// steps of the queue that are drawn first play their sounds ([`fr3_sim::world::Output::sounds`]). `step` is the time of the ticks since the last
    /// drawn frame, 0 for a frame between two ticks.
    ///
    /// Do not call it while the HUD is switched off (F9) or the race is paused: nothing of all that happens then in the original.
    pub fn draw(&mut self, world: &mut World, settings: HudSettings, step: f32, out: &mut DrawList) {
        if self.kit.screen != window(world) {
            self.kit = Kit::load(&self.files, window(world));
            self.map = Map::new(world);
        }
        if world.clock.replay_mode != replay::mode::PLAYING {
            let mut p = Painter::new(&self.kit, out);
            // the session's list of directors begins with the one made last
            for i in (0..world.directors.len()).rev() {
                if world.clock.attract_demo != 0 {
                    attract(&mut p, &self.names);
                } else if let Some((car, player, group)) = view(world, i) {
                    self.map.place(player, group);
                    if let Some(text) = world.overlay.start_message.get_mut(player).and_then(Option::take) {
                        overlay::banner(world, player, vec![Word::Id(text)]);
                    }
                    if !matches!(group, group::BONNET | group::CHASE_HIGH | group::CHASE_LOW) {
                        continue;
                    }
                    let split = world.flow.flow == SPLIT_SCREEN;
                    if drafting::writes_distance(world) {
                        self.distance_units = settings.units;
                    }
                    let units = self.distance_units;
                    let view = View::new(world, &self.names, settings, units, player, car);
                    view.dials(&mut p, group);
                    view.turn_round(&mut p);
                    view.map(&mut p, &self.map);
                    if !split {
                        let rows = stunts::advance(world, car, step);
                        View::new(world, &self.names, settings, units, player, car).stunts(&mut p, &rows.shown);
                        for (best, new) in self.bests.iter_mut().zip(rows.bests) {
                            *best = new.or(*best);
                        }
                    }
                    View::new(world, &self.names, settings, units, player, car).panels(&mut p);
                    modes::view_drawn(world, car, player, step);
                }
                p.flush();
            }
            overlay::lay_out_messages(world);
            queue::draw(&mut p, world, &self.names);
        }
        overlay::drawn(world);
    }

    /// New bests of the race for the profile, once each: drift, air (m), wheel spin (s). The profile takes them although its own may be higher
    /// (0x4a13e0, 0x4a1440, 0x4a1410; `save-profile.md` 5).
    pub fn take_bests(&mut self) -> [Option<f32>; 3] {
        std::mem::take(&mut self.bests)
    }
}

/// Car, player and camera group of a director; `None` when nothing of the HUD happens in his view.
fn view(w: &World, director: usize) -> Option<(CarId, usize, i32)> {
    let d = &w.directors[director];
    let camera = &w.cameras[d.active?.i()];
    let group = match camera.group {
        // the mirror counts as the next active camera
        group::MIRROR => w.cameras[camera.next_active?.i()].group,
        group => group,
    };
    let player = usize::try_from(d.player).ok()?;
    (camera.group != group::INTRO).then_some((d.subject?, player, group))
}

/// 0x52c380.
fn attract(p: &mut Painter, names: &Names) {
    p.picture("fordrace", [32.0, 32.0], 8, colour::GREY);
    p.text(names.text(0x187), [608.0, 45.0], 1, 9, colour::GREY);
    p.text(names.text(0x245), [320.0, 440.0], 1, 1, colour::GREY);
}

impl<'a> View<'a> {
    fn new(
        world: &'a World,
        names: &'a Names,
        settings: HudSettings,
        distance_units: i32,
        player: usize,
        car: CarId,
    ) -> Self {
        let split = world.flow.flow == SPLIT_SCREEN;
        Self {
            world,
            names,
            layout: Layout::of(split, player),
            settings,
            distance_units,
            split,
            player,
            car,
        }
    }
}

impl View<'_> {
    /// 0x52e390.
    fn turn_round(&self, p: &mut Painter) {
        if wrong_way(self.world, self.car) {
            p.picture("turnrnd", self.layout.turn_round, 4, colour::HALF_GREY);
        }
    }

    /// 0x52e4a0, 0x52f8b0: only for a single human.
    fn map(&self, p: &mut Painter, map: &Map) {
        if self.settings.track_map && self.world.flow.race.humans == 1 {
            map.draw(p, self.world, self.car);
        }
    }
}
