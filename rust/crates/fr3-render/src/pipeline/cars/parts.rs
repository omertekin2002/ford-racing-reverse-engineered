//! Moving parts of a car model: hubs, wheels, suspension, lamps, exhaust flames, spoiler (0x4de410, 0x4dd9f0, 0x4dc1e0;
//! `render-cars.md` 3).

use fr3_api::draw::CarDraw;
use fr3_base::r;

use crate::pipeline::math::M4;
use crate::pipeline::model::{Children, ModelSet, Node, Shape};
use crate::pipeline::object::{NodeState, node_states};

/// Names of the wheels, FL FR RL RR (0x590ae4, 0x594af4, 0x594b04); behind `WHEEL_`, `HUB_` and `SUSPENSION_`.
const PLACES: [&str; 4] = ["FRONT_LEFT", "FRONT_RIGHT", "BACK_LEFT", "BACK_RIGHT"];

/// Direction and length of the suspension arms (0x4dc570).
const ARMS: [f32; 4] = [-0.5, 0.5, -1.0, 1.0];

/// A pair of nodes of which one is shown.
#[derive(Clone, Debug, Default)]
struct Pair {
    on: Vec<usize>,
    off: Vec<usize>,
}

impl Pair {
    fn show(&self, states: &mut [NodeState], on: bool) {
        self.on.iter().for_each(|&n| states[n].visible = on);
        self.off.iter().for_each(|&n| states[n].visible = !on);
    }
}

#[derive(Clone, Debug, Default)]
struct Wheel {
    node: usize,
    still: Option<usize>,
    moving: Option<usize>,
}

/// Measures of a car that place its drawn hubs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Axles {
    /// WHEEL_SPACING front, rear. 0: the hub stays where the model has it.
    pub spacing: [f32; 2],
    /// Radius of the tyres front, rear.
    pub radius: [f32; 2],
}

/// The nodes of a shape that the game moves, of all detail levels, by their place in [`NodeState`] lists.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    states: Vec<NodeState>,
    hubs: [Vec<usize>; 4],
    wheels: [Vec<Wheel>; 4],
    arms: [Vec<usize>; 4],
    supports: [Vec<usize>; 2],
    headlights: Pair,
    brake_lights: Pair,
    reverse_lights: Pair,
    /// Four pictures of the flame, both sides together.
    flames: [Vec<usize>; 4],
    spoilers: Vec<usize>,
}

/// Every node with one of its names, and the nodes below it: `(name, first, one past the last)`.
fn named(set: &ModelSet, shape: &Shape) -> Vec<(String, usize, usize)> {
    fn last(node: &Node) -> usize {
        node.children.last().map_or(node.index + 1, last)
    }
    fn walk(set: &ModelSet, pairs: &[[u32; 2]], nodes: &[Node], out: &mut Vec<(String, usize, usize)>) {
        for [name, child] in pairs {
            if let (Some(name), Some(node)) = (set.sub_objects.get(*name as usize), nodes.get(*child as usize)) {
                out.push((name.clone(), node.index, last(node)));
            }
        }
        for node in nodes {
            walk(set, &node.pairs, &node.children, out);
        }
    }
    let mut out = Vec::new();
    if let Children::Nodes(nodes) = &shape.children {
        walk(set, &shape.pairs, nodes, &mut out);
    }
    out.sort_by_key(|(_, first, _)| *first);
    out
}

impl Parts {
    /// Finds the parts by their names.
    pub fn new(set: &ModelSet, shape: &Shape) -> Self {
        let named = named(set, shape);
        let all = |name: &str| -> Vec<usize> {
            let nodes = named.iter().filter(|(n, ..)| n == name);
            nodes.map(|(_, first, _)| *first).collect()
        };
        let pair = |name: &str| Pair {
            on: all(&format!("{name}_ON")),
            off: all(&format!("{name}_OFF")),
        };
        let wheel = |place: &str| -> Vec<Wheel> {
            let name = format!("WHEEL_{place}");
            let wheels = named.iter().filter(|(n, ..)| *n == name);
            wheels
                .map(|(_, first, end)| {
                    let below = |name: &str| all(name).into_iter().find(|n| n > first && n < end);
                    Wheel {
                        node: *first,
                        still: below("WHEEL_STATIC"),
                        moving: below("WHEEL_MOVING"),
                    }
                })
                .collect()
        };
        Self {
            states: node_states(shape),
            hubs: PLACES.map(|p| all(&format!("HUB_{p}"))),
            wheels: PLACES.map(wheel),
            arms: PLACES.map(|p| all(&format!("SUSPENSION_{p}"))),
            supports: ["LEFT", "RIGHT"].map(|p| all(&format!("SUSPENSION_SUPPORT_{p}"))),
            headlights: pair("HEADLIGHTS"),
            brake_lights: pair("BRAKE_LIGHTS"),
            reverse_lights: pair("REVERSE_LIGHTS"),
            flames: [1, 2, 3, 4].map(|n| {
                let mut both = all(&format!("LEFT_EXHAUST_{n}"));
                both.extend(all(&format!("RIGHT_EXHAUST_{n}")));
                both
            }),
            spoilers: all("SPOILER"),
        }
    }

