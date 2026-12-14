//! Shuffle Competition in the front end: GAMEF's SHUFFLE COMPETITION opens CMPSL (the fourteen cup icons, the halo,
//! the title and text of the selected cup, locked cups faded), CMPDS lists the cup's rounds and launches the next one
//! as `?cup=&round=` would, and after each round RCRES leads to CMPR's standings, then ERND (NEXT ROUND, MAIN MENU,
//! RETIRE), and after the last one to ENDC. The races are stubbed: their finishing orders go straight to
//! `finish_race`. The cup in progress is saved in a store (`fr3_play::cup_progress`): a map here, or a directory for
//! the restart test, and each event that keeps or removes the save is checked against it. Skipped without `game/`,
//! except under CI.

use std::path::Path;

use fr3_play::cup::{CupDefinition, CupFinisher, CupLaunch, CupSession, cup_round_setup, is_cup_playable};
use fr3_play::cup_progress::{
    CUP_PROGRESS_FILE, CUP_PROGRESS_KEY, CupStore, FileStore, MemoryStore, cup_progress_json,
};
use fr3_play::menu::{available_cars, available_tracks};
use fr3_play::session::{RaceSetup, Tables, playable_mode};
use fr3_play::ui::menu::{
    CMPDS_LISTS, CUP_ICON_NODES, Command, FADED_GRAPHIC_ALPHA, Launch, ResultRow, State, cup_round_detail,
    format_finishing_position,
};
use fr3_play::ui::runtime::DrawItem;
use fr3_play::ui::{FrontEnd, launch_setup, menu_cups, read_cups};
use fr3_vfs::DirVfs;
use winit::keyboard::KeyCode;

const PLAYER_ROW: [f64; 4] = [255.0, 249.0, 135.0, 255.0];

struct Game {
    vfs: DirVfs,
    tables: Tables,
    cars: Vec<String>,
    tracks: Vec<String>,
}

fn game() -> Option<Game> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !dir.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the cup menu test needs game/ in CI");
        eprintln!("skipping: no game/");
        return None;
    }
    let vfs = DirVfs::open(dir).unwrap();
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    Some(Game {
        vfs,
        tables,
        cars,
        tracks,
    })
}

/// Runs `n` frames, returning the commands they gave.
fn frames(ui: &mut FrontEnd, n: usize) -> Vec<Command> {
    (0..n).flat_map(|_| ui.update(1.0 / 60.0)).collect()
}

fn items(ui: &FrontEnd) -> Vec<DrawItem> {
    ui.menu.draw_items(&ui.assets)
}

fn item(ui: &FrontEnd, id: &str) -> Option<DrawItem> {
    items(ui)
        .into_iter()
        .find(|item| item.id.eq_ignore_ascii_case(id) && item.list_row.is_none())
}

fn text(ui: &FrontEnd, id: &str) -> Option<String> {
    item(ui, id).and_then(|item| item.text)
}

fn rows(ui: &FrontEnd, list: &str) -> Vec<DrawItem> {
    items(ui)
        .into_iter()
        .filter(|item| {
            item.list_row
                .as_ref()
                .is_some_and(|(l, _)| l.eq_ignore_ascii_case(list))
        })
        .collect()
}

fn row_texts(ui: &FrontEnd, list: &str) -> Vec<String> {
    rows(ui, list).into_iter().filter_map(|row| row.text).collect()
}

fn tr(ui: &FrontEnd, key: &str) -> String {
    ui.assets.lookup(key).unwrap_or_else(|| panic!("no {key}")).to_owned()
}

fn centre(item: &DrawItem) -> (f64, f64) {
    (
        item.rect.x + item.rect.width / 2.0,
        item.rect.y + item.rect.height / 2.0,
    )
}

/// A point on what the screen shows of an item (GAMEF's buttons run off the right edge).
fn on_screen(item: &DrawItem) -> (f64, f64) {
    let (x, y) = centre(item);
    (x.min((item.rect.x + 1.0) / 2.0), y)
}

fn click(ui: &mut FrontEnd, id: &str) -> Vec<Command> {
    let target = item(ui, id).unwrap_or_else(|| panic!("{:?} shows no {id}", ui.state()));
    let (x, y) = on_screen(&target);
    ui.pointer(x, y);
    frames(ui, 2);
    ui.click(x, y);
    frames(ui, 20)
}

fn key(ui: &mut FrontEnd, key: KeyCode) -> Vec<Command> {
    ui.key(key);
    frames(ui, 20)
}

fn main_menu(game: &Game, cars: &[String], tracks: &[String]) -> FrontEnd {
    main_menu_saving(game, cars, tracks, None)
}

/// The main menu, keeping the cup in `store` (which may hold a save from before).
fn main_menu_saving(game: &Game, cars: &[String], tracks: &[String], store: Option<Box<dyn CupStore>>) -> FrontEnd {
    let mut ui = FrontEnd::new(&game.vfs, &game.tables, cars, tracks, "ENGAF").unwrap();
    if let Some(store) = store {
        ui.menu.set_cup_store(store);
    }
    frames(&mut ui, 30);
    ui.click(0.5, 0.5);
    frames(&mut ui, 30);
    assert_eq!(ui.state(), State::MainMenu);
    ui
}

