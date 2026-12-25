#!/usr/bin/env python3
"""The exe's own mixer pass (0x472a90) with play / pause / resume, on fake DirectSound buffers in emu.py: no game, no sound device, no snapshot.
  ~/.local/share/fr3-tools/venv/bin/python audio-effects_mixer.py
Each case prints the device calls the exe makes and the channel states (0 to start, 1 playing, 2 stopped, 3 paused). Checked with asserts; docs/original/audio-effects.md 2.
The bare exe only (static image): FR3AddOns' start hook (rewind, PitchFloor) and its 64 voices are not in it."""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
import importlib.util

sp = importlib.util.spec_from_file_location(
    "m",
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "audio-effects_model.py"),
)
m = importlib.util.module_from_spec(sp)
sp.loader.exec_module(m)
e = Emu(None)
LOG = []
END = set()
vt = e.alloc(0x80)
code = e.alloc(0x200)
e.w(code, b"\xc3" * 0x200)


def meth(off, name, args):
    a = code + off * 4
    e.wu32(vt + off, a)

    def fn(e):
        s = (
            e.ru32(e.reg("esp"), 1 + args)[1:]
            if args > 1
            else [e.ru32(e.reg("esp") + 4)]
        )
        b = NAME[s[0]]
        if name == "GetStatus":
            e.wu32(s[1], 0 if b in END else 1)
        else:
            LOG.append(
                (b, name)
                + tuple(struct.unpack("<i", struct.pack("<I", x))[0] for x in s[1:])
            )
        return 0

    e.hook(a, fn, pop=4 * args)


for o, n, k in (
    (0x24, "GetStatus", 2),
    (0x30, "Play", 4),
    (0x34, "SetPosition", 2),
    (0x3C, "SetVolume", 2),
    (0x40, "SetPan", 2),
    (0x44, "SetFrequency", 2),
    (0x48, "Stop", 1),
):
    meth(o, n, k)
e.hook(0x475990, lambda _: 0)
e.hook(0x475DA0, lambda _: 0)
for a in (0x5906D4, 0x5906E4, 0x5906E8):
    e.wu32(a, 1)
e.wu32(0x8B1330, 120, 190000)
e.w(0x8B1B40, struct.pack("<256i", *m.VOLTAB))
e.wf32(0x5906F4, 1.0)
NAME = {}
LIS = e.alloc(0x60)
e.w(LIS, bytes(0x60))
e.wf32(LIS, 1.0)  # right row = +x, at the origin
HEAD = [0]


def channel(name, pos, vol, freq=22050, listener=True, dmin=1.0, dmax=50.0):
    b = e.alloc(8)
    e.wu32(b, vt)
    NAME[b] = name
    ch = e.alloc(0xA0)
    em = e.alloc(0x38)
    n = e.alloc(12)
    e.w(ch, bytes(0xA0))
    e.w(em, bytes(0x38))
    e.wu32(ch, b)
    e.wu32(ch + 0x54, 2)
    e.wu32(ch + 0x68, freq)
    e.wu32(ch + 0x70, 22050)
    e.wf32(ch + 0x78, 1.0)
    e.wf32(ch + 0x7C, vol)
    e.wu32(ch + 0x94, em)
    e.wf32(em, *pos)
    e.wf32(em + 0x24, dmin, dmax)
    e.wu32(em + 0x2C, LIS if listener else 0)
    e.wu32(em + 0x30, ch)
    e.wu32(n, em, 0, HEAD[0])
    HEAD[0] = n
    e.wu32(0x5906CC, n)
    return ch, em


def frame():
    LOG.clear()
    e.call(0x472A90)
    return list(LOG)


def state(c):
    return e.ru32(c[0] + 0x54)


def clear():
    HEAD[0] = 0
    e.wu32(0x5906CC, 0)


def play(c, bits):
    e.call(0x472250, eax=c[1], edx=bits)


# 1. one-shot triggered out of earshot: kept, and heard when the listener comes near
c = channel("far", (60, 0, 0), 0.5)
play(c, 2)
r = frame()
print("one-shot at 60 m, max 50:", r, "state", state(c))
assert r == [] and state(c) == 0
e.wf32(LIS + 0x30, 30.0)
r = frame()
print("  listener comes to 30 m :", r, "state", state(c))
assert ("far", "Play", 0, 0, 0) in r and state(c) == 1
e.wf32(LIS + 0x30, 0.0)
r = frame()
print("  and leaves again       :", r, "state", state(c))
assert state(c) == 2
clear()
# 2. a loop that becomes inaudible restarts from its first frame
c = channel("loop", (10, 0, 0), 0.5)
play(c, 1)
frame()
e.wf32(c[0] + 0x7C, 0.0)
r = frame()
print("loop at volume 0:", r, "state", state(c))
assert r == [("loop", "Stop"), ("loop", "SetPosition", 0)] and state(c) == 0
clear()
# 3. sound exactly at the listener: full volume, centre
c = channel("here", (0, 0, 0), 0.5)
play(c, 2)
r = frame()
print("distance 0:", r, "final volume, pan", e.rf32(c[0] + 0x88, 2))
assert e.rf32(c[0] + 0x88, 2) == [0.5, 0.0] or tuple(e.rf32(c[0] + 0x88, 2)) == (
    0.5,
    0.0,
)
clear()
# 4. sides: DirectSound pan > 0 silences the left
for x in (20.0, -20.0):
    c = channel("side", (x, 0, 0), 1.0)
    play(c, 2)
    r = frame()
    print("sound at x =", x, r)
    clear()
# 5. more audible channels than voices: the quietest wait in state 0
cs = [channel(f"v{i}", (0, 0, 0), 0.1 + 0.02 * i, listener=False) for i in range(20)]
for c in cs:
    play(c, 1)
frame()
s = [state(c) for c in cs]
print("20 channels, 16 voices:", s)
assert s == [0] * 4 + [1] * 16
e.wf32(cs[0][0] + 0x7C, 1.0)
r = frame()
print(
    "  channel 0 raised to 1.0:",
    [x for x in r if x[1] in ("Play", "Stop")],
    [state(c) for c in cs][:6],
)
clear()
# 6. pause and resume: no rewind; a one-shot that has ended stays stopped
a, b, d = (
    channel("loop", (0, 0, 0), 0.5, listener=False),
    channel("ended", (0, 0, 0), 0.5, listener=False),
    channel("pending", (60, 0, 0), 0.5),
)
play(a, 1)
play(b, 2)
play(d, 2)
frame()
END.add("ended")
frame()
LOG.clear()
e.call(0x4722C0)
print("pause:", list(LOG), [state(c) for c in (a, b, d)])
r = frame()
assert r == []
e.call(0x4722E0)
r = frame()
print("resume:", r, [state(c) for c in (a, b, d)])
assert r == [("loop", "Play", 0, 0, 1)]
print("all cases as described in the document")
