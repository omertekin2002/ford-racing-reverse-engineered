//! Menus and HUD (`ui-engine.md`, `ui-front.md`, `ui-race-setup.md`, `ui-career.md`, `hud.md`).
//!
//! | folder | task |
//! |---|---|
//! | [`engine`] | ui-engine: objects, scripts, animation, drawing, focus, text, message boxes, the FILE screens |
//! | [`screens::front`] | ui-front |
//! | [`screens::setup`] | ui-race-setup |
//! | [`screens::career`] | ui-career |
//! | [`screens::network`] | multiplayer |
//! | [`hud`] | hud |
//!
//! [`Ui`] is what `fr3-play` drives, once per main-loop pass and in this order:
//!
//! 0. [`Ui::load_files`], in every pass, also when no page is open;
//! 1. [`Ui::input`] with the events of the pass;
//! 2. [`Ui::outcome`]: Enter or ESC may have ended the module. It counts more than one that [`Ui::frame`] returned in the
//!    pass before. The gameflow then takes the values; it opens the next module at the same point of the **next** pass, so the old
//!    page is drawn once more, as in the original (`ui-front.md` 12);
//! 3. [`Ui::frame`]: animations, handlers and the picture, which [`Ui::draw`] hands over. An outcome that it returns is
//!    acted on in the next pass, after the input;
//! 4. [`Ui::take_file_action`]: a file to read or write, once this picture is on the screen.
//!
//! A screen never decides which screen comes next: like the original it ends with DONE and a list of values, or with
//! BACK, and the gameflow of `fr3-play` routes (`race-flow.md` 4).
#![deny(missing_docs)]

// the tests in the crate and beside it share helpers
#[cfg(test)]
extern crate self as fr3_ui;

pub mod engine;
pub mod hud;
pub mod module;
mod network;
pub mod screens;

use engine::{Assets, Callback, Clips, Control, Event, Handle, InputMode, Kind, Object, Runner, Screen, State, Tree};
use fr3_api::input::{Action, InputEvent, Phase, RawInput, Source};
use fr3_api::sound::{SoundEvent, UiSound};
use fr3_api::ui2d::{DrawList, Layer, Prim, Rect};
use fr3_base::{Real, r};
use fr3_career::Career;
use fr3_career::cheat::Arrow;
use fr3_career::text::Texts;
use fr3_sim::World;
pub use module::{Module, Outcome, Value};
pub use network::{NetAction, NetDriver, NetFound, NetSearch, NetSession, NetSettings, NetView};
use std::sync::Arc;

/// Gives any file of the game directory, unpacked, by its upper-case path with `/`.
pub type Files = std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// What the screens can see and change.
pub struct Context<'a> {
    /// Profiles, content, progress. Screens change settings here.
    pub career: &'a mut Career,
    /// The race behind the screen, if one is loaded.
    pub world: Option<&'a World>,
    /// The race being set up or just finished.
    pub flow: &'a FlowView,
    /// Devices, bindings and their capture, for the pages of the controls (`input-controls.md`).
    pub input: &'a mut fr3_input::Input,
    /// Window size in pixels.
    pub window: [u32; 2],
    /// Seconds since the last pass; in a drawn frame of a race the length of the steps made since the last one.
    pub dt: f32,
}

/// A driver of a network race for RACE_RESULTS (0x8e1640, 0x30 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkPlace {
    /// +00.
    pub name: String,
    /// +28. Place 1..=6, -1 while it is not known.
    pub place: i32,
    /// +2c. Seconds; 0 for a driver who did not finish.
    pub time: f32,
}

