#!/usr/bin/env python3
"""Reference port of the original's contact code. Arithmetic is what the live game does (control word 0x1e7f): expressions
are evaluated in f64 with every operation rounded toward zero (class Z), and every store to memory, written S(..) here, truncates to f32.
With ordinary f64 operations (nearest) about 1 % of the prop contacts and every flat ground normal get another last bit.
collision_check*.py and collision_props.py compare it with the original through emu.py. Vectors are lists of f32 values; matrices are 3 rows: right (+x), up, forward."""

import math
import struct

_P = struct.Struct("<f")
_U = struct.Struct("<I")


def _z(r, e):
    return Z(
        math.nextafter(r, 0.0) if e and r and (e < 0) == (r > 0) else r
    )  # e = exact result - r


class Z(float):
    """f64 whose + - * / round toward zero, like the x87 with control word 0x1e7f"""

    __slots__ = ()

    def __add__(a, b):
        a, b = float(a), float(b)
        r = a + b
        t = r - a
        return _z(r, (a - (r - t)) + (b - t))

    def __mul__(a, b):
        a, b = float(a), float(b)
        r = a * b
        return _z(r, math.fma(a, b, -r))

    def __truediv__(a, b):
        a, b = float(a), float(b)
        r = a / b
        e = -math.fma(r, b, -a)
        return _z(r, e if b > 0 else -e)

    def __neg__(a):
        return Z(-float(a))

    def __abs__(a):
        return Z(abs(float(a)))

    def __sub__(a, b):
        return a + -float(b)

    def __rsub__(a, b):
        return Z(b) + -a

    def __rtruediv__(a, b):
        return Z(b) / a

    def __pow__(a, n):
        return a * a

    __radd__, __rmul__ = __add__, __mul__


def root(x):
    x = float(x)
    r = math.sqrt(x)
    return _z(r, -math.fma(r, r, -x))


def S(x):
    x = float(x)
    y = _P.unpack(_P.pack(x))[0]
    if abs(y) > abs(x):
        y = _P.unpack(_U.pack(_U.unpack(_P.pack(y))[0] - 1))[0]
    return Z(y)


def f(x):
    return Z(_P.unpack(_P.pack(float(x)))[0])  # a value that is already an f32 constant


FMAX = f(3.4028234663852886e38)
WALL_ARM_Z = f(0.1)  # default lever arm of wall_hit
PAIR_BOUNCE = f(0.05)  # default restitution of collide


def v3(x):
    return [f(x[0]), f(x[1]), f(x[2])]


def dot(a, b):
    return (a[1] * b[1] + a[0] * b[0]) + a[2] * b[2]  # 42b8f0: stays on the FPU stack


def cross(a, b):
    return [
        S(a[1] * b[2] - b[1] * a[2]),
        S(a[2] * b[0] - b[2] * a[0]),
        S(a[0] * b[1] - b[0] * a[1]),
    ]


def add(a, b):
    return [S(x + y) for x, y in zip(a, b, strict=False)]


def sub(a, b):
    return [S(x - y) for x, y in zip(a, b, strict=False)]


def scale(a, s):
    return [S(x * s) for x in a]


def madd(a, s, b):
    return [S(x * s + y) for x, y in zip(a, b, strict=False)]  # a*s + b


def to_world(m, v):
    return [
        S(v[2] * m[2][i] + S(v[1] * m[1][i] + S(v[0] * m[0][i]))) for i in range(3)
    ]  # 42c510


def to_local(m, v):
    return [
        S(v[2] * m[i][2] + S(v[1] * m[i][1] + S(v[0] * m[i][0]))) for i in range(3)
    ]  # 42c6d0


def norm(a):  # 42b6d0
    length = S(root((a[1] * a[1] + a[0] * a[0]) + a[2] * a[2]))
    return [S(x * (1 / length)) for x in a] if length > 0 else [0.0, 0.0, 0.0]


class Body:
    __slots__ = "type mass inv_mass pos m vel w ang_vel ang_mom inv_i cg_world cg_local box_min box_max radius spheres world_spheres force torque accel ctrl wheel_touch wall_hit wall_rest".split()

    def vel_at(s, arm):
        return [
            S(x + y) for x, y in zip(s.vel, cross(arm, s.w), strict=False)
        ]  # left-handed; w (+0x8c) = rot(M, ang_vel), latched at the substep start by 4fd070; ang_vel is in body axes