fn definition(game: &Game, id: &str) -> CupDefinition {
    read_cups(&game.vfs).into_iter().find(|cup| cup.id == id).unwrap()
}

/// The launch ACCEPT gave, and the race it loads.
fn launched(commands: Vec<Command>) -> Launch {
    let mut launches = commands.into_iter().filter_map(|command| match command {
        Command::Launch(launch) => Some(launch),
        _ => None,
    });
    let launch = launches.next().expect("ACCEPT launches the round");
    assert!(launches.next().is_none());
    launch
}

/// A stubbed race: the player finishes `place` (1-based) and the rivals fill the other places in `:CAR` order.
fn finish(ui: &mut FrontEnd, cup: &CupDefinition, place: usize) -> Vec<CupFinisher> {
    assert_eq!(ui.state(), State::Loading);
    ui.menu.race_started(&ui.assets);
    assert_eq!(ui.state(), State::InGame);
    let mut order: Vec<(String, bool)> = cup.opponent_car_ids.iter().map(|id| (id.clone(), false)).collect();
    order.insert(place - 1, (cup.player_car_id.clone(), true));
    let rows: Vec<ResultRow> = (order.iter())
        .map(|(id, _)| ResultRow {
            car_name: id.clone(),
            time: "01:00.00".to_owned(),
            eliminated: false,
            car_id: id.clone(),
        })
        .collect();
    let round = ui.menu.cup().unwrap().round_index();
    let mode = playable_mode(&cup.rounds[round].gameplay_id).unwrap();
    ui.menu.finish_race(&ui.assets, rows, Some(place - 1), mode, None);
    assert_eq!(ui.state(), State::Results);
    order
        .into_iter()
        .map(|(car_id, is_player)| CupFinisher { car_id, is_player })
        .collect()
}

/// RCRES's two confirms (the list, then on): CMPR.
fn to_standings(ui: &mut FrontEnd) {
    key(ui, KeyCode::Enter);
    assert_eq!(ui.state(), State::Results, "the first confirm opens RCRES's list");
    key(ui, KeyCode::Enter);
    assert_eq!(
        ui.state(),
        State::CupStandings,
        "a cup round's RCRES continues to CMPR, not RCEND"
    );
}

