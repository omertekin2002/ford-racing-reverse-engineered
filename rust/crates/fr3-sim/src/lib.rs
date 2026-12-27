//! The simulation: everything that runs in the original's `game_tick` (0x49a6a0), bit for bit.
//!
//! [`World`] is the whole state, [`tick::game_tick`] one tick. The functions of the areas take `&mut World` and an index,
//! as the originals take an entity. Files and their owners: `docs/original/PORT.md`.
//!
//! | step of a tick | module |
//! |---|---|
//! | order, integrator, settling, creation | [`tick`], [`core`], [`create`], [`data`] |
//! | ground contact, tyres, suspension, aero, steering | [`tyres`] |
//! | pedals to wheels | [`drivetrain`] |
//! | walls, bodies, props, ground mesh | [`collision`], [`track::ground`] |
//! | line, progress, triggers, positions, ghost | [`track`] |
//! | AI | [`ai`] |
//! | rules, events, faders, session | [`modes`], [`session`], [`faders`] |
//! | cameras | [`camera`] |
//! | particles and other effects | [`effects`] |
//! | input handlers, HUD queue, two players, replay | [`controls`], [`overlay`], [`multiplayer`], [`replay`] |
//! | border | [`draw`], [`sound`] |

/// For the helpers that unit tests share with the tests in `tests/`.
#[cfg(test)]
extern crate self as fr3_sim;

pub mod ai;
pub mod camera;
pub mod collision;
pub mod controls;
pub mod core;
pub mod create;
pub mod data;
pub mod draw;
pub mod drivetrain;
pub mod effects;
pub mod faders;
pub mod modes;
pub mod multiplayer;
pub mod overlay;
pub mod replay;
pub mod session;
pub mod sound;
pub mod tick;
pub mod track;
pub mod tyres;
pub mod world;

pub use world::World;
