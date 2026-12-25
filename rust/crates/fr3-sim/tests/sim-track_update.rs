//! The whole car update (0x4dfe50) with everything that it calls, for all cars of running races in many states: every bit of the world after it
//! (`scripts/reference/probes/sim-track_update.py`). More files can be given in `SIM_TRACK_UPDATES`, separated by commas.

mod track;

use fr3_base::mem::{Image, differences};
use fr3_formats::data::tracks;
use fr3_sim::World;
use fr3_sim::data::EffectSet;
use fr3_sim::effects::{self, light};
use fr3_sim::track::ground::Geometry;
use fr3_sim::track::progress;
use std::sync::Arc;

struct Track {
    geometry: Arc<Geometry>,
    set: EffectSet,
}

impl Track {
    fn new(name: &str) -> Self {
        let tracks = tracks::tracks(&track::file).unwrap();
        let surface = tracks.iter().find(|t| t.name == name).unwrap().surface;
        let set = track::with_files(name, |files| {
            effects::files::effect_set(&track::file, files, track::texture_colours(name)).unwrap()
        });
        Self {
            geometry: track::geometry(name, surface as u8),
            set,
        }
    }

    /// The world of an image with what comes from files.
    fn world(&self, image: &Image) -> World {
        let mut w = World::load(image).unwrap();
        track::attach(&mut w, &self.geometry);
        for wheel in w
            .cars
            .iter_mut()
            .flat_map(|c| c.wheel_effects.iter_mut().flat_map(|w| w.iter_mut()))
        {
            self.geometry.recall(&mut wheel.ground);
        }
        w.effects.light_areas = self.set.light_areas.clone();
        w.effects.texture_colours = self.set.texture_colours.clone();
        light::attach(&mut w.effects);
        w
    }
}

fn check(file: &[u8]) {
    let (mut t, mut port, mut episodes, mut bad) = (None, None, 0, Vec::new());
    Image::each(file, |state, image| {
        let t = t.get_or_insert_with(|| Track::new(&World::load(&image).unwrap().flow.race.track));
        let mut w = t.world(&image);
        if state.ends_with("before") {
            progress::update_cars(&mut w);
            port = Some(w);
            return;
        }
        episodes += 1;
        let d = differences(&port.take().unwrap(), &w);
        if !d.is_empty() {
            let shown = d[..d.len().min(20)].join("\n   ");
            bad.push(format!("{state}: {} values differ\n   {shown}", d.len()));
        }
    })
    .unwrap();
    println!("{episodes} updates");
    assert!(episodes > 0);
    assert!(
        bad.is_empty(),
        "{} of {episodes}\n{}",
        bad.len(),
        bad[..bad.len().min(4)].join("\n")
    );
}

macro_rules! races {
    ($($mode:ident)*) => {$(
        #[test]
        fn $mode() {
            check(include_bytes!(concat!("data/sim-track_update_", stringify!($mode), ".bin")));
        }
    )*};
}
races! { boost raceline split elimination skills relay }

#[test]
fn files_given_by_hand() {
    for path in std::env::var("SIM_TRACK_UPDATES").iter().flat_map(|l| l.split(',')) {
        println!("{path}");
        check(&std::fs::read(path).unwrap());
    }
}
