#!/usr/bin/env python3
"""Python model of the original's sound mathematics (docs/original/audio-effects.md), checked against the exe's own code.

  ~/.local/share/fr3-tools/venv/bin/python audio-effects_model.py SNAPSHOT [--vectors OUT.json]

SNAPSHOT: a race snapshot taken while a sound device was present (audio-effects_live.py makes one). Runs 0x4948d0 (engine + tyre channels),
0x473f20 (distance, pan, Doppler), 0x520180 (crossfade), 0x522350 (tyre curve) on randomised inputs in emu.py and compares."""

import sys
import os
import math
import json
import random
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def clamp01(x):
    return 0.0 if x < 0 else 1.0 if x > 1 else x


def rint(x):
    return int(x)  # FISTP (0x40a070) with the game's control word 0x1e7f truncates


def fade(x, p, square=False):  # 0x520180: p = four edit points
    a, b, c, d = p
    if x < b:
        r = math.sin(
            (clamp01((x - a) / (b - a)) if b - a > 0 else 0.0) * f32(math.pi / 2)
        )
    elif x < c:
        r = 1.0
    elif x <= d:
        r = math.cos(
            (clamp01((x - c) / (d - c)) if d - c > 0 else 0.0) * f32(math.pi / 2)
        )
    else:
        r = 0.0
    return r * r if square else r


TYPES = "- HIGH_LOADED HIGH_UNLOADED LOW_LOADED LOW_UNLOADED TICKOVER GEARBOX_WHINE SUPERCHARGER TURBO WIND_NOISE".split()


def engine_channel(t, s, snd, car, rate):
    """-> (frequency Hz, volume before the volume balance). s = sample record, snd = sound record, car = inputs"""
    eng_max, idle = car["max_rpm"], car["tickover"]
    inv = f32(1.0 / eng_max)
    r = clamp01(car["rpm"] * inv)
    L = clamp01(car["load"])
    ai = car["control"] == 1
    ot = car["mode"] == 4
    k = rate / s["start_rpm"]
    if car["gear"] == 0:
        k *= max(f32(0.95), L)
    k *= s["rpm_to_hz"]
    freq = rint(f32(k * car["rpm"]))
    v = 0.0
    p = snd["pitch"]

    def vol(x):
        return fade(x, s["points"]) * s["max"]

    if t in (1, 3):
        v = vol(r) * fade(L, snd["xf"][t])
        freq = rint(f32(freq * p))
        if ot and ai:
            v = 0.0
    elif t in (2, 4):
        v = vol(r)
        freq = rint(f32(freq * p))
        if ai and not ot:
            v *= fade(L, snd["xf"][t])
    elif t == 5:
        rt = max(car["rpm"], idle)
        freq = rint(f32(rint(f32(k * rt)) * p))
        v = vol(clamp01(rt * inv))
    elif t == 6:
        w = car["top_ratio"] * car["final"] * car["axle"]
        g = clamp01(w * inv)
        # the variable holds the frequency by engine speed here, no longer the sample rate (0x494fe9)
        freq = int(freq / s["start_rpm"] * s["rpm_to_hz"] * w)
        v = vol(g) * g
    elif t == 7:
        v = L * s["max"] * car["thr"] * (1 - r)
    elif t == 8:
        v = (car["boost_p"] / car["max_turbo"] if car["max_turbo"] > 0 else 0.0) * s[
            "max"
        ]
        freq += int(freq * 0.5 * (car["turbo_rpm"] * f32(1e-5)))
    elif t == 9:
        sp = abs(car["speed"])
        freq *= int(1 + sp * f32(0.0033333334))
        v = sp / car["top_speed"] * (1 - car["slipstream"]) * s["max"]
    return min(50000, max(100, freq)), clamp01(v)


def tyre_curve(tab, x):  # 0x522350: 10 values over 0..1
    x = min(9.0, abs(x * 9))
    i = min(8, int(x))
    return (tab[i + 1] - tab[i]) * clamp01(x - i) + tab[i]


