//! The effects against the original's code on cars that are thrown around on four tracks. The files are made by
//! `scripts/reference/probes/sim-effects_vectors.py`, which also tells what an episode is. Others can be given in `SIM_EFFECTS_EPISODES`
//! (`TRACK=path`, separated by commas).

mod track;

use fr3_base::mem::{Error, Field, Image, Loader, assert_same, differences};
use fr3_base::{Vec3, r};
use fr3_sim::World;
use fr3_sim::effects::{self, light, parts, skids};
use fr3_sim::track::ground::Geometry;
use fr3_sim::world::CarId;
use fr3_sim::world::effects::{Emitter, Particle, Particles};
use std::collections::BTreeMap;
use std::sync::Arc;

const ARGS: u32 = 0x7ff1_0000;
const COLOURS: u32 = 0x7ff2_0000;
const PARTS: u32 = 0x7ff3_0000;

/// A contact: tick, place, up axis, velocity, height of the ground.
type Contact = (u32, [f32; 10]);

struct Track {
    geometry: Arc<Geometry>,
    set: fr3_sim::data::EffectSet,
}

fn load_track(name: &str, file: &[u8]) -> Track {
    let marks = Image::state(file, "marks").unwrap();
    let surface = World::load(&marks).unwrap().flow.default_surface;
    let set = track::with_files(name, |files| {
        effects::files::effect_set(&track::file, files, track::texture_colours(name)).unwrap()
    });
    Track {
        geometry: track::geometry(name, surface),
        set,
    }
}

/// The world of an image with what comes from files.
fn world(image: &Image, t: &Track) -> World {
    let mut w = World::load(image).unwrap();
    track::attach(&mut w, &t.geometry);
    for wheel in w
        .cars
        .iter_mut()
        .flat_map(|c| c.wheel_effects.iter_mut())
        .flat_map(|w| w.iter_mut())
    {
        t.geometry.recall(&mut wheel.ground);
    }
    w.effects.light_areas = t.set.light_areas.clone();
    w.effects.texture_colours = t.set.texture_colours.clone();
    light::attach(&mut w.effects);
    w
}

fn arguments(image: &Image) -> Result<(u32, Vec3, Vec<Contact>), Error> {
    let m = Loader::new(image);
    let n = m.get::<u32>(ARGS + 16)?;
    let row = |i: u32| Ok((m.get(ARGS + 32 + 44 * i)?, m.get(ARGS + 36 + 44 * i)?));
    Ok((
        m.get(ARGS)?,
        m.get(ARGS + 4)?,
        (0..n).map(row).collect::<Result<_, _>>()?,
    ))
}

fn run(w: &mut World, ticks: u32, step: Vec3, contacts: &[Contact]) {
    let dt = w.clock.tick_dt;
    for tick in 0..ticks {
        for car in w.car_updates.clone() {
            effects::wheels(w, car);
            effects::exhausts(w, car);
        }
        for (_, c) in contacts.iter().filter(|c| c.0 == tick) {
            let v = |i: usize| Vec3::new(c[i], c[i + 1], c[i + 2]);
            effects::sparks(w, v(0), v(3), v(6), c[9]);
        }
        effects::update(w);
        // the probe draws the cars before it looks up their light; the game does it after (`sim-effects_whole.rs`)
        for car in w.car_updates.clone() {
            parts::pose(w, car, dt);
        }
        light::update(w);
        for c in &mut w.cars {
            c.matrix.pos = c.matrix.pos.plus_scaled(c.velocity, dt);
        }
        for d in &w.directors {
            let eye = &mut w.cameras[d.active.unwrap().i()].matrix.pos;
            *eye = eye.zip(step, |a, b| (r(a) + b).s());
        }
    }
}

/// What the drawn cars show: brake lights, reverse lights, number of the flame mesh, blurred wheels.
fn shown(w: &World) -> Vec<[i32; 7]> {
    let one = |car| {
        let lamps = parts::lamps(w, car);
        let wheels: [bool; 4] = std::array::from_fn(|i| parts::wheel(w, car, i).moving);
        let [a, b, c, d] = wheels.map(i32::from);
        let flame = parts::exhaust_flame(w, car).into();
        [lamps.brake.into(), lamps.reverse.into(), flame, a, b, c, d]
    };
    w.car_ids().map(one).collect()
}

