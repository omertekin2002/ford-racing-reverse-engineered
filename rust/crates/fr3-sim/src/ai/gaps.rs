//! The free gaps between the cars ahead (`ai-driver.md` 6.1).

use super::{View, body_record, heading, lateral, length, level, road, steer};
use crate::track::line;
use crate::track::progress::distance_ahead;
use crate::world::car::control;
use crate::world::{CarId, World};
use fr3_base::num::{sgn, wrap01};
use fr3_base::{Real, r};

/// Entries of the list, one per car.
const CARS: usize = 6;
/// A car this far ahead or more is not seen, m.
const SIGHT: f32 = 500.0;

/// Another car: 0x24 bytes.
#[derive(Clone, Copy, Debug, Default)]
struct Other {
    car: Option<CarId>,
    /// Occupied part of the road, metres right of the centre. +0x04, +0x08.
    span: (f32, f32),
    /// Size across the road. +0x10.
    extent: f32,
    /// Seconds until it is reached. +0x14.
    time: f32,
    /// Metres between the bumpers. +0x18.
    distance: f32,
    /// Not in the way. +0x1c.
    dropped: bool,
    /// +0x20.
    beside: bool,
}

/// The list and the part of the road that may be used: 0x100 bytes on the stack of 0x4e9960.
struct Others {
    list: [Other; CARS],
    /// Left end. +0xf4.
    lo: f32,
    /// Right end. +0xf8.
    hi: f32,
}

/// 0x4e99e0: finds the target and the best gap. A gap that is wide enough counts by how far the car is from having all of itself inside.
pub(super) fn choose(w: &mut World, car: CarId, view: &mut View) {
    let edges = collect(w, car, view);
    let c = &w.cars[car.i()];
    let at = lateral(c).s();
    let extent = steer::extent(w, car);
    let mut best: Option<usize> = None;
    let mut least = f32::MAX;
    view.found = false;
    for (k, gap) in edges.as_chunks::<2>().0.iter().enumerate() {
        let [lo, hi] = *gap;
        let size = (r(hi) - lo).s();
        let middle = r(size) * 0.5f32 + lo;
        let size = size.abs();
        let away = (middle - at).abs();
        let mut far = away.s();
        if away > extent {
            far = (r(far) - (r(size) - extent)).s();
        }
        if size < extent || far >= least {
            continue;
        }
        let look = if view.target.is_some() {
            (r(c.speed).abs() * view.time).s().max(0.0)
        } else {
            steer::look_ahead(c.speed)
        };
        if look >= 1000.0 {
            view.found = true;
            continue;
        }
        least = far;
        best = Some(k);
        // as close to the centre of the road as the car fits
        view.gap_target = middle.s();
        if size > extent {
            let (near, wide) = if lo.abs() > hi.abs() { (hi, lo) } else { (lo, hi) };
            view.gap_target = (r(sgn(r(wide) - near)) * extent * 0.5f32 + near).s();
        }
    }
    view.found |= best.is_some();
    let k = best.unwrap_or(0);
    view.gap = (edges[2 * k], edges[2 * k + 1]);
    // the original counts edges, not gaps
    w.drivers[car.i()].gap = best.map_or(-1, |k| 2 * k as i32);
}

/// 0x4e9960: ends of the free gaps, two for each, from left to right.
fn collect(w: &World, car: CarId, view: &mut View) -> Vec<f32> {
    let mut others = list(w, car);
    spans(w, car, &mut others);
    reach(w, car, &mut others, view);
    predict(w, car, &mut others);
    sort(&mut others.list);
    build(&others)
}

