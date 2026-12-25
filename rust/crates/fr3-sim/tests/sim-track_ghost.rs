//! The ghost of TIMEATTACK over 2650 whole ticks of the original with four line crossings (`scripts/reference/probes/sim-track_vectors.py ghost`): in every
//! tick the car gets its recorded pose and progress, and every state field of the ghost must have the original's bits.

use fr3_base::mem::{Image, differences};
use fr3_base::{Mat, Vec3, vec3};
use fr3_sim::track::{ghost, line, progress};
use fr3_sim::world::{CarId, World};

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
