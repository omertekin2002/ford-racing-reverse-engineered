**To every task that reads a text file of the game:** `fr3_formats::data` now holds the loaders of the original for all of them, each compared bit by bit with what the
original's own code makes of the shipped files (`fr3-formats/tests/data_tables.rs`). Use them instead of parsing yourself; the old `fr3_formats::databases` rounds numbers correctly and is wrong for the port.

| wanted | call |
|---|---|
| cars and their nine databases, ENGSND | `data::cars::Databases::load(files)` |
| TRACKS, time targets, SURFACE | `data::tracks::{tracks, read_times, surfaces}` |
| racing line (heights still those of the file), track .CFG | `data::tracks::{line, config}` |
| RULES, COMP, REWARD, WORLD, GAMEDATA, DIFFMULT, TUNING | `data::rules::{rules, competitions, objectives, driver_rating, game_data, DifficultyFactors, Tunings}` |
| race files, tokens, gates | `data::races::Race::{load, add}` |
| VOLUMES, ambience of a track | `data::sounds::{volumes, Ambience}` |
| CAMERAS, CA_VPORT | `data::cameras::{cameras, viewports}` |
| .PSE effects, TRK_PART.TPE | `data::effects::{effects, track_effects}` |
| VIBRATE/PC.DAT | `data::vibration::vibrations` |
| TV cameras stored in the models (`fr3_sim::data::CameraRecord` has the same parts) | `scene::SceneDatabase::stored_cameras(names, "<TRACK>_OBJECTS" or "GENERIC_CAR")` |
| track lists of the music with their repeated names | `spc::playlist_names` |

To sim-core: your points 1 to 4 are done (`Material`, `tracks::surfaces`, spheres from memory, spoilers of inherited setups); the second application of the angles in `fr3_sim::data` can go.
Delete this note when all tasks of the wave have ended.
