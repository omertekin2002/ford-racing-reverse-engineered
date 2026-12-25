//! The car model: pedals, engine, gearbox (`car-drivetrain.md` 2). Keeper: sim-drivetrain.

use fr3_base::original;

/// Bits of [`Model::input`].
pub mod input {
    /// Always set.
    pub const ALWAYS: u32 = 0x001;
    /// Steering left, recorded for replays only.
    pub const LEFT: u32 = 0x002;
    /// Steering right.
    pub const RIGHT: u32 = 0x004;
    /// Accelerator held.
    pub const ACCELERATE: u32 = 0x008;
    /// Brake held.
    pub const BRAKE: u32 = 0x010;
    /// Handbrake held.
    pub const HANDBRAKE: u32 = 0x020;
    /// Clutch open.
    pub const CLUTCH: u32 = 0x040;
    /// Gear up requested.
    pub const GEAR_UP: u32 = 0x080;
    /// Gear down requested.
    pub const GEAR_DOWN: u32 = 0x100;
    /// Boost newly pressed.
    pub const BOOST: u32 = 0x400;
    /// Boost still held.
    pub const BOOST_HELD: u32 = 0x800;
}

original! {
    /// MODEL, 0x160 bytes, reset by 0x50b8d0.
    pub struct Model: 0x160 {
        /// Bits of [`input`].
        0x004 input: u32,
        /// Pedals were exchanged for reverse in this tick.
        0x00c swapped: u8,
        0x00d quantised_throttle: u8,
        0x00e quantised_brake: u8,
        /// -1 reverse, 0 neutral, 1 ...
        0x011 gear: i8,
        /// Held on the grid: clutch forced open.
        0x012 hold: u8,
        0x013 quantised_steer: i8,
        /// Target of the accelerator control.
        0x014 accelerate_target: f32,
        0x018 brake_target: f32,
        /// Combined pedal axis, + accelerate.
        0x01c axis: f32,
        /// Ramped pedals.
        0x020 accelerate_ramp: f32,
        0x024 brake_ramp: f32,
        /// Pedals written by the AI, the network or an XInput pad.
        0x028 ai_throttle: f32,
        0x02c ai_brake: f32,
        /// Pedals in effect.
        0x030 throttle: f32,
        0x034 brake: f32,
        0x038 handbrake: f32,
        /// Clutch engagement, 0..=1.
        0x03c clutch: f32,
        0x040 raw_steer: f32,
        /// Steering input -1..=1, + = right.
        0x044 steer: f32,
        /// Super start: 0 none, 1 good, 2 over revs, 3 short revs, 4 super, 5 armed.
        0x050 super_start: i32,
        0x054 value_054: f32,
        0x058 turbo_speed: f32,
        0x05c pressure_step: f32,
        0x060 pressure: f32,
        0x064 unused_fuel: f32,
        0x068 fuel: f32,
        0x06c air: f32,
        /// Effective throttle.
        0x070 effective: f32,
        /// 2.0 while boost burns; -0.5 on some cars of RELAY.
        0x074 boost: f32,
        /// Two-player power adjustment (0x511fc0).
        0x078 catchup: f32,
        /// Super start acceleration, m/s2, and seconds left.
        0x07c super_start_power: f32,
        0x080 super_start_time: f32,
        0x084 last_rpm: f32,
        0x088 torque: f32,
        0x08c rpm: f32,
        0x090 crank: f32,
        /// Smoothed engine load -1..=1.
        0x094 sound_load: f32,
        0x098 load: f32,
        0x09c clutch_torque: f32,
        /// Gearbox input rpm.
        0x0a0 gearbox_rpm: f32,
        0x0a4 gearbox_load: f32,
        /// Torque to the driven axles.
        0x0a8 drive_torque: f32,
        0x0ac axle_rpm: f32,
        /// Total ratio of the last tick.
        0x0b0 ratio: f32,
        /// Seconds since the last gear change.
        0x0b4 gear_time: f32,
        0x0b8 value_0b8: f32,
        0x0bc brake_force: [f32; 4],
        /// Front wheel angle, rad.
        0x0cc steer_angle: f32,
        /// Summed rolling resistance of the driven wheels.
        0x0d0 roll: f32,
        0x0d4 drive: [f32; 4],
        /// Speed from the driven axle, m/s, signed.
        0x0e4 axle_speed: f32,
        /// Slipstream strength 0..=1.
        0x0e8 slipstream: f32,
        0x0fc running: u8,
        /// 1 counter-steer, 2 sliding, 4 traction control acted, 8 ABS acted.
        0x0fd flags: u8,
        /// Force feedback sum of a steering wheel (`input-controls.md` 7).
        0x100 force_feedback: f32,
        /// Number of the fader + 1 that blinks the overturned car, 0 = none (`collision.md` 11).
        0x104 reset_fader: i32 = |m, at| {
            let fader = m.ptr(at + 0x104)?;
            let slots: [u32; 15] = m.get(0x8e_17a0)?;
            Ok(slots.iter().position(|&s| s == fader && s != 0).map_or(0, |i| i as i32 + 1))
        },
        /// Drift counter of the HUD: running, best, last, timer (`hud.md` 7).
        0x10c drift: [f32; 4],
        0x11c wheelspin: [f32; 4],
        0x12c air_time: [f32; 4],
        0x150 multiplier_150: f32,
        /// Engine torque multiplier.
        0x154 power: f32,
        /// Running mean of `axle_speed` and its count.
        0x158 mean_speed: f32,
        0x15c mean_count: i32,
        ;
        /// Vibration effect by the surface under each front wheel, 0 none. The original keeps it per player (0x8d8c48).
        surface_rumble: [u8; 2] = [0; 2],
        /// The vibration of the rev limiter runs (0x8d8c60 of the player).
        limiter_rumble: bool = false,
        /// The wheel that runs the vibration of skidding (0x8d8c28 of the player).
        skid_rumble: [bool; 4] = [false; 4],
    }
}
