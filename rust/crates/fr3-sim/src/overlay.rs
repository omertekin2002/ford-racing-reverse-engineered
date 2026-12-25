//! The clock of the HUD queue and what is put into it (`hud.md` 9), and the counters that the HUD keeps ([`stunts`]). Owner: hud.
//!
//! The rules ask for a message with one of the functions below. It waits in [`Overlay::messages`] and is laid out by the next [`update`], which
//! in the tick stands behind all rules: that is the state in which the original, which makes the items at once, runs the clock. Name lists that
//! the HUD asks for are laid out by [`drawn`].

pub mod stunts;

use crate::replay;
use crate::session;
use crate::world::World;
use crate::world::modes::mode;
use crate::world::overlay::{Item, Message, Overlay, Step, StepContent, StepDone, Word, Words};
use fr3_api::sound::{SoundEvent, Speech, UiSound};
use fr3_base::{Real, r};
use std::collections::VecDeque;

/// The colours of the HUD, ARGB (0x52ac10).
#[allow(missing_docs)]
pub mod colour {
    pub const YELLOW: u32 = 0xffff_f987;
    pub const ICON: u32 = 0xffcc_cccc;
    pub const RED: u32 = 0xff9b_1734;
    pub const BLACK: u32 = 0xff00_0000;
    pub const ORANGE: u32 = 0xffd3_600e;
    pub const PANEL: u32 = 0x8000_0000;
    pub const DARK: u32 = 0xff32_3232;
    pub const BLUE: u32 = 0xff8b_baca;
    pub const GREY: u32 = 0xffdc_dcdc;
    pub const HALF_GREY: u32 = 0x80dc_dcdc;
    pub const GREEN: u32 = 0xff06_ae06;
    pub const MAP_BLUE: u32 = 0xff46_8ee7;
}
use colour::{BLACK, BLUE, GREEN, GREY, PANEL, RED, YELLOW};

/// Flow type of a split screen race.
const SPLIT_SCREEN: i32 = 3;
/// Middle of the layout.
const MIDDLE: f32 = 320.0;
/// The lower half of a split screen stands this much lower (0x58078c).
const LOWER_HALF: f32 = 204.0;
/// Font slot of nearly all texts, and that of a bonus word.
const FONT: u8 = 2;
const BONUS_FONT: u8 = 3;
/// Time that the rows of a name list need to come in, s.
const COME_IN: f32 = 0.333_33;

/// 0x52d1d0, once per tick: steps that end run their `StepDone`; GO releases the cars through
/// [`crate::session::race_go`].
pub fn update(w: &mut World) {
    lay_out_messages(w);
    // the picture list first: a text that a picture's callback adds loses this tick already
    run(w, |o| &mut o.pictures);
    run(w, |o| &mut o.texts);
}

/// Makes the items of the messages that were asked for. The HUD does it before it draws them, as its own messages appear in the same picture.
pub fn lay_out_messages(w: &mut World) {
    for message in std::mem::take(&mut w.overlay.messages) {
        lay_out(w, message);
    }
}

/// Runs the clock of one list. The next step of an item that ends goes to the end of the list; of several in one tick the last one comes first.
fn run(w: &mut World, list: fn(&mut Overlay) -> &mut Vec<Item>) {
    let mut stay = Vec::new();
    let mut moved = Vec::new();
    for mut item in std::mem::take(list(&mut w.overlay)) {
        let step = &mut item[0];
        step.left = (r(step.left) - w.clock.tick_dt).s();
        if step.left > 0.0 {
            stay.push(item);
            continue;
        }
        let done = step.done;
        item.pop_front();
        if !item.is_empty() {
            moved.push(item);
        }
        match done {
            StepDone::None => {}
            StepDone::ReleaseCars => session::race_go(w),
            StepDone::NewOpponents => w.modes.duel.list_requested = 1,
            StepDone::OvertakeBonus | StepDone::CleanSection => bonus_lines(w, done),
        }
    }
    stay.extend(moved.into_iter().rev());
    *list(&mut w.overlay) = stay;
}

