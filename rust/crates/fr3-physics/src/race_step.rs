//! The per-frame race-step pieces `FordRacing3App.stepRace` runs for every car (`engine/src/game/raceStep.ts`): the
//! AI's controls turned into physics inputs, its recovery timers, what it reads about the other cars, the car-to-car
//! collisions resolved once per pair, holding the grid, and OVERTAKE's recycles.

use fr3_formats::databases::{RacingLine, ResolvedCarConfig};

use crate::ai::{AiDriver, AiFrame, AiObstacle, CarTelemetry};
use crate::collision::resolve_car_collision;
use crate::js::{clamp, js_max};
use crate::jsmath::atan2;
use crate::race::{CarControl, OvertakeRecycle, RacePhase, TrackProgressSample};
use crate::sim::{DrivingInput, Vehicle};
use crate::track_spatial::{TrackProgress, TrackSpatial};

type Vec3 = [f64; 3];

/// `aiControlToDrivingInput`: the AI's output as `VehiclePhysics` inputs, honouring `driveDirection` without tripping
/// auto-reverse while braking.
pub fn ai_control_to_driving_input(control: &CarControl, gear: f64, speed_mps: f64) -> DrivingInput {
    if control.drive_direction < 0.0 {
        return DrivingInput {
            throttle: 0.0,
            brake: control.throttle,
            steer: control.steer,
            is_analog_steer: true,
            ..DrivingInput::default()
        };
    }
    if gear < 0.0 && control.throttle == 0.0 && control.brake > 0.0 {
        return DrivingInput {
            throttle: 0.25,
            brake: 0.0,
            steer: control.steer,
            handbrake: true,
            is_analog_steer: true,
            ..DrivingInput::default()
        };
    }
    let hold_stopped = gear >= 0.0 && speed_mps < 2.2 && control.brake > 0.1 && control.throttle == 0.0;
    DrivingInput {
        throttle: control.throttle,
        brake: control.brake,
        steer: control.steer,
        handbrake: control.handbrake || hold_stopped,
        boost: control.boost,
        is_analog_steer: true,
        ..DrivingInput::default()
    }
}

/// `resolveTrackDifficultyScales`: TRACKS.DAT's signed difficulty offsets as AI multipliers in [0.5, 1.5].
pub fn resolve_track_difficulty_scales(offsets: Option<[f64; 3]>) -> [f64; 3] {
    match offsets {
        None => [1.0, 1.0, 1.0],
        Some(o) => [
            clamp(1.0 + o[0], 0.5, 1.5),
            clamp(1.0 + o[1], 0.5, 1.5),
            clamp(1.0 + o[2], 0.5, 1.5),
        ],
    }
}

pub const AI_BLOCKED_IMPULSE_THRESHOLD: f64 = 50.0;
pub const AI_FLIPPED_UP_THRESHOLD: f64 = 0.25;
pub const AI_FLIPPED_RESET_SECONDS: f64 = 2.0;
/// AI pedal while held on the grid before GO.
pub const AI_GRID_HOLD_THROTTLE: f64 = 0.45;

/// `isAiCarBlocked`: pinned against a barrier or car, or stalled at low speed.
pub fn is_ai_car_blocked(last_impact_impulse: f64, speed_mps: f64, low_speed_contact_seconds: f64) -> bool {
    (last_impact_impulse > AI_BLOCKED_IMPULSE_THRESHOLD && speed_mps < 2.0)
        || (low_speed_contact_seconds >= 1.0 && speed_mps < 1.5)
}

/// `updateAiFlippedTimer`: the new timer, and whether the car has been overturned long enough to reset.
pub fn update_ai_flipped_timer(current_timer: f64, up_y: f64, dt: f64) -> (f64, bool) {
    if up_y < AI_FLIPPED_UP_THRESHOLD {
        let next = current_timer + js_max(0.0, dt);
        if next >= AI_FLIPPED_RESET_SECONDS {
            return (0.0, true);
        }
        return (next, false);
    }
    (0.0, false)
}

