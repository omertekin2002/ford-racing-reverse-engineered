//! The complete state of a race, with the original's fields.
//!
//! Every struct is declared with [`fr3_base::original!`]: each field has its original offset, can be read from a memory
//! image of the original and is compared bit by bit. The original's pointers are indices here ([`ids`]). A field
//! that the specs do not name is not here; a task that finds one adds it (PORT.md, "Shared types").
//!
//! ```no_run
//! use fr3_base::mem::{Image, assert_same};
//! use fr3_sim::World;
//! let file = std::fs::read("tests/data/some_function.bin").unwrap();
//! let mut world = World::load(&Image::state(&file, "before").unwrap()).unwrap();
//! let want = World::load(&Image::state(&file, "after").unwrap()).unwrap();
//! // some_function(&mut world, ...);
//! assert_same(&world.bodies, &want.bodies);
//! ```

pub mod body;
pub mod camera;
pub mod car;
pub mod effects;
pub mod ids;
pub mod model;
pub mod modes;
pub mod overlay;
pub mod props;
pub mod race;
pub mod records;
pub mod track;

pub use body::{Body, BodyState, ContactPoint, Physics, SLOTS, Slot, Wheel};
pub use camera::{Camera, Director, Mounting, ViewRequest, ghost::Ghost};
pub use car::{Car, CarTick, Driver};
pub use effects::Effects;
pub use ids::*;
pub use model::Model;
pub use modes::{BoostKeys, ModeStates};
pub use overlay::Overlay;
pub use props::{Bonus, Prop, Segment};
pub use race::{Clock, Event, Fader, Flow, FrameRate, Generators, PlayerSettings, Session, Subject, Trigger};
pub use track::TrackLine;

use crate::track::ground::{Geometry, GroundCache};
use body::node_addresses;
use fr3_api::draw::View;
use fr3_api::input::Rumble;
use fr3_api::sound::{Listener, SoundEvent};
use fr3_base::Vec3;
use fr3_base::mem::{Error, Field, Id, Image, Kind, Loader, Original};
use std::sync::Arc;

/// Size of the window of the images.
pub const DEFAULT_WINDOW: [u32; 2] = [640, 480];
/// Gravity 0x5948e0: 1.3 * 9.81.
pub const GRAVITY: f32 = f32::from_bits(0x414c_0c4a);
/// 1 / gravity, 0x5948c4.
pub const INVERSE_GRAVITY: f32 = 0.078_412_92;

/// What a tick hands to the outside, emptied by the caller.
#[derive(Clone, Debug, Default)]
pub struct Output {
    /// Sounds in the order in which the code plays them.
    pub sounds: Vec<SoundEvent>,
    /// Vibration.
    pub rumble: Vec<Rumble>,
    /// Player and force of a steering wheel of every model step, -1..=1, already multiplied by the profile's strength
    /// (`input-controls.md` 7): a device gets the mean of all (0x479210).
    pub wheel_forces: Vec<(u8, f32)>,
    /// Best laps that the end of the race offers to the track records.
    pub records: Vec<RecordOffer>,
    /// Where the players listen from when the race is made, before the cameras of the intro (0x4eb5fb).
    pub first_listeners: Vec<Listener>,
    /// The views at that moment: the first picture still has them.
    pub first_views: Vec<View>,
    /// The attract demo is to end.
    pub demo_over: bool,
}

/// A best lap for the track records (0x4ec810): `Records::insert` of `fr3-career` with the name of the current profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordOffer {
    /// The car, whose class chooses the table.
    pub car: CarRecordId,
    /// Thousandths of a second; 0 when the player has no complete lap.
    pub time_ms: i32,
}