/// Compares it with the original's; -1 stands for a part that the model does not have.
fn check_shown(name: &str, w: &World, image: &Image) {
    let m = Loader::new(image);
    for (car, own) in shown(w).into_iter().enumerate() {
        let want: [i32; 7] = m.get(PARTS + 32 * car as u32).unwrap();
        let same = own.iter().zip(want).all(|(&a, b)| a == b || b == -1);
        assert!(same, "{name}, car {car}: {own:?} {want:?}");
    }
}

/// What a state is made for.
enum Work {
    /// An episode of so many ticks, the step of the cameras, contacts.
    Episode(u32, Vec3, Vec<Contact>),
    /// One call that the game made.
    Call(String),
}

impl Work {
    fn new(kind: &str, image: &Image) -> Self {
        if kind == "before" {
            let (ticks, step, contacts) = arguments(image).unwrap();
            Self::Episode(ticks, step, contacts)
        } else {
            Self::Call(kind.into())
        }
    }

    fn run(&self, w: &mut World, image: &Image) {
        match self {
            Self::Episode(ticks, step, contacts) => run(w, *ticks, *step, contacts),
            Self::Call(call) => {
                let (name, car) = call.split_once(' ').unwrap_or((call, "0"));
                let car = CarId::new(car.parse().unwrap());
                match name {
                    "wheels" => effects::wheels(w, car),
                    "flame" => effects::exhausts(w, car),
                    "off" => effects::car_off(w, car),
                    "update" => effects::update(w),
                    "sparks" => {
                        let [contact, up, velocity]: [Vec3; 3] = Loader::new(image).get(ARGS).unwrap();
                        let ground = Loader::new(image).get(ARGS + 36).unwrap();
                        effects::sparks(w, contact, up, velocity, ground);
                    }
                    _ => panic!("{name}"),
                }
            }
        }
    }

    /// Kind and number of ticks.
    fn label(&self) -> (String, u32) {
        match self {
            Self::Episode(ticks, ..) => ("episode".into(), *ticks),
            Self::Call(call) => (call.split(' ').next().unwrap_or_default().into(), 1),
        }
    }
}

fn check(name: &str, file: &[u8]) {
    let t = load_track(name, file);
    let (mut before, mut bad, mut done) = (None, BTreeMap::new(), BTreeMap::<String, u32>::new());
    Image::each(file, |state, image| {
        if state == "marks" {
            let m = Loader::new(&image);
            let table = m.ptr(0x8b_0990).unwrap();
            for i in 0..45 {
                let [slides, rolls]: [i32; 2] = m.get(table + 8 * i).unwrap();
                let own = [skids::mark(i as u8, true), skids::mark(i as u8, false)];
                assert_eq!(own, [slides, rolls], "surface {i}");
            }
            let colours = m.array::<u32>(COLOURS, t.set.texture_colours.len()).unwrap();
            let names = track::texture_names(name);
            for (i, (own, want)) in t.set.texture_colours.iter().zip(&colours).enumerate() {
                // an animated texture has the colour of its present picture; the ground of no track has one
                if !names[i].starts_with("ANIMATED") {
                    assert_eq!(own, want, "{name}: colour of {}", names[i]);
                }
            }
            return;
        }
        let (number, when) = state.split_once(' ').unwrap();
        if when != "after" {
            let work = Work::new(when, &image);
            let mut w = world(&image, &t);
            if when == "before" {
                let opacity: [f32; 6] = Loader::new(&image).get(PARTS).unwrap();
                for (car, o) in w.cars.iter_mut().zip(opacity) {
                    car.view_opacity = [o; 2];
                }
            }
            work.run(&mut w, &image);
            before = Some((work, w));
            return;
        }
        let (work, w) = before.take().unwrap();
        if matches!(work, Work::Episode(..)) {
            check_shown(state, &w, &image);
        }
        let (kind, ticks) = work.label();
        *done.entry(kind.clone()).or_default() += 1;
        let want = world(&image, &t);
        let mut d = Vec::new();
        for (part, lines) in [
            ("effects", differences(&w.effects, &want.effects)),
            ("cars", differences(&w.cars, &want.cars)),
            ("rng", differences(&w.rng, &want.rng)),
        ] {
            d.extend(lines.into_iter().map(|l| format!("{part}.{l}")));
        }
        if !d.is_empty() {
            let shown = d[..d.len().min(30)].join("\n   ");
            bad.insert(
                number.to_string(),
                format!(
                    "{name} {number}, {kind}, {ticks} ticks: {} values differ\n   {shown}",
                    d.len()
                ),
            );
        }
    })
    .unwrap();
    println!("{name}: {done:?}, {} differ", bad.len());
    let shown: Vec<_> = bad.into_values().take(3).collect();
    assert!(shown.is_empty(), "\n{}", shown.join("\n"));
}

