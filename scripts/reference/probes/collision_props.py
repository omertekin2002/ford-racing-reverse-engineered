#!/usr/bin/env python3
"""Movable props: reference port of first contact (505a00/5060e0), corner choice (501b50), box points on the ground (5023d0) and the choice of the
body record (51e8a0), checked against the original on a snapshot of a track with props.
venv python collision_props.py SNAPSHOT [vectors.json]   (make one: navigate.py N race FLORB --snapshot DIR)"""

import sys
import os
import random
import math
import json
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collision_port as P
from collision_port import S

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

_s = importlib.util.spec_from_file_location(
    "physics_core_port", R + "/scripts/reference/probes/physics-core_port.py"
)
C = importlib.util.module_from_spec(_s)
_s.loader.exec_module(C)
A, B, M = C.A, C.B, C.M  # chopped f64 add, subtract, multiply
STATE = dict(
    pos=0x180,
    vel=0x190,
    accel=0x1A0,
    w=0x170,
    ang_mom=0x160,
    inv_i=0x100,
    force=0x150,
    torque=0x140,
)  # bodies that are not cars
FACES = [
    (0, 1, 4, 5),
    (0, 1, 2, 3),
    (2, 3, 6, 7),
    (4, 5, 6, 7),
    (0, 2, 4, 6),
    (1, 3, 5, 7),
]
OPPOSITE = [2, 3, 0, 1, 5, 4]  # 5949cc / 594954 / 5949b4


class Body(P.Body):
    pass


def body_record(
    box, records
):  # 51e8a0. box: min x, max x, min y, max y, min z, max z; records: [(name, (dx, dy, dz))] in memory order
    def q(x, y, z):
        return (S(C.D(x, z)), S(M(x, C.D(1.0, y))), S(M(z, C.D(1.0, y))))

    e = [S(B(box[i + 1], box[i])) for i in (0, 2, 4)]
    a = q(*e)
    best = P.FMAX
    r = None
    for name, d in records:
        v = [
            S(C.D(x, y) if x < y else C.D(y, x)) for x, y in zip(a, q(*d), strict=False)
        ]
        k = abs(
            B(1.0, S(abs(M(M(v[0], v[1]), v[2]))))
        )  # each ratio smaller / larger, so <= 1
        if k < best:
            best = S(k)
            s = [S(C.D(x, y)) for x, y in zip(e, d, strict=False)]
            r = name, s, S(M(A(A(s[0], s[1]), s[2]), P.f(1 / 3)))
    return r


def corner_select(
    b, pts, query
):  # 501b50, before each substep. pts: dicts off, ground, n, touch, use, probe
    n = sum(p["touch"] for p in pts)  # = +0x06, from the last substep
    for p in pts:
        p["use"] = 1
    if n:
        e = min(S(B(b.box_max[i], b.box_min[i])) for i in range(3))
        lim = S(M(e, 0.5))
        c = [0] * 6  # the SMALLEST extent of the box
        for i, p in enumerate(pts):
            if p["touch"] or (
                e > P.f(0.1) and S(B(A(p["off"][1], b.pos[1]), p["ground"][1])) < lim
            ):
                for k in range(6):
                    c[k] += i in FACES[k]
        k = next((k for k in range(6) if c[k] >= 3), None)
        if k is not None:
            for i in FACES[OPPOSITE[k]]:
                pts[i]["use"] = 0
    for p in pts:
        if p["use"]:
            p["ground"], p["n"] = query(p)