    /// A model in a menu: all lamps off, wheels stand still (0x4abad0, 0x4a6f90).
    pub fn still(&self) -> Vec<NodeState> {
        let mut states = self.states.clone();
        self.lamps(&mut states, [false; 3], 0);
        for wheel in self.wheels.iter().flatten() {
            states[wheel.node].brightness = 0.0;
            wheel.show(&mut states, false);
        }
        states
    }

    fn lamps(&self, states: &mut [NodeState], [head, brake, reverse]: [bool; 3], flame: u8) {
        self.headlights.show(states, head);
        self.brake_lights.show(states, brake);
        self.reverse_lights.show(states, reverse);
        for (i, nodes) in self.flames.iter().enumerate() {
            for &node in nodes {
                states[node].visible = usize::from(flame) == i + 1;
                // 0x4dcd10 sets flag 0x10: flames face the camera
                states[node].billboard = true;
            }
        }
    }

    /// The pose of a car in a race (0x4dc1e0), or of a ghost (0x4e1c00), whose hubs only steer.
    pub fn pose(&self, car: &CarDraw, axles: &Axles, headlights: bool) -> Vec<NodeState> {
        let mut states = self.states.clone();
        self.lamps(
            &mut states,
            [headlights, car.brake_lights, car.reverse_lights],
            car.exhaust_flame,
        );
        for (i, draw) in car.wheels.iter().enumerate() {
            let axle = i / 2;
            let radius = axles.radius[axle];
            let height = (r(draw.travel) + radius).s();
            // 0x4dc6e0
            for &hub in &self.hubs[i] {
                let hub = &mut states[hub];
                hub.angles[0] = draw.steer;
                if car.ghost {
                    continue;
                }
                hub.angles[2] = draw.camber;
                hub.position[1] = height;
                let spacing = axles.spacing[axle];
                if spacing != 0.0 {
                    hub.position[0] = if i % 2 == 0 { -spacing } else { spacing };
                }
            }
            // 0x4dc760, 0x4e1e50
            for wheel in &self.wheels[i] {
                let node = &mut states[wheel.node];
                node.angles[1] = draw.spin;
                node.angles[2] = 0.0;
                if !car.ghost {
                    node.position[0] = 0.0;
                    // The original scales the glow of the brake discs with a number that nothing ever sets.
                    node.brightness = 0.0;
                }
                wheel.show(&mut states, draw.moving);
            }
            if !car.ghost {
                self.pose_arms(&mut states, i, height, radius);
            }
        }
        for &spoiler in &self.spoilers {
            states[spoiler].angles[1] = car.spoiler;
        }
        states
    }

    /// 0x4dc570: the arms follow the hub; what holds the front ones does not turn with it.
    fn pose_arms(&self, states: &mut [NodeState], wheel: usize, height: f32, radius: f32) {
        let roll = ((r(height) - radius) / ARMS[wheel]).atan().s();
        for (i, &arm) in self.arms[wheel].iter().enumerate() {
            states[arm].angles[2] = roll;
            let support = self.supports.get(wheel).and_then(|s| s.get(i));
            if let (Some(&support), Some(&hub)) = (support, self.hubs[wheel].get(i)) {
                let [yaw, _, hub_roll] = states[hub].angles;
                let t = M4::from_angles(yaw, 0.0, -hub_roll, [0.0; 3]).transpose();
                let t = t.map(|row| row.map(r));
                states[support].angles = [
                    t[2][0].atan2(t[2][2]).s(),
                    (-t[2][1].asin()).s(),
                    (-(-t[0][1]).atan2(t[1][1])).s(),
                ];
            }
        }
    }
}

impl Wheel {
    fn show(&self, states: &mut [NodeState], moving: bool) {
        if let Some(node) = self.moving {
            states[node].visible = moving;
        }
        if let Some(node) = self.still {
            states[node].visible = !moving;
        }
    }
}