# ---- 5042b0 sphere/sphere
def sphere_sphere(ca, ra, cb, rb):
    s2 = S((ra + rb) * (ra + rb))
    q = ((cb[0] - ca[0]) ** 2 + (cb[1] - ca[1]) ** 2) + (cb[2] - ca[2]) ** 2
    if q > s2:
        return None
    length = S(root(S(q)))
    d = sub(cb, ca)
    n = [S(x * (1 / length)) for x in d] if length > 0 else [0.0, 0.0, 0.0]
    return (
        madd(n, ra, ca),
        n,
        S((ra + rb) - length),
    )  # point on A's surface, normal A->B, depth


# ---- 505440 one-sided wall segment against a sphere; None or (point, normal)
def wall_test(seg, c, r):
    x, z, dx, dz, ln = map(f, seg[:5])
    p0 = [x, 0.0, z]
    d = [dx, 0.0, dz]
    n = [-dz, 0.0, dx]
    p1 = [S(dx * ln + x), 0.0, S(dz * ln + z)]
    a = sub(p0, c)
    b = sub(p1, c)
    q = dot(a, n)
    if not (q > -r and S(q) < 0):
        return None  # centre on the open side and nearer than r
    if not dot(a, d) < r:
        return None
    t = dot(b, d)
    if not t > -r:
        return None
    return madd(d, -S(t), p1), n


# ---- 505340 + 505560 wall response of one sphere; b is changed in place
def wall_hit(
    b,
    n,
    point,
    c,
    r,
    dt,
    rx=0.0,
    ry=0.5,
    rz=WALL_ARM_Z,
    front=0.5,
    fr0=40.0,
    fr1=1000.0,
    jmax=50000.0,
):
    point = [point[0], b.pos[1], point[2]]
    b.pos = [
        S((n[i] * r + S(point[i] - c[i])) * f(1.001) + b.pos[i]) if i != 1 else b.pos[1]
        for i in range(3)
    ]
    arm = sub(point, b.pos)
    arm[1] = b.cg_local[1]  # +0x40: body-space CG height, not the contact's
    v = b.vel_at(arm)
    if not dot(v, v) > 0:
        return
    vn = S(dot(v, n))
    if not vn < 0:
        return
    k = dot(cross(to_world(b.inv_i, cross(arm, n)), arm), n)
    j = S((1 / (k + b.inv_mass)) * S(-(1 + b.wall_rest) * vn))
    j = 0.0 if j < 0 else min(j, jmax)
    J = scale(n, j)
    local = to_local(b.m, arm)
    local = [S((local[i] - b.cg_local[i]) * (rx, ry, rz)[i]) for i in range(3)]
    if local[2] < 0:
        local[2] = S(local[2] * front)
    apply_impulse(b, J, to_world(b.m, local))
    if not any(b.wheel_touch):
        b.vel[1] = min(b.vel[1], 0.0)
    if b.type == 5:
        t = [-n[2], 0.0, n[0]]
        s = S(dot(t, b.vel))
        sg = -1.0 if s < 0 else 1.0
        mu = S(fr0 + (fr1 - fr0) * S(abs(s * f(0.01))))
        if not b.wall_hit:
            mu = S(mu * 2)
        body_force(b, madd(b.m[2], -2.0, b.cg_world), t, S((-sg * S(1 / dt)) * mu))
    b.wall_hit = 1


def apply_impulse(b, J, arm):  # 503690 (cars) / 5035b0
    b.vel = madd(J, b.inv_mass, b.vel)
    b.ang_mom = add(b.ang_mom, to_local(b.m, cross(J, arm)))
    b.ang_vel = to_world(b.inv_i, b.ang_mom)


def body_force(b, pos, d, k):  # 4fe350
    arm = sub(pos, b.cg_world)
    b.force = [
        S(b.force[0] + S(d[0] * k)),
        S(d[1] * k + b.force[1]),
        S(d[2] * k + b.force[2]),
    ]
    b.torque = madd(cross(d, arm), k, b.torque)


# ---- 504370 positional separation. A or B may be None (a fixed object); n from A to B
def light(a, b):
    return (
        a is not None
        and b is not None
        and b.type == 5
        and a.type != 5
        and a.mass < 2000
    )


