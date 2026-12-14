//! The front end's screens and their flow: ports `engine/src/ui/menuController.ts` (`MenuController`, the screen
//! stack and the values the screens change) and the screens `buildScreenScene` in `engine/src/app.ts` wires up: the
//! title (START.UI), the main menu (GAMEF.UI), race mode (CMODE.UI), car (CAR.UI) and track (TRACK.UI) select, the
//! race options (ROPT.UI), the options (OPTS.UI and its GMOPT, AUDIO, DISP, CTRLS and CRED pages), the pause screen
//! (PAUSE.UI), the results (RCRES.UI, then RCEND.UI) and the Shuffle Competition cups: cup select (CMPSL.UI), cup
//! details (CMPDS.UI), the standings after a round (CMPR.UI), the end of a round (ERND.UI) and of the cup (ENDC.UI).
//! Each opens its real `.UI` script with the texts, textures and layout fr3.exe sets from code, as the TypeScript build
//! does. A cup in progress is kept after each round for CMPSL to resume, in memory and in a [`CupStore`] when the
//! game gives one (`crate::cup_progress`: `localStorage`, or a file natively), as the TypeScript build saves it.

use fr3_audio::MenuSound;
use fr3_physics::race::RaceMode;

use crate::cup::{CupDefinition, CupFinisher, CupLaunch, CupSession};
use crate::cup_progress::{CupStore, clear_cup_progress, load_cup_progress, save_cup_progress};

use super::assets::UiAssets;
use super::runtime::{Direction, DrawItem, ListRow, UiRect, UiScreen};

/// Where the front end is (`MenuState`, the screens this build has).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Start,
    MainMenu,
    ModeSelect,
    CarSelect,
    TrackSelect,
    RaceOptions,
    Options,
    OptionsGame,
    OptionsAudio,
    OptionsDisplay,
    OptionsControls,
    OptionsCredits,
    Loading,
    InGame,
    Pause,
    Results,
    RaceEnd,
    CupSelect,
    CupDetails,
    CupStandings,
    CupRoundEnd,
    CupEnd,
}

impl State {
    /// The `.UI` script the state opens (`MENU_SCREEN_SCRIPTS`); `None` for what code draws.
    pub fn script(self) -> Option<&'static str> {
        Some(match self {
            State::Start => "UI/START.UI",
            State::MainMenu => "UI/GAMEF.UI",
            State::ModeSelect => "UI/CMODE.UI",
            State::CarSelect => "UI/CAR.UI",
            State::TrackSelect => "UI/TRACK.UI",
            State::RaceOptions => "UI/ROPT.UI",
            State::Options => "UI/OPTS.UI",
            State::OptionsGame => "UI/GMOPT.UI",
            State::OptionsAudio => "UI/AUDIO.UI",
            State::OptionsDisplay => "UI/DISP.UI",
            State::OptionsControls => "UI/CTRLS.UI",
            State::OptionsCredits => "UI/CRED.UI",
            State::Pause => "UI/PAUSE.UI",
            State::Results => "UI/RCRES.UI",
            State::RaceEnd => "UI/RCEND.UI",
            State::CupSelect => "UI/CMPSL.UI",
            State::CupDetails => "UI/CMPDS.UI",
            State::CupStandings => "UI/CMPR.UI",
            State::CupRoundEnd => "UI/ERND.UI",
            State::CupEnd => "UI/ENDC.UI",
            State::Loading | State::InGame => return None,
        })
    }

    /// The TITLE text the exe sets (`MENU_SCREEN_TITLES`).
    fn title(self) -> Option<&'static str> {
        Some(match self {
            State::MainMenu => "TXT_TITLE_MAIN_MENU",
            State::ModeSelect => "TXT_TITLE_RACE_MODE_SELECT",
            State::RaceOptions => "TXT_TITLE_RACE_SETTINGS",
            State::Options => "TXT_TITLE_OPTIONS",
            State::OptionsGame => "TXT_TITLE_OPTIONS_GAME",
            State::OptionsAudio => "TXT_TITLE_OPTIONS_AUDIO",
            State::OptionsDisplay => "TXT_TITLE_OPTIONS_DISPLAY",
            State::OptionsControls => "TXT_TITLE_OPTIONS_CONTROL",
            State::OptionsCredits => "TXT_TITLE_OPTIONS_CREDITS",
            State::CupSelect => "TXT_TITLE_COMPETITION_SELECT",
            State::CupStandings => "TXT_RACE_RESULTS_COMPETITION_RESULT",
            _ => return None,
        })
    }

    pub fn is_options(self) -> bool {
        matches!(
            self,
            State::Options
                | State::OptionsGame
                | State::OptionsAudio
                | State::OptionsDisplay
                | State::OptionsControls
                | State::OptionsCredits
        )
    }

    fn is_race_setup(self) -> bool {
        matches!(
            self,
            State::ModeSelect | State::CarSelect | State::TrackSelect | State::RaceOptions
        )
    }

    /// Screens drawn over the last race (`OVER_RACE_STATES`).
    pub fn over_race(self) -> bool {
        matches!(
            self,
            State::Pause | State::Results | State::RaceEnd | State::CupStandings | State::CupRoundEnd
        )
    }

    pub const SCRIPTED: [State; 20] = [
        State::Start,
        State::MainMenu,
        State::ModeSelect,
        State::CarSelect,
        State::TrackSelect,
        State::RaceOptions,
        State::Options,
        State::OptionsGame,
        State::OptionsAudio,
        State::OptionsDisplay,
        State::OptionsControls,
        State::OptionsCredits,
        State::Pause,
        State::Results,
        State::RaceEnd,
        State::CupSelect,
        State::CupDetails,
        State::CupStandings,
        State::CupRoundEnd,
        State::CupEnd,
    ];
}

pub const PC_ENTER_ICON: &str = "GRAPHICS\\GAME\\COMMON\\PC\\PCENTER.PSD";
pub const PC_ESCAPE_ICON: &str = "GRAPHICS\\GAME\\COMMON\\PC\\PCESCAPE.PSD";
pub const PC_KEY_C_ICON: &str = "GRAPHICS\\GAME\\COMMON\\PC\\PCKEYC.PSD";
pub const CAR_BACKGROUND: &str = "GRAPHICS\\GAME\\BKGNDS\\CAR.PSD";
pub const FORD_RACE_LOGO: &str = "GRAPHICS\\GAME\\COMMON\\FORDRACE.PSD";

/// `GRAPHICS\GAME\COMMON\MODEICON\%s.PSD` per mode (CMODE.UI buttons, RCRES.UI MODEICON).
pub fn mode_icon(mode: RaceMode) -> &'static str {
    match mode {
        RaceMode::Racing => "GRAPHICS\\GAME\\COMMON\\MODEICON\\RACING.PSD",
        RaceMode::RacingBoost => "GRAPHICS\\GAME\\COMMON\\MODEICON\\BOOST.PSD",
        RaceMode::Elimination => "GRAPHICS\\GAME\\COMMON\\MODEICON\\ELIMINAT.PSD",
        RaceMode::Raceline => "GRAPHICS\\GAME\\COMMON\\MODEICON\\RACELINE.PSD",
        RaceMode::Overtake => "GRAPHICS\\GAME\\COMMON\\MODEICON\\OVERT.PSD",
        RaceMode::Drafting => "GRAPHICS\\GAME\\COMMON\\MODEICON\\CATCH.PSD",
    }
}

/// The mode's name and CMODE.UI description keys (`MODE_TEXT_KEYS`).
pub fn mode_text(mode: RaceMode) -> (&'static str, &'static str) {
    match mode {
        RaceMode::Racing => ("TXT_GAME_MODE_STANDARD", "TXT_GAME_MODE_STANDARD_RACE_DES"),
        RaceMode::RacingBoost => ("TXT_GAMEMODE_BOOST", "TXT_GAMEMODE_BOOST_DES"),
        RaceMode::Elimination => ("TXT_GAME_MODE_ELIMINATION", "TXT_GAME_MODE_ELIMINATION_RACE_DES"),
        RaceMode::Raceline => ("TXT_GAME_MODE_RACING_LINE", "TXT_GAME_MODE_RACING_LINE_DES"),
        RaceMode::Overtake => ("TXT_GAMEMODE_OVERTAKE", "TXT_GAMEMODE_OVERTAKE_DES"),
        RaceMode::Drafting => ("TXT_GAME_MODE_DRAFTING", "TXT_GAME_MODE_DRAFTING_RACE_DES"),
    }
}

/// Every graphic code sets on a screen, for loading and packing (`CODE_SET_UI_TEXTURES`).
pub fn code_set_textures() -> Vec<&'static str> {
    let mut out = vec![
        PC_ENTER_ICON,
        PC_ESCAPE_ICON,
        PC_KEY_C_ICON,
        CAR_BACKGROUND,
        FORD_RACE_LOGO,
    ];
    out.extend(crate::session::PLAYABLE_MODES.map(mode_icon));
    out
}

/// `GRAPHICS\GAME\CMPICON\<ICON_FILENAME>.PSD`: a cup's CMPSL icon (`cupIconTexture`).
pub fn cup_icon(icon: &str) -> String {
    format!("GRAPHICS\\GAME\\CMPICON\\{icon}.PSD")
}

/// COMP_ICON_6's position as CMPSL.UI writes it, on lines missing their `:` prefix (`CMPSL_ICON6_POSITION`).
pub const CMPSL_ICON6_POSITION: (f64, f64) = (0.314063, 0.510417);
/// CMPSL.UI's fourteen cup icons (`CUP_ICON_NODES`).
pub const CUP_ICON_NODES: [&str; 14] = [
    "COMP_ICON_1",
    "COMP_ICON_2",
    "COMP_ICON_3",
    "COMP_ICON_4",
    "COMP_ICON_5",
    "COMP_ICON_6",
    "COMP_ICON_7",
    "COMP_ICON_8",
    "COMP_ICON_9",
    "COMP_ICON_10",
    "COMP_ICON_11",
    "COMP_ICON_12",
    "COMP_ICON_13",
    "COMP_ICON_14",
];
/// Alpha scale of a faded (locked) graphic (`FADED_GRAPHIC_ALPHA`).
pub const FADED_GRAPHIC_ALPHA: f64 = 0.35;
/// CMPDS.UI's table lists (`CMPDS_LISTS`): round number, round name, place, points.
pub const CMPDS_LISTS: [&str; 4] = [
    "COMPETITION_TABLE_COLUMN_TYPE_ROUND_NUMBER_LIST_BOX",
    "COMPETITION_TABLE_COLUMN_TYPE_ROUND_NAME_LIST_BOX",
    "COMPETITION_TABLE_COLUMN_TYPE_PLACE_LIST_BOX",
    "COMPETITION_TABLE_COLUMN_TYPE_POINTS_LIST_BOX",
];
const CMPDS_PLACE_HEADER: &str = "COMPETITION_TABLE_COLUMN_TYPE_PLACE_HEADER_TEXT";
/// CMPDS.UI's table columns in their parent's units (`CMPDS_TABLE`): the name, place and points columns' x, one
/// parent unit in screen widths once TABLE_BACKGROUND has opened, and the gap between columns.
const CMPDS_TABLE: (f64, f64, f64, f64, f64) = (0.03719, 0.606055, 0.83437, 0.75625, 0.02);
/// The table rows' font (the headers' FONT 2).
const CMPDS_FONT: usize = 2;
/// VERTICAL_BOTTOM_BAR's PCEnter prompt: a click on it continues (CMPR, ENDC).
const BOTTOM_BAR_NODES: [&str; 3] = ["MENUBAR", "MENUBAR_ICON", "MENUBAR_PULSE"];

const MENU_PULSE_SECONDS: f64 = 0.266667;
const ARROW_PX: f64 = 19.0;
const ARROW_GAP_PX: f64 = 5.0;
const MENUBAR_ICON_NODES: [&str; 4] = ["MENUBAR_ICON", "MENUBAR_ICON2", "MENUBAR_PULSE", "MENUBAR_PULSE2"];
const DISABLED_TEXT_RGB: [f64; 3] = [155.0, 155.0, 155.0];
const PLAYER_ROW_RGBA: [u8; 4] = [255, 249, 135, 255];
const VOLBAR_PX: f64 = 168.0;
const VOLSLIDE_PX: f64 = 11.0;
const HSC_TABLE_NODES: [&str; 8] = [
    "HSC_TABLE_AREA",
    "VEHICLE_CLASS_TXT",
    "NAME_TITLE_TXT",
    "CAR_TITLE_TXT",
    "TIME_TITLE_TXT",
    "NAME_LIST",
    "CAR_LIST",
    "TIME_LIST",
];
const HSC_INSTANT_SECONDS: f64 = 0.001;
const CREDITS_SCROLL_RATE: f64 = 0.06;
/// RCRES.UI's code-set layout (`RCRES_LAYOUT`): the intro, then the list after the first confirm.
const RCRES_INTRO: (f64, f64) = (0.6, 0.652);
const RCRES_LIST: (f64, f64, f64) = (0.419, 0.47, 0.51667);
const RCRES_POSITION_HEIGHT: f64 = 0.042;
const RCRES_MOVE_SECONDS: f64 = 0.2;

pub const MAX_LAPS: u32 = 9;
pub const MAX_OPPONENTS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    Mix,
    Match,
}