/// What the drawing of the queue (0x52d2a0) does besides drawing: a step plays its sound and its speech when it is drawn first. Once per drawn
/// frame, after the HUD ([`crate::modes::hud_drawn`], whose name lists are drawn in the same frame).
///
/// While a replay plays nothing of the queue is drawn (0x52bd7b), so nothing is played either.
pub fn drawn(w: &mut World) {
    lay_out_messages(w);
    if w.clock.replay_mode == replay::mode::PLAYING {
        return;
    }
    let o = &mut w.overlay;
    for item in o.pictures.iter_mut().chain(&mut o.texts) {
        let Some(step) = item.front_mut() else { continue };
        if let Some(sound) = step.sound.take() {
            w.output.sounds.push(SoundEvent::UiInRace(sound));
        }
        if let Some(line) = step.speech.take() {
            w.output.sounds.push(SoundEvent::Speech {
                line,
                in_race: true,
                // only the countdown is said in split screen too
                force: COUNTDOWN.iter().any(|c| c.1 == line),
            });
        }
    }
}

/// Pictures and speech of the countdown.
const COUNTDOWN: [(&str, Speech); 4] = [
    ("start3", Speech(0x68)),
    ("start2", Speech(0x69)),
    ("start1", Speech(0x67)),
    ("start0", Speech(0x66)),
];

impl Step {
    /// 0x52cd70, 0x52cdb0: a step that stands still. New items fade in and out until 0x52d0d0 says otherwise, and all of them say it.
    fn new(content: StepContent, position: [f32; 2], alignment: u8, colour: u32, duration: f32) -> Self {
        Self {
            content,
            position,
            alignment,
            colour,
            left: duration,
            duration,
            slide: [0.0; 2],
            scale: [1.0, 0.0, 1.0, 0.0],
            scaled: false,
            behind: Vec::new(),
            fade: [false; 2],
            flash: None,
            sound: None,
            speech: None,
            done: StepDone::None,
        }
    }

    fn picture(name: &'static str, position: [f32; 2], alignment: u8, colour: u32, duration: f32) -> Self {
        Self::new(StepContent::Picture(name), position, alignment, colour, duration)
    }

    fn text(text: &Words, position: [f32; 2], alignment: u8, colour: u32, duration: f32) -> Self {
        let text = StepContent::Text {
            text: text.clone(),
            font: FONT,
        };
        Self::new(text, position, alignment, colour, duration)
    }

    /// 0x52ceb0: the step after this one shows the same at the same place.
    fn then(&self, duration: f32) -> Self {
        Self {
            fade: self.fade,
            ..Self::new(
                self.content.clone(),
                self.position,
                self.alignment,
                self.colour,
                duration,
            )
        }
    }

    /// 0x52d020.
    fn at(mut self, position: [f32; 2]) -> Self {
        self.position = position;
        self
    }

    /// 0x52d070: it starts this far away.
    fn from(mut self, x: f32, y: f32) -> Self {
        self.slide = [x, y];
        self
    }

    /// 0x52d090: it moves this far from where it is.
    fn moving(mut self, x: f32, y: f32) -> Self {
        self.slide = [(-r(x)).s(), (-r(y)).s()];
        self.position = [(r(x) + self.position[0]).s(), (r(y) + self.position[1]).s()];
        self
    }

    /// 0x52d0f0.
    fn grown(mut self, scale: [f32; 4]) -> Self {
        (self.scale, self.scaled) = (scale, true);
        self
    }

    /// 0x52d0d0.
    fn faded(mut self, fade_in: bool, fade_out: bool) -> Self {
        self.fade = [fade_in, fade_out];
        self
    }

    /// 0x52d0e0: the first colour in odd tenths of a second, the second in even ones.
    fn flashing(mut self, odd: u32, even: u32) -> Self {
        self.flash = Some([odd, even]);
        self
    }

    fn coloured(mut self, colour: u32) -> Self {
        self.colour = colour;
        self
    }
}

/// 0x531670: 3, 2, 1, GO: one item of 20 steps. The end of GO's third step releases the cars.
pub fn countdown(w: &mut World) {
    let mut item = Item::new();
    for (picture, speech) in COUNTDOWN {
        let go = picture == "start0";
        let step = |y: f32, duration: f32| Step::picture(picture, [MIDDLE, y], 1, YELLOW, duration);
        let mut drop = step(260.0, 0.15).from(0.0, -300.0);
        drop.speech = Some(speech);
        let mut squash = step(290.0, 0.05).from(0.0, -30.0).grown([1.0, 0.0, 1.0, -0.75]);
        squash.sound = Some(UiSound::Countdown);
        let mut rebound = step(260.0, 0.05).from(0.0, 30.0).grown([1.0, 0.0, 0.25, 1.0]);
        rebound.sound = Some(if go { UiSound::Go } else { UiSound::Countdown });
        if go {
            rebound.done = StepDone::ReleaseCars;
        }
        let settle = step(260.0, 0.05).grown([1.0, 0.0, 1.25, -0.25]);
        let hold = step(260.0, 0.6).faded(false, true);
        item.extend([drop, squash, rebound, settle, hold]);
    }
    w.overlay.pictures.insert(0, item);
}

