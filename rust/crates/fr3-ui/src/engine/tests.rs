//! Sequences of calls, compared with the original's code step by step: everything drawn, every sound, every changed word
//! of every object (`scripts/reference/probes/ui-engine_port.py frames`).

#[path = "../../tests/common/mod.rs"]
pub(crate) mod common;

use super::tree::Range;
use super::*;
use crate::{Context, Direction, FileResult, FlowView, Loaded, Module, Outcome, Ui};
use fr3_api::input::{Action, InputEvent, Phase, Source};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::{DrawList, Picture, Prim};
use fr3_base::r;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

/// Writes down what a screen would hear.
struct Recorder(Log);

impl Screen for Recorder {
    fn file(&self) -> &'static str {
        ""
    }

    fn event(&mut self, event: Event, _: &mut Handle) {
        let line = match event {
            Event::Activate(o) => format!("activate #{}", o.0),
            Event::Row(o, number) => format!("row #{} {number}", o.0),
            Event::Focus(o) => format!("focus #{}", o.0),
            Event::Direction(o, code) => format!("direction #{} {code}", o.0),
            Event::AnimationEnd(o, _) => format!("end #{}", o.0),
            Event::Draw(o) => format!("draw #{}", o.0),
            Event::Message(_) => "message".into(),
            Event::Deferred => "deferred".into(),
            Event::Show | Event::Hide | Event::Frame => return,
            other => panic!("{other:?}"),
        };
        self.0.borrow_mut().push(line);
    }
}