/// A race.
///
/// `cars`, `models`, `drivers` and the first six `bodies` and `slots` share one index, the grid index ([`CarId`]).
#[derive(Clone, Debug)]
pub struct World {
    /// Clock and switches.
    pub clock: Clock,
    /// Frame table 0x592c18; row 0 is not used.
    pub frame_rates: Vec<FrameRate>,
    /// Random generators.
    pub rng: Generators,
    /// Race record, race state, results.
    pub flow: Flow,
    /// Session data.
    pub session: Session,
    /// Profile settings of player 1 and 2.
    pub settings: [PlayerSettings; 2],
    /// Database records.
    pub db: Records,
    /// Track line.
    pub line: TrackLine,
    /// Walls and ground of the track. Not read from an image: it comes from the track files.
    pub geometry: Arc<Geometry>,
    /// RACELINE: the line on the road, made with the mode. Not read from an image either.
    pub ribbon: Arc<crate::modes::raceline::ribbon::Ribbon>,

    /// Cars.
    pub cars: Vec<Car>,
    /// Their models.
    pub models: Vec<Model>,
    /// Their AI drivers.
    pub drivers: Vec<Driver>,
    /// Entity list 3: order of the car updates.
    pub car_updates: Vec<CarId>,
    /// Session list 0x13: by lap fraction, descending. AI, slipstream and HUD walk it.
    pub car_order: Vec<CarId>,
    /// Model list 0x594af0: order of the model steps.
    pub model_order: Vec<CarId>,
    /// Entity list 5: order of the AI.
    pub driver_order: Vec<CarId>,

    /// Bodies by slot.
    pub bodies: Vec<Option<Box<Body>>>,
    /// Slot records.
    pub slots: Vec<Slot>,
    /// Body lists.
    pub physics: Physics,

    /// Movable props, in creation order.
    pub props: Vec<Prop>,
    /// Entity list 9: order of the prop updates.
    pub prop_updates: Vec<PropId>,
    /// Lap segments.
    pub segments: Vec<Segment>,
    /// Tokens, in list order.
    pub bonuses: Vec<Bonus>,
    /// Triggers in ascending lap fraction.
    pub triggers: Vec<Trigger>,

    /// Directors, one per human (at least one).
    pub directors: Vec<Director>,
    /// Cameras of the first director, in list order. Every director has its own copy of the same list, one after the
    /// other: camera `i` of director `d` is `d * cameras.len() / directors.len() + i`.
    pub cameras: Vec<Camera>,
    /// The mounting of each camera.
    pub mountings: Vec<Mounting>,
    /// Smallest and largest corner of the shape GENERIC_CAR, for which the cameras are made.
    pub generic_box: [Vec3; 2],
    /// Cache of the ground queries of the cameras (0x897140). Not compared.
    pub camera_ground: GroundCache,
    /// Ghosts of TIMEATTACK, one per human car.
    pub ghosts: Vec<Ghost>,

    /// The gameplay queue.
    pub events: Vec<Event>,
    /// State of the modes.
    pub modes: ModeStates,
    /// What the boost buttons do.
    pub boost_keys: BoostKeys,
    /// The 15 faders.
    pub faders: Vec<Fader>,
    /// Overlay queue of the HUD.
    pub overlay: Overlay,
    /// Effect pools.
    pub effects: Effects,
    /// The race being recorded or played.
    pub recording: crate::replay::Recording,
    /// The announcer still speaks: set by the caller before each tick, as 0x475d60 asks the sound system.
    pub speaking: bool,
    /// The exe's own loop draws a picture in each tick, and draws change the state: smoke comes only from cars that are in the picture. With FR3AddOns
    /// the ticks of a running race draw nothing; pictures are made between them, by [`crate::draw::picture`]. Then this is false.
    pub draws: bool,
    /// Size of the window in pixels, set by the caller: which cars are in the picture depends on its shape.
    pub window: [u32; 2],
    /// Ticks since the race was made.
    pub ticks: u64,
    /// What the tick produced for the outside.
    pub output: Output,
    /// A network race: what the rules know of the session, and what they want to be sent. Not in an image.
    pub network: crate::multiplayer::race::NetworkRace,
}

/// Next-link offset of the entity types' own update list (message 0x19 of the entity system).
const NEXT_BONUS: u32 = 0x10;
const NEXT_MOBILE: u32 = 0x04;
const NEXT_DIRECTOR: u32 = 0x38;
const NEXT_DRIVER: u32 = 0x18;

