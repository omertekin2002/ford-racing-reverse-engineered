#!/usr/bin/env python3
"""Reference port of the ground mesh query (463300 tree build, 4676b0 query) checked against the original on a snapshot.
venv python collision_ground.py [snapshot]: rebuilds every cell's quadtree and compares it with the one in memory, then random queries
(fresh cache, and a cache kept over several queries) against 4676b0."""

import sys
import os
import struct
import random
import math

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from collision_port import S, f, cross

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")


# The x87 also chops every f64 operation. Nearest f64 is not enough here: a flat triangle's normal is (0, 0.99999994, 0), not (0, 1, 0).
def _z(r, err):
    return (
        math.nextafter(r, 0.0) if err and r and (err < 0) == (r > 0) else r
    )  # err = exact result - r


def add(a, b):
    r = a + b
    t = r - a
    return _z(r, (a - (r - t)) + (b - t))


def mul(a, b):
    r = a * b
    return _z(r, math.fma(a, b, -r))


def div(a, b):
    r = a / b
    e = -math.fma(r, b, -a)
    return _z(r, e if b > 0 else -e)


def root(a):
    r = math.sqrt(a)
    return _z(r, -math.fma(r, r, -a))


def norm(v):
    length = S(root(add(add(v[0] * v[0], v[1] * v[1]), v[2] * v[2])))
    return [S(mul(x, div(1.0, length))) for x in v] if length > 0 else [0.0, 0.0, 0.0]


class Tree:
    """parts: [(vertices [(x, y, z)], strips [[i, ..]])] of the ground parts (flag word & 0x200) in file order; box: (min x, max x, min z, max z) of the model"""

    def __init__(t, parts, box):
        t.parts = parts
        t.box = tuple(box)
        t.root = [0, [], [None] * 4]
        for p, (_vs, strips) in enumerate(parts):
            for si, s in enumerate(strips):
                for i in range(len(s) - 2):
                    if s[i] != s[i + 1] and s[i] != s[i + 2] and s[i + 2] != s[i + 1]:
                        t.insert(t.root, t.box, (p, si, i))

    def pts(t, tri):
        p, s, i = tri
        v, st = t.parts[p]
        return [v[k] for k in st[s][i : i + 3]]

    @staticmethod
    def quad(b, q):  # bit 0: the lower x half, bit 1: the lower z half
        mx = S((b[1] + b[0]) * 0.5)
        mz = S((b[3] + b[2]) * 0.5)
        return ((b[0], mx) if q & 1 else (mx, b[1])) + (
            (b[2], mz) if q & 2 else (mz, b[3])
        )

    @staticmethod
    def over(
        b, P
    ):  # false only when all 3 vertices lie strictly outside one side of the box
        c = 15
        for x, _, z in P:
            c &= (1 if x < b[0] else 4 if x > b[1] else 0) | (
                2 if z < b[2] else 8 if z > b[3] else 0
            )
        return not c

    def insert(t, n, b, tri):
        P = t.pts(tri)
        stop = n[0] >= 5
        quads = [t.quad(b, q) for q in range(4)]
        if not stop and all(t.over(q, P) for q in quads):
            stop = sum(t.over(t.quad(q, k), P) for q in quads for k in range(4)) >= 5
        if stop:
            n[1].insert(0, tri)
            return  # the last one inserted is tested first
        for q in range(4):
            if t.over(quads[q], P):
                if n[2][q] is None:
                    n[2][q] = [n[0] + 1, [], [None] * 4]
                t.insert(n[2][q], quads[q], tri)

    def inside(t, tri, x, z):  # 463dd0; x, z relative to the cell's position
        a, b, c = [(S(p[0] - x), S(p[2] - z)) for p in t.pts(tri)]
        if tri[2] & 1:
            a, b = (
                b,
                a,
            )  # every second triangle of a strip has the other winding; counted per strip
        return all(
            q[0] * S(p[1] - q[1]) - S(p[0] - q[0]) * q[1] >= 0
            for p, q in ((a, b), (c, a), (b, c))
        )

    def find(t, x, z):
        n, b = t.root, t.box
        while n:
            for tri in n[1]:
                if t.inside(tri, x, z):
                    return tri
            q = (x < S((b[0] + b[1]) * 0.5)) | (z < S((b[2] + b[3]) * 0.5)) << 1
            b = t.quad(b, q)
            n = n[2][q]

    def plane(t, tri, x, z):  # height relative to the cell, unit normal
        v0, v1, v2 = t.pts(tri)

        def d(p, q):
            return [S(p[i] - q[i]) for i in range(3)]

        n = norm(
            cross(d(v1, v2), d(v0, v1)) if tri[2] & 1 else cross(d(v0, v2), d(v1, v0))
        )
        q = add(-mul(v0[0] - x, n[0]), -mul(v0[2] - z, n[2]))
        return S(add(v0[1], -div(q, n[1]))), n


def order(x, z, x0, z0, size):  # cells searched, in order
    ix, iz = int((x - x0) * (1 / size)), int((z - z0) * (1 / size))
    dx = S(x - x0 - (ix * size + 0.5 * size))
    dz = S(z - z0 - (iz * size + 0.5 * size))
    sx = -1 if dx < 0 else 1
    sz = -1 if dz < 0 else 1
    a, b, c, d = (ix, iz), (ix + sx, iz), (ix + sx, iz + sz), (ix, iz + sz)
    return [a, b, c, d] if abs(dz) < abs(dx) else [a, d, c, b]


