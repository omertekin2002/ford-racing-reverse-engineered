//! The game's own front end: its `.UI` screens run (`runtime`), drawn (`draw`) and wired into a flow (`menu`) as the
//! TypeScript build does, over the game files' scripts, fonts, translations and graphics (`assets`).

pub mod assets;
pub mod draw;
pub mod menu;
pub mod runtime;

use fr3_formats::databases::{parse_quick_race, resolve_car_config};
use fr3_physics::race::{ELIMINATION_LAPS, OvertakeResult as RaceOvertakeResult, RaceMode};
use fr3_render::Renderer;
use fr3_vfs::Vfs;
use winit::keyboard::KeyCode;

use crate::session::{RaceSession, RaceSetup, Tables, read_text};
use assets::UiAssets;
use draw::UiPainter;
use menu::{
    DraftingResult, Input, Launch, MenuCar, MenuController, MenuCup, MenuTrack, OvertakeResult, RaceOptions, ResultRow,
    State, TimedResult,
};

use crate::cup::{CupDefinition, cup_definitions, cup_round_setup, is_cup_playable};

/// The `.UI` scripts the front end opens, for loading and packing.
pub fn screen_scripts() -> Vec<&'static str> {
    State::SCRIPTED.iter().filter_map(|s| s.script()).collect()
}

/// `stripDisplayNameMarkers`: drops leading `!!...!!` markers.
fn strip_markers(text: &str) -> Option<String> {
    let mut rest = text.trim_start();
    while let Some(after) = rest.strip_prefix("!!") {
        let Some(end) = after.find("!!") else { break };
        rest = after[end + 2..].trim_start();
    }
    let rest = rest.trim();
    (!rest.is_empty()).then(|| rest.to_owned())
}

/// The cars and tracks the menus offer, named and grouped as `FordRacing3App` does.
pub fn menu_lists(
    assets: &UiAssets,
    tables: &Tables,
    cars: &[String],
    tracks: &[String],
) -> (Vec<MenuCar>, Vec<MenuTrack>) {
    let name = |key: Option<&str>, id: &str| {
        key.and_then(|k| assets.lookup(k))
            .and_then(strip_markers)
            .unwrap_or_else(|| id.replace('_', " "))
    };
    let cars = cars
        .iter()
        .filter_map(|id| {
            let config = resolve_car_config(&tables.vehicles, id).ok()?;
            let car = &config.car;
            let rating = |kind: &str| {
                car.performance
                    .iter()
                    .rev()
                    .find(|p| p.performance_type.eq_ignore_ascii_case(kind))
                    .map(|p| p.value)
                    .filter(|v| v.is_finite())
                    .map_or(0.5, |v| v.clamp(0.0, 1.0))
            };
            Some(MenuCar {
                id: car.id.clone(),
                name: name(car.fields.ingame_text_enum.as_deref(), &car.id),
                liveries: car.liveries.iter().map(|l| l.livery_type.clone()).collect(),
                group: car.fields.car_group_type.clone(),
                ratings: [
                    rating("SPEED"),
                    rating("AGILITY"),
                    rating("ACCELERATION"),
                    rating("WEIGHT"),
                ],
            })
        })
        .collect();
    let tracks = tracks
        .iter()
        .filter_map(|id| {
            let record = tables.tracks.values().find(|t| t.id.eq_ignore_ascii_case(id))?;
            Some(MenuTrack {
                id: record.id.to_uppercase(),
                name: name(record.fields.ingame_text_enum.as_deref(), &record.id),
                group: record.fields.track_group_type.clone(),
            })
        })
        .collect();
    (cars, tracks)
}