/// What gameflow tells the screens (gameflow object, `race-flow.md` 2).
#[derive(Clone, Debug, Default)]
pub struct FlowView {
    /// 1 quick race, 2 single player, 3 split screen, 4 options over a race, 6 network.
    pub flow: i32,
    /// 1 competition, 2 challenge, 3 collection.
    pub single_type: i32,
    /// The choices so far.
    pub race: fr3_career::race_setup::Race,
    /// 0x49c9a0: the player whose controls are shown, 0 or 1 (gameflow +0xb9c). The page OPTIONS_CONTROLS_PLAYER leaves it as value 0x11.
    pub controls_player: usize,
    /// A replay can be watched.
    pub replay_valid: bool,
    /// The car that each player chose last (gameflow +0xc24), `None` before his first choice since the program start. The first is also
    /// that of `current`.
    pub cars: [Option<usize>; 2],
    /// The class of a network session, 0 without one (0x431e80).
    pub network_class: i32,
    /// The reward that REWARDS shows.
    pub reward: Option<fr3_career::rewards::Reward>,
    /// The second one, when the player has to choose between two (`fr3_career::rewards::Step::Show`).
    pub other_reward: Option<fr3_career::rewards::Reward>,
    /// The drivers of the network race that is over, in the order of their slots. RACE_RESULTS follows its changes.
    pub network: Vec<NetworkPlace>,
    /// The network game.
    pub online: NetView,
    /// 0x49c6a0: the module before this one ended with BACK (gameflow +0xba4 = 1). Pages then leave their help box out;
    /// car and track select open on their second page.
    pub from_back: bool,
    /// Car, cup, mode and track chosen last (gameflow +0xc24 .. +0xc34).
    pub current: fr3_career::rewards::Current,
    /// Length of the last step of the game's clock (0x8e3550), which runs in the menus too: a row of the frame table
    /// (`fr3_sim::tick`), 0.0166 at 60 Hz, where [`Context::dt`] is measured. SUMMARY and DRIVER RATING count with it. `None`: as `dt`.
    pub tick_dt: Option<f32>,
}

/// A job for the gameflow, which does all file work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    /// Read the AUTOSAVE file into the career.
    Load,
    /// Write it.
    Save,
}

/// How a [`FileAction`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileResult {
    /// Done.
    Done,
    /// Nothing was saved yet; no error.
    NoFile,
    /// The file is damaged or cannot be written: the page says so.
    Failed,
}

/// A `.UI` file with its code. It stays as it is between visits.
struct Loaded {
    file: &'static str,
    tree: Tree,
    screen: Box<dyn Screen>,
}

/// Key repeat of a player (0x5918ec, 0x5918fc).
#[derive(Clone, Copy, Debug, Default)]
struct Repeat {
    rate: f32,
    timer: f32,
}

impl Repeat {
    /// 0x4a59a0: whether a held direction moves in this pass. All directions of a player share the timer.
    fn fires(&mut self, pressed: bool, dt: f32) -> bool {
        const FIRST: f32 = f32::from_bits(0x3ecc_cccd);
        const FASTEST: f32 = f32::from_bits(0x3e2a_aa7e);
        if pressed {
            (self.rate, self.timer) = (FIRST, FIRST);
            return true;
        }
        self.rate = (r(self.rate) - r(dt) * 0.5).s().clamp(FASTEST, FIRST);
        self.timer = (r(self.timer) - dt).s();
        if self.timer < 0.0 {
            self.timer = self.rate;
            return true;
        }
        false
    }
}

/// The menu system.
pub struct Ui {
    files: Files,
    shared: Option<(Arc<Assets>, Arc<Texts>)>,
    loaded: Vec<Loaded>,
    /// Open screens, the lowest first (0x8cb974).
    stack: Vec<usize>,
    ctl: Control,
    module: Module,
    outcome: Outcome,
    /// The gameflow knows that the open page has ended.
    ended: bool,
    list: DrawList,
    sounds: Vec<SoundEvent>,
    repeat: [Repeat; 4],
    /// 0x58c894: the B key shows the area that every television can show.
    safe_area: bool,
}

