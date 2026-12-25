#!/usr/bin/env python3
"""Runs the formulas of docs/original/car-drivetrain.md (sections 5-10, 13) against the original functions on random states.
~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/car-drivetrain_check.py [N per car]     prints the worst relative error per output"""

import sys
import os
import random
import math
import importlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
V = importlib.import_module("car-drivetrain_vectors")
K = 6.2831855
W = 0.00019040366


def cl(x, a, b):
    return a if x < a else b if x > b else x


def sg(x):
    return -1.0 if x < 0 else 1.0


class Car:
    def __init__(s, e, st):
        f = e.rf32
        en, gb, su, br = (
            e.ru32(st + 0x2A4),
            e.ru32(st + 0x2A8),
            e.ru32(st + 0x294),
            e.ru32(st + 0x29C),
        )
        s.cut, s.ebr, s.mod, s.rough, s.peak, s.max, s.cap, s.idle = f(en + 0x1C, 8)
        s.tq = f(en + 0x3C, 18)
        s.mp, s.fm, s.fr = f(en + 0x84, 3)
        s.nt = e.r(en + 0x94, 1)[0]
        s.asp = e.ru32(en + 0x98)
        s.itm = f(en + 0xA4)
        s.mdf = f(en + 0xAC)
        s.I = s.fm * s.fr
        s.cs, s.cmax, s.ts, s.split = f(gb + 0x14, 4)
        s.diff, s.drive = e.ru32(gb + 0x28, 2)
        s.cnt = e.r(su + 0x14, 1)[0]
        s.mg = s.cnt - 2
        s.F = f(su + 0x20)
        s.dist = f(su + 0x50)
        s.g = lambda k: f(su + 0x20 + 4 * k) if k > 0 else f(su + 0x1C)
        s.brad, s.bfor = f(br + 0x1C, 2), f(br + 0x28, 2)
        s.ty = [
            (f(t + 0x28), f(t + 0x34), f(t + 0x3C), f(t + 0x40))
            for t in e.ru32(st + 0x2B4, 2)
        ]

    def curve(s, r):
        n = int(s.max * 0.001)
        i = int(cl(int(r * 0.001), 0, n - 1))
        y = s.tq[i] + (s.tq[i + 1] - s.tq[i]) * cl(r * 0.001 - i, 0, 1)
        return (
            s.tq[n] + (r - s.max) * 0.001 * (-300 - s.tq[n]) if r > s.max else y * s.mod
        )

    def engine(s, m, T):
        m["air"] = s.cap * 0.001 * m["rpm"] / 60
        if s.asp == 1:
            d = (
                T * (m["thr"] ** 2 * s.mp - m["pres"]) * 3
                if m["thr"] > 0.2 and m["eng"] > 0.5
                else -m["pres"]
            )
            m["pres"] = cl(m["pres"] + d, 0, s.mp)
            m["trpm"] = cl(m["trpm"] + T * m["pres"] * 8e5 * s.itm, 0, 1e5)
        elif s.asp == 2:
            m["pres"] = s.mp * m["rpm"] / s.max
        a = (
            max(m["thr"], (s.idle - m["rpm"]) / s.idle)
            if m["rpm"] <= s.idle
            else m["thr"]
        )
        m["fuel"] += T * cl(
            (m["air"] * 2.2675737e-05 * a - m["fuel"]) * 10, -s.mdf, s.mdf
        )
        if m["rpm"] > s.max * 0.97 and math.sin(m["crank"]) < 0.85:
            m["fuel"] *= s.cut
        m["eff"] += (
            T * ((m["fuel"] / m["air"] * 44100 if m["air"] > 0 else 0) - m["eff"]) * 50
        )
        if s.rough > 0 and m["gear"] != -1:
            m["crank"] += m["rpm"] * K / 60
            m["eff"] -= (
                math.sin(m["crank"] * 0.001)
                * s.rough
                * cl(1 - m["rpm"] / s.max, 0, 1)
                * (1 - m["thr"])
            )
        m["eff"] = cl(m["eff"], 0, 1)
        t = s.curve(m["rpm"]) * m["pw"]
        if s.asp:
            t *= s.nt * m["pres"] * 0.1 + 1
        if t > 0:
            t *= m["eff"]
        t -= m["load"] * 0.1 + max(
            (1 - m["thr"])
            * ((s.mg - abs(m["gear"])) * 0.1 + 1.4)
            * (m["rpm"] - s.idle)
            / s.idle
            * 60
            * s.ebr,
            0,
        )
        m["tq"] = 0 if abs(m["ve4"]) < 2.5 and t < 0 else t

    def clutch(s, m, T, hold):
        sl = m["cs"] * 0.01
        tgt = max(m["eff"] * s.max * (2 if m["gear"] == 0 or hold else 1), 0)
        w = m["ax"] * m["ratio"] if m["gear"] and not hold else tgt
        if not hold and abs(m["gear"]) == 1 and w < s.peak < tgt:
            m["eng"] = max((s.peak - tgt) / (w - tgt), 0.25)
        e = m["eng"] = cl(m["eng"], 0, 1)
        d = (
            (tgt - m["rpm"]) * 2
            if hold
            else cl((e + 1) * ((w - tgt) * e + tgt - m["rpm"]) * 10, -6000, 6000)
        )
        m["rpm"] = cl(m["rpm"] + T * d / s.I, 0, 20000)
        m["ctq"] = min(e * 4, 1) * min(m["tq"], s.cmax)
        m["load"] = max((min(m["tc"], s.cmax) - sl) * e + sl, 0)

    def decide(s, r, g, m, fy):
        if g == 0:
            return 0x80

        def P(q):
            return s.curve(q) * q * W

        now = P(r)
        lo = hi = -10000.0
        rl = 3.4e38
        if m["eng"] > 0.99 or m["hb"] > 0:
            if g >= 2:
                rl = r / s.g(g) * s.g(g - 1)
                lo = P(rl)
            if 1 <= g < s.mg:
                hi = P(r / s.g(g) * s.g(g + 1))
        if fy > 0:
            k = math.asin(min(fy, 1))
            lo *= 1 + 0.2 * k
            hi *= 1 - 0.2 * k
        if lo > now:
            return 0x100 if rl < s.peak and g >= 2 else 1
        return 0x80 if (hi > now or r > s.max * 0.95) and 1 <= g < s.mg else 1

    def gearbox(s, m, T, roll, contact, speed, fy, flags):
        x = sg(m["ax"]) * 0.01
        m["tg"] += T
        g = m["gear"]
        c0 = m["cs"] + T * m["ctq"] / s.I * 60
        l0 = abs(m["cs"] * x)
        e = m["eng"]
        if g:
            r = s.g(g) * s.F
            T1 = (m["ctq"] - x) * m["ratio"]
            c1 = m["ax"] * m["ratio"]
            L = abs(abs(roll) + x)
        else:
            r = s.F * s.F
            T1 = 0
            c1 = c0
            L = abs(x)
        m["tc"] = abs((L - l0) * e + l0)
        m["cs"] = max((c1 - c0) * e + c0, 0)
        e = 1 if e > 0 else 0
        m["axt"] = (T1 + x) * e - x
        m["ratio"] = ((r - s.F) * e + s.F) / (m["nitro"] * 0.2 + 1)
        if (m["eng"] == 0 or flags & 0x40) and m["tg"] >= s.cs:
            flags &= ~0x40
        if flags & 0x380:
            return flags & ~0x180
        d = s.decide(abs(m["ax"]) * m["ratio"], g, m, fy)
        if d & 0x80:
            d = 1 if m["eng"] < 1 or (g != 0 and contact != 3) else d
        elif contact == 2:
            d = 1
        if m["tg"] <= 2 * s.cs and g != -1:
            return flags
        if abs(speed) < 2:
            if g == -1:
                d |= 0x80 if m["brk"] > 0.1 else 0
            elif m["brk"] > 0.1:
                d = d & ~0x180 | 0x100
            if m["eng"] < 1:
                d = 1
        flags |= d
        if d != 1:
            flags |= 0x40
            m["tg"] = 0
        return flags


