#!/usr/bin/env python3
"""Python port of the original camera maths (docs/original/camera.md) and its check against the machine code.
venv python camera_port.py SNAP_CHASE [SNAP_TV]     compares, then prints the test vectors as JSON lines (--json FILE)"""

import sys
import os
import math
import json

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from camera_lib import Cam
from emu import Emu


def add(a, b):
    return [x + y for x, y in zip(a, b, strict=False)]


def sub(a, b):
    return [x - y for x, y in zip(a, b, strict=False)]


def mul(a, k):
    return [x * k for x in a]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b, strict=False))


def ln(a):
    return math.sqrt(dot(a, a))


def norm(a):
    length = ln(a)
    return mul(a, 1 / length) if length > 0 else [0.0] * 3


def cross(a, b):
    return [
        a[1] * b[2] - b[1] * a[2],
        a[2] * b[0] - b[2] * a[0],
        a[0] * b[1] - b[0] * a[1],
    ]


def clamp(v, a, b):
    return a if v < a else b if v > b else v


class Car:  # R: rows x (right), y (up), z (forward); bbox: minx maxx miny maxy minz maxz of the car model; g: of GENERIC_CAR
    def __init__(s, pos, R, v, top, bbox, g):
        s.pos, s.R, s.v, s.top, s.b, s.g = pos, R, v, top, bbox, g

    def rot(s, o):
        return [
            o[0] * s.R[0][i] + o[1] * s.R[1][i] + o[2] * s.R[2][i] for i in range(3)
        ]

    def centre(s):
        return add(
            s.pos, s.rot([(s.b[0] + s.b[1]) * 0.5, 0.0, (s.b[4] + s.b[5]) * 0.5])
        )


def scale_offset(c, off, chase, k=1.0):  # 0x4d8460
    b, g = c.b, c.g
    if not chase:
        return [
            off[0] * (b[1] - b[0]) / (g[1] - g[0]) * k,
            off[1] * (b[3] - b[2]) / (g[3] - g[2]) * k,
            off[2] * (b[5] - b[4]) / (g[5] - g[4]) * k,
        ]
    L = ln(off)
    u = norm(off)
    d = (L + (g[5] - b[5]) + (b[1] - b[0]) * L / (g[1] - g[0])) * 0.5 * k
    return [u[0] * d, (b[3] - b[2]) / (g[3] - g[2]) * k * off[1], u[2] * d]


def look(eye, tgt):  # 0x42ca40 then 0x42a770
    z = norm(sub(tgt, eye))
    yaw = math.atan2(z[0], z[2])
    x = [math.cos(yaw), 0.0, -math.sin(yaw)]
    y = norm(cross(z, x))
    return [norm(cross(y, z)), y, z]


class Chase:
    """par: offset, target offset, speed, height_speed, max_expansion, multiplier, shrink"""

    def __init__(s, off, tgt, speed, hs, emax, emul, shrink):
        s.off, s.tgt, s.speed, s.hs, s.emax, s.emul, s.shrink = (
            off,
            tgt,
            speed,
            hs,
            emax,
            emul,
            shrink,
        )

    def init(s, c):  # 0x4d6990 + 0x4d6b20
        o = scale_offset(c, s.off, True)
        C = c.centre()
        s.P = add(C, c.rot(o))
        s.h = s.P[1] - (C[1] + o[1])
        s.e = 0.0

    def tick(s, c, dt, fix=lambda P: P):  # 0x4d88f0
        o = scale_offset(c, s.off, True)
        C = c.centre()
        T = add(C, c.rot(o))
        d = clamp(dt, 0.0, 0.1)
        a = s.speed * 2.3320000171661377 * d
        P = add(s.P, mul(sub(T, s.P), a))
        r = c.v / c.top
        e = (s.emax * r - s.e) * dt * (r * s.emul) + s.e
        e -= dt * e * s.shrink
        s.e = max(e, 0.0)  # 0x4d8c10: dt not clamped
        P = add(C, mul(norm(sub(P, C)), ln(sub(T, C)) + s.e))
        H = C[1] + o[1]
        s.h += (T[1] - (H + s.h)) * d * s.hs
        P[1] = H + s.h
        s.P = fix(P)
        return s.P

    def target(s, c):
        return add(c.centre(), c.rot(s.tgt))


