//! The ghost of TIMEATTACK over 2650 whole ticks of the original with four line crossings (`scripts/reference/probes/sim-track_vectors.py ghost`): in every
//! tick the car gets its recorded pose and progress, and every state field of the ghost must have the original's bits.

use fr3_base::Vec4;
use fr3_base::mem::{Image, differences};
use fr3_base::{Mat, Vec3, vec3};
use fr3_sim::track::{ghost, line, progress};
use fr3_sim::world::camera::ghost::SAMPLES;
use fr3_sim::world::{CarId, World};

mod track;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn word(&mut self) -> u32 {
        let (head, rest) = self.0.split_first_chunk().unwrap();
        self.0 = rest;
        u32::from_le_bytes(*head)
    }
    fn float(&mut self) -> f32 {
        f32::from_bits(self.word())
    }
    fn vector(&mut self) -> Vec3 {
        let mut f = || self.float();
        vec3(f(), f(), f())
    }
}

/// FNV-1a over 32-bit words.
fn digest(words: &[u32]) -> u64 {
    words.iter().fold(0xcbf2_9ce4_8422_2325, |h, &w| {
        (h ^ u64::from(w)).wrapping_mul(0x100_0000_01b3)
    })
}

fn cells(v: impl IntoIterator<Item = Vec3>) -> impl Iterator<Item = u32> {
    v.into_iter().flat_map(|v| [v.x, v.y, v.z].map(f32::to_bits))
}

#[test]
fn ghost_of_a_time_attack() {
    let data = fr3_vfs::unpack_fr3_resource(include_bytes!("data/sim-track_ghost.bin")).unwrap();
    let mut data = Reader(&data);
    let mut w = World::load(&Image::state(include_bytes!("data/jap_timeattack.bin"), "start").unwrap()).unwrap();
    let car = CarId::new(0);
    w.ghosts.clear();
    ghost::create(&mut w, car);
    w.clock.tick_dt = data.float();
    let (mut tick, mut seen, mut crossed, mut kept) = (0, 0, 0, 0);
    let mut followed = 0;
    while !data.0.is_empty() {
        let before = w.cars[0].clone();
        let c = &mut w.cars[0];
        c.matrix = Mat {
            right: data.vector(),
            up: data.vector(),
            forward: data.vector(),
            pos: data.vector(),
        };
        (c.progress, c.u) = (data.float(), data.float());
        (c.previous_progress, c.previous_u) = (data.float(), data.float());
        c.finish = data.word() as i32;
        // the car follows the line by itself, except in a tick in which it was put somewhere
        if tick > 0 && (c.previous_progress, c.previous_u) == (before.progress, before.u) {
            let want = c.clone();
            (c.progress, c.u, c.node) = (before.progress, before.u, before.node);
            progress::progress(&mut w, car);
            let c = &w.cars[0];
            assert_eq!((c.progress, c.u), (want.progress, want.u), "tick {tick}");
            followed += 1;
        } else {
            c.node = line::node(&w.line, c.u) as i16;
        }
        let want = u64::from(data.word()) | u64::from(data.word()) << 32;
        let best = w.ghosts[0].best_time;
        if w.cars[0].finish == 0 && progress::touched(&w.cars[0], 0.0) {
            ghost::crossed_line(&mut w, car);
            crossed += 1;
        }
        ghost::update(&mut w);
        let g = &w.ghosts[0];
        kept += u32::from(g.best_time != best);
        seen += u32::from(g.visible);
        let state = [g.playing, g.have_best, g.recorded, g.best_count, g.index];
        let mut got = state.map(|x| x as u32).to_vec();
        let times = [
            g.best_time,
            g.lap_time,
            g.play_time,
            g.record_time,
            g.last_crossing,
            g.next_sample,
        ];
        got.extend(times.map(f32::to_bits));
        got.extend(cells(g.spline.map(|c| c.0)));
        got.extend(cells([g.matrix.right, g.matrix.up, g.matrix.forward, g.matrix.pos]));
        got.push(g.visible.into());
        got.extend([g.opacity, g.opacity, g.steer, g.spin].map(f32::to_bits));
        got.push(g.moving.into());
        let fields = got.clone();
        if tick % 100 == 99 {
            let laps = [
                (g.recorded, &g.positions, &g.rotations, &g.times),
                (g.best_count + 1, &g.best_positions, &g.best_rotations, &g.best_times),
            ];
            for (n, positions, rotations, times) in laps {
                let n = n as usize;
                got.extend(cells(positions[..n].iter().map(|c| c.0)));
                got.extend(
                    rotations[..n]
                        .iter()
                        .flat_map(|q| [q.x, q.y, q.z, q.w].map(f32::to_bits)),
                );
                got.extend(times[..n].iter().map(|t| t.to_bits()));
            }
        }
        assert_eq!(digest(&got), want, "tick {tick}: {fields:x?}");
        tick += 1;
    }
    println!("{tick} ticks, {crossed} crossings, {kept} best laps, visible in {seen}");
    assert_eq!((tick, crossed, kept), (2650, 5, 3));
    assert!(seen > 300 && followed > 2600, "{seen} {followed}");
    // the drawn car
    let drawn = ghost::draw(&w);
    assert!(drawn.iter().all(|d| d.ghost && d.cut && d.car == 0));
}