impl FieldType {
    /// ROPT.UI's words for it (SAME, MIXED) or the TypeScript names (MATCH, MIX), in any case.
    pub fn parse(name: &str) -> Option<FieldType> {
        match name.to_uppercase().as_str() {
            "MIX" | "MIXED" => Some(FieldType::Mix),
            "MATCH" | "SAME" => Some(FieldType::Match),
            _ => None,
        }
    }
}

/// ROPT.UI's values plus the mode (`RaceOptions`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceOptions {
    pub laps: u32,
    /// 0 easy, 1 medium, 2 hard.
    pub difficulty: usize,
    pub mode: RaceMode,
    pub opponents: u32,
    pub field: FieldType,
    pub catch_up: bool,
}

impl RaceOptions {
    /// `validateRaceOptions`: ELIMINATION fixes 3 laps and 5 opponents, RACELINE, OVERTAKE and DRAFTING 5 opponents.
    fn fixed(mut self) -> RaceOptions {
        self.laps = self.laps.clamp(1, MAX_LAPS);
        self.opponents = self.opponents.min(MAX_OPPONENTS);
        match self.mode {
            RaceMode::Elimination => {
                self.laps = 3;
                self.opponents = 5;
            }
            RaceMode::Raceline | RaceMode::Overtake | RaceMode::Drafting => self.opponents = 5,
            _ => {}
        }
        self
    }
}

/// The settings the options pages change (`MenuSettings`, the ones this build has).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub engine_volume: f64,
    pub speech_volume: f64,
    pub race_music_volume: f64,
    pub menu_music_volume: f64,
    pub kph: bool,
    pub automatic: bool,
    pub autosave: bool,
    pub track_map: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            engine_volume: 1.0,
            speech_volume: 1.0,
            race_music_volume: 1.0,
            menu_music_volume: 1.0,
            kph: false,
            automatic: true,
            autosave: true,
            track_map: true,
        }
    }
}

/// A car the menus offer (`MenuCar`).
#[derive(Clone, Debug, PartialEq)]
pub struct MenuCar {
    pub id: String,
    pub name: String,
    pub liveries: Vec<String>,
    pub group: Option<String>,
    /// CAR.UI's TOPSPEED, AGILITY, ACCELERATION and WEIGHT bars, 0..1.
    pub ratings: [f64; 4],
}

/// A track the menus offer (`MenuTrack`).
#[derive(Clone, Debug, PartialEq)]
pub struct MenuTrack {
    pub id: String,
    pub name: String,
    pub group: Option<String>,
}

/// A row of the results (`RaceStanding`).
#[derive(Clone, Debug, PartialEq)]
pub struct ResultRow {
    pub car_name: String,
    /// The time column as `formatResultsRowTimes` writes it.
    pub time: String,
    pub eliminated: bool,
    /// The car's id, which a cup round's finishing order records.
    pub car_id: String,
}

/// What RCRES.UI shows for an OVERTAKE race.
#[derive(Clone, Debug, PartialEq)]
pub struct OvertakeResult {
    pub won: bool,
    pub overtakes: u32,
    pub required: f64,
    pub time_left: f64,
}

/// What RCRES.UI shows for a DRAFTING race.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftingResult {
    pub won: bool,
    pub caught: usize,
    pub rivals: usize,
    pub time_left: f64,
}

/// RCRES.UI for a race with no finishing order: OVERTAKE's or DRAFTING's result.
#[derive(Clone, Debug, PartialEq)]
pub enum TimedResult {
    Overtake(OvertakeResult),
    Drafting(DraftingResult),
}

impl TimedResult {
    /// `overtakeResultRows` / `draftingResultRows`: `TXT_RACE_RESULTS_WON` / `_LOST` in place of the finishing
    /// position, then OVERTAKE's count and target or DRAFTING's `OPPONENTS DRAFTED` count, and on a win the time left.
    pub fn rows(&self, assets: &UiAssets) -> (String, Vec<(String, String)>) {
        let tr = |key: &str, fallback: &str| assets.lookup(key).unwrap_or(fallback).to_owned();
        let (won, time_left, mut rows) = match self {
            TimedResult::Overtake(o) => (
                o.won,
                o.time_left,
                vec![
                    (
                        tr("TXT_GAME_RULE_OVERTAKE_NUMBER2", "NUMBER OF OVERTAKES:"),
                        o.overtakes.to_string(),
                    ),
                    (
                        tr("TXT_GAME_RULE_OVERTAKE_NUMBER", "REQUIRED NUMBER OF OVERTAKES:"),
                        o.required.to_string(),
                    ),
                ],
            ),
            TimedResult::Drafting(d) => (
                d.won,
                d.time_left,
                vec![(
                    tr("TXT_RACE_RESULTS_OPPONENTS_CAUGHT", "OPPONENTS DRAFTED"),
                    format!("{}/{}", d.caught, d.rivals),
                )],
            ),
        };
        if won {
            rows.push((
                tr("TXT_RACE_RESULTS_TIME_REMAINING", "TIME REMAINING"),
                format_hud_time(time_left),
            ));
        }
        let title = if won {
            tr("TXT_RACE_RESULTS_WON", "YOU WIN")
        } else {
            tr("TXT_RACE_RESULTS_LOST", "YOU LOSE")
        };
        (title, rows)
    }
}

/// A race to load.
#[derive(Clone, Debug, PartialEq)]
pub struct Launch {
    pub track: String,
    pub car: String,
    pub livery: Option<String>,
    pub options: RaceOptions,
    pub automatic: bool,
    /// AI cars that race first, before the FIELD picks (a QUICK RACE preset's participants).
    pub opponent_ids: Vec<String>,
    /// A cup round: the race is [`crate::cup::cup_round_setup`]'s for it (the cup's car, fixed field, track, laps,
    /// mode and difficulty), not the options above.
    pub cup: Option<CupLaunch>,
}

/// A COMP.DAT cup on CMPSL (`MenuCup`): playable when every round is a mode this build plays and its car, rivals and
/// tracks are installed.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuCup {
    pub definition: CupDefinition,
    pub playable: bool,
}

/// What the front end asks the game to do (`MenuCommand`).
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Launch(Launch),
    Restart(Launch),
    Resume,
    QuitToMenu,
    Sound(MenuSound),
    /// The options changed: the volumes, speed units and gearbox to apply (`applySettings`).
    Settings(Settings),
    /// Escape on the title screen (natively the game closes).
    Quit,
}

/// One frame's menu keys (`MenuInput`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub confirm: bool,
    pub back: bool,
    pub any_key: bool,
    /// P or Escape during the race.
    pub pause: bool,
    /// C or L on the car page: the car's next livery (CAR.UI's COLOUR_ICON).
    pub livery: bool,
    /// A click at a point in normalized screen space.
    pub click: Option<(f64, f64)>,
    /// The pointer moved to a point in normalized screen space.
    pub pointer: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    QuickRace,
    SinglePlayer,
    Options,
    Sub(State),
    Continue,
    Back,
    Launch,
    Resume,
    Restart,
    Quit,
    ResetControls,
    CupSelect,
    NextRound,
    CupMainMenu,
    RetireCup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Car,
    Track,
    Laps,
    Difficulty,
    Opponents,
    Field,
    CatchUp,
    EngineVolume,
    SpeechVolume,
    RaceMusicVolume,
    MenuMusicVolume,
    SpeedUnits,
    Transmission,
    Autosave,
    TrackMap,
    Cup,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Act(Act),
    Adjust(Key),
    /// Step a value by this much (the turntable's halves step the car back and on).
    Step(Key, i64),
    CarGroup(String),
    TrackGroup(String),
    /// CMODE.UI: pick the mode, then continue.
    Mode(RaceMode),
    /// CMPSL.UI COMP_ICON_n: select that cup (the selected one again enters it).
    Cup(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Group,
    Item,
}

struct ValueRow {
    button: &'static str,
    value: Option<&'static str>,
    /// AUDIO's slider: the bar node and its knob.
    slider: Option<(String, String)>,
}

struct Arrows {
    rows: Vec<ValueRow>,
    bar: &'static str,
    last_focus: Option<Option<String>>,
}

#[derive(Default)]
struct Extra {
    /// CAR/TRACK: the page last shown (animations restart only when it changes).
    page: Option<Page>,
    /// CMODE: the focused button whose texts are shown.
    shown: Option<Option<String>>,
    arrows: Option<Arrows>,
    /// RCRES: the list is open, and how far the titles have slid.
    results: Option<(bool, f64)>,
    /// CRED: the list's position and height.
    credits: Option<(f64, f64)>,
    dimmed: Vec<&'static str>,
    /// Graphics drawn at [`FADED_GRAPHIC_ALPHA`] (CMPSL's locked cups).
    faded: Vec<&'static str>,
    /// CMPR, ENDC: a click on the bottom bar's prompt confirms.
    confirm_on_bottom_bar: bool,
}

/// An open screen (`AppMenuScene`).
pub struct Scene {
    pub state: State,
    pub screen: UiScreen,
    actions: Vec<(&'static str, Action)>,
    extra: Extra,
}

impl Scene {
    fn action(&self, id: &str) -> Option<&Action> {
        self.actions
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(id))
            .map(|(_, action)| action)
    }
}

/// The front end's state machine.
pub struct MenuController {
    pub state: State,
    previous: Option<State>,
    history: Vec<State>,
    pub scene: Option<Scene>,
    pub cars: Vec<MenuCar>,
    pub tracks: Vec<MenuTrack>,
    car_groups: Vec<String>,
    track_groups: Vec<String>,
    car_index: usize,
    track_index: usize,
    livery_index: usize,
    pub car_page: Page,
    pub track_page: Page,
    pub race_options: RaceOptions,
    pub settings: Settings,
    quick_races: Vec<Launch>,
    quick_index: usize,
    active: Option<Launch>,
    standings: Vec<ResultRow>,
    results_player: Option<usize>,
    results_mode: Option<RaceMode>,
    results_timed: Option<TimedResult>,
    commands: Vec<Command>,
    cups: Vec<MenuCup>,
    /// The cup selected on CMPSL.
    cup_index: usize,
    /// The cup in progress; dropped on retire, main menu, quit and any race that is not one of its rounds.
    cup: Option<CupSession>,
    /// The cup kept after its last completed round (the TypeScript build's saved cup): CMPSL resumes it. Only RETIRE,
    /// confirming ENDC, the last round and starting another cup's round 1 drop it. It is mirrored to `cup_store`; a
    /// store that fails, or none, leaves it in memory only.
    saved_cup: Option<CupSession>,
    /// Where `saved_cup` is kept between runs (`localStorage`, a file, or a map in tests); `None` keeps it in memory.
    cup_store: Option<Box<dyn CupStore>>,
    /// From a cup round's launch until its finishing order is recorded.
    cup_round_pending: bool,
}

fn groups_of<'a>(groups: impl Iterator<Item = Option<&'a String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for group in groups.flatten() {
        if !out.contains(group) {
            out.push(group.clone());
        }
    }
    if out.len() >= 2 { out } else { Vec::new() }
}

fn wrap(value: i64, min: i64, max: i64, delta: i64) -> i64 {
    let span = max - min + 1;
    min + (value - min + delta).rem_euclid(span)
}

fn step_in_group(groups: &[Option<String>], index: usize, delta: i64, grouped: bool) -> usize {
    let group = groups.get(index).cloned().flatten();
    let members: Vec<usize> = (0..groups.len()).filter(|&i| !grouped || groups[i] == group).collect();
    if members.len() < 2 {
        return index;
    }
    let at = members.iter().position(|&i| i == index).unwrap_or(0) as i64;
    members[wrap(at, 0, members.len() as i64 - 1, delta) as usize]
}

/// Finishing position as fr3 prints it (`formatFinishingPosition`).
pub fn format_finishing_position(assets: &UiAssets, place: usize) -> String {
    let n = place.max(1);
    let teen = (11..=13).contains(&(n % 100));
    let suffix = if teen {
        "TH"
    } else {
        ["TH", "ST", "ND", "RD"].get(n % 10).copied().unwrap_or("TH")
    };
    let ordinal = ["", "1ST", "2ND", "3RD", "4TH", "5TH", "6TH", "7TH", "8TH"]
        .get(n)
        .copied()
        .unwrap_or("");
    let digits = if ordinal.is_empty() {
        None
    } else {
        assets
            .lookup(&format!("TXT_GENERAL_POSITION_{ordinal}"))
            .filter(|d| !d.is_empty())
    };
    let digits = digits.map_or_else(|| n.to_string(), str::to_owned);
    let suffix = assets
        .lookup(&format!("TXT_GENERAL_POSITION_{suffix}"))
        .unwrap_or(suffix);
    format!("{digits}{suffix}")
}

fn car_group_label(assets: &UiAssets, group: &str) -> String {
    let upper = group.to_uppercase();
    let key = match upper.as_str() {
        "CLASSIC" => "TXT_CAR_THEME_ROAD_1".to_owned(),
        "MODERN" => "TXT_CAR_THEME_ROAD_2".to_owned(),
        "OFFROAD" => "TXT_CAR_THEME_OFF_ROAD".to_owned(),
        _ => format!("TXT_CAR_THEME_{upper}"),
    };
    assets
        .lookup(&key)
        .map_or_else(|| group.replace('_', " "), str::to_owned)
}

fn track_group_label(assets: &UiAssets, group: &str) -> String {
    assets
        .lookup(&format!("TXT_TRACKS_THEME_{}", group.to_uppercase()))
        .map_or_else(|| group.replace('_', " "), str::to_owned)
}