macro_rules! files {
    ($($test:ident $track:literal $file:literal)*) => {$(
        #[test]
        fn $test() {
            check($track, include_bytes!(concat!("data/sim-effects_", $file, ".bin")));
        }
    )*};
}
files! {
    light_areas "JAPBF" "japbf"
    leaves "ENGCF" "engcf"
    fire_mud_and_water "PACBF" "pacbf"
    snow "ALASBF" "alasbf"
    two_players "JAPBF" "two"
    a_race_as_the_game_plays_it "PACBF" "race"
}

/// The colours that 0x46faa0 gives particles by their curves.
#[test]
fn colours_of_particles() {
    let vectors: Vec<[u32; 6]> = serde_json::from_str(include_str!("data/sim-effects_colours.json")).unwrap();
    assert!(vectors.len() >= 600);
    for v in vectors {
        let [start, end, change, fade, t, want] = v;
        let p = Particle {
            start_colour: start,
            end_colour: end,
            curves: [0, change as u8, fade as u8, 0],
            t: f32::from_bits(t),
            ..Particle::zero()
        };
        assert_eq!(effects::particles::colour(&p), want, "{v:x?}");
    }
}

/// Pools, track emitters, leaf boxes and the emitters of the cars that the port makes from the files are those of a race that the original has made.
#[test]
fn a_new_race_has_the_emitters_of_the_original() {
    let cars = fr3_formats::data::cars::Databases::load(&track::file).unwrap();
    for (name, file) in [
        ("JAPBF", &include_bytes!("data/sim-effects_japbf.bin")[..]),
        ("ENGCF", include_bytes!("data/sim-effects_engcf.bin")),
        ("PACBF", include_bytes!("data/sim-effects_pacbf.bin")),
        ("ALASBF", include_bytes!("data/sim-effects_alasbf.bin")),
        ("JAPBF", include_bytes!("data/sim-effects_two.bin")),
    ] {
        let t = load_track(name, file);
        let want = world(&Image::state(file, "marks").unwrap(), &t);
        let mut w = want.clone();
        effects::create(&mut w, &t.set);
        // the list of the cars begins with the one that was made last
        for car in w.car_updates.clone().into_iter().rev() {
            let number = w.db.cars[w.cars[car.i()].record.unwrap().i()].index;
            let record = cars.cars.iter().find(|c| c.index == number).unwrap();
            let folder = format!("CARS/{}", cars.shape(record));
            let model = track::with_files(&folder, |f| effects::files::car_model(f).unwrap());
            effects::create_car(&mut w, car, &model);
            let (own, want) = (&w.cars[car.i()], &want.cars[car.i()]);
            assert_eq!(
                (own.has_flames, own.has_spoiler, own.exhausts),
                (want.has_flames, want.has_spoiler, want.exhausts),
                "{folder}"
            );
            assert_same(&own.exhaust_points, &want.exhaust_points);
            assert_same(&[model.box_min, model.box_max], &want.model_box);
            assert_same(&model.radius, &w.slots[car.i()].radius);
            // x and y are posed after the wheels, z never
            assert_eq!(own.hubs.map(|h| h.z), want.hubs.map(|h| h.z), "{folder}");
        }
        let (own, want) = (&w.effects, &want.effects);
        assert_same(&own.defs, &want.defs);
        assert_same(&own.sun, &want.sun);
        assert_eq!(own.share, want.share);
        for (own, want) in own.snow.iter().zip(&want.snow) {
            assert_eq!(own.count, want.count);
        }
        assert_eq!(own.leaf_boxes.len(), want.leaf_boxes.len());
        for (own, want) in own.leaf_boxes.iter().zip(&want.leaf_boxes) {
            assert_same(&own.centre, &want.centre);
            assert_same(&own.axes, &want.axes);
        }
        for (own, want) in own.strips.iter().zip(&want.strips) {
            assert_eq!(own.first_vertex, want.first_vertex);
        }
        let (own, want) = (&own.particles, &want.particles);
        // a car whose files name exhausts and have none has a group without emitters
        let used: Vec<_> = want
            .order
            .iter()
            .filter(|g| !want.groups[g.i()].emitters.is_empty())
            .collect();
        assert_eq!(own.order.len(), used.len());
        for (a, b) in own.order.iter().zip(used) {
            let list = |p: &Particles, g: usize| -> Vec<Emitter> {
                let ids = p.groups[g].emitters.iter().flatten();
                ids.map(|id| p.emitters[id.i()].clone()).collect()
            };
            let (a, b) = (list(own, a.i()), list(want, b.i()));
            assert_eq!(a.len(), b.len(), "{name}");
            for (a, b) in a.iter().zip(&b) {
                assert_eq!((a.effect, a.slot, a.counts), (b.effect, b.slot, b.counts));
                let of_track = b.effect() >= 8 && b.effect() != 11 && b.effect() != 15 && b.effect() != 16;
                if of_track {
                    assert_eq!(a.on, b.on);
                    let part = |e: &Emitter| [e.position, e.direction, Vec3::new(e.speed, e.rate, e.spread)];
                    assert_same(&part(a), &part(b));
                    let lives = 0..a.counts[2] as usize;
                    assert_eq!(a.life[lives.clone()], b.life[lives]);
                }
            }
        }
    }
}

