//! The port's tables as the lines of `scripts/reference/probes/formats-content_dump.py`, and its memory images.

use fr3_base::mem::{Field, Id, Kind, Loader, Original, differences};
use fr3_formats::data::names::LOCATIONS;
use fr3_formats::data::{Error, Files, cameras, races, rules, sounds, tracks};
use fr3_vfs::{DirVfs, Vfs};
use std::sync::LazyLock;

pub static GAME: LazyLock<DirVfs> =
    LazyLock::new(|| DirVfs::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game")).expect("the game's files"));

/// A shipped file.
pub fn files(path: &str) -> Option<Vec<u8>> {
    GAME.read_unpacked(path).ok()
}

/// Lists that keep the order of the file: cars, tracks, rules, competitions. So do the eleven of TUNING.
const IN_FILE_ORDER: [u32; 4] = [0x594c90, 0x59522c, 0x594ce4, 0x594cb4];

/// Addresses of the records of a database list (0x42ed50) in file order. Most loaders put new records first. (The numbers in
/// the nodes are no help: the loader of the tyres counts something else in the same variable.)
pub fn records(m: &Loader, list: u32) -> Vec<u32> {
    let mut v = Vec::new();
    let mut node = m.ptr(m.ptr(list).unwrap() + 0x10).unwrap();
    while node != 0 {
        v.push(node + 0x20);
        node = m.ptr(node + 0x10).unwrap();
    }
    if !IN_FILE_ORDER.contains(&list) && !(0x595234..=0x59525c).contains(&list) {
        v.reverse();
    }
    v
}

/// Makes the records of a list known to the loader, for links to them.
pub fn register<K: Kind>(m: &mut Loader, list: u32) {
    for (i, at) in records(m, list).into_iter().enumerate() {
        m.register(at, Id::<K>::new(i));
    }
}

/// The differences of a table from the original's list.
pub fn unlike<T: Original + Clone>(m: &Loader, list: u32, port: &[T]) -> Vec<String> {
    let original: Vec<T> = records(m, list).into_iter().map(|at| m.get(at).unwrap()).collect();
    differences(&port.to_vec(), &original)
}

/// Numbers as the lines have them.
pub fn hex(v: &[f32]) -> String {
    v.iter()
        .map(|x| format!("{:08x}", x.to_bits()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A point as the lines have it.
pub fn xyz(v: fr3_base::Vec3) -> String {
    hex(&[v.x, v.y, v.z])
}

/// A race file with everything it says, or what a token, gate or cone file adds.
pub fn races(files: Files, file: &str) -> Result<Vec<String>, Error> {
    let mut race = races::Race::default();
    race.add(files, file)?;
    let mut l = Vec::new();
    if !race.track.is_empty() {
        l.push(format!("track {}", race.track));
    }
    for (name, v) in [
        ("mode", race.mode),
        ("difficulty", race.difficulty),
        ("laps", race.laps),
    ] {
        if v != 0 {
            l.push(format!("{name} {v}"));
        }
    }
    for p in &race.participants {
        l.push(format!(
            "car {} {} {} {}",
            p.car,
            p.control,
            p.player.unwrap_or(-1),
            p.team
        ));
    }
    l.extend(
        race.bonuses
            .iter()
            .map(|b| format!("bonus {} {}", b.kind, hex(&[b.u, b.offset]))),
    );
    l.extend(
        race.cones
            .iter()
            .map(|c| format!("cone {} {}", xyz(c.position), hex(&[c.u]))),
    );
    l.extend(
        race.triggers
            .iter()
            .map(|t| format!("trigger {} {}", t.kind, hex(&[t.u, t.offset, t.radius]))),
    );
    Ok(l)
}

/// The configuration of a track.
pub fn configuration(files: Files, track: &str) -> Result<Vec<String>, Error> {
    let c = tracks::config(files, track);
    let [red, green, blue, share] = c.fog;
    let fog = u32::from_be_bytes([share, red, green, blue]);
    let [from, to] = tracks::FOG_RANGE;
    let values = [from, to, c.headlights, c.wetness, c.heat_haze, c.snow, c.sun_flare];
    Ok(vec![format!("{} {fog:08x}", hex(&values))])
}

/// A racing line, without heights.
pub fn line(files: Files, track: &str) -> Result<Vec<String>, Error> {
    let t = tracks::line(files, track)?;
    let head = [
        t.spacing,
        t.count,
        t.length,
        t.inverse_length,
        t.pit_length,
        t.pit_speed_limit,
        t.garage_length,
        t.pit_start,
        t.pit_end,
        t.ai_query,
        0.0,
    ];
    let mid = [
        t.garage_stop,
        t.speed_limit_zone,
        t.garage_start,
        t.garage_end,
        t.garage_width,
        t.edge_modifier,
        t.flying_lap_start,
    ];
    let mut l = vec![format!(
        "{} {} {} {} {} {} {} {}",
        xyz(t.pit_sphere),
        hex(&head),
        hex(&mid),
        hex(&[t.pit_sphere_radius]),
        t.n,
        t.pit.len(),
        t.garage.len(),
        t.direction
    )];
    for k in 0..t.points.len() {
        l.push(format!(
            "{} {} {} {}",
            hex(&[t.points[k].x, t.points[k].z]),
            xyz(t.sides[k].0),
            xyz(t.tangents[k].0),
            hex(&[t.u[k], t.width[k], t.line[k], t.radius[k]])
        ));
    }
    l.extend(t.pit.iter().chain(&t.garage).map(|p| hex(&[p.x, p.z])));
    Ok(l)
}

/// One of the three sound files of a track, `SOUND/<location>/<track>/<kind>`.
pub fn ambience(files: Files, file: &str) -> Result<Vec<String>, Error> {
    let [_, location, track, kind] = file.split('/').collect::<Vec<_>>()[..] else {
        panic!("{file}");
    };
    let location = LOCATIONS.iter().position(|l| *l == location).unwrap();
    let track = tracks::Track {
        name: track.to_string(),
        location: location as i32,
        ..Field::zero()
    };
    let a = sounds::Ambience::load(files, &track)?;
    Ok(match kind {
        "STATIC" => (a.sounds.iter())
            .map(|s| {
                let values = hex(&[s.progress, s.volume, s.min_distance, s.max_distance]);
                let (play, laps) = (s.play_type, s.laps);
                format!(
                    "static {} {} {} {values} {:08x} {play:08x} {laps:08x}",
                    s.sample,
                    s.index,
                    xyz(s.position),
                    s.looped
                )
            })
            .collect(),
        "ANIMATED" => (a.animated.iter())
            .map(|s| {
                let values = hex(&[s.volume, s.min_distance, s.max_distance]);
                format!("animated {} {} {values} {:08x}", s.sample, s.object, s.object)
            })
            .collect(),
        _ => (a.reverb.iter())
            .map(|z| format!("reverb {} {}", xyz(z.centre), hex(&[z.radius])))
            .collect(),
    })
}

/// CAMERAS or CA_VPORT.
pub fn camera_file(files: Files, file: &str) -> Result<Vec<String>, Error> {
    use cameras::{CameraSpecific, MountingSpecific};
    let or = |x: Option<String>, n: usize| x.unwrap_or_else(|| vec!["-"; n].join(" "));
    let int = |x: i32| format!("{x:08x}");
    let mut l = Vec::new();
    if file == "CA_VPORT" {
        for set in &cameras::viewports(files)?[1..] {
            for shape in set {
                for (players, views) in shape.iter().enumerate() {
                    l.extend(
                        views[..=players]
                            .iter()
                            .map(|v| format!("{} {}", hex(&v.shape), hex(&v.edges))),
                    );
                }
            }
        }
        return Ok(l);
    }
    for c in cameras::cameras(files)? {
        l.push(format!(
            "camera {} {} {} {} {} {} {} {} {} {} {} {}",
            int(c.kind),
            int(c.group),
            c.name,
            int(c.level),
            or(c.fov.map(|x| hex(&[x])), 1),
            or(c.base_on_change.map(int), 1),
            or(c.specific_on_change.map(int), 1),
            or(c.offset.map(xyz), 3),
            or(c.secondary.map(int), 1),
            or(c.subject_visible.map(int), 1),
            or(c.time.map(|x| hex(&[x])), 1),
            or(c.viewport.map(|x| hex(&x)), 4),
        ));
        let mut blocks = ["-".to_string(), "- - - -".to_string()];
        match c.specific {
            CameraSpecific::None => {}
            CameraSpecific::Intro(x) => blocks[0] = hex(&[x]),
            CameraSpecific::LookAhead([a, b]) => blocks[1] = format!("- {} - {}", hex(&[a]), hex(&[b])),
        }
        l.push(format!("type {} {}", blocks[0], blocks[1]));
        for s in [c.shake, c.mounting_shake].into_iter().flatten() {
            l.push(format!("shake {} {}", u8::from(s.on), hex(&s.values)));
        }
        l.push(format!("mounting {}", or(c.mounting_offset.map(xyz), 3)));
        l.extend(
            c.subject_scales
                .iter()
                .map(|(n, x)| format!("scale {n} {}", hex(&[*x]))),
        );
        match c.mounting {
            MountingSpecific::None => {}
            MountingSpecific::Bonnet {
                binding,
                flags: [a, b, c],
            } => {
                l.push(format!("block a8 {} {} {} {}", int(binding), int(a), int(b), int(c)));
            }
            MountingSpecific::Chase([a, b, c, d, e]) => {
                l.push(format!("block ac - {} - {}", hex(&[c, d]), hex(&[b, e, a])))
            }
            MountingSpecific::Intro(x) => l.push(format!("block b0 {}", hex(&[x]))),
            MountingSpecific::LookAhead([a, b, c]) => l.push(format!("block b4 - - {}", hex(&[a, c, b]))),
            MountingSpecific::ReverseChase([a, b]) => l.push(format!("block c4 {}", hex(&[b, a]))),
        }
    }
    Ok(l)
}

/// REWARD.DAT.
pub fn goals(files: Files, _: &str) -> Result<Vec<String>, Error> {
    use rules::Target;
    let show = |t: &Target| match t {
        Target::Current => "current".to_string(),
        Target::Name(n) => n.clone(),
        Target::Number(n) => n.to_string(),
    };
    let mut l = Vec::new();
    for o in rules::objectives(files)? {
        l.push(format!("objective {}", o.name));
        for g in &o.goals {
            let target = g.target.as_ref().map(show);
            // Where the original keeps them: value, second, and whether CHALLENGE_POSITION means the current one.
            let [a, b, c] = match (g.kind, target) {
                (2, t) => {
                    let t = if t.as_deref() == Some("current") {
                        "current"
                    } else {
                        "1"
                    };
                    [g.value.to_string(), g.second.to_string(), t.to_string()]
                }
                (3, Some(t)) => [t, "0".into(), "0".into()],
                (_, Some(t)) => [g.value.to_string(), t, "0".into()],
                (_, None) => [g.value.to_string(), g.second.to_string(), "0".into()],
            };
            l.push(format!("goal {} {a} {b} {c}", g.kind));
            for (i, block) in g.rewards.iter().enumerate() {
                l.extend(
                    block
                        .iter()
                        .map(|r| format!("reward {} {} block {i}", r.kind, show(&r.target))),
                );
            }
        }
    }
    Ok(l)
}