def box_points(b, pts, dt):  # 5023d0
    deep = P.FMAX
    di = 0
    hit = []
    for i, p in enumerate(pts):
        p["touch"] = 0
        if not p["use"]:
            continue
        d = S(
            C.dot(
                [
                    S(
                        B(
                            A(b.pos[k], p["off"][k])
                            if k == 0
                            else S(A(b.pos[k], p["off"][k])),
                            p["ground"][k],
                        )
                    )
                    for k in range(3)
                ],
                p["n"],
            )
        )
        if d < 0:
            hit.append(i)
            if d < deep:
                deep, di = d, i
    if hit:
        b.pos = [S(A(M(pts[di]["n"][k], -deep), b.pos[k])) for k in range(3)]
    for i in hit:
        p = pts[i]
        n = p["n"]
        arm = [S(B(p["off"][k], b.cg_world[k])) for k in range(3)]
        vn = S(
            C.dot(
                [S(A(x, y)) for x, y in zip(b.vel, C.cross(arm, b.w), strict=False)], n
            )
        )
        if vn <= 0:  # 503250
            k = S(C.dot(C.cross(C.rot(b.inv_i, C.cross(arm, n)), arm), n))
            j = C.D(S(M(-A(1.0, p["rest"]), vn)), A(b.inv_mass, k))
            J = [S(M(x, j)) for x in n]
            b.vel = [S(A(M(J[i], b.inv_mass), b.vel[i])) for i in range(3)]
            t = C.rotT(b.m, C.cross(J, arm))
            b.ang_mom = [S(A(x, y)) for x, y in zip(b.ang_mom, t, strict=False)]
            b.ang_vel = C.rot(b.inv_i, b.ang_mom)
            q = S(C.dot(b.accel, n))
            if q < 0:
                b.accel = [S(A(M(n[i], -q), b.accel[i])) for i in range(3)]
        v = [S(A(x, y)) for x, y in zip(b.vel, C.cross(arm, b.w), strict=False)]
        q = -C.dot(v, n)
        v = [S(A(M(n[i], q), v[i])) for i in range(3)]  # latched w, new V
        P.body_force(
            b,
            p["off"],
            [S(M(-p["mu"], x)) for x in v],
            S(M(M(S(C.D(1.0, dt)), 0.25), b.mass)),
        )
        p["touch"] = 1


def first_contact(
    car, prop, activate, dt
):  # 505a00 for one car and one resting prop. prop: pos, m, spheres (scaled), raw +x flag as in the file
    a = None
    hits = 0
    q = A(car.radius, prop.radius)
    d = [B(x, y) for x, y in zip(prop.pos, car.pos, strict=False)]
    if M(q, q) < sum(x * x for x in d):
        return a, 0
    if car.world_spheres is None:
        P.place_spheres(car)
    for s in prop.spheres:
        base = [
            S(A(x, y)) for x, y in zip(C.rot(prop.m, s[:3]), prop.pos, strict=False)
        ]
        for (c, rc), _cs, raw in zip(
            car.world_spheres, car.spheres, car.raw, strict=False
        ):
            p = base

            def mir(c=c, raw=raw):
                return [
                    S(A(M(M(M(-2.0, raw), car.sx), car.m[0][i]), c[i]))
                    for i in range(3)
                ]

            def test(p, c, rc=rc, s=s):
                nonlocal a, hits
                h = P.sphere_sphere(p, s[3], c, rc)
                if not h:
                    return
                hits += 1
                at, n, depth = h
                arm = [S(B(S(B(at[i], car.pos[i])), car.cg_world[i])) for i in range(3)]
                v = [
                    S(A(x, y))
                    for x, y in zip(car.vel, C.cross(arm, car.w), strict=False)
                ]
                if (
                    (abs(C.dot(v, n)) > 0.25 or depth > P.f(0.03))
                    and prop.moveable
                    and a is None
                ):
                    a = activate()
                rel = P.sub(at, prop.pos)
                P.separate(a, car, prop.pos, n, depth, rel)
                P.collide(a, car, prop.pos, n, rel, dt)

            test(p, c)
            if s[0] != 0:
                q = [S(A(M(M(s[0], -2.0), prop.m[0][i]), p[i])) for i in range(3)]
                test(q, c)
                p = [S(A(M(M(s[0], 2.0), prop.m[0][i]), q[i])) for i in range(3)]
            if s[0] != 0 and raw != 0:
                test(p, mir())
            if raw != 0:
                test(p, mir())  # the same pair again: [prop -x, car -x] is never tested
    return a, hits