/// Data addresses of a chain of entities `{type, data}` whose first one is behind the pointer at `head`.
fn entities(m: &Loader, head: u32, next: u32) -> Result<Vec<(u32, u32)>, Error> {
    let (mut out, mut e) = (Vec::new(), m.ptr(head)?);
    while e != 0 {
        let data = m.ptr(e + 4)?;
        out.push((e, data));
        e = m.ptr(data + next)?;
    }
    Ok(out)
}

/// Entity update list `n` (0x4d20f0).
fn update_list(m: &Loader, n: u32, next: u32) -> Result<Vec<(u32, u32)>, Error> {
    entities(m, m.ptr(m.ptr(0x8d_b740 + 4 * n)? + 4)?, next)
}

/// Reads the records behind all pointers of one kind and registers them.
struct Pool<K> {
    addresses: Vec<u32>,
    kind: std::marker::PhantomData<K>,
}

impl<K: Kind> Pool<K> {
    fn new() -> Self {
        Self {
            addresses: Vec::new(),
            kind: std::marker::PhantomData,
        }
    }
    fn add(&mut self, m: &mut Loader, address: u32) -> bool {
        if address == 0 || self.addresses.contains(&address) {
            return false;
        }
        m.register(address, Id::<K>::new(self.addresses.len()));
        self.addresses.push(address);
        true
    }
    fn load<T: Original>(&self, m: &Loader) -> Result<Vec<T>, Error> {
        self.addresses.iter().map(|&a| m.get(a)).collect()
    }
}

impl Records {
    /// Reads every record that a slot, a prop, a token or a participant uses.
    fn load(m: &mut Loader, bodies: &[u32], materials: &[u32], cars: &[u32]) -> Result<Self, Error> {
        let (mut car, mut setup, mut control) = (
            Pool::<CarKind>::new(),
            Pool::<SetupKind>::new(),
            Pool::<ControlKind>::new(),
        );
        let (mut brake, mut engine, mut gearbox) = (
            Pool::<BrakeKind>::new(),
            Pool::<EngineKind>::new(),
            Pool::<GearboxKind>::new(),
        );
        let (mut body, mut material, mut tyre) = (
            Pool::<records::BodyKind>::new(),
            Pool::<MaterialKind>::new(),
            Pool::<TyreKind>::new(),
        );
        let mut body_todo = bodies.to_vec();
        let mut tyre_todo = Vec::new();
        for &a in cars {
            car.add(m, a);
        }
        for &a in materials {
            material.add(m, a);
        }
        for s in 0..SLOTS as u32 {
            let s = 0x8e_cf88 + s * Slot::SIZE;
            car.add(m, m.ptr(s + 0x290)?);
            setup.add(m, m.ptr(s + 0x294)?);
            control.add(m, m.ptr(s + 0x298)?);
            brake.add(m, m.ptr(s + 0x29c)?);
            body_todo.push(m.ptr(s + 0x2a0)?);
            engine.add(m, m.ptr(s + 0x2a4)?);
            gearbox.add(m, m.ptr(s + 0x2a8)?);
            material.add(m, m.ptr(s + 0x2ac)?);
            for w in 0..4 {
                tyre_todo.push(m.ptr(s + 0x2b0 + 4 * w)?);
            }
        }
        for a in car.addresses.clone() {
            body_todo.push(m.ptr(a + 0x194)?);
            brake.add(m, m.ptr(a + 0x198)?);
            setup.add(m, m.ptr(a + 0x19c)?);
            control.add(m, m.ptr(a + 0x1a4)?);
            engine.add(m, m.ptr(a + 0x1a8)?);
            gearbox.add(m, m.ptr(a + 0x1ac)?);
            tyre_todo.extend([m.ptr(a + 0x1b4)?, m.ptr(a + 0x1b8)?]);
        }
        while let Some(a) = tyre_todo.pop() {
            if tyre.add(m, a) {
                tyre_todo.push(m.ptr(a + 0x14)?);
            }
        }
        while let Some(a) = body_todo.pop() {
            if body.add(m, a) {
                body_todo.push(m.ptr(a + 0x18)?);
            }
        }
        Ok(Self {
            cars: car.load(m)?,
            setups: setup.load(m)?,
            controls: control.load(m)?,
            brakes: brake.load(m)?,
            bodies: body.load(m)?,
            engines: engine.load(m)?,
            gearboxes: gearbox.load(m)?,
            materials: material.load(m)?,
            tyres: tyre.load(m)?,
            surfaces: m.array(0x8f_9574, 45)?,
        })
    }
}