class Mesh:
    """trees: {(ix, iz): (Tree, cell position)}. cache: dict(cell, tri, y, n), kept per contact point"""

    def __init__(m, trees, x0, z0, size):
        m.t, m.g = trees, (x0, z0, size)

    def query(m, x, z, cache=None):  # -> (hit, y, normal)
        x, z = f(x), f(z)
        cache = {} if cache is None else cache
        for c in order(x, z, *m.g):
            if c not in m.t:
                continue
            t, p = m.t[c]
            lx, lz = S(x - p[0]), S(z - p[2])
            tri = (
                cache.get("tri") if cache.get("cell") == c else None
            )  # the cached triangle only when its own cell comes up
            if tri is None or not t.inside(tri, lx, lz):
                tri = t.find(lx, lz)
            if tri is not None:
                y, n = t.plane(tri, lx, lz)
                cache.update(cell=c, tri=tri, y=y, n=n)
                return True, y, n
        cache["cell"] = None
        return False, cache.get("y", 0.0), cache.get("n", [0.0, 0.0, 0.0])


def load(e, w):
    """cells of a snapshot -> {(ix, iz): (Tree, position, address)}; w: collision_walls"""
    g = w.grid(e)
    out = {}
    for iz in range(g["nz"]):
        for ix in range(g["nx"]):
            c = w.cell(e, g, ix, iz)
            if not c or not e.ru32(c + 0x34):
                continue
            t = e.ru32(c + 0x34)
            n = e.ru32(t + 4)
            arr = e.ru32(t + 0x10)
            parts = []
            for i in range(n):
                part, vp, _, sp = e.ru32(arr + 16 * i, 4)
                nv, ns = struct.unpack("<2H", e.r(part + 4, 4))
                assert e.r(part + 1, 1)[0] & 2
                vs = [e.rf32(vp + 12 * k, 3) for k in range(nv)]
                st = []
                for _ in range(ns):
                    k = struct.unpack("<H", e.r(sp, 2))[0]
                    st.append(struct.unpack(f"<{k}H", e.r(sp + 2, 2 * k)))
                    sp += 2 + 2 * k
                parts.append((vs, st))
            out[ix, iz] = (
                Tree(parts, e.rf32(t + 0x1C, 4)),
                e.rf32(e.ru32(c + 4) + 0x40, 3),
                t,
            )
    return g, out


if __name__ == "__main__":
    from emu import Emu
    import collision_walls as w

    e = Emu(
        sys.argv[1] if len(sys.argv) > 1 else R + "/artifacts/reference/snap_race0",
        fpcw=0x1E7F,
    )
    g, cells = load(e, w)
    bad = nodes = 0
    for (
        t,
        _,
        a,
    ) in cells.values():  # the flattened tree: node {u16 count, first; u16 child[4]}, triangle {u8 part, u8 i, .., u32 strip}
        na, ta, pa = e.ru32(a + 0x18), e.ru32(a + 0x14), e.ru32(a + 0x10)
        start = {}
        for p, (_, st) in enumerate(t.parts):
            q = e.ru32(pa + 16 * p + 12) + 2
            for si, s in enumerate(st):
                start[p, si] = q
                q += 2 + 2 * len(s)
        stack = [(t.root, a + 0x2C)]
        while stack:
            n, ad = stack.pop()
            nodes += 1
            k, first, *ch = struct.unpack("<2H4H", e.r(ad, 12))
            got = [
                struct.unpack("<BB2xI", e.r(ta + 8 * (first + i), 8)) for i in range(k)
            ]
            want = [(p, i, start[p, s]) for p, s, i in n[1]]
            bad += got != want
            for q in range(4):
                bad += (n[2][q] is None) != (ch[q] == 0xFFFF)
                if n[2][q] and ch[q] != 0xFFFF:
                    stack.append((n[2][q], na + 12 * ch[q]))
    print("cells", len(cells), "nodes", nodes, "nodes that differ", bad)
    M = Mesh({k: v[:2] for k, v in cells.items()}, g["x0"], g["z0"], g["size"])
    OUT = e.alloc(64)
    C = e.alloc(64)
    rnd = random.Random(3)
    diff = hits = multi = 0
    ks = list(cells)
    for i in range(6000):
        if i % 20 == 0:
            e.w(C, bytes(64))
            cache = {}
            c = rnd.choice(ks)
            x, z = [
                g[o] + (c[j] + rnd.random()) * g["size"]
                for j, o in enumerate(("x0", "z0"))
            ]
        else:
            x += rnd.uniform(-3, 3)
            z += rnd.uniform(-3, 3)
        e.wu32(C, e.ru32(0x58FD44))
        r = e.call(
            0x4676B0, stack=[e.f(x), e.f(0.0), e.f(z), 0, OUT + 32, OUT + 16, OUT, C]
        ).eax
        h, y, n = M.query(x, z, cache)
        hits += h
        diff += (bool(r), e.rf32(OUT + 16), *e.rf32(OUT, 3)) != (h, y, *n)
        multi += (
            h
            and sum(
                t.find(S(f(x) - p[0]), S(f(z) - p[2])) is not None
                for k in order(f(x), f(z), *M.g)
                if k in M.t
                for t, p in [M.t[k]]
            )
            > 1
        )
    print(
        "queries 6000, on the mesh",
        hits,
        "in more than one cell mesh",
        multi,
        "results that differ",
        diff,
    )