/// CMPR shows `expected`'s standings, the player's row in gold, "POSITION AFTER ROUND n".
fn check_standings(ui: &FrontEnd, expected: &CupSession) {
    let standings = expected.standings();
    let name = |car: &str| {
        (ui.menu.cars.iter())
            .find(|c| c.id.eq_ignore_ascii_case(car))
            .map_or_else(|| car.to_owned(), |c| c.name.clone())
    };
    assert_eq!(
        row_texts(ui, "POSITION_LIST"),
        standings.iter().map(|r| r.position.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(
        row_texts(ui, "CAR_NAME_LIST"),
        standings.iter().map(|r| name(&r.entrant.car_id)).collect::<Vec<_>>()
    );
    assert_eq!(
        row_texts(ui, "POINTS_LIST"),
        standings.iter().map(|r| r.points.to_string()).collect::<Vec<_>>()
    );
    let player = standings.iter().position(|r| r.entrant.is_player).unwrap();
    for (index, row) in rows(ui, "POINTS_LIST").iter().enumerate() {
        assert_eq!(row.text_color == PLAYER_ROW, index == player, "row {index}'s colour");
    }
    let raced = expected.round_index();
    assert_eq!(
        text(ui, "RESULT_DESC"),
        Some(format!(
            "{} {}",
            tr(ui, "TXT_COMPETITION_DETAILS_POSITION_AFTER"),
            tr(ui, &format!("TXT_COMP_ROUND_INTRO_{raced}"))
        ))
    );
    assert_eq!(text(ui, "TITLE"), Some(tr(ui, &expected.definition.title_key)));
}

/// CMPDS for `cup` after `raced` rounds with the player's `places`.
fn check_details(ui: &FrontEnd, cup: &CupDefinition, places: &[usize]) {
    let raced = places.len();
    assert_eq!(ui.state(), State::CupDetails);
    assert_eq!(text(ui, "TITLE"), Some(tr(ui, &cup.title_key)));
    let accept = if raced == 0 {
        "TXT_TITLE_COMPETITION_ENTER"
    } else {
        "TXT_COMPETITION_DETAILS_NEXT_ROUND"
    };
    assert_eq!(text(ui, "ACCEPT"), Some(tr(ui, accept)));
    let [number, name, place, points] = CMPDS_LISTS;
    let count = cup.rounds.len();
    assert_eq!(
        row_texts(ui, number),
        (1..=count).map(|n| n.to_string()).collect::<Vec<_>>()
    );
    let names = row_texts(ui, name);
    assert_eq!(names.len(), count);
    let menu_track = |id: &str| {
        let track = ui.menu.tracks.iter().find(|t| t.id.eq_ignore_ascii_case(id)).unwrap();
        track.name.rsplit(" - ").next().unwrap().to_owned()
    };
    for (row, round) in names.iter().zip(&cup.rounds) {
        let location = menu_track(&round.track_id);
        let mode = playable_mode(&round.gameplay_id).unwrap();
        let mode_name = tr(ui, fr3_play::ui::menu::mode_text(mode).0);
        let full = format!("{location}, {mode_name}");
        assert!(
            *row == full || (row.ends_with("...") && full.starts_with(row.trim_end_matches("..."))),
            "{row:?} names {full:?}"
        );
    }
    let mut expected_places: Vec<String> = places
        .iter()
        .map(|&p| format_finishing_position(&ui.assets, p))
        .collect();
    expected_places.resize(count, tr(ui, "TXT_COMPETITION_DETAILS_NOT_RACED"));
    assert_eq!(row_texts(ui, place), expected_places);
    let mut expected_points: Vec<String> = places
        .iter()
        .map(|&p| fr3_play::cup::points_for_place(p).to_string())
        .collect();
    expected_points.resize(count, "-".to_owned());
    assert_eq!(row_texts(ui, points), expected_points);
    // The next round's row is highlighted.
    for (index, row) in rows(ui, number).iter().enumerate() {
        assert_eq!(
            row.text_color == PLAYER_ROW,
            index == raced,
            "round {}'s colour",
            index + 1
        );
    }
    assert_eq!(
        text(ui, "TABLE_DIFFICULTY"),
        Some(tr(
            ui,
            &format!("TXT_OPTIONS_GAME_DIFFICULTY_{}", cup.difficulty.name())
        ))
    );
    let car = (ui.menu.cars.iter())
        .find(|c| c.id.eq_ignore_ascii_case(&cup.player_car_id))
        .unwrap();
    assert_eq!(text(ui, "COMPETITION_DETAIL_TYPE_VEHICLE_TEXT"), Some(car.name.clone()));
    let total: u32 = places.iter().map(|&p| fr3_play::cup::points_for_place(p)).sum();
    assert!(
        text(ui, "TABLE_FOOTER_TOTAL_POINTS_TEXT").is_some_and(|t| t.ends_with(&format!("  {total}"))),
        "the total reads {total}"
    );
    let next = &cup.rounds[raced];
    let track = (ui.menu.tracks.iter())
        .find(|t| t.id.eq_ignore_ascii_case(&next.track_id))
        .unwrap();
    let mode = playable_mode(&next.gameplay_id).unwrap();
    assert_eq!(
        text(ui, "COMPETITION_DETAIL_TYPE_AVAILABLE_TO_WIN_TEXT"),
        Some(cup_round_detail(
            &track.name,
            &tr(ui, fr3_play::ui::menu::mode_text(mode).0),
            &next.gameplay_id,
            &tr(ui, &format!("TXT_COMP_ROUND_INTRO_{}_LAP", next.laps))
        ))
    );
}

/// ACCEPT on CMPDS: the round's launch, whose race is the one `?cup=&round=` races.
fn accept(game: &Game, ui: &mut FrontEnd, cup: &CupDefinition, round: usize) {
    let launch = launched(key(ui, KeyCode::Enter));
    assert_eq!(
        launch.cup,
        Some(CupLaunch {
            cup: cup.id.clone(),
            round
        })
    );
    let definitions = read_cups(&game.vfs);
    let setup = launch_setup(
        &launch,
        false,
        &game.tables,
        &definitions,
        &game.cars,
        &game.cars,
        &game.tracks,
    )
    .unwrap();
    let address = CupLaunch::parse(Some(&cup.id), Some(&round.to_string()))
        .unwrap()
        .unwrap();
    let direct = cup_round_setup(
        &definitions,
        &address,
        &game.tables,
        &game.cars,
        &game.cars,
        &game.tracks,
        &RaceSetup::default(),
    )
    .unwrap();
    assert_eq!(setup, direct, "round {round} races what ?cup=&round={round} races");
    let r = &cup.rounds[round - 1];
    assert!(setup.track.eq_ignore_ascii_case(&r.track_id));
    assert!(setup.car.eq_ignore_ascii_case(&cup.player_car_id));
    assert_eq!(setup.laps, r.laps);
    assert_eq!(Some(setup.mode), playable_mode(&r.gameplay_id));
    assert_eq!(setup.opponents.len(), cup.opponent_car_ids.len());
    for (picked, listed) in setup.opponents.iter().zip(&cup.opponent_car_ids) {
        assert!(picked.eq_ignore_ascii_case(listed), "{picked} races for {listed}");
    }
    assert_eq!(ui.state(), State::Loading);
}

#[test]
fn a_whole_cup_runs_through_the_menus() {
    let Some(game) = game() else { return };
    let mut ui = main_menu(&game, &game.cars, &game.tracks);
    let cup = definition(&game, "COMPETITION1");
    // SHUFFLE COMPETITION is on and opens CMPSL.
    let button = item(&ui, "BUTTON5").expect("GAMEF shows SHUFFLE COMPETITION");
    assert!(button.enabled);
    assert_eq!(button.text, Some(tr(&ui, "TXT_MENU_BUTTON_COMPETITION")));
    click(&mut ui, "BUTTON5");
    assert_eq!(ui.state(), State::CupSelect);
    assert_eq!(ui.menu.cups().len(), 14);
    assert!(
        ui.menu.cups().iter().all(|c| c.playable),
        "every cup plays with the whole game"
    );
    // The fourteen icons, each in a spot of its own: COMP_ICON_6 is not on top of cup 1.
    let icons: Vec<DrawItem> = (CUP_ICON_NODES.iter())
        .map(|id| item(&ui, id).unwrap_or_else(|| panic!("CMPSL shows {id}")))
        .collect();
    for (index, icon) in icons.iter().enumerate() {
        let entry = icon.texture.as_ref().map(|t| t.entry_name.to_uppercase());
        assert_eq!(entry, ui.menu.cups()[index].definition.icon, "COMP_ICON_{}", index + 1);
        for other in &icons[..index] {
            assert!(
                (icon.rect.x - other.rect.x).abs() > 1e-3 || (icon.rect.y - other.rect.y).abs() > 1e-3,
                "{} sits on {}",
                icon.id,
                other.id
            );
        }
    }
    let selected = |ui: &FrontEnd, index: usize| {
        assert_eq!(ui.menu.cup_index(), index);
        let halo = item(ui, "COMP_HALO").expect("the halo shows");
        let icon = item(ui, CUP_ICON_NODES[index]).unwrap();
        let (hx, hy) = centre(&halo);
        let (ix, iy) = centre(&icon);
        assert!(
            (hx - ix).abs() < 1e-6 && (hy - iy).abs() < 1e-6,
            "the halo is on cup {}",
            index + 1
        );
        let definition = &ui.menu.cups()[index].definition;
        assert_eq!(text(ui, "MAIN_COM_BUTTON"), Some(tr(ui, &definition.title_key)));
        assert_eq!(
            text(ui, "COMP_DESC_TEXT"),
            ui.assets
                .lookup(&format!("TXT_COMPETITION_DES_{}", definition.number))
                .map(str::to_owned)
        );
    };
    selected(&ui, 0);
    key(&mut ui, KeyCode::ArrowRight);
    selected(&ui, 1);
    key(&mut ui, KeyCode::ArrowLeft);
    key(&mut ui, KeyCode::ArrowLeft);
    selected(&ui, 13);
    click(&mut ui, "COMP_ICON_3");
    selected(&ui, 2);
    assert_eq!(ui.state(), State::CupSelect, "a click on another cup selects it");
    click(&mut ui, "COMP_ICON_1");
    selected(&ui, 0);
    // A click on the selected cup enters it.
    click(&mut ui, "COMP_ICON_1");
    check_details(&ui, &cup, &[]);
    // Esc before round 1 drops the cup; Enter on CMPSL enters it again.
    key(&mut ui, KeyCode::Escape);
    assert_eq!(ui.state(), State::CupSelect);
    assert!(ui.menu.cup().is_none());
    key(&mut ui, KeyCode::Enter);
    check_details(&ui, &cup, &[]);

    let mut expected = CupSession::new(cup.clone()).unwrap();
    let mut places: Vec<usize> = Vec::new();
    let plan = [2, 1, 1];
    assert_eq!(plan.len(), cup.rounds.len());
    for (index, &place) in plan.iter().enumerate() {
        let round = index + 1;
        accept(&game, &mut ui, &cup, round);
        let finishers = finish(&mut ui, &cup, place);
        expected.record_round(&finishers).unwrap();
        places.push(place);
        assert_eq!(ui.menu.cup().unwrap().standings(), expected.standings());
        to_standings(&mut ui);
        check_standings(&ui, &expected);
        if round == cup.rounds.len() {
            break;
        }
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.state(), State::CupRoundEnd);
        assert!(!item(&ui, "VIEW_REPLAY_BUTTON").unwrap().enabled);
        assert!(!item(&ui, "SAVE_GAME_BUTTON").unwrap().enabled);
        assert!(item(&ui, "NEXT_ROUND_BUTTON").unwrap().highlighted);
        // Esc goes back to the standings, never out of the cup.
        key(&mut ui, KeyCode::Escape);
        assert_eq!(ui.state(), State::CupStandings);
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.state(), State::CupRoundEnd);
        if round == 1 {
            // MAIN MENU keeps the cup: CMPSL names the round it resumes at, and entering it resumes there.
            click(&mut ui, "MAIN_MENU_BUTTON");
            assert_eq!(ui.state(), State::MainMenu);
            assert!(ui.menu.cup().is_none());
            assert_eq!(ui.menu.saved_cup().map(CupSession::round_index), Some(1));
            click(&mut ui, "BUTTON5");
            assert_eq!(ui.state(), State::CupSelect);
            selected_resume(&ui, &cup);
            key(&mut ui, KeyCode::Enter);
        } else {
            click(&mut ui, "NEXT_ROUND_BUTTON");
        }
        check_details(&ui, &cup, &places);
    }
    // The last round's standings lead to ENDC with the final position, and its prompt returns to GAMEF.
    key(&mut ui, KeyCode::Enter);
    assert_eq!(ui.state(), State::CupEnd);
    assert_eq!(expected.player_position(), 1);
    assert_eq!(
        text(&ui, "FINAL_POSITION_TEXT_AREA_MOVING"),
        Some(tr(&ui, "TXT_COMP_RESULTS_1ST"))
    );
    assert_eq!(text(&ui, "COMPETITION_TITLE_TEXT_AREA"), Some(tr(&ui, &cup.title_key)));
    let laurel = item(&ui, "COMPETITION_CENTRE_GRAPHIC_1").expect("a podium shows the cup's icon");
    assert_eq!(laurel.texture.map(|t| t.entry_name.to_uppercase()), cup.icon.clone());
    assert!(item(&ui, "COMPETITION_CENTRE_GRAPHIC_2").is_none());
    assert!(ui.menu.saved_cup().is_none(), "a finished cup has nothing to resume");
    let bar = (items(&ui).into_iter())
        .rfind(|i| i.id.eq_ignore_ascii_case("MENUBAR_ICON") && i.texture.is_some())
        .expect("ENDC's bottom bar prompt");
    let (x, y) = on_screen(&bar);
    ui.click(x, y);
    frames(&mut ui, 20);
    assert_eq!(ui.state(), State::MainMenu);
    assert!(ui.menu.cup().is_none());
}

