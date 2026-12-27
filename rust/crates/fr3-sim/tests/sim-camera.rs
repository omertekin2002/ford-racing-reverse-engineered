//! The cameras against the original's directors (`scripts/reference/probes/sim-camera_data.py`): the cars are put where they stood, the same keys and
//! events happen, and after every tick each bit of what films is compared, with the random generator and the opacities; after each scene the whole
//! state of all cameras.

mod track;

use fr3_base::mem::{Field, Image, Loader, differences};
use fr3_base::{Mat, Vec3};
use fr3_formats::data::cameras as file;
use fr3_sim::camera;
use fr3_sim::data::{CameraRecord, CameraSet};
use fr3_sim::track::ground::Geometry;
use fr3_sim::world::camera::group;
use fr3_sim::world::modes::mode;
use fr3_sim::world::{CameraId, CarId, World};
use serde_json::Value;
use std::sync::Arc;

/// The cameras of a track from the files of the game.
fn camera_set(track: &str) -> CameraSet {
    let text = |path: &str| std::fs::read(format!("{}/../../../game/{path}", env!("CARGO_MANIFEST_DIR"))).ok();
    let records = |folder: &str, shape: &str| -> Vec<CameraRecord> {
        track::with_files(folder, |f| {
            let list = f.scene.stored_cameras(f.info, shape);
            list.into_iter()
                .map(|c| CameraRecord {
                    role: c.role.to_owned(),
                    words: c.words,
                    curves: c.curves,
                    volume: c.volume,
                })
                .collect()
        })
    };
    CameraSet {
        database: file::cameras(&text).unwrap(),
        viewports: file::viewports(&text).unwrap(),
        track: records(track, &format!("{track}_OBJECTS")),
        car: records("MISC", "GENERIC_CAR"),
        generic_box: generic_box(),
    }
}

fn generic_box() -> [Vec3; 2] {
    track::with_files("MISC", |f| fr3_sim::collision::props::cone(f, "GENERIC_CAR"))
        .expect("the shape")
        .bounds
}

struct Scenes {
    head: Value,
    states: Vec<(String, Image)>,
    words: Vec<u32>,
    set: CameraSet,
    geometry: Arc<Geometry>,
}

/// Reads words one after the other.
struct Words<'a>(std::slice::Iter<'a, u32>);

impl Words<'_> {
    fn int(&mut self) -> i32 {
        *self.0.next().unwrap() as i32
    }
    fn f(&mut self) -> f32 {
        f32::from_bits(self.int() as u32)
    }
    fn v(&mut self) -> Vec3 {
        Vec3::new(self.f(), self.f(), self.f())
    }
    fn m(&mut self) -> Mat {
        Mat {
            right: self.v(),
            up: self.v(),
            forward: self.v(),
            pos: self.v(),
        }
    }
}

impl Scenes {
    fn new(json: &str, states: &[u8], steps: &[u8]) -> Self {
        let head: Value = serde_json::from_str(json).unwrap();
        let track = head["track"].as_str().unwrap();
        let image = Image::state(steps, "steps").unwrap();
        let last = head["scenarios"].as_array().unwrap().last().unwrap();
        let get = |v: &Value, k: &str| v[k].as_u64().unwrap() as u32;
        let count = get(last, "at") + get(last, "step") * get(last, "steps");
        Self {
            set: camera_set(track),
            geometry: track::geometry(track, get(&head, "surface") as u8),
            states: Image::parse(states).unwrap(),
            words: Loader::new(&image).array(0x1000, count as usize).unwrap(),
            head,
        }
    }

    fn world(&self, state: &str) -> World {
        let image = &self.states.iter().find(|s| s.0 == state).unwrap().1;
        let mut w = World::load(image).unwrap();
        track::attach(&mut w, &self.geometry);
        self.geometry.recall(&mut w.camera_ground);
        camera::attach(&mut w, &self.set);
        w
    }

