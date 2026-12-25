#!/usr/bin/env python3
"""Every track's 3DOBJDB.BIN: camera-flash points of T_CUT_UP, SUNLIGHT / SPECULAR_REFLECTION records, translucent or prelit detail
objects, dynamic and always-tested object counts, placed objects drawn in the reflection picture, sector link types."""

import os
import struct
import collections
import importlib.util

P = os.path.dirname(os.path.abspath(__file__))


def mod(n, f):
    sp = importlib.util.spec_from_file_location(n, f"{P}/{f}")
    m = importlib.util.module_from_spec(sp)
    sp.loader.exec_module(m)
    return m


ci = mod("ci", "content-inventory_assets.py")
ce = mod("ce", "render-world_census.py")
rd, bininfo, INDEX = ci.rd, ci.bininfo, ci.INDEX


def roots(b):
    o = 0

    def u(n=1):
        nonlocal o
        v = struct.unpack_from(f"<{n}I", b, o)
        o += 4 * n
        return v if n > 1 else v[0]

    def rec(n, sz):
        nonlocal o
        v = [b[o + i * sz : o + i * sz + sz] for i in range(n)]
        o += n * sz
        return v

    def child():
        nonlocal o
        s = u()
        o += 28
        n = u()
        o += 8 * n
        return [s] + [x for _ in range(u() & 255) for x in child()]

    def cam():
        nonlocal o
        (n,) = struct.unpack_from("<I", b, o + 12)
        o += 108
        for _ in range(n):
            cam()

    ver = u()
    h = u((17 if ver == 17 else 18) - 1)
    out = {}
    for _ in range(h[0]):
        assert set(u(4)) == {0xFFFFFFFF}
        r = {}
        sid = u()
        r["lights"] = rec(u() & 63, 84)
        r["walls"] = rec(u(), 28)
        r["points"] = rec(u(), 12)
        r["refs"] = rec(u() & 255, 8)
        r["objs"] = rec(u() & 0xFFFF, 32)
        m = u()
        if m & 4:
            rec(u(), 28)
        if m & 2:
            u()
            [cam() for _ in range(u() & 255)]
        if m & 8:
            rec(u() & 255, 8)
        r["lod"] = [struct.unpack("<f", x)[0] for x in rec(u() & 255, 4)]
        u()
        u()
        rec(u() & 255, 4)
        r["slot"] = u()
        r["ctl"] = u(2)
        rec(u() & 255, 8)
        n = u() & 255
        r["mode"] = m
        r["kids"] = rec(n, 4) if m & 1 else [x for _ in range(n) for x in child()]
        out[sid] = r
    return out


if __name__ == "__main__":
    for t in sorted(
        {
            k.split("/")[2]
            for k in INDEX
            if k.startswith("3DDATA/TRACKS/") and k.endswith("/3DOBJDB.BIN")
        }
    ):
        N = bininfo(f"3DDATA/TRACKS/{t}/BININFO.BIN")
        R = roots(rd(f"3DDATA/TRACKS/{t}/3DOBJDB.BIN"))
        S = ce.slots(rd(f"3DDATA/TRACKS/{t}/3DOBJS.XBX"))
        nm = [s.upper() for s in N[0]]

        def g(s, R=R, nm=nm):
            return R.get(nm.index(s)) if s in nm else None

        lt = [x.upper() for x in N[6]]

        def L(r, lt=lt):
            return (
                [
                    dict(enumerate(lt)).get(struct.unpack_from("<I", x, 60)[0], "-")
                    for x in r["lights"]
                ]
                if r
                else []
            )

        cut, ob, sky = g(t + "_CUT_UP"), g(t + "_OBJECTS"), g("SKYDOME")
        if not cut:
            print(t, "no CUT_UP")
            continue
        c = collections.Counter()
        det = collections.Counter()
        far = 0
        for o in (ob or {"objs": []})["objs"]:
            s, length, f = struct.unpack_from("<IHH", o)
            k = {
                0xFFFF: "plain",
                0xFFFE: "detail",
                0xFFFD: "billboard",
                0xFFFC: "twosided",
            }.get(length, "dynamic")
            c[k] += 1
            c["reflected"] += f >> 1 & 1
            c["extra"] += f & 1
            if k == "detail":
                m = R[s]
                for q in [
                    m["slot"],
                    *(
                        x if isinstance(x, int) else struct.unpack("<I", x)[0]
                        for x in m["kids"]
                    ),
                ]:
                    if q < len(S):
                        det["prelit" if S[q][0][42] & 1 else "lit"] += 1
        print(
            t,
            "flash points",
            len(cut["points"]),
            "walls",
            len(cut["walls"]),
            "sectors",
            len(cut["objs"]),
            "sector links",
            dict(
                collections.Counter(
                    struct.unpack_from("<I", o, 4)[0] for o in cut["objs"]
                )
            ),
            "lights",
            lt,
            "in OBJECTS",
            L(ob),
            "in SKYDOME",
            L(sky),
            dict(c),
            "detail slots",
            dict(det),
        )
