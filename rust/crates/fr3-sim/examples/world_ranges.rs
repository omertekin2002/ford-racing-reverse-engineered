//! Prints the memory ranges that [`World::load`] reads from a snapshot directory of the reference harness, one
//! `address length` (hex) per line. `scripts/reference/world_dump.py` runs it and writes the image files of the tests.

use fr3_base::mem::{Image, Loader};
use fr3_sim::World;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args().nth(1).ok_or("usage: world_ranges SNAPSHOT_DIR")?;
    let image = Image::from_snapshot_dir(dir.as_ref())?;
    let mut m = Loader::remembering(&image);
    let world = World::load_from(&mut m)?;
    eprintln!(
        "mode {}, {} cars, {} props, {} cameras",
        world.mode(),
        world.cars.len(),
        world.props.len(),
        world.cameras.len()
    );
    for (at, len) in m.touched() {
        println!("{at:x} {len:x}");
    }
    Ok(())
}
