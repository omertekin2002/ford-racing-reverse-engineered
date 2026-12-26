//! Races made from the files of the game, as the image of the original's race asks for them.
#![allow(dead_code)]

use crate::track;
use fr3_base::mem::{Field, Id, differences};
use fr3_formats::data::cars::Databases;
use fr3_formats::data::{cameras, races, rules, tracks};
use fr3_sim::World;
use fr3_sim::collision::props;
use fr3_sim::create::{Gate, ModeShapes, Setup};
use fr3_sim::data::{CameraRecord, CameraSet, CarModel, records, track_line};
use fr3_sim::effects::files::{car_model, effect_set};
use fr3_sim::modes::tokens;
use fr3_sim::track::ground::{Geometry, SURFACE_NAMES, TrackFiles};
use fr3_sim::world::effects::{EmitterId, GroupId};
use fr3_sim::world::modes::mode;
use fr3_sim::world::race::{Difficulty, PlayerSettings, RaceRecord};
use fr3_sim::world::{
    BodyRecordId, BrakesId, CarRecordId, ControlId, EngineId, Fader, GearboxId, Generators, MaterialId, PropId,
    Records, SetupId, Slot, TyreId,
};
use std::sync::Arc;

/// What the renderer of the original writes. Its ticks ran in an emulator, which draws nothing; in the live game the parts of the cars are one or two ticks behind, as it
/// happens to draw. Tested in `sim-effects.rs`. The first one is compared with the live game.
pub const DRAWN: [&str; 13] = [
    ".visible",
    "clock.frame_dt",
    "flow.stage",
    ".hubs[",
    ".wheel_spin[",
    ".spoiler",
    ".brake_flare",
    // clocks of the HUD's drift line
    ".drift[",
    ".wheelspin[",
    ".air_time[",
    "view_opacity",
    "wheel_effects",
    "effects.",
];
/// Generators that only effects draw from.
pub const EFFECT_GENERATORS: [&str; 2] = ["rng.engine", "rng.particles"];

/// What a slot that nothing uses keeps of its last prop, of this race or the one before.
fn forget_unused(s: &mut Slot) {
    if s.in_use == 0 {
        (s.radius, s.flag_1f8, s.control_type, s.gear) = (0.0, 0, 0, 0);
        (s.rpm, s.value_230, s.value_238, s.value_23c) = (0.0, 0.0, 0.0, 0.0);
    }
}

/// The differences of two worlds without the fields whose path contains one of `but`.
pub fn compare(w: &World, want: &World, but: &[&str]) -> Vec<String> {
    let mut w = w.clone();
    // an image does not tell what is left in a free fader
    w.faders
        .iter_mut()
        .filter(|f| f.active == 0)
        .for_each(|f| *f = Fader::zero());
    w.slots.iter_mut().filter(|s| s.body.is_some()).for_each(forget_unused);
    let mut d = differences(&w, want);
    // a body that no prop has keeps numbers of the last one that had it, perhaps in the race before; the next prop fills it anew
    let unused = |w: &World, slot: usize| {
        let body = w.bodies[slot].as_ref();
        body.is_some_and(|b| b.active == 0 && b.prop.is_none())
    };
    let idle = |d: &str| {
        let Some((list, rest)) = d
            .split_once('[')
            .filter(|(list, _)| matches!(*list, "bodies" | "slots"))
        else {
            return false;
        };
        let (slot, field) = rest.split_once(']').unwrap();
        let slot = slot.parse().unwrap();
        let left = list == "slots" || ["mass", "inertia", ".cg"].iter().any(|f| field.contains(f));
        // the last prop had more spheres than this one, which has never placed so many
        let sphere = field.starts_with(".placed_spheres") && field.contains(": 0 ");
        sphere || left && unused(&w, slot) && unused(want, slot)
    };
    d.retain(|d| !idle(d));
    d.retain(|d| !but.iter().any(|b| d.contains(b)) && !is_tiny_sine(d));
    d
}

/// Sine and cosine of a tiny angle are the next numbers below the angle and 1 on a real x87 that rounds toward zero (checked on the hardware); the emulator gives the
/// angle itself, and 1.
fn is_tiny_sine(line: &str) -> bool {
    let Some((path, values)) = line.split_once(": ") else {
        return false;
    };
    let mut values = values.split(' ').filter_map(|v| v.parse::<f32>().ok());
    let (Some(got), Some(want)) = (values.next(), values.next()) else {
        return false;
    };
    let one_less = got.to_bits() + 1 == want.to_bits();
    let tiny = path.ends_with("wheel.direction[0]") && want.abs() < 1e-4;
    one_less && (tiny || path.ends_with("wheel.direction[2]") && want == 1.0)
}

