//! The state of the speed streaks (`effects.md` 10).

use crate::world::effects::Streak;
use fr3_base::rng::Lcg;
use fr3_base::{Real, r};

/// 0x44d850, at program start.
pub fn start(rng: &mut Lcg) -> [Streak; 42] {
    std::array::from_fn(|i| {
        let (a, b) = (rng.unit(), rng.unit());
        if i & 1 == 0 {
            Streak {
                rising: 0,
                scroll: (b * 0.25f32).s(),
                fade: (0.5f32 + a * 0.5f32).s(),
            }
        } else {
            Streak {
                rising: 1,
                scroll: (0.5f32 + b * 0.25f32).s(),
                fade: (a * 0.5f32).s(),
            }
        }
    })
}

/// 0x44d960 for all wedges, shown or not.
pub fn update(streaks: &mut [Streak; 42], dt: f32) {
    if dt <= 0.0 {
        return;
    }
    let dt = r(dt);
    let step = (dt * 3.0f32).s();
    for s in streaks {
        s.scroll = r((dt * 1.5f32 + s.scroll).s()).frac();
        if s.rising != 0 {
            s.fade = (r(s.fade) + step).s();
            if s.fade >= 1.0 {
                s.rising = 0;
                s.fade = (Real::ONE - r(s.fade).frac()).s();
            }
        } else {
            s.fade = (r(s.fade) - step).s();
            if s.fade <= 0.0 {
                s.fade = -r(s.fade).frac();
                s.rising = 1;
            }
        }
    }
}
