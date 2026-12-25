//! The random generators. Which generator a piece of code draws from, and in what order, is part of the original's
//! behaviour: opponents, liveries and TV cameras depend on the game generator (`race-flow.md` 11).

use crate::mem::{Diff, Error, Field, Loader, Original};
use crate::num::Real;

/// The C library's generator: `x = x * 0x41C64E6D + 0x3039`, value bits 16..30.
///
/// The original keeps four: game (0x592620, seed 1 at program start, never again), app (0x59261c), engine (0x58f3d4)
/// and the one of the blur table (0x58fcc0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lcg(pub u32);

impl Lcg {
    /// The next number, 0..=0x7fff.
    #[inline]
    pub fn draw(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        (self.0 >> 16) & 0x7fff
    }

    /// The next number times 3.05185094e-05 (1 / 32767): 0..=1, not stored yet.
    #[inline]
    pub fn unit(&mut self) -> Real {
        Real::int(self.draw() as i32) * f32::from_bits(0x3800_0100)
    }
}

/// The 16-bit generator of particles and wheel effects (0x899220).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lcg16(pub u32);

impl Lcg16 {
    /// The next number, 0..=0xffff.
    #[inline]
    pub fn draw(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(0x0019_6611).wrapping_add(0x3c6e_f35f) & 0xffff;
        self.0
    }

    /// The next number / 65536: 0..<1.
    #[inline]
    pub fn unit(&mut self) -> Real {
        Real::int(self.draw() as i32) * (1.0f32 / 65536.0)
    }
}

macro_rules! stored {
    ($($t:ident),*) => {$(
        impl Field for $t {
            fn zero() -> Self {
                Self(0)
            }
            fn diff(&self, other: &Self, d: &mut Diff) {
                self.0.diff(&other.0, d);
            }
        }
        impl Original for $t {
            const SIZE: u32 = 4;
            fn load(m: &Loader, at: u32) -> Result<Self, Error> {
                m.ptr(at).map(Self)
            }
        }
    )*};
}
stored!(Lcg, Lcg16);