fn cameras_of(files: &TrackFiles, shape: &str) -> Vec<CameraRecord> {
    let list = files.scene.stored_cameras(files.info, shape);
    list.into_iter()
        .map(|c| CameraRecord {
            role: c.role.to_owned(),
            words: c.words,
            curves: c.curves,
            volume: c.volume,
        })
        .collect()
}

fn difficulties(data: &rules::GameData) -> [Difficulty; 3] {
    data.levels.each_ref().map(|l| Difficulty {
        additional_start_power: l.additional_start_power,
        subtractive_start_power: l.subtractive_start_power,
        additional_power: l.additional_power,
        subtractive_power: l.subtractive_power,
        range_ahead: l.range_ahead,
        range_behind: l.range_behind,
        start_fadeout: l.start_fadeout,
        stop_fadeout: l.stop_fadeout,
        pack: [l.pack_spread, l.pack_shift, l.pack_rate_per_lap],
        line_variation: l.line_variation,
        overtake_clearance: l.overtake_clearance,
        base_level: l.car_base_level,
        level_spread: l.car_level_spread,
        overtake_power: l.overtake_power,
        drafting_power: l.drafting_power,
        raceline_power: l.raceline_power,
    })
}

/// Whether the numbers of two records differ; their links have other numbers anyway.
fn differs<T: Field>(a: &T, b: &T) -> bool {
    differences(a, b).iter().any(|d| !d.contains("Some("))
}

/// A race of the original as the port would number it: records by their place in the files instead of the order in which the image names them, props and
/// particle emitters as they were made, and no handles.
pub fn renumber(w: &mut World, db: &Records) {
    macro_rules! same {
        ($list:ident: $id:ty) => {{
            let new: Vec<_> =
                w.db.$list
                    .iter()
                    .map(|r| {
                        // two engines have the same name
                        let same = |full: bool| {
                            db.$list
                                .iter()
                                .position(|d| d.name == r.name && !(full && differs(d, r)))
                        };
                        same(true).or(same(false)).expect("a record of the files")
                    })
                    .collect();
            move |id: &mut Option<$id>| {
                if let Some(id) = id {
                    *id = Id::new(new[id.i()]);
                }
            }
        }};
    }
    let (car, setup, control, brakes) = (
        same!(cars: CarRecordId),
        same!(setups: SetupId),
        same!(controls: ControlId),
        same!(brakes: BrakesId),
    );
    let (body, engine, gearbox) = (
        same!(bodies: BodyRecordId),
        same!(engines: EngineId),
        same!(gearboxes: GearboxId),
    );
    let (material, tyre) = (same!(materials: MaterialId), same!(tyres: TyreId));
    for s in &mut w.slots {
        car(&mut s.car);
        setup(&mut s.setup);
        control(&mut s.control);
        brakes(&mut s.brakes);
        body(&mut s.body_record);
        engine(&mut s.engine);
        gearbox(&mut s.gearbox);
        material(&mut s.material);
        s.tyres.iter_mut().for_each(&tyre);
        s.model_id = 0;
        // slots without a car keep something of the race before; those of props get it with a prop
        if s.body.is_none() {
            *s = Slot::zero();
        } else {
            forget_unused(s);
        }
    }
    w.cars.iter_mut().for_each(|c| car(&mut c.record));
    w.flow.race.participants.iter_mut().for_each(|p| car(&mut p.car));
    for p in &mut w.props {
        body(&mut p.record);
        material(&mut p.material);
    }
    w.bonuses.iter_mut().for_each(|b| body(&mut b.record));

    // the handle of the texture archive counts the tracks loaded before
    let points = w.bodies.iter_mut().flatten().flat_map(|b| &mut b.points);
    points
        .filter(|p| p.texture != -1)
        .for_each(|p| p.texture = p.texture & !0xff | 1);

    let last = w.props.len();
    let prop = |id: &mut Option<PropId>| *id = id.map(|id| PropId::new(last - 1 - id.i()));
    w.props.reverse();
    for p in &mut w.props {
        prop(&mut p.first_child);
        prop(&mut p.parent);
        prop(&mut p.next_sibling);
    }
    for id in w
        .segments
        .iter_mut()
        .flat_map(|s| &mut s.props)
        .chain(&mut w.prop_updates)
    {
        *id = PropId::new(last - 1 - id.i());
    }
    w.triggers.iter_mut().flat_map(|t| &mut t.cones).for_each(prop);
    w.bodies.iter_mut().flatten().for_each(|b| prop(&mut b.prop));
    renumber_emitters(w);
}