def main(n):
    e = V.E()
    e.save()
    random.seed(5)
    R = random.uniform
    bad = {}
    mis = 0
    N = 0

    def cmp(tag, a, b, scale=1.0):
        x = abs(a - b) / max(abs(b), scale)
        bad[tag] = max(bad.get(tag, 0), x)

    for i in range(6):
        for _ in range(n):
            m, st = V.car(e, i)
            c = Car(e, st)
            T = random.choice((0.0083, 0.0166))
            V.dt(e, T)
            ph = e.ru32(m)
            B = e.ru32(ph + 0x9C)
            g = random.randint(-1, c.mg)
            hold = random.random() < 0.15
            s = dict(
                thr=random.choice((0.0, 1.0, R(0, 1))),
                brk=random.choice((0.0, R(0, 1))),
                hb=random.choice((0.0, 0.0, R(0, 1))),
                eng=random.choice((1.0, 0.0, R(0, 1))),
                pres=R(0, c.mp) if c.asp else 0.0,
                trpm=R(0, 9e4),
                fuel=R(0, 2e-5),
                eff=R(0, 1),
                rpm=R(200, c.max * 1.1),
                crank=R(0, 5000),
                load=R(0, 900),
                cs=R(0, 7000),
                tc=R(0, 900),
                ax=R(-100, 1500),
                ratio=R(2, 12),
                tg=R(0, 1),
                pw=R(0.5, 1.2),
                nitro=random.choice((0.0, 0.0, 2.0)),
            )
            V.setm(e, m, gear=g, **s)
            ve4 = R(-5, 40)
            e.wf32(m + 0xE4, ve4)
            e.wf32(m + 0x78, 0.0)
            e.w(m + 0x12, bytes([hold]))
            e.w(m + 0xFC, b"\1")
            e.wf32(m + 0xB8, 0.0)
            M = {k: e.rf32(m + V.F[k]) for k in V.F}
            M["gear"] = g
            M["ve4"] = ve4
            V.engine(e, m)
            c.engine(M, T)
            [
                cmp("engine." + k, M[k], e.rf32(m + V.F[k]), sc)
                for k, sc in (
                    ("air", 1),
                    ("fuel", 1e-5),
                    ("eff", 1),
                    ("pres", 1),
                    ("trpm", 1000),
                    ("tq", 100),
                )
            ]
            M.update({k: e.rf32(m + V.F[k]) for k in V.F})
            V.clutch(e, m)
            c.clutch(M, T, hold)
            [
                cmp("clutch." + k, M[k], e.rf32(m + V.F[k]), sc)
                for k, sc in (("eng", 1), ("rpm", 100), ("ctq", 10), ("load", 10))
            ]
            M.update({k: e.rf32(m + V.F[k]) for k in V.F})
            roll = R(0, 900)
            e.wf32(m + 0xD0, roll)
            fl = random.choice((1, 1, 1, 0x41, 0x81))
            e.wu32(m + 4, fl)
            fy = R(-0.2, 0.3)
            e.wf32(0x8F25B4, fy)
            sp = R(-1, 6)
            e.wf32(st + 0x234, sp)
            w = (0, 1) if c.drive == 1 else (2, 3)
            con = random.choice((3, 3, 3, 1, 2))
            for k in w:
                e.w(B + 0x10C * k + 0xFC, bytes([con != 2]))
                e.w(B + 0x10C * k + 0x108, b"\0")
            if con == 1:
                e.w(B + 0x10C * w[1] + 0x108, b"\2")
            if hold:
                e.w(m + 0x12, b"\0")
                hold = False
            V.gearbox(e, m)
            f2 = c.gearbox(M, T, roll, con, sp, fy, fl)
            [
                cmp("gearbox." + k, M[k], e.rf32(m + V.F[k]), sc)
                for k, sc in (
                    ("axt", 10),
                    ("cs", 100),
                    ("tc", 10),
                    ("ratio", 1),
                    ("tg", 1),
                )
            ]
            got = e.ru32(m + 4) & 0xFFFF
            N += 1
            if got != f2 & 0xFFFF:
                mis += 1
                print(
                    "flags",
                    hex(fl),
                    "got",
                    hex(got),
                    "spec",
                    hex(f2 & 0xFFFF),
                    "gear",
                    g,
                    "con",
                    con,
                    "speed",
                    round(sp, 2),
                    {
                        k: round(M[k], 3)
                        for k in ("eng", "brk", "hb", "ax", "ratio", "tg")
                    },
                ) if mis < 6 else 0
            e.restore()
            # brakes and wheel step
            m, st = V.car(e, i)
            V.dt(e, T)
            b, hb, steer = (
                random.choice((0.0, 1.0, R(0, 1))),
                random.choice((0.0, 0.0, R(0, 1))),
                R(-0.5, 0.5),
            )
            gr = [random.random() < 0.8 for _ in range(4)]
            rp = [R(-50, 1500) for _ in range(4)]
            tr = [R(-3000, 3000) for _ in range(4)]
            dr = [R(-100, 900) for _ in range(4)]
            ratio = R(2, 12)
            axo = R(0, 900)
            Ws = [e.ru32(B + 0x100 + 0x10C * k) for k in range(4)]
            sf = [random.choice((1, 2, 3, 17)) for _ in range(4)]
            for k in range(4):
                e.wf32(Ws[k] + 0xC4, rp[k])
                e.wf32(Ws[k] + 0x98, tr[k])
                e.w(B + 0xFC + 0x10C * k, bytes([gr[k]]))
                e.w(B + 0x106 + 0x10C * k, bytes([sf[k]]))
            e.wf32(m + 0xD4, *dr)
            V.setm(
                e,
                m,
                steer=steer,
                gear=2,
                eng=1.0,
                ratio=ratio,
                rpm=5000.0,
                prev=5000.0,
                ax=axo,
            )
            e.hook(0x4FE350, lambda e: None, pop=12)
            e.call(0x50FED0, eax=m, stack=[e.f(b), e.f(hb), m + 0xBC, m + 0xB8])
            e.call(
                0x510270,
                eax=m,
                edx=m + 0xD4,
                ebx=m + 0xAC,
                ecx=m + 0xBC,
                stack=[m + 0xD0],
            )
            e.hooks.pop(0x4FE350)
            roll = rr = 0
            out = []
            for k in range(4):
                a = k > 1
                Rr, mm, iR, ro = c.ty[a]
                v = c.brad[a] * K * rp[k] / 60
                Lim = abs(v * mm / T + dr[k] * iR + tr[k])
                bal = 1 - c.dist if a else c.dist
                tb = (
                    cl(c.bfor[a] * bal * 2 * sg(v), -Lim, Lim) * b
                    if k < 2 or hb <= 0
                    else hb * sg(v) * 0.5 * Lim
                )
                if hb == 0:
                    tb *= 1 + (
                        -0.85 * steer if k == 0 else 0.85 * steer if k == 1 else 0
                    )
                cmp("brake.Tb", e.rf32(m + 0xBC + 4 * k), tb, 10)
                F = dr[k] * iR
                driven = c.drive == 3 or (c.drive == 1) == (k < 2)
                r = rp[k]
                if gr[k]:
                    F += tr[k]
                    w3 = r / 60
                    q = abs(w3**3)
                    rr = cl(
                        max(e.rf32(0x8F9574 + sf[k] * 0x24 + 0xC) * 0.1 * q + ro * q, 5)
                        * sg(r),
                        -1e5,
                        1e5,
                    )
                    stp = abs(-(Rr * K * w3) / T * mm - F)
                    rr = cl(rr, -stp, stp)
                else:
                    r = axo if driven else r - T * r
                r += T * (F - tb) / (abs(ratio * c.I) + mm) * 60 / (Rr * K)
                if driven:
                    roll += rr
                    r = cl(r, -abs(c.max / ratio), abs(c.max / ratio))
                else:
                    r = cl(r, -5000, 5000)
                out.append(r)
                cmp("wheel.rpm", e.rf32(Ws[k] + 0xC4), r, 10)
            ax = {
                1: (out[0] + out[1]) / 2,
                2: (out[2] + out[3]) / 2,
                3: max(out[0] + out[1], out[2] + out[3]) / 2,
            }[c.drive]
            cmp("wheel.axrpm", e.rf32(m + 0xAC), ax, 10)
            cmp("wheel.roll", e.rf32(m + 0xD0), roll, 10)
            cmp("wheel.ve4", e.rf32(m + 0xE4), c.ty[c.drive != 1][0] * K * ax / 60, 1)
            e.restore()
    print("cases", N, "shift word mismatches", mis)
    [print(f"{k:18s} {v:.2e}") for k, v in bad.items()]


main(int(sys.argv[1]) if len(sys.argv) > 1 else 60)