def step(
    b, dt, g
):  # 4ff7d0 + clearing the accumulators (physics-core.md 6.1). b.inv_body: inverse inertia as built
    old = list(b.cg_world)
    P.body_force(b, old, [0.0, -1.0, 0.0], S(M(g, b.mass)))
    F, T = b.force, b.torque
    k = -M(b.drag, b.mass)
    F = [S(A(M(k, v), x)) for v, x in zip(b.vel, F, strict=False)]
    T = [
        S(B(x, S(M(M(d, b.mass), w))))
        for x, d, w in zip(T, b.ang_drag, b.w, strict=False)
    ]
    b.accel = [S(M(x, b.inv_mass)) for x in F]
    v = [A(M(a, dt), x) for a, x in zip(b.accel, b.vel, strict=False)]
    b.vel = [S(x) for x in v]
    b.pos = [S(A(M(x, dt), y)) for x, y in zip(v, b.pos, strict=False)]
    d = C.mul3(C.skew(b.ang_vel), b.m)
    N = [[S(A(M(d[i][j], dt), b.m[i][j])) for j in range(3)] for i in range(3)]
    t = C.rotT(N, T)
    b.ang_mom = [S(A(M(x, dt), y)) for x, y in zip(t, b.ang_mom, strict=False)]
    b.m = C.ortho(N)
    b.inv_i = C.mul3T(b.m, C.mul3(b.inv_body, b.m))
    b.ang_vel = C.rot(b.inv_i, b.ang_mom)
    r = C.rot(b.m, b.cg_local)
    b.pos = [S(B(S(A(x, y)), z)) for x, y, z in zip(b.pos, old, r, strict=False)]
    b.force = [0.0] * 3
    b.torque = [0.0] * 3


def substep(
    b, pts, ground, dt, g
):  # one whole substep of a prop that touches no other body
    b.w = C.rot(b.m, b.ang_vel)
    b.cg_world = C.rot(b.m, b.cg_local)
    b.world_spheres = None
    for p in pts:
        p["off"] = C.rot(b.m, p["corner"])

    def query(p):
        def gr(q):
            r = ground(q, p["cache"])
            if r is None:
                b.pos = [
                    P.f(0.0),
                    P.f(9000.0),
                    P.f(0.0),
                ]  # 4da330: off the mesh = out of play
            return r

        pos = P.add(b.pos, p["off"])
        return P.contact_query(b, p["probe"], pos, p["off"], gr, None, dt)

    corner_select(b, pts, query)
    box_points(b, pts, dt)
    step(b, dt, g)


def upkeep(
    p, cars, length, tick
):  # 4d9de0, every prop once per tick (entity update). Returns the action of this tick
    """p: timer (+ac), body (awake), priority (body +18), near2 (+b4, least squared distance to a car it was paired with this tick, else FMAX), touched (+a8 bit 2),
    resettable (bit 1), linked (comes from the track file), pos, lap (+68), m, dims (DIMENSIONS of its body record). cars: [(pos, lap)] of every car in the race"""
    t = min(max(S(B(p["timer"], tick)), 0.0), 10000.0)
    p["timer"] = t
    if t > 0:
        return None
    p["timer"] = 5.0
    act = None
    if p["body"] and C.D(M(p["priority"], 10.0), p["near2"]) < 2.75:
        p["body"] = False
        act = "rest"  # stays where it is; may be hit again
    if not (p["touched"] or p["body"]) or not p["linked"]:
        return act
    for q, lap in cars:  # any car within 100 m, straight or along the track, keeps it
        d2 = S(sum(S(q[i] - p["pos"][i]) ** 2 for i in range(3)))
        ahead = (p["lap"] - lap) * length
        if min(d2, ahead * ahead) < 10000.0:
            return act
    if p["resettable"]:
        p.update(touched=False, body=False)
        return "back to the start pose"
    x, y, z = p["dims"]
    tall = any(
        abs(C.rot(p["m"], v)[1]) > P.f(0.3) for v in ((x, y, z), (-x, y, z), (x, y, -z))
    )
    p["body"] = False
    return "removed, hidden" if tall else "out of play, still drawn"


