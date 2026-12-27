//! The cells of a track with their radii and the lines that hide things, as the running original has them after loading (`scripts/reference/probes/render-world_grid.py`),
//! bit for bit. With `RENDER_WORLD_GRIDS=DIR` all files `grid_*.txt` of a directory are compared.

mod common;

use std::path::{Path, PathBuf};

#[test]
fn cells_and_walls() {
    let Some(mut renderer) = common::renderer() else { return };
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let dir = std::env::var_os("RENDER_WORLD_GRIDS").map_or(data, PathBuf::from);
    let mut files = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.starts_with("grid_") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let track = text.lines().next().unwrap().strip_prefix("track ").unwrap();
        renderer.load_race(track, 1, &[]).unwrap();
        let grid = renderer.world_mut().unwrap().grid();
        let hex = |x: f32| format!("{:08x}", (x + 0.0).to_bits());
        let mut mine = vec![
            format!("track {track}"),
            format!(
                "grid {} {} {} {} {}",
                grid.count[0],
                grid.count[1],
                hex(grid.size),
                hex(grid.origin[0]),
                hex(grid.origin[1])
            ),
        ];
        for ([column, row], cell) in grid.cells() {
            let movable = cell.sector.is_none() && cell.objects.is_empty() && cell.lamps.is_empty();
            if !movable {
                let ([a, b], sector, wall) = (cell.radii, cell.sector.is_some(), cell.touches_wall);
                mine.push(format!(
                    "cell {column} {row} {} {} {} {}",
                    u8::from(sector),
                    hex(a),
                    hex(b),
                    u8::from(wall)
                ));
            }
        }
        for wall in &grid.walls {
            let [[ax, az], [bx, bz]] = wall.ends;
            let [x, y, z] = wall.normal;
            let numbers = [ax, 0.0, az, bx, 0.0, bz, x, y, z, wall.offset].map(hex);
            mine.push(format!("wall {}", numbers.join(" ")));
        }
        let theirs: Vec<String> = text.lines().map(|l| l.replace("80000000", "00000000")).collect();
        let wrong: Vec<_> = theirs.iter().zip(&mine).filter(|(a, b)| a != b).collect();
        println!("{name}: {} lines, {} differ", theirs.len(), wrong.len());
        assert!(
            wrong.is_empty() && theirs.len() == mine.len(),
            "{name}: {} {} {wrong:#?}",
            theirs.len(),
            mine.len()
        );
        files += 1;
    }
    assert!(files > 0);
}