class ReverseChase:
    def __init__(s, off, tgt, rate, lim):
        s.off, s.tgt, s.rate, s.lim = off, tgt, rate, lim

    def init(s, c):
        s.S = add(c.centre(), c.rot(scale_offset(c, s.off, False)))  # 0x4d6cc0

    def tick(s, c, dt, fix=lambda P: P):  # 0x4d8ca0
        C = c.centre()
        T = add(C, c.rot(scale_offset(c, s.off, False)))
        s.S = add(s.S, mul(sub(T, s.S), dt * s.rate))
        a = clamp(dot(sub(T, s.S), c.R[0]), -s.lim, s.lim)
        s.P = fix(add(C, mul(norm(sub(add(T, mul(c.R[0], a)), C)), s.off[2])))
        return s.P

    target = Chase.target


def hood(c, off, maxz=True):
    P = add(c.centre(), c.rot(scale_offset(c, off, False)))
    return add(P, mul(c.R[2], c.b[5])) if maxz else P  # 0x4d8620


def tv_target(c, lead=5.0):
    t = add(c.centre(), mul(norm(c.R[2]), c.v / c.top * lead))
    t[1] += 0.5
    return t  # 0x4d59b0


class Spring:  # 0x4d4890, per component
    def __init__(s, pos, vel, k=100.0, d=3.5999999046325684):
        s.x, s.v, s.k, s.d = pos, vel, k, d

    def tick(s, T, dt):
        D = sub(T, s.x)
        if ln(D) > 5.0:
            s.x = list(T)
        else:
            s.v = [(D[i] * s.k - s.v[i] * s.d) * dt + s.v[i] for i in range(3)]
            s.x = add(s.x, mul(s.v, dt))
        return s.x


def tv_fov(
    c, eye, right, lo, hi
):  # 0x4d5c00 / 0x4d4170; lo, hi radians of the camera record
    w = mul(right, 2.200000047683716)
    C = c.centre()
    a = norm(sub(eye, sub(C, w)))
    b = norm(sub(eye, add(C, w)))
    f = math.acos(clamp(dot(a, b), -1.0, 1.0)) * 57.295780181884766
    f = max(f, 5.0)
    k = 57.295780181884766
    return lo * k if f < lo * k else hi * k if f > hi * k else f


class Shake:  # 0x4d4a50 / 0x4d4b10 (camera) and 0x4d7950 / 0x4d7a50 (mounting)
    def __init__(
        s, seed, interval=0.10000000149011612, amp=0.800000011920929, rate=1.0, mult=1.0
    ):
        s.seed, s.i, s.amp, s.rate, s.mult, s.t, s.to, s.cur = (
            seed,
            interval,
            amp,
            rate,
            mult,
            0.0,
            [0.0] * 3,
            [0.0] * 3,
        )

    def rnd(s):
        s.seed = (s.seed * 0x41C64E6D + 0x3039) & 0xFFFFFFFF
        return s.seed >> 16 & 0x7FFF

    def tick(s, M, dt):
        if s.t > s.i:
            sign = s.rnd() % 2
            x = s.rnd() * 3.0518509447574615e-05
            y = s.rnd() * 3.0518509447574615e-05
            v = mul(norm([x, y, 0.0]), s.amp)
            v = [v[0] * M[0][i] + v[1] * M[1][i] for i in range(3)]
            s.to = v if sign else mul(v, -1)
            s.t = 0.0
        s.t += dt
        s.cur = add(s.cur, mul(sub(s.to, s.cur), dt * s.rate * s.mult))
        return s.cur


def R(yaw, pitch, roll):
    cy, sy, cp, sp, cr, sr = (
        math.cos(yaw),
        math.sin(yaw),
        math.cos(pitch),
        math.sin(pitch),
        math.cos(roll),
        math.sin(roll),
    )
    z = [sy * cp, sp, cy * cp]
    x0 = [cy, 0, -sy]
    y0 = cross(z, x0)
    return [add(mul(x0, cr), mul(y0, sr)), sub(mul(y0, cr), mul(x0, sr)), z]


