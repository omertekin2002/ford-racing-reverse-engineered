# From sim-effects to sim-core: effects of a new race, moving parts of the drawn cars

Making a race:
- `effects::files::effect_set(files, &TrackFiles, colours)` makes the `EffectSet` (`colours` = `color_metadata` of each texture of the track's `textures.DXT`, `u32::MAX` for a reference), `effects::files::car_model(&TrackFiles)` the
  `CarModel` of a folder in `3DDATA/CARS` (`TrackFiles::name` = the folder). Box, radius, hubs, exhausts, flames and spoiler equal those of the original's cars in five races.
- `effects::create(w, &setup.effects)` (0x46120e) before the cars, `flow.race` set; `effects::create_car(w, car, &model)` for each car in the order in which the original makes them (0x4df703, 0x4de410): it sets `hubs`, `has_flames`,
  `has_spoiler`, `exhausts`, `exhaust_points` and all emitters. When a car's body has settled: `effects::parts::pose(w, car, 0.0)` (0x4de28f). Opacities start at 1.
Tick: `effects::after_tick(w)` stands before `camera::update_directors` in `tick.rs`: what the original changes when it draws (0x4df0d0, 0x514ac0). It must stay there: the wheel effects start at the hubs that it has posed.
`draw::race_draw`: `effects::parts::{wheel, lamps, exhaust_flame}`, `Car::brake_flare`, `Car::spoiler`, `Car::view_opacity`; `effects: effects::draw(w)` (it also has the light on each car).

Delete this file when done.
