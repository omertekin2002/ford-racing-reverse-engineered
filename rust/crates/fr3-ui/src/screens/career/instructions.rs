//! The rules of a mode (`INSTR.UI`, 0x4b5c30 .. 0x4b67d0): before a challenge with its level and what it gives (module 0x17), and
//! from the pause menu over the race (0x34).

use super::model::set_of;
use super::{GREY, level_text, mode_picture};
use crate::engine::tree::{Object, rgba};
use crate::engine::{Event, Handle, Screen, colours};
use fr3_api::sound::UiSound;
use fr3_base::r;

/// The screen.
#[derive(Default)]
pub struct Instructions {
    /// 0x8da534: level shown, 1..=3.
    level: i32,
}

const CAR: &str = "CAR_SCENE_AREA";
const CAN: &str = "SPRAY_CAN_SCENE_AREA";
const TOKEN: &str = "TOKEN_SCENE_AREA";

impl Instructions {
    /// 0x4b5d40.
    fn show(&mut self, h: &mut Handle) {
        let flow = h.cx.flow;
        let mode = match (flow.flow, flow.single_type) {
            (1, _) => flow.race.mode,
            (2, 2) => h.challenge_race(flow.current.car).mode,
            _ => flow.current.mode,
        };
        let mode = h.cx.career.content.mode(mode).clone();
        self.level = h.level();
        let icon = h.tree.get("MODEICON");
        let picture = h.tree.assets.textures.index(&mode_picture(&mode.icon));
        h.tree.set_texture_index(icon, picture);
        let title = h.tree.get("MODETITLE");
        let rules = h.tree.get("INSTRUCTIONS");
        h.tree.set_text_id(title, mode.text);
        h.tree.set_text_id(rules, mode.description);

        let over_race = h.in_race();
        let root = h.tree.root();
        h.show_standard(mode.text, !over_race, true);
        let background = if over_race {
            0
        } else {
            h.tree.assets.textures.index("GRAPHICS\\GAME\\COMMON\\GRADB.PSD")
        };
        h.tree.set_texture_index(root, background);
        h.tree.set_clear(root, over_race);
        let [rules_colour, title_colour, back_colour] = if over_race {
            [colours::LIGHT_FOCUS, colours::LIGHT_FOCUS, GREY]
        } else {
            [colours::TEXT, rgba(0, 0, 0, 255), rgba(0, 0, 0, 255)]
        };
        h.tree.set_font_colour(rules, rules_colour);
        h.tree.set_font_colour(title, title_colour);
        h.show_ids(&["IN_GAME_DARK_STRIP"], over_race);
        h.show_ids(&["LEFTARROW", "RIGHTARROW"], !over_race);
        let [icon_y, text_y] = if over_race {
            [0.620_798, 0.602_048]
        } else {
            [0.852_08, 0.833_333]
        };
        let back = h.tree.get("BACK_ICON");
        h.tree.set_y(back, icon_y);
        let back = h.tree.get("BACK_TEXT");
        h.tree.set_y(back, text_y);
        h.tree.set_font_colour(back, back_colour);
        h.show_ids(&["RACE", "DIFF", "DIFFNUMBER"], !over_race);
        // over a race the focus is on a row that nobody sees
        let first = h.tree.get(if over_race { "RACE" } else { "DIFF" });
        self.set_focus(first, h);
        h.show_ids(&["MENUBAR", "TITLE"], !over_race);
        // 0x4b64d0
        if flow.flow == 2 && !over_race {
            Self::models(h);
        } else {
            h.show_ids(&[CAR, CAN, TOKEN], false);
        }
    }