/// A racer as the race step sees it (`RaceStepRacer`): its body and the AI recovery timers kept per car.
#[derive(Clone, Debug)]
pub struct RaceStepRacer {
    pub physics: Vehicle,
    pub low_speed_timer: f64,
    pub flipped_timer: f64,
}

impl RaceStepRacer {
    pub fn new(physics: Vehicle) -> Self {
        RaceStepRacer {
            physics,
            low_speed_timer: 0.0,
            flipped_timer: 0.0,
        }
    }
}

/// A car's place on the racing line, with its speed (`RacerTrackSample`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RacerTrackSample {
    pub u: f64,
    pub lateral_offset: f64,
    pub speed: f64,
}

/// `lineLateralOffset`: `progress.lateral_offset` signed along the racing line's own lateral axis.
pub fn line_lateral_offset(line: &RacingLine, progress: &TrackProgress) -> f64 {
    // `line.points[segmentIndex]`, undefined for a NaN, fractional or out-of-range index.
    let index = progress.segment_index;
    let Some(point) = (index >= 0.0 && index.fract() == 0.0 && index < line.points.len() as f64)
        .then(|| &line.points[index as usize])
    else {
        return progress.lateral_offset;
    };
    let align = point.lateral[0] * progress.right[0] + point.lateral[2] * progress.right[2];
    if align < 0.0 {
        -progress.lateral_offset
    } else {
        progress.lateral_offset
    }
}

/// The line progress and lateral offset of a world position, as the app observes a car.
pub fn observe(spatial: &TrackSpatial, line: &RacingLine, position: Vec3) -> TrackProgressSample {
    let progress = spatial.query_progress(position[0], position[2], None);
    TrackProgressSample {
        u: progress.interpolant,
        lateral_offset: line_lateral_offset(line, &progress),
    }
}

/// `sampleRacers`: every racer's line progress, lateral offset and speed at the start of the frame.
pub fn sample_racers<'r>(
    spatial: &TrackSpatial,
    line: &RacingLine,
    racers: impl IntoIterator<Item = &'r RaceStepRacer>,
) -> Vec<RacerTrackSample> {
    racers
        .into_iter()
        .map(|r| {
            let state = &r.physics.state;
            let track = observe(spatial, line, state.position);
            RacerTrackSample {
                u: track.u,
                lateral_offset: track.lateral_offset,
                speed: state.speed_mps,
            }
        })
        .collect()
}

/// `aiObstaclesFor`: the other racers as obstacles for racer `self_index`.
pub fn ai_obstacles_for(samples: &[RacerTrackSample], self_index: usize) -> Vec<AiObstacle> {
    samples
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != self_index)
        .map(|(_, other)| AiObstacle {
            u: other.u,
            lateral_offset: other.lateral_offset,
            speed: Some(other.speed),
            half_width: None,
            half_length: None,
        })
        .collect()
}

/// `updateAiRecovery`: upright recovery and the low-speed contact timer of an AI car, run before its AI reads it.
/// Returns true when the car was flipped too long and has been put back on the track.
pub fn update_ai_recovery(
    racer: &mut RaceStepRacer,
    track: &TrackSpatial,
    dt: f64,
    phase: RacePhase,
    phase_elapsed: f64,
) -> bool {
    let (timer, should_reset) = update_ai_flipped_timer(racer.flipped_timer, racer.physics.state.up[1], dt);
    racer.flipped_timer = timer;
    if should_reset {
        racer.physics.reset_to_track(track);
        racer.low_speed_timer = 0.0;
    }
    let speed = racer.physics.state.speed_mps;
    if phase == RacePhase::Racing && phase_elapsed > 1.0 && speed < 1.5 {
        racer.low_speed_timer += dt;
    } else if speed >= 2.0 {
        racer.low_speed_timer = 0.0;
    }
    should_reset
}

