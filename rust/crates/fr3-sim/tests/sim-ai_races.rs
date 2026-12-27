//! Races that the port runs alone, against the same races in the original's own tick: cars, engines, drivers, bodies and the rules after many
//! seconds. Made by `scripts/reference/probes/sim-ai_vectors.py loop`; other files can be named in `SIM_AI_RACES`, separated by colons.

use fr3_base::mem::{Field, Image, differences};
use fr3_formats::data::tracks;
use fr3_sim::World;
use fr3_sim::tick::game_tick;
use fr3_sim::world::car::control;
use fr3_sim::world::model::input;

mod track;

const RACES: [(&str, &[u8]); 7] = [
    // six cars thrown beside the road, against the walls and backwards: reverse and spin turns
    ("recovery", include_bytes!("data/sim-ai_races_recovery.bin")),
    // the human crosses the finish line and his car goes on under the AI
    ("finish", include_bytes!("data/sim-ai_races_finish.bin")),
    ("boost", include_bytes!("data/sim-ai_races_boost.bin")),
    ("overtake", include_bytes!("data/sim-ai_races_overtake.bin")),
    ("relay", include_bytes!("data/sim-ai_races_relay.bin")),
    ("raceline", include_bytes!("data/sim-ai_races_raceline.bin")),
    // two humans on one screen and two rivals
    ("split", include_bytes!("data/sim-ai_races_split.bin")),
];

/// What the comparison leaves out: other tests have it, and it does not act on the cars.
const LEFT_OUT: [&str; 11] = [
    // these worlds have no camera records; cars are seen, and lamps shine, while a camera draws them
    "cameras[",
    "mountings[",
    ".visible",
    ".camera_opacity",
    ".brake_flare",
    // moving parts and particles are made for the picture, which the offline original does not draw
    ".hubs[",
    ".wheel_spin[",
    ".wheel_effects[",
    "effects.",
    "rng.particles",
    "rng.engine",
];

/// A world of an image with the walls and the ground of its track.
fn load(image: &Image) -> World {
    let mut w = World::load(image).unwrap();
    let name = w.flow.race.track.clone();
    let tracks = tracks::tracks(&track::file).unwrap();
    let surface = tracks.iter().find(|t| t.name == name).unwrap().surface;
    let geometry = track::geometry(&name, surface as u8);
    track::attach(&mut w, &geometry);
    geometry.recall(&mut w.camera_ground);
    w
}

/// Runs a race; a human holds the throttle. Returns the number of differences.
fn race(name: &str, file: &[u8]) -> usize {
    let states = Image::parse(file).unwrap();
    let mut w = load(&states[0].1);
    let mut tick = 0;
    let mut wrong = 0;
    for (at, image) in &states[1..] {
        while tick < at.parse().unwrap() {
            for car in w.car_ids() {
                if w.cars[car.i()].control == control::PLAYER_ACTIVE {
                    w.models[car.i()].input |= input::ACCELERATE;
                    w.models[car.i()].accelerate_target = 1.0;
                }
            }
            game_tick(&mut w);
            tick += 1;
        }
        // an image has nothing of a fader that has ended, the port keeps its last values
        for f in w.faders.iter_mut().filter(|f| f.active == 0) {
            *f = Field::zero();
        }
        let mut found = differences(&w, &World::load(image).unwrap());
        found.retain(|d| !LEFT_OUT.iter().any(|x| d.contains(x)));
        println!("{name}, tick {at}: {} differences", found.len());
        for d in found.iter().take(25) {
            println!("    {d}");
        }
        wrong += found.len();
    }
    wrong
}

#[test]
fn races_have_the_bits_of_the_original() {
    let wrong: usize = if let Ok(paths) = std::env::var("SIM_AI_RACES") {
        paths.split(':').map(|p| race(p, &std::fs::read(p).unwrap())).sum()
    } else {
        // two at a time
        let half = |odd| {
            let races = RACES.iter().skip(odd).step_by(2);
            races.map(|(name, file)| race(name, file)).sum::<usize>()
        };
        std::thread::scope(|s| {
            let other = s.spawn(|| half(1));
            half(0) + other.join().unwrap()
        })
    };
    assert_eq!(wrong, 0);
}
