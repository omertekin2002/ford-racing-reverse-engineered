//! Race positions (`track-progress.md` 7). Owner: sim-track.

use crate::world::car::finish;
use crate::world::{Car, CarId, World};

/// 0x4dd2c0: sorts the car list by lap fraction and writes the places.
pub fn update(w: &mut World) {
    let cars = &w.cars;
    let mut order = std::mem::take(&mut w.car_order);
    // the plain order of the positions around the lap is what AI and HUD walk
    bubble_sort(&mut order, |later, earlier| cars[later.i()].u > cars[earlier.i()].u);
    let mut places = order.clone();
    bubble_sort(&mut places, |later, earlier| {
        is_ahead(&cars[later.i()], &cars[earlier.i()])
    });
    w.car_order = order;
    for (i, car) in places.into_iter().enumerate() {
        w.cars[car.i()].place = i as u8 + 1;
    }
}

/// 0x4f9a20: `b`, which stands behind `a`, belongs in front of it.
fn is_ahead(b: &Car, a: &Car) -> bool {
    match (b.finish, a.finish) {
        (x, y) if x > y => true,
        (finish::FINISHED, finish::FINISHED) | (finish::OUT, finish::OUT) => b.place < a.place,
        (finish::RACING, finish::RACING) => b.progress > a.progress,
        _ => false,
    }
}

/// 0x4f9900: exchanges neighbours until a pass finds nothing. The order that [`is_ahead`] gives is not a total one, so another sort could end differently.
fn bubble_sort(list: &mut [CarId], swap: impl Fn(CarId, CarId) -> bool) {
    for _ in 1..list.len() {
        let mut changed = false;
        for i in 1..list.len() {
            if swap(list[i], list[i - 1]) {
                list.swap(i, i - 1);
                changed = true;
            }
        }
        if !changed {
            return;
        }
    }
}