/// QUICK RACE's presets (`buildQuickRaceSetups` over `GAMEPLAY/QRACE_{5,6,4,1,2,3}.DAT`): the preset's track and the
/// player's car where the menus have them, the menus' first track and car where not, and the modes this build plays.
/// The preset's other participants race first, as `opponentIds`.
pub fn quick_races(vfs: &dyn Vfs, cars: &[MenuCar], tracks: &[MenuTrack], default_track: &str) -> Vec<Launch> {
    let mut out = Vec::new();
    for n in [5, 6, 4, 1, 2, 3] {
        let Ok(text) = read_text(vfs, &format!("DATA/ASCII/GAMEPLAY/QRACE_{n}.DAT")) else {
            continue;
        };
        let Ok(preset) = parse_quick_race(&text) else { continue };
        let Some(mode) = crate::session::PLAYABLE_MODES
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(&preset.gameplay_id))
        else {
            continue;
        };
        let player = preset
            .participants
            .iter()
            .find(|p| p.control == "PLAYER_ACTIVE")
            .or(preset.participants.first());
        let car = player
            .and_then(|p| cars.iter().find(|c| c.id.eq_ignore_ascii_case(&p.car_id)))
            .or(cars.first());
        let Some(car) = car else { continue };
        // The other participants the menus have race first; FIELD fills the rest.
        let opponent_ids = (preset.participants.iter())
            .filter(|p| !player.is_some_and(|player| std::ptr::eq(*p, player)))
            .filter_map(|p| cars.iter().find(|c| c.id.eq_ignore_ascii_case(&p.car_id)))
            .map(|c| c.id.clone())
            .collect();
        let track = tracks
            .iter()
            .find(|t| t.id.eq_ignore_ascii_case(&preset.track_id))
            .map_or_else(|| default_track.to_owned(), |t| t.id.clone());
        let laps = if mode == RaceMode::Elimination {
            ELIMINATION_LAPS as u32
        } else {
            (preset.laps as u32).max(1)
        };
        out.push(Launch {
            track,
            car: car.id.clone(),
            livery: None,
            options: RaceOptions {
                laps: laps.min(menu::MAX_LAPS),
                difficulty: 1,
                mode,
                opponents: 5,
                field: menu::FieldType::Mix,
                catch_up: true,
            },
            automatic: true,
            opponent_ids,
            cup: None,
        });
    }
    out
}

/// The race a menu launch loads: the player's car in the livery picked on the car page. The AI field is picked from
/// `cars` (the menus' cars) as ROPT.UI's OPPONENTS and FIELD say ([`field::menu_field`]), with catch-up as ROPT.UI
/// sets it.
pub fn race_setup(launch: &Launch, autopilot: bool, tables: &Tables, cars: &[String]) -> RaceSetup {
    let request = crate::field::FieldRequest {
        mode: launch.options.mode,
        opponents: launch.options.opponents,
        field: launch.options.field,
        preset: &launch.opponent_ids,
        fixed: false,
    };
    let opponents = crate::field::menu_field(tables, cars, &launch.car, request);
    RaceSetup {
        track: launch.track.clone(),
        car: launch.car.clone(),
        livery: launch.livery.clone(),
        laps: f64::from(launch.options.laps),
        mode: launch.options.mode,
        difficulty: launch.options.difficulty,
        automatic: launch.automatic,
        autopilot,
        opponent_count: opponents.len(),
        opponents,
        catch_up: launch.options.catch_up,
    }
}

/// The race a launch loads: a cup round's as [`cup_round_setup`] picks it from `cups` (the very setup
/// `?cup=&round=` races), any other as [`race_setup`] does. `cars` are the menus' cars, `pool` the cars the AI may race
/// and `tracks` the menus' tracks.
pub fn launch_setup(
    launch: &Launch,
    autopilot: bool,
    tables: &Tables,
    cups: &[CupDefinition],
    cars: &[String],
    pool: &[String],
    tracks: &[String],
) -> Result<RaceSetup, String> {
    let Some(cup) = &launch.cup else {
        return Ok(race_setup(launch, autopilot, tables, pool));
    };
    let base = RaceSetup {
        automatic: launch.automatic,
        autopilot,
        ..RaceSetup::default()
    };
    cup_round_setup(cups, cup, tables, cars, pool, tracks, &base)
}

/// COMP.DAT's cups (`DATA/ASCII/COMP.DAT`), none when the file is missing or does not parse.
pub fn read_cups(vfs: &dyn Vfs) -> Vec<CupDefinition> {
    let parsed = read_text(vfs, crate::cup::COMP_DAT).and_then(|text| {
        fr3_formats::databases::parse_competitions(&text).map_err(|e| format!("{}: {e}", crate::cup::COMP_DAT))
    });
    match parsed {
        Ok(competitions) => cup_definitions(&competitions),
        Err(error) => {
            log::warn!("cups: {error}");
            Vec::new()
        }
    }
}