/// 0x4e8f50: the cars in order from this one towards the leader and on from the last.
fn list(w: &World, car: CarId) -> Others {
    let full = road(w, car);
    let mut list = [Other {
        dropped: true,
        ..Other::default()
    }; CARS];
    let order = &w.car_order;
    let at = order.iter().position(|&c| c == car).expect("a car is in the order");
    for (k, entry) in list.iter_mut().enumerate().take(order.len()) {
        let other = order[(at + order.len() - 1 - k % order.len()) % order.len()];
        let out = matches!(
            w.cars[other.i()].control,
            control::AI_INACTIVE | control::PLAYER_INACTIVE
        );
        entry.car = Some(other);
        entry.dropped = out || other == car;
    }
    Others {
        list,
        lo: (-r(full) * 0.5f32).s(),
        hi: (r(full) * 0.5f32).s(),
    }
}

/// 0x4e90e0: where the cars are now. One beside this car closes its side of the road.
fn spans(w: &World, car: CarId, others: &mut Others) {
    let clearance = level(w).overtake_clearance;
    let own = body_record(w, car).dimensions.z;
    let at = lateral(&w.cars[car.i()]).s();
    let mut any = false;
    for o in &mut others.list {
        let Some(other) = o.car.filter(|_| !o.dropped) else {
            continue;
        };
        let touch = ((r(own) + length(w, other)) * 0.5f32).s();
        let mut distance = distance_ahead(w, car, other);
        let behind = r(w.line.length) - distance;
        if behind <= touch {
            distance = behind.s();
        }
        if distance >= SIGHT {
            o.dropped = true;
            continue;
        }
        o.distance = (r(distance) - touch).s();
        let his = lateral(&w.cars[other.i()]).s();
        o.extent = steer::extent(w, other);
        o.span = around(r(his), o.extent, clearance);
        let edge = (r(road(w, other)) * 0.5f32).s();
        let outside = if o.span.0 < 0.0 {
            o.span.1 < 0.0 && o.span.1 < -edge
        } else {
            o.span.0 > edge
        };
        if outside {
            o.dropped = true;
            continue;
        }
        if distance.abs() < touch {
            any = true;
            o.beside = true;
            if at > his {
                others.lo = others.lo.max(o.span.1);
            } else {
                others.hi = others.hi.min(o.span.0);
            }
        }
    }
    if any {
        for o in others.list.iter_mut().filter(|o| !o.dropped) {
            o.dropped = o.span.0 > others.hi || o.span.1 < others.lo;
        }
    }
}

/// A car of size `extent` at `at`, with the clearance on both sides.
fn around(at: Real, extent: f32, clearance: f32) -> (f32, f32) {
    let half = r(extent) * 0.5f32 + clearance;
    ((at - half).s(), (half + at).s())
}

/// 0x4e9360: how soon each car is reached. Those that matter limit the road to theirs; the first one is the target.
fn reach(w: &World, car: CarId, others: &mut Others, view: &mut View) {
    let (mut soonest, mut nearest) = (f32::MAX, f32::MAX);
    let mut target = None;
    // both belong to the last car that was not beside this one
    let (mut closing, mut closes) = (0.0f32, false);
    for o in &mut others.list {
        let Some(other) = o.car.filter(|_| !o.dropped) else {
            continue;
        };
        let mut time = 0.0;
        if !o.beside {
            (closing, closes) = closing_speed(w, car, other);
            time = if closes {
                time_to(w, car, other, closing)
            } else {
                f32::MAX
            };
            time = if time < 0.0 { 0.0 } else { time };
        }
        if o.distance.abs() >= 6.0 && !(closes && time < 20.0) {
            o.dropped = true;
            continue;
        }
        let edge = (r(road(w, other)) * 0.5f32).s();
        others.hi = others.hi.min(edge);
        others.lo = others.lo.max(-edge);
        if o.span.1 > others.hi && o.span.0 < others.hi {
            others.hi = o.span.0;
        }
        if o.span.0 < others.lo && o.span.1 > others.lo {
            others.lo = o.span.1;
        }
        o.time = time;
        if time < soonest {
            nearest = nearest.min(o.distance);
            soonest = time;
            view.closing = closing;
            target = Some((other, o.beside));
        }
    }
    if let Some((other, beside)) = target {
        view.target = Some(other);
        view.distance = nearest;
        view.time = soonest;
        view.beside |= beside;
    }
}

