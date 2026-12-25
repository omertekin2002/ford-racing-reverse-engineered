#!/usr/bin/env python3
"""Whole passes of the original's sound code on a race: which calls the sound buffers get. Test data of rust/crates/fr3-audio/tests/audio-effects_passes.rs.
  ~/.local/share/fr3-tools/venv/bin/python audio-effects_passes.py SNAPSHOT OUT.bin PASSES SEED
SNAPSHOT: a race with a sound device and FR3AddOns (audio-effects_live.py snapshot, or audio-effects_snapshots.py).
All channels are put back to their state after loading. Each pass runs the mixer 0x472a90, random events through the exe's own functions, random
states of cars, cameras and moving objects, the ambience (0x4d20f0 list 0xb) and the cars 0x4948d0, with the plugin's hooks in place.
OUT.bin: 32-bit words, see `Out` and `main`."""

import os
import random
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

# methods of IDirectSoundBuffer8: offset in the table, arguments
METHODS = dict(
    GetCaps=(0x0C, 2),
    GetFrequency=(0x20, 2),
    GetStatus=(0x24, 2),
    Play=(0x30, 4),
    SetCurrentPosition=(0x34, 2),
    SetVolume=(0x3C, 2),
    SetPan=(0x40, 2),
    SetFrequency=(0x44, 2),
    Stop=(0x48, 1),
    SetFX=(0x54, 4),
    AcquireResources=(0x58, 4),
    GetObjectInPath=(0x5C, 5),
)
OPS = {
    "SetCurrentPosition": 0,
    "SetFrequency": 1,
    "Play": 2,
    "Stop": 3,
    "SetVolume": 4,
    "SetPan": 5,
    "SetFX": 6,
}


class Out:
    """Words; text as its length and one word a byte; f32 as their bits."""

    def __init__(s):
        s.b = bytearray()

    def u(s, *v):
        s.b += struct.pack(f"<{len(v)}I", *(x & 0xFFFFFFFF for x in v))

    def f(s, *v):
        s.b += struct.pack(f"<{len(v)}f", *v)

    def text(s, t):
        s.u(len(t), *t.encode())