/// The image counts the emitter groups from the newest one.
fn renumber_emitters(w: &mut World) {
    let p = &mut w.effects.particles;
    // a car file that knows the word EXHAUST but has no exhaust gets a group without emitters
    let mut kept = 0;
    let new: Vec<_> = (p.groups.iter())
        .map(|g| {
            kept += usize::from(!g.emitters.is_empty());
            kept.wrapping_sub(1)
        })
        .collect();
    p.order.retain(|id| !p.groups[id.i()].emitters.is_empty());
    p.order.iter_mut().for_each(|id| *id = GroupId::new(new[id.i()]));
    let moved = |id: &mut Option<GroupId>| *id = id.map(|id| GroupId::new(new[id.i()]));
    p.emitters.iter_mut().for_each(|e| moved(&mut e.group));
    for c in &mut w.cars {
        c.wheel_effects
            .iter_mut()
            .flat_map(|w| w.iter_mut())
            .for_each(|w| moved(&mut w.group));
    }
    p.groups.retain(|g| !g.emitters.is_empty());
    let groups = p.groups.len();
    let mut new = vec![0; p.emitters.len()];
    let mut emitters = Vec::new();
    for id in p.groups.iter().rev().flat_map(|g| g.emitters.iter().flatten()) {
        new[id.i()] = emitters.len();
        emitters.push(p.emitters[id.i()].clone());
    }
    p.emitters = emitters;
    let group = |id: &mut Option<GroupId>| *id = id.map(|id| GroupId::new(groups - 1 - id.i()));
    let emitter = |id: &mut Option<EmitterId>| *id = id.map(|id| EmitterId::new(new[id.i()]));
    p.groups.reverse();
    p.groups.iter_mut().flat_map(|g| &mut g.emitters).for_each(emitter);
    p.emitters.iter_mut().for_each(|e| group(&mut e.group));
    p.pool.iter_mut().for_each(|q| emitter(&mut q.emitter));
    for id in &mut p.order {
        *id = GroupId::new(groups - 1 - id.i());
    }
    for c in &mut w.cars {
        for wheel in c.wheel_effects.iter_mut().flat_map(|w| w.iter_mut()) {
            group(&mut wheel.group);
            wheel.emitters.iter_mut().for_each(emitter);
        }
        c.exhaust_emitters
            .iter_mut()
            .chain(&mut c.boost_emitters)
            .for_each(emitter);
    }
}

/// `fr3_career::race_setup::Race::targets` of the races of `sim-core_races.py`, by mode. (The crate is not used here: it would have to compile for these tests.)
fn targets(id: i32) -> Vec<f32> {
    let bits: &[u32] = match id {
        mode::OVERTAKE => &[0x4296_0000, 0x41c8_0000, 0x4296_0000, 0x41a0_0000],
        mode::DRAFTING => &[0x41f0_0000],
        mode::RACELINE => &[0x428c_0000],
        mode::DRIVING_SKILLS => &[0x3fa6_6666, 0x3f3f_ffff, 0, 0x42c0_0000, 0x3f73_3333],
        mode::SECONDS_OUT => &[0x3fc6_6666, 0x3f33_3333, 0x42ae_0000, 0x3f80_0000],
        mode::TIMEATTACK => &[0x42b0_0000, 0],
        _ => &[],
    };
    bits.iter().map(|&b| f32::from_bits(b)).collect()
}

/// What a race takes from the program around it.
pub struct Start {
    pub level: i32,
    pub tuning: f32,
    pub targets: Vec<f32>,
    pub settings: [PlayerSettings; 2],
    pub flow: (i32, i32),
    pub menu_liveries: [i32; 2],
    pub rng: Generators,
    pub game_time: f32,
    pub refresh_rate: i32,
    pub segment_limits: [f32; 10],
    pub demo: bool,
}