def spatial(vol, freq, spos, svel, lis, dmin, dmax, lo=120, hi=190000):
    """0x473f20 -> (volume, pan -1..1, frequency)"""
    d3 = [spos[i] - lis["pos"][i] for i in range(3)]
    q = sum(x * x for x in d3)
    if q >= dmax * dmax:
        return 0.0, None, freq
    d = math.sqrt(q)
    if d > dmin:
        x = clamp01((1 - (d - dmin) / (dmax - dmin)) ** 2)
        vol *= x
    if vol <= 0:
        return 0.0, None, freq
    pan = (
        max(-1.0, min(1.0, sum(d3[i] / d * lis["right"][i] for i in range(3))))
        if d
        else 0.0
    )  # 0x42b770: a zero vector stays zero
    d0 = math.dist(
        [lis["pos"][i] - lis["vel"][i] for i in range(3)],
        [spos[i] - svel[i] for i in range(3)],
    )
    f = int((340.0 - (d - d0)) * f32(1 / 340.0) * freq)
    return vol, pan, min(hi, max(lo, f))


TYRE_VOL = [
    0,
    0.5,
    1,
    1,
    1,
    0.8,
    0.6,
    0.6,
    0.8,
    0.6,
    0.6,
    0.45,
    0.5,
    0.7,
    0.7,
]  # 0x59141c, per tyre sample type
SURFACE = [
    (0, 0),
    (1, 9),
    (1, 7),
    (1, 11),
    (1, 11),
    (1, 13),
    (0, 12),
    (14, 14),
    (0, 5),
    (1, 9),
    (1, 6),
    (1, 6),
    (1, 7),
    (0, 6),
    (0, 12),
    (0, 12),
    (1, 9),
    (1, 6),
    (0, 12),
    (0, 5),
    (1, 6),
    (0, 8),
    (1, 10),
    (0, 12),
    (1, 9),
    (1, 6),
    (1, 6),
    (1, 10),
    (1, 9),
    (1, 13),
    (1, 13),
    (1, 13),
    (1, 13),
    (0, 12),
    (0, 14),
    (0, 5),
    (1, 6),
    (1, 7),
    (0, 12),
    (1, 5),
    (1, 13),
    (0, 12),
    (1, 13),
    (0, 14),
    (0, 0),
]  # 0x591458: (skid type or 0 = any, roll type)


def tyre_channels(car, tabs, start, rates, old):
    """0x4951d0. tabs/start/rates: per tyre type (rates[t] None = the car has no such channel), old[t] = the channel's volume of the last frame / its balance already in it.
    -> {type: (frequency, volume before balance and smoothing)}"""
    sp = clamp01(abs(car["speed"]) / car["top_speed"])
    acc = {}
    for w in car["wheels"]:
        S = 0.0
        if w["grounded"]:
            m = (
                w["slip_percent"] * f32(0.01)
                if max(car["thr"], car["brk"], car["hb"]) > 0
                else 0.0
            )
            S = clamp01(max(0.0, w["slip_angle"], m))
            car["surface"] = w[
                "surface"
            ]  # an airborne wheel keeps the last one's surface
        if not (abs(car["axle_speed"]) > 2.0 and S > f32(0.01)):
            continue
        skid, roll = SURFACE[car["surface"]]
        for t in range(1, 15):
            if rates[t] is None:
                continue
            if t <= 4 and skid in (0, t):
                v, f = (
                    tyre_curve(tabs[t], S) * TYRE_VOL[t],
                    rates[t] - int(start[t]) + int(S * 6000),
                )
            elif t >= 5 and t == roll:
                v, f = tyre_curve(tabs[t], sp) * TYRE_VOL[t], rates[t]
            else:
                continue
            if v > 0:
                a = acc.setdefault(t, [0.0, 0, 0])
                a[0] += v
                a[1] += 1
                a[2] = min(50000, max(100, f, a[2]))
    moving = abs(car["speed"]) >= 5 or car["thr"] >= 0.25 or car["brk"] >= 0.25
    return {
        t: (acc[t][2], acc[t][0] / acc[t][1] if moving else 0.0)
        if t in acc
        else (0, 0.0)
        for t in range(1, 15)
        if rates[t] is not None
    }


VOLTAB = [-10000] + [
    int(max(-10000.0, min(0.0, math.log(255.0 / i) / math.log(2) * -1000)))
    for i in range(1, 256)
]


def ds_volume(v):
    return VOLTAB[int(v * 255)]  # hundredths of a dB


def ds_pan(p):
    return -VOLTAB[int((1 - p) * 255)] if p >= 0 else VOLTAB[int((1 + p) * 255)]


