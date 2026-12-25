//! CALIB.UI: the ends of six axes (0x4a8bd0 .. 0x4a9627, `ui-front.md` 7.8).

use super::audio::steps;
use super::player;
use super::slider::Slider;
use crate::engine::message::RIGHT;
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Buttons, Callback, Event, Handle, Object, Screen, colours};
use fr3_api::sound::UiSound;
use fr3_input::calibration::{CALIBRATED, Travel};

/// A row of the page.
#[derive(Clone, Copy, Debug)]
struct Axis {
    /// Texts of the smallest and the largest value.
    ends: [Object; 2],
    slider: Slider,
}

/// Module 0x2d.
#[derive(Debug, Default)]
pub struct CalibrationPage {
    axes: Vec<Axis>,
    travel: [Travel; CALIBRATED],
    /// The ends that YES confirmed. The device gets them when the page is gone: it is drawn once more.
    confirmed: Option<[Travel; CALIBRATED]>,
}

impl Screen for CalibrationPage {
    fn file(&self) -> &'static str {
        "UI/CALIB.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        for i in 1..=CALIBRATED {
            let name = format!("AXIS{i}");
            let o = h.tree.get(&name);
            h.tree[o].item = i as i32;
            h.tree[o].on_activate = Callback::Screen;
            let ends = ["MINVAL", "MAXVAL"].map(|end| h.tree.get(&format!("{name}{end}")));
            for o in ends {
                h.tree.set_font_colour(o, colours::TEXT);
            }
            let slider = Slider::find(h, &name);
            slider.set(h, 5);
            self.axes.push(Axis { ends, slider });
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4a8d70
            Event::Show => {
                self.travel = Default::default();
                let player = player(h);
                h.cx.input.begin_calibration(player);
                h.show_standard(0x1b3, false, true);
                h.ctl.handles_back = true;
            }
            // 0x479a50, 0x479890
            Event::Hide => h.cx.input.end_calibration(self.confirmed.take().as_ref()),
            // 0x4a8eb0
            Event::Frame => {
                let career = &*h.cx.career;
                let places = h.cx.input.calibrate(career.profile(), &mut self.travel);
                for ((axis, travel), place) in self.axes.iter().zip(&self.travel).zip(places) {
                    for (o, v) in axis.ends.into_iter().zip([travel.min, travel.max]) {
                        h.tree.set_text(o, v.to_string());
                        h.tree.set_font_colour(o, colours::TEXT);
                    }
                    axis.slider.set(h, steps(place));
                }
            }
            Event::Draw(o) => Slider::draw(h, o),
            // 0x4a8ea0
            Event::Activate(_) => h.ctl.accept_sound = Some(UiSound::Locked),
            // 0x4a9020
            Event::Back => {
                let text = h.tree.texts.get(0x475).to_owned();
                h.open_message(&text, Buttons::Two, true);
            }
            // 0x4a9040
            Event::Message(button) => {
                self.close_message(h);
                if button != RIGHT {
                    self.confirmed = Some(self.travel);
                    h.done();
                }
            }
            _ => {}
        }
    }
}
