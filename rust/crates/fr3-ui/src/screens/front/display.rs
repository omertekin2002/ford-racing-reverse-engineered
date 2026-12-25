//! DISP.UI: speed units and track map (0x4b19c0 .. 0x4b25ed, `ui-front.md` 7.3).

use super::menus::{BACK_IN_RACE, place_back, set_scene};
use super::{ValueBar, in_race, move_y, row, settings, stay};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Event, Handle, Object, Screen, colours};
use fr3_api::sound::UiSound;

/// Rows by their number less one (0x591c28). The last two are for consoles.
const ROWS: [&str; 4] = ["SPEEDO", "TRACKMAP", "SCREEN", "POSSCREEN"];
const SPEEDO: usize = 0;
const TRACK_MAP: usize = 1;
const SCREEN: usize = 2;
/// The values in the order in which the page leaves them: kind and row.
const VALUES: [(i32, usize); 3] = [(0x3f, SCREEN), (0x42, SPEEDO), (0x43, TRACK_MAP)];

/// Module 0x32.
#[derive(Debug, Default)]
pub struct Display {
    bar: Option<ValueBar>,
    rows: Vec<Object>,
    /// Texts of the first three rows.
    texts: Vec<Object>,
    /// 0x8da374: 1 km/h, 2 mph; 1 with the map; 1 the normal screen.
    values: [i32; 3],
    /// 0x591c50.
    last: usize,
}

impl Display {
    fn bar(&self) -> ValueBar {
        self.bar.expect("the page is loaded")
    }

    /// 0x4b2150.
    fn update(&self, h: &mut Handle) {
        let bar = self.bar();
        let icons = h.tree.get("MENUBAR_ICONS");
        for (i, (&row, &text)) in self.rows.iter().zip(&self.texts).enumerate() {
            let v = self.values[i];
            let id = match i {
                SPEEDO if v == 2 => 0x2b5,
                SPEEDO => 0x2b0,
                TRACK_MAP if v == 0 => 0x2b8,
                TRACK_MAP => 0x2ba,
                _ if v == 1 => 0xfe,
                _ => 0xff,
            };
            let shown = h.tree.texts.get(id).to_owned();
            h.tree.set_text(text, shown);
            let focus = h.focus() == Some(row);
            if focus {
                h.tree.set_drawable(bar.left, true);
                h.tree.set_drawable(bar.right, true);
                h.tree.set_drawable(icons, false);
            }
            h.copy_look(text, row);
            if focus {
                bar.beside_text(h, text);
            }
        }
    }

    /// 0x4b2400.
    fn layout(&self, h: &mut Handle, over_race: bool) {
        set_scene(h, "GRAPHICS\\GAME\\BKGNDS\\350.PSD", over_race);
        if over_race {
            for &o in &self.rows {
                h.tree.set_font_colour(o, colours::LIGHT);
                h.tree.set_highlighted_font_colour(o, colours::LIGHT_FOCUS);
            }
            place_back(h, 0.364_518, 0.34585, BACK_IN_RACE);
        } else {
            place_back(h, 0.51666, 0.495_833, colours::FOCUS);
        }
    }
}

impl Screen for Display {
    fn file(&self) -> &'static str {
        "UI/DISP.UI"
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
            if i <= SCREEN {
                self.texts.push(t.get(&format!("{id}NUMBER")));
            }
            if i >= SCREEN {
                t.set_drawable(o, false);
            }
        }
        t.set_drawable(self.texts[SCREEN], false);
        move_y(t, "MOVINGWINDOW", 0.075);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4b1b70
            Event::Show => {
                let p = settings(h);
                // P: the plugin holds the screen mode at 1 (0x4a1e40)
                self.values = [p.units, p.track_map, 1];
                let over_race = in_race(h);
                let (units, text) = (self.rows[SPEEDO], self.texts[SPEEDO]);
                let colour = if over_race { colours::DISABLED } else { colours::TEXT };
                h.tree.set_font_colour(units, colour);
                h.tree.set_disabled(units, over_race);
                h.tree.set_drawable(units, !over_race);
                h.tree.set_drawable(text, !over_race);
                let focus = if over_race { TRACK_MAP } else { self.last };
                self.set_focus(self.rows[focus], h);
                h.show_standard(0x1b7, true, true);
                self.layout(h, over_race);
                self.update(h);
                stay(h.tree, &self.bar().parts());
                h.ctl.handles_back = true;
            }
            // 0x4b1dd0
            Event::Focus(o) => {
                self.last = h.tree[o].item as usize - 1;
                self.update(h);
                self.bar().slide(h, o);
            }
            Event::Direction(o, code) => {
                let i = h.tree[o].item as usize - 1;
                if matches!(code, 2 | 3) {
                    // two values each, so both directions do the same
                    self.values[i] = match (i, self.values[i]) {
                        (TRACK_MAP, v) => i32::from(v == 0),
                        (_, 2) => 1,
                        _ => 2,
                    };
                    h.sound(UiSound::Horizontal);
                }
                self.event(Event::Focus(o), h);
            }
            // 0x4b2390
            Event::Activate(o) => {
                h.tree.release(o);
                h.ctl.accept_sound = Some(UiSound::Locked);
            }
            // 0x4b23b0
            Event::Back => {
                for (kind, i) in VALUES {
                    h.put_number(kind, self.values[i]);
                }
                h.done();
            }
            _ => {}
        }
    }
}
