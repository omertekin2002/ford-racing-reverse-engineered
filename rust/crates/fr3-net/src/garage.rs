//! What the network game asks of the content lists and the profile.

/// The cars and tracks, by their numbers in the databases.
pub trait Garage {
    /// 0x492c30: the car that a member gets first in a class, and its livery: the first one of the database that the profile has.
    fn first_car(&self, class: i32) -> Option<(i32, i32)>;
    /// 0x492ce0: the car is of this class, and the class may race on the track.
    fn fits(&self, car: i32, class: i32, track: i32) -> bool;
    /// The program's own random generator (0x59261c), 0..=0x7fff, which shuffles the starting grid.
    fn random(&mut self) -> u32;
    /// 0x4b3430: a menu page is just opening or closing; a race cannot begin now.
    fn menu_is_busy(&self) -> bool;
}