/// `driveAiRacer`: one AI update for `racer`, from the frame's samples of every car. `player` is the player's index
/// in `samples` (if it is racing): every other car sees it as the player, which an OVERTAKE rival blocks.
pub fn drive_ai_racer(
    ai: &mut AiDriver<'_>,
    racer: &RaceStepRacer,
    dt: f64,
    samples: &[RacerTrackSample],
    self_index: usize,
    reference_gap: Option<f64>,
    player: Option<usize>,
) -> CarControl {
    let state = &racer.physics.state;
    let sample = samples[self_index];
    let obstacles = ai_obstacles_for(samples, self_index);
    let player = player
        .filter(|&p| p != self_index)
        .and_then(|p| samples.get(p))
        .map(|other| AiObstacle {
            u: other.u,
            lateral_offset: other.lateral_offset,
            speed: Some(other.speed),
            half_width: None,
            half_length: None,
        });
    ai.update(
        dt,
        &AiFrame {
            car: CarTelemetry {
                position: state.position,
                forward: state.forward,
                speed: state.speed_mps,
                grip: None,
                braking_deceleration: None,
                blocked: is_ai_car_blocked(state.last_impact_impulse, state.speed_mps, racer.low_speed_timer),
                velocity: Some(state.linear_velocity),
            },
            track: TrackProgressSample {
                u: sample.u,
                lateral_offset: sample.lateral_offset,
            },
            obstacles: &obstacles,
            reference_gap,
            boost_charges: Some(state.boost_charges),
            boost_active: state.boost_active,
            player,
        },
    )
}

/// `resolveRacerCollisions`: every pair of cars once, in order, after all of them stepped; `on_impact` sees each
/// pair's impulse.
pub fn resolve_racer_collisions(racers: &mut [&mut Vehicle], mut on_impact: impl FnMut(usize, usize, f64)) {
    for a in 0..racers.len() {
        for b in a + 1..racers.len() {
            let (left, right) = racers.split_at_mut(b);
            let impulse = resolve_car_collision(left[a], right[0]);
            on_impact(a, b, impulse);
        }
    }
}

/// `MPH_TO_MPS`.
const MPH_TO_MPS: f64 = 0.44704;

/// `overtakeTopSpeed`: the car's `CAR_APPROXIMATE_TOP_SPEED` in m/s, the fastest OVERTAKE recycles it at.
pub fn overtake_top_speed(config: &ResolvedCarConfig<'_>) -> Option<f64> {
    let mph = config.car.fields.car_approximate_top_speed.unwrap_or(0.0);
    if mph > 0.0 { Some(mph * MPH_TO_MPS) } else { None }
}

/// `applyOvertakeRecycle`: put a recycled rival where the race moved it, rolling, with its AI and timers afresh.
pub fn apply_overtake_recycle(
    racer: &mut RaceStepRacer,
    ai: Option<&mut AiDriver<'_>>,
    track: &TrackSpatial,
    recycle: &OvertakeRecycle,
) {
    let [x, y, z] = recycle.position;
    racer
        .physics
        .place_rolling(track, [x, y + 0.05, z], recycle.yaw, recycle.speed);
    if let Some(ai) = ai {
        ai.reset();
    }
    racer.low_speed_timer = 0.0;
    racer.flipped_timer = 0.0;
}

/// `gridHoldInput`: a car held on the grid before GO, revving against the brakes.
pub fn grid_hold_input(throttle: f64) -> DrivingInput {
    DrivingInput {
        throttle,
        brake: 1.0,
        handbrake: true,
        ..DrivingInput::default()
    }
}

/// `holdOnGrid`: back onto the grid slot after a held step, 5 cm up, so the car cannot creep before GO.
pub fn hold_on_grid(physics: &mut Vehicle, track: &TrackSpatial, position: Vec3, forward: Vec3) {
    physics.set_pose(
        track,
        [position[0], position[1] + 0.05, position[2]],
        atan2(forward[0], forward[2]),
    );
}