/// What a new ghost holds, against the one that the running race had made 150 ticks before.
#[test]
fn a_new_ghost() {
    let want = World::load(&Image::state(include_bytes!("data/jap_timeattack.bin"), "start").unwrap()).unwrap();
    let mut w = want.clone();
    w.ghosts.clear();
    ghost::create(&mut w, CarId::new(0));
    let found = differences(&w.ghosts, &want.ghosts);
    assert!(found.is_empty(), "{found:#?}");
}

/// Single ticks and line crossings from random states: laps of one to seven samples, also at the end of the arrays, pauses and turns back between two ticks,
/// rotations with the other sign, every order of progress and last crossing (`sim-track_vectors.py states`).
#[test]
fn ghosts_in_random_states() {
    let mut w = World::load(&Image::state(include_bytes!("data/jap_timeattack.bin"), "start").unwrap()).unwrap();
    let car = CarId::new(0);
    let row = |v: &[u32]| vec3(f32::from_bits(v[0]), f32::from_bits(v[1]), f32::from_bits(v[2]));
    let (mut calls, mut bad) = ([0, 0], Vec::new());
    for l in include_str!("data/sim-track_states.txt").lines() {
        let (before, after) = l.split_once(" = ").unwrap();
        let v: Vec<u32> = before.split(' ').map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
        let float = |i: usize| f32::from_bits(v[i]);
        w.ghosts.clear();
        ghost::create(&mut w, car);
        w.clock.tick_dt = float(1);
        let g = &mut w.ghosts[0];
        [g.playing, g.have_best, g.recorded, g.best_count, g.index] = std::array::from_fn(|i| v[2 + i] as i32);
        [
            g.best_time,
            g.lap_time,
            g.play_time,
            g.record_time,
            g.last_crossing,
            g.next_sample,
        ] = std::array::from_fn(|i| float(7 + i));
        g.spline = std::array::from_fn(|i| row(&v[13 + 3 * i..]).into());
        let pose = |at: usize| Mat {
            right: row(&v[at..]),
            up: row(&v[at + 3..]),
            forward: row(&v[at + 6..]),
            pos: row(&v[at + 9..]),
        };
        g.matrix = pose(25);
        g.spin = float(37);
        (g.steer, g.moving, g.opacity, g.visible) = (0.125, true, 0.25, false);
        for i in 0..SAMPLES {
            let x = i as f32;
            g.positions[i] = vec3(x, -0.5 * x, 0.25 * x).into();
            g.rotations[i] = Vec4 {
                x: x / 512.0,
                y: 0.0,
                z: 0.0 - x / 1024.0,
                w: 1.0,
            };
            g.times[i] = 0.5 * x;
        }
        g.best_positions.clone_from(&g.positions);
        g.best_rotations.clone_from(&g.rotations);
        g.best_times.clone_from(&g.times);
        let first = v[51] as usize;
        for (k, s) in v[52..].chunks(8).enumerate() {
            let q = |i: usize| f32::from_bits(s[i]);
            g.best_positions[first + k] = row(s).into();
            g.best_rotations[first + k] = Vec4 {
                x: q(3),
                y: q(4),
                z: q(5),
                w: q(6),
            };
            g.best_times[first + k] = q(7);
        }
        w.cars[0].progress = float(38);
        w.cars[0].matrix = pose(39);
        match v[0] {
            0 => ghost::update(&mut w),
            _ => ghost::crossed_line(&mut w, car),
        }
        calls[v[0] as usize] += 1;

        let g = &w.ghosts[0];
        let mut got = [g.playing, g.have_best, g.recorded, g.best_count, g.index]
            .map(|x| x as u32)
            .to_vec();
        let times = [
            g.best_time,
            g.lap_time,
            g.play_time,
            g.record_time,
            g.last_crossing,
            g.next_sample,
        ];
        got.extend(times.map(f32::to_bits));
        got.extend(cells(g.spline.map(|c| c.0)));
        got.extend(cells([g.matrix.right, g.matrix.up, g.matrix.forward, g.matrix.pos]));
        got.extend([
            g.visible.into(),
            g.opacity.to_bits(),
            g.opacity.to_bits(),
            g.moving.into(),
        ]);
        // the original also writes the rear wheels, always 0, with every pose
        let rear = if g.steer == 0.125 { 0.125 } else { 0.0 };
        got.extend([g.steer, g.steer, rear, rear, g.spin, g.spin, g.spin, g.spin].map(f32::to_bits));
        let mut samples = Vec::new();
        for (positions, rotations, times) in [
            (&g.positions, &g.rotations, &g.times),
            (&g.best_positions, &g.best_rotations, &g.best_times),
        ] {
            samples.extend(cells(positions.iter().map(|c| c.0)));
            samples.extend(rotations.iter().flat_map(|q| [q.x, q.y, q.z, q.w].map(f32::to_bits)));
            samples.extend(times.iter().map(|t| t.to_bits()));
        }
        let hex: Vec<String> = got.iter().map(|x| format!("{x:x}")).collect();
        let got = format!("{} {:016x}", hex.join(" "), digest(&samples));
        if got != after {
            bad.push(format!("{before}\n   port     {got}\n   original {after}"));
        }
    }
    assert_eq!(calls, [160, 80]);
    assert!(
        bad.is_empty(),
        "{} differ\n{}",
        bad.len(),
        bad[..bad.len().min(3)].join("\n")
    );
}

