//! What `VehiclePhysics`'s constructor derives from a car, ported from `engine/src/physics/vehiclePhysics.ts`: the
//! inertia matrices, gear map, engine limits, drive split, collision spheres, wheel setups, ground probes, automatic
//! upshift points and the calibrated drag coefficient, with the steady-state powertrain and road-resistance helpers the
//! calibration runs on.
//!
//! [`VehicleSetup::new`] keeps no reference to the records it reads: it copies the few it needs at run time (the
//! engine, both tyres and a handful of fields), so a simulation can own it. Every value has the same bits as
//! TypeScript's, in TypeScript's order of operations (the oracle test `tests/setup_oracle.rs` checks every installed
//! car and fuzzed variants of them).
//!
//! Like the TypeScript constructor, this loops forever on an infinite `MAX_RPM` (the upshift search steps 25 rpm at a
//! time toward it); no authored engine has one.

use std::f64::consts::PI;

use fr3_formats::databases::{CollisionSphere, EngineRecord, ResolvedCarConfig, TyreRecord};
use fr3_formats::text::to_upper_case;

use crate::js::{clamp, js_max, js_min};
use crate::vehicle::{
    GRAVITY, MassProperties, compute_mass_properties, engine_torque_at_rpm, tyre_capacity, wheel_rolling_resistance,
};

/// Revolutions per minute to radians per second (`rpmToRadians`).
pub const RPM_TO_RADIANS: f64 = 2.0 * PI / 60.0;
/// Share of the weaker driven wheel's peak traction the traction aid lets the axle use (`tractionReserve`).
pub const TRACTION_RESERVE: f64 = 0.85;
/// Surface DRAG of the nominal tarmac used to calibrate top speed (`nominalSurfaceDrag`).
pub const NOMINAL_SURFACE_DRAG: f64 = 0.001;
/// Upper bound for automatic upshifts, below the 0.97 × MAX_RPM fuel-cut redline (`upshiftRpmLimit`).
pub const UPSHIFT_RPM_LIMIT: f64 = 0.94;
/// Miles per hour to metres per second (`mphToMps`).
pub const MPH_TO_MPS: f64 = 0.44704;

/// JavaScript's `a || b` for numbers: `b` when `a` is ±0 or NaN.
fn or(a: f64, b: f64) -> f64 {
    if a == 0.0 || a.is_nan() { b } else { a }
}

/// The `VehiclePhysicsOptions` the setup reads. `None` is an omitted option.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleOptions {
    /// The automatic gearbox (default on).
    pub automatic: Option<bool>,
    /// The power scalar while boost is active (default 1, negative as 0).
    pub boost_torque_multiplier: Option<f64>,
    /// RACELINE's AI power boost (default 1; non-finite as 1, negative as 0).
    pub power_multiplier: Option<f64>,
    /// The traction-control aid (default on); it lowers the drive force the drag calibration counts on.
    pub traction_control: Option<bool>,
    /// The stability aid (default on).
    pub stability_control: Option<bool>,
}

/// Which tyre a wheel carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axle {
    Front,
    Rear,
}

/// One wheel's suspension and tyre setup (`WheelSetup`), wheels ordered front left, front right, rear left, rear
/// right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelSetup {
    pub axle: Axle,
    /// The suspension mount in body coordinates.
    pub mount: [f64; 3],
    /// `SUSPENSION_NATURAL_LENGTH` (default 0.45, at least 0.05).
    pub natural: f64,
    /// The tyre's `RADIUS` (default 0.32, at least 0.05).
    pub radius: f64,
    /// `SUSPENSION_MOE` (default 35,000, at least 1).
    pub spring: f64,
    /// The tyre's `MASS` (default 30, at least 1).
    pub mass: f64,
    /// The shortest suspension length.
    pub minimum: f64,
    /// The longest suspension length.
    pub maximum: f64,
    /// `SUSPENSION_DAMPING` (default 3,800, negative as 0).
    pub damper: f64,
    /// The peak of the longitudinal slip table's first row, clamped to 0.2..1 (1 without a table).
    pub peak_longitudinal: f64,
}

