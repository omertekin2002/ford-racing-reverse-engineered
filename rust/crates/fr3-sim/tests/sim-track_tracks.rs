//! Every track of TRACKS.DAT: its line as the running original had loaded it, the grid of a race with six cars on it, and the original's line and
//! progress functions called on it (`scripts/reference/probes/sim-track_tracks.py`, `sim-track_vectors.py tracks`).

mod track;

use fr3_base::{Vec3, vec3};
use fr3_sim::track::ground::Geometry;
use fr3_sim::track::{grid, line, progress};
use fr3_sim::world::{CarId, TrackLine, World};

/// A file of the game by its upper-case path.
fn file(path: &str) -> Option<Vec<u8>> {
    std::fs::read(format!("{}/../../../game/{path}", env!("CARGO_MANIFEST_DIR"))).ok()
}

/// FNV-1a over 32-bit words.
struct Digest(u64);

impl Digest {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn word(&mut self, w: u32) {
        self.0 = (self.0 ^ u64::from(w)).wrapping_mul(0x100_0000_01b3);
    }
    fn float(&mut self, x: f32) {
        self.word(x.to_bits());
    }
    fn vector(&mut self, v: Vec3) {
        for x in [v.x, v.y, v.z] {
            self.float(x);
        }
    }
    fn of(values: impl IntoIterator<Item = f32>) -> String {
        let mut d = Self::new();
        values.into_iter().for_each(|x| d.float(x));
        d.hex()
    }
    fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// The lap fractions at which the original was asked.
fn lap_fractions(line: &TrackLine) -> Vec<f32> {
    let n = line.u.len();
    let spread = (0..40u32).map(|k| (k.wrapping_mul(2_654_435_761) >> 8) as f32 / 16_777_216.0);
    let nodes = (0..n).step_by((n / 12).max(1)).chain([n - 1, n - 2]);
    let last = f32::from_bits(0x3f7f_ffff);
    spread.chain(nodes.map(|k| line.u[k])).chain([last, 1.0]).collect()
}

/// What the port makes of one function of the original, as a digest.
fn sampled(line: &TrackLine, what: &str) -> String {
    let mut d = Digest::new();
    if what == "to_u" {
        for (metres, wrap) in [(-110.0, false), (-450.0, true), (12345.0, true), (0.0001, false)] {
            d.float(line::to_u(line, metres, wrap).s());
        }
        return d.hex();
    }
    for u in lap_fractions(line) {
        match what {
            "node" => d.word(line::node(line, u) as u32),
            "centre" => d.vector(line::centre(line, u)),
            "side" => d.vector(line::side(line, u)),
            "forward" => d.vector(line::forward(line, u)),
            "racing" => d.vector(line::racing_line(line, u)),
            "across" => d.vector(line::across(line, u)),
            "at_offset" => {
                for x in [2.5, -7.25] {
                    d.vector(line::at_offset(line, u, x));
                }
            }
            "line_offset" => d.float(line::line_offset(line, u)),
            "line_plus" => {
                for (x, limited) in [(0.0, true), (3.0, true), (-10.0, true), (60.0, false), (-4.5, false)] {
                    d.vector(line::line_plus(line, u, x, limited));
                }
            }
            _ => panic!("{what}"),
        }
    }
    d.hex()
}

/// The digest of the grid: progress, line distances and pose of each car after 0x4dea40.
fn on_grid(w: &mut World, places: &[(f32, f32)]) -> String {
    let mut d = Digest::new();
    for &(start, lateral) in places {
        grid::put(w, CarId::new(0), start, lateral);
        let c = &w.cars[0];
        for x in [c.progress, c.u, c.previous_progress, c.previous_u] {
            d.float(x);
        }
        d.word(c.node as u32);
        d.float(c.line_distance);
        d.float(c.line_offset);
        for v in [c.matrix.right, c.matrix.up, c.matrix.forward, c.matrix.pos] {
            d.vector(v);
        }
    }
    d.hex()
}

/// Metres of each grid place, last car first: the plugin's grid is on tracks whose folder has FR2PORT.TXT.
fn metres(track: &str) -> [f32; 6] {
    let folder = format!(
        "{}/../../../game/3DDATA/TRACKS/{track}/FR2PORT.TXT",
        env!("CARGO_MANIFEST_DIR")
    );
    let (pitch, first) = if std::path::Path::new(&folder).exists() {
        (15.0, 20.0)
    } else {
        (20.0, 10.0)
    };
    std::array::from_fn(|i| -((5 - i) as f32 * pitch + first))
}

struct Track<'a> {
    name: &'a str,
    /// The track whose ground was loaded: another one for the two tracks that crash the original.
    ground: &'a str,
    lines: Vec<Vec<&'a str>>,
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}

