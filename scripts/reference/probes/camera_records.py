#!/usr/bin/env python3
"""Cameras stored in the 3D models (GENERIC_CAR = TV cameras fixed to the car; tracks = track-side TV cameras), from 3dobjdb.BIN, and their pose at a time.
  camera_records.py FILE...           list     camera_records.py --check SNAPSHOT     (plus FILE...) compares every pose with the original's 0x4380e0 (venv python)
Named record (after the boundary groups): u32 shape id, u32 word58, u32 n, n name bytes, 22 u32: [0] animation group (ffffffff none), [1..14] record +0x1c..+0x50, [15..21] record +0..+0x18.
Animation groups: u32 curves, u32 keys, per group u32 number of curves, per curve {u16 keys, u8 weighted, u8 channel}, per key {time, value, in x, in y, out x, out y}."""

import struct
import sys
import os
import math


def U(b, o, n=1):
    return struct.unpack_from(f"<{n}I", b, o)


def F(b, o, n=1):
    return struct.unpack_from(f"<{n}f", b, o)


def names(path):
    p = os.path.join(os.path.dirname(path), "bininfo.BIN")
    b = open(p, "rb").read()
    return b


def groups(b):
    """find the animation block: header word 15 = number of groups"""
    ng = U(b, 60)[0]
    if not ng:
        return [], None
    import numpy as np

    w = np.frombuffer(b, "<u4", len(b) // 4).astype(np.int64)
    cs = np.concatenate([[0], np.cumsum(w)])
    i = np.arange(18, len(w) - 2 - ng)
    for o in (
        i[(cs[i + 2 + ng] - cs[i + 2] == w[i]) & (w[i] > 0) & (w[i] < 100000)] * 4
    ).tolist():
        nc, nk = U(b, o, 2)
        if not (0 < nc < 100000 and 0 < nk < 1000000) or o + 8 + 4 * (
            ng + nc
        ) + 24 * nk > len(b):
            continue
        sz = U(b, o + 8, ng)
        if sum(sz) != nc:
            continue
        p = o + 8 + 4 * ng
        cv = [struct.unpack_from("<HBB", b, p + 4 * i) for i in range(nc)]
        if sum(c[0] for c in cv) != nk:
            continue
        p += 4 * nc
        out = []
        i = 0
        for s in sz:
            g = []
            for c in cv[i : i + s]:
                g.append((c[2], c[1], [F(b, p + 24 * k, 6) for k in range(c[0])]))
                p += 24 * c[0]
            out.append(g)
            i += s
        return out, p
    return [], None


def cameras(path):
    b = open(path, "rb").read()
    g, p = groups(b)
    cand = [p] if p else []
    for q in cand:
        try:
            nb, ne = U(b, q, 2)
            if nb > 1000 or ne > 200000:
                continue
            q += 8
            tot = 0
            for _ in range(nb):
                n = U(b, q)[0]
                assert n < 5000
                q += 4 + 24 * n
                tot += n
            assert tot == ne
            nr, nn = U(b, q, 2)
            assert 0 < nr < 2000 and nn < 60000
            q += 8
            r = []
            for _ in range(nr):
                sid, w58, n = U(b, q, 3)
                assert n < 64
                nm = b[q + 12 : q + 12 + n].split(b"\0")[0].decode("latin1")
                q += 12 + n
                r.append(
                    dict(
                        shape=sid,
                        name=nm,
                        anim=U(b, q)[0],
                        look=U(b, q + 8)[0],
                        zoom=U(b, q + 12)[0],
                        fmin=F(b, q + 36)[0],
                        fmax=F(b, q + 40)[0],
                        base=F(b, q + 60, 7),
                    )
                )
                q += 88
            assert q == len(b) or not p
            [
                x.update(curves=g[x["anim"]] if x["anim"] != 0xFFFFFFFF else [])
                for x in r
            ]
            [
                x.update(dur=max((c[2][-1][0] for c in x["curves"]), default=0.0))
                for x in r
            ]
            return r
        except (AssertionError, struct.error, IndexError):
            continue
    return []


def curve(
    keys, t
):  # 0x438030 / 0x437f70 (coefficients 0x437e80): cubic Hermite, clamped outside; a key with both out-tangent values 0 is held
    if t < keys[0][0]:
        return keys[0][1]
    for k, n in zip(keys, keys[1:], strict=False):
        if t < n[0]:
            if k[4] == 0 and k[5] == 0:
                return k[1]
            T = n[0] - k[0]
            D = n[1] - k[1]
            m0 = k[5] / k[4] if k[4] else 5729578.0
            m1 = n[3] / n[2] if n[2] else 5729578.0
            x = t - k[0]
            if abs(T) < 1e-6:
                T = 1.0
            return (
                (
                    ((m0 + m1) * T - 2 * D) / T**3 * x
                    + (3 * D - 2 * m0 * T - m1 * T) / T**2
                )
                * x
                + m0
            ) * x + k[1]
    return keys[-1][1]


def mm(a, b):
    return [
        [sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)
    ]


def pose(r, t):
    """-> 3x3 rows (right, up, forward), position, horizontal field of view in radians. Channels 0..2 position, 3..5 rotation in degrees, 6 focal length in mm (36 mm film)"""
    v = list(r["base"])
    for ch, _, keys in r["curves"]:
        v[ch] = curve(keys, t)
    a, b, c = math.radians(v[3]), -math.radians(v[4]), -math.radians(v[5])
    sa, ca, sb, cb, sc, cc = (
        math.sin(a),
        math.cos(a),
        math.sin(b),
        math.cos(b),
        math.sin(c),
        math.cos(c),
    )
    RX = [[1, 0, 0], [0, ca, sa], [0, -sa, ca]]
    RY = [[cb, 0, -sb], [0, 1, 0], [sb, 0, cb]]
    RZ = [[cc, sc, 0], [-sc, cc, 0], [0, 0, 1]]
    Y180 = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]]
    return (
        ORDER(RX, RY, RZ, Y180),
        [-v[0], v[1], v[2]],
        0.0 if v[6] == 0 else 2 * math.atan(36 / (2 * v[6])),
    )


