#!/usr/bin/env python3
"""Replay docs/original/physics-core-vectors.json with the port alone (no emulator, no game files; Python 3.13+): the template for a Rust test."""

import json
import os
import sys
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
s = importlib.util.spec_from_file_location("port", H + "/physics-core_port.py")
P = importlib.util.module_from_spec(s)
s.loader.exec_module(P)


class Mem:
    def __init__(m):
        m.o = {0x5948E0: 0x414C0C4A, 0x5948FC: 0x3D0F5C29, 0x5948D4: 0x3F800000}

    def u(m, a):
        return m.o.get(a, 0)

    def f(m, a):
        return P._F.unpack(P._I.pack(m.u(a)))[0]

    def b(m, a):
        return m.u(a & ~3) >> 8 * (a & 3) & 255

    def wu(m, a, v):
        m.o[a] = v

    def wf(m, a, v):
        m.o[a] = P._I.unpack(P._F.pack(v))[0]

    def wb(m, a, v):
        k = 8 * (a & 3)
        m.o[a & ~3] = m.u(a & ~3) & ~(255 << k) | v << k

    def put(m, a, v):
        [
            m.wu(a + 4 * i, int(x, 16))
            for i, x in enumerate([v] if isinstance(v, str) else v)
        ]

    def get(m, a, v):
        return (
            [f"{m.u(a + 4 * i):08x}" for i in range(len(v))]
            if isinstance(v, list)
            else f"{m.u(a):08x}"
        )


B, ST, PT, WH, SU, TY, C0 = 0x1000, 0x2000, 0x4000, 0x6000, 0x8000, 0x9000, P.CARS
bad = n = 0


def eq(m, a, v, what):
    global bad, n
    n += 1
    r = m.get(a, v)
    if [
        x if x != "80000000" else "00000000" for x in ([r] if isinstance(r, str) else r)
    ] != [
        x if x != "80000000" else "00000000" for x in ([v] if isinstance(v, str) else v)
    ]:
        bad += 1
        print("DIFF", what, r, v)


for v in json.load(
    open(
        sys.argv[1]
        if len(sys.argv) > 1
        else H + "/../../../docs/original/physics-core-vectors.json"
    )
):
    m = Mem()
    m.wu(B, 0x05 << 8 | 1 << 16)
    m.wu(B + 4, 14 << 8)
    m.wu(B + 0x2C, ST)
    m.wu(B + 0x34, ST + 0x580)
    m.wu(B + 0x38, ST)
    m.wu(B + 0x9C, PT)
    m.wu(C0 + 0x294, SU)
    m.wu(C0 + 0x2A0, 0xA000)
    m.put(0xA048, v["body_mass_scale"])
    [m.wf(B + 0x7C + 4 * i, 1.0) for i in range(4)]
    m.put(SU + 0x118, v["setup_mass"][0])
    m.put(SU + 0x128, v["setup_mass"][1])
    m.wu(C0 + 0x2AC, 0xB000)
    m.put(0xB018, v["material_factor"])
    for i, (k, xyz, q) in enumerate(v["mass_list"]):
        a = 0xC000 + 0x20 * i
        m.wu(a, k)
        m.put(a + 4, xyz)
        m.put(a + 0x14, q)
        m.wu(a + 0x18, a + 0x20 if i + 1 < len(v["mass_list"]) else 0)
    for i in range(3):
        m.put(ST + 16 * i, v["matrix"][i])
    for k, a in (
        ("position", 0x580),
        ("velocity", 0x5D0),
        ("ang_momentum", 0x4E0),
        ("force", 0x490),
        ("torque", 0x440),
    ):
        m.put(ST + a, v[k])
    m.put(B + 0xB8, v["linear_damping"])
    m.put(B + 0x5C, v["angular_damping"])
    for i, w in enumerate(v["wheels"]):
        c = PT + 0x10C * i
        W = WH + 0x200 * i
        ax = SU + (8 if i > 1 else 4)
        t = TY + 0x100 * i
        m.wu(c + 0x100, W)
        m.wu(C0 + 0x2B0 + 4 * i, t)
        m.put(c, w["local"])
        m.put(W + 0x40, w["anchor"])
        m.put(c + 0x74, w["normal"])
        m.wb(c + 0xFC, w["grounded"])
        for k, a in (
            ("v", W + 0x12C),
            ("x", W + 0x140),
            ("spring", W + 0xF0),
            ("damper", W + 0x118),
            ("K", ax + 0x84),
            ("D", ax + 0x90),
            ("L0", ax + 0x9C),
            ("inv_L0", ax + 0xA8),
            ("min_ext", ax + 0xB4),
            ("max_ext", ax + 0xC0),
            ("radius", t + 0x28),
            ("tyre_mass", t + 0x34),
            ("tyre_inv_mass", t + 0x38),
        ):
            m.put(a, w[k])
    P.mass_properties(m, B, 0xC000)
    o = v["out_mass"]
    eq(m, B + 0x10, o["mass"], "mass")
    eq(m, B + 0x14, o["inv_mass"], "inv")
    eq(m, B + 0x3C, o["cg"], "cg")
    for i in range(3):
        eq(m, ST + 0x280 + 16 * i, o["inertia"][i], "I")
        eq(m, ST + 0x2C0 + 16 * i, o["inv_inertia"][i], "Iinv")
    P.prologue(m, B, 0)
    o = v["out_prologue"]
    eq(m, B + 0x6C, o["cg_world"], "cg_world")
    eq(m, B + 0x1C, o["heading"], "heading")
    eq(m, B + 0x8C, v["w_latched"], "w latched")
    eq(m, ST + 0x530, o["w"], "w")
    P.step_car(m, B, P._F.unpack(P._I.pack(int(v["dt"], 16)))[0])
    o = v["out"]
    for k, a in (
        ("position", 0x580),
        ("velocity", 0x5D0),
        ("ang_momentum", 0x4E0),
        ("w", 0x530),
    ):
        eq(m, ST + a, o[k], k)
    for i in range(3):
        eq(m, ST + 16 * i, o["matrix"][i], "matrix")
        eq(m, ST + 0x300 + 16 * i, o["inv_world_inertia"][i], "Iw")
    for i, w in enumerate(o["wheels"]):
        c = PT + 0x10C * i
        W = WH + 0x200 * i
        eq(m, c + 4, w["y"], "y")
        eq(m, W + 0x12C, w["v"], "v")
        eq(m, W + 0x140, w["x"], "x")
        eq(m, W + 0xF0, w["spring0"], "s")
        eq(m, W + 0x118, w["damper0"], "d")
print(n, "groups compared,", bad, "differ")
sys.exit(bad > 0)
