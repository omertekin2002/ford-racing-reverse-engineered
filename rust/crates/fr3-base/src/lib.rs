//! What every part of the port shares.
//!
//! * [`num`]: the number model of the original. `fr3.exe` computes on the x87 stack with 53-bit precision and **round
//!   toward zero**, and every store to a 32-bit float truncates. [`num::Real`] is a value on that stack, `.s()` is the
//!   store.
//! * [`text`]: the inexact text-to-float parser of the .DAT files (0x42d430).
//! * [`rng`]: the random generators.
//! * [`vec`]: vectors and matrices, each function in the original's operation order.
//! * [`mem`]: memory images taken from the original and the [`original!`] macro that ties a struct's fields to their
//!   original offsets, so that any state can be loaded from the original and compared with it bit by bit.
#![deny(missing_docs)]

mod dd;
pub mod mem;
pub mod num;
pub mod rng;
pub mod text;
pub mod vec;

pub use num::{Real, r};
pub use vec::{Mat, Vec3, Vec4, vec3};