/// CMPSL on the kept cup: "NEXT ROUND: ROUND 2", then its description.
fn selected_resume(ui: &FrontEnd, cup: &CupDefinition) {
    let index = ui.menu.cups().iter().position(|c| c.definition.id == cup.id).unwrap();
    assert_eq!(ui.menu.cup_index(), index);
    let resume = format!(
        "{}: {}",
        tr(ui, "TXT_COMPETITION_DETAILS_NEXT_ROUND"),
        tr(ui, "TXT_COMP_ROUND_INTRO_2")
    );
    let description = tr(ui, &format!("TXT_COMPETITION_DES_{}", cup.number));
    assert_eq!(text(ui, "COMP_DESC_TEXT"), Some(format!("{resume}|{description}")));
}

#[test]
fn retire_drops_the_cup_and_returns_to_cmpsl() {
    let Some(game) = game() else { return };
    let mut ui = main_menu(&game, &game.cars, &game.tracks);
    let cup = definition(&game, "COMPETITION2");
    click(&mut ui, "BUTTON5");
    key(&mut ui, KeyCode::ArrowRight);
    assert_eq!(ui.menu.cup_index(), 1);
    key(&mut ui, KeyCode::Enter);
    check_details(&ui, &cup, &[]);
    accept(&game, &mut ui, &cup, 1);
    finish(&mut ui, &cup, 4);
    // RCRES of a cup round only continues: Esc moves on to CMPR as well.
    key(&mut ui, KeyCode::Escape);
    assert_eq!(ui.state(), State::CupStandings);
    // Esc on CMPR moves on too.
    key(&mut ui, KeyCode::Escape);
    assert_eq!(ui.state(), State::CupRoundEnd);
    let commands = click(&mut ui, "RETIRE_COMP_BUTTON");
    assert!(commands.contains(&Command::QuitToMenu), "RETIRE lets the race go");
    assert_eq!(ui.state(), State::CupSelect);
    assert!(ui.menu.cup().is_none());
    assert!(ui.menu.saved_cup().is_none());
    assert_eq!(
        text(&ui, "COMP_DESC_TEXT"),
        Some(tr(&ui, &format!("TXT_COMPETITION_DES_{}", cup.number))),
        "no round to resume"
    );
    key(&mut ui, KeyCode::Escape);
    assert_eq!(ui.state(), State::MainMenu);
    // Pause's RETIRE mid-round drops the cup too.
    click(&mut ui, "BUTTON5");
    key(&mut ui, KeyCode::Enter);
    accept(&game, &mut ui, &definition(&game, "COMPETITION2"), 1);
    ui.menu.race_started(&ui.assets);
    key(&mut ui, KeyCode::Escape);
    assert_eq!(ui.state(), State::Pause);
    click(&mut ui, "RETIRE");
    assert_eq!(ui.state(), State::MainMenu);
    assert!(ui.menu.cup().is_none());
}

