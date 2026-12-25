//! The race HUD (`hud.md`). Task: hud. The queue of banners and digits is [`fr3_sim::world::overlay`].

use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::DrawList;
use fr3_sim::World;

/// Profile settings that the HUD reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudSettings {
    /// 1 km/h, 2 mph.
    pub units: i32,
    /// The map is shown.
    pub track_map: bool,
}

/// What the HUD keeps between frames: distance timer, stunt counters, sounds already played.
#[derive(Clone, Debug, Default)]
pub struct Hud {}

impl Hud {
    /// For a new race (0x52b660).
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws all views and the queue (0x52bcd0). `step` is the time of the ticks made since the last drawn frame, 0 for a
    /// frame between two ticks. The first draw of a queue step plays its sound.
    pub fn draw(
        &mut self,
        world: &World,
        settings: HudSettings,
        window: [u32; 2],
        step: f32,
        out: &mut DrawList,
        sounds: &mut Vec<SoundEvent>,
    ) {
        let _ = (world, settings, window, step, out, sounds);
        todo!("hud: 0x52bcd0")
    }

    /// Best drift, wheel spin and air of the race that beat the profile's (`save-profile.md` 5).
    pub fn take_bests(&mut self) -> Option<[f32; 3]> {
        todo!("hud: 0x52e950")
    }
}