impl Ui {
    /// The menu system without any screen. Pictures, fonts and common objects are read when the first module opens.
    pub fn new(files: Files) -> Self {
        Self {
            files,
            shared: None,
            loaded: Vec::new(),
            stack: Vec::new(),
            ctl: Control::new([640, 480]),
            module: Module::Start,
            outcome: Outcome::Open,
            ended: false,
            list: DrawList::default(),
            sounds: Vec::new(),
            repeat: [Repeat::default(); 4],
            safe_area: false,
        }
    }

    /// 0x4a5230, 0x47d9c0, 0x4b7700.
    fn shared(&mut self, cx: &Context) -> (Arc<Assets>, Arc<Texts>) {
        if let Some(s) = &self.shared {
            return s.clone();
        }
        let texts = Arc::new(cx.career.content.texts.clone());
        let screen = cx.window.map(|v| v as i32);
        let assets = Assets::load(&self.files, &texts, screen).unwrap_or_else(|e| panic!("{e}"));
        self.ctl.message.build(&assets, &texts, screen);
        self.shared.insert((assets, texts)).clone()
    }

    /// The screen of a module with its objects, read at the first visit (0x47d810).
    fn screen(&mut self, screen: Box<dyn Screen>, cx: &mut Context) -> usize {
        let file = screen.file();
        if let Some(i) = self.loaded.iter().position(|l| l.file == file) {
            return i;
        }
        let (assets, texts) = self.shared(cx);
        let mut tree = Tree::new(assets.clone(), texts, cx.window.map(|v| v as i32));
        if file.is_empty() {
            let root = tree.create(Kind::Screen, None);
            tree.set_clear(root, true);
        } else if let Err(e) = tree.run_script(&self.files, &assets, file, None) {
            panic!("{e}");
        }
        self.loaded.push(Loaded { file, tree, screen });
        let i = self.loaded.len() - 1;
        self.run(i, cx, |r| r.screen.load(&mut r.h));
        i
    }

    /// Runs code of a screen.
    fn run<T>(&mut self, i: usize, cx: &mut Context, f: impl FnOnce(&mut Runner) -> T) -> T {
        self.ctl.current = i;
        let l = &mut self.loaded[i];
        l.tree.screen = cx.window.map(|v| v as i32);
        let mut runner = Runner {
            screen: &mut *l.screen,
            h: Handle {
                tree: &mut l.tree,
                files: &self.files,
                cx,
                sounds: &mut self.sounds,
                outcome: &mut self.outcome,
                out: &mut self.list,
                ctl: &mut self.ctl,
                module: self.module,
            },
        };
        let result = f(&mut runner);
        for f in std::mem::take(&mut self.ctl.lost_focus) {
            let tree = &mut self.loaded[f.screen].tree;
            if tree.exists(f.object) {
                tree.set_highlighted(f.object, false);
            }
        }
        result
    }

    /// Show and hide callbacks run when the mode of the SCREEN asks for them.
    fn show(&mut self, i: usize, cx: &mut Context, on: bool) {
        let tree = &mut self.loaded[i].tree;
        let root = tree.root();
        tree.set_drawable(root, on);
        let mode = tree[root].activate_mode;
        if on {
            tree.screen = cx.window.map(|v| v as i32);
            tree.autosize_all();
        }
        let wanted = if on {
            engine::tree::MODE_SHOW
        } else {
            engine::tree::MODE_HIDE
        };
        if mode == wanted || mode == engine::tree::MODE_SHOW_AND_HIDE {
            let event = if on { Event::Show } else { Event::Hide };
            self.run(i, cx, |r| r.screen.event(event, &mut r.h));
        }
    }

    /// 0x4a5ff0, 0x48b4a0: takes the top screen away.
    fn pop(&mut self, cx: &mut Context) {
        let Some(i) = self.stack.pop() else { return };
        self.ctl.handles_back = false;
        let tree = &mut self.loaded[i].tree;
        tree.release(tree.root());
        self.show(i, cx, false);
        if self.ctl.message.owner == Some(i) {
            let tree = &mut self.loaded[i].tree;
            self.ctl.message.rescue(tree);
            let on_the_box = |f: &engine::handle::Focus| f.screen == i && !tree.exists(f.object);
            self.ctl.focus.take_if(|f| on_the_box(f));
        }
        if let Some(&below) = self.stack.last() {
            self.show(below, cx, true);
        }
    }