/// The authored gear ratios as TypeScript's `Map<number, number>`: insertion order, a later duplicate index replacing
/// the ratio in place, -0 stored as +0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gears(Vec<(f64, f64)>);

impl Gears {
    /// `map.get(index)`, with JavaScript's SameValueZero key comparison.
    pub fn get(&self, index: f64) -> Option<f64> {
        self.0
            .iter()
            .find(|(key, _)| *key == index || (key.is_nan() && index.is_nan()))
            .map(|&(_, ratio)| ratio)
    }

    /// `map.has(index)`.
    pub fn has(&self, index: f64) -> bool {
        self.get(index).is_some()
    }

    /// The entries in `Map` order.
    pub fn entries(&self) -> &[(f64, f64)] {
        &self.0
    }

    fn set(&mut self, index: f64, ratio: f64) {
        let index = if index == 0.0 { 0.0 } else { index };
        match self
            .0
            .iter_mut()
            .find(|(key, _)| *key == index || (key.is_nan() && index.is_nan()))
        {
            Some(entry) => entry.1 = ratio,
            None => self.0.push((index, ratio)),
        }
    }
}

/// `invert` from `engine/src/math/mat4.ts`: the inverse of a 4×4 column-major `Float32Array`, computed in doubles and
/// stored as floats, or `None` for a singular matrix (a zero or non-finite determinant).
pub fn invert_mat4(a: &[f32; 16]) -> Option<[f32; 16]> {
    let a = a.map(f64::from);
    let [
        a00,
        a01,
        a02,
        a03,
        a10,
        a11,
        a12,
        a13,
        a20,
        a21,
        a22,
        a23,
        a30,
        a31,
        a32,
        a33,
    ] = a;
    let b00 = a00 * a11 - a01 * a10;
    let b01 = a00 * a12 - a02 * a10;
    let b02 = a00 * a13 - a03 * a10;
    let b03 = a01 * a12 - a02 * a11;
    let b04 = a01 * a13 - a03 * a11;
    let b05 = a02 * a13 - a03 * a12;
    let b06 = a20 * a31 - a21 * a30;
    let b07 = a20 * a32 - a22 * a30;
    let b08 = a20 * a33 - a23 * a30;
    let b09 = a21 * a32 - a22 * a31;
    let b10 = a21 * a33 - a23 * a31;
    let b11 = a22 * a33 - a23 * a32;
    let det = b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06;
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    let scale = 1.0 / det;
    let out = [
        (a11 * b11 - a12 * b10 + a13 * b09) * scale,
        (a02 * b10 - a01 * b11 - a03 * b09) * scale,
        (a31 * b05 - a32 * b04 + a33 * b03) * scale,
        (a22 * b04 - a21 * b05 - a23 * b03) * scale,
        (a12 * b08 - a10 * b11 - a13 * b07) * scale,
        (a00 * b11 - a02 * b08 + a03 * b07) * scale,
        (a32 * b02 - a30 * b05 - a33 * b01) * scale,
        (a20 * b05 - a22 * b02 + a23 * b01) * scale,
        (a10 * b10 - a11 * b08 + a13 * b06) * scale,
        (a01 * b08 - a00 * b10 - a03 * b06) * scale,
        (a30 * b04 - a31 * b02 + a33 * b00) * scale,
        (a21 * b02 - a20 * b04 - a23 * b00) * scale,
        (a11 * b07 - a10 * b09 - a12 * b06) * scale,
        (a00 * b09 - a01 * b07 + a02 * b06) * scale,
        (a31 * b01 - a30 * b03 - a32 * b00) * scale,
        (a20 * b03 - a21 * b01 + a22 * b00) * scale,
    ];
    Some(out.map(|value| value as f32))
}

