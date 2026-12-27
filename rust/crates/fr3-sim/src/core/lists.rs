//! The ten lists of active bodies by tenth of the lap, and the list of inactive ones.

use super::body_mut;
use crate::world::{BodyId, World};
use fr3_base::r;

/// 0x501600: moves a body to the dead list or back, to the head of its list.
pub fn set_active(w: &mut World, body: BodyId, active: bool) {
    let own = w.slots[body.i()].list as usize;
    let flag = &mut body_mut(w, body).active;
    if (*flag != 0) == active {
        return;
    }
    *flag = u8::from(active);
    let (from, to) = if active {
        (&mut w.physics.dead, &mut w.physics.lists[own])
    } else {
        (&mut w.physics.lists[own], &mut w.physics.dead)
    };
    from.retain(|&b| b != body);
    to.insert(0, body);
}

/// 0x501520: the list of a lap fraction.
pub(super) fn list_index(lap_fraction: f32) -> i32 {
    (r(lap_fraction).abs() * 10.0f32).to_i32().clamp(0, 9)
}

/// 0x501580 for every body: a body that has entered another tenth goes to the head of that list.
///
/// The walk then goes on behind the body where it stands *now*: those that stood behind it in the old list wait for the next substep.
pub fn refile(w: &mut World) {
    let lists = &mut w.physics.lists;
    for i in 0..lists.len() {
        let mut at = (i, 0);
        while let Some(&body) = lists[at.0].get(at.1) {
            let slot = &mut w.slots[body.i()];
            let new = list_index(slot.list_lap_fraction);
            if new != slot.list {
                lists[at.0].remove(at.1);
                lists[new as usize].insert(0, body);
                slot.list = new;
                at = (new as usize, 0);
            }
            at.1 += 1;
        }
    }
}