def separate(a, b, pos_a, n, depth, rel):  # rel: contact point minus A.pos
    fa = not light(b, a)
    fb = not light(a, b)  # a car is not moved by a body lighter than 2000 kg
    zero = [0.0, 0.0, 0.0]
    full = scale(n, 1 * depth + f(2e-6))
    half = scale(n, depth * 0.5 + f(1e-6))
    if fa and not fb:
        da, db = full, zero
    elif fb and not fa:
        da, db = zero, full
    elif a is not None and b is not None:
        da, db = half, half
    else:
        da, db = full, full
    wa = wb = 0.0
    if a is not None:
        wa = S(abs(dot(n, a.vel_at(sub(rel, a.cg_world)))))
    if b is not None:
        wb = S(abs(dot(n, b.vel_at(sub(sub(add(rel, pos_a), b.pos), b.cg_world)))))
    s = S(wa + wb)
    if s != 0:
        i = 1 / s
        wa = S(wa * i)
        wb = S(i * wb)
        da = scale(da, wa)
        db = scale(db, wb)
    if a is not None:
        a.pos = sub(a.pos, da)
    if b is not None:
        b.pos = add(b.pos, db)


# ---- 504830 impulse, added to the force accumulators (integrated later in the same tick)
def collide(a, b, pos_a, n, rel, dt, ea=PAIR_BOUNCE, eb=PAIR_BOUNCE):
    fa = not light(b, a)
    fb = not light(a, b)
    ra = sub(rel, a.cg_world) if a is not None else None
    va = a.vel_at(ra) if a is not None else [0.0, 0.0, 0.0]
    pb = sub(add(rel, pos_a), b.pos)
    rb = sub(pb, b.cg_world)
    vb = b.vel_at(rb)
    vn = S(dot(sub(va, vb), n))
    if not vn > 0:
        return
    ka = S(dot(cross(to_world(a.inv_i, cross(ra, n)), ra), n)) if a is not None else 0.0
    kb = S(dot(cross(to_world(b.inv_i, cross(rb, n)), rb), n))
    M = S(1 / S((ka + kb) + S((a.inv_mass if a is not None else 0.0) + b.inv_mass)))
    idt = S(1 / dt)

    def side(x, p, e, k, on):
        j = S(-(1 + e) * vn) * M
        g = S(1 - math.exp(-abs(j) / 40000))
        J = scale(n, (-1.0 if j < 0 else 1.0) * 40000 * g)
        if x.type == 5:
            q = (f(0.8), f(0.2), 1.0) if x.ctrl == 1 else (f(0.3), f(0.2), f(0.2))
            J[1] = S(J[1] * q[1])
            p = [S(x.cg_world[i] + S((p[i] - x.cg_world[i]) * q[i])) for i in range(3)]
        if on:
            body_force(x, p, J, k)

    if a is not None:
        side(a, rel, ea, idt, fa)
    side(b, pb, eb, -idt, fb)


# ---- 429cb0 wall W0-W1 against P0-P1 in XZ: None or (point, t along the wall, u along P0-P1)
def seg_cross(w0, w1, p0, p1):
    a = sub(w1, w0)
    b = sub(p1, p0)
    k = cross(b, a)[1]
    if k == 0:
        return None
    c = sub(w0, p0)
    i = S(1 / k)
    t = S(cross(c, b)[1] * i)
    u = S(cross(c, a)[1] * i)
    return add(w0, scale(a, t)), t, u


def wall_ends(s):
    x, z, dx, dz, ln = map(f, s[:5])
    return [x, 0.0, z], [S(dx * ln + x), 0.0, S(dz * ln + z)]


class Probe:
    __slots__ = (
        "pa na pb nb dir len ilen at kind bump use".split()
    )  # +a4 b4 c4 d4 84 e4 f4 e8 60 f0 105


