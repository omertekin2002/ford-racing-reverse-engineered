//! AUDIO.UI, the volumes (0x4a7ac0 .. 0x4a8bc7, `ui-front.md` 7.1).

use super::menus::{BACK_IN_RACE, place_back, set_scene};
use super::{ValueBar, in_race, row, settings, stay};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Event, Handle, Kind, Object, Screen, colours, rgba};
use crate::module::Value;
use fr3_api::sound::{SoundEvent, UiSound};
use fr3_base::{Real, r};

/// Rows by their number less one (0x591a8c).
const ROWS: [&str; 6] = [
    "ENGINE",
    "SPEECH",
    "INGAMEMUSIC",
    "MENUMUSIC",
    "AUDIOOUTPUT",
    "SOUNDTRACK",
];
/// Volume of the profile behind each slider (0x4a81ac).
const VOLUMES: [usize; 4] = [4, 5, 2, 3];
/// The values in the order in which the page leaves them: kind and row.
const VALUES: [(i32, usize); 4] = [(0x38, 0), (0x3e, 1), (0x3b, 3), (0x3a, 2)];
const AUDIO_OUTPUT: i32 = 0x3c;
const SOUNDTRACK: i32 = 0x3d;
const ENGINE: usize = 0;
const MENU_MUSIC: usize = 3;
/// Volume 3 of the profile.
const MENU_MUSIC_VOLUME: usize = 3;
/// A tenth, as the original's f32.
const TENTH: f32 = f32::from_bits(0x3dcc_cccd);

/// Module 0x2b.
#[derive(Debug, Default)]
pub struct Audio {
    bar: Option<ValueBar>,
    rows: Vec<Object>,
    /// Slider or text of each row (0x8d9f9c).
    values: Vec<Object>,
    /// 0..=10 (0x8d9f84).
    steps: [i32; 6],
    /// 0x591ab8.
    last: usize,
}

/// A volume of so many steps.
fn volume(steps: i32) -> f32 {
    (Real::int(steps) * TENTH).s()
}

/// 0x4a81ed: steps of a volume.
pub(super) fn steps(v: f32) -> i32 {
    (r(v) * 10.0 + 0.5).floor().to_i32()
}

impl Audio {
    fn bar(&self) -> ValueBar {
        self.bar.expect("the page is loaded")
    }

    /// Bar with its two parts: the scale and the button.
    fn slider(h: &Handle, value: Object) -> [Object; 2] {
        let scale = h.tree.child(value).expect("the scale of a slider");
        [scale, h.tree.next(scale).expect("the button of a slider")]
    }

    /// 0x4a87e0: size of the sliders and of what is in them.
    fn shape(&self, h: &mut Handle) {
        for &value in &self.values[..4] {
            let [scale, button] = Self::slider(h, value);
            h.tree.set_width(value, f32::from_bits(0x3e8f_3333));
            h.tree.set_height(value, f32::from_bits(0x3d2a_aaab));
            h.tree.place(scale, 0, f32::from_bits(0x3cfb_b5a2));
            h.tree.place(scale, 1, f32::from_bits(0x3e8c_cccd));
            h.tree.place(button, 0, 0.0);
            h.tree.place(button, 1, 0.0);
        }
    }

    /// 0x4a7ff0: all values, and the arrows beside the one that has the focus.
    fn update(&self, h: &mut Handle) {
        let bar = self.bar();
        for (i, (&row, &value)) in self.rows.iter().zip(&self.values).enumerate() {
            let is_text = h.tree[value].kind == Kind::Text;
            let focus = h.focus() == Some(row);
            if is_text {
                h.copy_look(value, row);
                h.tree.set_font(value, 2);
            } else {
                // 0x4a8750
                let [_, button] = Self::slider(h, value);
                let blue = if focus { 102 } else { 255 };
                h.tree.set_colour(button, rgba(255, 255, blue, 255));
            }
            match i {
                0..=3 => {
                    // 0x4a85a0
                    let [scale, button] = Self::slider(h, value);
                    let n = Real::int(self.steps[i]);
                    let filled = h.tree.child(scale).expect("the filled part of a slider");
                    h.tree.resize(filled, 0, (n * TENTH).s());
                    let way = Real::ONE - h.tree.size_fraction(button, 0);
                    h.tree.place(button, 0, (way * (r(n.s()) / 10.0)).s());
                }
                5 => h.tree.set_text(value, "DEFAULT"),
                _ => {}
            }
            if focus {
                if is_text {
                    bar.beside_text(h, value);
                } else {
                    let from = h.tree.position_end(bar.right, 0);
                    h.arrows_at_slider(value, bar.left, bar.right, 5);
                    h.tree.move_start(bar.right, 0, from);
                }
            }
        }
    }