/// 0x531e70: banner of one line.
pub fn banner(w: &mut World, player: usize, text: Words) {
    w.overlay.messages.push(Message::Banner { player, text });
}

/// 0x532090: banner of two lines.
pub fn banner2(w: &mut World, player: usize, a: Words, b: Words) {
    w.overlay.messages.push(Message::Banner2 { player, a, b });
}

/// 0x531b70: bonus word, then the two lines that `follow` stands for.
pub fn bonus(w: &mut World, word: Words, follow: StepDone) {
    w.overlay.messages.push(Message::Bonus { word, follow });
}

/// 0x530cf0: cars by position, the last `leaving` of which are out.
pub fn eliminated(w: &mut World, player: usize, names: &[Words], leaving: usize) {
    let names = names.to_vec();
    w.overlay.messages.push(Message::Eliminated { player, names, leaving });
}

/// 0x5311b0: DUEL, beaten opponents under the player's name.
pub fn beaten(w: &mut World, names: &[Words]) {
    let names = names.to_vec();
    w.overlay.messages.push(Message::Beaten { names });
}

/// 0x5314b0: DUEL, new opponents, in the half of the player whose view asks for them.
pub fn new_opponents(w: &mut World, player: usize, names: &[Words]) {
    let names = names.to_vec();
    w.overlay.messages.push(Message::NewOpponents { player, names });
}

/// How far the layout of this player is moved down.
fn half(w: &World, player: usize) -> f32 {
    if w.flow.flow == SPLIT_SCREEN && player == 1 {
        LOWER_HALF
    } else {
        0.0
    }
}

/// Puts an item in front of its list.
fn show(w: &mut World, steps: Vec<Step>) {
    let list = match steps[0].content {
        StepContent::Picture(_) => &mut w.overlay.pictures,
        StepContent::Text { .. } => &mut w.overlay.texts,
    };
    list.insert(0, VecDeque::from(steps));
}

/// Makes the items of a message.
fn lay_out(w: &mut World, message: Message) {
    match message {
        Message::Banner { player, text } => lay_out_banner(w, player, &[text]),
        Message::Banner2 { player, a, b } => lay_out_banner(w, player, &[a, b]),
        Message::Bonus { word, follow } => lay_out_bonus(w, &word, follow),
        Message::Eliminated { player, names, leaving } => lay_out_eliminated(w, player, &names, leaving),
        Message::Beaten { names } => lay_out_beaten(w, &names),
        Message::NewOpponents { player, names } => lay_out_new_opponents(w, player, &names),
    }
}

/// 0x531e97 and 0x5320b6: x scale of the panel behind a banner for the width of its text and of the picture `colpan`, both in pixels.
pub fn panel_scale(text: f32, picture: f32) -> f32 {
    (r(text) / (r(picture) * 0.78f32) + 0.05f32).s()
}

/// 0x531e70 and 0x532090: a panel that opens, stays and closes, with one line in it or two.
fn lay_out_banner(w: &mut World, player: usize, lines: &[Words]) {
    const TURN: f32 = 0.25;
    const STAY: f32 = 1.5;
    let two = lines.len() == 2;
    let lower = match (w.mode(), two) {
        (mode::DRAFTING, true) => 60.0f32,
        (mode::DRAFTING | mode::RELAY, false) => 50.0,
        _ => 0.0,
    };
    let half = half(w, player);
    let place = |y: f32| [MIDDLE, (r(y) + half + lower).s()];
    let tall = if two { 1.5f32 } else { 1.0 };

    let mut open = Step::picture("colpan", place(120.0), 4, PANEL, TURN)
        .grown([0.0, 1.0, 0.0, tall])
        .faded(true, false);
    open.behind = lines.to_vec();
    let mut stay = open.then(STAY).grown([1.0, 0.0, tall, 0.0]).faded(false, false);
    stay.behind = lines.to_vec();
    let mut close = stay.then(TURN).grown([1.0, -1.0, tall, -tall]).faded(false, true);
    close.behind = lines.to_vec();
    show(w, vec![open, stay, close]);

    let alignments: &[u8] = if two { &[1, 7] } else { &[4] };
    for (line, &alignment) in lines.iter().zip(alignments) {
        let open = Step::text(line, place(122.0), alignment, GREY, TURN)
            .grown([0.0, 1.0, 0.0, 1.0])
            .faded(true, false);
        let stay = open.then(STAY).faded(false, false);
        let close = stay.then(TURN).grown([1.0, -1.0, 1.0, -1.0]).faded(false, true);
        show(w, vec![open, stay, close]);
    }
}