class Sounds:
    """The channels of the snapshot, oldest first, on buffers that only exist here."""

    def __init__(s, e):
        s.e = e
        s.log = []
        s.channels, s.emitters = [], []
        em = e.ru32(0x5906CC)
        while em:
            s.emitters.append(e.ru32(em))
            ch = e.ru32(s.emitters[-1] + 0x30)
            while ch:
                s.channels.append(ch)
                ch = e.ru32(ch + 0x9C)
            em = e.ru32(em + 8)
        s.channels.reverse()
        s.of = {e.ru32(c): i for i, c in enumerate(s.channels)}
        n = len(s.channels)
        s.playing, s.looped, s.starts = [False] * n, [False] * n, [0] * n
        s.effects = [0] * n
        s.own = [e.ru32(c + 0x70) for c in s.channels]
        s.frequency = list(s.own)
        table = e.ru32(e.ru32(s.channels[0]))
        for name, (off, args) in METHODS.items():
            e.hook(
                e.ru32(table + off),
                lambda e, name=name, args=args: s.call(name, args),
                pop=4 * args,
            )
        for a in (0x475990, 0x475DA0):  # music and announcer
            e.hook(a, lambda _: 0)
        # the effect object of a buffer: Release and SetAllParameters
        code, methods, s.effect = e.alloc(16), e.alloc(64), e.alloc(16)
        e.w(code, b"\xc3" * 16)
        e.wu32(methods, *[code] * 3, code + 4)
        e.wu32(s.effect, methods)
        e.hook(code, lambda _: 0, pop=4)
        e.hook(code + 4, s.parameters, pop=8)

    def parameters(s, e):
        want = (-1.0, -8.0, 1500.0, 0.3)
        got = e.rf32(e.ru32(e.reg("esp") + 8), 4)
        assert all(abs(a - b) < 1e-6 for a, b in zip(got, want, strict=True)), got
        return 0

    def call(s, name, args):
        e = s.e
        a = e.ru32(e.reg("esp") + 4, args) if args > 1 else (e.ru32(e.reg("esp") + 4),)
        i = s.of[a[0]]
        if name == "GetCaps":
            e.wu32(a[1] + 4, 0x200 if e.ru32(s.channels[i] + 0x4C) & 4 else 0)
        elif name == "GetFrequency":
            e.wu32(a[1], s.frequency[i])
        elif name == "GetStatus":
            e.wu32(a[1], int(s.playing[i]))
        elif name == "GetObjectInPath":
            e.wu32(a[4], s.effect)
        elif name in OPS:
            value = 0
            if name == "Play":
                s.playing[i], s.looped[i] = True, bool(a[3] & 1)
                # the plugin stops a sounding buffer to change its effect
                change = [(OPS["Stop"], i, 0), (OPS["SetFX"], i, s.effects[i])]
                s.starts[i] += s.log[-2:] != change
                value = a[3]
            elif name == "Stop":
                s.playing[i] = False
            elif name == "SetFrequency":
                s.frequency[i] = a[1] or s.own[i]
                value = a[1]
            elif name in ("SetVolume", "SetPan", "SetFX", "SetCurrentPosition"):
                value = a[1]
                if name == "SetFX":
                    s.effects[i] = value
            s.log.append((OPS[name], i, value))
        return 0

    def name(s, c):
        return s.e.r(c + 8, 64).split(b"\0")[0].decode()

    def reset(s):
        """As after loading: loops wait to start, volumes 0 (interface 1), nothing sent to the buffers yet."""
        e = s.e
        for c in s.channels:
            kind = e.ru32(c + 0x60)
            e.wu32(c + 0x64, 0)  # effects in force
            e.wu32(c + 0x54, 2 if kind in (1, 11) else 0)
            e.wf32(c + 0x7C, 1.0 if kind == 11 else 0.0)
            if kind in (2, 3, 4):
                e.wu32(c + 0x68, 0)
            for o in (0x6C, 0x74, 0x84, 0x88, 0x8C, 0x90):
                e.wu32(c + o, 0)
        for m in s.emitters:
            if e.ru32(m + 0x30) and e.ru32(e.ru32(m + 0x30) + 0x60) != 5:
                e.wf32(m, 0, 0, 0)
                e.wf32(m + 0x10, 0, 0, 0)

    def states(s):
        e = s.e
        return [
            (e.ru32(c + 0x54), e.ru32(c + 0x7C), e.ru32(c + 0x68)) for c in s.channels
        ]