def resample(b, p, pos, vp, ground, walls, dt):  # 506d60
    h = [vp[0], 0.0, vp[2]]
    if (h[1] * h[1] + h[0] * h[0]) + h[2] * h[2] > 1:
        d = norm(h)
    else:
        d = list(b.m[2])
        d = [-x for x in d] if dot(b.m[2], vp) < 0 else d
    p.len = min(max(S(abs(dot(b.vel, b.m[2])) * 0.125), 0.25), 5.0)
    pb = madd(d, p.len, pos)
    pb = madd(cross(sub(pb, b.pos), b.ang_vel), dt, pb)

    def inside(x):
        return x is not None and 0 <= x[2] <= 1 and 0 <= x[1] <= 1

    def side(w0, w1):
        return norm([S(w0[2] - w1[2]), 0.0, -S(w0[0] - w1[0])])

    if b.type == 5:
        best = 1.0
        a0 = [pos[0], 0.0, pos[2]]
        old = [p.pa[0], 0.0, p.pa[2]]
        pa = list(pos)
        for s in walls(pos[0], pos[2]):
            w0, w1 = wall_ends(s)
            x = seg_cross(w0, w1, a0, old)
            if inside(x) and x[2] < best:
                best = x[2]
                pa = madd(side(w0, w1), f(0.01), x[0])
        p.na = list(p.nb)
        g = ground(pa)
        if g:
            pa[1], p.na = g
        else:
            pa[1] = pos[1]
        cur = [pb[0], 0.0, pb[2]]
        a1 = [pa[0], 0.0, pa[2]]
        for s in walls(pb[0], pb[2]):
            w0, w1 = wall_ends(s)
            x = seg_cross(w0, w1, cur, a1)
            if inside(x):
                pb = madd(side(w0, w1), f(0.05), x[0])
                cur = [pb[0], 0.0, pb[2]]
    else:
        p.na = list(p.nb)
        pa = madd(p.dir, f(-0.1), pos)
        g = ground(pa)
        if g:
            pa[1], p.na = g
    g = ground(pb)
    if g:
        pb[1], p.nb = g
    else:
        pb[1] = pos[1]
    p.len = S(
        root(((pa[0] - pb[0]) ** 2 + (pa[1] - pb[1]) ** 2) + (pa[2] - pb[2]) ** 2)
    )
    p.pa, p.pb = pa, pb
    if p.len > 0:
        p.ilen = S(1 / p.len)
        p.dir = scale(sub(pb, pa), 1 / p.len)
    else:
        p.dir = [0.0, 0.0, 1.0]
        p.ilen = 1.0


def contact_query(
    b, p, pos, arm, ground, walls, dt
):  # 5068a0 -> ground point, normal (before the wheel's bump offset)
    vp = (
        b.vel_at(arm)
        if b.type == 5
        else [S(x + y) for x, y in zip(b.vel, cross(arm, b.ang_vel), strict=False)]
    )  # props: arm from the origin, body-axes w (sic)
    lat = S(dot([p.dir[2], 0.0, -p.dir[0]], sub(pos, p.pb)))
    if p.at > p.len or p.at < 0 or abs(lat) > p.len * 0.25:
        resample(b, p, pos, vp, ground, walls, dt)
    e = sub(pos, p.pa)
    q = e[2] * p.dir[2] + e[0] * p.dir[0]
    p.at = S(q)
    t = S(q * p.ilen)
    g = [S((p.pb[i] - p.pa[i]) * t + p.pa[i]) for i in range(3)]
    t = min(max(t, 0.0), 1.0)
    return g, [S((p.nb[i] - p.na[i]) * t + p.na[i]) for i in range(3)]


def probe_restart(b, p, off, ground):  # 501e30: a point that comes back into use
    p.use = 1
    p.len = 0.5
    p.ilen = 2.0
    p.at = 0.25
    p.pb = madd(b.m[2], 0.25, add(off, b.pos))
    p.pa = madd(b.m[2], -0.25, p.pb)
    g = ground(p.pb)
    if g:
        p.pb[1] = p.pa[1] = g[0]
        p.nb = list(g[1])
        p.na = list(g[1])
    else:
        p.pb[1] = p.pa[1] = b.pos[1]
        p.nb = [0.0, 1.0, 0.0]
        p.na = [0.0, 1.0, 0.0]
        p.use = 0


