//! DRIVING_SKILLS (`modes-special.md` 6). Owner: sim-modes-special.

use super::*;
use crate::overlay;
use crate::world::modes::Skills as State;
use crate::world::overlay::StepDone;
use crate::world::props::prop_flags;
use crate::world::{PropId, TriggerId};

/// Colour of the "+1", 0x8fc2cc.
const GREEN: u32 = 0xff06_ae06;
/// Time won by a gate, and by one that completes a combo, s.
const GATE: f32 = 1.0;
const COMBO: f32 = 3.0;
/// Combos: text and line of the announcer for 5, 10, 15 ... 55 gates in a row.
const COMBOS: [(u16, u16); 11] = [
    (0x325, 0x49),
    (0x31c, 0x41),
    (0x326, 0x42),
    (0x31d, 0x43),
    (0x327, 0x44),
    (0x31e, 0x45),
    (0x328, 0x46),
    (0x31f, 0x47),
    (0x329, 0x48),
    (0x320, 0x4a),
    (0x586, 0x4b),
];

/// The rules.
pub struct Skills;

impl Mode for Skills {
    /// 0x4f5af0 with 0x4f5e50.
    fn init(&self, w: &mut World) {
        let [k1, k2, k3, base, factor] = w.session.targets[..] else {
            panic!("DRIVING_SKILLS needs three factors, a time and a tuning value");
        };
        let gates = w.flow.race.gates;
        let time = r(base) * k1 - Real::int(gates) * k2 - Real::int(gates / 5) * k3;
        let limit = (r(factor) * time).s();
        w.modes.skills = State {
            next: [0, GREEN],
            gates,
            humans: w.flow.race.humans,
            clock: limit,
            limit,
            factors: [k1, k2, k3],
            player: car_of_player(w, 0),
            ..Field::zero()
        };
    }

    /// 0x4f5c60. The clock runs from the start line to the finish.
    fn tick(&self, w: &mut World) {
        let dt = w.clock.tick_dt;
        let s = &mut w.modes.skills;
        flying::update(&mut [&mut s.plus], &mut s.sprite_delay, dt);
        if s.player.is_some_and(|p| w.cars[p.i()].finish == finish::RACING) {
            s.clock = count_down(s.clock, dt, f32::MAX);
        }
        if s.clock == 0.0 {
            s.finished = 1;
            out_of_time(w);
        }
    }

    /// 0x4f5e10: the first car over the line ends it. The winner is player 1, whoever crossed.
    fn lap(&self, w: &mut World, _car: CarId) {
        let s = &mut w.modes.skills;
        s.winner = s.player;
        s.finished = 1;
        end(w);
    }

    /// 0x4f5d10: a car passes a gate. The cones count as hit when any human has ever touched them.
    fn trigger(&self, w: &mut World, car: CarId, trigger: TriggerId) {
        let s = &mut w.modes.skills;
        if s.player.is_none_or(|p| w.cars[p.i()].finish != finish::RACING) {
            return;
        }
        let gate = &w.triggers[trigger.i()];
        let touched = |cone: &PropId| w.props[cone.i()].flags & prop_flags::TOUCHED != 0;
        let c = &w.cars[car.i()];
        let lateral = (r(c.line_distance) + c.line_offset).s();
        if gate.cones.iter().flatten().any(touched) {
            s.streak = 0;
            s.hits += 1;
            play(w, UiSound::Negative);
        } else if (r(lateral) - gate.offset).abs() < gate.radius {
            s.streak += 1;
            s.passed += 1;
            reward(w);
            play(w, UiSound::Positive);
        } else {
            s.streak = 0;
            s.missed += 1;
            play(w, UiSound::Negative);
        }
    }

    /// 0x4f5e40, 0x4f6190.
    fn result(&self, w: &mut World) {
        let s = w.modes.skills.clone();
        set_winner(w, s.winner, s.humans);
        let results = &mut w.flow.results;
        results.finished[0] = s.finished;
        results.time_left = s.clock;
        results.gates_hit = s.hits;
        results.gates_missed = s.missed;
        results.gates_passed = s.passed;
        results.combos = s.combos;
    }
}

/// 0x4f5ec0: time for a clean gate.
fn reward(w: &mut World) {
    let s = &mut w.modes.skills;
    let combo = (s.streak % 5 == 0).then(|| COMBOS.get(s.streak as usize / 5 - 1));
    let won = if let Some(&(text, line)) = combo.flatten() {
        s.combos += 1;
        overlay::bonus(w, vec![Word::Id(text)], StepDone::CleanSection);
        say(w, line);
        COMBO
    } else {
        flying::launch(&mut s.plus, &mut s.next[0], &mut s.sprite_delay);
        GATE
    };
    let clock = &mut w.modes.skills.clock;
    *clock = (r(*clock) + won).s();
}