def main():
    e = Emu(sys.argv[1], fpcw=0x1E7F)
    passes, rng = int(sys.argv[3]), random.Random(int(sys.argv[4]))
    out, snd = Out(), Sounds(e)
    humans = e.ru32(0x8D1410)
    count = e.ru32(0x8D1418)
    voices = e.ru32(0x8D1478, count) if count > 1 else (e.ru32(0x8D1478),)
    # the last car is made first
    cars = [e.ru32(e.ru32(v) + 4) for v in reversed(voices)]
    mode = e.call(0x49C5A0).eax
    objects = [
        e.ru32(0x894D10) + 0x28 * i
        for i in range(e.call(0x45E660).eax if e.ru32(0x894D10) else 0)
    ]
    directors = [
        e.call(0x4EBBB0, eax=e.call(0x4EB320).eax, edx=i).eax for i in range(humans)
    ]

    def camera(d):
        return e.ru32(e.call(e.ru32(0x8DCA00 + 0x68 * e.ru32(d)), eax=d, edx=8).eax + 4)

    def filmed(d):
        return e.ru32(e.call(e.ru32(0x8DC9F8 + 0x68 * e.ru32(d)), eax=d, edx=6).eax + 4)

    def mounting(d):
        c = e.call(e.ru32(0x8DCA00 + 0x68 * e.ru32(d)), eax=d, edx=8).eax
        return e.ru32(e.call(e.ru32(0x8DC9EC + 0x68 * e.ru32(c)), eax=c, edx=3).eax + 4)

    ears = [e.ru32(e.ru32(d + 4) + 0x74) for d in directors]
    snd.reset()
    # nothing has played yet: the rings begin with their newest voice, the one-shots of the track are armed
    order = {m: i for i, m in enumerate(snd.emitters)}
    for i in range(1, 18):
        node = first = e.ru32(0x8D0EB8 + 4 * i)
        ring = []
        while node and (node != first or not ring):
            ring.append((order[e.ru32(e.ru32(node))], node))
            node = e.ru32(node + 4)
        if ring:
            e.wu32(0x8D0EB8 + 4 * i, min(ring)[1])
    statics = []
    ent = [0]
    e.hook(0x4DBF60, lambda e: ent.append(e.reg("edx")))
    e.save()
    e.call(0x4D20F0, eax=0xB)
    e.restore()
    del e.hooks[0x4DBF60]
    statics = ent[1:]
    for s in statics:
        e.wu32(s, 0)
        for emitter in e.ru32(s + 0x1C, 2):
            if emitter:
                e.wu32(e.ru32(emitter + 0x30) + 0x54, 2)
    points = [e.rf32(e.ru32(s + 0x18)) for s in statics]
    for d, ear in zip(directors, ears, strict=True):
        e.wu32(ear + 0x50, 0)
        e.w(e.ru32(d + 4) + 0x78, bytes([e.r(e.ru32(d + 4) + 0x78, 1)[0] & 0xFE]))
        e.wu32(camera(d) + 0xC, 1)
    # the plugin's list of resumed channels
    snd.log.clear()
    e.call(0x51D140, eax=2)
    e.wf32(0x5906F4, 0.7)
    snd.log.clear()

    out.text(sys.argv[1].rstrip("/").split("/")[-1])
    out.text(e.r(e.call(0x49C580).eax, 16).split(b"\0")[0].decode())
    out.u(humans, mode, len(cars))
    for c in cars:
        out.u(e.r(e.ru32(c + 0x208), 1)[0], int(e.ru32(c + 0x11C) in (5, 6)))
    out.u(len(objects), *(e.ru32(o) for o in objects))
    out.u(len(snd.channels))
    for c in snd.channels:
        out.text(snd.name(c))
        out.u(e.ru32(c + 0x60), e.ru32(c + 0x54), e.ru32(c + 0x68))

    P, M = e.alloc(64), e.alloc(64)
    base = [e.rf32(c + 0x44, 3) for c in cars]
    zones = zone_list(e)
    burning, fake_state = {}, [3]
    e.hook(0x49C660, lambda _: fake_state[0])
    fake_mode = [mode]
    e.hook(0x49C5A0, lambda _: fake_mode[0])
    paused = False
    last = [None] * len(snd.channels)
    total = {}
    out.u(passes)
    for n in range(passes):
        ended = [
            i
            for i, p in enumerate(snd.playing)
            if p and not snd.looped[i] and rng.random() < 0.05
        ]
        out.u(len(ended))
        for i in ended:
            snd.playing[i] = False
            out.u(i, snd.starts[i])
        snd.log.clear()
        e.call(0x472A90)
        # events: kind, then its words
        events = Out()
        k = 0
        for _ in range(rng.choice([0, 0, 1, 2, 4])):
            k += 1
            what = rng.choice(
                "ui ui loop place place place place boost balance master pause resume mix file".split()
            )
            if what in ("pause", "resume"):
                if (what == "resume") != paused or (not paused and rng.random() < 0.8):
                    k -= 1
                    continue
                paused = not paused
                e.call(0x4722C0 if paused else 0x4722E0)
                events.u(5 if paused else 6)
            elif what == "mix":  # the mixer runs again in the middle of a pass
                e.call(0x472A90)
                events.u(9)
            elif what == "file":  # interface sounds go on during a pause
                e.call(0x51CE90)
                events.u(8)
            elif what == "ui":
                i = rng.randrange(1, 18)
                e.call(0x51CE00, eax=i)
                events.u(0, i)
            elif what == "loop":
                on = rng.random() < 0.7
                e.call(0x51CE50 if on else 0x51CE70, eax=15)
                events.u(1, 15, int(on))
            elif what == "place":
                i = rng.randrange(1, 18)
                near = rng.choice(base)
                pos = [x + rng.uniform(-70, 70) for x in near]
                vel = [rng.uniform(-50, 50) for _ in "xyz"]
                vol = rng.random()
                e.wf32(P, *pos, 0.0)
                e.wf32(P + 16, *vel, 0.0)
                e.wf32(P + 32, vol)
                e.call(0x493F80, eax=i, edx=P, ebx=P + 16, stack=[e.ru32(P + 32)])
                events.u(2, i, *e.ru32(P, 3), *e.ru32(P + 16, 3), e.ru32(P + 32))
            elif what == "boost":
                i = rng.randrange(len(cars))
                if burning.get(i) and rng.random() < 0.5:
                    e.call(0x494130, eax=burning.pop(i))
                    events.u(3, i, 0)
                else:
                    if not burning.get(i):
                        burning[i] = e.call(0x494030, eax=6).eax
                    if burning[i]:
                        c = cars[i]
                        e.call(
                            0x4940B0,
                            eax=burning[i],
                            edx=c + 0x44,
                            ebx=c + 0x54,
                            stack=[e.f(1.0)],
                        )
                    events.u(3, i, 1, *e.ru32(cars[i] + 0x44, 3))
                    events.u(*e.ru32(cars[i] + 0x54, 3))
            elif what == "balance":
                i = rng.randrange(1, 4) if rng.random() < 0.3 else 2
                e.call(0x51D140, eax=i)
                events.u(4, i)
            else:
                e.wf32(0x5906F4, rng.choice([0.7, 1.0, rng.random(), 0.0]))
                events.u(7, e.ru32(0x5906F4))
        out.u(k)
        out.b += events.b
        # the race
        fake_state[0] = 4 if rng.random() < 0.05 else 3
        fake_mode[0] = 4 if rng.random() < 0.2 else mode
        if zones and rng.random() < 0.15:
            home = rng.choice(zones)[:3]
            base = [[x + rng.uniform(-20, 20) for x in home] for _ in cars]
        for i, c in enumerate(cars):
            move(e, rng, c, base[i], n)
            if points and rng.random() < 0.3:
                e.wf32(c + 0x68, rng.choice(points) - rng.uniform(-0.0005, 0.0015))
        for o in objects:
            if rng.random() < 0.1:
                e.wf32(
                    e.ru32(o + 4) + 0x40,
                    *(x + rng.uniform(-60, 60) for x in base[0]),
                )
        for d in directors:
            cam = camera(d)
            if rng.random() < 0.05:
                e.wu32(cam + 0xC, rng.choice([1, 2, 5, 14, 3]))
            a = rng.uniform(0, 6.283)
            e.wf32(P, a)
            at = [x + rng.uniform(-25, 25) for x in rng.choice(base)]
            if zones and rng.random() < 0.3:
                at = [x + rng.uniform(-8, 8) for x in rng.choice(zones)[:3]]
            e.wf32(mounting(d) + 0x54, *(rng.uniform(-50, 50) for _ in "xyz"))
            matrix(e, cam + 0x14, a, rng.uniform(-0.4, 0.4), at)
            e.call(0x4E4BA0, eax=d)
        e.call(0x4D20F0, eax=0xB)
        e.call(0x4948D0)
        out.u(fake_mode[0], fake_state[0])
        for c in cars:
            car_state(e, out, c, M)
        for d, ear in zip(directors, ears, strict=True):
            cam = camera(d)
            follow = filmed(d)
            out.u(cars.index(follow), int(e.ru32(cam + 0xC) in (2, 14)))
            for row in range(4):
                out.u(*e.ru32(cam + 0x14 + 16 * row, 3))
            out.u(*e.ru32(ear + 0x40, 3))
        for o in objects:
            out.u(*e.ru32(e.ru32(o + 4) + 0x40, 3))
        # what came of it
        out.u(len(snd.log))
        for op in snd.log:
            total[op[0]] = total.get(op[0], 0) + 1
            out.u(*op)
        now = snd.states()
        changed = [i for i, (a, b) in enumerate(zip(now, last, strict=True)) if a != b]
        out.u(len(changed))
        for i in changed:
            out.u(i, *now[i])
        last = now
    with open(sys.argv[2], "wb") as f:
        f.write(out.b)
    print(
        len(cars),
        "cars",
        humans,
        "humans",
        len(snd.channels),
        "channels",
        passes,
        "passes, calls:",
        {k: total.get(v, 0) for k, v in OPS.items()},
    )


