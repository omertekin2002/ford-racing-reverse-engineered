#!/usr/bin/env python3
"""Emulator experiments on the whole substep (snapshot race0): call order, discarded water force, prop step, vectors.
physics-core_step.py order | water | prop | vectors OUT.json"""

import sys
import os
import struct
import random
import json
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
sys.argv, av = [sys.argv[0]], sys.argv[1:]


def mod(n):
    s = importlib.util.spec_from_file_location(n.replace("-", "_"), f"{H}/{n}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


C = mod("physics-core_check")
P = C.P
Emu = C.Emu
NM = {}
for line in open(H + "/../../../docs/original/names.tsv"):
    p = line.rstrip("\n").split("\t")
    if len(p) > 1:
        NM[int(p[0], 16)] = p[1]
e = Emu(C.SNAP, fpcw=0x1E7F)
cars = [b for b in C.bodies(e) if e.r(b + 1, 1)[0] == 5]
FN = [
    0x4FD070,
    0x501B50,
    0x501E30,
    0x5068A0,
    0x4FD5E0,
    0x5018F0,
    0x502760,
    0x4FF9D0,
    0x504FF0,
    0x503830,
    0x4FF090,
    0x4FF7D0,
    0x4FE210,
    0x500990,
    0x4FE520,
    0x4FED90,
    0x4FE7A0,
    0x4FF910,
    0x4F9BE0,
    0x4FDBF0,
    0x501580,
    0x4FCB90,
    0x50C910,
]


def trace(on):
    seq = []

    def blk(u, a, n, _):
        if a in FN:
            seq.append((a, e.reg("eax")))

    if on:
        import unicorn

        e.u.hook_add(unicorn.UC_HOOK_BLOCK, blk)
    return seq


def substep(k=0):
    e.call(0x4FD070, eax=k)
    e.call(0x4FD5E0, eax=k, edx=1)
    e.call(0x50C910, eax=k)


def pose(b):
    p = e.ru32(b + 0x2C)
    return e.r(p, 0x30), e.r(p + 0x4E0, 16), e.r(p + 0x580, 16), e.r(p + 0x5D0, 16)


if av[0] == "order":
    s = trace(1)
    substep()
    last = None
    n = 0
    out = []
    for a, _x in s:
        t = f"{a:06x} {NM.get(a, '')}"
        if out and out[-1][0] == t:
            out[-1][1] += 1
        else:
            out.append([t, 1])
    print("\n".join(f"{t} x{n}" for t, n in out[:400]))
elif av[0] == "water":
    r = []
    for ty in (None, 29, 31):
        e.save()
        hits = []
        import unicorn

        if ty:  # fixed surface id seen by the drag code only
            tab = e.alloc(0x24)
            e.hook(0x523670, lambda e, tab=tab: tab)
            e.wu32(tab + 4, ty)
            e.wf32(tab + 0x10, 0.95)
        else:
            tab0 = e.alloc(0x24)
            e.hook(0x523670, lambda e, tab0=tab0: tab0)
            e.wu32(tab0 + 4, 14)
            e.wf32(tab0 + 0x10, 0.95)

        def blk(u, a, n, _, hits=hits):
            if a == 0x4FE350:
                hits.append(e.ru32(e.reg("esp") + 8) & 255)

        h = e.u.hook_add(unicorn.UC_HOOK_BLOCK, blk)
        [e.wf32(e.ru32(b + 0x2C) + 0x5D0, 5.0, 0.0, 5.0) for b in cars]
        e.call(0x4FD070, eax=0)
        e.call(0x4FD5E0, eax=0, edx=1)
        e.u.hook_del(h)
        r.append([pose(b) for b in cars])
        print(
            "surface",
            ty,
            "add_force calls by part id",
            {i: hits.count(i) for i in sorted(set(hits))},
        )
        e.hooks.pop(0x523670)
        e.restore()
    print(
        "state after the substep identical to the dry run:",
        r[0] == r[1] == r[2],
        " accumulators cleared",
    )
elif av[0] == "prop":
    R = random.Random(3)
    st = {}
    miss = set()
    for _k in range(300):
        e.save()
        e.hook(0x40A860, lambda e: 0)
        b = e.alloc(0xBC)
        p = e.alloc(0x1B0)
        e.w(b, bytes(0xBC))
        e.w(p, bytes(0x1B0))
        e.w(b, bytes([20, R.randint(1, 4), 1, 1, 0, 0]))
        e.wu32(b + 0x2C, p, p + 0x190, p + 0x180, p)
        e.wf32(b + 0x7C, *(R.uniform(0.5, 2) for _ in range(4)))
        e.wf32(b + 0xB8, 1.0)
        e.wf32(b + 0x5C, 1.0, 1.0, 1.0, 0.0)
        nodes = [e.alloc(0x1C) for _ in range(4)]
        e.w(P.CARS + 0x31C * 20, bytes(0x31C))
        for i, n in enumerate(nodes):
            e.wu32(n, 0)
            e.wf32(
                n + 4, *(R.uniform(-0.5, 0.5) for _ in range(3)), 0.0, R.uniform(1, 40)
            )
            e.wu32(n + 0x18, nodes[i + 1] if i < 3 else 0)
        A = P.ortho([[R.uniform(-1, 1) for _ in range(3)] for _ in range(3)])
        for i in range(3):
            e.wf32(p + 16 * i, *A[i], 0.0)
        e.wf32(p + 0x180, *(R.uniform(-900, 900) for _ in range(3)), 0.0)
        for a, s in ((0x190, 20), (0x160, 30), (0x140, 500), (0x150, 900)):
            e.wf32(p + a, *(R.uniform(-s, s) for _ in range(3)), 0.0)
        e.wf32(b + 0x8C, *(R.uniform(-9, 9) for _ in range(3)), 0.0)
        m = C.Mem(e)
        P.mass_properties(m, b, nodes[0])
        e.call(0x500B60, eax=b, edx=nodes[0])
        C.compare(e, m, b, "mass", st)
        m = C.Mem(e)
        dt = P.S(0.0166)
        P.step_prop(m, b, dt)
        rg = C.regions(e, b)
        be = {a: struct.unpack(f"<{z // 4}I", e.r(a, z)) for _, a, z in rg}
        e.call(0x4FF7D0, eax=b, stack=[e.f(dt)])
        C.compare(e, m, b, "step 4ff7d0", st)
        miss |= set(C.unwritten(e, m, b, be))
        e.restore()
    for k, (n, bad, u, w) in st.items():
        print(k, n, "values", bad, "differ", u, "ulp", w)
    print("original only", sorted(miss))
elif av[0] == "vectors":
    R = random.Random(11)
    out = []
    gf = e.ru32(0x5917B4)

    def hx(a, n):
        return [f"{x:08x}" for x in e.ru32(a, n)] if n > 1 else f"{e.ru32(a):08x}"

    e.hook(0x5082E0, lambda e: 0)
    e.hook(0x40A860, lambda e: 0)
    for case in range(12):
        b = cars[case % len(cars)]
        p = e.ru32(b + 0x2C)
        e.save()
        i0 = e.r(b, 1)[0]
        c0 = P.CARS + 0x31C * i0
        stp = e.ru32(c0 + 0x294)
        dt = P.S(R.choice([0.0083, 0.0166, 0.01664999]))
        if case >= 2:

            def j(a, n, s):
                return [
                    e.wf32(a + 4 * i, e.rf32(a + 4 * i) + R.uniform(-s, s))
                    for i in range(n)
                ]

            j(p + 0x5D0, 3, 20)
            j(p + 0x4E0, 3, 2000)
            j(p + 0x440, 3, 6000)
            j(p + 0x490, 3, 9000)
            A = P.ortho(
                [
                    [
                        e.rf32(p + 16 * i + 4 * k) + R.uniform(-0.3, 0.3)
                        for k in range(3)
                    ]
                    for i in range(3)
                ]
            )
            [e.wf32(p + 16 * i, *A[i]) for i in range(3)]
            for i in range(4):
                c = e.ru32(b + 0x9C) + 0x10C * i
                w = e.ru32(c + 0x100)
                e.w(c + 0xFC, bytes([R.random() < 0.6]))
                j(c + 4, 1, 0.12)
                j(w + 0x12C, 1, 1)
                j(w + 0xF0, 1, 2000)
                j(w + 0x118, 1, 900)
        e.call(0x500B60, eax=b, edx=e.ru32(c0 + 0x2C0))
        [e.hook(x, lambda e: 0, pop=4) for x in (0x501E30, 0x501B50)]
        e.call(0x4FD070, eax=0)
        [e.hooks.pop(x) for x in (0x501E30, 0x501B50)]
        nd = e.ru32(c0 + 0x2C0)
        ml = []
        while nd:
            ml.append([e.ru32(nd), hx(nd + 4, 3), hx(nd + 0x14, 1)])
            nd = e.ru32(nd + 0x18)
        v = dict(
            case=case,
            dt=f"{e.f(dt):08x}",
            state=4,
            mass_list=ml,
            setup_mass=[hx(stp + 0x118, 3), hx(stp + 0x128, 1)],
            body_mass_scale=hx(e.ru32(c0 + 0x2A0) + 0x48, 1),
            material_factor=hx(e.ru32(c0 + 0x2AC) + 0x18, 1),
            linear_damping=hx(b + 0xB8, 1),
            angular_damping=hx(b + 0x5C, 3),
            w_latched=hx(b + 0x8C, 3),
            matrix=[hx(p + 16 * i, 3) for i in range(3)],
            position=hx(p + 0x580, 3),
            velocity=hx(p + 0x5D0, 3),
            ang_momentum=hx(p + 0x4E0, 3),
            force=hx(p + 0x490, 3),
            torque=hx(p + 0x440, 3),
            wheels=[],
            out_mass=dict(
                mass=hx(b + 0x10, 1),
                inv_mass=hx(b + 0x14, 1),
                cg=hx(b + 0x3C, 3),
                inertia=[hx(p + 0x280 + 16 * i, 3) for i in range(3)],
                inv_inertia=[hx(p + 0x2C0 + 16 * i, 3) for i in range(3)],
            ),
            out_prologue=dict(
                cg_world=hx(b + 0x6C, 3), heading=hx(b + 0x1C, 1), w=hx(p + 0x530, 3)
            ),
        )
        for i in range(4):
            c = e.ru32(b + 0x9C) + 0x10C * i
            w = e.ru32(c + 0x100)
            ax = stp + (8 if i > 1 else 4)
            ty = e.ru32(c0 + 0x2B0 + 4 * i)
            v["wheels"].append(
                dict(
                    local=hx(c, 3),
                    anchor=hx(w + 0x40, 3),
                    normal=hx(c + 0x74, 3),
                    grounded=e.r(c + 0xFC, 1)[0],
                    v=hx(w + 0x12C, 1),
                    x=hx(w + 0x140, 1),
                    spring=hx(w + 0xF0, 1),
                    damper=hx(w + 0x118, 1),
                    K=hx(ax + 0x84, 1),
                    D=hx(ax + 0x90, 1),
                    L0=hx(ax + 0x9C, 1),
                    inv_L0=hx(ax + 0xA8, 1),
                    min_ext=hx(ax + 0xB4, 1),
                    max_ext=hx(ax + 0xC0, 1),
                    radius=hx(ty + 0x28, 1),
                    tyre_mass=hx(ty + 0x34, 1),
                    tyre_inv_mass=hx(ty + 0x38, 1),
                )
            )
        m = C.Mem(e)
        P.step_car(m, b, dt)
        e.wu32(gf + 0xC10, 4)
        e.call(0x4FF090, eax=b, stack=[e.f(dt)])
        s = {}
        C.compare(e, m, b, "x", s)
        assert s["x"][1] == 0, s
        v["out"] = dict(
            matrix=[hx(p + 16 * i, 3) for i in range(3)],
            position=hx(p + 0x580, 3),
            velocity=hx(p + 0x5D0, 3),
            ang_momentum=hx(p + 0x4E0, 3),
            w=hx(p + 0x530, 3),
            mean_velocity_dt=hx(b + 0x4C, 3),
            inv_world_inertia=[hx(p + 0x300 + 16 * i, 3) for i in range(3)],
            wheels=[
                dict(
                    y=hx(c + 4, 1),
                    v=hx(w + 0x12C, 1),
                    x=[f"{q:08x}" for q in e.ru32(w + 0x140, 5)][:4],
                    spring0=hx(w + 0xF0, 1),
                    damper0=hx(w + 0x118, 1),
                )
                for c, w in (
                    (
                        e.ru32(b + 0x9C) + 0x10C * i,
                        e.ru32(e.ru32(b + 0x9C) + 0x10C * i + 0x100),
                    )
                    for i in range(4)
                )
            ],
        )
        out.append(v)
        e.restore()
    json.dump(out, open(av[1], "w"), separators=(",", ":"))
    print(len(out), "vectors", os.path.getsize(av[1]))