#[test]
fn a_cup_missing_its_car_or_a_track_is_locked() {
    let Some(game) = game() else { return };
    let cup = definition(&game, "COMPETITION1");
    // No RANCH_1975: COMPETITION1 is locked, faded and reads LOCKED, and cannot be entered.
    let cars: Vec<String> = (game.cars.iter())
        .filter(|id| !id.eq_ignore_ascii_case(&cup.player_car_id))
        .cloned()
        .collect();
    let mut ui = main_menu(&game, &cars, &game.tracks);
    assert!(!ui.menu.cups()[0].playable);
    let first = ui.menu.cups().iter().position(|c| c.playable).expect("other cups play");
    assert_eq!(ui.menu.cup_index(), first, "CMPSL opens on the first playable cup");
    click(&mut ui, "BUTTON5");
    assert_eq!(ui.state(), State::CupSelect);
    for _ in 0..first {
        key(&mut ui, KeyCode::ArrowLeft);
    }
    assert_eq!(ui.menu.cup_index(), 0);
    let locked = item(&ui, "COMP_ICON_1").unwrap();
    let open = item(&ui, CUP_ICON_NODES[first]).unwrap();
    assert_eq!(locked.color[3], (open.color[3] * FADED_GRAPHIC_ALPHA).round());
    assert_eq!(
        text(&ui, "COMP_DESC_TEXT"),
        Some(tr(&ui, "TXT_CHALLENGE_DETAILS_LOCKED"))
    );
    let title = item(&ui, "MAIN_COM_BUTTON").unwrap();
    assert_eq!(title.text, Some(tr(&ui, &cup.title_key)));
    assert_eq!(
        &title.text_color[..3],
        &[155.0, 155.0, 155.0],
        "the locked title is greyed"
    );
    let commands = key(&mut ui, KeyCode::Enter);
    assert_eq!(ui.state(), State::CupSelect, "a locked cup cannot be entered");
    assert!(ui.menu.cup().is_none());
    assert!(commands.iter().all(|c| !matches!(c, Command::Launch(_))));
    click(&mut ui, "COMP_ICON_1");
    assert_eq!(ui.state(), State::CupSelect, "nor by a click on its icon");

    // Without one of its tracks it is locked as well.
    let definitions = read_cups(&game.vfs);
    let tracks: Vec<String> = (game.tracks.iter())
        .filter(|id| !id.eq_ignore_ascii_case(&cup.rounds[1].track_id))
        .cloned()
        .collect();
    let cups = menu_cups(&definitions, &game.cars, &game.cars, &tracks);
    assert!(!cups[0].playable);
    assert!(menu_cups(&definitions, &game.cars, &game.cars, &game.tracks)[0].playable);
    // CMPSL's lock is the rule `cup_round_setup` refuses by.
    for (menu, definition) in cups.iter().zip(&definitions) {
        let launch = CupLaunch {
            cup: definition.id.clone(),
            round: 1,
        };
        let setup = cup_round_setup(
            &definitions,
            &launch,
            &game.tables,
            &game.cars,
            &game.cars,
            &tracks,
            &RaceSetup::default(),
        );
        assert_eq!(menu.playable, setup.is_ok(), "{}", definition.id);
    }
    let installed = |id: &str| game.cars.iter().any(|c| c.eq_ignore_ascii_case(id));
    assert!(is_cup_playable(&cup, installed, |id| game
        .tracks
        .iter()
        .any(|t| t.eq_ignore_ascii_case(id))));
}