    /// 0x4a8290, 0x4a8430. RACE MUSIC writes its value over the menu music of the profile, too; leaving the page puts that right.
    fn step(&mut self, h: &mut Handle, i: usize, by: i32) {
        let Some(&old) = self.steps.get(i).filter(|_| i < 4) else {
            return;
        };
        if (0..=10).contains(&(old + by)) {
            h.sound(UiSound::Horizontal);
        }
        self.steps[i] = (old + by).clamp(0, 10);
        if i >= 2 {
            h.cx.career.changed = true;
            if let Some(p) = h.cx.career.profile_mut() {
                p.volumes[MENU_MUSIC_VOLUME] = volume(self.steps[i]);
            }
        }
    }

    /// 0x4a88a0.
    fn layout(&self, h: &mut Handle) {
        let over_race = in_race(h);
        let root = h.tree.root();
        if !over_race {
            h.tree.set_colour(root, rgba(255, 255, 255, 255));
        }
        let clear = h.tree[root].clear;
        set_scene(h, "GRAPHICS\\GAME\\BKGNDS\\FAIRLAN4.PSD", over_race);
        // unlike the other pages this one never takes it back, so it stays on after a visit over a race
        h.tree.set_clear(root, over_race || clear);
        let (value, scale) = if over_race {
            for &o in &self.rows {
                h.tree.set_font_colour(o, colours::LIGHT);
                h.tree.set_highlighted_font_colour(o, colours::LIGHT_FOCUS);
            }
            (colours::LIGHT_FOCUS, colours::LIGHT)
        } else {
            (colours::TEXT, colours::DISABLED)
        };
        for id in &ROWS[..4] {
            for (part, colour) in [("VALUE", value), ("BKGND", scale)] {
                let o = h.tree.get(&format!("{id}_SLIDER_BAR_{part}"));
                h.tree.set_colour(o, colour);
            }
        }
        if over_race {
            place_back(h, 0.627_573, 0.606_297, BACK_IN_RACE);
        } else {
            place_back(h, 0.70625, 0.685_417, colours::FOCUS);
        }
    }
}

impl Screen for Audio {
    fn file(&self) -> &'static str {
        "UI/AUDIO.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let t = &mut *h.tree;
        let root = t.root();
        t[root].activate_mode = MODE_SHOW_AND_HIDE;
        self.bar = Some(ValueBar::find(t));
        for (i, id) in ROWS.into_iter().enumerate() {
            let o = t.get(id);
            self.rows.push(o);
            row(t, o, i as i32 + 1);
            let value = if i < 4 { "_SLIDER_BAR" } else { "VALUE" };
            self.values.push(t.get(&format!("{id}{value}")));
        }
        self.shape(h);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4a7bc0
            Event::Show => {
                self.shape(h);
                let p = settings(h);
                let volumes = VOLUMES.map(|v| steps(p.volumes[v]));
                self.steps[..4].copy_from_slice(&volumes);
                self.steps[4] = p.audio_output;
                self.steps[5] = 0;
                for i in [4, 5] {
                    h.tree.set_drawable(self.rows[i], false);
                    h.tree.set_drawable(self.values[i], false);
                }
                self.set_focus(self.rows[self.last], h);
                h.show_standard(0x1af, false, true);
                self.layout(h);
                self.update(h);
                stay(h.tree, &self.bar().parts());
                h.ctl.handles_back = true;
            }
            // 0x51cfe0
            Event::Hide => {
                let racing = in_race(h);
                let v = settings(h).volumes;
                h.sounds.push(SoundEvent::ProfileVolumes {
                    racing,
                    race_music: v[2],
                    menu_music: v[3],
                    effects: v[4],
                    speech: v[5],
                });
            }
            // 0x4a7d80
            Event::Focus(o) => {
                self.last = h.tree[o].item as usize - 1;
                self.update(h);
                self.bar().slide(h, o);
            }
            Event::Direction(o, code) => {
                let i = h.tree[o].item as usize - 1;
                match code {
                    3 => self.step(h, i, 1),
                    2 => self.step(h, i, -1),
                    _ => {}
                }
                match i {
                    ENGINE => h.sounds.push(SoundEvent::EffectsVolume(volume(self.steps[i]))),
                    MENU_MUSIC => h.sounds.push(SoundEvent::MenuMusicVolume(volume(self.steps[i]))),
                    _ => {}
                }
                self.event(Event::Focus(o), h);
            }
            // 0x4a80d0
            Event::Activate(o) => {
                h.tree.release(o);
                h.ctl.accept_sound = Some(UiSound::Locked);
            }
            // 0x4a80f0
            Event::Back => {
                for (kind, i) in VALUES {
                    let real = volume(self.steps[i]);
                    h.put(Value {
                        real,
                        ..Value::number(kind, 0)
                    });
                }
                h.put_number(AUDIO_OUTPUT, self.steps[4]);
                h.put_number(SOUNDTRACK, self.steps[5]);
                h.done();
            }
            _ => {}
        }
    }
}