/// 0x531b70: a word on a panel that comes from above, goes up a little, flashes and leaves.
fn lay_out_bonus(w: &mut World, word: &Words, follow: StepDone) {
    let steps = |first: Step, below: f32| {
        let at = |y: f32| [MIDDLE, (r(y) - below).s()];
        let first = first.at(at(105.0)).from(0.0, -105.0);
        let up = first.then(0.1).at(at(95.0)).from(0.0, 10.0);
        let hold = up.then(5.0);
        let down = hold.then(0.1).at(at(105.0)).from(0.0, -10.0);
        let out = down.then(0.33).at(at(0.0)).from(0.0, 105.0);
        vec![first, up, hold, down, out]
    };
    let mut panel = steps(Step::picture("bonpan", [0.0; 2], 1, PANEL, COME_IN), 0.0);
    panel[1].done = follow;
    show(w, panel);
    let content = StepContent::Text {
        text: word.clone(),
        font: BONUS_FONT,
    };
    let mut text = steps(Step::new(content, [0.0; 2], 4, GREY, COME_IN), 45.0);
    text[2] = text[2].clone().flashing(GREY, YELLOW);
    show(w, text);
}

/// 0x531d30, 0x531dd0: the two lines under a bonus word.
fn bonus_lines(w: &mut World, which: StepDone) {
    let (title, seconds) = match which {
        StepDone::OvertakeBonus => (0x321, "+5 "),
        _ => (0x32b, "+3 "),
    };
    let line = |text: Words, y: f32, colour: u32| Step::text(&text, [MIDDLE, y], 4, colour, 5.0).faded(true, true);
    show(w, vec![line(vec![Word::Id(title)], 70.0, BLUE)]);
    let gain = vec![Word::Raw(seconds.into()), Word::Id(0x322)];
    show(w, vec![line(gain, 85.0, GREY)]);
}

/// Where the rows of a name list stand.
struct Rows {
    /// Width of the picture `panclip` in the layout: it is cut to whole pixels.
    width: f32,
    /// Top of the first row.
    top: f32,
}

impl Rows {
    const PANEL: &'static str = "panclip";
    /// Left edge of the panel, and of the text.
    const X: [f32; 2] = [0.0, 36.0];

    fn new(w: &World, player: usize) -> Self {
        const NATURAL: f32 = 256.0;
        let screen = Real::int(w.window[0] as i32);
        let width = if w.window[0] == 640 {
            NATURAL
        } else {
            let pixels = Real::int((screen * (1.0f32 / 640.0) * NATURAL).to_i32());
            (pixels / (screen * (1.0f32 / 640.0)).s()).s()
        };
        Self {
            width,
            top: (r(108.0) + half(w, player)).s(),
        }
    }

    /// Row distance, 17.
    fn y(&self, i: usize) -> f32 {
        (Real::int(i as i32) * 17.0f32 + self.top).s()
    }

    /// How far left of its place a row starts: the later ones farther.
    fn start(&self, i: usize) -> f32 {
        (-r(self.width) - r(self.width) * 0.166_67f32 * Real::int(i as i32)).s()
    }

    /// First step of the panel and of the text of a row that slides in as a whole (0x5311b0, 0x5314b0).
    fn row(&self, i: usize, name: &Words) -> [Step; 2] {
        let (y, start) = (self.y(i), self.start(i));
        let way = (-r(start)).s();
        let text_start = (r(start) + Self::X[1]).s();
        [
            Step::picture(Self::PANEL, [start, y], 10, PANEL, COME_IN).moving(way, 0.0),
            Step::text(name, [text_start, y], 8, GREY, COME_IN).moving(way, 0.0),
        ]
    }
}