#[test]
fn overtake_and_drafting_rounds_have_no_lap_count() {
    assert_eq!(
        cup_round_detail("ENGLAND", "OVERTAKE", "OVERTAKE", "3 LAPS"),
        "ENGLAND, OVERTAKE"
    );
    assert_eq!(
        cup_round_detail("ENGLAND", "DRAFTING", "DRAFTING", "3 LAPS"),
        "ENGLAND, DRAFTING"
    );
    assert_eq!(
        cup_round_detail("ENGLAND", "STANDARD RACE", "RACING", "3 LAPS"),
        "ENGLAND, STANDARD RACE, 3 LAPS"
    );
}

/// The text saved for `expected`, as the TypeScript build's `saveCupProgress` writes it.
fn save_of(expected: &CupSession) -> String {
    let text = cup_progress_json(expected);
    assert!(text.starts_with(&format!(
        r#"{{"version":1,"cupId":"{}","rounds":[["#,
        expected.definition.id
    )));
    text
}

/// Round `round` of `cup` from CMPDS, the player `place`d, through RCRES to CMPR, then ERND unless it was the last.
fn race_round(game: &Game, ui: &mut FrontEnd, cup: &CupDefinition, round: usize, place: usize) -> Vec<CupFinisher> {
    accept(game, ui, cup, round);
    let finishers = finish(ui, cup, place);
    to_standings(ui);
    if round < cup.rounds.len() {
        key(ui, KeyCode::Enter);
        assert_eq!(ui.state(), State::CupRoundEnd);
    }
    finishers
}

/// GAMEF's SHUFFLE COMPETITION, then Enter on the cup CMPSL selects.
fn enter_selected_cup(ui: &mut FrontEnd) {
    click(ui, "BUTTON5");
    assert_eq!(ui.state(), State::CupSelect);
    key(ui, KeyCode::Enter);
    assert_eq!(ui.state(), State::CupDetails);
}