if __name__ == "__main__":
    from emu import Emu

    e = Emu(sys.argv[1])
    R = random.Random(1)
    out = dict(crossfade=[], engine=[], tyre_curve=[], spatial=[], volume_table=VOLTAB)
    assert VOLTAB == list(struct.unpack("<256i", e.r(0x8B1B40, 1024))), "volume table"
    print("volume table: 256 equal")
    worst = 0
    p = e.alloc(32)
    for i in range(400):
        pts = (
            sorted(round(R.random(), 2) for _ in range(4))
            if i % 4
            else [0.0, 0.0, 0.14, 0.4]
        )
        x = f32(R.random() * 1.1)
        sq = i % 7 == 0
        e.wf32(p + 4, *pts)
        a = e.call(0x520180, stack=[e.f(x), p, int(sq)]).st0
        b = fade(x, [f32(q) for q in pts], sq)
        worst = max(worst, abs(a - b))
        if i < 24:
            out["crossfade"].append(dict(x=x, points=pts, square=sq, out=a))
    print("crossfade: worst difference", worst)
    # engine channels
    V = [v for v in e.ru32(0x8D1478, e.ru32(0x8D1418))]
    bal = e.rf32(0x8F90F8 + 0x30 * e.ru32(0x8F91C0), 12)
    wv = wf = 0
    n = 0
    for it in range(60):
        e.save()
        cars = []
        for v in V:
            ent = e.ru32(v)
            C = e.ru32(ent + 4)
            M = e.ru32(C + 0xC0)
            CD = e.ru32(C + 0x208)
            E, S, SET = e.ru32(CD + 0x1A8), e.ru32(CD + 0x1A0), e.ru32(CD + 0x19C)
            if it:
                mx, top = e.rf32(E + 0x30), e.rf32(C + 0xD8)
                e.wf32(C + 0xDC, R.uniform(-100, mx * 1.1))
                e.wf32(C + 0xD4, R.uniform(-5, top))
                e.wf32(M + 0x94, R.uniform(-0.2, 1))
                e.w(M + 0x11, bytes([R.choice([0, 1, 2, 3, 255])]))
                e.wf32(M + 0xAC, R.uniform(0, 2500))
                e.wf32(M + 0x30, R.random())
                e.wf32(M + 0x58, R.uniform(0, 1e5))
                e.wf32(M + 0x60, R.uniform(0, 12))
                e.wf32(M + 0xE8, R.random())
                e.wu32(C + 0x11C, R.choice([1, 5]))
            ng = e.r(SET + 0x14, 1)[0]
            cars.append(
                dict(
                    v=v,
                    C=C,
                    S=S,
                    inp=dict(
                        rpm=e.rf32(C + 0xDC),
                        speed=e.rf32(C + 0xD4),
                        top_speed=e.rf32(C + 0xD8),
                        max_rpm=e.rf32(E + 0x30),
                        tickover=e.rf32(E + 0x38),
                        max_turbo=e.rf32(E + 0x84),
                        load=e.rf32(M + 0x94),
                        gear=struct.unpack("b", e.r(M + 0x11, 1))[0],
                        thr=e.rf32(M + 0x30),
                        axle=e.rf32(M + 0xAC),
                        turbo_rpm=e.rf32(M + 0x58),
                        boost_p=e.rf32(M + 0x60),
                        slipstream=e.rf32(M + 0xE8),
                        top_ratio=e.rf32(SET + 0x14 + 4 * ng),
                        final=e.rf32(SET + 0x20),
                        control=e.ru32(C + 0x11C),
                        mode=1 if it % 5 else 4,
                    ),
                )
            )
        e.hook(0x49C5A0, lambda _, it=it: 1 if it % 5 else 4)
        e.call(0x4948D0)
        for c in cars:
            S = c["S"]
            snd = dict(
                pitch=e.rf32(S + 0x80),
                xf={
                    1: e.rf32(S + 0x9C, 4),
                    2: e.rf32(S + 0xB0, 4),
                    3: e.rf32(S + 0xC4, 4),
                    4: e.rf32(S + 0xD8, 4),
                },
            )
            q = e.ru32(S + 0xE8)
            vis = e.ru32(e.ru32(c["C"] + 0xC4) + 0x70) & 1
            while q:
                t = e.ru32(q)
                ch = e.ru32(c["v"] + 0xE8 + 8 * t)
                if ch:
                    s = dict(
                        rpm_to_hz=e.rf32(q + 4),
                        start_rpm=e.rf32(q + 8),
                        max=e.rf32(q + 12),
                        points=e.rf32(q + 0x14, 4),
                    )
                    rate = e.ru32(ch + 0x70)
                    fr, vo = engine_channel(t, s, snd, c["inp"], rate)
                    typ = 2 if t <= 5 else 3
                    a, b = e.ru32(ch + 0x68), e.rf32(ch + 0x7C)
                    if vis:
                        df, dv = (
                            abs(min(190000, max(120, fr)) - a),
                            abs(vo * bal[typ] - b),
                        )
                        wv, wf, n = max(wv, dv), max(wf, df), n + 1
                        if (df > 1 or dv > 1e-4) and n < 4000:
                            print(
                                "DIFF",
                                TYPES[t],
                                c["inp"],
                                s,
                                "model",
                                fr,
                                vo * bal[typ],
                                "exe",
                                a,
                                b,
                            )
                        if len(out["engine"]) < 60 and it in (1, 2, 3, 5):
                            out["engine"].append(
                                dict(
                                    type=TYPES[t],
                                    sample=s,
                                    rate=rate,
                                    pitch=snd["pitch"],
                                    crossfade=snd["xf"].get(t),
                                    car=c["inp"],
                                    frequency=a,
                                    volume_with_balance=b,
                                    balance=bal[typ],
                                )
                            )
                q = e.ru32(q + 0x24)
        e.restore()
    print(
        f"engine: {n} channels, worst frequency difference {wf} Hz, worst volume difference {wv}"
    )
    # tyre curve
    T = e.ru32(e.ru32(e.ru32(e.ru32(V[0]) + 4) + 0x208) + 0x1B4)
    q = T
    worst = 0
    while not e.ru32(q + 0x54):
        q = e.ru32(q + 0x14)
    snd = e.ru32(q + 0x54)
    for t in range(1, 15):
        tab = e.rf32(snd + 0x78 + 40 * t, 10)
        for x in (0.0, 0.05, 0.31, 0.5, 0.77, 1.0, 1.2):
            a = e.call(0x522350, eax=T, edx=t, stack=[e.f(x)]).st0
            worst = max(worst, abs(a - tyre_curve(tab, f32(x))))
            out["tyre_curve"].append(dict(type=t, table=tab, x=x, out=a))
    print("tyre curve: worst difference", worst)
    # tyre channels
    wv = wf = n = 0
    ns = 0
    for it in range(150):
        e.save()
        for v in V:
            ent = e.ru32(v)
            C = e.ru32(ent + 4)
            M = e.ru32(C + 0xC0)
            T = e.ru32(e.ru32(C + 0x208) + 0x1B4)
            while not e.ru32(T + 0x54):
                T = e.ru32(T + 0x14)
            snd = e.ru32(T + 0x54)
            tabs = [e.rf32(snd + 0x78 + 40 * t, 10) for t in range(15)]
            start = e.rf32(snd + 0x3C, 15)
            chs = [e.ru32(v + 0x138 + 8 * t) if t else 0 for t in range(15)]
            top = e.rf32(C + 0xD8)
            e.wf32(C + 0xD4, R.uniform(-12, top) if it % 3 else R.uniform(-8, 8))
            e.wf32(M + 0xE4, R.uniform(-4, 30))
            PH = e.ru32(M)
            wl = []
            for o in (0x30, 0x34, 0x38):
                e.wf32(M + o, R.choice([0.0, 0.0, 0.2, 1.0]))
            sf = R.randrange(45)
            for w in range(4):
                h = e.ru32(PH + 0x9C) + w * 0x10C
                W = e.ru32(h + 0x100)
                e.w(h + 0xFC, bytes([int(R.random() < 0.85)]))
                e.w(h + 0x106, bytes([sf if R.random() < 0.7 else R.randrange(45)]))
                e.wf32(W + 0xD4, R.uniform(-0.2, 1.2))
                e.wf32(W + 0xD8, R.uniform(-20, 120))
                wl.append(
                    dict(
                        grounded=e.r(h + 0xFC, 1)[0],
                        surface=e.r(h + 0x106, 1)[0],
                        slip_angle=e.rf32(W + 0xD4),
                        slip_percent=e.rf32(W + 0xD8),
                    )
                )
            old = {}
            for t, ch in enumerate(chs):
                if ch:
                    e.wf32(ch + 0x7C, R.random())
                    old[t] = e.rf32(ch + 0x7C)
            car = dict(
                speed=e.rf32(C + 0xD4),
                top_speed=top,
                axle_speed=e.rf32(M + 0xE4),
                thr=e.rf32(M + 0x30),
                brk=e.rf32(M + 0x34),
                hb=e.rf32(M + 0x38),
                surface=0,
                wheels=wl,
            )
            if not e.ru32(e.ru32(C + 0xC4) + 0x70) & 1:
                continue
            rates = [e.ru32(c + 0x70) if c else None for c in chs]
            e.call(0x4951D0, eax=v)
            r = tyre_channels(car, tabs, start, rates, old)
            for t, (f, vol) in r.items():
                a, b = e.ru32(chs[t] + 0x68), e.rf32(chs[t] + 0x7C)
                want = 0.5 * (old[t] + vol) * bal[4]
                wv = max(wv, abs(want - b))
                wf = max(wf, abs(min(190000, max(120, f)) - a))
                n += 1
                ns += vol > 0
                if (abs(want - b) > 1e-4 or min(190000, max(120, f)) != a) and n < 3000:
                    print("DIFF tyre", t, car, "model", f, want, "exe", a, b)
            if len(out.setdefault("tyres", [])) < 25:
                out["tyres"].append(
                    dict(
                        car=car,
                        curves=tabs,
                        start_rpm=start,
                        rates=rates,
                        previous=old,
                        balance=bal[4],
                        out={
                            t: (e.ru32(chs[t] + 0x68), e.rf32(chs[t] + 0x7C)) for t in r
                        },
                    )
                )
        e.restore()
    print(
        f"tyres: {n} channels ({ns} sounding), worst frequency difference {wf} Hz, worst volume difference {wv}"
    )
    # distance, pan, Doppler
    n = 0
    worst = [0, 0, 0]
    ch = e.alloc(0xA0)
    em = e.alloc(0x38)
    L = e.alloc(0x58)
    P = e.alloc(16)
    for _i in range(500):
        ang = R.uniform(0, 6.28)
        right = [f32(math.cos(ang)), 0.0, f32(math.sin(ang))]
        lp = [f32(R.uniform(-50, 50)) for _ in range(3)]
        rad = R.choice([4, 20, 60, 140])
        sp = [f32(x + R.uniform(-rad, rad)) for x in lp]
        lv, sv = ([f32(R.uniform(-60, 60)) for _ in range(3)] for _ in "ab")
        mn, mx = R.choice([(5.0, 125.0), (1.0, 50.0), (34.5, 100.5)])
        vol = f32(R.random())
        fr = R.randrange(100, 50000)
        e.w(L, bytes(0x58))
        e.wf32(L, *right)
        e.wf32(L + 0x30, *lp)
        e.wf32(L + 0x40, *lv)
        e.w(em, bytes(0x38))
        e.wf32(em, *sp)
        e.wf32(em + 0x10, *sv)
        e.wf32(em + 0x24, mn, mx)
        e.wu32(em + 0x2C, L)
        e.w(ch, bytes(0xA0))
        e.wu32(ch + 0x6C, fr)
        e.wf32(ch + 0x88, vol)
        e.wu32(ch + 0x94, em)
        e.call(0x473F20, eax=ch)
        a = (e.rf32(ch + 0x88), e.rf32(ch + 0x8C), e.ru32(ch + 0x6C))
        b = spatial(vol, fr, sp, sv, dict(pos=lp, vel=lv, right=right), mn, mx)
        if b[1] is not None:
            worst = [
                max(worst[0], abs(a[0] - b[0])),
                max(worst[1], abs(a[1] - b[1])),
                max(worst[2], abs(a[2] - b[2])),
            ]
            n += 1
        else:
            worst[0] = max(worst[0], abs(a[0]))
        if len(out["spatial"]) < 40:
            out["spatial"].append(
                dict(
                    volume=vol,
                    frequency=fr,
                    sound=sp,
                    sound_velocity=sv,
                    listener=lp,
                    listener_velocity=lv,
                    right=right,
                    min=mn,
                    max=mx,
                    out=a,
                )
            )
    print(f"spatial: {n} audible of 500, worst volume/pan/frequency difference", worst)
    if "--vectors" in sys.argv:
        json.dump(
            out, open(sys.argv[sys.argv.index("--vectors") + 1], "w"), indent=None
        )