/// What the renderer gets: the hubs stay at the heights that the model file gives them, and the ghost wears the letter that the car pages remember, which is not that
/// of the player's car in a challenge (read from the running game, `sim-track_ghost_live.py`).
#[test]
fn the_drawn_ghost() {
    let mut w = World::load(&Image::state(include_bytes!("data/jap_timeattack.bin"), "start").unwrap()).unwrap();
    w.flow.menu_liveries = [4, 0];
    w.ghosts[0].visible = true;
    let drawn = ghost::draw(&w);
    let [ghost] = &drawn[..] else { panic!("{drawn:?}") };
    let model = |car: &str| track::with_files(car, |f| fr3_sim::effects::files::car_model(f).unwrap());
    for ((wheel, hub), tyre) in ghost.wheels.iter().zip(model("CARS/COBRA").hubs).zip(w.slots[0].tyres) {
        let radius = w.db.tyres[tyre.unwrap().i()].radius;
        assert!((wheel.travel + radius - hub.y).abs() < 1e-7, "{wheel:?} {hub:?}");
    }
    assert_eq!((ghost.car, ghost.livery, ghost.cut, ghost.ghost), (0, 4, true, true));
    assert_ne!(w.flow.race.participants[0].livery, 4);

    // hub nodes of the ghost of a FORD_GT in the running game
    let live = [
        (-0.8104, 0.3287, 1.2247),
        (0.8104, 0.3287, 1.2247),
        (-0.8104, 0.353603, -1.503992),
        (0.8104, 0.3536, -1.5039),
    ];
    for (hub, (x, y, z)) in model("CARS/FORDGT").hubs.iter().zip(live) {
        assert!(
            (hub.x - x).abs() < 1e-6 && (hub.y - y).abs() < 1e-6 && (hub.z - z).abs() < 1e-6,
            "{hub:?}"
        );
    }
}
