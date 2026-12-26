//! Making a race: from the race record and the track to a [`World`] in race state 2, 0x49f610 (`race-flow.md` 3, 6).
//! Owner: sim-core. Each area initialises its own state through the function named here.

use crate::collision::props::{self, Cones, PropShape};
use crate::data::{CameraSet, CarModel, EffectSet, PropModel};
use crate::replay::{self, Recording};
use crate::track::ground::Geometry;
use crate::track::{ghost, grid, line, positions, progress, triggers};
use crate::tyres::HUB_RAISE;
use crate::world::body::STAGES;
use crate::world::car::{control, finish};
use crate::world::modes::mode;
use crate::world::race::{Difficulty, Participant, RaceRecord, race_state};
use crate::world::{
    Body, BodyId, Car, CarId, Clock, Driver, Fader, Flow, Generators, ModeStates, Model, Physics, PlayerSettings,
    Records, SLOTS, Session, Slot, TrackLine, Wheel, World,
};
use crate::{ai, camera, core, draw, drivetrain, effects, modes, session, sound, tick, tyres};
use fr3_base::mem::Field;
use fr3_base::num::wrap01;
use fr3_base::rng::{Lcg, Lcg16};
use fr3_base::{Vec3, r, vec3};
use std::sync::Arc;

/// Speed that the AI aims at when nothing limits it, m/s (0x4ebf00, 0x49f85d).
const AI_SPEED: f32 = 200.0;
/// Row of the frame table before the first tick has chosen one (0x4f8d20).
const FIRST_RATE: i32 = 6;

/// Slots of cars; the others belong to the props.
const CARS: usize = 6;

/// A trigger of the race record that the mode's file or challenge brings (0x14 bytes in the original).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    /// [`triggers::kind`].
    pub kind: i32,
    /// Metres right of the centre of the road.
    pub offset: f32,
    /// Half the distance of its two cones, m.
    pub radius: f32,
    /// Lap fraction.
    pub u: f32,
}

/// Everything that a race is made from.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Track (name in capitals), mode, laps, participants with their grid places: `start_progress` in laps ([`grid::start_progress`] of the metres of
    /// `fr3_career::race_setup::Entrant::start`), `lateral` in metres. Its list has the order of `Race::entrants`.
    /// Gates, tokens and triggers are counted here.
    pub race: RaceRecord,
    /// Of the track's record: DEFAULT_TRACK_SURFACE, TRACK_GROUP_TYPE and TRACK_TERRAIN_TYPE ([`Flow`]).
    pub default_surface: u8,
    /// See `default_surface`.
    pub location: i32,
    /// See `default_surface`.
    pub terrain: i32,
    /// Database records, with links between them ([`crate::data::records`]).
    pub db: Records,
    /// Line of the track ([`crate::data::track_line`]).
    pub line: TrackLine,
    /// Walls and ground.
    pub geometry: Arc<Geometry>,
    /// Measures of each participant's car model, by grid index ([`effects::files::car_model`]).
    pub models: Vec<CarModel>,
    /// Gates of DRIVING_SKILLS, in the order of the file. The finish line is added here.
    pub gates: Vec<Gate>,
    /// Tokens of SECONDS_OUT in the order of the file: type, lap fraction, metres to the right.
    pub tokens: Vec<(i32, f32, f32)>,
    /// Shapes of `3DDATA/MISC` for them.
    pub shapes: ModeShapes,
    /// Props of the track file ([`props::models`]).
    pub props: Vec<PropModel>,
    /// Ends of the ten lap segments of the props: those of the race before ([`segment_limits`]), [`props::FIRST_LIMITS`] for the first race of the program.
    pub segment_limits: [f32; 10],
    /// Cameras: CAMERAS.DAT, the track's and GENERIC_CAR's.
    pub cameras: CameraSet,
    /// Emitters, leaf boxes, snow density and texture colours ([`effects::files::effect_set`]).
    pub effects: EffectSet,
    /// The numbers of GAMEDATA.DAT for the three levels.
    pub difficulty: [Difficulty; 3],
    /// More of it: MULTIPLAYER_CATCHUP_ LEADER_POWER_ADJUSTMENT, LOSER_POWER_ADJUSTMENT, MIN_RANGE and MAX_RANGE.
    pub catch_up: [f32; 4],
    /// 1..=3. MEDIUM in a race without a human.
    pub level: i32,
    /// `fr3_career::race_setup::Race::tuning`.
    pub tuning: f32,
    /// `fr3_career::race_setup::Race::targets`.
    pub targets: Vec<f32>,
    /// Profile settings of the two players.
    pub settings: [PlayerSettings; 2],
    /// 1 quick race and demo, 2 single player, 3 split screen, 6 network, and the single player type.
    pub flow: (i32, i32),
    /// Liveries that the players have chosen in the menu ([`Flow::menu_liveries`]).
    pub menu_liveries: [i32; 2],
    /// States of the random generators: the game's goes on from race to race and in the menus, the engine's begins with the time of day.
    pub rng: Generators,
    /// Seconds that the program has simulated so far ([`Clock::game_time`]); it goes on from race to race.
    pub game_time: f32,
    /// Refresh rate of the display, Hz; 0 = unknown.
    pub refresh_rate: i32,
    /// Size of the window in pixels ([`World::window`]).
    pub window: [u32; 2],
    /// Length of the last tick of the menu ([`Clock::tick_dt`]).
    pub tick_dt: f32,
    /// The attract demo.
    pub demo: bool,
    /// Effects that go on from the race before; `None` for the first race of the program.
    pub before: Option<effects::Before>,
    /// The recording of the race before, to be watched.
    pub replay: Option<Recording>,
}