/// 0x465550 at 2000 places of three tracks. Many lie in an area and yet have the track's light, because the triangle reaches around their cell.
#[test]
fn light_areas_and_the_cells_that_forget_them() {
    let mut lines = include_str!("data/sim-effects_areas.txt").lines().peekable();
    while let Some(name) = lines.next() {
        let geometry = track::geometry(name, 1);
        let areas = track::with_files(name, |f| {
            effects::files::effect_set(&track::file, f, vec![]).unwrap().light_areas
        });
        while let Some(line) = lines.next_if(|l| l.contains(' ')) {
            let [x, z, want] = std::array::from_fn(|i| line.split(' ').nth(i).unwrap());
            let number = |s| f32::from_bits(u32::from_str_radix(s, 16).unwrap());
            let own = light::area(&areas, &geometry, Vec3::new(number(x), 0.0, number(z)));
            assert_eq!(
                own.map_or(-1, |a| a as i32),
                want.parse::<i32>().unwrap(),
                "{name}: {line}"
            );
        }
    }
}

/// Loading a race leaves the flakes, sparks, thrown leaves and streaks in the air (seen in the running game: ALASBF, then ENGAF); it only counts the flakes anew.
#[test]
fn what_goes_on_from_race_to_race() {
    let file = include_bytes!("data/sim-effects_alasbf.bin");
    let t = load_track("ALASBF", file);
    let old = world(&Image::state(file, "marks").unwrap(), &t);
    let mut w = old.clone();
    let before = |again| {
        Some(effects::Before {
            effects: old.effects.clone(),
            again,
        })
    };
    effects::create_after(&mut w, &t.set, before(false));
    // nothing of it needs the random generator again
    assert_eq!((w.rng.engine, t.set.leaf_boxes.len()), (old.rng.engine, 0));
    let (new, old) = (&w.effects, &old.effects);
    assert_eq!(new.snow[0].count, old.snow[0].count);
    for (new, old) in new.snow.iter().zip(&old.snow) {
        assert_same(&new.flakes, &old.flakes);
        assert_same(&new.previous_camera, &old.previous_camera);
    }
    assert_same(&new.sparks, &old.sparks);
    assert_same(&new.thrown, &old.thrown);
    assert_eq!(new.streaks, old.streaks);
    assert_eq!((new.blur_phase, new.share_counter), (old.blur_phase, old.share_counter));
}

/// The argument `no_particles`: 0x4697f0 returns at once, so particles, their count and their generator stand still, and everything else goes on as with them. The
/// next race keeps it so.
#[test]
fn a_program_without_particles() {
    let file = include_bytes!("data/sim-effects_alasbf.bin");
    let t = load_track("ALASBF", file);
    let start = world(&Image::state(file, "marks").unwrap(), &t);
    let (mut with, mut without) = (start.clone(), start.clone());
    without.effects.no_particles = true;
    for _ in 0..20 {
        effects::update(&mut with);
        effects::update(&mut without);
    }
    assert_same(&without.effects.particles, &start.effects.particles);
    assert_eq!(without.effects.share_counter, start.effects.share_counter);
    assert_eq!(without.rng.particles, start.rng.particles);
    assert_ne!(with.rng.particles, start.rng.particles);
    without.effects.particles = with.effects.particles.clone();
    without.effects.share_counter = with.effects.share_counter;
    without.rng.particles = with.rng.particles.clone();
    assert_same(&without.effects, &with.effects);
    assert_eq!(without.rng.engine, with.rng.engine);
    let before = effects::Before {
        effects: without.effects.clone(),
        again: false,
    };
    effects::create_after(&mut without, &t.set, Some(before));
    assert!(without.effects.no_particles);
}