/// 0x4e8d10: speed of a car minus that of another, each along the road. True if it is above 0.
fn closing_speed(w: &World, car: CarId, other: CarId) -> (f32, bool) {
    let along = |c: CarId| r(w.cars[c.i()].speed) * sgn(heading(w, c));
    let closing = (along(car) - along(other)).s();
    (closing, closing > 0.0)
}

/// 0x4e8e20: seconds until the bumpers meet.
fn time_to(w: &World, car: CarId, other: CarId, closing: f32) -> f32 {
    let (u, mut his) = (w.cars[car.i()].u, w.cars[other.i()].u);
    if u > his {
        his = (r(his) + 1.0f32).s();
    }
    let touch = (r(length(w, car)) + length(w, other)) * 0.5f32;
    let distance = ((r(his) - u) * w.line.length - touch).s();
    (r(distance) / closing).s()
}

/// 0x4e9580: where the cars will be when they are reached. One that follows the racing line stays on it.
fn predict(w: &World, car: CarId, others: &mut Others) {
    let c = &w.cars[car.i()];
    if c.control == control::PLAYER_ACTIVE {
        return;
    }
    let clearance = level(w).overtake_clearance;
    for o in others.list.iter_mut().filter(|o| !o.dropped) {
        let Some(other) = o.car else { continue };
        let his = &w.cars[other.i()];
        let way = (r(c.speed) * o.time.clamp(0.0, 10.0)).s();
        let mut u = his.u;
        if way > 0.0 && way < 1000.0 {
            u = wrap01((r(way) * w.line.inverse_length * 0.5f32 + u).s());
        }
        let own = if his.behaviour == super::behaviour::RACING_LINE {
            0.0
        } else {
            his.line_distance
        };
        o.span = around(r(line::line_offset(&w.line, u)) + own, o.extent, clearance);
    }
}

/// 0x4e96d0: difference of two entries in whole centimetres.
fn compare(a: &Other, b: &Other) -> i32 {
    let key = |o: &Other| if o.dropped { 10000.0 } else { o.span.0 };
    ((r(key(a)) - key(b)) * 100.0f32).to_i32()
}

/// 0x534858, `qsort` of the C library, for up to 15 entries: a Shell sort with the gaps 3 and 1, the first of which only visits every third
/// entry. It decides the order of cars within a centimetre.
fn sort(list: &mut [Other; CARS]) {
    for gap in [3, 1] {
        for i in (gap..CARS).step_by(gap) {
            let mut j = i;
            while j > 0 && compare(&list[j - gap], &list[j]) > 0 {
                list.swap(j - gap, j);
                j -= gap;
            }
        }
    }
}

/// 0x4e9750: what the sorted cars leave free.
fn build(others: &Others) -> Vec<f32> {
    let Others { list, lo, hi } = others;
    let (lo, hi) = (*lo, *hi);
    if lo >= hi {
        return vec![-0.01, 0.01];
    }
    let count = list.iter().filter(|o| !o.dropped).count();
    if count == 0 {
        return vec![lo, hi];
    }
    let mut edges: Vec<f32> = Vec::with_capacity(2 * CARS + 2);
    let mut open = false;
    let mut i = 0;
    while i < count {
        let (from, to) = list[i].span;
        let mut covered = false;
        if !open {
            if edges.is_empty() {
                edges.push(lo);
                open = true;
                covered = from <= lo;
            } else {
                // the gap begins behind a car, if the next one leaves room
                let last = edges[edges.len() - 1];
                if to > last && to < hi && (i == count - 1 || list[i + 1].span.0 > to) {
                    edges.push(to);
                    open = true;
                }
                i += 1;
                continue;
            }
        }
        if !covered {
            open = false;
            if from > edges[edges.len() - 1] {
                // it ends at this car, which is looked at once more for the next one
                edges.push(from);
                continue;
            }
            edges.push(hi);
        }
        i += 1;
    }
    if open {
        edges.push(hi);
    }
    edges
}