    fn run(&self) {
        for s in self.head["scenarios"].as_array().unwrap() {
            let name = s["name"].as_str().unwrap();
            let mut w = self.world("start");
            let get = |k: &str| s[k].as_u64().unwrap() as usize;
            let (at, size, steps) = (get("at"), get("step"), get("steps"));
            let mut events = s["events"].as_array().unwrap().iter().peekable();
            let mut now = vec![0; size];
            for step in 0..steps {
                for (n, w) in now.iter_mut().zip(&self.words[at + step * size..]) {
                    *n ^= w;
                }
                let mut words = Words(now.iter());
                let bad = {
                    let step = step as u64;
                    while let Some(e) = events.next_if(|e| e[0] == step && e[2] == 0) {
                        event(&mut w, e);
                    }
                    cars(&mut w, &mut words);
                    while let Some(e) = events.next_if(|e| e[0] == step) {
                        event(&mut w, e);
                    }
                    camera::update_directors(&mut w);
                    camera::fade_near_cars(&mut w);
                    compare(&w, &mut words)
                };
                assert!(bad.is_empty(), "{name}, step {step}: {}\n{}", bad.len(), bad.join("\n"));
                assert!(words.0.next().is_none());
            }
            let want = self.world(name);
            if self.world("start").mode() != mode::ELIMINATION {
                // the images hold the memory that a race of the snapshot's mode needs
                w.directors.iter_mut().for_each(|d| d.eliminated = None);
            }
            let mut d = differences(&w.directors, &want.directors);
            d.extend(differences(&w.cameras, &want.cameras));
            d.extend(differences(&w.mountings, &want.mountings));
            assert!(
                d.is_empty(),
                "{name}, at the end: {}\n{}",
                d.len(),
                d[..d.len().min(30)].join("\n")
            );
            println!("{name}: {steps} steps equal");
        }
    }
}

/// Puts the cars where the original had them in this step.
fn cars(w: &mut World, i: &mut Words) {
    w.clock.tick_dt = i.f();
    w.rng.game.0 = i.int() as u32;
    for car in 0..w.cars.len() {
        let c = &mut w.cars[car];
        c.matrix = i.m();
        c.velocity = i.v();
        (c.u, c.speed, c.opacity) = (i.f(), i.f(), i.f());
        (c.finish, c.behaviour) = (i.int(), i.int());
        c.camera_opacity = [1.0; 2];
        let body = w.bodies[car].as_mut().unwrap();
        body.active = i.int() as u8;
        body.state.position[0].0 = i.v();
    }
    let count = w.car_order.len();
    w.car_order = (0..count).map(|_| CarId::new(i.int() as usize)).collect();
}

fn event(w: &mut World, e: &Value) {
    let arg = |i: usize| e[i + 3].as_i64().unwrap();
    let car = |i: usize| CarId::new(arg(i) as usize);
    match e[1].as_str().unwrap() {
        "next_view" => camera::request_next_view(w, arg(0) as usize),
        "look_behind" => camera::request_look_behind(w, arg(0) as usize, arg(1) == 1),
        "intro" => camera::play_intro(w),
        "outro" => camera::play_outro(w),
        "end_sequence" => camera::end_sequence(w, arg(0) as usize),
        "tv" => camera::set_tv_mode(w, arg(0) == 1, arg(1) == 1),
        "single_view" => camera::single_view(w, arg(0) as usize),
        "other_player" => camera::show_other_player(w),
        "subject" => camera::change_subject(w, arg(0) as usize, car(1), arg(2) == 1),
        "setting" => w.settings[arg(0) as usize].camera = arg(1) as i32,
        "mode" => {
            w.flow.race.mode = arg(0) as i32;
            if arg(0) == 3 {
                for d in &mut w.directors {
                    d.eliminated = Some(Box::new(fr3_sim::world::camera::Eliminated { time: 0.0, stay: 3.0 }));
                }
            }
        }
        "replay_mode" => w.clock.replay_mode = arg(0) as i32,
        "control" => w.cars[car(0).i()].control = arg(1) as i32,
        "only_camera" => {
            for (i, c) in w.cameras.iter_mut().enumerate() {
                c.zone = [0.0, if i as i64 == arg(0) { 1.0 } else { 0.0 }];
            }
            for d in &mut w.directors {
                d.tv_camera_chosen = 0;
            }
        }
        "attract" => w.clock.attract_demo = arg(0) as i32,
        "seed" => w.rng.game.0 = arg(0) as u32,
        other => panic!("{other}"),
    }
}

struct Check(Vec<String>);

impl Check {
    fn same<T: Field>(&mut self, name: &str, got: T, want: T) {
        self.0
            .extend(differences(&got, &want).into_iter().map(|d| format!("{name}: {d}")));
    }
}