/// The setup of the race in an image, taken just before its first tick.
pub fn setup(image: &World) -> Setup {
    let race = image.flow.race.clone();
    let start = Start {
        level: image.session.level,
        tuning: image.session.tuning,
        targets: targets(race.mode),
        settings: image.settings,
        flow: (image.flow.flow, image.flow.single_type),
        menu_liveries: image.flow.menu_liveries,
        rng: image.rng.clone(),
        game_time: image.clock.game_time,
        refresh_rate: image.clock.refresh_rate,
        // a track with few props has the segments of the race before
        segment_limits: match image.props.len() {
            0..=10 => fr3_sim::create::segment_limits(image),
            _ => props::FIRST_LIMITS,
        },
        demo: image.clock.attract_demo != 0,
    };
    setup_of(race, start)
}

/// The setup of a race from its record and the files of the game.
pub fn setup_of(mut race: RaceRecord, start: Start) -> Setup {
    let files = &track::file;
    let db = records(files).unwrap();
    let data = rules::game_data(files).unwrap();
    let name = race.track.clone();
    for p in &mut race.participants {
        p.car = db.cars.iter().position(|c| c.name == p.car_name).map(CarRecordId::new);
    }
    let info = tracks::tracks(files).unwrap();
    let number = info.iter().position(|t| t.name == name).unwrap();
    let info = &info[number];

    let surface = info.surface as u8;
    let colours = track::texture_colours(&name);
    let (geometry, props, effects, track_cameras) = track::with_files(&name, |f| {
        (
            Arc::new(Geometry::new(f, &SURFACE_NAMES, surface).unwrap()),
            props::models(f),
            effect_set(files, f, colours).unwrap(),
            cameras_of(f, &format!("{name}_OBJECTS")),
        )
    });
    let (shapes, car_cameras, generic) = track::with_files("MISC", |f| {
        let shape = |name| props::cone(f, name).unwrap();
        let shapes = ModeShapes {
            marker_cone: shape("MARKER_CONE"),
            token: shape(tokens::MODEL),
        };
        (shapes, cameras_of(f, "GENERIC_CAR"), shape("GENERIC_CAR"))
    });
    let mut own = races::Race {
        track: name.clone(),
        ..races::Race::default()
    };
    match race.mode {
        mode::DRIVING_SKILLS => own.add(files, &format!("GATE/MAIN/{name}")).unwrap(),
        mode::SECONDS_OUT => own.add(files, &format!("BONUS/{name}")).unwrap(),
        _ => {}
    }
    let cars = Databases::load(files).unwrap();
    let mut models = vec![CarModel::default(); race.participants.len()];
    for p in &race.participants {
        models[p.grid_index as usize] = {
            let folder = format!("CARS/{}", cars.shape(&cars.cars[p.car.unwrap().i()]));
            track::with_files(&folder, |f| car_model(f).expect("the shape of the car"))
        };
    }
    Setup {
        default_surface: surface,
        location: info.location,
        terrain: info.terrain,
        line: track_line(files, &name, &geometry).unwrap(),
        geometry,
        models,
        gates: own
            .triggers
            .iter()
            .map(|t| Gate {
                kind: t.kind,
                offset: t.offset,
                radius: t.radius,
                u: t.u,
            })
            .collect(),
        tokens: own.bonuses.iter().map(|b| (b.kind, b.u, b.offset)).collect(),
        shapes,
        props,
        segment_limits: start.segment_limits,
        cameras: CameraSet {
            database: cameras::cameras(files).unwrap(),
            viewports: cameras::viewports(files).unwrap(),
            track: track_cameras,
            car: car_cameras,
            generic_box: generic.bounds,
        },
        effects,
        difficulty: difficulties(&data),
        catch_up: [data.leader_power, data.loser_power, data.min_range, data.max_range],
        level: start.level,
        tuning: start.tuning,
        targets: start.targets,
        settings: start.settings,
        flow: start.flow,
        menu_liveries: start.menu_liveries,
        rng: start.rng,
        game_time: start.game_time,
        refresh_rate: start.refresh_rate,
        window: [640, 480],
        tick_dt: fr3_sim::tick::frame_table()[13].tick_dt,
        demo: start.demo,
        before: None,
        replay: None,
        race,
        db,
    }
}