def ORDER(X, Y, Z, H):
    return mm(H, mm(mm(X, Y), Z))


def check(snap):
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from camera_lib import Emu, Cam

    global ORDER
    e = Emu(snap)
    c = Cam(e)
    live = [
        (e.r(c.d(o) + 0x134, 32).split(b"\0")[0].decode(), e.ru32(c.d(o) + 0x110))
        for o in c.walk(c.director(), 7)
    ]
    live = [x for x in live if x[1]]
    recs = [r for f in sys.argv[3:] for r in cameras(f)]
    out = e.alloc(64)

    def cmpall():
        w = 0
        n = 0
        for nm, p in live:
            m = [
                r
                for r in recs
                if r["name"] == nm
                and abs(r["dur"] - e.rf32(p + 0x5C)) < 1e-4
                and all(
                    abs(x - y) < 1e-3
                    for x, y in zip(r["base"], e.rf32(p, 7), strict=False)
                )
            ]
            if not m:
                print("no record", nm)
                continue
            best = []
            for r in m:
                d = 0
                for t in (0.0, 0.37, 1.1, 2.9, 7.7):
                    f = e.call(0x4380E0, eax=p, stack=[e.f(t), out]).st0
                    M, P, fv = pose(r, t)
                    d = max(
                        [d, abs(f - fv)]
                        + [
                            abs(a - b)
                            for i in range(3)
                            for a, b in zip(M[i], e.rf32(out + 16 * i, 3), strict=False)
                        ]
                        + [
                            abs(a - b)
                            for a, b in zip(P, e.rf32(out + 48, 3), strict=False)
                        ]
                    )
                best.append(d)
            w = max(w, min(best))
            n += 1
        return w, n

    print("max difference, cameras:", cmpall())


if __name__ == "__main__":
    if sys.argv[1] == "--check":
        check(sys.argv[2])
    else:
        for f in sys.argv[1:]:
            for r in cameras(f):
                print(
                    os.path.basename(os.path.dirname(f)),
                    r["shape"],
                    repr(r["name"]),
                    "look-at",
                    r["look"],
                    "zoom",
                    r["zoom"],
                    "fov %.1f..%.1f"
                    % (math.degrees(r["fmin"]), math.degrees(r["fmax"])),
                    "dur %.2f" % r["dur"],
                    "base",
                    *("%.3f" % x for x in r["base"]),
                    "weighted" if any(c[1] & 1 for c in r["curves"]) else "",
                )