fn compare(w: &World, i: &mut Words) -> Vec<String> {
    let mut c = Check(Vec::new());
    c.same("generator", w.rng.game.0, i.int() as u32);
    let index = |x: Option<usize>| x.map_or(-1, |i| i as i32);
    let camera = |x: Option<CameraId>| index(x.map(CameraId::i));
    for d in &w.directors {
        c.same("subject", index(d.subject.map(CarId::i)), i.int());
        c.same("active", camera(d.active), i.int());
        c.same("previous", camera(d.previous), i.int());
        c.same("post effects", d.post_effects[0], i.int());
        c.same("sequence", d.sequence_running, i.int());
        c.same("subject time", d.subject_time, i.f());
        c.same("chosen", d.tv_camera_chosen, i.int());
        c.same("tv", d.tv_mode, i.int());
        c.same("automatic", d.automatic_subject, i.int());
        c.same("enabled", d.enabled, i.int());
        let at = d.active.unwrap().i();
        let (cam, m) = (&w.cameras[at], &w.mountings[at]);
        c.same("matrix", cam.matrix, i.m());
        c.same("velocity", cam.velocity, i.v());
        c.same("look at", cam.look_at, i.v());
        c.same("fov", cam.fov, i.f());
        c.same("time", cam.time, i.f());
        c.same("eye", m.position, i.v());
        c.same("eye velocity", m.velocity, i.v());
        c.same("shake", cam.shake.as_ref().map_or(Vec3::ZERO, |s| s.offset), i.v());
        let chase = m.chase.as_ref().map_or([0.0; 2], |c| [c.expansion, c.height]);
        c.same("chase", chase, [i.f(), i.f()]);
        c.same("reverse", m.reverse.as_ref().map_or(Vec3::ZERO, |r| r.position), i.v());
    }
    for settings in &w.settings[..w.directors.len()] {
        c.same("setting", settings.camera, i.int());
    }
    let views = camera::views(w);
    for player in 0..w.directors.len() {
        let view = views.iter().find(|v| usize::from(v.player) == player);
        c.same("view on", i32::from(view.is_some()), i.int());
        c.same(
            "view angle",
            view.map_or(0.0, |v| (fr3_base::r(v.fov) * 0.017_453_292f32).s()),
            i.f(),
        );
        c.same("place", view.map_or([0.0; 4], |v| v.rect), [i.f(), i.f(), i.f(), i.f()]);
        c.same("own car", view.map_or(0, |v| i32::from(!v.hide_own_car)), i.int());
        c.same(
            "depth of field",
            view.map_or(0, |v| i32::from(v.depth_of_field)),
            i.int(),
        );
    }
    for (n, car) in w.cars.iter().enumerate() {
        c.same(&format!("opacity {n}"), car.camera_opacity, [i.f(), i.f()]);
        c.same(&format!("shown {n}"), car.view_opacity, [i.f(), i.f()]);
    }
    c.0
}

macro_rules! scenes {
    ($name:literal) => {
        Scenes::new(
            include_str!(concat!("data/", $name, ".json")),
            include_bytes!(concat!("data/", $name, ".bin")),
            include_bytes!(concat!("data/", $name, "_steps.bin")),
        )
    };
}

