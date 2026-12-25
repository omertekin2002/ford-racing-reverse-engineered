//! Rows of a LIST_BOX (`ui-engine.md` 6.1). The engine does not scroll.

use super::tree::{Callback, Kind, Look, Object, Tree};
use fr3_api::ui2d::Argb;
use fr3_base::{Real, r};

impl Tree {
    /// 0x48d260: deletes all rows.
    pub fn list_clear(&mut self, list: Object) {
        for row in std::mem::take(&mut self[list].children) {
            self[row].parent = None;
            self.delete(row);
        }
    }

    /// 0x48d540: number of rows.
    pub fn list_len(&self, list: Object) -> usize {
        self[list].children.len()
    }

    /// 0x48d2e0: appends a row, an AREA without background. `font` below 0 is the list's (the original then measures the
    /// row with a font that does not exist; no caller does that).
    pub fn list_add(&mut self, list: Object, text: &str, item: i32, font: i32, colour: Argb) -> Object {
        let screen = self.screen;
        let n = &self[list];
        let font = if font < 0 {
            i32::from(n.fonts[Look::Normal as usize])
        } else {
            font
        };
        let height = n.looks[0].size[1];
        let y = (r(self.rows_height(list)) / height).s();
        let line = self.assets.fonts.line_height(font, screen);
        // the present height, measured again
        let h = (r(line) / self.present_size(list, 1)).s();
        let n = &self[list];
        let (from, row) = (n.clone(), self.create(Kind::Area, Some(list)));
        self.set_size(row, 1.0, h);
        self.set_position(row, 0.0, y);
        self.set_font(row, font);
        self.set_font_colour(row, colour);
        self.set_highlighted_font(row, i32::from(from.fonts[Look::Highlighted as usize]));
        self.set_text(row, text);
        self.set_justify(row, from.justify);
        let high = self.highlighted_font_colour(list);
        self.set_highlighted_font_colour(row, high);
        let n = &mut self[row];
        n.justify_offset = from.justify_offset;
        (n.item, n.user) = (item, -1);
        n.on_activate = Callback::ListRow;
        n.tab_stop = from.tab_stop;
        n.activate_mode = from.activate_mode;
        n.event_mode = from.event_mode;
        n.clear = true;
        n.wrap = from.wrap;
        self.update(row);
        if from.wrap {
            let width = self[list].looks[0].size[0];
            let width = (r(width) - r(from.justify_offset[0]) * width * 2.0).s();
            let lines = self.assets.fonts.line_count(font, text, width, screen).max(1);
            let full = Real::int(lines) * line / self[list].looks[0].size[1];
            self.resize(row, 1, full.s());
        }
        row
    }

    /// 0x48d0f0: lower edge of the lowest row plus the gap, pixels from the top of the list.
    pub fn rows_height(&self, list: Object) -> f32 {
        let n = &self[list];
        let boxes = n
            .children
            .iter()
            .map(|&row| (self[row].looks[0].position[1], self[row].looks[0].size[1]));
        let Some((y, h)) = boxes.reduce(|a, b| if b.0 > a.0 { b } else { a }) else {
            return 0.0;
        };
        let end = (r(h) + y + n.row_gap).s();
        (r(end) - n.looks[0].position[1]).s()
    }
}