# ---- comparison with the original
if __name__ == "__main__":
    from emu import Emu
    from collision_dump import bodies, slot
    from collision_ground import Mesh, load
    import collision_walls as W

    NT = [
        int(x) for x in os.environ.get("N", "100,6,100,200").split(",")
    ]  # rounds of: first contact, motion (90 substeps each), awake pair, upkeep
    e = Emu(sys.argv[1], fpcw=0x1E7F)
    rnd = random.Random(5)
    dt = S(1 / 60)
    e.wf32(0x5948C8, dt)
    e.wf32(0x5948D0, S(C.D(1.0, dt)))
    idt = P.f(e.rf32(0x5948D0))
    BS = [b for _, b in bodies(e)]

    def name(a):
        return e.r(a, 32).split(b"\0")[0].decode("latin1")

    def v3(a):
        return list(e.rf32(a, 3))

    def m3(a):
        return [v3(a + 16 * i) for i in range(3)]

    def chain(h, nx):
        while h:
            yield h
            h = e.ru32(h + nx)

    ents = []
    for i in range(10):
        n = e.ru32(0x8DB7A0 + 4 * i)
        c = e.call(e.ru32(e.ru32(n) * 0x68 + 0x8DCA20), eax=n, edx=0x10).eax if n else 0
        while c:
            ents.append(c)
            c = e.call(e.ru32(e.ru32(c) * 0x68 + 0x8DD990), eax=c, edx=0x10).eax
    recs = [
        (n + 0x20, tuple(e.rf32(n + 0x6C, 3)))
        for n in chain(e.ru32(e.ru32(0x594C78) + 0x10), 0x10)
        if e.r(n + 0x20, 1)[0]
    ]
    ok = 0
    OUT = e.alloc(256)
    for _ in range(1000):
        x, y, z = [10 ** rnd.uniform(-1, 1) for _ in range(3)]
        e.wf32(OUT, -x / 2, x / 2, 0, y, -z / 2, z / 2)
        r = e.call(
            0x51E8A0,
            eax=OUT,
            edx=OUT + 64,
            ebx=OUT + 68,
            ecx=OUT + 72,
            stack=[OUT + 76, 0xFFFFFFFF],
        ).eax
        g = body_record(e.rf32(OUT, 6), recs)
        ok += (r, *e.rf32(OUT + 64, 4)) == (g[0], *g[1], g[2])
    print("props", len(ents), "| body record: equal", ok, "of 1000")
    g_, cells = load(e, W)
    mesh = Mesh({k: v[:2] for k, v in cells.items()}, g_["x0"], g_["z0"], g_["size"])

    def ground(p, cache=None):
        h, y, n = mesh.query(p[0], p[2], cache)
        return (P.f(y), P.v3(n)) if h else None

    def sph(b, node, scale):
        b.spheres, b.raw = [], []
        for n in chain(node, 0x14):
            v = e.rf32(n, 5)
            b.spheres.append(
                [S(v[i] * scale[i]) for i in range(3)] + [S(v[4] * scale[3]), v[0]]
            )
            b.raw.append(v[0])

    def read(b):
        x = Body()
        s = e.ru32(b + 0x2C)
        x.type = e.r(b + 1, 1)[0]
        o = (
            dict(
                pos=0x580,
                vel=0x5D0,
                accel=0x620,
                w=0x530,
                ang_mom=0x4E0,
                inv_i=0x300,
                force=0x490,
                torque=0x440,
            )
            if x.type == 5
            else STATE
        )
        for k, a in o.items():
            setattr(x, k, m3(s + a) if k == "inv_i" else v3(s + a))
        x.ang_vel = x.w
        x.w = v3(b + 0x8C)
        x.m = m3(s)
        x.mass, x.inv_mass = e.rf32(b + 0x10, 2)
        x.cg_local = v3(b + 0x3C)
        x.cg_world = v3(b + 0x6C)
        x.box_min = v3(b + 0xA0)
        x.box_max = v3(b + 0xAC)
        x.ctrl = e.ru32(e.ru32(e.ru32(b + 0xC) + 4) + 0x11C) if x.type == 5 else 0
        sl = slot(e, b)
        x.radius = e.call(0x43F2B0, eax=e.ru32(sl + 0x220)).st0
        sc = e.rf32(b + 0x7C, 4)
        x.sx = sc[0]
        sph(x, e.ru32(sl + 0x2C4), sc)
        x.world_spheres = None
        x.wheel_touch = [1] * 4
        return x

    def prop_of(ent):
        d = e.ru32(ent + 4)
        x = Body()
        x.pos = v3(d + 0x44)
        x.m = m3(d + 0x14)
        x.radius = e.call(0x43F2B0, eax=e.ru32(d + 0x11C)).st0
        x.moveable = e.r(e.ru32(d + 0x128) + 0x15, 1)[0]
        sph(x, e.ru32(e.ru32(d + 0x124) + 0x28), e.rf32(d + 0xBC, 4))
        return x

    KEYS = "pos vel ang_mom ang_vel force torque".split()
    bad = {}

    def cmp(tag, x, g, keys=KEYS):
        for k in keys:
            if [float(q) for q in getattr(x, k)] != [float(q) for q in getattr(g, k)]:
                bad[tag + k] = bad.get(tag + k, 0) + 1
                "-v" in sys.argv and print(tag, k, getattr(x, k), getattr(g, k))

    def J(x):
        return {
            k: getattr(x, k)
            for k in "type mass inv_mass pos m vel w ang_mom inv_i cg_world cg_local box_min box_max radius spheres".split()
        }

    vec = dict(dt=dt, first_contact=[], motion=[])
    import unicorn

    e.hook(
        0x40A860, lambda _e: 0
    )  # debug text of 500b60 (never shown); uses a segment register the emulator lacks
    hits = act = 0
    first = []

    def grab(u, ad, n, _):  # the new body as 4fb3d0 left it, at the first separation
        b = e.reg("eax")
        if b and not first:
            st = e.ru32(b + 0x2C)
            first.extend((b, e.r(b, 0xBC), st, e.r(st, 0x1B0)))

    e.u.hook_add(unicorn.UC_HOOK_CODE, grab, None, 0x504370, 0x504370)
    for t in range(NT[0]):
        e.save()
        first.clear()
        car = BS[t % len(BS)]
        ent = ents[rnd.randrange(len(ents))]
        d = e.ru32(ent + 4)
        s = e.ru32(car + 0x2C)
        q = v3(d + 0x44)
        th = rnd.uniform(0, 6.3)
        r = rnd.uniform(0.5, 3.2)
        for b in BS:
            e.wf32(slot(e, b) + 0x228, e.rf32(d + 0x68))
            b != car and e.wf32(e.ru32(b + 0x34), 9e3, 0.0, 9e3)
        spd = rnd.choice((0.1, 5, 30))
        e.wf32(s + 0x5D0, rnd.uniform(-spd, spd), 0, rnd.uniform(-spd, spd))
        e.wf32(
            e.ru32(car + 0x34),
            q[0] + r * math.cos(th),
            q[1] - rnd.uniform(0, 0.5),
            q[2] + r * math.sin(th),
        )
        e.wu32(slot(e, car) + 0x2C8, 0)
        x, p = read(car), prop_of(ent)
        cb = dict(J(x), ctrl=x.ctrl, ang_vel=x.ang_vel, force=x.force, torque=x.torque)
        e.call(0x505A00)
        gx = read(car)
        real = first[0] if first else 0
        flags = e.ru32(d + 0xA8)
        a0 = None
        if any(e.ru32(e.ru32(c + 4) + 0xA8) & 4 for c in ents if c != ent):
            e.restore()
            continue  # hit another prop as well
        if real:
            ga = read(real)
            e.w(real, first[1])
            e.w(first[2], first[3])
            a0 = read(real)
            a0.radius = p.radius
            before = J(a0)
        a, n = first_contact(x, p, lambda a0=a0: a0, dt)
        hits += n
        act += bool(a)
        assert bool(a) == bool(real) and bool(n) == bool(flags & 4), (
            t,
            n,
            bool(a),
            real,
            flags,
        )
        cmp("car.", x, gx)
        if a:
            cmp("prop.", a, ga)
        if n and len(vec["first_contact"]) < 12:
            vec["first_contact"].append(
                dict(
                    car=cb,
                    prop={
                        k: getattr(p, k)
                        for k in "pos m radius spheres moveable".split()
                    },
                    body=before if a else None,
                    contacts=n,
                    out_car={k: getattr(gx, k) for k in KEYS},
                    out_body={k: getattr(ga, k) for k in KEYS} if a else None,
                )
            )
        e.restore()
    print("first contact: contacts", hits, "activated", act, "values that differ", bad)
    bad.clear()
    G = e.rf32(0x5948E0)
    steps = touch = gone = ph = np_ = 0
    import collections

    off = collections.Counter()

    def points(b):
        o = []
        for i in range(8):
            c = e.ru32(b + 0x9C) + 0x10C * i
            q = P.Probe()
            q.pa, q.na, q.pb, q.nb, q.dir = (
                P.v3(e.rf32(c + k, 3)) for k in (0xA4, 0xB4, 0xC4, 0xD4, 0x84)
            )
            q.len, q.at, q.ilen = (P.f(e.rf32(c + k)) for k in (0xE4, 0xE8, 0xF4))
            o.append(
                dict(
                    corner=v3(c),
                    mu=P.f(e.rf32(c + 0x6C)),
                    rest=P.f(e.rf32(c + 0x70)),
                    touch=e.r(c + 0xFC, 1)[0],
                    use=e.r(c + 0x105, 1)[0],
                    off=v3(c + 0x50),
                    ground=v3(c + 0x94),
                    n=v3(c + 0x74),
                    probe=q,
                    cache={},
                )
            )
        return o

    def wake(ent):  # the original's own activation, by a fast car
        car = BS[0]
        d = e.ru32(ent + 4)
        q = v3(d + 0x44)
        first.clear()
        for b in BS:
            e.wf32(slot(e, b) + 0x228, e.rf32(d + 0x68))
            e.wf32(
                e.ru32(b + 0x34),
                *((9e3, 0.0, 9e3) if b != car else (q[0] + 1, q[1], q[2])),
            )
        e.wf32(e.ru32(car + 0x30), -20, 0, 0)
        e.wu32(slot(e, car) + 0x2C8, 0)
        e.call(0x505A00)
        e.wf32(e.ru32(car + 0x34), 9e3, 0.0, 9e3)
        return first[0] if first else 0

    e.hook(0x507C40, lambda _e: 0, 0x20)
    for _t in range(NT[1]):
        e.save()
        ent = rnd.choice(ents)
        b = wake(ent)
        if not b:
            e.restore()
            continue
        s = e.ru32(b + 0x2C)
        q = v3(e.ru32(e.ru32(ent + 4) + 0x78) and s + 0x180)
        th = rnd.uniform(0, 6.3)
        r = [e.ru32(s + STATE[k]) for k in ()]
        e.wf32(s + 0x180, q[0], q[1] + rnd.uniform(0, 1), q[2])
        e.wf32(s + 0x190, 12 * math.cos(th), rnd.uniform(-3, 6), 12 * math.sin(th))
        e.wf32(s + 0x160, *[rnd.uniform(-1, 1) * 400 for _ in range(3)])
        e.wf32(s + 0x140, *[0.0] * 8)
        W_ = [e.rf32(s + 0x100 + 16 * i, 3) for i in range(3)]
        e.wf32(s + 0x170, *C.rot(W_, v3(s + 0x160)))
        x = read(b)
        x.drag = e.rf32(b + 0xB8)
        x.ang_drag = v3(b + 0x5C)
        x.inv_body = m3(s + 0xC0)
        pts = points(b)
        start = dict(
            J(x),
            ang_vel=x.ang_vel,
            inv_body=x.inv_body,
            corners=[p["corner"] for p in pts],
            mu=pts[0]["mu"],
            restitution=pts[0]["rest"],
            probes=[
                {
                    k: getattr(p["probe"], k)
                    for k in ("pa", "na", "pb", "nb", "dir", "len", "at")
                }
                for p in pts
            ],
        )
        track = []
        for k in range(90):
            kk = k % 2
            e.call(0x4FD070, eax=kk)
            e.call(0x4FD5E0, eax=kk, edx=2)
            substep(x, pts, ground, dt, G)
            y = read(b)
            steps += 1
            n = sum(p["touch"] for p in pts)
            touch += n
            cmp("motion.", x, y, KEYS)
            bad.update(matrix=bad.get("matrix", 0) + 1) if [
                list(map(float, r)) for r in x.m
            ] != [list(map(float, r)) for r in y.m] else 0
            use = [e.r(e.ru32(b + 0x9C) + 0x10C * i + 0x105, 1)[0] for i in range(8)]
            if use != [p["use"] for p in pts]:
                bad["corner choice"] = bad.get("corner choice", 0) + 1
            off[8 - sum(use)] += 1
            if k % 10 == 9:
                track.append(
                    dict(
                        substeps=k + 1,
                        touching=n,
                        **{q: getattr(y, q) for q in KEYS[:4] + ["m"]},
                    )
                )
            if bad and "-v" in sys.argv:
                break
            if y.pos[1] > 8000:
                gone += 1
                break
        if len(vec["motion"]) < 4:
            vec["motion"].append(
                dict(
                    prop=name(e.ru32(e.ru32(ent + 4) + 0x124) + 1),
                    start=start,
                    track=track,
                )
            )
        e.restore()
    print(
        "motion: substeps",
        steps,
        "corner contacts",
        touch,
        "corners switched off per substep",
        dict(off),
        "left the mesh",
        gone,
        "values that differ",
        bad,
    )
    bad.clear()
    L = None
    for t in range(NT[2]):  # an awake prop against a car, whole pair test, both orders
        e.save()
        ent = rnd.choice(ents)
        b = wake(ent)
        if not b:
            e.restore()
            continue
        car = BS[t % 6]
        s = e.ru32(b + 0x2C)
        q = v3(s + 0x180)
        th = rnd.uniform(0, 6.3)
        r = rnd.uniform(0.8, 2.6)
        e.wf32(
            e.ru32(car + 0x34),
            q[0] + r * math.cos(th),
            q[1] - rnd.uniform(0, 0.5),
            q[2] + r * math.sin(th),
        )
        for z in (b, car):
            e.wf32(e.ru32(z + 0x30), *[rnd.uniform(-15, 15) for _ in range(3)])
            e.wu32(slot(e, z) + 0x2C8, 0)
        for z in BS + [b]:
            e.w(z + 3, b"\1" if z in (b, car) else b"\0")
        a_, b_ = (b, car) if t % 2 else (car, b)
        xa, xb = read(a_), read(b_)
        if L is None:
            L = e.alloc(64)
        e.wu32(L + 0x10, b_ - 0x20)
        nx = e.ru32(b_ - 0x10)
        e.wu32(b_ - 0x10, 0)
        e.call(0x503830, eax=a_, edx=L, ebx=0, stack=[e.f(dt)])
        n = P.pair(xa, xb, dt)
        ph += n
        np_ += n > 0
        cmp("pair.", xa, read(a_))
        cmp("pair.", xb, read(b_))
        e.restore()
    print(
        "awake prop against car: pairs that touch",
        np_,
        "sphere contacts",
        ph,
        "values that differ",
        bad,
    )
    e.hooks.clear()
    acts = collections.Counter()
    wrong = 0
    LEN = e.rf32(e.ru32(0x8F9E30) + 0x48)
    e.hook(0x40A860, lambda _e: 0)
    e.hook(0x507C40, lambda _e: 0, 0x20)
    e.hook(0x464A00, lambda _e: 0)
    e.hook(0x4641B0, lambda _e: 0)  # scene graph
    for t in range(NT[3]):
        e.save()
        ent = rnd.choice(ents)
        d = e.ru32(ent + 4)
        b = wake(ent) if rnd.random() < 0.7 else 0
        res = rnd.random() < 0.4
        tou = rnd.random() < 0.7
        q = v3(d + 0x44)
        lap = e.rf32(d + 0x68)
        e.w(d + 0xA8, bytes([1 | 2 * res | 4 * tou]))
        rnd.random() < 0.5 and e.wu32(
            d + 0x124, next(a for a, _ in recs if name(a + 1) == "FENCE_PANEL")
        )
        tm = rnd.choice((0.01, 0.01, 1.0))
        e.wf32(d + 0xAC, tm)
        r = rnd.choice((20, 90, 110, 400))
        pri = 10 ** rnd.uniform(0, 5)
        near = rnd.choice((P.FMAX, 10 ** rnd.uniform(0, 5)))
        e.wf32(d + 0xB4, near)
        A_ = (
            C.ortho([[rnd.gauss(0, 1) for _ in range(3)] for _ in range(3)])
            if rnd.random() < 0.7
            else m3(d + 0x14)
        )
        if rnd.random() < 0.5:
            A_ = [
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, -1.0, 0.0],
            ]  # a fence panel lying flat
        for i in range(3):
            e.wf32(d + 0x14 + 16 * i, *A_[i])
        if b:
            e.wf32(b + 0x18, pri)
            [e.wf32(e.ru32(b + 0x38) + 16 * i, *A_[i]) for i in range(3)]
        cars = []
        q = v3(e.ru32(b + 0x34)) if b else q
        for z in BS:
            cd = e.ru32(e.ru32(z + 0xC) + 4)
            th = rnd.uniform(0, 6.3)
            cp = [P.f(q[0] + r * math.cos(th)), P.f(q[1]), P.f(q[2] + r * math.sin(th))]
            cl = P.f(lap + rnd.choice((-1, 1)) * rnd.choice((r, 400)) / LEN)
            e.wf32(cd + 0x44, *cp)
            e.wf32(cd + 0x68, cl)
            cars.append((cp, cl))
        o = dict(
            timer=e.rf32(d + 0xAC),
            body=bool(b),
            priority=e.rf32(b + 0x18) if b else 0,
            near2=e.rf32(d + 0xB4),
            touched=tou,
            resettable=res,
            linked=bool(e.ru32(d + 0x12C)),
            pos=q,
            lap=lap,
            m=A_,
            dims=e.rf32(e.ru32(d + 0x124) + 0x4C, 3),
        )
        a = upkeep(o, cars, LEN, e.rf32(0x8E3550))
        e.call(0x4D9DE0, eax=ent)
        fl = e.ru32(d + 0xA8)
        vis = e.ru32(e.ru32(d + 0x120) + 0x70) & 1
        got = (
            "removed, hidden"
            if not fl & 1 and not vis
            else "out of play, still drawn"
            if not fl & 1
            else "back to the start pose"
            if tou and not fl & 4
            else "back"
            if a and a[0] == "b" and not e.ru32(d + 0x78) and res
            else "rest"
            if b and not e.ru32(d + 0x78)
            else None
        )
        if got == "back":
            got = a
        ok_ = (
            got == a
            and bool(e.ru32(d + 0x78)) == o["body"]
            and (a or "")[:3] in ("rem", "out")
            or got == a
            and bool(e.ru32(d + 0x78)) == o["body"]
            and e.rf32(d + 0xAC) == o["timer"]
        )
        wrong += not ok_
        acts[a] += 1
        if not ok_ and "-v" in sys.argv:
            print(
                t,
                "port",
                a,
                "original",
                got,
                o["body"],
                e.ru32(d + 0x78),
                o["timer"],
                e.rf32(d + 0xAC),
                dict(tou=tou, res=res, r=r, pri=pri, near=near),
            )
        e.restore()
    print("upkeep:", dict(acts), "that differ", wrong)
    if len(sys.argv) > 2 and sys.argv[2].endswith(".json"):
        json.dump(vec, open(sys.argv[2], "w"), default=float, separators=(",", ":"))
