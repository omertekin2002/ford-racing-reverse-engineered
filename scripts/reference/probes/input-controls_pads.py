#!/usr/bin/env python3
"""Runs the original pad poll, key poll, pad presets, rebind commit and force-feedback device call on a fake DirectInput device (emu venv python).
usage: input-controls_pads.py [SNAPSHOT]"""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(
    sys.argv[1]
    if len(sys.argv) > 1
    else H + "/../../../artifacts/reference/snap_race0",
    fpcw=0xE7F,
)


def u(a):
    return e.ru32(a)


def fl(a):
    return e.rf32(a)


w32 = e.wu32
wf = e.wf32
race = u(0x592278)
body = u(u(u(race + 4) + 0x1B4) + 4)
M = u(body + 0xC0)
w32(body + 0x11C, 5)
SLOT = 0x8B3210
js = bytearray(0x110)
keys = bytearray(256)
log = []
eff = []


def args(e, n):
    return e.ru32(e.reg("esp") + 4, n)


stub = e.alloc(1024)
e.u.mem_write(stub, b"\xf4" * 1024)


def com(methods):
    o, v = e.alloc(16), e.alloc(0x100)
    w32(o, v)
    for off, (fn, n) in methods.items():
        a = com.next
        com.next += 16
        w32(v + off, a)
        e.hook(a, fn, pop=4 * n)
    return o


com.next = stub


def getstate(e):
    _, n, p = args(e, 3)
    e.w(p, bytes(js))
    return 0


def keystate(e):
    _, n, p = args(e, 3)
    e.w(p, bytes(keys))
    return 0


def setparam(e):
    _, p, f = args(e, 3)
    d = e.ru32(p, 14)
    t = u(d[12]) if d[12] else 0  # lpvTypeSpecificParams
    eff.append((struct.unpack("<i", struct.pack("<I", t))[0], hex(d[2]), hex(f)))
    return 0


pad = com(
    {
        0x64: (lambda e: 0, 1),
        0x24: (getstate, 3),
        0x1C: (lambda e: 0, 1),
        0x34: (lambda e: 0, 3),
    }
)
fx = com(
    {
        0x24: (lambda e: (w32(args(e, 2)[1], 1), 0)[1], 2),
        0x18: (setparam, 3),
        0x28: (lambda e: 0, 1),
    }
)
kb = com({0x24: (keystate, 3), 0x1C: (lambda e: 0, 1)})
rng = e.alloc(64)
w32(rng, *(0, 0xFFFF) * 8)
w32(SLOT, pad, fx)
w32(SLOT + 0x234, rng)
w32(SLOT + 0x348, 1, 0x100, 1)
w32(0x590790, 0)
w32(0x8B3200, kb)
w32(0x590810, 1)
w32(0x582ADC, 1)
e.w(SLOT + 0x238, bytes(js))


def show(s, fn=0x478800, hookat=0x47B510):
    log.clear()

    def h(e):
        v = e.rf32(e.reg("esp") + 4)
        log.append((e.reg("edx"), e.reg("ebx"), v))

    e.hook(hookat, h, pop=4)
    wf(0x590784, 5.0)
    w32(0x590810, 1)
    e.call(fn)
    del e.hooks[hookat]
    print(
        "%-34s" % s,
        "idle reset" if fl(0x590784) < 1 else "idle kept ",
        " ".join("ax%d=%.4f" % (c, v) for c, k, v in log if c < 8),
        "|",
        " ".join("POV(ev%d)%g" % (k, v) for c, k, v in log if c == 8),
        " ".join("btn%d(ev%d)" % (v, k) for c, k, v in log if c == 9 and k != 4),
    )


def js_ax(i, v):
    struct.pack_into("<i", js, 4 * i, v)


print("-- pads_poll events")
[js_ax(i, 0x8000) for i in range(8)]
struct.pack_into("<I", js, 0x20, 0xFFFFFFFF)
show("all axes centred, POV none")
show("same again")
js_ax(3, 0x4000)
js_ax(5, 0xC000)
show("RX -> 4000, RZ -> c000, one pass")
show("same again")
js_ax(3, 0x5000)
show("RX -> 5000 alone")
show("same again")
struct.pack_into("<I", js, 0x20, 0)
show("POV up")
show("POV up held")
struct.pack_into("<I", js, 0x20, 0xFFFFFFFF)
show("POV centred")
js[0x30 + 3] = 0x80
show("button 3 down")
show("held")
js[0x30 + 3] = 0
show("released")
e.save()
e.w(0x4789D1, b"\xd8")
e.u.ctl_flush_tb()
js_ax(3, 0x4000)
show("exe byte without the plugin: RX -> 4000")
show("same again")
e.restore()
e.u.ctl_flush_tb()
e.hook(0x40B6E0, lambda e: e.alloc(e.reg("edx")))
e.hook(0x40B7A0, lambda e: None)
print("-- default pad preset (context 4) on the car")
js_ax(3, 0x5000)
e.hook(0x4A17C0, lambda e: 2)
e.hook(0x47C310, lambda e: 1)
PL = 0x8B67E0
for i in range(0x8B7B40, 0x8B7B40 + 600, 4):
    w32(i, 0)