/// COMP.DAT's cups as CMPSL offers them (`buildMenuCups`): each playable when [`is_cup_playable`] says so, with the
/// player's car among `cars`, each rival among `cars` or `pool` and each track among `tracks` (ids compare ignoring
/// case), as [`cup_round_setup`] asks.
pub fn menu_cups(definitions: &[CupDefinition], cars: &[String], pool: &[String], tracks: &[String]) -> Vec<MenuCup> {
    let has = |list: &[String], id: &str| list.iter().any(|i| i.eq_ignore_ascii_case(id));
    definitions
        .iter()
        .map(|definition| {
            let has_car = |id: &str| has(cars, id) || (id != definition.player_car_id && has(pool, id));
            MenuCup {
                definition: definition.clone(),
                playable: is_cup_playable(definition, has_car, |id| has(tracks, id)),
            }
        })
        .collect()
}

/// RCRES.UI's rows (`buildRaceResultRows`, then `formatResultsRowTimes`), the player's row, and OVERTAKE's or
/// DRAFTING's result.
pub fn race_results(
    session: &RaceSession,
    car_name: &dyn Fn(&str) -> String,
    eliminated_text: &str,
) -> (Vec<ResultRow>, Option<usize>, Option<TimedResult>) {
    let standings = session.race.standings();
    let leader = standings.iter().find_map(|s| s.finish_time);
    let laps = session.setup.laps.max(1.0);
    let player_out_early = standings
        .iter()
        .any(|s| s.entrant.is_player && s.eliminated_on_lap.is_some())
        || (leader.is_none() && standings.iter().any(|s| s.eliminated_on_lap.is_some()));
    let rows = standings
        .iter()
        .map(|s| {
            let finished = s.finish_time.is_some();
            let still_racing = player_out_early && !finished && s.eliminated_on_lap.is_none();
            let mut laps_down = 0.0;
            let mut gap = match (leader, s.finish_time) {
                (Some(l), Some(t)) => Some((t - l).max(0.0)),
                _ => None,
            };
            if !finished && !still_racing && s.eliminated_on_lap.is_none() {
                let remaining = (laps - s.progress).max(0.0);
                laps_down = (remaining + 1e-9).floor();
                if laps_down < 1.0
                    && let Some(l) = leader
                    && s.progress > 0.05
                    && s.total_race_time > 0.0
                {
                    let pace = s.total_race_time / s.progress;
                    gap = Some((s.total_race_time + remaining * pace - l).max(0.0));
                }
            }
            let time = if s.eliminated_on_lap.is_some() {
                eliminated_text.to_owned()
            } else if still_racing {
                "--:--.--".to_owned()
            } else if let Some(t) = s.finish_time {
                menu::format_race_time(t)
            } else if laps_down >= 1.0 {
                format!("+{laps_down} {}", if laps_down == 1.0 { "LAP" } else { "LAPS" })
            } else if let Some(g) = gap.filter(|g| g.is_finite() && *g >= 0.0) {
                if g >= 60.0 {
                    format!("+{}", menu::format_race_time(g))
                } else {
                    format!("+{g:.2}s")
                }
            } else {
                "DNF".to_owned()
            };
            ResultRow {
                car_name: car_name(&s.entrant.car_id),
                time,
                eliminated: s.eliminated_on_lap.is_some(),
                car_id: s.entrant.car_id.clone(),
            }
        })
        .collect();
    let player = standings.iter().position(|s| s.entrant.is_player);
    let overtake = session.race.overtake().map(|o| {
        TimedResult::Overtake(OvertakeResult {
            won: o.result == Some(RaceOvertakeResult::Won),
            overtakes: o.overtakes,
            required: o.required,
            time_left: o.time_left,
        })
    });
    let drafting = session.race.drafting().map(|d| {
        TimedResult::Drafting(DraftingResult {
            won: d.result == Some(RaceOvertakeResult::Won),
            caught: d.caught,
            rivals: d.rivals,
            time_left: d.time_left,
        })
    });
    (rows, player, overtake.or(drafting))
}