/// Where a single-line draw item's text is painted (`drawnTextExtent`).
fn drawn_text_extent(assets: &UiAssets, item: &DrawItem) -> Option<UiRect> {
    let text = item.text.as_deref()?;
    let width = assets
        .measure_text(item.font, text)
        .unwrap_or(text.chars().count() as f64 * 9.0)
        / 640.0;
    let h = if item.text_justify.is_nan() {
        0
    } else {
        (item.text_justify.trunc().clamp(0.0, 8.0) as i32) % 3
    };
    let x = match h {
        1 => item.text_rect.x,
        2 => item.text_rect.x + item.text_rect.width - width,
        _ => item.text_rect.x + (item.text_rect.width - width) / 2.0,
    };
    Some(UiRect {
        x,
        y: item.rect.y,
        width,
        height: item.rect.height,
    })
}

/// Places a node at a screen position whatever its parent (`setNodeScreenPosition`).
fn set_screen_position(screen: &mut UiScreen, assets: &UiAssets, id: &str, x: f64, y: f64) {
    if !screen.set_position(id, 0.0, 0.0) {
        return;
    }
    let Some(origin) = screen.node_rect(assets, id) else {
        return;
    };
    screen.set_position(id, 1.0, 1.0);
    let Some(unit) = screen.node_rect(assets, id) else {
        return;
    };
    let sx = if unit.x - origin.x != 0.0 {
        unit.x - origin.x
    } else {
        1.0
    };
    let sy = if unit.y - origin.y != 0.0 {
        unit.y - origin.y
    } else {
        1.0
    };
    screen.set_position(id, (x - origin.x) / sx, (y - origin.y) / sy);
}

/// Fits CMPDS's table to its rows (`layoutCupDetailsTable`): the rows use the headers' FONT 2 (the lists have none,
/// so they would use the wide font 0), the place column right-aligns against the points column (its header too), and
/// the name column ends where the widest place starts, so a long round name is cut rather than drawn under the place.
/// Returns the name column's width.
fn layout_cup_details_table(screen: &mut UiScreen, assets: &UiAssets, places: &[String]) -> f64 {
    for id in CMPDS_LISTS {
        screen.set_font(id, CMPDS_FONT);
    }
    let (name_x, place_x, points_x, unit, gap) = CMPDS_TABLE;
    let place_width = points_x - place_x - gap;
    for id in [CMPDS_LISTS[2], CMPDS_PLACE_HEADER] {
        screen.set_size(id, Some(place_width), None);
        screen.set_text_justify(id, 2);
    }
    let widest = places
        .iter()
        .filter_map(|text| assets.measure_text(CMPDS_FONT, text))
        .map(|width| width / 640.0 / unit)
        .fold(0.0, f64::max);
    let name_width = (place_x + place_width - widest - gap / 2.0 - name_x).max(0.1);
    screen.set_size(CMPDS_LISTS[1], Some(name_width), None);
    name_width
}

/// The topmost of `ids` drawn under a point, by its rect or its text (`drawItemAt`).
fn draw_item_at(screen: &UiScreen, assets: &UiAssets, ids: &[&str], x: f64, y: f64) -> Option<String> {
    let items = screen.draw_items(assets);
    items
        .iter()
        .rev()
        .filter(|item| item.list_row.is_none() && ids.iter().any(|id| id.eq_ignore_ascii_case(&item.id)))
        .filter(|item| item.texture.is_some() || item.text.is_some())
        .find(|item| item.rect.contains(x, y) || drawn_text_extent(assets, item).is_some_and(|r| r.contains(x, y)))
        .map(|item| item.id.clone())
}

/// `text` cut to `max_width` reference pixels (a 640-wide screen) in `font`: unchanged when it fits, otherwise trimmed
/// at the end and closed with "..." (`fitTextLine`). Unchanged without the font.
fn fit_text_line(assets: &UiAssets, font: usize, text: &str, max_width: f64) -> String {
    let fits = |t: &str| assets.measure_text(font, t).is_none_or(|w| w <= max_width);
    if fits(text) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    for length in (1..chars.len()).rev() {
        let head: String = chars[..length].iter().collect();
        let cut = format!("{}...", head.trim_end());
        if fits(&cut) {
            return cut;
        }
    }
    "...".to_owned()
}

/// A race mode's short name (RCRES's MODETITLE strings), or the id spelled out for a mode this build lacks.
fn mode_name(assets: &UiAssets, gameplay_id: &str) -> String {
    crate::session::playable_mode(gameplay_id)
        .and_then(|mode| assets.lookup(mode_text(mode).0))
        .map_or_else(|| gameplay_id.replace('_', " "), str::to_owned)
}

/// CMPDS's next-round detail (`cupRoundDetail`): track, race type and laps; OVERTAKE and DRAFTING end on their clock
/// or target, never on laps, so their rounds show no lap count.
pub fn cup_round_detail(track: &str, mode: &str, gameplay_id: &str, laps: &str) -> String {
    if gameplay_id == "OVERTAKE" || gameplay_id == "DRAFTING" {
        format!("{track}, {mode}")
    } else {
        format!("{track}, {mode}, {laps}")
    }
}

fn pin_menu_bar(screen: &mut UiScreen, scope: &str, x: f64, y: f64) {
    screen.set_position(&format!("{scope}/MENUBAR"), x, y);
    screen.set_texture(&format!("{scope}/MENUBAR_ICON"), Some(PC_ENTER_ICON));
    screen.set_time_length(&format!("{scope}/MENUBAR_PULSE"), MENU_PULSE_SECONDS);
    screen.set_visible(&format!("{scope}/MENUBAR_PULSE2"), false);
    screen.set_visible(&format!("{scope}/MENUBAR_ICON2"), false);
}

fn arm_vertical_bar(screen: &mut UiScreen, scope: &str) {
    screen.set_texture(&format!("{scope}/MENUBAR_ICON"), Some(PC_ENTER_ICON));
    screen.set_time_length(&format!("{scope}/MENUBAR_PULSE"), MENU_PULSE_SECONDS);
}

impl MenuController {
    pub fn new(cars: Vec<MenuCar>, tracks: Vec<MenuTrack>, default_track: &str, quick_races: Vec<Launch>) -> Self {
        let track_index = tracks
            .iter()
            .position(|t| t.id.eq_ignore_ascii_case(default_track))
            .unwrap_or(0);
        MenuController {
            state: State::Start,
            previous: None,
            history: Vec::new(),
            scene: None,
            car_groups: groups_of(cars.iter().map(|c| c.group.as_ref())),
            track_groups: groups_of(tracks.iter().map(|t| t.group.as_ref())),
            cars,
            tracks,
            car_index: 0,
            track_index,
            livery_index: 0,
            car_page: Page::Item,
            track_page: Page::Item,
            race_options: RaceOptions {
                laps: 3,
                difficulty: 1,
                mode: RaceMode::Racing,
                opponents: MAX_OPPONENTS,
                field: FieldType::Mix,
                catch_up: false,
            },
            settings: Settings::default(),
            quick_races,
            quick_index: 0,
            active: None,
            standings: Vec::new(),
            results_player: None,
            results_mode: None,
            results_timed: None,
            commands: Vec::new(),
            cups: Vec::new(),
            cup_index: 0,
            cup: None,
            saved_cup: None,
            cup_store: None,
            cup_round_pending: false,
        }
    }

    /// The cups CMPSL offers; the first playable one is selected.
    pub fn set_cups(&mut self, cups: Vec<MenuCup>) {
        self.cup_index = cups.iter().position(|c| c.playable).unwrap_or(0);
        self.cups = cups;
        self.select_saved_cup();
    }

    /// Keep the saved cup in `store` from now on, and resume the one it holds (`loadCupProgress`): CMPSL then opens on
    /// it. A save that does not check out against the cups (set them first) is removed.
    pub fn set_cup_store(&mut self, mut store: Box<dyn CupStore>) {
        self.saved_cup = load_cup_progress(store.as_mut(), &self.cups).map(|restored| restored.session);
        self.cup_store = Some(store);
        self.select_saved_cup();
    }

    /// CMPSL opens on the saved cup.
    fn select_saved_cup(&mut self) {
        let saved = (self.saved_cup.as_ref())
            .and_then(|saved| (self.cups.iter()).position(|c| c.playable && c.definition.id == saved.definition.id));
        if let Some(index) = saved {
            self.cup_index = index;
        }
    }

    /// `saveCup`: after a completed round. A finished cup has nothing left to resume, so its save is removed.
    fn save_cup(&mut self) {
        let Some(cup) = self.cup.as_ref() else { return };
        if cup.finished() {
            self.clear_saved_cup();
            return;
        }
        self.saved_cup = Some(cup.clone());
        if let Some(store) = self.cup_store.as_mut() {
            save_cup_progress(store.as_mut(), cup);
        }
    }

    /// `clearSavedCup`.
    fn clear_saved_cup(&mut self) {
        self.saved_cup = None;
        if let Some(store) = self.cup_store.as_mut() {
            clear_cup_progress(store.as_mut());
        }
    }

    pub fn cups(&self) -> &[MenuCup] {
        &self.cups
    }

    /// The cup selected on CMPSL.
    pub fn cup_index(&self) -> usize {
        self.cup_index
    }

    /// The cup in progress.
    pub fn cup(&self) -> Option<&CupSession> {
        self.cup.as_ref()
    }

    /// The cup kept between rounds, which CMPSL resumes.
    pub fn saved_cup(&self) -> Option<&CupSession> {
        self.saved_cup.as_ref()
    }

    fn car_name(&self, car_id: &str) -> String {
        self.cars
            .iter()
            .find(|c| c.id.eq_ignore_ascii_case(car_id))
            .map_or_else(|| car_id.to_owned(), |c| c.name.clone())
    }

    /// Opens the title screen (call once the assets are in).
    pub fn start(&mut self, assets: &UiAssets) {
        self.open(assets, State::Start);
    }