class H:
    def __init__(s, snap):
        s.e = e = Emu(snap)
        s.c = c = Cam(e)
        s.D = c.director()
        s.car = c.subject()
        s.cd = c.d(s.car)
        s.cams = list(c.walk(s.D, 7))
        s.k = {e.r(c.d(o) + 0x134, 32).split(b"\0")[0].decode(): o for o in s.cams}
        s.bb = list(e.rf32(e.call(0x43E360, eax=e.ru32(s.cd + 0xC8)).eax, 6))
        s.gb = list(
            e.rf32(
                e.call(
                    0x43E360,
                    eax=e.call(0x43D660, eax=e.call(0x517340).eax, edx=0x55CA74).eax,
                ).eax,
                6,
            )
        )

    def put(s, pos, M, v):
        e = s.e
        e.wf32(s.cd + 0x44, *pos)
        for i in range(3):
            e.wf32(s.cd + 0x14 + 16 * i, *M[i])
        e.wf32(s.cd + 0xD4, v)
        return Car(
            list(e.rf32(s.cd + 0x44, 3)),
            [list(e.rf32(s.cd + 0x14 + 16 * i, 3)) for i in range(3)],
            e.rf32(s.cd + 0xD4),
            e.rf32(s.cd + 0xD8),
            s.bb,
            s.gb,
        )

    def activate(s, cam, store=0):
        s.e.call(0x4E4270, eax=s.D, edx=cam, ebx=store)

    def update(s, cam, dt):
        s.e.wf32(0x8E3550, dt)
        s.e.call(0x4D3FD0, eax=cam, stack=[s.e.f(dt)])

    def pose(s, cam):
        a = s.c.d(cam)
        e = s.e
        return dict(
            eye=e.rf32(a + 0x44, 3),
            tgt=e.rf32(a + 0x114, 3),
            M=[e.rf32(a + 0x14 + 16 * i, 3) for i in range(3)],
            fov=e.rf32(a + 0x10C),
        )


PAR = dict(
    GAMECHASEA=([0, 3.0, -5.1], [0, 1.4, 0], 0.3, 2.0, 4.5, 10.0, 5.0),
    GAMECHASEB=([0, 6.3, -8.0], [0, 2.3, 0], 0.7, 2.0, 1.25, 5.0, 5.0),
    GAMECHASEC=([0, 3.8, -9.1], [0, 1.5, 0], 0.6, 2.0, 3.0, 4.0, 1.0),
    GAMECHASED=([0, 3.0, -5.1], [0, 1.4, 0], 0.9, 1.0, 0.1, 0.1, 1.0),
)


def motion(i, dt):  # a made-up drive: right turn, climbing, rolling
    t = i * dt
    yaw = 0.4 + 0.35 * t
    v = 10 + 12 * t
    return (
        [100 + v * t * math.sin(yaw), 5 + 0.8 * t, -50 + v * t * math.cos(yaw)],
        R(yaw, 0.05 * math.sin(3 * t), 0.08 * math.sin(2 * t)),
        v,
    )