def zone_list(e):
    """Zones of the track's reverb entity: radius, centre at +0x20 of each element (0x4dac30)."""
    found = []

    def note(e):
        z = e.rf32(e.reg("eax"), 4)
        found.append((*z[1:], z[0]))
        return 0

    e.hook(0x4DAC30, note)
    e.save()
    e.call(0x4D20F0, eax=0xB)
    e.restore()
    del e.hooks[0x4DAC30]
    return found


def matrix(e, at, yaw, pitch, pos):
    import math

    cy, sy, cp, sp = math.cos(yaw), math.sin(yaw), math.cos(pitch), math.sin(pitch)
    e.wf32(at, cy, 0.0, -sy, 0.0)
    e.wf32(at + 16, sy * sp, cp, cy * sp, 0.0)
    e.wf32(at + 32, sy * cp, -sp, cy * cp, 0.0)
    e.wf32(at + 48, *pos, 1.0)


def move(e, rng, c, home, n):
    m = e.ru32(c + 0xC0)
    engine = e.ru32(e.ru32(c + 0x208) + 0x1A8)
    top = e.rf32(c + 0xD8)
    e.wf32(c + 0x44, *(x + rng.uniform(-15, 15) for x in home))
    e.wf32(c + 0x54, *(rng.uniform(-50, 50) for _ in "xyz"))
    e.wf32(c + 0xDC, rng.uniform(-100, 1.1 * e.rf32(engine + 0x30)))
    e.wf32(c + 0xD4, rng.uniform(-8, 8) if n % 3 == 0 else rng.uniform(0, 1.05 * top))
    e.wu32(c + 0x11C, rng.choice([1, 5, 5, 6, 2]))
    if rng.random() < 0.1:
        visible = e.ru32(c + 0xC4) + 0x70
        e.wu32(visible, e.ru32(visible) ^ 1)
    e.w(m + 0x11, bytes([rng.choice([0, 1, 2, 3, 255])]))
    for off, low, high in (
        (0x94, -0.2, 1.1),
        (0xAC, -50, 2500),
        (0xE4, -4, 30),
        (0x58, 0, 1e5),
        (0x60, 0, 12),
        (0xE8, 0, 1),
    ):
        e.wf32(m + off, rng.uniform(low, high))
    for off in (0x30, 0x34, 0x38):
        e.wf32(m + off, rng.choice([0.0, 0.0, 0.2, rng.random(), 1.0]))
    surface = rng.randrange(45)
    for i in range(4):
        hub = e.ru32(e.ru32(m) + 0x9C) + 0x10C * i
        wheel = e.ru32(hub + 0x100)
        e.w(hub + 0xFC, bytes([int(rng.random() < 0.85)]))
        e.w(hub + 0x106, bytes([surface if rng.random() < 0.7 else rng.randrange(45)]))
        e.wf32(wheel + 0xD4, rng.uniform(-0.2, 1.2), rng.uniform(-20, 120))