impl World {
    /// Reads the state of a loaded race. Overlay queue, recording, output and geometry are empty.
    pub fn load(image: &Image) -> Result<Self, Error> {
        Self::load_from(&mut Loader::new(image))
    }

    /// Same, with the caller's loader: afterwards [`Loader::touched`] tells which memory was needed.
    pub fn load_from(m: &mut Loader) -> Result<Self, Error> {
        // the program's variables around those that are read, for fields that come later
        for (at, len) in [
            (0x58_f000, 0x7000),
            (0x8d_9000, 0x3000),
            (0x8e_0000, 0x4000),
            (0x8e_c000, 0x1_0000),
        ] {
            m.note(at, len);
        }
        let session_data = m.ptr(m.ptr(0x59_2278)? + 4)?;
        let flow = m.ptr(0x59_17b4)?;

        // 1. find every object and give it its index
        let car_updates = update_list(m, 3, NEXT_MOBILE)?;
        let car_order = entities(m, session_data + 0x08, 0xac)?;
        let mut cars = car_order.clone();
        let grid_index =
            |m: &Loader, data: u32| -> Result<usize, Error> { Ok(m.get::<i8>(m.ptr(data + 0x78)?)?.max(0) as usize) };
        let mut indexed = Vec::new();
        for &(e, d) in &cars {
            indexed.push((grid_index(m, d)?, e, d));
        }
        indexed.sort_unstable();
        for (i, (index, e, d)) in indexed.into_iter().enumerate() {
            if index != i {
                return Err(Error::Format(format!("car {i} is in slot {index}")));
            }
            m.register(e, CarId::new(i));
            cars[i] = (e, d);
        }
        let mut bodies = [0; SLOTS];
        for (i, b) in bodies.iter_mut().enumerate() {
            *b = m.ptr(0x8e_cf88 + i as u32 * Slot::SIZE + 0x1f0)?;
            m.register(*b, BodyId::new(i));
        }
        // the list begins with the director made last; here they stand by player
        let mut director_list = update_list(m, 4, NEXT_DIRECTOR)?;
        director_list.reverse();
        let mut camera_data = Vec::new();
        for (i, &(e, d)) in director_list.iter().enumerate() {
            m.register(e, DirectorId::new(i));
            for (e, d) in entities(m, d + 0x18, 0xa0)? {
                m.register(e, CameraId::new(camera_data.len()));
                camera_data.push(d);
            }
        }
        let prop_updates = update_list(m, 9, NEXT_MOBILE)?;
        for (i, &(e, _)) in prop_updates.iter().enumerate() {
            m.register(e, PropId::new(i));
        }
        let bonuses = update_list(m, 1, NEXT_BONUS)?;
        for (i, &(e, _)) in bonuses.iter().enumerate() {
            m.register(e, BonusId::new(i));
        }
        // the trigger list hangs on the track entity, which every trigger names as its owner (+0)
        let next_trigger = m.ptr(cars[0].1 + 0x1fc)?;
        let mut triggers = Vec::new();
        if next_trigger != 0 {
            let owner = m.ptr(m.ptr(next_trigger + 4)?)?;
            triggers = entities(m, m.ptr(owner + 4)?, 0x04)?;
        }
        for (i, &(e, _)) in triggers.iter().enumerate() {
            m.register(e, TriggerId::new(i));
        }
        let groups = effects::Particles::register(m)?;

        // 2. records
        let (mut body_records, mut materials, mut car_records) = (Vec::new(), Vec::new(), Vec::new());
        for &(_, d) in &prop_updates {
            body_records.push(m.ptr(d + 0x124)?);
            materials.push(m.ptr(d + 0x128)?);
        }
        for &(_, d) in &bonuses {
            body_records.push(m.ptr(d + 0x84)?);
        }
        for &(_, d) in &cars {
            car_records.push(m.ptr(d + 0x208)?);
        }
        let mut p = m.ptr(flow + 0x44)?;
        while p != 0 {
            car_records.push(m.ptr(p + 0x64)?);
            p = m.ptr(p + 0x68)?;
        }
        let db = Records::load(m, &body_records, &materials, &car_records)?;

        // 3. read everything
        let ids =
            |m: &Loader, list: &[(u32, u32)]| -> Vec<CarId> { list.iter().filter_map(|&(e, _)| m.id_of(e)).collect() };
        let mut models: Vec<Model> = Vec::new();
        for &(_, d) in &cars {
            models.push(m.get(m.ptr(d + 0xc0)?)?);
        }
        let mut model_order = Vec::new();
        for a in node_addresses(m, m.ptr(0x59_4af0)?)? {
            model_order.push(CarId::new(m.get::<i8>(m.ptr(a)?)?.max(0) as usize));
        }
        let mut drivers = vec![Driver::zero(); cars.len()];
        let mut driver_order = Vec::new();
        for (_, d) in update_list(m, 5, NEXT_DRIVER)? {
            let driver: Driver = m.get(d)?;
            if let Some(car) = driver.car {
                driver_order.push(car);
                drivers[car.i()] = driver;
            }
        }
        let mut segments = Vec::new();
        for i in 0..10 {
            let d = m.ptr(m.ptr(0x8d_b7a0 + 4 * i)? + 4)?;
            let props = entities(m, d, 0x94)?.iter().filter_map(|&(e, _)| m.id_of(e)).collect();
            segments.push(Segment {
                range: m.get(d + 0xc)?,
                props,
            });
        }
        let gameplay = m.ptr(m.ptr(0x59_24dc)? + 4)?;
        m.note(gameplay, 0x36c);
        let mut events = Vec::new();
        for i in 0..m.get::<u32>(gameplay + 0x18)? {
            let at = gameplay + 0x1c + 0x10 * i;
            let subject = |p: u32| {
                None.or(m.id_of(p).map(Subject::Car))
                    .or(m.id_of(p).map(Subject::Prop))
                    .or(m.id_of(p).map(Subject::Bonus))
                    .or(m.id_of(p).map(Subject::Trigger))
                    .unwrap_or_default()
            };
            events.push(Event {
                kind: m.get(at)?,
                a: subject(m.ptr(at + 4)?),
                b: subject(m.ptr(at + 8)?),
                value: m.get(at + 12)?,
            });
        }
        // the pointer to the mode's result callback, which that callback clears as the last of its work; small images do not hold it
        let rules_gone = m.get::<u32>(gameplay + 0x33c).is_ok_and(|f| f == 0);
        let mut faders = Vec::new();
        for i in 0..15 {
            let p = m.ptr(0x8e_17a0 + 4 * i)?;
            m.note(p, Fader::SIZE);
            faders.push(if p != 0 && m.get::<u8>(p + 8)? != 0 {
                m.get(p)?
            } else {
                Fader::zero()
            });
        }
        let mut mountings = Vec::new();
        for &d in &camera_data {
            mountings.push(m.get(m.ptr(m.ptr(d + 0x7c)? + 4)?)?);
        }
        fn all<T: Original>(m: &Loader, list: &[(u32, u32)]) -> Result<Vec<T>, Error> {
            list.iter().map(|&(_, d)| m.get(d)).collect()
        }
        Ok(Self {
            clock: m.get(0)?,
            frame_rates: m.array(0x59_2c18, 35)?,
            rng: m.get(0)?,
            flow: m.get(flow)?,
            session: Session {
                rules_gone,
                ..m.get(session_data)?
            },
            settings: [PlayerSettings::load(m, 0)?, PlayerSettings::load(m, 1)?],
            db,
            line: m.get(m.ptr(0x8f_9e30)?)?,
            geometry: Arc::default(),
            ribbon: Arc::default(),
            cars: all(m, &cars)?,
            models,
            drivers,
            car_updates: ids(m, &car_updates),
            car_order: ids(m, &car_order),
            model_order,
            driver_order,
            bodies: bodies
                .iter()
                .map(|&b| {
                    if b == 0 {
                        Ok(None)
                    } else {
                        m.get(b).map(|b| Some(Box::new(b)))
                    }
                })
                .collect::<Result<_, _>>()?,
            slots: m.array(0x8e_cf88, SLOTS)?,
            physics: Physics::load(m)?,
            props: all(m, &prop_updates)?,
            prop_updates: (0..prop_updates.len()).map(PropId::new).collect(),
            segments,
            bonuses: all(m, &bonuses)?,
            triggers: all(m, &triggers)?,
            directors: all(m, &director_list)?,
            cameras: camera_data.iter().map(|&d| m.get(d)).collect::<Result<_, _>>()?,
            mountings,
            generic_box: camera::generic_box(m),
            camera_ground: camera::shared_ground(m),
            ghosts: all(m, &update_list(m, 6, NEXT_MOBILE)?)?,
            events,
            modes: ModeStates::load(m, m.get(flow + 0x30)?)?,
            boost_keys: BoostKeys::load(m, if rules_gone { 0 } else { m.get(flow + 0x30)? }),
            faders,
            overlay: Overlay::default(),
            effects: Effects::load(m, &groups)?,
            recording: crate::replay::Recording::load(m),
            speaking: false,
            draws: true,
            window: DEFAULT_WINDOW,
            ticks: 0,
            output: Output::default(),
            network: Default::default(),
        })
    }