/// 0x530cf0: the cars by position; the last ones are out and flash, then leave.
fn lay_out_eliminated(w: &mut World, player: usize, names: &[Words], leaving: usize) {
    let rows = Rows::new(w, player);
    let stay = names.len().saturating_sub(leaving);
    for (i, name) in names.iter().enumerate() {
        let (y, start) = (rows.y(i), rows.start(i));
        // the text starts nearer to its place than the panel to its own
        let mut panel = Step::picture(Rows::PANEL, [Rows::X[0], y], 10, PANEL, COME_IN).from(start, 0.0);
        if i == 0 {
            panel.sound = Some(UiSound::Slide);
        }
        let text = Step::text(name, [Rows::X[1], y], 8, GREY, COME_IN).from((r(start) + Rows::X[1]).s(), 0.0);
        let (panel_2, text_2) = (panel.then(3.0), text.then(3.0));
        let (panels, texts) = if i < stay {
            let mut last = panel_2.then(2.0).faded(false, true);
            if i == 0 {
                last.sound = Some(UiSound::Slide);
            }
            // the code gives the fade to the panel a second time, so the text goes at once
            let text_3 = text_2.then(2.0);
            (vec![panel, panel_2, last], vec![text, text_2, text_3])
        } else {
            let out = |step: Step, x: f32| step.at([(r(x) - rows.width).s(), y]).from(rows.width, 0.0);
            let panel_3 = out(panel_2.then(0.25), Rows::X[0]);
            let text_2 = text_2.coloured(BLACK);
            let text_3 = out(text_2.then(0.25).coloured(GREY), Rows::X[1]);
            (
                vec![panel, panel_2.flashing(RED, YELLOW), panel_3],
                vec![text, text_2, text_3],
            )
        };
        show(w, panels);
        show(w, texts);
    }
}

/// 0x5311b0: the player, and under him those he has beaten. They flash and leave, he moves down to where the next list ends.
fn lay_out_beaten(w: &mut World, names: &[Words]) {
    const MOVE: f32 = 0.25;
    let rows = Rows::new(w, 0);
    for (i, name) in names.iter().enumerate() {
        let [mut panel, text] = rows.row(i, name);
        if i == 0 {
            panel.sound = Some(UiSound::Slide);
            panel.speech = Some(Speech(if names.len() > 2 { 0x4f } else { 0x4e }));
        }
        let (panel_2, text_2) = (panel.then(3.0), text.then(3.0));
        if i > 0 {
            let away = (-r(rows.width)).s();
            let text_2 = text_2.coloured(BLACK);
            let panel_3 = panel_2.then(MOVE).moving(away, 0.0);
            let text_3 = text_2.then(MOVE).moving(away, 0.0).coloured(GREY);
            // they stay where they are, outside
            let (panel_4, text_4) = (panel_3.then(MOVE), text_3.then(MOVE));
            show(w, vec![panel, panel_2.flashing(RED, YELLOW), panel_3, panel_4]);
            show(w, vec![text, text_2, text_3, text_4]);
            continue;
        }
        let mut panel_3 = panel_2.then(MOVE);
        panel_3.sound = Some(UiSound::Slide);
        let text_3 = text_2.then(MOVE);
        let down = (Real::int(names.len() as i32) * 17.0f32).s();
        let mut panel_4 = panel_3.then(MOVE).moving(0.0, down);
        panel_4.done = StepDone::NewOpponents;
        let text_4 = text_3.then(MOVE).moving(0.0, down);
        let panel_5 = panel_4.then(3.333_33).faded(false, true);
        let text_5 = text_4.then(3.333_33).faded(false, true);
        show(w, vec![panel, panel_2, panel_3, panel_4, panel_5]);
        show(w, vec![text, text_2, text_3, text_4, text_5]);
    }
}

/// 0x5314b0.
fn lay_out_new_opponents(w: &mut World, player: usize, names: &[Words]) {
    let rows = Rows::new(w, player);
    for (i, name) in names.iter().enumerate() {
        let [mut panel, text] = rows.row(i, name);
        if i == 0 {
            panel.sound = Some(UiSound::Slide);
            panel.speech = Some(Speech(0x4d));
        }
        // the code sets the fade of the panel twice and that of the text never
        let panel_2 = panel.then(3.0).flashing(GREEN, YELLOW).faded(false, true);
        let text_2 = text.then(3.0).coloured(BLACK);
        show(w, vec![panel, panel_2]);
        show(w, vec![text, text_2]);
    }
}
