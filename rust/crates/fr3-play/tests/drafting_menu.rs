//! DRAFTING in the front end: CMODE offers it (BUTTON6, MODEICON\CATCH.PSD and its texts), ROPT fixes its OPPONENTS at
//! 5 and greys out its LAPS ("-"), and RCRES reads YOU WIN / YOU LOSE with the rivals drafted and, on a win, the time
//! left. Skipped without `game/`, except under CI.

use std::path::Path;

use fr3_physics::race::RaceMode;
use fr3_play::menu::{available_cars, available_tracks};
use fr3_play::session::Tables;
use fr3_play::ui::FrontEnd;
use fr3_play::ui::menu::{Command, DraftingResult, State, TimedResult};
use fr3_vfs::DirVfs;
use winit::keyboard::KeyCode;

fn game() -> Option<DirVfs> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the menu test needs game/ in CI");
        eprintln!("skipping: no game/");
        return None;
    }
    Some(DirVfs::open(game).unwrap())
}

fn frames(ui: &mut FrontEnd, n: usize) {
    for _ in 0..n {
        ui.update(1.0 / 60.0);
    }
}

fn item(ui: &FrontEnd, id: &str) -> Option<fr3_play::ui::runtime::DrawItem> {
    ui.menu
        .draw_items(&ui.assets)
        .into_iter()
        .find(|item| item.id.eq_ignore_ascii_case(id) && item.list_row.is_none())
}

fn text(ui: &FrontEnd, id: &str) -> Option<String> {
    item(ui, id).and_then(|item| item.text)
}

#[test]
fn cmode_offers_drafting_and_ropt_fixes_its_field() {
    let Some(vfs) = game() else { return };
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    let mut ui = FrontEnd::new(&vfs, &tables, &cars, &tracks, "ENGAF").unwrap();
    frames(&mut ui, 30);
    ui.click(0.5, 0.5);
    frames(&mut ui, 30);
    assert_eq!(ui.state(), State::MainMenu);
    // SINGLE PLAYER, then on to CMODE.
    ui.key(KeyCode::ArrowDown);
    frames(&mut ui, 30);
    for _ in 0..3 {
        if ui.state() == State::ModeSelect {
            break;
        }
        ui.key(KeyCode::Enter);
        frames(&mut ui, 30);
    }
    assert_eq!(ui.state(), State::ModeSelect);
    // BUTTON6 is DRAFTING's catch icon; no seventh button shows.
    let button = item(&ui, "BUTTON6").expect("CMODE shows BUTTON6");
    let icon = button.texture.as_ref().map(|t| t.entry_name.clone());
    assert_eq!(icon.as_deref(), Some("catch"));
    assert!(item(&ui, "BUTTON7").is_none());
    // Pointing at it names the mode and describes it.
    let r = button.rect;
    ui.pointer(r.x + r.width / 2.0, r.y + r.height / 2.0);
    frames(&mut ui, 5);
    let name = |key: &str| ui.assets.lookup(key).map(str::to_owned);
    assert_eq!(text(&ui, "MODENAME"), name("TXT_GAME_MODE_DRAFTING"));
    assert_eq!(text(&ui, "MODEDESC"), name("TXT_GAME_MODE_DRAFTING_RACE_DES"));
    assert!(text(&ui, "MODENAME").is_some());
    // Pick it, take the car and the track, and ROPT shows 5 opponents and no laps, neither of them editable.
    ui.click(r.x + r.width / 2.0, r.y + r.height / 2.0);
    frames(&mut ui, 30);
    for _ in 0..6 {
        if ui.state() == State::RaceOptions {
            break;
        }
        ui.key(KeyCode::Enter);
        frames(&mut ui, 30);
    }
    assert_eq!(ui.state(), State::RaceOptions, "ROPT after the car and track pages");
    assert_eq!(text(&ui, "LAPSNUMBER").as_deref(), Some("-"));
    assert_eq!(text(&ui, "OPPSNUMBER").as_deref(), Some("5"));
    assert!(!item(&ui, "LAPS").unwrap().enabled);
    assert!(!item(&ui, "OPPS").unwrap().enabled);
    // Starting it launches DRAFTING.
    for _ in 0..6 {
        if item(&ui, "RACE").is_some_and(|race| race.highlighted) {
            break;
        }
        ui.key(KeyCode::ArrowDown);
        frames(&mut ui, 10);
    }
    assert!(item(&ui, "RACE").unwrap().highlighted, "RACE takes the focus");
    ui.key(KeyCode::Enter);
    let mut launched = None;
    for _ in 0..30 {
        for command in ui.update(1.0 / 60.0) {
            if let Command::Launch(launch) = command {
                launched = Some(launch);
            }
        }
    }
    let launch = launched.expect("RACE launches the race");
    assert_eq!(launch.options.mode, RaceMode::Drafting);
    assert_eq!(launch.options.opponents, 5);
}

#[test]
fn rcres_reads_the_drafting_result() {
    let Some(vfs) = game() else { return };
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    let ui = FrontEnd::new(&vfs, &tables, &cars, &tracks, "ENGAF").unwrap();
    let tr = |key: &str| ui.assets.lookup(key).unwrap().to_owned();
    let won = TimedResult::Drafting(DraftingResult {
        won: true,
        caught: 5,
        rivals: 5,
        time_left: 12.345,
    });
    let (title, rows) = won.rows(&ui.assets);
    assert_eq!(title, tr("TXT_RACE_RESULTS_WON"));
    assert_eq!(
        rows,
        [
            (tr("TXT_RACE_RESULTS_OPPONENTS_CAUGHT"), "5/5".to_owned()),
            (tr("TXT_RACE_RESULTS_TIME_REMAINING"), "00:12.34".to_owned()),
        ]
    );
    let lost = TimedResult::Drafting(DraftingResult {
        won: false,
        caught: 2,
        rivals: 5,
        time_left: 0.0,
    });
    let (title, rows) = lost.rows(&ui.assets);
    assert_eq!(title, tr("TXT_RACE_RESULTS_LOST"));
    assert_eq!(rows, [(tr("TXT_RACE_RESULTS_OPPONENTS_CAUGHT"), "2/5".to_owned())]);
}