    /// The body of a car. Cars always have one.
    pub fn body(&self, car: CarId) -> &Body {
        self.bodies[car.i()].as_ref().expect("a car has a body")
    }

    /// The body of a car, mutable.
    pub fn body_mut(&mut self, car: CarId) -> &mut Body {
        self.bodies[car.i()].as_mut().expect("a car has a body")
    }

    /// All cars by grid index.
    pub fn car_ids(&self) -> impl Iterator<Item = CarId> + use<> {
        (0..self.cars.len()).map(CarId::new)
    }

    /// The mode of the race (0x49c5a0).
    pub fn mode(&self) -> i32 {
        self.flow.race.mode
    }
}

/// Everything that an image holds is compared; geometry, overlay queue, output and database are not.
impl Field for World {
    fn zero() -> Self {
        unimplemented!("a world is made by crate::create or read from an image")
    }
    fn diff(&self, o: &Self, d: &mut fr3_base::mem::Diff) {
        let ids = |v: &[CarId]| v.iter().copied().map(Some).collect::<Vec<_>>();
        d.field("clock", &self.clock, &o.clock);
        d.field("rng", &self.rng, &o.rng);
        d.field("flow", &self.flow, &o.flow);
        d.field("session", &self.session, &o.session);
        d.field("session.rules_gone", &self.session.rules_gone, &o.session.rules_gone);
        d.field("cars", &self.cars, &o.cars);
        d.field("models", &self.models, &o.models);
        d.field("drivers", &self.drivers, &o.drivers);
        d.field("car_order", &ids(&self.car_order), &ids(&o.car_order));
        d.field("bodies", &self.bodies, &o.bodies);
        d.field("slots", &self.slots, &o.slots);
        d.field("physics", &self.physics, &o.physics);
        d.field("props", &self.props, &o.props);
        d.field("segments", &self.segments, &o.segments);
        d.field("bonuses", &self.bonuses, &o.bonuses);
        d.field("triggers", &self.triggers, &o.triggers);
        d.field("directors", &self.directors, &o.directors);
        d.field("cameras", &self.cameras, &o.cameras);
        d.field("mountings", &self.mountings, &o.mountings);
        d.field("ghosts", &self.ghosts, &o.ghosts);
        d.field("modes", &self.modes, &o.modes);
        d.field("boost_keys", &self.boost_keys, &o.boost_keys);
        d.field("faders", &self.faders, &o.faders);
        d.field("effects", &self.effects, &o.effects);
    }
}