/// Everything `VehiclePhysics`'s constructor derives from a car before it places the car on the track.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleSetup {
    pub mass_properties: MassProperties,
    pub inverse_mass: f64,
    /// The inertia tensor as a column-major 4×4 `Float32Array`, its diagonal raised by a tenth of the mass when the
    /// tensor alone is singular.
    pub inertia: [f32; 16],
    /// Its inverse, `None` only if even the raised tensor is singular (TypeScript's `null`).
    pub inverse_inertia: Option<[f32; 16]>,
    pub gears: Gears,
    /// The highest gear index (at least 1).
    pub gear_count: f64,
    /// `|ratio of gear 0|`, or 1 when that is missing, 0 or NaN.
    pub final_drive: f64,
    /// `MAX_RPM` (default 7,000, at least 100).
    pub max_rpm: f64,
    /// The fuel-cut redline, 0.97 × `max_rpm`.
    pub redline_rpm: f64,
    /// `TICKOVER_RPM` (default 1,000) within 100..`max_rpm`.
    pub idle_rpm: f64,
    /// The engine's peak-power rpm (else `max_rpm - 1500`) within `idle_rpm..max_rpm`.
    pub derived_rpm: f64,
    /// `FLYWHEEL_MASS × FLYWHEEL_RADIUS` (defaults 8 and 0.16), at least 0.05.
    pub flywheel: f64,
    /// `CLUTCH_SPEED` (default 0.2), at least 0.01 s.
    pub shift_delay: f64,
    pub automatic: bool,
    pub boost_torque_multiplier: f64,
    pub power_multiplier: f64,
    /// Each wheel's share of the drive torque.
    pub drive_weights: [f64; 4],
    /// Whether the front and the rear axle are driven.
    pub driven_axles: [bool; 2],
    /// The body's collision spheres with a positive radius, or one sphere of half its width.
    pub collision_spheres: Vec<CollisionSphere>,
    pub wheels: [WheelSetup; 4],
    /// The ten body points probed against the ground: bumper corners, sills and the four wheel mounts.
    pub ground_probes: [[f64; 3]; 10],
    pub traction_control: bool,
    pub stability_control: bool,
    /// The driven wheels' mean radius (the rear wheel's with no driven wheel).
    pub driven_radius: f64,
    /// Automatic upshift rpm by forward gear: `upshift_rpm[gear - 1]` for gears 1 to `gear_count`.
    pub upshift_rpm: Vec<f64>,
    /// The aerodynamic drag coefficient on the `DIMENSIONS` frontal area, calibrated to the authored top speed.
    pub drag_coefficient: f64,
    /// The body's `DIMENSIONS` (default 2 × 1.5 × 4): width, height, length.
    pub dimensions: [f64; 3],
    engine: EngineRecord,
    tyres: [TyreRecord; 2],
    clutch_max_power: Option<f64>,
}

