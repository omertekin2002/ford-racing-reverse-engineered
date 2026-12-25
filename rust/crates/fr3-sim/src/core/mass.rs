//! Mass, centre of gravity and inertia (`physics-core.md` 7).

use crate::world::{Body, BodyId, World};

use fr3_base::{Mat, Real, Vec3, r, vec3};

/// Kind of the mass element that the setup replaces.
const BALLAST: i32 = 1;

/// 0x500b60: mass, centre of gravity and inertia from the slot's mass list, about the model origin.
pub fn mass_properties(w: &mut World, body: BodyId) {
    let slot = &w.slots[body.i()];
    let material = slot.material.map(|m| w.db.materials[m.i()].mass_scaling_factor);
    let ballast = slot.setup.map(|s| {
        let s = &w.db.setups[s.i()];
        (s.ballast_position, s.ballast_mass)
    });
    let factor = slot.body_record.map(|b| w.db.bodies[b.i()].mass_factor);
    let body = w.bodies[body.i()].as_mut().expect("the slot has a body");
    let scale = vec3(body.scale.x, body.scale.y, body.scale.z);

    let mut inertia = Mat::ZERO;
    let (mut moment, mut mass) = (Vec3::ZERO, 0.0f32);
    for e in &slot.masses {
        let mut p = e.position.zip(scale, |a, b| (r(a) * b).s());
        let mut m = (r(e.mass) * body.scale.w).s();
        if let Some(f) = material {
            m = (r(m) * f).s();
        }
        if e.kind == BALLAST
            && let Some(own) = ballast
        {
            (p, m) = own;
        }
        if let Some(f) = factor {
            m = (r(m) * f).s();
        }
        let (xx, yy) = (r(p.x) * p.x, r(p.y) * p.y);
        let (sy, sz) = (yy.s(), (r(p.z) * p.z).s());
        let product = |a: f32, b: f32| (r(a) * b * -m).s();
        let (xy, xz, yz) = (product(p.x, p.y), product(p.x, p.z), product(p.y, p.z));
        let add = |v: &mut f32, x: Real| *v = (x + *v).s();
        add(&mut inertia.right.x, (yy + sz) * m);
        add(&mut inertia.up.y, (xx + sz) * m);
        add(&mut inertia.forward.z, (xx + sy) * m);
        add(&mut inertia.right.y, r(xy));
        add(&mut inertia.right.z, r(xz));
        add(&mut inertia.up.z, r(yz));
        moment = moment.plus_scaled(p, r(m));
        mass = (r(mass) + m).s();
    }
    inertia.up.x = inertia.right.y;
    inertia.forward.x = inertia.right.z;
    inertia.forward.y = inertia.up.z;

    let inverse = 1.0 / r(mass);
    body.mass = mass;
    body.inverse_mass = inverse.s();
    // the first component uses the quotient before it is stored
    body.cg = vec3(
        (inverse * moment.x).s(),
        (r(body.inverse_mass) * moment.y).s(),
        (r(body.inverse_mass) * moment.z).s(),
    );
    body.state.inertia = inertia;
    body.state.inverse_inertia = inertia.inverse3();
    body.cg_world = body.state.attitude[0].rotate(body.cg);
    for s in 0..body.stages() {
        body.update_spin(s);
    }
}

impl Body {
    /// Number of integrator stages.
    pub(super) fn stages(&self) -> usize {
        if self.kind == super::kind::CAR {
            crate::world::body::STAGES
        } else {
            1
        }
    }
}