    /// Opens a module (0x4a5f70) in the place of the open one, or over what is open when `overlay`.
    pub fn open(&mut self, module: Module, cx: &mut Context, overlay: bool) {
        self.shared(cx);
        // the gameflow names the next module before the old page is hidden: its hook sees the new number (0x49c680)
        self.module = module;
        if !overlay {
            self.pop(cx);
        }
        // 0x4a5f89: the loading pages leave the stack of input handlers as 0x4a5ff0 left it, empty
        self.ctl.input = match module {
            Module::LoadingAttractMode | Module::LoadingRace => InputMode::Ignored,
            _ => {
                cx.input.open_menu();
                InputMode::Menu
            }
        };
        (self.ctl.put_aside, self.ctl.exit_over) = (None, false);
        self.ctl.values.clear();
        self.ctl.handles_back = false;
        (self.outcome, self.ended) = (Outcome::Open, false);
        let i = self.screen(screens::screen(module), cx);
        if let Some(&below) = self.stack.last() {
            self.show(below, cx, false);
        }
        self.stack.push(i);
        self.show(i, cx, true);
        self.ctl.back_allowed = module.allows_back();
    }

    /// Takes all screens away, for example when a race starts.
    pub fn close(&mut self, cx: &mut Context) {
        while !self.stack.is_empty() {
            self.pop(cx);
        }
        self.list.prims.clear();
        (self.outcome, self.ended) = (Outcome::Open, false);
    }

    /// The open module.
    pub fn module(&self) -> Option<Module> {
        (!self.stack.is_empty()).then_some(self.module)
    }

    /// Gameflow +0xc08: the livery letter of the car that each player had before him last on a car page, 10 and 0 before the first. The ghost
    /// of TIMEATTACK wears it.
    pub fn menu_liveries(&self) -> [i32; 2] {
        self.ctl.menu_liveries
    }

    /// Whether the message box is open (0x4b8770): ESC and the demo's idle clock ask for it.
    pub fn message_open(&self) -> bool {
        self.ctl.message.is_open()
    }

    /// The name of the object with the focus on the open page.
    pub fn focus(&self) -> Option<&str> {
        let focus = self.ctl.focus.filter(|f| self.stack.last() == Some(&f.screen))?;
        let tree = &self.loaded[focus.screen].tree;
        tree.exists(focus.object).then(|| tree[focus.object].id.as_deref())?
    }

    /// 0x408bd0: the background loader's share of a pass, before all else (0x49a565).
    pub fn load_files(&mut self) {
        self.ctl.loader.step(true);
    }

    /// Input of this pass (0x495ad0, `ui-engine.md` 7). Call it in every pass, also without events, and behind [`fr3_input::Input::poll`].
    pub fn input(&mut self, events: &[InputEvent], raw: &[RawInput], cx: &mut Context) {
        self.typed(raw, cx);
        // while a page waits for a control there are no events: all that there are came behind it
        if let (true, Some(&top)) = (cx.input.capture_ran(), self.stack.last()) {
            let control = cx.input.captured();
            self.run(top, cx, |r| r.screen.event(Event::Control(control), &mut r.h));
        }
        self.poll(events, raw, cx);
        self.ctl.after_poll();
    }

    /// The window procedure hands characters on before the poll and as long as the page is shown, also when it has ended (0x478440).
    fn typed(&mut self, raw: &[RawInput], cx: &mut Context) {
        let Some(&top) = self.stack.last() else { return };
        for &c in raw.iter().filter(|e| matches!(e, RawInput::Char(_))) {
            self.run(top, cx, |r| r.screen.event(Event::Raw(c), &mut r.h));
        }
    }

