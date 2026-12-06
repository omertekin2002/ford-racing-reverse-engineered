//! The front end driven by a pointer, as the window hands it clicks: the car page's turntable steps the car back and
//! on with a click on its left or right half. Skipped without `game/`, except under CI.

use std::path::Path;

use fr3_play::menu::{available_cars, available_tracks};
use fr3_play::session::Tables;
use fr3_play::ui::FrontEnd;
use fr3_play::ui::menu::State;
use fr3_vfs::DirVfs;
use winit::keyboard::KeyCode;

fn car(ui: &FrontEnd) -> Option<String> {
    ui.menu.turntable_car().map(|(car, _)| car.id.clone())
}

fn frames(ui: &mut FrontEnd, n: usize) {
    for _ in 0..n {
        ui.update(1.0 / 60.0);
    }
}

#[test]
fn clicks_on_the_turntable_step_the_car() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the menu test needs game/ in CI");
        eprintln!("skipping: no game/");
        return;
    }
    let vfs = DirVfs::open(game).unwrap();
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    let mut ui = FrontEnd::new(&vfs, &tables, &cars, &tracks, "ENGAF").unwrap();
    frames(&mut ui, 30);
    // A click anywhere leaves the title, like a key.
    ui.click(0.5, 0.5);
    frames(&mut ui, 30);
    assert_eq!(ui.state(), State::MainMenu);
    for key in [KeyCode::ArrowDown, KeyCode::Enter, KeyCode::Enter, KeyCode::Enter] {
        ui.key(key);
        frames(&mut ui, 30);
    }
    assert_eq!(ui.state(), State::CarSelect);
    let first = car(&ui).expect("the car page shows a turntable car");
    ui.click(0.9, 0.4);
    frames(&mut ui, 5);
    let second = car(&ui).unwrap();
    assert_ne!(first, second, "a click on the right half steps the car on");
    ui.click(0.5, 0.4);
    frames(&mut ui, 5);
    assert_eq!(car(&ui).unwrap(), first, "a click on the left half steps it back");
    // Outside the turntable nothing steps.
    ui.click(0.9, 0.9);
    frames(&mut ui, 5);
    assert_eq!(car(&ui).unwrap(), first);
}