impl VehicleSetup {
    /// `VehiclePhysics`'s constructor up to its placement on the track.
    pub fn new(config: &ResolvedCarConfig<'_>, options: VehicleOptions) -> Self {
        let mass_properties = compute_mass_properties(&config.body, config.setup);
        let mass = mass_properties.mass;
        let mut inertia = [0.0f32; 16];
        inertia[15] = 1.0;
        for column in 0..3 {
            for row in 0..3 {
                inertia[column * 4 + row] = mass_properties.inertia_tensor[column * 3 + row] as f32;
            }
        }
        let mut inverse_inertia = invert_mat4(&inertia);
        if inverse_inertia.is_none() {
            // A degenerate point-mass layout needs positive inertia on every axis.
            for i in [0, 5, 10] {
                inertia[i] = (f64::from(inertia[i]) + mass * 0.1) as f32;
            }
            inverse_inertia = invert_mat4(&inertia);
        }

        let mut gears = Gears::default();
        for gear in &config.setup.gear_ratios {
            gears.set(gear.index, gear.ratio);
        }
        let gear_count = gears
            .entries()
            .iter()
            .fold(1.0, |count, &(index, _)| js_max(count, index));
        let final_drive = or(gears.get(0.0).unwrap_or(f64::NAN), 1.0).abs();
        let engine = &config.engine.fields;
        let max_rpm = js_max(100.0, engine.max_rpm.unwrap_or(7000.0));
        let idle_rpm = clamp(engine.tickover_rpm.unwrap_or(1000.0), 100.0, max_rpm);
        let derived_rpm = clamp(or(config.engine.peak_power_rpm, max_rpm - 1500.0), idle_rpm, max_rpm);
        let flywheel = js_max(
            0.05,
            engine.flywheel_mass.unwrap_or(8.0) * engine.flywheel_radius.unwrap_or(0.16),
        );
        let gearbox = &config.gearbox.fields;
        let shift_delay = js_max(0.01, gearbox.clutch_speed.unwrap_or(0.2));
        let boost_torque_multiplier = js_max(0.0, options.boost_torque_multiplier.unwrap_or(1.0));
        let power_multiplier = match options.power_multiplier {
            Some(multiplier) if multiplier.is_finite() => js_max(0.0, multiplier),
            _ => 1.0,
        };

        let drive = gearbox.drive_type.as_deref().map(to_upper_case);
        let drive = drive.as_deref();
        let all_wheels = matches!(drive, Some("4WD" | "AWD" | "ALL_WHEELS"));
        let front_wheels = matches!(drive, Some("FWD" | "FRONT_WHEELS"));
        let split = clamp(gearbox.drive_split.unwrap_or(0.5), 0.0, 1.0);
        let front = if front_wheels {
            1.0
        } else if all_wheels {
            split
        } else {
            0.0
        };
        let drive_weights = [front / 2.0, front / 2.0, (1.0 - front) / 2.0, (1.0 - front) / 2.0];
        let driven_axles = [front_wheels || all_wheels, !front_wheels];
        let dimensions = config.body.fields.dimensions.unwrap_or([2.0, 1.5, 4.0]);
        let [width, height, length] = dimensions;
        let mut collision_spheres: Vec<_> = config
            .body
            .collision_spheres
            .iter()
            .filter(|sphere| sphere.radius > 0.0)
            .cloned()
            .collect();
        if collision_spheres.is_empty() {
            collision_spheres.push(CollisionSphere {
                position: [0.0, height / 2.0, 0.0],
                radius: js_max(0.1, width / 2.0),
            });
        }

        let setup = &config.setup.fields;
        let lateral_centre = mass_properties.center_of_mass[0];
        let at = |pair: Option<[f64; 2]>, axle: usize| pair.map(|pair| pair[axle]);
        let wheels = [0, 1, 2, 3].map(|i: usize| {
            let axle = if i < 2 { 0 } else { 1 };
            let tyre = if axle == 0 { config.front_tyre } else { config.rear_tyre };
            let natural = js_max(0.05, at(setup.suspension_natural_length, axle).unwrap_or(0.45));
            let radius = js_max(0.05, tyre.fields.radius.unwrap_or(0.32));
            let half_track = or(at(setup.wheel_spacing, axle).unwrap_or(0.0).abs(), width * 0.42);
            let spring = js_max(1.0, at(setup.suspension_moe, axle).unwrap_or(35000.0));
            let static_compression = mass * GRAVITY * natural / (4.0 * spring);
            let clearance = at(setup.car_ground_clearance, axle).unwrap_or(0.0);
            let peak = tyre
                .longitudinal_slip
                .as_ref()
                .and_then(|rows| rows.first())
                .map_or(1.0, |row| {
                    row.iter().skip(1).fold(0.0, |peak, &value| js_max(peak, value))
                });
            WheelSetup {
                axle: if axle == 0 { Axle::Front } else { Axle::Rear },
                mount: [
                    lateral_centre + half_track * if i.is_multiple_of(2) { -1.0 } else { 1.0 },
                    natural + radius - static_compression - clearance,
                    length * if axle == 0 { 0.28 } else { -0.28 },
                ],
                natural,
                radius,
                spring,
                mass: js_max(1.0, tyre.fields.mass.unwrap_or(30.0)),
                minimum: clamp(
                    at(setup.suspension_min_extension, axle).unwrap_or(0.55 * natural).abs(),
                    0.02,
                    natural,
                ),
                maximum: js_max(
                    natural,
                    at(setup.suspension_max_extension, axle).unwrap_or(1.4 * natural).abs(),
                ),
                damper: js_max(0.0, at(setup.suspension_damping, axle).unwrap_or(3800.0)),
                peak_longitudinal: clamp(or(peak, 1.0), 0.2, 1.0),
            }
        });
        let [front_bumper, rear_bumper] = config.body.fields.bumper_height.unwrap_or([0.08, 0.08]);
        let mount = |i: usize| [wheels[i].mount[0], 0.1, wheels[i].mount[2]];
        let ground_probes = [
            [-width * 0.35, front_bumper, length * 0.43],
            [width * 0.35, front_bumper, length * 0.43],
            [-width * 0.35, rear_bumper, -length * 0.43],
            [width * 0.35, rear_bumper, -length * 0.43],
            [-width * 0.4, 0.08, 0.0],
            [width * 0.4, 0.08, 0.0],
            mount(0),
            mount(1),
            mount(2),
            mount(3),
        ];
        let driven: Vec<usize> = (0..4).filter(|&i| drive_weights[i] > 0.0).collect();
        let driven_radius = if driven.is_empty() {
            wheels[2].radius
        } else {
            driven.iter().fold(0.0, |sum, &i| sum + wheels[i].radius) / driven.len() as f64
        };

        let mut vehicle = VehicleSetup {
            mass_properties,
            inverse_mass: 1.0 / mass,
            inertia,
            inverse_inertia,
            gears,
            gear_count,
            final_drive,
            max_rpm,
            redline_rpm: 0.97 * max_rpm,
            idle_rpm,
            derived_rpm,
            flywheel,
            shift_delay,
            automatic: options.automatic.unwrap_or(true),
            boost_torque_multiplier,
            power_multiplier,
            drive_weights,
            driven_axles,
            collision_spheres,
            wheels,
            ground_probes,
            traction_control: options.traction_control.unwrap_or(true),
            stability_control: options.stability_control.unwrap_or(true),
            driven_radius,
            upshift_rpm: Vec::new(),
            drag_coefficient: 0.0,
            dimensions,
            engine: config.engine.clone(),
            tyres: [config.front_tyre.clone(), config.rear_tyre.clone()],
            clutch_max_power: gearbox.clutch_max_power,
        };
        // `for (let gear = 1; gear < gearCount; gear++)`, then the top gear at the limit. A non-integer gear count
        // (impossible from the parser, which reads integer indices) would leave TypeScript a sparse array.
        let mut gear = 1.0;
        while gear < gear_count {
            let rpm = vehicle.compute_upshift_rpm(gear);
            vehicle.upshift_rpm.push(rpm);
            gear += 1.0;
        }
        vehicle.upshift_rpm.push(UPSHIFT_RPM_LIMIT * max_rpm);
        vehicle.drag_coefficient = vehicle.calibrate_drag(
            js_max(0.32, config.body.fields.model_cd_factor.unwrap_or(0.0) * 0.1),
            config.car.fields.car_approximate_top_speed.unwrap_or(0.0) * MPH_TO_MPS,
            config.body.fields.model_downforce_factor.unwrap_or(0.0),
        );
        vehicle
    }