/// Measures of the shapes that the modes put on the track ([`props::cone`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModeShapes {
    /// `MARKER_CONE`, for the gates.
    pub marker_cone: PropShape,
    /// [`modes::tokens::MODEL`].
    pub token: PropShape,
}

impl Setup {
    /// The generators as the program starts them (`race-flow.md` 11), `time` being the clock in milliseconds.
    pub fn first_generators(time: u32) -> Generators {
        let engine = Lcg(time.max(1));
        Generators {
            game: Lcg(1),
            app: engine,
            engine,
            blur: Lcg(1),
            particles: Lcg16(0),
        }
    }
}

/// What goes on from race to race and is not part of a [`Setup`]: the functions of the boost buttons, and the note that a replay was watched, until the next
/// recording begins. Call it for a new race when there was one before.
pub fn carry_on(w: &mut World, old: &World) {
    modes::carry_on(w, old);
    if w.clock.replay_request == replay::request::NONE && old.clock.replay_request == replay::request::WATCHED {
        w.clock.replay_request = old.clock.replay_request;
    }
}

/// Ends of the ten lap segments, for the [`Setup`] of the next race (0x592250).
pub fn segment_limits(w: &World) -> [f32; 10] {
    // the end of the last one is never written back
    std::array::from_fn(|i| if i < 9 { w.segments[i].range[1] } else { 1.0 })
}

/// 0x49f610, then 0x4f9eb0 and 0x49edd0: makes the session and settles the cars. The race starts in state 6 with the physics frozen; a demo in state 2.
///
/// # Panics
/// When the setup has no cars, or a car without its records.
pub fn create_race(setup: Setup) -> World {
    create(setup, true)
}

/// The same for [`World::draws`] = false.
pub fn create_undrawn(setup: Setup) -> World {
    create(setup, false)
}

