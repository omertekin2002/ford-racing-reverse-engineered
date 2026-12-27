#!/usr/bin/env python3
"""Runs the formulas of docs/original/car-drivetrain.md sections 4 (pedals), 13.1 (split), 13.3 (load for sound, body drag), 13.4 (TC/ABS), 13.5 (placing) against the
original functions on random states (snapshot snap_race0, fpcw 0x1e7f).
  ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/car-drivetrain_check2.py [N per car]"""

import sys
import os
import random
import importlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
V = importlib.import_module("car-drivetrain_vectors")
K = 6.2831855
I60 = 0.016666668


def cl(x, a, b):
    return a if x < a else b if x > b else x


def sg(x):
    return -1.0 if x < 0 else 1.0


def s8(b):
    return b - 256 if b > 127 else b


def main(n):
    e = V.E()
    e.save()
    random.seed(9)
    R = random.uniform
    bad = {}
    mis = {}

    def cmp(t, a, b, sc=1.0):
        bad[t] = max(bad.get(t, 0), abs(a - b) / max(abs(b), sc))

    def eq(t, a, b):
        mis.setdefault(t, 0)
        if a != b:
            mis[t] += 1
            if mis[t] < 4:
                print(t, "original", a, "spec", b)

    e.hook(0x497210, lambda e: None)
    e.hook(0x497230, lambda e: None)
    e.hook(0x497250, lambda e: None)
    for i in range(6):
        for _ in range(n):
            # ---- pedals
            m, st = V.car(e, i)
            f = e.rf32
            T = random.choice((0.0083, 0.0166))
            V.dt(e, T)
            ph = e.ru32(m)
            body = e.ru32(ph + 0x2C)
            ent = e.ru32(e.ru32(ph + 0xC) + 4)
            en, gb, su, br = (e.ru32(st + o) for o in (0x2A4, 0x2A8, 0x294, 0x29C))
            ctl = random.choice((1, 5, 5, 5))
            auto = random.random() < 0.5 or ctl == 1
            e.call(0x4A1320)
            e.wu32(ent + 0x11C, ctl)
            e.hook(0x4A1320, lambda e, a=auto: int(a))
            e.wu32(e.ru32(0x595260) + 0xC, 0)
            fl = (
                random.choice((0, 8, 16, 24))
                | random.choice((0, 0, 0x20, 0x60, 0x40))
                | random.choice((0, 0, 0x80, 0x100, 0x180))
            )
            w = e.alloc(4) if _ == 0 and i == 0 else main.w
            main.w = w
            e.wu32(w, fl)
            v = dict(
                accT=R(0, 1),
                brkT=R(0, 1),
                axis=random.choice((0.0, R(-1, 1))),
                acc=R(0, 1),
                brk=R(0, 1),
                accA=random.choice((0.0, R(0, 1))),
                brkA=random.choice((0.0, R(0, 1))),
                thr=random.choice((0.0, R(0, 1))),
                b=random.choice((0.0, R(0, 1))),
                hb=R(0, 1),
                eng=R(0, 1),
                steer=R(-1, 1),
                ve4=R(-5, 5),
            )
            orig = dict(
                accT=0x14,
                brkT=0x18,
                axis=0x1C,
                acc=0x20,
                brk=0x24,
                accA=0x28,
                brkA=0x2C,
                thr=0x30,
                b=0x34,
                hb=0x38,
                eng=0x3C,
                steer=0x44,
                ve4=0xE4,
            )
            for k, x in v.items():
                e.wf32(m + orig[k], x)
            v = {k: f(m + orig[k]) for k in orig}
            hold = random.random() < 0.15
            e.w(m + 0x12, bytes([hold]))
            mg = e.r(su + 0x14, 1)[0] - 2
            g = random.randint(-1, mg)
            e.w(m + 0x11, bytes([g & 255]))
            sp = R(-6, 6)
            fw = f(body + 0x20, 3)
            e.wf32(body + 0x5D0, *(x * sp for x in fw))
            fv = sum(a * b for a, b in zip(f(body + 0x5D0, 3), fw, strict=False))
            e.call(
                0x50D530,
                eax=m,
                edx=w,
                ebx=m + 0x30,
                ecx=m + 0x3C,
                stack=[m + 0x11, m + 0x34, m + 0x38, m + 0x44],
            )
            if fl & 0x80:
                g += 1
                g = 1 if auto and g == 0 else g
            elif fl & 0x100:
                g -= 1
                g = -1 if auto and g == 0 else g
            g = max(-1, min(g, mg))
            Tf = f(0x594A7C)
            if fl & 0x40 or hold:
                v["eng"] = 0
            elif v["thr"] > 0 or v["b"] > 0 or abs(v["ve4"]) > 2.5:
                v["eng"] = cl(v["eng"] + Tf / f(gb + 0x14), 0, 1)
            else:
                v["eng"] = 0
            if fl & 8:
                v["acc"] = cl(v["acc"] + Tf * f(en + 0x90), 0, v["accT"])
            v["thr"] = cl(max(v["axis"], v["accA"], v["acc"]), 0, 1)
            bs = f(br + 0x14)
            if fl & 16:
                v["brk"] = cl(v["brk"] + Tf * bs, 0, v["brkT"])
            v["b"] = cl(max(-v["axis"], v["brkA"], v["brk"]), 0, 1)
            v["hb"] = cl(v["hb"] + Tf * bs, 0, 1) if fl & 0x20 else 0
            eq(
                "pedals.brakelight",
                e.r(ent + 0x210, 1)[0],
                int(v["b"] > 0 or v["hb"] > 0),
            )
            sw = auto and (g == -1 or fv < -2)
            if sw:
                v["thr"], v["b"] = v["b"], v["thr"]
            if ctl != 1:
                q = (
                    int(v["thr"] * 255 + 0.5),
                    int(v["b"] * 255 + 0.5),
                    int(v["steer"] * 127 + 0.5 * sg(v["steer"])),
                )
                eq("pedals.q", tuple(e.r(m + 0xD, 2)) + (s8(e.r(m + 0x13, 1)[0]),), q)
                v["thr"], v["b"], v["steer"] = (
                    q[0] * 0.003921569,
                    q[1] * 0.003921569,
                    q[2] / 127,
                )
            eq("pedals.gear", s8(e.r(m + 0x11, 1)[0]), g)
            eq("pedals.swapped", e.r(m + 0xC, 1)[0], int(sw))
            for k in ("acc", "brk", "thr", "b", "hb", "eng", "steer"):
                cmp("pedals." + k, f(m + orig[k]), v[k])
            e.hooks.pop(0x4A1320)
            e.restore()
            # ---- split, all differential and drive types
            m, st = V.car(e, i)
            ph = e.ru32(m)
            B = e.ru32(ph + 0x9C)
            W = [e.ru32(B + 0x100 + 0x10C * k) for k in range(4)]
            gb = e.ru32(st + 0x2A8)
            dr = random.choice((1, 2, 3))
            df = random.choice((1, 2)) if dr != 1 else random.choice((1, 2, 3))
            boost = random.choice((0.0, 0.0, 2.0, -0.5))
            e.wu32(gb + 0x28, df, dr)
            e.wf32(gb + 0x1C, R(0, 0.5), R(0.2, 0.8))
            ws = (
                [R(-200, 1500) for _ in range(4)]
                if random.random() < 0.5
                else [500 + R(-60, 60) for _ in range(4)]
            )
            [e.wf32(a + 0xC4, x) for a, x in zip(W, ws, strict=False)]
            Td = R(-900, 4000)
            st_ = R(-1, 1)
            V.setm(e, m, axt=Td, nitro=boost, steer=st_)
            o = main.w
            e.wf32(o, 0.0)
            buf = main.__dict__.setdefault("buf", e.alloc(16))
            e.call(0x50FB40, eax=m, edx=m + 0xA8, ebx=buf)
            ts, ds = f(gb + 0x1C, 2)
            F = [0.0] * 4
            for a, on in ((0, dr != 2), (2, dr != 1)):
                if not on:
                    continue
                x = cl(
                    (ws[a] - ws[a + 1]) * 0.005,
                    *((-0.1, 0.1) if a and boost > 0 else (-1, 1)),
                )
                k = {1: 0.0, 2: 0.1 * sg(Td) * x, 3: -ts * st_}[df]
                F[a], F[a + 1] = 1 - k, 1 + k
            r = [(0.25 if dr == 3 else 0.5) * Td * x for x in F]
            if dr == 3:
                r = [
                    r[0] * 2 * ds,
                    r[1] * 2 * ds,
                    r[2] * (2 - 2 * ds),
                    r[3] * (2 - 2 * ds),
                ]
            [cmp("split", f(buf + 4 * k), r[k], 10) for k in range(4)]
            e.restore()
            # ---- traction control / ABS
            m, st = V.car(e, i)
            ph = e.ru32(m)
            B = e.ru32(ph + 0x9C)
            W = [e.ru32(B + 0x100 + 0x10C * k) for k in range(4)]
            gb = e.ru32(st + 0x2A8)
            tc, ab = random.random() < 0.7, random.random() < 0.7
            e.w(gb + 0x30, bytes([tc, ab]))
            ent = e.ru32(e.ru32(ph + 0xC) + 4)
            ctl = random.choice((1, 5, 5))
            e.wu32(ent + 0x11C, ctl)
            body = e.ru32(ph + 0x2C)
            hb = random.choice((0.0, 0.5))
            ve4 = R(-5, 120)
            e.wf32(m + 0xE4, ve4)
            e.wf32(m + 0x38, hb)
            vel = [R(-20, 20) for _ in range(3)]
            e.wf32(body + 0x5D0, *vel)
            om = [R(-1, 1) for _ in range(3)]
            e.wf32(body + 0x530, *om)
            exp = []
            bits = 0
            t = cl((1 - abs(ve4) * 0.01) * 45, 4, 45)
            for k in range(4):
                a = k > 1
                ty = e.ru32(st + 0x2B4 + 4 * a)
                Rr, iR = f(ty + 0x28), f(ty + 0x3C)
                rpm = R(-300, 300)
                s = random.choice((R(0, 100), R(3, 50)))
                drv = random.random() < 0.7
                d = f(W[k] + 0x20, 3)
                q = f(B + 0x10C * k + 0x50, 3)
                e.wf32(W[k] + 0xC4, rpm)
                e.wf32(W[k] + 0xD8, s)
                e.w(W[k] + 0x154, bytes([drv]))
                vw = sum(
                    d[j]
                    * (
                        vel[j]
                        - om[(j + 1) % 3] * q[(j + 2) % 3]
                        + om[(j + 2) % 3] * q[(j + 1) % 3]
                    )
                    for j in range(3)
                )
                w = Rr * K * rpm / 60
                z = 0
                u = 60 * 0.15915494 * iR
                T1 = tc and ctl != 1
                AB = ab and (k < 2 or hb <= 0)
                if w > 0 and vw > 0 and w > vw:
                    if s > t and drv:
                        z = 2
                        if T1:
                            rpm = min(rpm, (1 + t / 100) * vw * u)
                            bits |= 4
                elif w > 0 and vw > 1 and vw > w:
                    if s > 45:
                        z = 3
                        if AB:
                            rpm = max(rpm, 0.55 * vw * u)
                            bits |= 8
                elif w > 0 and vw < 0:
                    if s > t:
                        z = 2
                        if T1 and drv:
                            rpm = min(rpm, (vw - t / 100 * vw) * u)
                            bits |= 4
                elif w < 0 and vw < -5 and w > vw:
                    if s > 45:
                        z = 3
                        if AB:
                            rpm = min(rpm, 0.55 * vw * u)
                            bits |= 8
                elif w < 0 and vw < 0 and w < vw:
                    if s > t:
                        z = 3
                        if T1:
                            rpm = max(rpm, (1 + t / 100) * vw * u)
                            bits |= 4
                exp.append((z, rpm))
            e.call(0x510C70, eax=m)
            eq(
                "tc.state",
                [e.r(B + 0x10C * k + 0x108, 1)[0] for k in range(4)],
                [x[0] for x in exp],
            )
            eq("tc.bits", e.r(m + 0xFD, 1)[0] & 12, bits)
            [cmp("tc.rpm", f(W[k] + 0xC4), exp[k][1], 10) for k in range(4)]
            e.restore()
            # ---- load for sound and body drag inside the wheel step
            m, st = V.car(e, i)
            T = random.choice((0.0083, 0.0166))
            V.dt(e, T)
            ph = e.ru32(m)
            B = e.ru32(ph + 0x9C)
            body = e.ru32(ph + 0x2C)
            en = e.ru32(st + 0x2A4)
            g = random.choice((0, 1, 3))
            thr, b, eng = R(0, 1), R(0, 1), R(0, 1)
            rpm, prev = R(500, 7000), R(500, 7000)
            ld = R(-1, 1)
            V.setm(e, m, thr=thr, brk=b, eng=eng, rpm=rpm, prev=prev, gear=g, ratio=9.0)
            e.wf32(m + 0x94, ld)
            fy = R(-0.3, 0.3)
            e.wf32(body + 0x24, fy)
            gr = [random.random() < 0.7 for _ in range(4)]
            sf = [random.randrange(0, 30) for _ in range(4)]
            vel = [R(-30, 30) for _ in range(3)] + [0.0]
            e.wf32(0x8F2580, *vel)
            got = []
            for k in range(4):
                e.w(B + 0xFC + 0x10C * k, bytes([gr[k]]))
                e.w(B + 0x106 + 0x10C * k, bytes([sf[k]]))
            e.hook(
                0x4FE350, lambda e, got=got: got.append(e.rf32(e.reg("edx"), 3)), pop=12
            )
            e.call(
                0x510270,
                eax=m,
                edx=m + 0xD4,
                ebx=m + 0xAC,
                ecx=m + 0xBC,
                stack=[m + 0xD0],
            )
            e.hooks.pop(0x4FE350)
            A = 0.7 * max(thr, b) * (eng**3 if g else 1)
            Bb = eng**3 * fy if g else 0
            C = max(0, rpm / f(en + 0x30) * ((rpm - prev) / (T * 6000)))
            C = max(
                0, (rpm - prev) / (T * f(0x57D7C0)) * rpm / f(en + 0x30) * f(0x594A90)
            )
            for k in range(4):
                if gr[k]:
                    ld = cl(ld + (A + Bb + C - ld) * 0.9994, -1, 1)
            cmp("ld", f(m + 0x94), ld, 0.1)
            D = [f(0x8F9574 + x * 0x24 + 0x14) for x in sf]
            c = sum(f(0x8F9574 + x * 0x24 + 0xC) for x in sf) * 0.5
            eq("drag.on", len(got), int(max(D) > 0))
            [
                cmp("drag", got[0][j], -c * abs(vel[j]) * vel[j]) for j in range(3)
            ] if got else 0
            e.restore()
            # ---- placing at speed
            m, st = V.car(e, i)
            en, gb, su = (e.ru32(st + o) for o in (0x2A4, 0x2A8, 0x294))
            fw = f(e.ru32(e.ru32(m) + 0x2C) + 0x20, 3)
            v = R(-20, 90)
            p = main.buf
            e.wf32(p, *(x * v for x in fw), 0.0)
            vv = sum(a * b for a, b in zip(f(p, 3), fw, strict=False))
            e.call(0x50C270, eax=m, edx=p)
            ty = e.ru32(st + (0x2B4 if e.ru32(gb + 0x2C) == 1 else 0x2B8))
            ax = f(ty + 0x3C) * 0.15915494 * vv * 60

            def G(k, f=f, su=su):
                return f(su + 0x20 + 4 * k) if k >= 0 else f(su + 0x1C)

            F0 = f(su + 0x20)
            r = 0.0
            if ax < 0:
                r = abs(ax) * F0 * F0
                g = -1
            else:
                j = e.r(su + 0x14, 1)[0] - 1
                while j > 2:
                    r = F0 * G(j - 1) * ax
                    if r > f(en + 0x2C):
                        break
                    j -= 1
                g = j - 1
            eq("place.gear", s8(e.r(m + 0x11, 1)[0]), g)
            cmp("place.rpm", f(m + 0x8C), r, 10)
            cmp("place.ratio", f(m + 0xB0), G(g) * F0)
            cmp("place.ax", f(m + 0xAC), ax, 10)
            e.restore()
    print(
        "cases",
        6 * n,
        "const C",
        e.rf32(0x57D7C0),
        e.rf32(0x594A90),
        e.rf32(0x594A88),
        e.rf32(0x594A8C),
    )
    [print(f"{k:20s} mismatches {v}") for k, v in mis.items()]
    [print(f"{k:20s} {v:.2e}") for k, v in bad.items()]


main(int(sys.argv[1]) if len(sys.argv) > 1 else 40)