/// The front end: its files, its GPU images and its screens.
pub struct FrontEnd {
    pub assets: UiAssets,
    pub painter: UiPainter,
    pub menu: MenuController,
    input: Input,
    /// Large graphics the screen on show uses.
    shown_large: Vec<String>,
}

impl FrontEnd {
    pub fn new(
        vfs: &dyn Vfs,
        tables: &Tables,
        cars: &[String],
        tracks: &[String],
        default_track: &str,
    ) -> Result<FrontEnd, String> {
        let cups = read_cups(vfs);
        // The cup screens' icons (CMPSL, CMPDS, ENDC), set from code.
        let mut icons: Vec<String> = cups
            .iter()
            .filter_map(|c| c.icon.as_deref())
            .map(menu::cup_icon)
            .collect();
        icons.dedup();
        let mut textures = menu::code_set_textures();
        textures.extend(icons.iter().map(String::as_str));
        let assets = UiAssets::load(vfs, &screen_scripts(), &textures)?;
        let menu_cups = menu_cups(&cups, cars, cars, tracks);
        let (cars, tracks) = menu_lists(&assets, tables, cars, tracks);
        let quick = quick_races(vfs, &cars, &tracks, default_track);
        let mut menu = MenuController::new(cars, tracks, default_track, quick);
        menu.set_cups(menu_cups);
        menu.start(&assets);
        Ok(FrontEnd {
            assets,
            painter: UiPainter::default(),
            menu,
            input: Input::default(),
            shown_large: Vec::new(),
        })
    }

    pub fn state(&self) -> State {
        self.menu.state
    }

    /// A key press, kept for the next [`FrontEnd::update`].
    pub fn key(&mut self, key: KeyCode) {
        use KeyCode::*;
        let i = &mut self.input;
        i.any_key = true;
        match key {
            ArrowUp => i.up = true,
            ArrowDown => i.down = true,
            ArrowLeft => i.left = true,
            ArrowRight => i.right = true,
            Enter | NumpadEnter | Space => i.confirm = true,
            Escape | Backspace => i.back = true,
            KeyC | KeyL => i.livery = true,
            _ => {}
        }
        if matches!(key, KeyCode::KeyP | KeyCode::Escape) {
            i.pause = true;
        }
    }

    /// A click at a point in normalized window coordinates.
    pub fn click(&mut self, x: f64, y: f64) {
        self.input.click = Some((x, y));
        self.input.any_key = true;
    }

    /// The pointer moved to a point in normalized window coordinates.
    pub fn pointer(&mut self, x: f64, y: f64) {
        self.input.pointer = Some((x, y));
    }

    /// Runs a frame of the menus with the keys pressed since the last one.
    pub fn update(&mut self, dt: f64) -> Vec<menu::Command> {
        let input = std::mem::take(&mut self.input);
        self.menu.update(&self.assets, dt, input);
        self.menu.drain_commands()
    }

    /// Builds the screen's quads for a `width`×`height` window into `painter.quads`.
    pub fn paint(&mut self, renderer: &mut Renderer, width: u32, height: u32) {
        let items = self.menu.draw_items(&self.assets);
        self.painter.begin(width, height);
        self.painter.paint(renderer, &self.assets, &items);
        let large = self.painter.large_keys_in(&items);
        if large != self.shown_large {
            self.painter.release_unused(renderer, &large);
            self.shown_large = large;
        }
    }

    /// The graphics the screen on show can paint (hidden ones included), by registered key.
    pub fn screen_textures(&self) -> Vec<String> {
        self.menu.scene.as_ref().map_or_else(Vec::new, |scene| {
            scene
                .screen
                .all_texture_refs()
                .into_iter()
                .map(|t| t.registered_key)
                .collect()
        })
    }

    /// Big backgrounds that came in a pack after the screens loaded: screens that missed them paint them now.
    pub fn add_large(&mut self, files: Vec<(String, Vec<u8>)>) {
        self.assets.add_large(files);
        self.painter.forget_missing();
    }

    /// Whether the screen on show is drawn over the race.
    pub fn over_race(&self) -> bool {
        self.menu.state.over_race() || self.menu.in_game_options()
    }
}