fn create(setup: Setup, draws: bool) -> World {
    let demo = setup.demo;
    let (mut w, made) = empty_world(setup);
    w.draws = draws;
    // 0x525eb0: triggers, tokens, cars. The record's list of triggers begins with the last gate of the file and ends with the finish line (0x49f590, 0x525e50)
    let mut cones = Cones {
        shape: made.shapes.marker_cone,
        ..Cones::default()
    };
    for g in made.gates.iter().rev() {
        triggers::create(&mut w, g.kind, g.u, g.offset, g.radius, Some(&mut cones));
    }
    triggers::create(&mut w, triggers::kind::START_FINISH_LINE, 1.0, 0.0, 0.0, None);
    modes::tokens::create(&mut w, &made.tokens, &made.shapes.token);
    for p in w.flow.race.participants.clone() {
        create_car(&mut w, &p, &made.models[p.grid_index as usize]);
    }
    drivetrain::assign_super_starts(&mut w);

    // 0x4eb5c0; the directors are made earlier, but find their cars only here
    positions::update(&mut w);
    camera::create(&mut w, &made.cameras);
    camera::first_update(&mut w);
    // the first picture still has these cameras: the next update is that of the first tick, after it
    let first_views = camera::views(&w);
    w.output.first_listeners = sound::listeners(&w);

    create_pool(&mut w);
    let mut limits = made.segment_limits;
    props::add_track_props(&mut w, &made.props, &mut limits);
    modes::init(&mut w);
    triggers::start(&mut w);
    w.session.ai_speed = AI_SPEED;

    if demo {
        film_demo(&mut w);
    }
    // OVERTAKE has spread its cars by now
    effects::light::start(&mut w);
    core::settle(&mut w);
    if !demo {
        session::enter_pre_race(&mut w);
    }
    if draws {
        first_picture(&mut w, &first_views, made.tick_dt);
    }
    // a replay has one view, also of a race of two players: that of player 1, in his half of the window as long as the first picture stands. Depth of
    // field goes by its director (+0x44), who already films it
    let first = |player: u8| first_views.iter().find(|v| v.player == player);
    let views = camera::views(&w).into_iter();
    w.output.first_views = views
        .map(|v| match first(v.player) {
            Some(old) => fr3_api::draw::View {
                depth_of_field: v.depth_of_field,
                ..*old
            },
            None => v,
        })
        .collect();
    // the demo keeps the stage of the menu that it covers
    w.flow.stage = if demo { session::stage::UI } else { session::stage::RACE };
    w
}

/// The first picture, which the original draws in the first tick.
fn first_picture(w: &mut World, views: &[fr3_api::draw::View], tick_dt: f32) {
    let settling = w.clock.tick_dt;
    w.clock.set_tick(tick_dt);
    tick::pose_picture(w);
    draw::mark_cars(w, views);
    w.clock.set_tick(settling);
}

/// The end of 0x49a110: TV cameras, which begin with the first car of the lap and choose others by themselves.
fn film_demo(w: &mut World) {
    camera::set_tv_mode(w, true, false);
    let first = w.car_order.first().copied();
    if let Some(d) = w.directors.last_mut() {
        d.subject = first;
        d.automatic_subject = 1;
    }
}

/// What is left of a setup when the empty world has been made.
struct Rest {
    models: Vec<CarModel>,
    gates: Vec<Gate>,
    tokens: Vec<(i32, f32, f32)>,
    shapes: ModeShapes,
    props: Vec<PropModel>,
    segment_limits: [f32; 10],
    cameras: CameraSet,
    tick_dt: f32,
}

