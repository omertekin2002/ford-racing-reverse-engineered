//! A driver profile (0x8d9960 + slot * 0x1dc, `save-profile.md` 1). Task: career-profile.

/// Settings and results of a driver. Offsets are those of the original's record.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// +000. Written to all three slots at once.
    pub autosave: bool,
    /// +004. Never set.
    pub cheat: bool,
    /// +005. Two-player catch-up.
    pub catch_up: bool,
    /// +006. Empty = the slot is free.
    pub name: String,
    /// +046. Name in the record tables.
    pub high_score_name: String,
    /// +088. 1 easy, 2 medium, 3 hard.
    pub level: i32,
    /// +08c. Index 1 challenge, 2 collection, 3 cup, 4 quick race or split screen: its help box was seen.
    pub help_seen: [i32; 5],
    /// +0a0. Best drift, m.
    pub best_drift: f32,
    /// +0a4. Best wheel spin, s.
    pub best_wheelspin: f32,
    /// +0a8. Best jump, m.
    pub best_air: f32,
    /// +0ac. By cup id: 0 none, else the best place.
    pub cup_results: Vec<i32>,
    /// +0b0. By car index: the hardest level won.
    pub challenge_results: Vec<i32>,
    /// +0bc.
    pub rating_points: i32,
    /// +0c0.
    pub rating: i32,
    /// +0c4.
    pub online_points: i32,
    /// +0c8. Network races ended first, second, third.
    pub online_places: [i32; 3],
    /// +0d4.
    pub driving_model: i32,
    /// +0d8.
    pub traction_control: i32,
    /// +0dc.
    pub abs: i32,
    /// +0e0.
    pub automatic: i32,
    /// +0e4.
    pub mirror: i32,
    /// +0e8.
    pub track_map: i32,
    /// +0ec. Per player: 1 bonnet, 2 high, 3 low.
    pub camera: [i32; 2],
    /// +0f4. 1 km/h, 2 mph.
    pub units: i32,
    /// +0f8. Per player: livery last chosen by car index. Not saved.
    pub liveries: [Vec<u8>; 2],
    /// +100.
    pub audio_output: i32,
    /// +104. 2 race music, 3 menu music, 4 engine and effects, 5 speech.
    pub volumes: [f32; 6],
    /// +11c.
    pub music_group: i32,
    /// +120.
    pub soundtrack: String,
    /// +160.
    pub combine_pedals: [i32; 2],
    /// +168.
    pub vibration: [i32; 2],
    /// +170.
    pub force_feedback: [i32; 2],
    /// +178.
    pub pressure_buttons: [i32; 2],
    /// +180.
    pub stick_dead_zone: [f32; 2],
    /// +188.
    pub stick_linearity: [f32; 2],
    /// +190.
    pub wheel_dead_zone: [f32; 2],
    /// +198.
    pub feedback_strength: [f32; 2],
    /// +1a0.
    pub wheel_linearity: [f32; 2],
    /// +1ac. 1 keyboard, 2 pad, 3 wheel.
    pub controller: [i32; 2],
    /// +1b4. 1, 2 keyboard presets, 4 other controllers, 6 user defined.
    pub mapping: [i32; 2],
    /// +1bc.
    pub device: [[u8; 16]; 2],
    /// User defined bindings (0x8d14f0 + slot * 10000), as the save file has them.
    pub bindings: [Vec<Binding>; 2],
}

/// One user defined binding, as saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Binding {
    /// Action number, `fr3_api::input::Action`.
    pub action: i32,
    /// 0 keyboard, 2 pad.
    pub device: i32,
    /// Control id: axis 0..=7, 8 POV, 9 button.
    pub control: i32,
    /// Key or button number.
    pub key: i32,
}
