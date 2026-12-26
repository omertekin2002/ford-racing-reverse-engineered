//! Everything that moves on a track, step by step beside the original's 0x464260 and 0x464910, which ran in the emulator
//! (`scripts/reference/probes/render-world_animation.py`): steps of different length, steps of none, a camera that goes in and out of
//! the boxes that start objects, and the race made again in between (`again`, 0x461920).

mod common;

use std::path::Path;

use fr3_render::pipeline::OriginalRenderer;
use fr3_render::pipeline::world::World;

/// Words of a line as numbers; names become NaN.
fn numbers(words: &[&str]) -> Vec<f32> {
    words.iter().map(|w| w.parse().unwrap_or(f32::NAN)).collect()
}

fn set(world: &mut World, words: &[&str]) {
    let scene = world.scene().set.clone();
    let texture = |name: &str| scene.textures.iter().position(|t| t.name == name).unwrap();
    let n = numbers(words);
    let index = |i: usize| n[i] as usize;
    let state = &mut world.animations;
    match words[0] {
        "motion" => state.motions[index(1)].as_mut().unwrap().1 = n[2],
        "texture" => {
            let frame = state
                .frames
                .iter_mut()
                .find(|f| f.texture == texture(words[1]))
                .unwrap();
            (frame.timer, frame.index, frame.shown) = (n[2], index(3), texture(words[4]));
        }
        "mover" => {
            let mover = &mut state.movers[index(1)];
            (mover.time, mover.skeleton[0]) = (n[2], n[3]);
            (mover.playing, mover.inside) = (n[4] != 0.0, n[5] != 0.0);
        }
        "skeleton" => state.skeletons[index(1)].1 = n[2],
        other => panic!("{other}"),
    }
}

/// The same item of the port, in numbers.
fn get(world: &World, words: &[&str]) -> Vec<f32> {
    let scene = world.scene();
    let texture = |name: &str| scene.set.textures.iter().position(|t| t.name == name).unwrap();
    let index = words[1].parse::<usize>().unwrap_or(0);
    let state = &world.animations;
    match words[0] {
        "motion" => {
            let [u, v] = scene.transforms[index];
            vec![u[0], u[1], u[2], v[0], v[1], v[2]]
        }
        "texture" => vec![f32::from(u8::from(
            scene.textures[texture(words[1])] == texture(words[2]),
        ))],
        "mover" => {
            let mover = &state.movers[index];
            vec![mover.time, mover.skeleton[0], f32::from(u8::from(mover.visible()))]
        }
        "pose" => {
            let rows = state.movers[index].object.matrix.0;
            rows.iter().flat_map(|row| row[..3].to_vec()).collect()
        }
        "skeleton" => vec![state.skeletons[index].1],
        other => panic!("{other}"),
    }
}

fn compare(renderer: &mut OriginalRenderer, path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut differences = Vec::new();
    let mut step = 0;
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "track" => renderer.load_race(words[1], 1, &[]).unwrap(),
            "start" => set(renderer.world_mut().unwrap(), &words[1..]),
            "step" => {
                let n = numbers(&words[1..]);
                renderer.world_mut().unwrap().animate(n[0], [n[1], n[2], n[3]]);
                step += 1;
            }
            "again" => renderer.restart_race(&[]).unwrap(),
            kind => {
                let mine = get(renderer.world_mut().unwrap(), &words);
                let original = if kind == "texture" {
                    vec![1.0]
                } else {
                    numbers(&words[2..])
                };
                if mine != original {
                    differences.push(format!("step {step}: {line}: {mine:?}"));
                }
            }
        }
    }
    assert!(step > 0);
    differences
}

#[test]
fn everything_moves_as_in_the_original() {
    let Some(mut renderer) = common::renderer() else { return };
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut failed = false;
    for entry in std::fs::read_dir(data).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if name.starts_with("render-world-animation_") {
            let differences = compare(&mut renderer, &path);
            println!("{name}: {} differences", differences.len());
            differences.iter().take(20).for_each(|d| println!("  {d}"));
            failed |= !differences.is_empty();
        }
    }
    assert!(!failed);
}

/// What is remembered of an item from frame to frame, in the numbers of [`set`].
fn remembered(world: &World, words: &[&str]) -> Vec<String> {
    let set = &world.scene().set;
    let index = words[1].parse::<usize>().unwrap_or(0);
    let state = &world.animations;
    let numbers = match words[0] {
        "motion" => vec![state.motions[index].unwrap().1],
        "texture" => {
            let frame = state
                .frames
                .iter()
                .find(|f| set.textures[f.texture].name == words[1])
                .unwrap();
            let shown = set.textures[frame.shown].name.clone();
            return vec![format!("{:?}", frame.timer), format!("{:?}", frame.index as f32), shown];
        }
        "mover" => {
            let m = &state.movers[index];
            let flags = [m.playing, m.inside].map(|x| f32::from(u8::from(x)));
            vec![m.time, m.skeleton[0], flags[0], flags[1]]
        }
        "skeleton" => vec![state.skeletons[index].1],
        other => panic!("{other}"),
    };
    numbers.iter().map(|n| format!("{n:?}")).collect()
}

/// RESTART in the running game (`scripts/reference/probes/render-world_again.py`): the trains and boats of a track, its water and its skeletons go on in the new race
/// from where they were in the old one. Only the frame textures count their time anew. The data have a step on either side of the restart.
#[test]
fn a_race_made_again_goes_on_where_the_track_was() {
    let Some(mut renderer) = common::renderer() else { return };
    let text = include_str!("data/render-world-again.txt");
    let mut items = 0;
    for part in text.split("track ").skip(1) {
        let mut lines = part.lines();
        let track = lines.next().unwrap();
        let (before, after): (Vec<&str>, Vec<&str>) = lines.partition(|l| l.starts_with("before "));
        renderer.load_race(track, 1, &[]).unwrap();
        for line in &before {
            let words: Vec<&str> = line.split(' ').skip(1).collect();
            set(renderer.world_mut().unwrap(), &words);
        }
        let step = |renderer: &mut OriginalRenderer| renderer.world_mut().unwrap().animate(0.016_599_998, [0.0; 3]);
        step(&mut renderer);
        renderer.restart_race(&[]).unwrap();
        step(&mut renderer);
        for line in after {
            let words: Vec<&str> = line.split(' ').skip(1).collect();
            let number = |w: &&str| w.parse::<f32>().map_or((*w).to_owned(), |n| format!("{n:?}"));
            let want: Vec<String> = words[2..].iter().map(number).collect();
            assert_eq!(
                remembered(renderer.world_mut().unwrap(), &words),
                want,
                "{track}: {line}"
            );
            items += 1;
        }
    }
    assert!(items > 5);
}