/// The world before anything stands in it: 0x49f610 up to the grid.
fn empty_world(setup: Setup) -> (World, Rest) {
    let cars = setup.race.participants.len();
    let mut flow = Flow::zero();
    (flow.flow, flow.single_type) = setup.flow;
    (flow.default_surface, flow.location, flow.terrain) = (setup.default_surface, setup.location, setup.terrain);
    flow.race_state = race_state::LOADING;
    flow.menu_liveries = setup.menu_liveries;
    let mut session = Session::zero();
    session.running = 1;
    session.humans = setup.race.humans;
    session.show_line = i32::from(setup.race.mode == mode::RACELINE);
    session.ai_speed = AI_SPEED;
    session.tuning = setup.tuning;
    session.pre_race_timer = session::PRE_RACE_TIME;
    session.level = setup.level;
    session.difficulty = setup.difficulty;
    [
        session.leader_power,
        session.loser_power,
        session.catch_up_min,
        session.catch_up_max,
    ] = setup.catch_up;
    session.targets = setup.targets;
    session.collisions = true;
    // the race file's reader counts them; the finish line is a trigger too (0x525e50)
    flow.race = setup.race;
    flow.race.gates = setup.gates.len() as i32;
    flow.race.triggers = flow.race.gates + 1;
    flow.race.bonuses = setup.tokens.len() as i32;
    let mut clock = Clock::zero();
    clock.rate_index = FIRST_RATE;
    clock.time_scale = 1.0;
    clock.game_time = setup.game_time;
    clock.set_tick(setup.tick_dt);
    clock.refresh_rate = setup.refresh_rate;
    clock.system_state = 3;
    clock.attract_demo = setup.demo.into();
    clock.replay_mode = replay::mode::IDLE;
    if setup.replay.is_some() {
        clock.replay_request = replay::request::WATCH;
    }
    let mut recording = setup.replay.unwrap_or_default();
    recording.new_race();
    let mut db = setup.db;
    for p in &flow.race.participants {
        // 0x51e760
        let body = p
            .car
            .and_then(|c| db.cars[c.i()].body)
            .expect("a car has a body record");
        setup.models[p.grid_index as usize].measure(&mut db.bodies[body.i()]);
    }
    let mut w = World {
        clock,
        frame_rates: tick::frame_table(),
        rng: setup.rng,
        flow,
        session,
        settings: setup.settings,
        db,
        line: setup.line,
        geometry: setup.geometry,
        ribbon: Arc::default(),
        cars: vec![Car::zero(); cars],
        models: vec![Model::zero(); cars],
        drivers: vec![Driver::zero(); cars],
        car_updates: Vec::new(),
        car_order: Vec::new(),
        model_order: Vec::new(),
        driver_order: Vec::new(),
        bodies: vec![None; SLOTS],
        slots: vec![Slot::zero(); SLOTS],
        physics: Physics::default(),
        props: Vec::new(),
        prop_updates: Vec::new(),
        segments: Vec::new(),
        bonuses: Vec::new(),
        triggers: Vec::new(),
        directors: Vec::new(),
        cameras: Vec::new(),
        mountings: Vec::new(),
        generic_box: Default::default(),
        camera_ground: Default::default(),
        ghosts: Vec::new(),
        events: Vec::new(),
        modes: ModeStates::zero(),
        boost_keys: Field::zero(),
        faders: vec![Fader::zero(); 15],
        overlay: Default::default(),
        effects: Field::zero(),
        recording,
        speaking: false,
        draws: true,
        window: setup.window,
        ticks: 0,
        output: Default::default(),
        network: Default::default(),
    };
    // 0x4eeef0
    props::create_segments(&mut w, &setup.segment_limits);
    effects::create_after(&mut w, &setup.effects, setup.before);
    let rest = Rest {
        models: setup.models,
        gates: setup.gates,
        tokens: setup.tokens,
        shapes: setup.shapes,
        props: setup.props,
        segment_limits: setup.segment_limits,
        cameras: setup.cameras,
        tick_dt: setup.tick_dt,
    };
    (w, rest)
}

/// 0x4e6030 and 0x4de200: a driver, his car on the grid, its body and its model. New things go to the head of every list.
fn create_car(w: &mut World, p: &Participant, model: &CarModel) {
    let car = CarId::new(p.grid_index as usize);
    let i = car.i();
    w.drivers[i] = ai::new_driver(car, p.player, p.grid_index);
    w.driver_order.insert(0, car);
    // 0x4df6c0, 0x4dec20
    w.cars[i] = Car {
        record: p.car,
        control: p.control,
        team: p.team,
        finish: finish::GRID,
        lap: 1,
        braking_limit: 5.0,
        boost_charge: -5.0,
        top_speed: 100.0,
        opacity: 1.0,
        camera_opacity: [1.0; 2],
        network_opacity: [1.0; 2],
        model_box: [model.box_min, model.box_max],
        ..Car::zero()
    };
    w.car_order.insert(0, car);
    w.car_updates.insert(0, car);
    ai::init_skill(w, car);
    effects::create_car(w, car, model);
    grid::put(w, car, p.start_progress, p.lateral);
    if p.control == control::PLAYER_ACTIVE
        && let Some(own) = usize::try_from(p.player)
            .ok()
            .and_then(|p| w.session.players.get_mut(p))
    {
        *own = Some(car);
    }
    core::init_slot(w, car, p.player, 0);
    core::create_body(w, BodyId::new(i), Some(model));
    create_model(w, car);
    tyres::ai_grip(w, car);
    if p.control == control::PLAYER_ACTIVE && w.mode() == mode::TIMEATTACK {
        ghost::create(w, car);
    }
    effects::parts::pose(w, car, 0.0);
    w.cars[i].shown = w.cars[i].matrix;
}

/// 0x50c800: the model of a car, which puts it beside the racing line.
fn create_model(w: &mut World, car: CarId) {
    let i = car.i();
    w.models[i] = Model::zero();
    w.model_order.insert(0, car);
    drive_flags(w, car);
    core::mass_properties(w, BodyId::new(i));
    raise(w, car);
    let c = &w.cars[i];
    let (laps, direction) = (c.progress, c.matrix.forward);
    let lateral = progress::offset_from_centre(w, car);
    put_on_track(w, car, laps, lateral, Some(direction), None);
}