    pub fn drain_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.commands)
    }

    /// The car and livery CAR.UI's turntable shows (`previewCar`): on the car page, not the group page.
    pub fn turntable_car(&self) -> Option<(&MenuCar, Option<&String>)> {
        if self.state != State::CarSelect || self.car_page != Page::Item {
            return None;
        }
        let car = self.car()?;
        Some((car, car.liveries.get(self.livery_index)))
    }

    /// `setCarLiveries` with `dedupeCarLiveries`' answer for a car whose liveries all look the same: it keeps its
    /// first, so the car page shows no C prompt for it and C changes nothing.
    pub fn single_livery(&mut self, assets: &UiAssets, car_id: &str) {
        let Some(car) = self.cars.iter_mut().find(|c| c.id == car_id) else {
            return;
        };
        car.liveries.truncate(1);
        if self.car().is_some_and(|c| c.id == car_id) {
            self.livery_index = 0;
        }
        self.refresh(assets);
    }

    pub fn car(&self) -> Option<&MenuCar> {
        self.cars.get(self.car_index)
    }

    pub fn track(&self) -> Option<&MenuTrack> {
        self.tracks.get(self.track_index)
    }

    fn sound(&mut self, sound: MenuSound) {
        self.commands.push(Command::Sound(sound));
    }

    /// One frame: animations, then the keys (`MenuController.update`), then the screen's per-frame hook.
    pub fn update(&mut self, assets: &UiAssets, dt: f64, input: Input) {
        if let Some(scene) = &mut self.scene {
            scene.screen.update(dt);
        }
        let input = self.filter_input(assets, input);
        self.handle(assets, input);
        self.tick(assets, dt);
    }

    fn handle(&mut self, assets: &UiAssets, input: Input) {
        match self.state {
            State::InGame => {
                if input.pause {
                    self.reset(assets, State::Pause);
                }
                return;
            }
            State::Loading => {
                return;
            }
            State::Start => {
                if input.back {
                    self.commands.push(Command::Quit);
                } else if input.any_key || input.confirm || input.click.is_some() {
                    self.sound(MenuSound::Confirm);
                    self.reset(assets, State::MainMenu);
                }
                return;
            }
            _ => {}
        }
        if input.back {
            self.activate(assets, Act::Back);
            return;
        }
        if self.state == State::Pause && input.pause {
            self.activate(assets, Act::Resume);
            return;
        }
        let liveries = self.turntable_car().map_or(0, |(car, _)| car.liveries.len());
        if input.livery && liveries > 1 {
            self.livery_index = (self.livery_index + 1) % liveries;
            self.sound(MenuSound::Navigate);
        }
        let Some(scene) = &self.scene else { return };
        let focused = scene.screen.focused_id().map(str::to_owned);
        let horizontal = if input.left {
            -1
        } else if input.right {
            1
        } else {
            0
        };
        let key = if horizontal != 0 {
            self.horizontal_key(focused.as_deref())
        } else {
            None
        };
        if let Some(key) = key {
            if self.apply_adjust(assets, key, horizontal) {
                self.sound(MenuSound::Navigate);
            }
        } else if let Some(scene) = &mut self.scene {
            let direction = [
                (input.up, Direction::Up),
                (input.down, Direction::Down),
                (input.left, Direction::Left),
                (input.right, Direction::Right),
            ]
            .into_iter()
            .find_map(|(on, d)| on.then_some(d));
            if let Some(direction) = direction {
                scene.screen.move_focus(direction);
            }
        }
        if let (Some((x, y)), Some(scene)) = (input.pointer, &mut self.scene) {
            scene.screen.pointer_move(assets, x, y);
        }
        let now = self
            .scene
            .as_ref()
            .and_then(|s| s.screen.focused_id().map(str::to_owned));
        if self.scene.is_some() && focused != now {
            self.sound(MenuSound::Navigate);
        }
        if let Some((x, y)) = input.click {
            let hit = self.scene.as_mut().and_then(|s| s.screen.pointer_move(assets, x, y));
            let action = hit
                .and_then(|id| self.scene.as_ref().and_then(|s| s.action(&id).cloned()))
                .or_else(|| self.pointer_action(assets, x, y));
            if let Some(action) = action {
                self.run_action(assets, action);
            }
        } else if input.confirm {
            let action = now.and_then(|id| self.scene.as_ref().and_then(|s| s.action(&id).cloned()));
            match action {
                Some(action) => {
                    self.run_action(assets, action);
                }
                None => self.confirm_default(assets),
            }
        }
    }

    fn horizontal_key(&self, focused: Option<&str>) -> Option<Key> {
        if let Some(Action::Adjust(key)) = focused.and_then(|id| self.scene.as_ref()?.action(id)) {
            return Some(*key);
        }
        match self.state {
            State::CarSelect if self.car_page == Page::Item => Some(Key::Car),
            State::TrackSelect if self.track_page == Page::Item => Some(Key::Track),
            State::CupSelect => Some(Key::Cup),
            _ => None,
        }
    }

    fn confirm_default(&mut self, assets: &UiAssets) {
        match self.state {
            State::CarSelect
            | State::TrackSelect
            | State::ModeSelect
            | State::Results
            | State::CupSelect
            | State::CupDetails
            | State::CupStandings
            | State::CupEnd => {
                self.activate(assets, Act::Continue);
            }
            State::RaceOptions => {
                self.activate(assets, Act::Launch);
            }
            _ => {}
        }
    }

    fn run_action(&mut self, assets: &UiAssets, action: Action) -> bool {
        match action {
            Action::Act(act) => self.activate(assets, act),
            Action::Adjust(key) => {
                let changed = self.apply_adjust(assets, key, 1);
                if changed {
                    self.sound(MenuSound::Navigate);
                }
                changed
            }
            Action::Step(key, step) => {
                let changed = self.apply_adjust(assets, key, step);
                if changed {
                    self.sound(MenuSound::Navigate);
                }
                changed
            }
            Action::CarGroup(group) => self.select_car_group(assets, Some(group), true),
            Action::TrackGroup(group) => self.select_track_group(assets, Some(group), true),
            Action::Mode(mode) => {
                if !self.state.is_race_setup() {
                    return false;
                }
                self.sound(MenuSound::Confirm);
                self.race_options = RaceOptions {
                    mode,
                    ..self.race_options
                }
                .fixed();
                self.refresh(assets);
                self.activate(assets, Act::Continue)
            }
            Action::Cup(index) => self.select_cup(assets, index),
        }
    }

    /// CMPSL: a click on a cup's icon selects it; on the selected one it enters it (`selectCup`).
    fn select_cup(&mut self, assets: &UiAssets, index: usize) -> bool {
        if self.state != State::CupSelect || index >= self.cups.len() {
            return false;
        }
        if index == self.cup_index {
            return self.activate(assets, Act::Continue);
        }
        self.cup_index = index;
        self.sound(MenuSound::Navigate);
        self.refresh(assets);
        true
    }

    fn pointer_action(&self, assets: &UiAssets, x: f64, y: f64) -> Option<Action> {
        // The car page steps the car back or on with a click on the turntable's left or right half; the track page
        // steps with a click on its right half (TRACK_CYCLE_RECT).
        match self.state {
            State::CarSelect if self.car_page == Page::Item => {
                let [rx, ry, rw, rh] = crate::turntable::RECT;
                let inside = x >= rx && x <= rx + rw && y >= ry && y <= ry + rh;
                inside.then(|| Action::Step(Key::Car, if x < rx + rw / 2.0 { -1 } else { 1 }))
            }
            State::TrackSelect if self.track_page == Page::Item => (x >= 0.5).then_some(Action::Adjust(Key::Track)),
            State::CupSelect => {
                let screen = &self.scene.as_ref()?.screen;
                let hit = draw_item_at(screen, assets, &CUP_ICON_NODES, x, y)?;
                let index = CUP_ICON_NODES.iter().position(|id| id.eq_ignore_ascii_case(&hit))?;
                Some(Action::Cup(index))
            }
            _ => None,
        }
    }

    /// The race finished: RCRES.UI over it (`finishRace`).
    pub fn finish_race(
        &mut self,
        assets: &UiAssets,
        rows: Vec<ResultRow>,
        player: Option<usize>,
        mode: RaceMode,
        timed: Option<TimedResult>,
    ) {
        if self.state != State::InGame {
            return;
        }
        if let Some(cup) = &mut self.cup
            && self.cup_round_pending
            && !cup.finished()
        {
            let finishers: Vec<CupFinisher> = (rows.iter().enumerate())
                .map(|(index, row)| CupFinisher {
                    car_id: row.car_id.clone(),
                    is_player: Some(index) == player,
                })
                .collect();
            if let Err(error) = cup.record_round(&finishers) {
                log::warn!("cup: {error}");
            }
            self.cup_round_pending = false;
            self.save_cup();
        }
        self.standings = rows;
        self.results_player = player;
        self.results_mode = Some(mode);
        self.results_timed = timed;
        self.reset(assets, State::Results);
    }

    /// A race started without the menus (a command line or a page address that names one): the front end waits for
    /// it as if it had launched it, so its results, RETRY and EXIT work.
    pub fn external_launch(&mut self, assets: &UiAssets, setup: &crate::session::RaceSetup, field: FieldType) {
        let launch = Launch {
            track: setup.track.clone(),
            car: setup.car.clone(),
            livery: None,
            options: RaceOptions {
                laps: setup.laps.max(1.0) as u32,
                difficulty: setup.difficulty,
                mode: setup.mode,
                opponents: setup.opponent_count as u32,
                field,
                catch_up: setup.catch_up,
            },
            automatic: setup.automatic,
            // RETRY races the same cars, the sweep lineup included.
            opponent_ids: crate::session::race_opponents(setup, &setup.car),
            cup: None,
        };
        self.race_options = launch.options;
        self.active = Some(launch);
        self.reset(assets, State::Loading);
    }

    /// The race launched last, which RETRY launches again.
    pub fn active_launch(&self) -> Option<&Launch> {
        self.active.as_ref()
    }

    /// The race is loaded and running.
    pub fn race_started(&mut self, assets: &UiAssets) {
        if self.state == State::Loading {
            self.reset(assets, State::InGame);
        }
    }

    /// The race failed to load: back to the main menu.
    pub fn race_failed(&mut self, assets: &UiAssets) {
        self.end_cup();
        self.active = None;
        self.reset(assets, State::MainMenu);
    }

    fn activate(&mut self, assets: &UiAssets, act: Act) -> bool {
        let sound = if act == Act::Back {
            MenuSound::Back
        } else {
            MenuSound::Confirm
        };
        let at = self.commands.len();
        let done = match act {
            Act::QuickRace => {
                if self.quick_races.is_empty() {
                    return false;
                }
                let mut launch = self.quick_races[self.quick_index].clone();
                self.quick_index = (self.quick_index + 1) % self.quick_races.len();
                launch.automatic = self.settings.automatic;
                self.end_cup();
                self.launch(assets, launch, false);
                true
            }
            Act::SinglePlayer => {
                self.go(assets, State::ModeSelect);
                true
            }
            Act::Options => {
                self.go(assets, State::Options);
                true
            }
            Act::Sub(state) => {
                self.go(assets, state);
                true
            }
            Act::Continue => self.continue_flow(assets),
            Act::Back => self.back(assets),
            Act::Launch if self.state == State::CupDetails => self.launch_cup_round(assets),
            Act::Launch => {
                let Some(car) = self.car() else { return false };
                let launch = Launch {
                    track: self.track().map_or_else(String::new, |t| t.id.clone()),
                    car: car.id.clone(),
                    livery: car.liveries.get(self.livery_index).cloned(),
                    options: self.race_options,
                    automatic: self.settings.automatic,
                    opponent_ids: Vec::new(),
                    cup: None,
                };
                self.end_cup();
                self.launch(assets, launch, false);
                true
            }
            Act::Resume => {
                self.commands.push(Command::Resume);
                self.reset(assets, State::InGame);
                true
            }
            Act::Restart => {
                let Some(active) = self.active.clone() else {
                    return false;
                };
                self.launch(assets, active, true);
                true
            }
            Act::Quit => {
                self.end_cup();
                self.release_race();
                self.reset(assets, State::MainMenu);
                true
            }
            Act::ResetControls => {
                self.refresh(assets);
                true
            }
            Act::CupSelect => {
                if self.cups.is_empty() {
                    return false;
                }
                self.go(assets, State::CupSelect);
                true
            }
            Act::NextRound => {
                if self.cup.as_ref().is_none_or(CupSession::finished) {
                    return false;
                }
                self.go(assets, State::CupDetails);
                true
            }
            Act::CupMainMenu => {
                self.end_cup();
                self.release_race();
                self.reset(assets, State::MainMenu);
                true
            }
            Act::RetireCup => {
                self.end_cup();
                self.clear_saved_cup();
                self.release_race();
                self.history = vec![State::MainMenu];
                self.open(assets, State::CupSelect);
                true
            }
        };
        if done {
            self.commands.insert(at, Command::Sound(sound));
        }
        done
    }

    fn launch(&mut self, assets: &UiAssets, launch: Launch, restart: bool) {
        self.active = Some(launch.clone());
        self.standings.clear();
        self.commands.push(if restart {
            Command::Restart(launch)
        } else {
            Command::Launch(launch)
        });
        self.reset(assets, State::Loading);
    }

    /// CMPDS's ACCEPT: the cup's next round with its car, field, track, laps, mode and difficulty (`launchCupRound`).
    fn launch_cup_round(&mut self, assets: &UiAssets) -> bool {
        let Some(cup) = &self.cup else { return false };
        let Some((round, mode)) = cup.current_round() else {
            return false;
        };
        let first = cup.round_index() == 0;
        let definition = &cup.definition;
        let difficulty = fr3_formats::databases::DifficultyLevel::ALL
            .iter()
            .position(|level| *level == definition.difficulty)
            .unwrap_or(1);
        let launch = Launch {
            track: round.track_id.clone(),
            car: definition.player_car_id.clone(),
            livery: None,
            options: RaceOptions {
                laps: round.laps.max(1.0) as u32,
                difficulty,
                mode,
                opponents: definition.opponent_car_ids.len() as u32,
                field: FieldType::Mix,
                catch_up: true,
            },
            automatic: self.settings.automatic,
            opponent_ids: definition.opponent_car_ids.clone(),
            cup: Some(CupLaunch {
                cup: definition.id.clone(),
                round: cup.round_index() + 1,
            }),
        };
        // One cup in progress at a time: starting round 1 of a cup drops the one kept from before.
        if first {
            self.clear_saved_cup();
        }
        self.cup_round_pending = true;
        self.launch(assets, launch, false);
        true
    }

    /// Drops the cup in progress (`endCup`); the one kept between rounds stays.
    fn end_cup(&mut self) {
        self.cup = None;
        self.cup_round_pending = false;
    }

    fn release_race(&mut self) {
        if self.active.take().is_some() {
            self.commands.push(Command::QuitToMenu);
        }
        self.standings.clear();
    }

    fn continue_flow(&mut self, assets: &UiAssets) -> bool {
        match self.state {
            State::ModeSelect => {
                if self.cars.is_empty() {
                    return false;
                }
                self.open_car_select(assets);
                true
            }
            State::CarSelect => {
                if self.car_page == Page::Group {
                    let group = self.car().and_then(|c| c.group.clone());
                    return self.select_car_group(assets, group, true);
                }
                self.track_page = if self.track_groups.is_empty() {
                    Page::Item
                } else {
                    Page::Group
                };
                self.go(assets, State::TrackSelect);
                true
            }
            State::TrackSelect => {
                if self.track_page == Page::Group {
                    let group = self.track().and_then(|t| t.group.clone());
                    return self.select_track_group(assets, group, true);
                }
                self.go(assets, State::RaceOptions);
                true
            }
            State::RaceOptions => self.activate(assets, Act::Launch),
            State::Results => {
                self.reset(assets, self.after_results());
                true
            }
            State::CupSelect => {
                let Some(cup) = self.cups.get(self.cup_index) else {
                    return false;
                };
                if !cup.playable {
                    return false;
                }
                // The kept cup resumes at its next round; any other cup starts over (and drops the kept one once its
                // round 1 is launched).
                let resumed = (self.saved_cup.as_ref()).filter(|saved| saved.definition.id == cup.definition.id);
                let session = match resumed {
                    Some(saved) => Ok(saved.clone()),
                    None => CupSession::new(cup.definition.clone()),
                };
                match session {
                    Ok(session) => self.cup = Some(session),
                    Err(error) => {
                        log::warn!("cup: {error}");
                        return false;
                    }
                }
                self.cup_round_pending = false;
                self.go(assets, State::CupDetails);
                true
            }
            State::CupDetails => self.launch_cup_round(assets),
            State::CupStandings => {
                if self.cup.as_ref().is_some_and(CupSession::finished) {
                    self.release_race();
                    self.reset(assets, State::CupEnd);
                } else {
                    self.reset(assets, State::CupRoundEnd);
                }
                true
            }
            State::CupEnd => {
                self.end_cup();
                self.clear_saved_cup();
                self.release_race();
                self.reset(assets, State::MainMenu);
                true
            }
            s if s.is_options() => self.back(assets),
            _ => false,
        }
    }

    /// RCRES moves on to RCEND, or in a cup to CMPR.
    fn after_results(&self) -> State {
        if self.cup.is_some() {
            State::CupStandings
        } else {
            State::RaceEnd
        }
    }

    fn open_car_select(&mut self, assets: &UiAssets) {
        self.car_page = if self.car_groups.is_empty() {
            Page::Item
        } else {
            Page::Group
        };
        self.go(assets, State::CarSelect);
    }

    fn select_car_group(&mut self, assets: &UiAssets, group: Option<String>, open_item: bool) -> bool {
        if self.state != State::CarSelect {
            return false;
        }
        if !self.car_groups.is_empty()
            && let Some(group) = &group
            && self.car().and_then(|c| c.group.as_ref()) != Some(group)
        {
            let Some(first) = self.cars.iter().position(|c| c.group.as_ref() == Some(group)) else {
                return false;
            };
            self.car_index = first;
            self.livery_index = 0;
        }
        if open_item {
            self.car_page = Page::Item;
        }
        self.refresh(assets);
        true
    }

    fn select_track_group(&mut self, assets: &UiAssets, group: Option<String>, open_item: bool) -> bool {
        if self.state != State::TrackSelect {
            return false;
        }
        if !self.track_groups.is_empty()
            && let Some(group) = &group
            && self.track().and_then(|t| t.group.as_ref()) != Some(group)
        {
            let Some(first) = self.tracks.iter().position(|t| t.group.as_ref() == Some(group)) else {
                return false;
            };
            self.track_index = first;
        }
        if open_item {
            self.track_page = Page::Item;
        }
        self.refresh(assets);
        true
    }

    fn apply_adjust(&mut self, assets: &UiAssets, key: Key, step: i64) -> bool {
        let o = self.race_options;
        let s = self.settings;
        let changed = match key {
            Key::Car => {
                let groups: Vec<Option<String>> = self.cars.iter().map(|c| c.group.clone()).collect();
                let next = step_in_group(&groups, self.car_index, step, !self.car_groups.is_empty());
                if next == self.car_index {
                    return false;
                }
                self.car_index = next;
                self.livery_index = 0;
                true
            }
            Key::Track => {
                let groups: Vec<Option<String>> = self.tracks.iter().map(|t| t.group.clone()).collect();
                let next = step_in_group(&groups, self.track_index, step, !self.track_groups.is_empty());
                if next == self.track_index {
                    return false;
                }
                self.track_index = next;
                true
            }
            Key::Laps => {
                self.race_options.laps = wrap(i64::from(o.laps), 1, i64::from(MAX_LAPS), step) as u32;
                true
            }
            Key::Opponents => {
                self.race_options.opponents = wrap(i64::from(o.opponents), 0, i64::from(MAX_OPPONENTS), step) as u32;
                true
            }
            Key::Difficulty => {
                self.race_options.difficulty = wrap(o.difficulty as i64, 0, 2, step) as usize;
                true
            }
            Key::Field => {
                self.race_options.field = if o.field == FieldType::Mix {
                    FieldType::Match
                } else {
                    FieldType::Mix
                };
                true
            }
            Key::CatchUp => {
                self.race_options.catch_up = !o.catch_up;
                true
            }
            Key::EngineVolume | Key::SpeechVolume | Key::RaceMusicVolume | Key::MenuMusicVolume => {
                let value = match key {
                    Key::EngineVolume => &mut self.settings.engine_volume,
                    Key::SpeechVolume => &mut self.settings.speech_volume,
                    Key::RaceMusicVolume => &mut self.settings.race_music_volume,
                    _ => &mut self.settings.menu_music_volume,
                };
                let next = (((*value + step as f64 * 0.1) * 100.0).round() / 100.0).clamp(0.0, 1.0);
                let changed = next != *value;
                *value = next;
                changed
            }
            Key::SpeedUnits => {
                self.settings.kph = !s.kph;
                true
            }
            Key::Transmission => {
                self.settings.automatic = !s.automatic;
                true
            }
            Key::Autosave => {
                self.settings.autosave = !s.autosave;
                true
            }
            Key::TrackMap => {
                self.settings.track_map = !s.track_map;
                true
            }
            Key::Cup => {
                if self.state != State::CupSelect || self.cups.len() < 2 {
                    return false;
                }
                self.cup_index = wrap(self.cup_index as i64, 0, self.cups.len() as i64 - 1, step) as usize;
                true
            }
        };
        self.race_options = self.race_options.fixed();
        let changed = changed
            && (self.race_options != o || self.settings != s || matches!(key, Key::Car | Key::Track | Key::Cup));
        if changed {
            self.refresh(assets);
        }
        if self.settings != s {
            self.commands.push(Command::Settings(self.settings));
        }
        changed
    }

    fn back(&mut self, assets: &UiAssets) -> bool {
        match self.state {
            State::MainMenu => {
                self.reset(assets, State::Start);
                return true;
            }
            State::CarSelect if self.car_page == Page::Item && !self.car_groups.is_empty() => {
                self.car_page = Page::Group;
                self.refresh(assets);
                return true;
            }
            State::TrackSelect if self.track_page == Page::Item && !self.track_groups.is_empty() => {
                self.track_page = Page::Group;
                self.refresh(assets);
                return true;
            }
            State::Pause => {
                self.commands.push(Command::Resume);
                self.reset(assets, State::InGame);
                return true;
            }
            State::Results => {
                self.reset(assets, self.after_results());
                return true;
            }
            // Before round 1 nothing has been raced: leaving drops the cup. Mid-cup, BACK returns to ERND.
            State::CupDetails => {
                if self.cup.as_ref().is_some_and(|cup| cup.round_index() == 0) {
                    self.end_cup();
                }
            }
            // CMPR and ENDC have only the continue prompt: Esc moves on as well.
            State::CupStandings | State::CupEnd => return self.continue_flow(assets),
            // Esc never drops a cup: it goes back to the standings.
            State::CupRoundEnd => {
                self.reset(assets, State::CupStandings);
                return true;
            }
            State::RaceEnd => {
                self.release_race();
                self.reset(assets, State::MainMenu);
                return true;
            }
            State::Start | State::InGame | State::Loading => return false,
            _ => {}
        }
        if let Some(previous) = self.history.pop() {
            if previous == State::Pause {
                self.reset(assets, State::Pause);
            } else {
                self.open(assets, previous);
            }
            return true;
        }
        if self.state.is_race_setup() || self.state.is_options() {
            self.reset(assets, State::MainMenu);
            return true;
        }
        false
    }

    fn go(&mut self, assets: &UiAssets, state: State) {
        self.history.push(self.state);
        self.open(assets, state);
    }

    fn reset(&mut self, assets: &UiAssets, state: State) {
        self.history.clear();
        self.open(assets, state);
    }

    fn open(&mut self, assets: &UiAssets, state: State) {
        if state != self.state {
            self.previous = Some(self.state);
        }
        self.state = state;
        self.scene = match self.build(assets, state) {
            Ok(scene) => scene,
            Err(error) => {
                log::warn!("menu: {error}");
                None
            }
        };
        self.refresh(assets);
        self.tick(assets, 0.0);
    }

    /// Whether the options were opened from the pause screen (they then show over the race).
    pub fn in_game_options(&self) -> bool {
        self.state.is_options() && self.history.contains(&State::Pause)
    }

    fn reveal(screen: &mut UiScreen, id: &str, on: bool) {
        screen.reveal(id, on);
    }

    fn build(&self, assets: &UiAssets, state: State) -> Result<Option<Scene>, String> {
        let Some(path) = state.script() else { return Ok(None) };
        let mut screen = UiScreen::load(assets, path)?;
        if let Some(title) = state.title() {
            screen.set_text("TITLE", Some(title));
        }
        screen.set_texture("BACK_ICON", Some(PC_ESCAPE_ICON));
        // `view.inGameOptions`: the options opened from PAUSE run over the race.
        let over_race = state.is_options() && self.history.contains(&State::Pause);
        let in_game = |screen: &mut UiScreen| {
            if over_race {
                let id = screen.id.clone();
                screen.set_texture(&id, None);
            }
            screen.set_visible("IN_GAME_DARK_STRIP", over_race);
        };
        let return_focus = |screen: &mut UiScreen, map: &[(State, &str)]| {
            if let Some((_, id)) = map.iter().find(|(s, _)| Some(*s) == self.previous) {
                screen.set_focus(Some(id));
            }
        };
        let mut actions: Vec<(&'static str, Action)> = Vec::new();
        let mut extra = Extra::default();
        let value_rows = |rows: &[(&'static str, &'static str)]| -> Vec<ValueRow> {
            rows.iter()
                .map(|(b, v)| ValueRow {
                    button: b,
                    value: (!v.is_empty()).then_some(*v),
                    slider: None,
                })
                .collect()
        };
        match state {
            State::Start => {
                screen.set_text("BUTTON1", Some("TXT_START_PRESS_ANY_KEY_PC"));
                screen.set_text_raw("VERSION", None);
            }
            State::MainMenu => {
                for id in ["BUTTON1", "BUTTON2", "BUTTON3", "BUTTON4"] {
                    Self::reveal(&mut screen, id, true);
                }
                // MULTIPLAYER has no split screen here. BUTTON5 (EXIT TO OS in the script) becomes SHUFFLE COMPETITION
                // when COMP.DAT has cups.
                screen.set_enabled("BUTTON3", false);
                let cups = !self.cups.is_empty();
                Self::reveal(&mut screen, "BUTTON5", cups);
                if cups {
                    screen.set_text("BUTTON5", Some("TXT_MENU_BUTTON_COMPETITION"));
                }
                Self::reveal(&mut screen, "BUTTON6", false);
                screen.set_text_raw("GAME_VERSION_INFO", None);
                screen.enable_selection_bar("MENUBAR");
                screen.set_focus(Some("BUTTON1"));
                return_focus(
                    &mut screen,
                    &[
                        (State::ModeSelect, "BUTTON2"),
                        (State::Options, "BUTTON4"),
                        (State::CupSelect, "BUTTON5"),
                    ],
                );
                actions = vec![
                    ("BUTTON1", Action::Act(Act::QuickRace)),
                    ("BUTTON2", Action::Act(Act::SinglePlayer)),
                    ("BUTTON4", Action::Act(Act::Options)),
                ];
                if cups {
                    actions.push(("BUTTON5", Action::Act(Act::CupSelect)));
                }
            }
            State::ModeSelect => {
                let modes = [
                    ("BUTTON1", RaceMode::Racing),
                    ("BUTTON2", RaceMode::RacingBoost),
                    ("BUTTON3", RaceMode::Elimination),
                    ("BUTTON4", RaceMode::Raceline),
                    ("BUTTON5", RaceMode::Overtake),
                    ("BUTTON6", RaceMode::Drafting),
                ];
                for i in 1..=17 {
                    Self::reveal(&mut screen, &format!("BUTTON{i}"), i <= modes.len());
                }
                for (id, mode) in modes {
                    screen.set_texture(id, Some(mode_icon(mode)));
                    actions.push((id, Action::Mode(mode)));
                }
                let id = screen.id.clone();
                pin_menu_bar(&mut screen, &id, 0.1392, 0.4521);
                let focus = modes
                    .iter()
                    .find(|(_, m)| *m == self.race_options.mode)
                    .map_or("BUTTON1", |(id, _)| id);
                screen.set_focus(Some(focus));
            }
            State::CarSelect => {
                let id = screen.id.clone();
                screen.set_texture(&id, Some(CAR_BACKGROUND));
                screen.set_texture("GROUPWINDOW/BACK_ICON", Some(PC_ESCAPE_ICON));
                screen.set_texture("CARINFOWINDOW/BACK_ICON", Some(PC_ESCAPE_ICON));
                screen.set_text("GROUPWINDOW/TITLE", Some("TXT_TITLE_CAR_THEME"));
                screen.set_text("CARINFOWINDOW/TITLE", Some("TXT_TITLE_CAR_SELECT"));
                screen.set_texture("COLOUR_ICON", Some(PC_KEY_C_ICON));
                screen.set_text_raw("LOCKEDTEXT", None);
                screen.set_text_raw("FR3_PAGE_HELPER_TEXT", None);
                pin_menu_bar(&mut screen, "CARNAMEWINDOW", 0.0579, 0.1687);
                for i in 0..8 {
                    let id: &'static str = [
                        "BUTTON1", "BUTTON2", "BUTTON3", "BUTTON4", "BUTTON5", "BUTTON6", "BUTTON7", "BUTTON8",
                    ][i];
                    let group = self.car_groups.get(i);
                    Self::reveal(&mut screen, id, group.is_some());
                    if let Some(group) = group {
                        screen.set_text_raw(id, Some(&car_group_label(assets, group)));
                        actions.push((id, Action::CarGroup(group.clone())));
                    }
                }
                screen.enable_selection_bar("GROUPWINDOW/MENUBAR");
            }
            State::TrackSelect => {
                screen.set_texture("GROUPWINDOW/BACK_ICON", Some(PC_ESCAPE_ICON));
                screen.set_texture("TRACKINFOWINDOW/BACK_ICON", Some(PC_ESCAPE_ICON));
                screen.set_text("GROUPWINDOW/TITLE", Some("TXT_TITLE_TRACK_THEME"));
                screen.set_text("TRACKINFOWINDOW/TITLE", Some("TXT_TITLE_TRACK_SELECT"));
                screen.set_text_raw("UNLOCKTEXT", None);
                Self::reveal(&mut screen, "UNLOCKTEXT", false);
                pin_menu_bar(&mut screen, "TRACKINFOWINDOW", 0.0781, 0.1479);
                for i in 0..6 {
                    let id: &'static str = ["BUTTON1", "BUTTON2", "BUTTON3", "BUTTON4", "BUTTON5", "BUTTON6"][i];
                    let group = self.track_groups.get(i);
                    Self::reveal(&mut screen, id, group.is_some());
                    if let Some(group) = group {
                        screen.set_text_raw(id, Some(&track_group_label(assets, group)));
                        actions.push((id, Action::TrackGroup(group.clone())));
                    }
                }
                screen.enable_selection_bar("GROUPWINDOW/MENUBAR");
                for id in ["NAME_LIST", "CAR_LIST", "TIME_LIST"] {
                    screen.set_list_items(id, Vec::new());
                }
                for id in HSC_TABLE_NODES {
                    screen.set_time_length(id, HSC_INSTANT_SECONDS);
                }
            }
            State::RaceOptions => {
                screen.enable_selection_bar("MENUBAR");
                extra.arrows = Some(Arrows {
                    rows: value_rows(&[
                        ("LAPS", "LAPSNUMBER"),
                        ("OPPS", "OPPSNUMBER"),
                        ("FIELD", "FIELDNUMBER"),
                        ("DIFF", "DIFFNUMBER"),
                        ("CATCH_UP_BUTTON", "CATCH_UP_BUTTONNUMBER"),
                        ("RACE", ""),
                    ]),
                    bar: "MENUBAR",
                    last_focus: None,
                });
                actions = vec![
                    ("LAPS", Action::Adjust(Key::Laps)),
                    ("OPPS", Action::Adjust(Key::Opponents)),
                    ("FIELD", Action::Adjust(Key::Field)),
                    ("DIFF", Action::Adjust(Key::Difficulty)),
                    ("CATCH_UP_BUTTON", Action::Adjust(Key::CatchUp)),
                    ("RACE", Action::Act(Act::Launch)),
                ];
            }
            State::Options => {
                for id in ["BUTTON1", "BUTTON2", "BUTTON3", "BUTTON4", "BUTTON5"] {
                    Self::reveal(&mut screen, id, true);
                }
                in_game(&mut screen);
                screen.enable_selection_bar("MENUBAR");
                return_focus(
                    &mut screen,
                    &[
                        (State::OptionsGame, "BUTTON1"),
                        (State::OptionsAudio, "BUTTON2"),
                        (State::OptionsDisplay, "BUTTON3"),
                        (State::OptionsControls, "BUTTON4"),
                        (State::OptionsCredits, "BUTTON5"),
                    ],
                );
                actions = vec![
                    ("BUTTON1", Action::Act(Act::Sub(State::OptionsGame))),
                    ("BUTTON2", Action::Act(Act::Sub(State::OptionsAudio))),
                    ("BUTTON3", Action::Act(Act::Sub(State::OptionsDisplay))),
                    ("BUTTON4", Action::Act(Act::Sub(State::OptionsControls))),
                    ("BUTTON5", Action::Act(Act::Sub(State::OptionsCredits))),
                ];
            }
            State::OptionsAudio => {
                for id in ["AUDIOOUTPUT", "AUDIOOUTPUTVALUE", "SOUNDTRACK", "SOUNDTRACKVALUE"] {
                    Self::reveal(&mut screen, id, false);
                }
                let sliders: [(&'static str, Key); 4] = [
                    ("ENGINE", Key::EngineVolume),
                    ("SPEECH", Key::SpeechVolume),
                    ("INGAMEMUSIC", Key::RaceMusicVolume),
                    ("MENUMUSIC", Key::MenuMusicVolume),
                ];
                for (id, _) in sliders {
                    screen.set_text_raw(&format!("{id}NUMBER"), None);
                }
                in_game(&mut screen);
                screen.enable_selection_bar("MENUBAR");
                screen.set_focus(Some("ENGINE"));
                extra.arrows = Some(Arrows {
                    rows: sliders
                        .iter()
                        .map(|(id, _)| ValueRow {
                            button: id,
                            value: None,
                            slider: Some((format!("{id}_SLIDER_BAR_BKGND"), format!("{id}_SLIDER_BUTTON"))),
                        })
                        .collect(),
                    bar: "MENUBAR",
                    last_focus: None,
                });
                actions = sliders.iter().map(|(id, key)| (*id, Action::Adjust(*key))).collect();
            }
            State::OptionsGame => {
                screen.set_text_raw("INSTRUCTIONS", None);
                in_game(&mut screen);
                screen.enable_selection_bar("MOVINGWINDOW/MENUBAR");
                arm_vertical_bar(&mut screen, "VERTICAL_BOTTOM_BAR");
                extra.arrows = Some(Arrows {
                    rows: value_rows(&[("SAVE", "SAVENUMBER"), ("GEARS", "GEARSNUMBER")]),
                    bar: "MOVINGWINDOW/MENUBAR",
                    last_focus: None,
                });
                actions = vec![
                    ("SAVE", Action::Adjust(Key::Autosave)),
                    ("GEARS", Action::Adjust(Key::Transmission)),
                ];
            }
            State::OptionsDisplay => {
                in_game(&mut screen);
                screen.set_enabled("SCREEN", false);
                screen.set_enabled("POSSCREEN", false);
                screen.set_text("SCREENNUMBER", Some("TXT_OPTIONS_DISPLAY_SCREEN_MODE_NORMAL"));
                screen.enable_selection_bar("MENUBAR");
                extra.arrows = Some(Arrows {
                    rows: value_rows(&[
                        ("SPEEDO", "SPEEDONUMBER"),
                        ("TRACKMAP", "TRACKMAPNUMBER"),
                        ("SCREEN", "SCREENNUMBER"),
                    ]),
                    bar: "MENUBAR",
                    last_focus: None,
                });
                extra.dimmed = vec!["SCREENNUMBER"];
                actions = vec![
                    ("SPEEDO", Action::Adjust(Key::SpeedUnits)),
                    ("TRACKMAP", Action::Adjust(Key::TrackMap)),
                ];
            }
            State::OptionsControls => {
                in_game(&mut screen);
                screen.set_text("CONTROLTYPE", Some("TXT_OPTIONS_CONTROLS_CONTROLLER_TYPE"));
                screen.set_text("CONTROLTYPENUMBER", Some("TXT_OPTIONS_CONTROLS_MAPPING_A"));
                for id in [
                    "DEVICE",
                    "DEVICENUMBER",
                    "DEVICE_HIGHLIGHT_LEFT_ARROW",
                    "DEVICE_HIGHLIGHT_RIGHT_ARROW",
                    "VIBRATION",
                    "VIBRATION_VALUE",
                ] {
                    Self::reveal(&mut screen, id, false);
                }
                screen.set_enabled("SETTINGS", false);
                screen.set_focus(Some("MAPPING"));
                screen.enable_selection_bar("MENUBAR");
                actions = vec![("MAPPING", Action::Act(Act::ResetControls))];
            }
            State::OptionsCredits => {
                in_game(&mut screen);
                let lines: Vec<ListRow> = assets
                    .translation
                    .entries
                    .iter()
                    .filter(|(key, _)| *key == "TXT_CREDITS" || key.starts_with("TXT_CREDITS_"))
                    .map(|(_, text)| ListRow::new(text.clone()))
                    .collect();
                let count = lines.len();
                screen.set_list_items("LISTBOX", lines);
                let list_top = screen.node_rect(assets, "LISTBOX").map_or(0.0, |r| r.y);
                let items = screen.draw_items(assets);
                let last = items
                    .iter()
                    .rfind(|i| i.list_row.as_ref().is_some_and(|(l, _)| l == "LISTBOX"));
                let line_height = assets.font_line_height(1).unwrap_or(23.0) / 480.0;
                let height = last.map_or(count as f64 * line_height, |r| r.rect.y + r.rect.height - list_top);
                screen.set_position("LISTBOX", 0.0969, 1.0);
                extra.credits = Some((1.0, height));
                actions = vec![("BUTTON1", Action::Act(Act::Back))];
            }
            State::Pause => {
                for id in ["EXITREPLAY", "RULES"] {
                    Self::reveal(&mut screen, id, false);
                }
                screen.enable_selection_bar("MENUBAR");
                screen.set_focus(Some("RESUME"));
                return_focus(&mut screen, &[(State::Options, "OPTIONS")]);
                actions = vec![
                    ("RESUME", Action::Act(Act::Resume)),
                    ("RESTART", Action::Act(Act::Restart)),
                    ("OPTIONS", Action::Act(Act::Options)),
                    ("RETIRE", Action::Act(Act::Quit)),
                ];
            }
            State::Results => {
                let mode = self.results_mode.unwrap_or(self.race_options.mode);
                screen.set_texture("MODEICON", Some(mode_icon(mode)));
                screen.set_text("MODETITLE", Some(mode_text(mode).0));
                arm_vertical_bar(&mut screen, "VERTICAL_BOTTOM_BAR");
                if matches!(mode, RaceMode::Overtake | RaceMode::Drafting) && self.results_timed.is_some() {
                    screen.set_size("LISTBOX1", Some(0.6), None);
                    screen.set_position("LISTBOX2", 0.6, 0.0);
                    screen.set_size("LISTBOX2", Some(0.4), None);
                }
                screen.set_size("BUTTON1", Some(1.0), Some(RCRES_POSITION_HEIGHT));
                screen.set_position("MODETITLE", 0.0, RCRES_INTRO.0);
                screen.set_position("BUTTON1", 0.0, RCRES_INTRO.1);
                screen.set_position("LISTBOXBKG", 0.0, RCRES_LIST.2);
                screen.set_visible("LISTBOXBKG", false);
                extra.results = Some((false, 0.0));
                actions = vec![("BUTTON1", Action::Act(Act::Continue))];
            }
            State::RaceEnd => {
                screen.set_texture("FORDLOGO", Some(FORD_RACE_LOGO));
                screen.set_enabled("REPLAY", false);
                screen.enable_selection_bar("MENUBAR");
                screen.set_focus(Some("RETRY"));
                actions = vec![("RETRY", Action::Act(Act::Restart)), ("EXIT", Action::Act(Act::Quit))];
            }
            State::CupSelect => {
                // CMPSL.UI writes COMP_ICON_6's position without the leading ':', so the parser skips it and the icon
                // would sit on COMP_ICON_1's spot: the script's values instead.
                screen.set_position("COMP_ICON_6", CMPSL_ICON6_POSITION.0, CMPSL_ICON6_POSITION.1);
                for (index, id) in CUP_ICON_NODES.into_iter().enumerate() {
                    let cup = self.cups.get(index);
                    let icon = cup.and_then(|c| c.definition.icon.as_deref());
                    screen.set_visible(id, icon.is_some());
                    if let Some(icon) = icon {
                        screen.set_texture(id, Some(&cup_icon(icon)));
                    }
                    if cup.is_some_and(|c| !c.playable) {
                        extra.faded.push(id);
                    }
                }
                screen.enable_selection_bar("MENUBAR");
                screen.set_focus(Some("MAIN_COM_BUTTON"));
                actions = vec![("MAIN_COM_BUTTON", Action::Act(Act::Continue))];
            }
            State::CupDetails => self.build_cup_details(assets, &mut screen, &mut actions),
            State::CupStandings => {
                let cup = self.cup.as_ref();
                if let Some(cup) = cup {
                    screen.set_text("TITLE", Some(&cup.definition.title_key));
                }
                let raced = cup.map_or(0, CupSession::round_index);
                let desc = (raced > 0).then(|| {
                    let round = format!("TXT_COMP_ROUND_INTRO_{raced}");
                    format!(
                        "{} {}",
                        assets
                            .lookup("TXT_COMPETITION_DETAILS_POSITION_AFTER")
                            .unwrap_or("POSITION AFTER"),
                        assets
                            .lookup(&round)
                            .map_or_else(|| format!("ROUND {raced}"), str::to_owned)
                    )
                });
                screen.set_text_raw("RESULT_DESC", desc.as_deref());
                let rows = cup.map(CupSession::standings).unwrap_or_default();
                let colour = |player: bool| player.then_some(PLAYER_ROW_RGBA);
                let list = |text: &dyn Fn(&crate::cup::CupStanding) -> String| -> Vec<ListRow> {
                    rows.iter()
                        .map(|row| ListRow {
                            text: text(row),
                            colour: colour(row.entrant.is_player),
                        })
                        .collect()
                };
                screen.set_list_items("POSITION_LIST", list(&|row| row.position.to_string()));
                screen.set_list_items("CAR_NAME_LIST", list(&|row| self.car_name(&row.entrant.car_id)));
                screen.set_list_items("POINTS_LIST", list(&|row| row.points.to_string()));
                arm_vertical_bar(&mut screen, "VERTICAL_BOTTOM_BAR");
                extra.confirm_on_bottom_bar = true;
            }
            State::CupRoundEnd => {
                // No replays or saves in this build: VIEW REPLAY and SAVE GAME are greyed out and skipped by focus.
                screen.set_enabled("VIEW_REPLAY_BUTTON", false);
                screen.set_enabled("SAVE_GAME_BUTTON", false);
                screen.enable_selection_bar("MENUBAR");
                screen.set_focus(Some("NEXT_ROUND_BUTTON"));
                actions = vec![
                    ("NEXT_ROUND_BUTTON", Action::Act(Act::NextRound)),
                    ("MAIN_MENU_BUTTON", Action::Act(Act::CupMainMenu)),
                    ("RETIRE_COMP_BUTTON", Action::Act(Act::RetireCup)),
                ];
            }
            State::CupEnd => {
                let cup = self.cup.as_ref();
                let position = cup.map_or(0, CupSession::player_position);
                let podium = (1..=3).contains(&position);
                if let Some(cup) = cup {
                    screen.set_text("COMPETITION_TITLE_TEXT_AREA", Some(&cup.definition.title_key));
                }
                let result = match position {
                    0 => None,
                    1 => Some("TXT_COMP_RESULTS_1ST"),
                    2 => Some("TXT_COMP_RESULTS_2ND"),
                    3 => Some("TXT_COMP_RESULTS_3RD"),
                    _ => Some("TXT_COMP_RESULTS_4TH"),
                };
                screen.set_text("FINAL_POSITION_TEXT_AREA_MOVING", result);
                // A podium finish shows the cup's icon inside the first laurel; the other two areas stay hidden.
                let icon = (cup.and_then(|c| c.definition.icon.as_deref()))
                    .filter(|_| podium)
                    .map(cup_icon);
                screen.set_visible("COMPETITION_GRAPHIC_AREA_1", icon.is_some());
                if let Some(icon) = &icon {
                    screen.set_texture("COMPETITION_CENTRE_GRAPHIC_1", Some(icon));
                }
                for id in ["COMPETITION_GRAPHIC_AREA_2", "COMPETITION_GRAPHIC_AREA_3"] {
                    screen.set_visible(id, false);
                }
                arm_vertical_bar(&mut screen, "VERTICAL_BOTTOM_BAR");
                extra.confirm_on_bottom_bar = true;
            }
            State::Loading | State::InGame => return Ok(None),
        }
        Ok(Some(Scene {
            state,
            screen,
            actions,
            extra,
        }))
    }

    /// CMPDS.UI (`buildCupDetailsScene`): the cup's rounds (track, race type), the player's place and points per raced
    /// round with the next one highlighted, the difficulty, the cup's car and the points so far. ACCEPT starts the next
    /// round. Rewards and the leaderboard are not part of this build, so their rows are hidden.
    fn build_cup_details(&self, assets: &UiAssets, screen: &mut UiScreen, actions: &mut Vec<(&'static str, Action)>) {
        let tr = |key: &str, fallback: &str| assets.lookup(key).unwrap_or(fallback).to_owned();
        let cup = self.cup.as_ref();
        let definition = cup.map(|c| &c.definition);
        if let Some(definition) = definition {
            screen.set_text("TITLE", Some(&definition.title_key));
        }
        let raced = cup.map_or(0, CupSession::round_index);
        screen.set_text(
            "ACCEPT",
            Some(if raced > 0 {
                "TXT_COMPETITION_DETAILS_NEXT_ROUND"
            } else {
                "TXT_TITLE_COMPETITION_ENTER"
            }),
        );
        screen.enable_selection_bar("MENUBAR");
        screen.set_focus(Some("ACCEPT"));
        let full_track_name = |id: &str| {
            self.tracks
                .iter()
                .find(|t| t.id.eq_ignore_ascii_case(id))
                .map_or_else(|| id.to_owned(), |t| t.name.clone())
        };
        // "ASUKA BATTLE - SUMMIT TRAILS": the table row names the location after the region.
        let location = |id: &str| {
            let name = full_track_name(id);
            match name.rfind(" - ") {
                Some(at) => name[at + 3..].to_owned(),
                None => name,
            }
        };
        let rounds = definition.map_or(&[][..], |d| d.rounds.as_slice());
        let current = |i: usize| (cup.is_some() && i == raced).then_some(PLAYER_ROW_RGBA);
        let places: Vec<String> = (0..rounds.len())
            .map(|i| match cup.and_then(|c| c.place_in(i, crate::cup::CUP_PLAYER_ID)) {
                Some(place) => format_finishing_position(assets, place),
                None => tr("TXT_COMPETITION_DETAILS_NOT_RACED", "NOT RACED"),
            })
            .collect();
        let name_width = layout_cup_details_table(screen, assets, &places);
        let [number_list, name_list, place_list, points_list] = CMPDS_LISTS;
        let (_, _, _, unit, _) = CMPDS_TABLE;
        let rows = |text: &dyn Fn(usize) -> String| -> Vec<ListRow> {
            (0..rounds.len())
                .map(|i| ListRow {
                    text: text(i),
                    colour: current(i),
                })
                .collect()
        };
        screen.set_list_items(number_list, rows(&|i| (i + 1).to_string()));
        screen.set_list_items(
            name_list,
            rows(&|i| {
                let round = &rounds[i];
                let text = format!(
                    "{}, {}",
                    location(&round.track_id),
                    mode_name(assets, &round.gameplay_id)
                );
                fit_text_line(assets, CMPDS_FONT, &text, name_width * unit * 640.0)
            }),
        );
        screen.set_list_items(place_list, rows(&|i| places[i].clone()));
        screen.set_list_items(
            points_list,
            rows(&|i| {
                (cup.and_then(|c| c.rounds().get(i))).map_or_else(
                    || "-".to_owned(),
                    |r| r.points_of(crate::cup::CUP_PLAYER_ID).unwrap_or(0).to_string(),
                )
            }),
        );
        let difficulty = definition.map(|d| format!("TXT_OPTIONS_GAME_DIFFICULTY_{}", d.difficulty.name()));
        screen.set_text("TABLE_DIFFICULTY", difficulty.as_deref());
        let points = cup.map_or(0, |c| c.points_of(crate::cup::CUP_PLAYER_ID));
        screen.set_text_raw(
            "TABLE_FOOTER_TOTAL_POINTS_TEXT",
            Some(&format!(
                "{}  {points}",
                tr("TXT_COMPETITION_DETAILS_TOTAL_POINTS", "TOTAL POINTS")
            )),
        );
        if let Some(icon) = definition.and_then(|d| d.icon.as_deref()) {
            screen.set_texture("TABLE_BODY_GRAPHIC_CENTRE", Some(&cup_icon(icon)));
        }
        // The details strip: the cup's car, then the round ACCEPT starts in full (track, race type, laps). The
        // script's second row is the rewards line, which this build does not have.
        screen.set_text("VEHICLE_CLASS_TXT", Some("TXT_GENERAL_CAR"));
        let car = definition.map(|d| self.car_name(&d.player_car_id));
        screen.set_text_raw("COMPETITION_DETAIL_TYPE_VEHICLE_TEXT", car.as_deref());
        let next = cup.and_then(|_| rounds.get(raced));
        screen.set_text("REWARDS_TITLE_TXT", next.map(|_| "TXT_COMPETITION_DETAILS_NEXT_ROUND"));
        let detail = next.map(|round| {
            let laps = format!("{}", round.laps);
            cup_round_detail(
                &full_track_name(&round.track_id),
                &mode_name(assets, &round.gameplay_id),
                &round.gameplay_id,
                &assets
                    .lookup(&format!("TXT_COMP_ROUND_INTRO_{laps}_LAP"))
                    .map_or_else(|| format!("{laps} LAPS"), str::to_owned),
            )
        });
        screen.set_text_raw("COMPETITION_DETAIL_TYPE_AVAILABLE_TO_WIN_TEXT", detail.as_deref());
        screen.set_visible("TABLE_FOOTER_LEADER_BOARD_BUTTON_BACKGROUND", false);
        *actions = vec![("ACCEPT", Action::Act(Act::Launch))];
    }

    /// The scene's `update(view)`: the texts and values that follow the controller's state.
    fn refresh(&mut self, assets: &UiAssets) {
        let Some(mut scene) = self.scene.take() else { return };
        let screen = &mut scene.screen;
        match scene.state {
            State::CarSelect => {
                let group_page = self.car_page == Page::Group;
                if scene.extra.page != Some(self.car_page) {
                    scene.extra.page = Some(self.car_page);
                    screen.set_visible("GROUPWINDOW", group_page);
                    for id in ["CARNAMEWINDOW", "CARINFOWINDOW", "MATRIXWINDOW"] {
                        screen.set_visible(id, !group_page);
                    }
                    let restart: &[&str] = if group_page {
                        &["GROUPWINDOW"]
                    } else {
                        &["CARNAMEWINDOW", "CARINFOWINDOW", "MATRIXWINDOW"]
                    };
                    for id in restart {
                        screen.restart_animation(id);
                    }
                    if group_page
                        && let Some(group) = self.car().and_then(|c| c.group.as_ref())
                        && let Some(index) = self.car_groups.iter().take(8).position(|g| g == group)
                    {
                        screen.set_focus(Some(&format!("BUTTON{}", index + 1)));
                    }
                }
                let car = self.cars.get(self.car_index);
                screen.set_text_raw("CARNAME", Some(car.map_or("", |c| c.name.as_str())));
                let ratings = car.map_or([0.5; 4], |c| c.ratings);
                for (id, value) in ["TOPSPEED", "AGILITY", "ACCELERATION", "WEIGHT"]
                    .into_iter()
                    .zip(ratings)
                {
                    screen.set_size(id, Some(value.clamp(0.0, 1.0)), Some(1.0));
                }
                let liveries = car.is_some_and(|c| c.liveries.len() > 1);
                screen.set_visible("COLOUR_ICON", liveries);
                screen.set_visible("COLOUR_TEXT", liveries);
                let group = if self.car_groups.is_empty() {
                    None
                } else {
                    car.and_then(|c| c.group.clone())
                };
                let members: Vec<&MenuCar> = self
                    .cars
                    .iter()
                    .filter(|c| group.is_none() || c.group == group)
                    .collect();
                let position = car.and_then(|car| members.iter().position(|c| c.id == car.id));
                let counter = position.map(|p| format!("{}/{}", p + 1, members.len()));
                screen.set_text_raw("FR3_PAGE_COUNTER", counter.as_deref());
            }
            State::TrackSelect => {
                let group_page = self.track_page == Page::Group;
                if scene.extra.page != Some(self.track_page) {
                    scene.extra.page = Some(self.track_page);
                    screen.set_visible("GROUPWINDOW", group_page);
                    for id in ["TRACKINFOWINDOW", "HSC_TABLE_AREA", "MATRIXWINDOW"] {
                        screen.set_visible(id, !group_page);
                    }
                    let restart: &[&str] = if group_page {
                        &["GROUPWINDOW"]
                    } else {
                        &["TRACKINFOWINDOW", "HSC_TABLE_AREA"]
                    };
                    for id in restart {
                        screen.restart_animation(id);
                    }
                    if group_page
                        && let Some(group) = self.track().and_then(|t| t.group.as_ref())
                        && let Some(index) = self.track_groups.iter().take(6).position(|g| g == group)
                    {
                        screen.set_focus(Some(&format!("BUTTON{}", index + 1)));
                    }
                }
                screen.set_text_raw("TRACKNAME", Some(self.track().map_or("", |t| t.name.as_str())));
                let class = self
                    .car()
                    .and_then(|c| c.group.as_deref())
                    .map(|g| car_group_label(assets, g));
                screen.set_text_raw("VEHICLE_CLASS_TXT", class.as_deref());
            }
            State::RaceOptions => {
                let o = self.race_options;
                let fixed: &[&str] = match o.mode {
                    RaceMode::Elimination | RaceMode::Overtake | RaceMode::Drafting => &["LAPS", "OPPS"],
                    RaceMode::Raceline => &["OPPS"],
                    _ => &[],
                };
                for id in ["LAPS", "OPPS"] {
                    screen.set_enabled(id, !fixed.contains(&id));
                }
                let focused = screen.focused_id().unwrap_or("").to_uppercase();
                if fixed.contains(&focused.as_str()) {
                    screen.set_focus(Some(if fixed.contains(&"LAPS") { "FIELD" } else { "LAPS" }));
                }
                // OVERTAKE and DRAFTING end on their clock or target: their LAPS row reads "-".
                let laps = if matches!(o.mode, RaceMode::Overtake | RaceMode::Drafting) {
                    "-".to_owned()
                } else {
                    o.laps.to_string()
                };
                screen.set_text_raw("LAPSNUMBER", Some(&laps));
                screen.set_text_raw("OPPSNUMBER", Some(&o.opponents.to_string()));
                screen.set_text(
                    "FIELDNUMBER",
                    Some(if o.field == FieldType::Match {
                        "TXT_RACE_OPTIONS_AI_TYPE_SAME"
                    } else {
                        "TXT_RACE_OPTIONS_AI_TYPE_MIXED"
                    }),
                );
                let difficulty = ["EASY", "MEDIUM", "HARD"][o.difficulty.min(2)];
                screen.set_text("DIFFNUMBER", Some(&format!("TXT_OPTIONS_GAME_DIFFICULTY_{difficulty}")));
                screen.set_text(
                    "CATCH_UP_BUTTONNUMBER",
                    Some(if o.catch_up {
                        "TXT_GENERAL_ON"
                    } else {
                        "TXT_GENERAL_OFF"
                    }),
                );
            }
            State::OptionsAudio => {
                let s = self.settings;
                for (id, value) in [
                    ("ENGINE", s.engine_volume),
                    ("SPEECH", s.speech_volume),
                    ("INGAMEMUSIC", s.race_music_volume),
                    ("MENUMUSIC", s.menu_music_volume),
                ] {
                    let value = value.clamp(0.0, 1.0);
                    screen.set_size(&format!("{id}_SLIDER_BAR_VALUE"), Some(value), Some(1.0));
                    let area = screen
                        .node_rect(assets, &format!("{id}_SLIDER_BAR"))
                        .map_or(0.2798, |r| r.width)
                        * 640.0;
                    let area = if area == 0.0 { 179.0 } else { area };
                    screen.set_position(
                        &format!("{id}_SLIDER_BUTTON"),
                        value * (VOLBAR_PX - VOLSLIDE_PX).max(0.0) / area,
                        0.0,
                    );
                }
            }
            State::OptionsGame => {
                let s = self.settings;
                screen.set_text(
                    "SAVENUMBER",
                    Some(if s.autosave {
                        "TXT_GENERAL_ON"
                    } else {
                        "TXT_GENERAL_OFF"
                    }),
                );
                screen.set_text(
                    "GEARSNUMBER",
                    Some(if s.automatic {
                        "TXT_OPTIONS_GAME_GEARS_AUTOMATIC"
                    } else {
                        "TXT_OPTIONS_GAME_GEARS_MANUAL"
                    }),
                );
            }
            State::OptionsDisplay => {
                let s = self.settings;
                screen.set_text(
                    "SPEEDONUMBER",
                    Some(if s.kph { "TXT_GENERAL_KPH" } else { "TXT_GENERAL_MPH" }),
                );
                screen.set_text(
                    "TRACKMAPNUMBER",
                    Some(if s.track_map {
                        "TXT_GENERAL_ON"
                    } else {
                        "TXT_GENERAL_OFF"
                    }),
                );
            }
            State::CupSelect => {
                let cup = self.cups.get(self.cup_index);
                let icon = cup.and_then(|_| screen.node_rect(assets, CUP_ICON_NODES.get(self.cup_index)?));
                let halo = screen.node_rect(assets, "COMP_HALO");
                screen.set_visible("COMP_HALO", icon.is_some());
                if let (Some(icon), Some(halo)) = (icon, halo) {
                    set_screen_position(
                        screen,
                        assets,
                        "COMP_HALO",
                        icon.x + (icon.width - halo.width) / 2.0,
                        icon.y + (icon.height - halo.height) / 2.0,
                    );
                }
                screen.set_text("MAIN_COM_BUTTON", cup.map(|c| c.definition.title_key.as_str()));
                scene.extra.dimmed.clear();
                if cup.is_some_and(|c| !c.playable) {
                    scene.extra.dimmed.push("MAIN_COM_BUTTON");
                }
                let description = cup.and_then(|c| {
                    if c.playable {
                        assets
                            .lookup(&format!("TXT_COMPETITION_DES_{}", c.definition.number))
                            .map(str::to_owned)
                    } else {
                        Some(
                            assets
                                .lookup("TXT_CHALLENGE_DETAILS_LOCKED")
                                .unwrap_or("LOCKED")
                                .to_owned(),
                        )
                    }
                });
                // The cup kept between rounds leads its text with the round it resumes at: "NEXT ROUND: ROUND 2".
                let resume = (cup.filter(|c| c.playable))
                    .and_then(|c| self.saved_cup.as_ref().filter(|s| s.definition.id == c.definition.id))
                    .map(|saved| {
                        format!(
                            "{}: {}",
                            assets.tr("TXT_COMPETITION_DETAILS_NEXT_ROUND"),
                            assets.tr(&format!("TXT_COMP_ROUND_INTRO_{}", saved.round_index() + 1))
                        )
                    });
                let text = match (resume, description) {
                    (Some(resume), Some(description)) => Some(format!("{resume}|{description}")),
                    (resume, description) => resume.or(description),
                };
                screen.set_text_raw("COMP_DESC_TEXT", text.as_deref());
            }
            State::Results => {
                if let Some(timed) = &self.results_timed {
                    // OVERTAKE and DRAFTING have no finishing order: YOU WIN / YOU LOSE, then their rows.
                    let (title, rows) = timed.rows(assets);
                    screen.set_text_raw("BUTTON1", Some(&title));
                    screen.set_list_items("LISTBOX1", rows.iter().map(|(n, _)| ListRow::new(n.clone())).collect());
                    screen.set_list_items("LISTBOX2", rows.iter().map(|(_, v)| ListRow::new(v.clone())).collect());
                } else {
                    let player = self.results_player;
                    let player_out = player.and_then(|p| self.standings.get(p)).is_some_and(|r| r.eliminated);
                    let title = player.map(|p| {
                        if player_out {
                            assets
                                .lookup("TXT_RACE_RESULTS_PLAYER_ELIMINATED")
                                .unwrap_or("ELIMINATED!")
                                .to_owned()
                        } else {
                            format_finishing_position(assets, p + 1)
                        }
                    });
                    screen.set_text_raw("BUTTON1", title.as_deref());
                    let colour = |i: usize| (Some(i) == player).then_some(PLAYER_ROW_RGBA);
                    let names = self
                        .standings
                        .iter()
                        .enumerate()
                        .map(|(i, r)| ListRow {
                            text: format!("{}  {}", i + 1, r.car_name),
                            colour: colour(i),
                        })
                        .collect();
                    let times = self
                        .standings
                        .iter()
                        .enumerate()
                        .map(|(i, r)| ListRow {
                            text: r.time.clone(),
                            colour: colour(i),
                        })
                        .collect();
                    screen.set_list_items("LISTBOX1", names);
                    screen.set_list_items("LISTBOX2", times);
                }
            }
            _ => {}
        }
        self.scene = Some(scene);
    }

    /// RCRES: the first confirm opens the list, the second continues (`filterInput`).
    fn filter_input(&mut self, assets: &UiAssets, mut input: Input) -> Input {
        let Some(scene) = &mut self.scene else { return input };
        if scene.extra.confirm_on_bottom_bar
            && let Some((x, y)) = input.click
            && draw_item_at(&scene.screen, assets, &BOTTOM_BAR_NODES, x, y).is_some()
        {
            // `confirmOnBottomBar`: a click on the bottom bar's PCEnter prompt continues (CMPR, ENDC).
            input.click = None;
            input.confirm = true;
            return input;
        }
        if scene.state != State::Results || self.state != State::Results {
            return input;
        }
        let click = input.click.is_some_and(|(x, y)| {
            scene
                .screen
                .hit_test(assets, x, y)
                .is_some_and(|id| id.eq_ignore_ascii_case("BUTTON1"))
        });
        if !(input.confirm || click) {
            return input;
        }
        if let Some((shown, clock)) = &mut scene.extra.results
            && !*shown
        {
            *shown = true;
            *clock = 0.0;
            scene.screen.set_visible("LISTBOXBKG", true);
            scene.screen.restart_animation("LISTBOXBKG");
            input.confirm = false;
            input.click = None;
            return input;
        }
        input.confirm = true;
        input.click = None;
        input
    }

    /// The scene's per-frame hook (`tick`): CMODE's texts, the value arrows, the results slide, the credits scroll.
    fn tick(&mut self, assets: &UiAssets, dt: f64) {
        let Some(scene) = &mut self.scene else { return };
        let screen = &mut scene.screen;
        if scene.state == State::ModeSelect {
            let focused = screen.focused_id().map(str::to_owned);
            if scene.extra.shown.as_ref() != Some(&focused) {
                let modes = [
                    RaceMode::Racing,
                    RaceMode::RacingBoost,
                    RaceMode::Elimination,
                    RaceMode::Raceline,
                    RaceMode::Overtake,
                    RaceMode::Drafting,
                ];
                let mode = focused.as_deref().and_then(|id| {
                    let n: usize = id.to_uppercase().strip_prefix("BUTTON")?.parse().ok()?;
                    modes.get(n.checked_sub(1)?).copied()
                });
                screen.set_text("MODENAME", mode.map(|m| mode_text(m).0));
                screen.set_text("MODEDESC", mode.map(|m| mode_text(m).1));
                for id in ["MODENAME", "MODEDESC", "MENUBAR"] {
                    screen.restart_animation(id);
                }
                scene.extra.shown = Some(focused);
            }
        }
        if let Some((shown, clock)) = &mut scene.extra.results
            && *shown
            && *clock < RCRES_MOVE_SECONDS
        {
            *clock = (*clock + dt.max(0.0)).min(RCRES_MOVE_SECONDS);
            let t = *clock / RCRES_MOVE_SECONDS;
            screen.set_position("MODETITLE", 0.0, RCRES_INTRO.0 + (RCRES_LIST.0 - RCRES_INTRO.0) * t);
            screen.set_position("BUTTON1", 0.0, RCRES_INTRO.1 + (RCRES_LIST.1 - RCRES_INTRO.1) * t);
        }
        if let Some((y, height)) = &mut scene.extra.credits
            && dt > 0.0
        {
            *y -= dt * CREDITS_SCROLL_RATE;
            if *y + *height < 0.0 {
                *y = 1.0;
            }
            screen.set_position("LISTBOX", 0.0969, *y);
        }
        if let Some(arrows) = &mut scene.extra.arrows {
            let focused = screen.focused_id().map(str::to_ascii_lowercase);
            let row = arrows
                .rows
                .iter()
                .find(|r| Some(r.button.to_ascii_lowercase()) == focused);
            let mut gap = ARROW_GAP_PX / 640.0;
            let mut anchor: Option<UiRect> = None;
            if let Some(row) = row {
                if let Some((bar_id, knob_id)) = &row.slider {
                    let bar = screen.node_rect(assets, bar_id);
                    let knob = screen.node_rect(assets, knob_id);
                    if let Some(bar) = bar {
                        let left = bar.x.min(knob.map_or(bar.x, |k| k.x));
                        let right = (bar.x + VOLBAR_PX / 640.0).max(knob.map_or(f64::NEG_INFINITY, |k| k.x + k.width));
                        let top = bar.y.min(knob.map_or(bar.y, |k| k.y));
                        let bottom = (bar.y + bar.height).max(knob.map_or(f64::NEG_INFINITY, |k| k.y + k.height));
                        anchor = Some(UiRect {
                            x: left,
                            y: top,
                            width: right - left,
                            height: bottom - top,
                        });
                        gap = 0.0;
                    }
                } else if let Some(value) = row.value {
                    let items = screen.draw_items(assets);
                    anchor = items
                        .iter()
                        .find(|i| i.id.eq_ignore_ascii_case(value))
                        .and_then(|i| drawn_text_extent(assets, i));
                }
            }
            screen.set_visible("LEFTARROW", anchor.is_some());
            screen.set_visible("RIGHTARROW", anchor.is_some());
            for id in MENUBAR_ICON_NODES {
                screen.set_visible(&format!("{}/{id}", arrows.bar), anchor.is_none());
            }
            if let Some(anchor) = anchor {
                let y = anchor.y + (anchor.height - ARROW_PX / 480.0) / 2.0;
                set_screen_position(screen, assets, "LEFTARROW", anchor.x - ARROW_PX / 640.0 - gap, y);
                set_screen_position(screen, assets, "RIGHTARROW", anchor.x + anchor.width + gap, y);
                if arrows.last_focus.as_ref() != Some(&focused) {
                    screen.restart_animation("LEFTARROW");
                    screen.restart_animation("RIGHTARROW");
                }
            }
            arrows.last_focus = Some(focused);
        }
    }

    /// What the screen paints (`menuDrawItems`): without its background over the race, with disabled and dimmed
    /// rows in grey.
    pub fn draw_items(&self, assets: &UiAssets) -> Vec<DrawItem> {
        let Some(scene) = &self.scene else { return Vec::new() };
        let over_race = scene.state.is_options() && self.in_game_options();
        let mut items = scene.screen.draw_items(assets);
        items.retain(|item| !(over_race && item.id == scene.screen.id));
        for item in &mut items {
            if item.texture.is_some() && scene.extra.faded.iter().any(|f| f.eq_ignore_ascii_case(&item.id)) {
                item.color[3] = (item.color[3] * FADED_GRAPHIC_ALPHA).round();
            }
            let dimmed = scene.extra.dimmed.iter().any(|d| d.eq_ignore_ascii_case(&item.id));
            if item.text.is_some() && item.list_row.is_none() && (!item.enabled || dimmed) {
                let a = item.text_color[3];
                item.text_color = [DISABLED_TEXT_RGB[0], DISABLED_TEXT_RGB[1], DISABLED_TEXT_RGB[2], a];
            }
        }
        items
    }
}

/// `formatHudTime`: `MM:SS.cc`, truncated to centiseconds.
pub fn format_hud_time(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "--:--.--".to_owned();
    }
    let cs = (seconds.abs() * 100.0 + 1e-7).trunc() as u64;
    format!(
        "{}{:02}:{:02}.{:02}",
        if seconds < 0.0 { "-" } else { "" },
        cs / 6000,
        (cs / 100) % 60,
        cs % 100
    )
}

/// `formatRaceTime`: `MM:SS.cc`, rounded to centiseconds.
pub fn format_race_time(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "--:--.--".to_owned();
    }
    let cs = fr3_formats::ui_script::js_round(seconds.abs() * 100.0) as u64;
    format!(
        "{}{:02}:{:02}.{:02}",
        if seconds < 0.0 { "-" } else { "" },
        cs / 6000,
        (cs / 100) % 60,
        cs % 100
    )
}