    fn poll(&mut self, events: &[InputEvent], raw: &[RawInput], cx: &mut Context) {
        for e in events {
            let Some(&top) = self.stack.last() else { return };
            if self.ended || self.outcome != Outcome::Open {
                return;
            }
            match self.ctl.input {
                InputMode::Ignored => return,
                InputMode::EnterOnly => {
                    if (e.action, e.phase, e.source) == (Action::Select, Phase::Pressed, Source::Keyboard) {
                        let root = self.loaded[top].tree.root();
                        self.run(top, cx, |r| r.screen.event(Event::Activate(root), &mut r.h));
                    }
                }
                InputMode::CheatCode => {
                    let event = match (e.action, e.phase) {
                        (Action::Up, Phase::Pressed) => Event::Arrow(Arrow::Up),
                        (Action::Down, Phase::Pressed) => Event::Arrow(Arrow::Down),
                        (Action::Left, Phase::Pressed) => Event::Arrow(Arrow::Left),
                        (Action::Right, Phase::Pressed) => Event::Arrow(Arrow::Right),
                        (Action::Cheat, Phase::Released) => Event::Cheat(false),
                        _ => continue,
                    };
                    self.run(top, cx, |r| r.screen.event(event, &mut r.h));
                }
                InputMode::Menu => self.menu_input(top, e, cx),
            }
        }
        for &e in raw.iter().filter(|e| !matches!(e, RawInput::Char(_))) {
            let Some(&top) = self.stack.last() else { return };
            if !self.ended && self.outcome == Outcome::Open && self.ctl.input != InputMode::Ignored {
                self.run(top, cx, |r| r.screen.event(Event::Raw(e), &mut r.h));
            }
        }
    }

    /// The page that has the focus. On CALIBRATION it is the hidden page before, whose rows still answer to the arrow keys.
    fn focus_page(&self, top: usize) -> usize {
        self.ctl.focus.map_or(top, |f| f.screen)
    }

    fn menu_input(&mut self, top: usize, e: &InputEvent, cx: &mut Context) {
        let held = matches!(e.phase, Phase::Pressed | Phase::Held);
        let direction = match e.action {
            Action::Up => Some(Direction::Up),
            Action::Down => Some(Direction::Down),
            Action::Left => Some(Direction::Left),
            Action::Right => Some(Direction::Right),
            // 0x496a40: only the four exact angles
            Action::Pov => [
                (0.0, Direction::Up),
                (9000.0, Direction::Right),
                (18000.0, Direction::Down),
                (27000.0, Direction::Left),
            ]
            .into_iter()
            .find(|d| d.0 == e.value)
            .map(|d| d.1),
            _ => None,
        };
        if let Some(d) = direction.filter(|_| held) {
            let repeat = &mut self.repeat[usize::from(e.player & 3)];
            if repeat.fires(e.phase == Phase::Pressed, cx.dt) {
                self.run(self.focus_page(top), cx, |r| r.direction(d));
            }
            return;
        }
        match (e.action, e.phase) {
            (Action::Select, Phase::Pressed) => {
                let page = self.focus_page(top);
                self.run(page, cx, |r| if page == top { r.select() } else { r.select_hidden() });
            }
            (Action::Back, Phase::Pressed) => self.run(top, cx, |r| r.back()),
            (Action::Cheat, Phase::Pressed | Phase::Released) => {
                let down = e.phase == Phase::Pressed;
                self.run(top, cx, |r| r.screen.event(Event::Cheat(down), &mut r.h));
            }
            (Action::DebugBorder, Phase::Pressed) => self.toggle_safe_area(),
            _ => {}
        }
    }