#[test]
fn a_saved_cup_resumes_after_a_restart() {
    let Some(game) = game() else { return };
    let dir = std::env::temp_dir().join(format!("fr3-play-cup-menu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cup = definition(&game, "COMPETITION1");
    let mut ui = main_menu_saving(&game, &game.cars, &game.tracks, Some(Box::new(FileStore::new(&dir))));
    enter_selected_cup(&mut ui);
    check_details(&ui, &cup, &[]);
    assert!(
        !dir.join(CUP_PROGRESS_FILE).exists(),
        "nothing is saved before a round is raced"
    );
    let mut expected = CupSession::new(cup.clone()).unwrap();
    expected.record_round(&race_round(&game, &mut ui, &cup, 1, 2)).unwrap();
    // `cup-progress.json` holds the WebGL build's `fr3.cupProgress.v1` value.
    let saved = std::fs::read_to_string(dir.join(CUP_PROGRESS_FILE)).unwrap();
    assert_eq!(saved, save_of(&expected));
    let entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, [CUP_PROGRESS_FILE], "no temporary file is left");
    drop(ui);

    // The game is started again over the same directory: CMPSL opens on the cup at round 2, CMPDS shows round 1's
    // place and points, and ACCEPT races what `--cup COMPETITION1 --round 2` races.
    let mut ui = main_menu_saving(&game, &game.cars, &game.tracks, Some(Box::new(FileStore::new(&dir))));
    assert_eq!(ui.menu.saved_cup().map(CupSession::round_index), Some(1));
    click(&mut ui, "BUTTON5");
    selected_resume(&ui, &cup);
    key(&mut ui, KeyCode::Enter);
    check_details(&ui, &cup, &[2]);
    assert_eq!(ui.menu.cup().unwrap().standings(), expected.standings());
    expected.record_round(&race_round(&game, &mut ui, &cup, 2, 1)).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join(CUP_PROGRESS_FILE)).unwrap(),
        save_of(&expected)
    );
    // The last round removes the save.
    click(&mut ui, "NEXT_ROUND_BUTTON");
    expected.record_round(&race_round(&game, &mut ui, &cup, 3, 1)).unwrap();
    assert!(expected.finished());
    assert!(
        !dir.join(CUP_PROGRESS_FILE).exists(),
        "a finished cup has nothing to resume"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_save_is_kept_or_removed_as_the_typescript_build_keeps_or_removes_it() {
    let Some(game) = game() else { return };
    let store = MemoryStore::default();
    let saved = || store.get_item(CUP_PROGRESS_KEY);
    let start = || main_menu_saving(&game, &game.cars, &game.tracks, Some(Box::new(store.clone())));
    let cup = definition(&game, "COMPETITION1");
    let other = definition(&game, "COMPETITION2");

    // After a completed round the cup is saved.
    let mut ui = start();
    enter_selected_cup(&mut ui);
    let mut expected = CupSession::new(cup.clone()).unwrap();
    expected.record_round(&race_round(&game, &mut ui, &cup, 1, 3)).unwrap();
    let round_one = save_of(&expected);
    assert_eq!(saved(), Some(round_one.clone()));

    // ERND's MAIN MENU keeps it.
    click(&mut ui, "MAIN_MENU_BUTTON");
    assert_eq!(ui.state(), State::MainMenu);
    assert_eq!(saved(), Some(round_one.clone()), "MAIN MENU keeps the save");

    // RETIRE mid-round keeps it: the round is raced again on resuming.
    enter_selected_cup(&mut ui);
    check_details(&ui, &cup, &[3]);
    accept(&game, &mut ui, &cup, 2);
    ui.menu.race_started(&ui.assets);
    key(&mut ui, KeyCode::Escape);
    assert_eq!(ui.state(), State::Pause);
    click(&mut ui, "RETIRE");
    assert_eq!(ui.state(), State::MainMenu);
    assert_eq!(saved(), Some(round_one.clone()), "RETIRE mid-round keeps the save");

    // A round that fails to load (Esc while loading) keeps it.
    enter_selected_cup(&mut ui);
    accept(&game, &mut ui, &cup, 2);
    ui.menu.race_failed(&ui.assets);
    assert_eq!(ui.state(), State::MainMenu);
    assert_eq!(
        saved(),
        Some(round_one.clone()),
        "a round that does not load keeps the save"
    );

    // Quitting mid-round keeps it: the next run resumes at the unfinished round.
    enter_selected_cup(&mut ui);
    accept(&game, &mut ui, &cup, 2);
    ui.menu.race_started(&ui.assets);
    drop(ui);
    assert_eq!(saved(), Some(round_one.clone()), "quitting keeps the save");
    let mut ui = start();
    click(&mut ui, "BUTTON5");
    selected_resume(&ui, &cup);
    key(&mut ui, KeyCode::Escape);
    assert_eq!(ui.state(), State::MainMenu);

    // Entering another cup leaves the save alone until that cup's round 1 is launched; its first round replaces it.
    click(&mut ui, "BUTTON5");
    key(&mut ui, KeyCode::ArrowRight);
    key(&mut ui, KeyCode::Enter);
    check_details(&ui, &other, &[]);
    assert_eq!(saved(), Some(round_one.clone()), "entering another cup keeps the save");
    accept(&game, &mut ui, &other, 1);
    assert_eq!(saved(), None, "launching another cup's round 1 drops the old save");
    assert!(ui.menu.saved_cup().is_none());
    let mut second = CupSession::new(other.clone()).unwrap();
    second.record_round(&finish(&mut ui, &other, 1)).unwrap();
    assert_eq!(saved(), Some(save_of(&second)), "and its round 1 is saved in its place");
    to_standings(&mut ui);
    key(&mut ui, KeyCode::Enter);
    assert_eq!(ui.state(), State::CupRoundEnd);

    // RETIRE FROM COMPETITION removes it.
    click(&mut ui, "RETIRE_COMP_BUTTON");
    assert_eq!(ui.state(), State::CupSelect);
    assert_eq!(saved(), None, "RETIRE FROM COMPETITION removes the save");

    // The last round removes it, and confirming ENDC leaves none.
    key(&mut ui, KeyCode::ArrowLeft);
    assert_eq!(ui.menu.cup_index(), 0);
    key(&mut ui, KeyCode::Enter);
    check_details(&ui, &cup, &[]);
    let mut expected = CupSession::new(cup.clone()).unwrap();
    for round in 1..=cup.rounds.len() {
        expected
            .record_round(&race_round(&game, &mut ui, &cup, round, 1))
            .unwrap();
        if round < cup.rounds.len() {
            assert_eq!(saved(), Some(save_of(&expected)), "round {round} is saved");
            click(&mut ui, "NEXT_ROUND_BUTTON");
        }
    }
    assert_eq!(saved(), None, "the last round removes the save");
    key(&mut ui, KeyCode::Enter);
    assert_eq!(ui.state(), State::CupEnd);
    key(&mut ui, KeyCode::Enter);
    assert_eq!(ui.state(), State::MainMenu);
    assert_eq!(saved(), None);
}

#[test]
fn bad_saves_are_ignored_and_removed() {
    let Some(game) = game() else { return };
    let first_playable = 0;
    let cup = definition(&game, "COMPETITION3");
    let valid = format!(r#"{{"version":1,"cupId":"{}","rounds":[["player"]]}}"#, cup.id);
    // A save the other build wrote resumes here.
    let store = MemoryStore::default();
    store.set_item(CUP_PROGRESS_KEY, &valid);
    let mut ui = main_menu_saving(&game, &game.cars, &game.tracks, Some(Box::new(store.clone())));
    assert_eq!(ui.menu.saved_cup().map(CupSession::round_index), Some(1));
    click(&mut ui, "BUTTON5");
    selected_resume(&ui, &cup);
    assert_eq!(store.get_item(CUP_PROGRESS_KEY), Some(valid.clone()));
    for bad in [
        "{".to_owned(),
        valid.replace(r#""version":1"#, r#""version":2"#),
        valid.replace(&cup.id, "COMPETITION99"),
        valid.replace(r#"[["player"]]"#, "[]"),
        valid.replace(
            r#"[["player"]]"#,
            &format!("[{}]", vec![r#"["player"]"#; cup.rounds.len()].join(",")),
        ),
        valid.replace(r#"[["player"]]"#, r#"[["nobody"]]"#),
        valid.replace(r#"[["player"]]"#, r#"[["player","player"]]"#),
        valid.replace(r#"[["player"]]"#, r#"[[null,null,null,null,null,null,"player"]]"#),
    ] {
        let store = MemoryStore::default();
        store.set_item(CUP_PROGRESS_KEY, &bad);
        let ui = main_menu_saving(&game, &game.cars, &game.tracks, Some(Box::new(store.clone())));
        assert!(ui.menu.saved_cup().is_none(), "{bad} is ignored");
        assert_eq!(ui.menu.cup_index(), first_playable, "CMPSL opens on the first cup");
        assert_eq!(store.get_item(CUP_PROGRESS_KEY), None, "{bad} is removed");
    }
    // A save of a cup that is locked here (its car is not installed) is ignored and removed.
    let cars: Vec<String> = (game.cars.iter())
        .filter(|id| !id.eq_ignore_ascii_case(&cup.player_car_id))
        .cloned()
        .collect();
    let store = MemoryStore::default();
    store.set_item(CUP_PROGRESS_KEY, &valid);
    let ui = main_menu_saving(&game, &cars, &game.tracks, Some(Box::new(store.clone())));
    assert!(!ui.menu.cups()[2].playable);
    assert!(ui.menu.saved_cup().is_none());
    assert_eq!(store.get_item(CUP_PROGRESS_KEY), None);
}

/// Storage that refuses everything (blocked, or full).
struct Refusing;

impl CupStore for Refusing {
    fn get(&mut self, _: &str) -> Result<Option<String>, String> {
        Err("blocked".to_owned())
    }
    fn set(&mut self, _: &str, _: &str) -> Result<(), String> {
        Err("full".to_owned())
    }
    fn remove(&mut self, _: &str) -> Result<(), String> {
        Err("blocked".to_owned())
    }
}

#[test]
fn a_failing_store_leaves_the_cup_in_memory() {
    let Some(game) = game() else { return };
    let cup = definition(&game, "COMPETITION1");
    let dir = std::env::temp_dir().join(format!("fr3-play-cup-menu-blocked-{}", std::process::id()));
    std::fs::write(&dir, "a file, not a directory").unwrap();
    let stores: [Box<dyn CupStore>; 2] = [Box::new(Refusing), Box::new(FileStore::new(dir.join("saves")))];
    for store in stores {
        let mut ui = main_menu_saving(&game, &game.cars, &game.tracks, Some(store));
        enter_selected_cup(&mut ui);
        race_round(&game, &mut ui, &cup, 1, 2);
        click(&mut ui, "MAIN_MENU_BUTTON");
        assert_eq!(ui.menu.saved_cup().map(CupSession::round_index), Some(1));
        click(&mut ui, "BUTTON5");
        selected_resume(&ui, &cup);
        key(&mut ui, KeyCode::Enter);
        check_details(&ui, &cup, &[2]);
        // RETIRE FROM COMPETITION and the rest still run with the store refusing.
        race_round(&game, &mut ui, &cup, 2, 2);
        click(&mut ui, "RETIRE_COMP_BUTTON");
        assert_eq!(ui.state(), State::CupSelect);
        assert!(ui.menu.saved_cup().is_none());
    }
    std::fs::remove_file(&dir).unwrap();
}
