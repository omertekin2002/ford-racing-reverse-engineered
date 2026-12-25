//! The clock of the HUD queue and what is put into it (`hud.md` 9). Owner: hud.
//!
//! The rules ask for a message with one of the functions below. It waits in [`Overlay::messages`] and is laid out by the next [`update`], which
//! in the tick stands behind all rules: that is the state in which the original, which makes the items at once, runs the clock. Name lists that
//! the HUD asks for are laid out by [`drawn`].

use crate::session;
use crate::world::World;
use crate::world::overlay::{Item, Message, Overlay, Step, StepContent, StepDone, Words};
use fr3_api::sound::{SoundEvent, Speech, UiSound};
use fr3_base::r;

/// Colour of the digits, 0x8fc2a4.
const YELLOW: u32 = 0xffff_f987;

/// 0x52d1d0, once per tick: steps that end run their `StepDone`; GO releases the cars through
/// [`crate::session::race_go`].
pub fn update(w: &mut World) {
    lay_out_messages(w);
    // the picture list first: a text that a picture's callback adds loses this tick already
    run(w, |o| &mut o.pictures);
    run(w, |o| &mut o.texts);
}

fn lay_out_messages(w: &mut World) {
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
pub fn drawn(w: &mut World) {
    lay_out_messages(w);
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

/// 0x531670: 3, 2, 1, GO: one item of 20 steps. The end of GO's third step releases the cars.
pub fn countdown(w: &mut World) {
    let mut item = Item::new();
    for (picture, speech) in COUNTDOWN {
        let go = picture == "start0";
        let step = |y: f32, duration: f32, slide: f32, scale_y: [f32; 2]| Step {
            content: StepContent::Picture(picture),
            position: [320.0, y],
            alignment: 1,
            colour: YELLOW,
            left: duration,
            duration,
            slide: [0.0, slide],
            scale: [1.0, 0.0, scale_y[0], scale_y[1]],
            fade: [false; 2],
            flash: None,
            sound: None,
            speech: None,
            done: StepDone::None,
        };
        let mut drop = step(260.0, 0.15, -300.0, [1.0, 0.0]);
        drop.speech = Some(speech);
        let mut squash = step(290.0, 0.05, -30.0, [1.0, -0.75]);
        squash.sound = Some(UiSound::Countdown);
        let mut rebound = step(260.0, 0.05, 30.0, [0.25, 1.0]);
        rebound.sound = Some(if go { UiSound::Go } else { UiSound::Countdown });
        if go {
            rebound.done = StepDone::ReleaseCars;
        }
        let settle = step(260.0, 0.05, 0.0, [1.25, -0.25]);
        let mut hold = step(260.0, 0.6, 0.0, [1.0, 0.0]);
        hold.fade = [false, true];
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

/// 0x5314b0: DUEL, new opponents.
pub fn new_opponents(w: &mut World, names: &[Words]) {
    let names = names.to_vec();
    w.overlay.messages.push(Message::NewOpponents { names });
}

/// Makes the items of a message.
fn lay_out(w: &mut World, message: Message) {
    let _ = (w, message);
    todo!("hud: 0x531e70, 0x532090, 0x531b70, 0x530cf0, 0x5311b0, 0x5314b0")
}

/// 0x531d30, 0x531dd0: the two lines under a bonus word.
fn bonus_lines(w: &mut World, which: StepDone) {
    let _ = (w, which);
    todo!("hud: 0x531d30, 0x531dd0")
}
