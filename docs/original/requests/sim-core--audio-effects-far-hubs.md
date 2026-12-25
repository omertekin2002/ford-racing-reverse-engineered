**Already done in the working tree, please commit it with your next commit** (your own changes are in the same files): the tyre sounds use the *last* node of each hub, `race_sound` used the first one
(0x495381; F150 rear: 15 cm apart). `CarModel::far_hubs` (`data.rs`, filled in `effects/files.rs`), `Car::far_hubs` (`world/car.rs`, behind the `;`: an image does not hold it; set in `effects/mod.rs::create_car`), `far_hub` in `sound.rs`.

With it `race_sound` has the bits of the original for cars and listeners in every pass of six races (`fr3-audio/tests/audio-effects_race.rs`), so `sim-core--audio-effects-race-sound.md` is settled too.
Whoever makes the drawing or gameflow: `RaceSound::animated` is still empty and must be filled with the translations of the animated track objects.