def car_state(e, out, c, tmp):
    """The fields of fr3_api::sound::CarSound in their order there, without car and record."""
    m = e.ru32(c + 0xC0)
    out.u(e.ru32(c + 0x11C), e.ru32(e.ru32(c + 0xC4) + 0x70) & 1)
    out.u(*e.ru32(c + 0x44, 3), *e.ru32(c + 0x54, 3))
    out.u(*(e.ru32(c + o) for o in (0xDC, 0xD4, 0xD8)))
    out.u(struct.unpack("b", e.r(m + 0x11, 1))[0])
    out.u(
        *(e.ru32(m + o) for o in (0x94, 0x30, 0x34, 0x38, 0xAC, 0xE4, 0x58, 0x60, 0xE8))
    )
    for i in range(4):
        hub = e.ru32(e.ru32(m) + 0x9C) + 0x10C * i
        wheel = e.ru32(hub + 0x100)
        out.u(e.r(hub + 0xFC, 1)[0], e.r(hub + 0x106, 1)[0])
        out.u(e.ru32(wheel + 0xD8), e.ru32(wheel + 0xD4))
        parts = c + 0x284 + 0x1C * i
        mount = e.ru32(e.ru32(parts + 4) + 4 * e.r(parts, 1)[0] - 4) + 0x10
        e.call(0x42C510, eax=tmp, edx=c + 0x14, ebx=mount)
        out.u(*e.ru32(tmp, 3))
    out.u(e.ru32(c + 0x68))


if __name__ == "__main__":
    main()