/// The differences on one track.
fn check(t: &Track, w: &mut World) -> Vec<String> {
    let mut bad = Vec::new();
    let mut same = |what: &str, got: &str, want: &str| {
        if got != want {
            bad.push(format!("{} {what}: port {got}, original {want}", t.name));
        }
    };
    let geometry: std::sync::Arc<Geometry> = track::geometry(t.ground, 0);
    let line = fr3_sim::data::track_line(&file, t.name, &geometry).unwrap();
    w.line = line.clone();
    for row in &t.lines {
        let (what, values) = (row[0], &row[1..]);
        match what {
            "track" => {
                let numbers = [line.spacing, line.count, line.length, line.inverse_length]
                    .map(|x| format!("{:08x}", x.to_bits()));
                same("n", &line.n.to_string(), values[2]);
                same(
                    "spacing, n, length, 1 / length",
                    &numbers.join(" "),
                    &values[3..].join(" "),
                );
            }
            "rows" => {
                let cells = |c: &[fr3_base::mem::Cell16]| Digest::of(c.iter().flat_map(|v| [v.x, v.y, v.z]));
                let numbers = |x: &[f32]| Digest::of(x.iter().copied());
                let rows = [
                    ("points on the ground", cells(&line.points)),
                    ("sides", cells(&line.sides)),
                    ("tangents", cells(&line.tangents)),
                    ("u", numbers(&line.u)),
                    ("width", numbers(&line.width)),
                    ("racing line", numbers(&line.line)),
                    ("radius", numbers(&line.radius)),
                    ("camber", numbers(&line.camber)),
                ];
                for ((name, got), want) in rows.iter().zip(values) {
                    same(name, got, want);
                }
            }
            "grid" => {
                let got: Vec<_> = metres(t.name)
                    .iter()
                    .enumerate()
                    .map(|(i, &m)| {
                        let start = grid::start_progress(&line, m);
                        format!("{:x},{}", start.to_bits(), if i % 2 == 0 { -2.5 } else { 2.5 })
                    })
                    .collect();
                same("grid", &got.join(" "), &values.join(" "));
            }
            "put" => {
                let grid = t.lines.iter().find(|l| l[0] == "grid").unwrap();
                let places: Vec<_> = grid[1..]
                    .iter()
                    .map(|p| {
                        let (start, lateral) = p.split_once(',').unwrap();
                        (f32::from_bits(hex(start)), lateral.parse().unwrap())
                    })
                    .collect();
                same("cars on the grid", &on_grid(w, &places), values[0]);
            }
            "case" => {
                let v: Vec<u32> = values.iter().map(|s| hex(s)).collect();
                let f = |i: usize| f32::from_bits(v[i]);
                let car = CarId::new(0);
                let c = &mut w.cars[0];
                (c.progress, c.u, c.node) = (f(0), f(1), v[2] as i16);
                c.matrix.pos = vec3(f(3), f(4), f(5));
                progress::progress(w, car);
                progress::lateral(w, car);
                let c = &w.cars[0];
                let got = [c.progress, c.u, c.previous_progress, c.previous_u].map(f32::to_bits);
                let rest = [c.node as u32, c.line_distance.to_bits(), c.line_offset.to_bits()];
                let got: Vec<_> = got.iter().chain(&rest).map(|x| format!("{x:x}")).collect();
                same("progress", &got.join(" "), &values[6..].join(" "));
            }
            _ => same(what, &sampled(&line, what), values[0]),
        }
    }
    bad
}

#[test]
fn all_tracks() {
    let mut tracks: Vec<Track> = Vec::new();
    for l in include_str!("data/sim-track_tracks.txt").lines() {
        let row: Vec<_> = l.split(' ').collect();
        if row[0] == "track" {
            tracks.push(Track {
                name: row[1],
                ground: row[2],
                lines: Vec::new(),
            });
        }
        tracks.last_mut().unwrap().lines.push(row);
    }
    let world =
        World::load(&fr3_base::mem::Image::state(include_bytes!("data/japbf_racing.bin"), "start").unwrap()).unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let bad: Vec<String> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                s.spawn(|| {
                    let (mut w, mut bad) = (world.clone(), Vec::new());
                    while let Some(t) = tracks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        bad.extend(check(t, &mut w));
                    }
                    bad
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    println!("{} tracks", tracks.len());
    assert!(
        bad.is_empty(),
        "{} differences\n{}",
        bad.len(),
        bad[..bad.len().min(40)].join("\n")
    );
    assert_eq!(tracks.len(), 125);
}

/// Start progress and lateral of every car of 35 races that the running original had loaded: all modes on a track with the original grid and on one with the
/// plugin's, one and two humans, one to six cars.
#[test]
fn grids_of_all_modes() {
    for row in include_str!("data/sim-track_modes.txt").lines() {
        let f: Vec<_> = row.split(' ').collect();
        let (name, mode, humans, places) = (f[0], f[1], f[2], &f[3..]);
        let line = fr3_sim::data::track_line(&file, name, &Geometry::default()).unwrap();
        let grid = metres(name);
        for (i, place) in places.iter().enumerate() {
            let side = if i % 2 == 0 { -2.5 } else { 2.5 };
            let (metres, lateral) = match mode {
                "RACING" if humans == "2" && places.len() == 2 => (0.0, side),
                "RACING" | "RACING_BOOST" | "ELIMINATION" | "RACELINE" => (grid[6 - places.len() + i], side),
                "DUEL" | "RELAY" => (-20.0, side),
                "DRAFTING" => (0.0, 0.0),
                "OVERTAKE" | "DRIVING_SKILLS" | "SECONDS_OUT" => (0.0001, 0.0),
                "TIMEATTACK" if name == "JAPCF" => (-375.0, 0.0),
                "TIMEATTACK" => (-450.0, 0.0),
                _ => panic!("{mode}"),
            };
            let start = grid::start_progress(&line, metres).to_bits();
            assert_eq!(format!("{start:x},{lateral}"), *place, "{row}: car {i}");
        }
    }
}
