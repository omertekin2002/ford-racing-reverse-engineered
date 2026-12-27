//! GMOPT.UI: the settings of a new driver and the page GAME of the options (0x4b46e0 .. 0x4b5056, `ui-front.md` 4).

use super::{ValueBar, move_y, on, row, settings, stay};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Event, Handle, Look, Object, Screen, colours};
use crate::module::Module;
use fr3_api::sound::UiSound;

/// Values: autosave and automatic gearbox.
const AUTOSAVE: i32 = 0x21;
const AUTOMATIC: i32 = 0x1e;

/// A row and the object of its value.
#[derive(Clone, Copy, Debug)]
struct Row {
    label: Object,
    value: Object,
}

/// Modules 0xd and 0x33.
#[derive(Debug, Default)]
pub struct GameOptions {
    objects: Option<(ValueBar, [Row; 2])>,
    /// 0x8da494.
    autosave: bool,
    /// 0x8da4b4.
    automatic: bool,
}

impl GameOptions {
    fn objects(&self) -> (ValueBar, [Row; 2]) {
        self.objects.expect("the page is loaded")
    }

    /// 0x4b4ac0.
    fn texts(&self, h: &mut Handle) {
        let (bar, rows) = self.objects();
        let t = &mut *h.tree;
        t.set_disabled(rows[0].label, false);
        t.set_font_colour(rows[0].label, colours::TEXT);
        t.set_highlighted_font_colour(rows[0].label, colours::FOCUS);
        let save = if self.autosave { 0x2ba } else { 0x2b8 };
        let gears = if self.automatic { 0x113 } else { 0x114 };
        for (i, (row, text)) in rows.into_iter().zip([save, gears]).enumerate() {
            h.copy_look(row.value, row.label);
            let text = h.tree.texts.get(text).to_owned();
            if i == 0 {
                // the value of AUTOSAVE never takes the look of the focus
                h.tree.set_font_colour(row.value, colours::TEXT);
            }
            h.tree.set_text(row.value, text);
            if h.focus() == Some(row.label) {
                bar.beside_text(h, row.value);
            }
        }
    }

    /// 0x4b5020.
    fn leave(&self, h: &mut Handle) {
        h.put_number(AUTOSAVE, on(self.autosave));
        h.put_number(AUTOMATIC, on(self.automatic));
        h.done();
    }
}

impl Screen for GameOptions {
    fn file(&self) -> &'static str {
        "UI/GMOPT.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let t = &mut *h.tree;
        let root = t.root();
        t[root].activate_mode = MODE_SHOW_AND_HIDE;
        let rows = [("SAVE", 1), ("GEARS", 2)].map(|(id, item)| {
            let label = t.get(id);
            row(t, label, item);
            let value = t.get(&format!("{id}NUMBER"));
            Row { label, value }
        });
        self.objects = Some((ValueBar::find(t), rows));
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let (bar, rows) = self.objects();
        let new_driver = h.module == Module::DriverSettings;
        match event {
            // 0x4b4830
            Event::Show => {
                let prompt = h.tree.get("VERTICAL_BOTTOM_BAR");
                h.set_up_ring_of(prompt);
                let p = settings(h);
                (self.autosave, self.automatic) = (p.autosave != 0, p.automatic != 0);
                move_y(h.tree, "MOVINGWINDOW", -0.2);
                h.show_standard(if new_driver { 0x1a9 } else { 0x1b8 }, new_driver, true);
                let t = &mut *h.tree;
                t.set_drawable(prompt, new_driver);
                t.set_font_colour(rows[0].label, colours::TEXT);
                t.set_highlighted_font_colour(rows[0].label, colours::FOCUS);
                t.set_disabled(rows[0].value, false);
                t.set_look_font_colour(rows[0].value, Look::Normal, colours::TEXT);
                self.set_focus(rows[0].label, h);
                self.texts(h);
                h.ctl.handles_back = !new_driver;
                let icons = h.tree.get("MENUBAR_ICONS");
                h.tree.set_drawable(icons, false);
                stay(h.tree, &bar.parts());
            }
            // 0x4b4d30
            Event::Focus(o) => {
                self.texts(h);
                bar.slide(h, o);
                h.tree.set_drawable(bar.left, true);
                h.tree.set_drawable(bar.right, true);
            }
            Event::Direction(o, code) => {
                if matches!(code, 2 | 3) {
                    let value = if o == rows[0].label {
                        &mut self.autosave
                    } else {
                        &mut self.automatic
                    };
                    *value = !*value;
                    h.sound(UiSound::Horizontal);
                }
                self.event(Event::Focus(o), h);
            }
            // 0x4b4ff0
            Event::Activate(o) => {
                h.tree.release(o);
                if new_driver {
                    self.leave(h);
                } else {
                    h.ctl.accept_sound = Some(UiSound::Locked);
                }
            }
            Event::Back => self.leave(h),
            _ => {}
        }
    }
}