fn bits(v: impl IntoIterator<Item = f32>) -> String {
    v.into_iter()
        .map(|v| format!("{:08x}", v.to_bits()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn float(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

/// The names of the pictures as the probe writes them.
pub(crate) fn texture(assets: &Assets, t: Texture) -> String {
    match t {
        t if t == assets.icons.enter => "enter".into(),
        t if t == assets.icons.escape => "escape".into(),
        t if t == assets.icons.key_c => "c".into(),
        Texture(n) => n.to_string(),
    }
}

/// The primitives as lines. Corners of pictures are half a pixel up and left of the edges.
pub(crate) fn drawn(ui: &Ui, assets: &Assets, out: &mut Vec<String>, screen: [i32; 2]) {
    let mut clip = bits([0.0, 0.0, screen[0] as f32, screen[1] as f32]);
    for (_, p) in &ui.list.prims {
        match p {
            Prim::Clip(Some(c)) => clip = bits([c.x0, c.y0, c.x1, c.y1]),
            Prim::Fill { rect, colour } => {
                let e = [rect.x0, rect.y0, rect.x1, rect.y1].map(|v| v as i32);
                out.push(format!("fill {} {} {} {} {colour:08x}", e[0], e[1], e[2], e[3]));
            }
            Prim::Picture {
                picture,
                corners,
                colour,
                ..
            } => {
                let Picture::Pcg(dir, entry) = picture else {
                    panic!("{picture:?}")
                };
                let name = (1..)
                    .map(Texture)
                    .find(|&t| assets.textures.info(t).picture == *picture);
                let name = name.unwrap_or_else(|| panic!("{dir} {entry}"));
                let e = [corners[0].x, corners[0].y, corners[2].x, corners[2].y];
                out.push(format!(
                    "picture {} {} {colour:08x} clip {clip}",
                    texture(assets, name),
                    bits(e)
                ));
            }
            Prim::Text {
                text,
                x,
                y,
                font,
                style,
                colour,
                scale,
                about,
            } => out.push(format!(
                "text {} {} font {font} {style} {colour:08x} about {} scale {} clip {clip}",
                common::repr(Some(text)),
                bits([*x, *y]),
                bits(*about),
                bits([*scale])
            )),
            other => panic!("{other:?}"),
        }
    }
}

/// The same shift for the original's edges.
pub(crate) fn shifted(line: &str) -> String {
    let Some(rest) = line.strip_prefix("picture ") else {
        return line.to_owned();
    };
    let mut f: Vec<String> = rest.split(' ').map(String::from).collect();
    for v in &mut f[1..5] {
        *v = bits([(r(float(v)) + -0.5).s()]);
    }
    format!("picture {}", f.join(" "))
}

/// What the probe writes about one object, by offset.
pub(crate) fn fields(
    t: &Tree,
    o: Object,
    assets: &Assets,
    number: &dyn Fn(Object) -> String,
) -> BTreeMap<String, String> {
    let line = common::line(t, o, number, &|x| texture(assets, x));
    let n = &t[o];
    let text = match n.kind {
        Kind::Basic | Kind::Graphic => None,
        _ => n.text.as_deref(),
    };
    // the words come last; an id or a text can have spaces
    let head = line.rfind(&format!("{} ", common::repr(text))).unwrap() + common::repr(text).len();
    let mut out: BTreeMap<String, String> = line[head..]
        .split_whitespace()
        .map(|w| w.split_once('=').unwrap())
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
    out.insert("text".into(), common::repr(text));
    let kids: Vec<_> = n.children.iter().map(|&c| number(c)).collect();
    out.insert("kids".into(), kids.join(","));
    out
}

fn input() -> fr3_input::Input {
    fr3_input::Input::new(&*common::files()).unwrap()
}

struct Player {
    ui: Ui,
    input: fr3_input::Input,
    log: Log,
    assets: Arc<Assets>,
    seen: BTreeMap<u32, BTreeMap<String, String>>,
    flow: FlowView,
}

impl Player {
    fn changes(&mut self) -> Vec<String> {
        let tree = &self.ui.loaded[0].tree;
        let now: BTreeMap<_, _> = tree
            .objects()
            .map(|o| (o.0, fields(tree, o, &self.assets, &|o| o.0.to_string())))
            .collect();
        let mut out = Vec::new();
        let none = BTreeMap::new();
        for (o, w) in &now {
            let old = self.seen.get(o).unwrap_or(&none);
            if w == old {
                continue;
            }
            let mut new: Vec<_> = w
                .iter()
                .filter(|(k, v)| old.get(*k) != Some(v))
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            new.sort();
            let mut gone: Vec<_> = old
                .keys()
                .filter(|k| !w.contains_key(*k))
                .map(|k| format!("-{k}"))
                .collect();
            gone.sort();
            new.extend(gone);
            out.push(format!("~ #{o} {}", new.join(" ")));
        }
        self.seen = now;
        out
    }

    fn step(&mut self, op: &str, career: &mut fr3_career::Career, screen: [i32; 2]) -> Vec<String> {
        let (name, rest) = op.split_once(' ').unwrap_or((op, ""));
        let f: Vec<&str> = rest.split(' ').collect();
        let object = |i: usize| Object(f[i].strip_prefix('#').unwrap().parse().unwrap());
        let int = |i: usize| f[i].parse::<i32>().unwrap();
        let on = |i: usize| int(i) != 0;
        let colour = |i: usize| u32::from_str_radix(f[i], 16).unwrap();
        // a text is the last argument and can have spaces
        let tail = |i: usize| rest.splitn(i + 1, ' ').nth(i).unwrap_or("");
        let mut cx = Context {
            career,
            world: None,
            flow: &self.flow,
            input: &mut self.input,
            window: screen.map(|v| v as u32),
            dt: if name.ends_with("pass") { float(f[0]) } else { 0.0 },
        };
        let cx = &mut cx;
        let mut extra = Vec::new();
        self.ui.list.prims.clear();
        match name {
            "show" => self.ui.show(0, cx, true),
            "look" => {}
            "pass" | "quiet_pass" => {
                self.ui.ctl.clips = Clips::window(screen);
                self.ui.run(0, cx, |r| r.screen_pass());
            }
            "down" => self.ui.run(0, cx, |r| r.direction(Direction::Down)),
            "up" => self.ui.run(0, cx, |r| r.direction(Direction::Up)),
            "left" => self.ui.run(0, cx, |r| r.direction(Direction::Left)),
            "right" => self.ui.run(0, cx, |r| r.direction(Direction::Right)),
            "select" => self.ui.run(0, cx, |r| r.select()),
            "back" => self.ui.run(0, cx, |r| r.back()),
            "event" => {
                self.ui.stack = vec![0];
                cx.dt = float(f[4]);
                self.ui.input(&[event(&f)], &[], cx);
            }
            "file_init" => {
                self.ui.loaded[0].screen = Box::new(file::FileScreen);
                self.ui.stack = vec![0];
                self.ui.run(0, cx, |r| r.screen.load(&mut r.h));
            }
            "file_open" => {
                self.ui.module = [
                    Module::FileAutosave,
                    Module::FileLoad,
                    Module::FileLoadAtBootup,
                    Module::FileSave,
                ][int(0) as usize - 0xf];
                self.ui.show(0, cx, true);
                assert!(self.ui.take_file_action().is_some());
                let result = match int(1) {
                    1 => FileResult::Done,
                    -103 => FileResult::NoFile,
                    _ => FileResult::Failed,
                };
                self.ui.file_done(result, cx);
            }
            "file_close" => self.ui.show(0, cx, false),
            _ => self.ui.run(0, cx, |r| {
                let h = &mut r.h;
                match name {
                    "focus" => r.screen.set_focus(object(0), h),
                    "message_close" => r.screen.close_message(h),
                    "message" => {
                        let two = if on(0) { Buttons::Two } else { Buttons::One };
                        h.open_message(tail(1), two, true);
                    }
                    "message_buttons" => {
                        let (left, right) = rest.split_once('|').unwrap();
                        h.message_buttons(left, right);
                    }
                    "deferred" => h.ctl.deferred = true,
                    "show_standard" => h.show_standard(int(1), on(2), on(3)),
                    "show_plain" => h.show_plain(on(1)),
                    "show_overlay" => h.show_overlay(),
                    "menubar" => h.set_up_menubar(object(0)),
                    "single_ring" => h.set_up_single_ring(),
                    "disable" => h.set_disabled(object(0), on(1)),
                    "text_colours" => h.standard_text_colours(object(0)),
                    "button_colours" => h.standard_button_colours(object(0)),
                    "animate" => h.animate(object(0), on(1)),
                    "centre_on" => h.centre_on(object(0), object(1)),
                    "move_bar" => h.move_bar(object(0), object(1)),
                    "copy_look" => h.copy_look(object(0), object(1)),
                    "accept" => h.accept_transition(),
                    "quick_exit" => {
                        if h.quick_exit(on(1)) {
                            r.screen.event(Event::Deferred, h);
                        }
                    }
                    "value_row" => h.value_row(object(1), on(2), on(3), on(4)),
                    "arrows_at_slider" => h.arrows_at_slider(object(0), object(1), object(2), int(3)),
                    "arrows_at_label" => h.arrows_at_label(object(0), object(1), object(2)),
                    "select_bar" => {
                        let side = [Side::Left, Side::Right, Side::Centre][int(2) as usize - 1];
                        h.select_bar(object(0), object(1), side);
                    }
                    "select_bar_2" => {
                        let side = if int(1) == 1 { Side::Left } else { Side::Right };
                        h.select_bar_2(object(0), side);
                    }
                    "text_box_open" => h.text_box_open(object(0)),
                    "text_box_type" => h.text_box_type(object(0), &tail(1).replace("space", " ")),
                    "text_box_delete" => h.text_box_delete(object(0)),
                    "text_size" => extra.push(format!("= {}", bits(h.text_size(object(0))))),
                    "text_box" => extra.push(format!("= {}", bits(h.text_box(object(0))))),
                    "stack" => {
                        let list: Vec<_> = (0..f.len()).map(object).collect();
                        extra.push(format!("= {}", bits(h.stack(&list))));
                    }
                    "get" => extra.push(format!("= {}", bits(getters(h.tree, object(0))))),
                    _ => tree_step(h.tree, name, &f, tail(4), &object, &int, &colour),
                }
            }),
        }
        let mut out: Vec<String> = self.log.borrow_mut().drain(..).collect();
        for s in self.ui.sounds.drain(..) {
            match s {
                SoundEvent::Ui(s) => out.push(format!("sound {}", s as i32)),
                SoundEvent::PauseAll => out.push("sounds pause".into()),
                SoundEvent::ResumeAll => out.push("sounds resume".into()),
                SoundEvent::ResumeInterface => out.push("sounds interface".into()),
                SoundEvent::Mix => out.push("sounds mix".into()),
                other => panic!("{other:?}"),
            }
        }
        if std::mem::take(&mut self.ui.ctl.input) == InputMode::Ignored {
            out.push("input off".into());
        }
        // no gameflow takes notice of the end of the page here, so it goes on
        match std::mem::replace(&mut self.ui.outcome, Outcome::Open) {
            Outcome::Open => {}
            Outcome::Back => out.push("module 1".into()),
            Outcome::Done(_) => out.push("module 2".into()),
            Outcome::Quit => out.push("quit".into()),
        }
        drawn(&self.ui, &self.assets, &mut out, screen);
        out.append(&mut extra);
        out
    }
}

/// `ACTION PLAYER PHASE VALUE`, an event of the poll.
fn event(f: &[&str]) -> InputEvent {
    InputEvent {
        action: match f[0] {
            "up" => Action::Up,
            "down" => Action::Down,
            "left" => Action::Left,
            "right" => Action::Right,
            "pov" => Action::Pov,
            "back" => Action::Back,
            "select" => Action::Select,
            other => panic!("{other}"),
        },
        phase: if f[2] == "1" { Phase::Pressed } else { Phase::Held },
        player: f[1].parse().unwrap(),
        value: float(f[3]),
        source: Source::Keyboard,
        control: 0,
    }
}

/// Numbers that screens read, in the order of `ui-engine_more.py`, which cannot tell -0 from 0.
fn getters(t: &Tree, o: Object) -> Vec<f32> {
    let both = |f: fn(&Tree, Object, usize) -> f32| [f(t, o, 0), f(t, o, 1)];
    [
        both(Tree::position_end),
        both(Tree::position_start),
        both(Tree::end_fraction),
        both(Tree::start_fraction),
        both(Tree::size_fraction),
        both(Tree::size_end),
        t.position(o),
        t.size(o),
    ]
    .concat()
    .into_iter()
    .map(|v| if v == 0.0 { 0.0 } else { v })
    .collect()
}

/// Setters of the tree.
fn tree_step(
    t: &mut Tree,
    name: &str,
    f: &[&str],
    tail: &str,
    object: &dyn Fn(usize) -> Object,
    int: &dyn Fn(usize) -> i32,
    colour: &dyn Fn(usize) -> u32,
) {
    let o = object(0);
    let v = || float(f[1]);
    match name {
        "set_x" => t.set_x(o, v()),
        "set_y" => t.set_y(o, v()),
        "set_x_end" => t.set_x_end(o, v()),
        "set_y_end" => t.set_y_end(o, v()),
        "set_x_start" => t.set_x_start(o, v()),
        "set_y_start" => t.set_y_start(o, v()),
        "move_end_x" => t.move_end(o, 0, v()),
        "move_end_y" => t.move_end(o, 1, v()),
        "move_start_x" => t.move_start(o, 0, v()),
        "move_start_y" => t.move_start(o, 1, v()),
        "place_x" => t.place(o, 0, v()),
        "place_y" => t.place(o, 1, v()),
        "set_width" => t.set_width(o, v()),
        "set_height" => t.set_height(o, v()),
        "grow_end_w" => t.grow_end(o, 0, v()),
        "grow_end_h" => t.grow_end(o, 1, v()),
        "grow_start_w" => t.grow_start(o, 0, v()),
        "grow_start_h" => t.grow_start(o, 1, v()),
        "colour" => t.set_colour(o, colour(1)),
        "colour_end" => t.set_colour_end(o, colour(1)),
        "colour_start" => t.set_colour_start(o, colour(1)),
        "high_colour" => t.set_highlighted_colour(o, colour(1)),
        "high_colour_end" => t.set_look_colour_end(o, Look::Highlighted, colour(1)),
        "high_colour_start" => t.set_look_colour_start(o, Look::Highlighted, colour(1)),
        "font_colour" => t.set_font_colour(o, colour(1)),
        "font_colour_end" => t.set_look_font_colour_end(o, Look::Normal, colour(1)),
        "font_colour_start" => t.set_look_font_colour_start(o, Look::Normal, colour(1)),
        "high_font_colour_end" => t.set_look_font_colour_end(o, Look::Highlighted, colour(1)),
        "high_font_colour_start" => t.set_look_font_colour_start(o, Look::Highlighted, colour(1)),
        "press_colour" => t.set_look_colour(o, Look::Pressed, colour(1)),
        "press_colour_end" => t.set_look_colour_end(o, Look::Pressed, colour(1)),
        "press_colour_start" => t.set_look_colour_start(o, Look::Pressed, colour(1)),
        "press_font_colour" => t.set_look_font_colour(o, Look::Pressed, colour(1)),
        "press_font_colour_end" => t.set_look_font_colour_end(o, Look::Pressed, colour(1)),
        "press_font_colour_start" => t.set_look_font_colour_start(o, Look::Pressed, colour(1)),
        "autosize" => t[o].autosize = int(1) != 0 && !matches!(t[o].kind, Kind::Basic | Kind::Text),
        "resize_w" => t.resize(o, 0, v()),
        "resize_h" => t.resize(o, 1, v()),
        "clock" => {
            let c = t.clock_mut(o, Channel::ALL[int(1) as usize]);
            match int(2) {
                0 => c.animation = Animation::from_number(int(3)),
                1 => c.length = float(f[3]),
                2 => c.elapsed = float(f[3]),
                3 => c.offset = float(f[3]),
                _ => c.active = int(3) != 0,
            }
        }
        "picture" => {
            let picture = t.assets.textures.by_index(int(2));
            t.set_look_texture(
                o,
                [Look::Normal, Look::Highlighted, Look::Pressed][int(1) as usize],
                picture,
            );
        }
        "poke" => {
            let look = [Look::Normal, Look::Highlighted, Look::Pressed][int(1) as usize];
            let g = &mut t[o].looks[look as usize];
            let field = int(2) as usize;
            let place = match field {
                0 | 2 => &mut g.position_end[field / 2],
                1 | 3 => &mut g.position_start[field / 2],
                4 | 5 => &mut g.size_end[field - 4],
                _ => &mut g.size_start[field - 6],
            };
            *place = float(f[3]);
        }
        "clear_text" => t.clear_text(o),
        "set_value" => t.set_value(o, float(f[1]), float(f[2])),
        "copy" => {
            t.copy_from(None, o, Some(Object(0)));
        }
        "move_before" => t.move_before(o, Some(object(1))),
        "high_font_colour" => t.set_highlighted_font_colour(o, colour(1)),
        "font" => t.set_font(o, int(1)),
        "high_font" => t.set_highlighted_font(o, int(1)),
        "text_id" => t.set_text_id(o, int(1)),
        "justify" => t.set_justify(o, int(1) as u8),
        "texture_index" => t.set_texture_index(o, int(1)),
        "drawable" => t.set_drawable(o, int(1) != 0),
        "disabled" => t.set_disabled(o, int(1) != 0),
        "clear" => t.set_clear(o, int(1) != 0),
        "highlighted" => t.set_highlighted(o, int(1) != 0),
        "state" => t.set_state(o, [State::Normal, State::Pressed, State::Highlighted][int(1) as usize]),
        "set_text" => t.set_text(o, f[1..].join(" ").replace("\\t", "\t").replace("\\n", "\n")),
        "release" => t.release(o),
        "animation" => t.set_animation(o, Animation::from_number(int(1))),
        "length" => t.set_length(o, v()),
        "offset" => t.set_offset(o, v()),
        "elapsed" => t.set_elapsed(o, v()),
        "restart_object" => t.restart_object(o),
        "restart" => t.restart(o),
        "restart_value" => t.restart_channel(o, Channel::Value),
        "restart_colour" => t.restart_channel(o, Channel::Colour),
        "restart_position" => t.restart_channel(o, Channel::Position),
        "restart_size" => t.restart_channel(o, Channel::Size),
        "to_front" => t.bring_to_front(o),
        "list_clear" => t.list_clear(o),
        "list_add" => {
            t.list_add(o, tail, int(1), int(2), colour(3));
        }
        "wrap" => t[o].wrap = int(1) != 0,
        "colour_animation" => t.clock_mut(o, Channel::Colour).animation = Animation::from_number(int(1)),
        "item" => t[o].item = int(1),
        "mode" => (t[o].activate_mode, t[o].event_mode) = (int(1) as u8, int(2) as u8),
        "flags" => {
            let b = int(1);
            t[o].stretch = b & 1 != 0;
            t[o].flip = [b & 2 != 0, b & 4 != 0];
            t[o].texture_offset = [float(f[2]), float(f[3])];
        }
        "callbacks" => {
            let has = |i: i32| int(1) >> i & 1 != 0;
            let n = &mut t[o];
            let place = [&mut n.on_activate, &mut n.on_event, &mut n.on_draw];
            for (i, c) in place
                .into_iter()
                .chain(n.clocks.iter_mut().map(|c| &mut c.end))
                .enumerate()
            {
                if has(i as i32) {
                    *c = Callback::Screen;
                }
            }
        }
        "list_callback" => t[o].on_activate = Callback::Screen,
        "value" => {
            let (end, start) = (float(f[1]), float(f[2]));
            t[o].value = Range { end, start };
        }
        _ => panic!("{name}"),
    }
}

/// Emulated: every call, every primitive.
#[test]
fn sequences_like_the_original() {
    let (steps, lines) = play("ui-engine_frames.bin", false);
    assert!(steps > 2700 && lines > 31_000, "{steps} {lines}");
}

/// The running game (`ui-engine_live.py`): the words of all objects of the main menu after every pass.
#[test]
fn main_menu_like_the_running_original() {
    let (steps, lines) = play("ui-engine_live.bin", true);
    assert!(steps > 100 && lines > 1000, "{steps} {lines}");
}

/// The running game with real keys and its own frame times (`ui-engine_live.py N keys`): events of the poll, key repeat, focus.
#[test]
fn keys_like_the_running_original() {
    let (steps, lines) = play("ui-engine_keys.bin", true);
    assert!(steps > 100 && lines > 1000, "{steps} {lines}");
}

/// Random calls on every page (`ui-engine_more.py`). `FR3_UI_CALLS` names further files of that probe.
#[test]
fn random_calls_like_the_original() {
    for file in std::env::var("FR3_UI_CALLS").unwrap_or_default().split_whitespace() {
        play_text(&std::fs::read_to_string(file).unwrap(), false);
    }
    let (steps, lines) = play("ui-engine_more.bin", false);
    assert!(steps > 2000 && lines > 10_000, "{steps} {lines}");
}

fn play(data: &str, live: bool) -> (usize, usize) {
    play_text(&common::data(data), live)
}

fn play_text(golden: &str, live: bool) -> (usize, usize) {
    let mut career = fr3_career::Career::new(&common::game, 0).unwrap();
    let texts = Arc::new(career.content.texts.clone());
    let mut lines = golden.lines().peekable();
    let (mut steps, mut compared, mut bad) = (0, 0, 0);
    let mut known = BTreeMap::new();
    let input = input();
    while let Some(head) = lines.next() {
        let [title, file, size]: [&str; 3] = head
            .strip_prefix("= ")
            .unwrap()
            .split(" | ")
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let screen: Vec<i32> = size.split(' ').map(|v| v.parse().unwrap()).collect();
        let screen = [screen[0], screen[1]];
        let assets = known
            .entry(screen)
            .or_insert_with(|| common::assets(&texts, screen))
            .clone();
        let log = Log::default();
        let mut tree = Tree::new(assets.clone(), texts.clone(), screen);
        tree.run_script(&common::files(), &assets, file, None).unwrap();
        let mut ui = Ui::new(common::files());
        ui.shared = Some((assets.clone(), texts.clone()));
        ui.ctl.message.build(&assets, &texts, screen);
        ui.loaded.push(Loaded {
            file: "",
            tree,
            screen: Box::new(Recorder(log.clone())),
        });
        ui.module = Module::Start;
        let mut p = Player {
            ui,
            log,
            assets: assets.clone(),
            seen: BTreeMap::new(),
            flow: FlowView::default(),
            input: input.clone(),
        };
        if !live {
            p.changes();
        }
        let mut n = 0;
        while let Some(op) = lines.next_if(|l| l.starts_with("> ")) {
            let mut original = Vec::new();
            while let Some(l) = lines.next_if(|l| !l.starts_with("> ") && !(l.starts_with("= ") && l.contains(" | "))) {
                original.push(shifted(l));
            }
            let mut ours = p.step(&op[2..], &mut career, screen);
            if live {
                // only the objects are recorded, once per pass
                if !op.starts_with("> pass") && !op.starts_with("> look") {
                    continue;
                }
                ours.clear();
            }
            ours.extend(p.changes());
            // the order counts among the callbacks, among the sounds, among the primitives
            ours.sort_by_key(|l| group(l));
            original.sort_by_key(|l| group(l));
            n += 1;
            steps += 1;
            compared += original.len();
            if ours != original {
                bad += 1;
                println!("{title} {size}, step {n}: {op}");
                let only = |who: &str, a: &[String], b: &[String]| {
                    let different = a.iter().filter(|l| !b.contains(l)).take(8);
                    different.for_each(|l| println!("  {who} {l}"));
                };
                only("port    ", &ours, &original);
                only("original", &original, &ours);
                // one difference leads to others: go on with the next sequence
                while lines.next_if(|l| !(l.starts_with("= ") && l.contains(" | "))).is_some() {}
                break;
            }
        }
    }
    println!("{steps} steps, {compared} lines");
    assert_eq!(bad, 0, "sequences with differences");
    (steps, compared)
}

fn group(l: &str) -> usize {
    let groups: [&[&str]; 5] = [
        &["sound ", "sounds "],
        &["input ", "module "],
        &["fill ", "picture ", "text "],
        &["= "],
        &["~ "],
    ];
    groups
        .iter()
        .position(|g| g.iter().any(|p| l.starts_with(p)))
        .map_or(0, |i| i + 1)
}

/// `ui-engine_port.py numbers`.
#[test]
fn numbers_like_the_original() {
    let golden = common::data("ui-engine_numbers.bin");
    let fonts = text::Fonts::load(&common::files());
    let mut repeat = [crate::Repeat::default(); 2];
    let mut career = fr3_career::Career::new(&common::game, 0).unwrap();
    let mut ui = Ui::new(common::files());
    ui.safe_area = true;
    let (mut border, mut input) = (0, input());
    let mut kinds = BTreeMap::new();
    for line in golden.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let int = |i: usize| f[i].parse::<i32>().unwrap();
        *kinds.entry(f[0]).or_insert(0) += 1;
        match f[0] {
            "repeat" => {
                let fired = repeat[int(1) as usize].fires(f[2] == "1", float(f[3]));
                assert_eq!(fired, f[4] == "1", "{line}");
            }
            "height" => assert_eq!(bits([fonts.line_height(int(3), [int(1), int(2)])]), f[4], "{line}"),
            "width" => {
                let text = line.splitn(6, ' ').nth(5).unwrap();
                assert_eq!(bits([fonts.text_width(int(3), text, [int(1), int(2)])]), f[4], "{line}");
            }
            "view" => {
                let screen = [int(1), int(2)];
                ui.loaded.clear();
                let assets = Arc::new(Assets::default());
                let mut tree = Tree::new(assets.clone(), Arc::default(), screen);
                let root = tree.create(Kind::Screen, None);
                let area = tree.create(Kind::Area, Some(root));
                tree.set_position(area, float(f[3]), float(f[4]));
                tree.set_size(area, float(f[5]), float(f[6]));
                let log = Log::default();
                ui.loaded.push(Loaded {
                    file: "",
                    tree,
                    screen: Box::new(Recorder(log)),
                });
                let flow = FlowView::default();
                let mut cx = Context {
                    career: &mut career,
                    world: None,
                    flow: &flow,
                    input: &mut input,
                    window: screen.map(|v| v as u32),
                    dt: 0.0,
                };
                ui.list.prims.clear();
                ui.run(0, &mut cx, |r| {
                    r.h.attach_view(area);
                    r.h.show_view(area, "3DDATA/CARS/COBRA", "COBRA");
                    // the first pass makes the object
                    r.h.view_pass(area);
                    r.h.view_pass(area);
                });
                let [(_, Prim::Model(m))] = &ui.list.prims[..] else {
                    panic!("{:?}", ui.list)
                };
                let ours = [m.rect.x0, m.rect.y0, m.rect.x1, m.rect.y1];
                let [w, h] = screen.map(f64::from);
                if w * 3.0 > h * 4.0 {
                    // the plugin puts x into the middle 4:3 area; here the renderer does that for `Layer::Menu`
                    let squeezed = |x: f32| (f64::from(x) - w / 2.0) * (h * 4.0 / 3.0 / w) + w / 2.0;
                    let ours = [squeezed(ours[0]), ours[1].into(), squeezed(ours[2]), ours[3].into()];
                    for (a, b) in ours.into_iter().zip(&f[7..]) {
                        assert!((a - f64::from(float(b))).abs() < 1e-3, "{line}: {ours:?}");
                    }
                } else {
                    assert_eq!(bits(ours), f[7..].join(" "), "{line}");
                }
            }
            "border" => {
                let mut list = DrawList::default();
                ui.draw_safe_area([int(1) as u32, int(2) as u32], &mut list);
                let Prim::Fill { rect, colour } = &list.prims[border % 4].1 else {
                    panic!()
                };
                border += 1;
                let swapped = |v: f32| v.to_bits().swap_bytes();
                let corner = |x: f32, y: f32| format!("{:08x}{:08x}", swapped(x), swapped(y));
                let ours = [
                    corner(rect.x0, rect.y0),
                    corner(rect.x1, rect.y0),
                    corner(rect.x1, rect.y1),
                    corner(rect.x0, rect.y1),
                ];
                assert_eq!(ours, f[3..7], "{line}");
                assert_eq!(format!("{colour:08x}"), f[7], "{line}");
            }
            _ => panic!("{line}"),
        }
    }
    println!("{kinds:?}");
    assert_eq!(kinds.values().sum::<i32>(), 800 + 30 + 1200 + 300 + 20);
}

/// The way that gameflow goes: open, input, outcome, frame, file work.
#[test]
fn file_pages_through_the_public_interface() {
    let mut career = fr3_career::Career::new(&common::game, 0).unwrap();
    let (flow, mut input) = (FlowView::default(), input());
    let mut cx = Context {
        career: &mut career,
        world: None,
        flow: &flow,
        input: &mut input,
        window: [640, 480],
        dt: 1.0 / 60.0,
    };
    let cx = &mut cx;
    let mut sounds = Vec::new();
    let enter = InputEvent {
        action: Action::Select,
        phase: Phase::Pressed,
        player: 0,
        value: 1.0,
        source: Source::Keyboard,
        control: 0,
    };
    let texts = |ui: &Ui, cx: &Context| -> Vec<String> {
        let mut list = DrawList::default();
        ui.draw(cx, &mut list);
        let text = |p: (fr3_api::ui2d::Layer, Prim)| match p.1 {
            Prim::Text { text, .. } => Some(text),
            _ => None,
        };
        list.prims.into_iter().filter_map(text).collect()
    };
    let mut ui = Ui::new(common::files());

    cx.career.changed = true;
    ui.open(Module::FileSave, cx, false);
    assert_eq!(ui.frame(cx, &mut sounds), Outcome::Open);
    assert_eq!(
        sounds,
        [SoundEvent::PauseAll, SoundEvent::ResumeInterface, SoundEvent::Mix]
    );
    assert_eq!(texts(&ui, cx), ["SAVING", "PLEASE WAIT"]);
    assert_eq!(ui.take_file_action(), Some(crate::FileAction::Save));
    ui.input(&[enter], &[], cx);
    assert_eq!(ui.outcome(), Outcome::Open, "no input while it saves");
    assert!(cx.career.changed);
    ui.file_done(FileResult::Done, cx);
    assert!(!cx.career.changed, "0x4b3aa0: everything is written");
    assert_eq!(ui.outcome(), Outcome::Done(vec![]));

    ui.open(Module::FileLoadAtBootup, cx, false);
    ui.frame(cx, &mut sounds);
    assert_eq!(ui.take_file_action(), Some(crate::FileAction::Load));
    ui.file_done(FileResult::Failed, cx);
    assert!(ui.message_open());
    for _ in 0..15 {
        assert_eq!(ui.frame(cx, &mut sounds), Outcome::Open);
    }
    let shown = texts(&ui, cx);
    assert!(
        shown.contains(&"OK".to_string()) && shown.iter().any(|t| t.contains("UNABLE")),
        "{shown:?}"
    );
    sounds.clear();
    ui.input(&[enter], &[], cx);
    assert_eq!(ui.outcome(), Outcome::Done(vec![]));
    assert!(!ui.message_open());
    ui.frame(cx, &mut sounds);
    assert_eq!(sounds, [SoundEvent::Ui(fr3_api::sound::UiSound::Accept)]);
    ui.close(cx);
    assert_eq!(ui.module(), None);
}

/// 0x4a3ce0, 0x49a92b: a page that goes on after its exit animation gets its input back after the next poll.
#[test]
fn input_comes_back_after_a_deferred_exit() {
    let mut career = fr3_career::Career::new(&common::game, 0).unwrap();
    let (flow, mut input) = (FlowView::default(), input());
    let mut cx = Context {
        career: &mut career,
        world: None,
        flow: &flow,
        input: &mut input,
        window: [640, 480],
        dt: 1.0 / 60.0,
    };
    let cx = &mut cx;
    let texts = Arc::new(cx.career.content.texts.clone());
    let assets = common::assets(&texts, [640, 480]);
    let mut tree = Tree::new(assets.clone(), texts.clone(), [640, 480]);
    tree.run_script(&common::files(), &assets, "UI/GAMEF.UI", None).unwrap();
    let button = tree.get("BUTTON1");
    tree[button].on_activate = Callback::Screen;
    let log = Log::default();
    let mut ui = Ui::new(common::files());
    ui.shared = Some((assets, texts));
    ui.loaded.push(Loaded {
        file: "",
        tree,
        screen: Box::new(Recorder(log.clone())),
    });
    ui.stack = vec![0];
    ui.show(0, cx, true);
    let (mut sounds, enter) = (Vec::new(), [event(&["select", "0", "1", "3f800000"])]);
    ui.run(0, cx, |r| {
        r.screen.set_focus(button, &mut r.h);
        r.h.ctl.deferred = true;
        r.h.accept_transition();
    });
    let mut passes = 0;
    while log.borrow().is_empty() {
        ui.input(&enter, &[], cx);
        assert_eq!(ui.frame(cx, &mut sounds), Outcome::Open);
        passes += 1;
        assert!(passes < 60);
    }
    assert_eq!(*log.borrow(), ["deferred"], "Enter did nothing for {passes} passes");
    ui.input(&enter, &[], cx);
    assert_eq!(log.borrow().len(), 1, "not in the poll after the end either");
    ui.input(&enter, &[], cx);
    assert_eq!(log.borrow()[1..], [format!("activate #{}", button.0)]);
}