    /// The tyre a wheel carries.
    pub fn tyre(&self, wheel: &WheelSetup) -> &TyreRecord {
        &self.tyres[wheel.axle as usize]
    }

    /// The engine record the torque comes from.
    pub fn engine(&self) -> &EngineRecord {
        &self.engine
    }

    /// The lowest selectable gear: -1 with a reverse gear, else neutral (`shift`'s lower bound).
    pub fn lowest_gear(&self) -> f64 {
        if self.gears.has(-1.0) { -1.0 } else { 0.0 }
    }

    /// The authored ratio times the final drive, divided by 1.4 while boost is active (`ratio`); 0 in neutral, 1 for a
    /// missing first gear and 0 for any other missing gear.
    pub fn ratio(&self, gear: f64, boost_active: bool) -> f64 {
        if gear == 0.0 {
            return 0.0;
        }
        self.authored(gear) * self.final_drive / if boost_active { 1.4 } else { 1.0 }
    }

    /// The authored ratio times the final drive, without the boost scaling (`rawRatio`).
    pub fn raw_ratio(&self, gear: f64) -> f64 {
        if gear == 0.0 {
            return 0.0;
        }
        self.authored(gear) * self.final_drive
    }

    fn authored(&self, gear: f64) -> f64 {
        self.gears.get(gear).unwrap_or(if gear == 1.0 { 1.0 } else { 0.0 })
    }