    /// How the module ended, once; [`Outcome::Open`] while it runs. Ask after [`Ui::input`]. A page that ended has let go of the pressed
    /// object and takes no more input (0x4a5ff0); it is drawn once more, then the gameflow opens the next one.
    pub fn outcome(&mut self) -> Outcome {
        if self.outcome != Outcome::Open
            && let Some(&top) = self.stack.last()
        {
            self.ctl.handles_back = false;
            self.ended = true;
            let tree = &mut self.loaded[top].tree;
            tree.release(tree.root());
        }
        std::mem::replace(&mut self.outcome, Outcome::Open)
    }

    /// The module that a page wants next (0x5917d8). The gameflow asks when a page has ended with DONE; the values do not count then.
    pub fn take_forced(&mut self) -> Option<Module> {
        self.ctl.forced.take()
    }

    /// What the network pages want done, after each [`Ui::input`], [`Ui::open`] and [`Ui::frame`]. The original does it at once.
    pub fn take_network_actions(&mut self) -> Vec<NetAction> {
        std::mem::take(&mut self.ctl.network)
    }

    /// The sounds that [`Ui::input`] and [`Ui::open`] have started since the last call. Those of the input are heard in the same pass: the
    /// mixer runs behind the poll (0x49a530).
    pub fn take_sounds(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.sounds)
    }

    /// One pass: animations, handlers and the picture (0x47c5c0). Sounds are appended in the order in which they start,
    /// those of [`Ui::input`] and [`Ui::open`] first.
    pub fn frame(&mut self, cx: &mut Context, sounds: &mut Vec<SoundEvent>) -> Outcome {
        self.list.prims.clear();
        self.ctl.clips = Clips::window(cx.window.map(|v| v as i32));
        for i in 0..self.stack.len() {
            let screen = self.stack[i];
            self.run(screen, cx, |r| r.screen_pass());
        }
        sounds.append(&mut self.sounds);
        self.outcome()
    }

    /// Appends the picture of the last [`Ui::frame`].
    pub fn draw(&self, cx: &Context, out: &mut DrawList) {
        out.prims.extend(self.list.prims.iter().cloned());
        self.draw_safe_area(cx.window, out);
    }

    /// 0x4978c0: the B key. In a race no page has to be there for it.
    pub fn toggle_safe_area(&mut self) {
        self.safe_area = !self.safe_area;
    }

    /// 0x412a20: the border of the B key, over menus and races alike.
    pub fn draw_safe_area(&self, window: [u32; 2], out: &mut DrawList) {
        if !self.safe_area {
            return;
        }
        let [w, h] = window.map(|v| Real::int(v as i32));
        let (x, y) = ((w * 0.05).s(), (h * 0.075).s());
        // the lower edge is computed twice, once from the unrounded height of the strip
        let (right, below, bottom) = ((w - w * 0.05).s(), (h - h * 0.075).s(), (h - y).s());
        let (w, h) = (w.s(), h.s());
        for (x0, y0, x1, y1) in [
            (0.0, 0.0, w, y),
            (0.0, below, w, h),
            (0.0, y, x, bottom),
            (right, y, w, bottom),
        ] {
            let rect = Rect { x0, y0, x1, y1 };
            let colour = 0x80ff_00ff;
            out.push(Layer::Raw, Prim::Fill { rect, colour });
        }
    }

    /// A file to read or write now that the last picture is on the screen. The original then waits 0.2 s.
    pub fn take_file_action(&mut self) -> Option<FileAction> {
        self.ctl.file_action.take()
    }

    /// The film of an intro page is over or was skipped; the page ends in this pass.
    pub fn film_ended(&mut self, cx: &mut Context) {
        if let Some(&top) = self.stack.last() {
            self.run(top, cx, |r| r.screen.event(Event::FilmEnded, &mut r.h));
        }
    }

    /// The file work is done.
    pub fn file_done(&mut self, result: FileResult, cx: &mut Context) {
        if let Some(&top) = self.stack.last() {
            self.run(top, cx, |r| r.screen.event(Event::FileDone(result), &mut r.h));
        }
    }
}