/// The leaves in the boxes of a track come with the track: they go on where they were when a race is made again, and need no random numbers (0x49f672; seen in the
/// running game, `render-world_again.py`). A race that loads its track fills the boxes.
#[test]
fn leaves_go_on_when_a_race_is_made_again() {
    let file = include_bytes!("data/sim-effects_engcf.bin");
    let t = load_track("ENGCF", file);
    let old = world(&Image::state(file, "marks").unwrap(), &t);
    assert!(!old.effects.leaf_boxes.is_empty());
    for again in [true, false] {
        let mut w = old.clone();
        let effects = old.effects.clone();
        effects::create_after(&mut w, &t.set, Some(effects::Before { effects, again }));
        assert_eq!(w.rng.engine == old.rng.engine, again);
        for (new, old) in w.effects.leaf_boxes.iter().zip(&old.effects.leaf_boxes) {
            if again {
                assert_same(new, old);
            } else {
                assert!(new.time == 0.0 && new.leaves.iter().all(|l| l.alive == 0 && l.age == 0.0));
            }
        }
    }
}

/// What the renderer gets holds everything that is alive, and the files of these tests have all of it.
#[test]
fn drawing_data() {
    let mut slots = std::collections::BTreeSet::new();
    let (mut sparks, mut flakes, mut leaves, mut thrown, mut strips) = (0, 0, 0, 0, [0; 3]);
    for (name, file) in [
        ("JAPBF", &include_bytes!("data/sim-effects_japbf.bin")[..]),
        ("ENGCF", include_bytes!("data/sim-effects_engcf.bin")),
        ("PACBF", include_bytes!("data/sim-effects_pacbf.bin")),
        ("ALASBF", include_bytes!("data/sim-effects_alasbf.bin")),
    ] {
        let t = load_track(name, file);
        Image::each(file, |state, image| {
            if !state.ends_with("after") {
                return;
            }
            let w = world(&image, &t);
            let d = effects::draw(&w);
            let e = &w.effects;
            let live: usize = e.particles.groups.iter().map(|g| g.particles.len()).sum();
            assert_eq!(d.particles.len(), live);
            assert_eq!(d.groups.len(), e.particles.groups.len());
            assert_eq!(d.streaks.len(), 42);
            let near = e.leaf_boxes.iter().filter(|b| b.near != 0).count();
            assert_eq!(d.leaves.len(), near + usize::from(e.thrown.live > 0));
            for s in &d.strips {
                assert!(s.vertices.len() >= 4 && s.vertices.len() % 2 == 0);
                let first = s.vertices[0].position;
                assert!(t.geometry.has_cell(first.x, first.z));
                strips[s.kind as usize] += 1;
            }
            slots.extend(d.particles.iter().map(|p| p.slot));
            sparks += d.sparks.len();
            flakes += d.snow[0].len();
            thrown += usize::from(e.thrown.live > 0);
            leaves += d.leaves.iter().map(|l| l.leaves.len()).sum::<usize>();
        })
        .unwrap();
    }
    // DUST, BOOST, GRASS, EXHAUST, FIRE, STREAM; SPRAY is on JUNGC only, and nothing uses the other two
    assert_eq!(slots.into_iter().collect::<Vec<_>>(), [1, 2, 3, 6, 7, 8]);
    assert!(
        [sparks, flakes, leaves, thrown, strips[1], strips[2]]
            .iter()
            .all(|&n| n > 0)
    );
}

#[test]
fn files_given_by_hand() {
    for file in std::env::var("SIM_EFFECTS_EPISODES").iter().flat_map(|l| l.split(',')) {
        let (track, path) = file.split_once('=').unwrap();
        check(track, &std::fs::read(path).unwrap());
    }
}