def main():
    J = []
    h = H(sys.argv[1])
    e = h.e
    worst = 0
    print("car bbox", h.bb, "generic", h.gb, "top speed", e.rf32(h.cd + 0xD8))
    J.append(dict(bbox=h.bb, generic=h.gb, top=e.rf32(h.cd + 0xD8)))
    e.hook(0x4D7E40, lambda e: 0)
    e.hook(0x4D9560, lambda e: None)
    e.hook(0x4D80A0, lambda e: None)

    def cmp(name, P, p, extra=""):
        nonlocal worst
        q = h.pose(p)
        d = max(
            abs(x - y)
            for a, b in zip(P, (q["eye"], q["tgt"], *q["M"]), strict=False)
            for x, y in zip(a, b, strict=False)
        )
        worst = max(worst, d)
        return d, q

    for dt in (1 / 60, 1 / 30):
        for n, par in PAR.items():
            e.save()
            c = h.put(*motion(0, dt))
            cam = h.k[n]
            h.activate(cam)
            m = Chase(*par)
            m.init(c)
            D = 0
            for i in range(1, 121):
                c = h.put(*motion(i, dt))
                h.update(cam, dt)
                P = m.tick(c, dt)
                t = m.target(c)
                d, q = cmp(n, (P, t, *look(P, t)), cam)
                D = max(D, d)
                if i in (1, 30, 120):
                    J.append(
                        dict(
                            cam=n,
                            dt=dt,
                            tick=i,
                            car=c.pos,
                            R=c.R,
                            v=c.v,
                            eye=q["eye"],
                            target=q["tgt"],
                            M=q["M"],
                            fov=q["fov"],
                        )
                    )
            print(f"{n} dt {dt:.4f} 120 ticks: max difference {D:.2e}")
            e.restore()
        e.save()
        c = h.put(*motion(0, dt))
        cam = h.k["Reverse Chase"]
        h.activate(cam)
        m = ReverseChase([0, 3.1, 5.85], [0, 1.6, 0.7], 4.0, 1.7)
        m.init(c)
        D = 0
        for i in range(1, 121):
            c = h.put(*motion(i, dt))
            h.update(cam, dt)
            P = m.tick(c, dt)
            t = m.target(c)
            d, q = cmp("rc", (P, t, *look(P, t)), cam)
            D = max(D, d)
            if i in (1, 30, 120):
                J.append(
                    dict(
                        cam="Reverse Chase",
                        dt=dt,
                        tick=i,
                        car=c.pos,
                        R=c.R,
                        v=c.v,
                        eye=q["eye"],
                        target=q["tgt"],
                        M=q["M"],
                        fov=q["fov"],
                    )
                )
        print(f"Reverse Chase dt {dt:.4f}: max difference {D:.2e}")
        e.restore()
        for n, off, tg, mz in (
            ("GAMEBONNET", [0, 1.5, -1.05], [0, 1.5, 10.0], True),
            ("Reverse Bonnet", [0, 1.4, 0.9], [0, 1.4, -10.0], False),
        ):
            e.save()
            c = h.put(*motion(40, dt))
            cam = h.k[n]
            h.activate(cam)
            h.update(cam, dt)
            P = hood(c, off, mz)
            t = add(c.centre(), c.rot(tg))
            M = c.R if mz else [mul(c.R[0], -1), c.R[1], mul(c.R[2], -1)]
            d, q = cmp(n, (P, t, *M), cam)
            print(f"{n} {d:.2e}")
            J.append(
                dict(
                    cam=n,
                    dt=dt,
                    car=c.pos,
                    R=c.R,
                    v=c.v,
                    eye=q["eye"],
                    target=q["tgt"],
                    M=q["M"],
                    fov=q["fov"],
                )
            )
            e.restore()
        # intro: car standing on the grid
        e.save()
        c = h.put([10.0, 2.0, 20.0], R(0.7, 0.03, 0.01), 0.0)
        cam = h.k["Programmed Intro"]
        h.activate(cam)
        P = add(c.centre(), c.rot(scale_offset(c, [0, 10.0, -20.0], False)))
        t = add(c.centre(), c.rot([0, 7.0, -5.0]))
        ct = 0
        D = 0
        i = 0
        while ct <= 3.0:
            h.update(cam, dt)
            m = Chase(*PAR["GAMECHASEA"])
            m.init(c)
            m.tick(c, dt)
            P = add(P, mul(sub(m.P, P), ct / 3.0 * 0.099))
            ct += dt
            i += 1
            if ct <= 3.0:
                t = add(t, mul(sub(m.target(c), t), ct / 3.0 * 0.099))
            d, q = cmp("intro", (P, t, *look(P, t)), cam)
            D = max(D, d)
            if i in (1, 30, 60, 90, 120, 180):
                J.append(
                    dict(
                        cam="Programmed Intro",
                        dt=dt,
                        tick=i,
                        camtime=ct,
                        car=c.pos,
                        R=c.R,
                        v=0,
                        eye=q["eye"],
                        target=q["tgt"],
                        M=q["M"],
                        fov=q["fov"],
                    )
                )
        print(f"Programmed Intro dt {dt:.4f}: {i} ticks, max difference {D:.2e}")
        J.append(
            dict(
                cam="Programmed Intro",
                dt=dt,
                tick=i,
                camtime=ct,
                car=c.pos,
                R=c.R,
                v=0,
                eye=q["eye"],
                target=q["tgt"],
                M=q["M"],
                fov=q["fov"],
            )
        )
        e.restore()
    # track camera: auto target spring + auto zoom
    trk = [o for o in h.cams if e.ru32(h.c.d(o) + 0xC) == 2][4]
    rec = e.ru32(h.c.d(trk) + 0x110)
    eye0 = e.rf32(rec, 3)
    lo, hi = e.rf32(rec + 0x3C, 2)
    dt = 1 / 60
    for zoom, shk in ((0, 0), (1, 0), (1, 1)):
        e.save()
        shake = e.ru32(h.c.d(trk) + 0xB8)

        def w0(i):
            return (
                [-eye0[0] + 25 + 20 * i * dt, eye0[1] - 6, eye0[2] + 30 - 6 * i * dt],
                R(1.3, 0, 0),
                20.9,
            )

        e.wu32(rec + 0x24, zoom)
        e.wu32(0x592620, 1)
        c = h.put(*w0(0))
        h.activate(trk)
        shk or e.w(shake + 0x14, bytes([0]))
        a = h.c.d(trk)
        V0 = list(e.rf32(a + 0x54, 3))
        s = Spring(tv_target(c), list(V0))
        D = F = 0
        sh = Shake(1)
        for i in range(1, 91):
            c = h.put(*w0(i))
            M = [list(e.rf32(a + 0x14 + 16 * j, 3)) for j in range(3)]
            h.update(trk, dt)
            q = h.pose(trk)
            P = [-eye0[0], eye0[1], eye0[2]]
            t = s.tick(add(tv_target(c), sh.tick(M, dt) if shk else [0.0] * 3), dt)
            f = (
                tv_fov(c, P, M[0], lo, hi)
                if zoom
                else 2 * math.atan(36 / (2 * e.rf32(rec + 0x18))) * 57.295780181884766
            )
            d, q = cmp("tv", (P, t, *look(P, t)), trk)
            D = max(D, d)
            F = max(F, abs(f - q["fov"]))
            if i in (1, 30, 90):
                J.append(
                    dict(
                        cam="track",
                        V0=V0,
                        zoom=zoom,
                        shake=shk,
                        name=e.r(a + 0x134, 32).split(b"\0")[0].decode(),
                        dt=dt,
                        tick=i,
                        car=c.pos,
                        R=c.R,
                        v=c.v,
                        eye=q["eye"],
                        target=q["tgt"],
                        M=q["M"],
                        fov=q["fov"],
                    )
                )
        print(
            f"track camera, zoom {zoom} ({lo * 57.2958:.1f}..{hi * 57.2958:.1f} deg), shake {shk}: max difference {D:.2e}, fov {F:.2e}"
        )
        e.restore()
    # cameras fixed to the car (GENERIC_CAR): the offset is turned into world axes first and THEN scaled per world axis (0x4d75e0)
    import camera_records as CR

    recs = CR.cameras(
        os.path.join(
            os.path.dirname(os.path.abspath(__file__)),
            "../../../game/3DDATA/MISC/3dobjdb.BIN",
        )
    )
    D = F = 0
    n = 0
    for o in h.cams:
        a = h.c.d(o)
        if e.ru32(a + 0xC) != 1:
            continue
        rec = e.ru32(a + 0x110)
        nm = e.r(a + 0x134, 32).split(b"\0")[0].decode()
        matches = [
            r
            for r in recs
            if r["name"] == nm
            and abs(r["dur"] - e.rf32(rec + 0x5C)) < 1e-4
            and all(
                abs(x - y) < 1e-3
                for x, y in zip(r["base"], e.rf32(rec, 7), strict=False)
            )
        ]
        best = 1e9
        for r in matches:
            e.save()
            h.activate(o)
            d1 = 0
            ct = 0.0
            e.w(e.ru32(a + 0xB8) + 0x14, bytes([0]))
            for i in range(1, 100):
                c = h.put(*motion(i, dt))
                h.update(o, dt)
                M, P, _ = CR.pose(r, ct)
                ct += dt
                eye = add(c.pos, scale_offset(c, c.rot(P), False))
                M2, _, fv = CR.pose(r, ct)
                q = h.pose(o)
                W = look(eye, q["tgt"]) if r["look"] else CR.mm(M2, c.R)
                d1 = max(
                    [d1]
                    + [
                        abs(x - y)
                        for u, v in zip((eye, *W), (q["eye"], *q["M"]), strict=False)
                        for x, y in zip(u, v, strict=False)
                    ]
                )
                fv = (
                    max(5.0, math.degrees(r["fmax"])) if r["zoom"] else math.degrees(fv)
                )
                d1 = max(d1, abs(fv - q["fov"]) * 0.01)
                if r["look"]:
                    d1 = max(
                        [d1]
                        + [
                            abs(x - y)
                            for x, y in zip(c.centre(), q["tgt"], strict=False)
                        ]
                    )
                if (
                    i == 60
                    and len(J) < 100
                    and nm in ("static", "crossover", "roof", "finish_cam")
                ):
                    J.append(
                        dict(
                            cam="car",
                            name=nm,
                            base=r["base"],
                            tick=i,
                            dt=dt,
                            car=c.pos,
                            R=c.R,
                            v=c.v,
                            eye=q["eye"],
                            M=q["M"],
                            fov=q["fov"],
                        )
                    )
            best = min(best, d1)
            e.restore()
        D = max(D, best)
        n += 1
        if best > 1e-3:
            print("  ", nm, best)
    print(f"{n} car cameras, 99 ticks each: max difference {D:.2e}")
    if "--json" in sys.argv:
        json.dump(J, open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=0)


if __name__ == "__main__":
    main()