/// Other scenes of the probe, in the folder that FR3_SCENES names. Too much data to keep.
#[test]
fn many() {
    let Some(folder) = std::env::var_os("FR3_SCENES") else {
        return;
    };
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let name = path.with_extension("");
        let read = |end: &str| std::fs::read(format!("{}{end}", name.display())).unwrap();
        let json = String::from_utf8(read(".json")).unwrap();
        let scenes = Scenes::new(&json, &read(".bin"), &read("_steps.bin"));
        println!("{}", name.display());
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scenes.run())).is_err() {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Driving views, intro, TV cameras, every stored camera, demo, replay, end of a race, ELIMINATION, RELAY, and a race of the whole original.
#[test]
fn one_player() {
    scenes!("sim-camera_one").run();
}

/// Split screen: two whole races, then the end of a race of two.
#[test]
fn two_players() {
    scenes!("sim-camera_two").run();
}

/// Random events at random moments, cars that jump, fade, go out and change their order: an ELIMINATION race on ENGCF with six cars, and one on a split screen on
/// PACAF.
#[test]
fn storms() {
    scenes!("sim-camera_storm").run();
    scenes!("sim-camera_storm_two").run();
}

/// The cameras made from the files are those that the original made, with their zones along the lap.
#[test]
fn creation() {
    let all = [
        scenes!("sim-camera_one"),
        scenes!("sim-camera_two"),
        scenes!("sim-camera_storm"),
        scenes!("sim-camera_storm_two"),
    ];
    for s in all {
        let original = s.world("start");
        let mut w = original.clone();
        camera::create(&mut w, &s.set);
        assert_eq!(w.cameras.len(), original.cameras.len());
        assert_eq!(w.generic_box, original.generic_box);
        for (n, (got, want)) in w.cameras.iter().zip(&original.cameras).enumerate() {
            let mut c = Check(Vec::new());
            c.same("zone", got.zone, want.zone);
            c.same("subtype", got.subtype, want.subtype);
            c.same("group", got.group, want.group);
            c.same("level", got.level, want.level);
            c.same("second", got.secondary_group, want.secondary_group);
            c.same(
                "reset",
                [got.reset_position, got.reset_type],
                [want.reset_position, want.reset_type],
            );
            c.same("visible", got.subject_visible, want.subject_visible);
            c.same("duration", got.duration, want.duration);
            c.same("intro", got.intro_rate.clone(), want.intro_rate.clone());
            c.same("viewport", got.viewport, want.viewport);
            c.same("offset", got.look_at_offset, want.look_at_offset);
            c.same("name", got.name.clone(), want.name.clone());
            if !matches!(got.group, group::TV_CAR | group::TV_TRACK) {
                c.same("fov", got.fov, want.fov);
            }
            let (got, want) = (&w.mountings[n], &original.mountings[n]);
            c.same("scale", got.scale, want.scale);
            c.same("eye offset", got.offset, want.offset);
            c.same("binding", got.binding.clone(), want.binding.clone());
            c.same("intro eye", got.intro_rate.clone(), want.intro_rate.clone());
            let numbers = |m: &fr3_sim::world::Mounting| {
                let c = m.chase.as_ref().map_or([0.0; 5], |c| {
                    [c.max_expansion, c.multiplier, c.height_speed, c.shrink, c.speed]
                });
                let r = m.reverse.as_ref().map_or([0.0; 2], |r| [r.limit, r.rate]);
                let s = m.shake.as_ref().map_or([0.0; 5], |s| {
                    [s.interval, s.amplitude, s.multiplier, s.rate, f32::from(u8::from(s.on))]
                });
                (c, r, s)
            };
            assert_eq!(numbers(got), numbers(want), "camera {n}");
            assert!(c.0.is_empty(), "camera {n}: {}", c.0.join("\n"));
        }
        for (got, want) in w.directors.iter().zip(&original.directors) {
            assert_eq!(got.scores, want.scores);
            assert_eq!(got.views, want.views);
            assert_eq!(
                [got.lead_distance, got.spring, got.damping],
                [want.lead_distance, want.spring, want.damping]
            );
            assert_eq!((got.player, got.enabled), (want.player, want.enabled));
        }
    }
}

/// Poses of the stored cameras of a track and of the car at nine times (0x4380e0), with their durations and zones.
#[test]
fn stored_poses() {
    let text = include_str!("data/sim-camera_poses.txt");
    let mut lines = text.lines();
    while let Some(track) = lines.next() {
        let set = camera_set(track);
        // the list begins with the last camera of the car
        let mut count = 0;
        for (n, c) in set.car.iter().rev().chain(set.track.iter().rev()).enumerate() {
            let words: Vec<u32> = lines
                .next()
                .unwrap()
                .split(' ')
                .map(|w| u32::from_str_radix(w, 16).unwrap())
                .collect();
            let mut i = Words(words.iter());
            let mut check = Check(Vec::new());
            check.same("duration", c.duration(), i.f());
            while !i.0.as_slice().is_empty() {
                let t = i.f();
                let (pose, fov) = c.pose(t);
                check.same(&format!("pose at {t}"), pose, i.m());
                check.same("fov", fov, i.f());
            }
            assert!(check.0.is_empty(), "{track} {n}: {}", check.0.join("\n"));
            count += 1;
        }
        println!("{track}: {count} cameras equal");
    }
}