for i in range(0x8B6B40, 0x8B6B40 + 0x400, 4):
    w32(i, 0)
e.call(0x496100, eax=0, edx=4)


def drive(s, n=1):
    for _ in range(n):
        w32(0x590810, 1)
        e.call(0x478800)
    print(
        "%-34s word %04x axis +1c %.6g input +44 %.6g raw +40 %.6g"
        % (s, u(M + 4) & 0xFFFF, fl(M + 0x1C), fl(M + 0x44), fl(M + 0x40))
    )


w32(M + 4, 0)
js_ax(0, 0x8000)
js_ax(1, 0x8000)
js_ax(3, 0x8000)
js_ax(5, 0x8000)
drive("centre")
js_ax(1, 0)
drive("Y up")
js_ax(1, 0xFFFF)
drive("Y down")
js_ax(0, 0xFFFF)
drive("X right")
js_ax(0, 0)
drive("X left")
js_ax(0, 0x8000)
js_ax(1, 0x8000)
for b in (0, 4):
    js[0x30 + b] = 0x80
    drive("button %d, pass 1" % b)
    drive("  pass 2")
    js[0x30 + b] = 0
    drive("  released")
    drive("  pass 2")
print("-- actions put on the POV (user bindings): only event 1 exists")
ent = e.alloc(24)


def bind(act, dev, ctl, key):
    w32(ent, dev, ctl, key, 0, act, 0)
    e.call(0x4963F0, eax=0, edx=ent, ebx=0x8D8A20 + act * 20)


for a, nm in ((1, "ACCELERATOR"), (10, "BOOST"), (6, "HANDBRAKE")):
    e.save()
    [w32(i, 0) for i in range(0x8B7B40, 0x8B7B40 + 600, 4)]
    bind(a, 2, 8, 0)
    w32(M + 4, 0)
    struct.pack_into("<I", js, 0x20, 0)
    drive(nm + " POV up")
    drive("  held", 3)
    struct.pack_into("<I", js, 0x20, 0xFFFFFFFF)
    drive("  centred", 3)
    e.restore()
print("-- keyboard: raw +40 with one key held")
e.hook(0x4A17C0, lambda e: 1)
e.call(0x496100, eax=0, edx=1)
e.w(0x8B3100, bytes(256))


def kbd(s):
    w32(0x590810, 1)
    e.call(0x4781F0)
    print(
        "%-34s word %04x input %.6g raw %.6g"
        % (s, u(M + 4) & 0xFFFF, fl(M + 0x44), fl(M + 0x40))
    )


w32(M + 4, 0)
keys[0xCB] = 0x80
kbd("Left pass 1")
kbd("Left pass 2")
keys[0xCD] = 0x80
kbd("+ Right pass 1")
kbd("+ Right pass 2")
keys[0xCB] = 0
kbd("Left released")
kbd("Right alone")
keys[0xCD] = 0
kbd("Right released")
kbd("none")
print("-- vibration device call: strength -> magnitude (duration, flags)")
for s in (0.5, 0.75, 1, -0.3, 1.4, 0.00005):
    eff.clear()
    e.call(0x4792E0, eax=0, stack=[e.f(s)])
    print(" ", s, eff)
print(
    "-- rebinding: BOOST on pad axis 5 as the very first change (refused with sound 9)"
)
snd = []
e.hook(0x51CE00, lambda e: snd.append(e.reg("eax")))
prof = e.call(0x4A0EA0).eax
T = 0x8D14F0 + prof * 10000
e.w(T, bytes(5000))
w32(0x8D8BD8 + prof * 8, 0)
gs = 0x8D9B14 + 0x1DC * prof
ev = e.alloc(0x1C)
w32(gs, 4)
e.hook(0x4A17C0, lambda e: 2)


def st(s):
    print(
        "  %-30s set found %d, count %d, sound %s, entries %s"
        % (
            s,
            struct.unpack("<i", struct.pack("<I", e.call(0x496920, eax=0).eax))[0],
            u(0x8D8BD8 + prof * 8),
            snd,
            [
                (
                    u(T + 0x14 + 24 * i + 16),
                    u(T + 0x14 + 24 * i + 4),
                    u(T + 0x14 + 24 * i + 8),
                )
                for i in range(20)
                if u(T + 0x14 + 24 * i + 16)
            ],
        )
    )


w32(ev, 0, 0, 2, 5, 0, 0x3F800000, 0)
e.call(0x4966E0, eax=0, edx=10, ebx=ev)
st("after refused BOOST axis")
w32(gs, 6)  # what the page does after every capture
for i in range(0x8B7B40, 0x8B7B40 + 600, 4):
    w32(i, 0)
for i in range(0x8B6B40, 0x8B6B40 + 0x400, 4):
    w32(i, 0)
e.call(0x496100, eax=0, edx=6)
print(
    "  type 6 installs: keyboard keys",
    [hex(i) for i in range(256) if u(0x8B6B40 + 4 * i)],
    "pad controls",
    [i for i in range(140) if u(0x8B7B40 + 4 * i)],
)
w32(ev, 0, 1, 2, 9, 7, 0x3F800000, 0)
e.call(0x4966E0, eax=0, edx=10, ebx=ev)
st("then BOOST on button 7")