    /// Steady full-throttle engine torque, with forced induction at full boost pressure (`steadyTorque`).
    pub fn steady_torque(&self, rpm: f64) -> f64 {
        let engine = &self.engine.fields;
        let aspiration = engine.aspiration_type.as_deref().map(to_upper_case);
        let max_pressure = js_max(0.0, engine.max_turbo_pressure.unwrap_or(0.0));
        let pressure = match aspiration.as_deref() {
            Some("TURBO") => max_pressure,
            Some("SUPER_CHARGER") => max_pressure * rpm / js_max(100.0, engine.max_rpm.unwrap_or(7000.0)),
            _ => 0.0,
        };
        engine_torque_at_rpm(&self.engine, rpm) * (1.0 + 0.1 * engine.number_of_turbos.unwrap_or(0.0) * pressure)
    }

    /// Clutch-transferred drive torque at full throttle, the engine keeping a tenth (`steadyTransfer`).
    pub fn steady_transfer(&self, rpm: f64) -> f64 {
        js_max(
            0.0,
            js_min(
                self.steady_torque(rpm) / 1.1,
                self.clutch_max_power.unwrap_or(f64::INFINITY),
            ),
        )
    }

    /// Steady full-throttle tractive force in a gear at a road speed, or 0 above `rpm_limit` (`steadyWheelForce`).
    pub fn steady_wheel_force(&self, gear: f64, speed: f64, rpm_limit: f64) -> f64 {
        let ratio = self.raw_ratio(gear).abs();
        let rpm = js_max(0.0, speed) / self.driven_radius * ratio / RPM_TO_RADIANS;
        if ratio > 0.0 && rpm <= rpm_limit {
            self.steady_transfer(js_max(rpm, self.idle_rpm)) * ratio / self.driven_radius
        } else {
            0.0
        }
    }

    /// All four tyres' rolling resistance at a road speed on nominal tarmac, at static load (`rollingResistance`).
    pub fn rolling_resistance(&self, speed: f64) -> f64 {
        let load = self.mass_properties.mass * GRAVITY / 4.0;
        self.wheels.iter().fold(0.0, |sum, wheel| {
            sum + wheel_rolling_resistance(self.tyre(wheel), load, speed.abs() / wheel.radius, NOMINAL_SURFACE_DRAG)
        })
    }

    /// Flat-road drag plus rolling resistance at a road speed (`roadResistance`).
    pub fn road_resistance(&self, speed: f64) -> f64 {
        let [width, height, _] = self.dimensions;
        self.drag_coefficient * 0.6125 * width * height * speed * speed + self.rolling_resistance(speed)
    }

    /// The lowest rpm at which the next gear gives at least this gear's tractive force at the same road speed,
    /// searched in 25 rpm steps, bounded by 0.94 × `max_rpm` (`computeUpshiftRpm`).
    fn compute_upshift_rpm(&self, gear: f64) -> f64 {
        let limit = UPSHIFT_RPM_LIMIT * self.max_rpm;
        let current = self.raw_ratio(gear).abs();
        let next = self.raw_ratio(gear + 1.0).abs();
        // `!(…)` so that NaN ratios return the limit too.
        if !(current > 0.0 && next > 0.0 && next < current) {
            return limit;
        }
        let k = next / current;
        let mut rpm = js_max(self.idle_rpm * 1.5, self.derived_rpm * 0.6);
        while rpm < limit {
            if self.steady_transfer(rpm * k) * k >= self.steady_transfer(rpm) {
                return rpm;
            }
            rpm += 25.0;
        }
        limit
    }