/// 0x50c420: which wheels the engine drives.
fn drive_flags(w: &mut World, car: CarId) {
    let gearbox = w.slots[car.i()].gearbox.expect("a car has a gearbox");
    let (front, rear) = match w.db.gearboxes[gearbox.i()].drive {
        1 => (1, 0),
        2 => (0, 1),
        3 => (1, 1),
        other => panic!("invalid drive type {other}"),
    };
    for (i, wheel) in wheels(w.body_mut(car)).enumerate() {
        wheel.driven = if i < 2 { front } else { rear };
    }
}

fn wheels(body: &mut Body) -> impl Iterator<Item = &mut Box<Wheel>> {
    body.points.iter_mut().filter_map(|p| p.wheel.as_mut())
}

/// 0x50c5e0: raises the hubs, with the wheels unloaded at height 0, and the lower points of the body by the ground clearance of the setup.
fn raise(w: &mut World, car: CarId) {
    let setup = w.slots[car.i()].setup.expect("a car has a setup");
    let setup = &w.db.setups[setup.i()];
    let body = w.bodies[car.i()].as_mut().expect("a car has a body");
    for (i, p) in body.points.iter_mut().enumerate() {
        if let Some(wheel) = &mut p.wheel {
            wheel.anchor.y = (r(wheel.anchor.y) + HUB_RAISE).s();
            wheel.deflection = [(r(wheel.anchor.y) - setup.natural_length[i / 2]).s(); STAGES];
            wheel.spring = [0.0; STAGES];
            p.position.iter_mut().for_each(|at| at.y = 0.0);
        } else if i < 10 {
            // two points at the front, four from the middle on
            let clearance = setup.ground_clearance[usize::from(i >= 6)];
            for at in &mut p.position {
                at.y = (r(clearance) + at.y).s();
            }
        }
    }
}

/// 0x50af50: the bodies for props, out of play.
fn create_pool(w: &mut World) {
    w.physics.pool = (CARS..SLOTS).map(BodyId::new).collect();
    for id in w.physics.pool.clone() {
        core::create_body(w, id, None);
        core::set_active(w, id, false);
    }
}

/// 0x5127b0 and 0x512810 -> 0x50b1f0: puts a car on the track at a total progress of `laps`, `lateral` metres from the centre, along the road at `speed`.
pub fn place_car(w: &mut World, car: CarId, laps: f32, lateral: f32, speed: f32) {
    let along = line::forward(&w.line, wrap01(laps));
    let velocity = (speed != 0.0).then(|| along.times(r(speed)));
    put_on_track(w, car, laps, lateral, Some(along), velocity);
}

/// 0x50b1f0: puts a car on the track at a total progress of `laps`, `lateral` metres from the centre.
///
/// It looks to `direction` (a unit vector; the callers take it from the road in different ways) or to +z, and stands on the ground there, half a metre above it. With
/// a `velocity` gear, engine and wheels run at that speed.
pub fn put_on_track(
    w: &mut World,
    car: CarId,
    laps: f32,
    lateral: f32,
    direction: Option<Vec3>,
    velocity: Option<Vec3>,
) {
    let id = BodyId::new(car.i());
    drivetrain::reset(w, car);
    let u = wrap01(laps);
    let node = line::node(&w.line, u);
    let c = &mut w.cars[car.i()];
    (c.progress, c.previous_progress) = (laps, laps);
    (c.u, c.previous_u) = (u, u);
    c.node = node as i16;
    let slot = &mut w.slots[car.i()];
    slot.list_lap_fraction = u;
    slot.node = node as i32;
    slot.lap_fraction = laps;
    let position = line::at_offset(&w.line, u, lateral);
    core::set_position(w, id, position, 0.0, true);
    core::align_to_ground(w, id, direction.unwrap_or(vec3(0.0, 0.0, 1.0)));
    if let Some(v) = velocity {
        drivetrain::match_speed(w, car, v);
    }
    core::reset_points(w, id);
    drivetrain::publish(w, car);
    // 0x50b688: the drawn car goes there at once, so the light of the next picture is already that of the new place
    let c = &mut w.cars[car.i()];
    c.shown = c.matrix;
    if let Some(light) = w.effects.car_lights.get_mut(car.i()) {
        light.place = c.picture_matrix().pos;
    }
}