    /// 0x4b6550: the car of the challenge, a can of paint if it has more than one livery, and the token.
    fn models(h: &mut Handle) {
        const PALE: u32 = rgba(200, 200, 200, 255);
        let number = h.cx.flow.current.car;
        let livery = h.livery(0, number);
        let car = h.cx.career.content.cars[number].clone();
        let liveries = car.liveries.len() > 1;

        let area = h.tree.get(CAR);
        h.tree.set_drawable(area, true);
        h.load_view(
            area,
            format!("3DDATA/CARS/{}", car.model.to_ascii_uppercase()),
            &car.model,
        );
        let v = h.view(area);
        v.livery = Some(livery);
        v.notify = true;
        v.rotation[0] = 128.498_64;
        v.camera = [if liveries { -0.3 } else { 2.5 }, 0.34, -12.240_185];
        v.camera_rotation = [1.0, 7.799_995, 0.0];

        if liveries {
            let area = h.tree.get(CAN);
            h.tree.set_drawable(area, true);
            // not one of the models of the menus: the shape is in the set that is always loaded (0x517340)
            h.show_view(area, "3DDATA/MISC", "paint_can");
            let v = h.view(area);
            v.rotation[0] = 182.501_94;
            v.camera = [3.499_997, 0.0, -9.910_131];
            v.camera_rotation[1] = 9.4;
            (v.ambient, v.light) = (PALE, PALE);
            v.reflection = false;
        }

        let area = h.tree.get(TOKEN);
        h.tree.set_drawable(area, true);
        h.load_view(area, set_of(&car.token), &car.token);
        let v = h.view(area);
        v.rotation = [155.900_31, 0.0, 180.0];
        v.camera = [if liveries { -9.700_127 } else { -7.610_079 }, 0.0, -27.250_528];
        v.camera_rotation[1] = 6.099_997;
        (v.ambient, v.light) = (PALE, PALE);
    }

    /// 0x4a6ea0.
    fn fade(h: &mut Handle, area: &str, opacity: Option<u8>) {
        let area = h.tree.get(area);
        let v = h.view(area);
        v.blended = opacity.is_some();
        v.opacity = opacity.unwrap_or(255);
    }

    /// 0x4b62a3 .. 0x4b6471: what the level gives stands there solid, the rest is faint.
    fn show_level(&self, h: &mut Handle, focus: Object) {
        let (can, token) = match self.level {
            1 => (Some(45), Some(35)),
            2 => (None, Some(35)),
            _ => (None, None),
        };
        Self::fade(h, CAN, can);
        Self::fade(h, TOKEN, token);
        if h.cx.career.content.cars[h.cx.flow.current.car].liveries.len() <= 1 {
            Self::fade(h, CAN, Some(0));
        }
        let value = h.tree.get("DIFFNUMBER");
        let row = h.tree.get("DIFF");
        let text = h.word(level_text(self.level));
        h.tree.set_text(value, text);
        h.copy_look(value, row);
        if focus == row {
            h.value_row(value, true, true, true);
        } else {
            h.bar_to(focus);
        }
    }

    /// 0x4a6c30 for all three.
    fn free_models(h: &mut Handle) {
        for id in [CAR, CAN, TOKEN] {
            let area = h.tree.get(id);
            h.attach_view(area);
        }
    }
}

impl Screen for Instructions {
    fn file(&self) -> &'static str {
        "UI/INSTR.UI"
    }

    /// 0x4b5c30.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        for id in ["RACE", "DIFF"] {
            let o = h.tree.get(id);
            h.hook_button(o);
        }
        let icon = h.tree.get("MODEICON");
        let y = h.tree.start_fraction(icon, 1);
        let root = h.tree.root();
        h.centre_on(icon, root);
        h.tree.set_y(icon, y);
        Self::free_models(h);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Hide => Self::free_models(h),
            Event::Focus(o) => self.show_level(h, o),
            // 0x4b6240
            Event::Direction(o, code) => {
                if h.tree.get("DIFF") == o && matches!(code, 2 | 3) {
                    self.level = match (code, self.level) {
                        (3, 3) => 1,
                        (3, n) => n + 1,
                        (_, 1) => 3,
                        (_, n) => n - 1,
                    };
                    h.sound(UiSound::Horizontal);
                }
                self.show_level(h, o);
            }
            // 0x4b61b0
            Event::Activate(o) => {
                let race = h.tree.get("RACE");
                if h.in_race() {
                    h.ctl.accept_sound = Some(UiSound::Locked);
                } else if o == race {
                    Self::free_models(h);
                    h.put_number(0x1c, self.level);
                    h.done();
                    h.speech(0xca);
                } else {
                    h.tree.release(o);
                    h.ctl.accept_sound = Some(UiSound::Vertical);
                    self.set_focus(race, h);
                }
            }
            // 0x4b6540
            Event::ViewDrawn(area) => {
                let yaw = &mut h.view(area).rotation[0];
                *yaw = (r(*yaw) + 0.05f32).s();
            }
            _ => {}
        }
    }
}