# ---- 502760 body points 4..13: push out of the deepest one, then 503400 impulse and friction for each
def body_points(
    b, pts, dt
):  # pts: list of (offset world, ground, normal, mu) ; returns touching indices
    deep = FMAX
    hit = []
    di = 0
    for i, (o, g, n, _mu) in enumerate(pts):
        d = S(
            dot(
                [
                    S((b.pos[0] + o[0]) - g[0]),
                    S(S(b.pos[1] + o[1]) - g[1]),
                    S(S(b.pos[2] + o[2]) - g[2]),
                ],
                n,
            )
        )
        if d < 0:
            hit.append(i)
            if d < deep:
                deep = d
                di = i
    if hit:
        b.pos = madd(pts[di][2], -deep, b.pos)
    for i in hit:
        o, g, n, mu = pts[i]
        arm = sub(o, b.cg_world)
        vn = S(dot(b.vel_at(arm), n))
        if vn < 0:  # 503400 with restitution 0
            k = S(dot(cross(to_world(b.inv_i, cross(arm, n)), arm), n))
            apply_impulse(b, scale(n, S(-(1 + 0.0) * vn) / (b.inv_mass + k)), arm)
            q = S(dot(b.accel, n))
            if q < 0:
                b.accel = madd(n, -q, b.accel)
        if mu > 0:
            v = [S(x + y) for x, y in zip(b.vel, cross(o, b.w), strict=False)]
            k = dot(v, n)
            v = madd(n, -k, v)  # arm from the body origin, not the CG
            body_force(b, o, scale(v, -mu), S(S(1 / dt) * b.mass))
    return hit


# ---- 5078d0 / 504ff0 / 503830: the loops
def place_spheres(b):
    b.world_spheres = [
        (add(to_world(b.m, s[:3]), b.pos), s[3]) for s in b.spheres
    ]  # s: scaled (x, y, z, r)


def mirrored(b, c, s):
    x = (
        s[4] if len(s) > 4 else s[0]
    )  # the file's x WITHOUT the body's scale (sic): the same for cars, but
    return [
        S(x * -2.0 * b.m[0][i] + c[i]) for i in range(3)
    ]  # the second sphere of an awake, scaled prop is metres away from it


def car_walls(
    b, segs, dt
):  # 504ff0; segs: records of the cell that holds b.pos at entry
    for s in segs:
        if not wall_test(s, b.pos, S(b.radius * 1.5)):
            continue
        for i, sp in enumerate(b.spheres):
            if b.world_spheres is None:
                place_spheres(b)
            c, r = b.world_spheres[i]
            for q in (
                c,
                mirrored(b, c, sp),
            ):  # positions latched: b.pos moves, the spheres do not
                h = wall_test(s, q, r)
                if h:
                    wall_hit(b, h[1], h[0], q, r, dt)


def pair(a, b, dt):  # 503830 inner part; list order decides who is A
    q = S(
        ((a.pos[0] - b.pos[0]) ** 2 + (a.pos[1] - b.pos[1]) ** 2)
        + (a.pos[2] - b.pos[2]) ** 2
    )
    if not q < S((a.radius + b.radius) * (a.radius + b.radius)):
        return 0
    for x in (a, b):
        if x.world_spheres is None:
            place_spheres(x)
    plus = minus = True
    hits = 0
    if a.type == 5:
        x = S(dot(sub(b.pos, a.pos), a.m[0]))
        if a.box_max[0] + b.box_max[0] < x:
            minus = False
        elif a.box_min[0] + b.box_min[0] > x:
            plus = False

    def test(ca, ra, cb, rb):
        h = sphere_sphere(ca, ra, cb, rb)
        if not h:
            return 0
        rel = sub(h[0], a.pos)
        separate(a, b, list(a.pos), h[1], h[2], rel)
        collide(a, b, list(a.pos), h[1], rel, dt)
        place_spheres(a)
        place_spheres(b)
        return 1

    for i, sa in enumerate(a.spheres):
        for k, sb in enumerate(b.spheres):
            ca, ra = a.world_spheres[i]
            cb, rb = b.world_spheres[k]  # A's sphere is re-read before each B sphere
            if plus:
                hits += test(ca, ra, cb, rb)
                cb = mirrored(b, b.world_spheres[k][0], sb)
                hits += test(ca, ra, cb, rb)
            if minus:
                ca = mirrored(a, a.world_spheres[i][0], sa)
                hits += test(ca, ra, cb, rb)
                cb = b.world_spheres[k][0]
                hits += test(ca, ra, cb, rb)
    return hits