/// Direction of a focus move, with the place of the link and the code for the event callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Runner<'_, '_, '_> {
    /// 0x4a54e0, 0x4a55a0, 0x4a5660, 0x4a5720: the focus follows one link until it finds an object that is shown and
    /// enabled; otherwise the focused object hears of the direction.
    fn direction(&mut self, d: Direction) {
        let (code, sound) = match d {
            Direction::Down => (1, UiSound::Vertical),
            Direction::Left => (2, UiSound::Horizontal),
            Direction::Right => (3, UiSound::Horizontal),
            Direction::Up => (4, UiSound::Vertical),
        };
        let Some(focus) = self.h.focus() else { return };
        let link = |t: &Tree, o: Object| t[o].links[d as usize];
        let mut next = link(self.h.tree, focus);
        let mut steps = 0;
        while let Some(o) = next.filter(|&o| o != focus && steps < 1000) {
            let n = &self.h.tree[o];
            if n.drawable && !n.disabled {
                self.screen.set_focus(o, &mut self.h);
                self.h.sound(sound);
                return;
            }
            next = link(self.h.tree, o);
            steps += 1;
        }
        let n = &self.h.tree[focus];
        if n.on_event != Callback::None && matches!(n.event_mode, 3 | 6) {
            self.screen.event(Event::Direction(focus, code), &mut self.h);
        }
    }

    /// Enter on CALIBRATION, which has no object of its own for the focus: the original presses the hidden CALIBRATE button of the page
    /// before, whose exit animation takes the input away and never ends (`deviations.md`). Here only the sound is left.
    fn select_hidden(&mut self) {
        if self
            .h
            .focus()
            .is_some_and(|o| self.h.tree[o].on_activate != Callback::None)
        {
            self.h.sound(UiSound::Accept);
        }
    }

    /// 0x4a53f0, 0x486bf0, 0x48c2a0: Enter.
    fn select(&mut self) {
        if let Some(o) = self.h.focus()
            && self.h.tree[o].on_activate != Callback::None
        {
            self.h.tree.set_state(o, State::Pressed);
            let n = &self.h.tree[o];
            // a text in a list asks the list
            let list = n
                .parent
                .filter(|&p| n.kind == Kind::Text && self.h.tree[p].kind == Kind::ListBox);
            if matches!(self.h.tree[list.unwrap_or(o)].activate_mode, 1 | 3) {
                self.activate(o);
                if let Some(s) = self.h.ctl.accept_sound {
                    self.h.sound(s);
                }
            }
        }
        self.h.ctl.accept_sound = Some(UiSound::Accept);
    }

    fn activate(&mut self, o: Object) {
        use engine::message::MessagePress;
        match self.h.tree[o].on_activate {
            Callback::MessageBox => match self.h.message_pressed(o) {
                MessagePress::Nothing => {}
                MessagePress::Close => self.screen.close_message(&mut self.h),
                MessagePress::Tell(item) => self.screen.event(Event::Message(item), &mut self.h),
            },
            Callback::ListRow => {
                let Some(list) = self.h.tree.parent(o) else { return };
                let rows = &self.h.tree[list].children;
                let number = rows.iter().position(|&c| c == o).map_or(0, |i| i as i32 + 1);
                if self.h.tree[list].on_activate != Callback::None {
                    self.screen.event(Event::Row(o, number), &mut self.h);
                }
            }
            _ => self.screen.event(Event::Activate(o), &mut self.h),
        }
    }

    /// 0x4a5450: ESC.
    fn back(&mut self) {
        if !self.h.ctl.back_allowed || self.h.message_open() {
            self.h.sound(UiSound::Locked);
            return;
        }
        if let Some(s) = self.h.ctl.back_sound {
            self.h.sound(s);
        }
        if self.h.ctl.handles_back {
            self.screen.event(Event::Back, &mut self.h);
        } else {
            self.h.back();
        }
    }
}