    /// The drag coefficient whose flat-road terminal velocity is the authored top speed, or the top gear's rev limit
    /// when that is lower, given each driven axle's traction at static load plus downforce (`calibrateDrag`).
    fn calibrate_drag(&self, fallback: f64, rated: f64, downforce_factor: f64) -> f64 {
        let [width, height, _] = self.dimensions;
        let area = width * height;
        let top_ratio = self.raw_ratio(self.gear_count).abs();
        // NaN counts as not positive.
        if !(rated > 0.0 && top_ratio > 0.0 && area > 0.0) {
            return fallback;
        }
        let rpm_limit = 0.95 * self.max_rpm;
        let gear_limited = rpm_limit * RPM_TO_RADIANS / top_ratio * self.driven_radius;
        let target = js_min(rated, gear_limited);
        let mut engine_force = 0.0;
        let mut gear = 1.0;
        while gear <= self.gear_count {
            engine_force = js_max(engine_force, self.steady_wheel_force(gear, target, rpm_limit * 1.001));
            gear += 1.0;
        }
        let MassProperties {
            mass, center_of_mass, ..
        } = self.mass_properties;
        let (front_z, rear_z) = (self.wheels[0].mount[2], self.wheels[2].mount[2]);
        let front_share = clamp((center_of_mass[2] - rear_z) / (front_z - rear_z), 0.1, 0.9);
        let downforce = downforce_factor * 0.1 * 0.6125 * area * target * target;
        let mut force = 0.0;
        for axle in 0..2 {
            let share = self.drive_weights[axle * 2] * 2.0;
            if share <= 0.0 {
                continue;
            }
            let wheel = &self.wheels[axle * 2];
            let load =
                (mass * GRAVITY * if axle == 0 { front_share } else { 1.0 - front_share } + downforce / 2.0) / 2.0;
            let traction = 2.0
                * wheel.peak_longitudinal
                * tyre_capacity(self.tyre(wheel), wheel.mass, load, 0.95, true, 0.0).long_capacity
                * if self.traction_control { TRACTION_RESERVE } else { 1.0 };
            force += js_min(engine_force * share, traction);
        }
        let aero = force - self.rolling_resistance(target);
        if aero > 0.0 {
            clamp(aero / (0.6125 * area * target * target), 0.12, 4.0)
        } else {
            fallback
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gears_behave_like_a_javascript_map() {
        let mut gears = Gears::default();
        gears.set(-0.0, 3.5);
        gears.set(1.0, 2.0);
        gears.set(0.0, 4.0);
        gears.set(-1.0, -3.0);
        // -0 is stored as +0, and a repeated index replaces the ratio in place.
        assert_eq!(gears.entries(), &[(0.0, 4.0), (1.0, 2.0), (-1.0, -3.0)]);
        assert!(gears.entries()[0].0.is_sign_positive());
        assert_eq!(gears.get(-0.0), Some(4.0));
        assert!(gears.has(-1.0));
        assert_eq!(gears.get(2.0), None);
        assert_eq!(gears.get(f64::NAN), None);
    }

    #[test]
    fn invert_mat4_inverts_in_doubles_and_stores_floats() {
        let mut diagonal = [0.0f32; 16];
        diagonal[0] = 2.0;
        diagonal[5] = 4.0;
        diagonal[10] = 3.0;
        diagonal[15] = 1.0;
        let inverse = invert_mat4(&diagonal).unwrap();
        assert_eq!([inverse[0], inverse[5], inverse[15]], [0.5, 0.25, 1.0]);
        // 1/3 is rounded once, from the double, as a Float32Array stores it.
        assert_eq!(inverse[10], (1.0f64 / 3.0) as f32);
        // Singular and non-finite matrices have no inverse.
        let mut singular = diagonal;
        singular[5] = 0.0;
        assert_eq!(invert_mat4(&singular), None);
        let mut infinite = diagonal;
        infinite[0] = f32::INFINITY;
        assert_eq!(invert_mat4(&infinite), None);
    }

    #[test]
    fn javascript_or_treats_zeros_and_nan_as_false() {
        assert_eq!(or(0.0, 7.0), 7.0);
        assert_eq!(or(-0.0, 7.0), 7.0);
        assert_eq!(or(f64::NAN, 7.0), 7.0);
        assert_eq!(or(-2.0, 7.0), -2.0);
    }
}
