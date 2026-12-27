#!/usr/bin/env python3
"""Vectors for `fr3_sim::controls`: random events through the original's race handlers (0x496a90 .. 0x497400, with the plugin's trigger hook) on a car
model with random state (emulator venv python).
usage: input_controls_vectors.py [SNAPSHOT] [--calls N] [--out FILE]"""

import argparse
import os
import random
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

ROOT = os.path.realpath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
)
args = argparse.ArgumentParser()
args.add_argument(
    "snapshot",
    nargs="?",
    default=ROOT + "/artifacts/reference/work/numeric-oracle/snapA",
)
args.add_argument("--calls", type=int, default=3000)
args.add_argument("--seed", type=int, default=1)
args.add_argument(
    "--out", default=ROOT + "/rust/crates/fr3-sim/tests/data/input_controls.txt"
)
opt = args.parse_args()
rnd = random.Random(opt.seed)
e = Emu(opt.snapshot, fpcw=0x1E7F)
u, w32 = e.ru32, e.wu32

for f in (
    0x40A580,
    0x40A640,
):  # the debug message of a pad axis with the keyboard as controller
    e.hook(f, lambda e: None)
session = u(0x592278)
body = u(u(u(session + 4) + 0x1B4) + 4)
M = u(body + 0xC0)
who = e.r(u(M), 1)[0]
SLOT = 0x8ECF88 + who * 0x31C
profile = u(0x8D9830)
P = 0x8D9960 + 0x1DC * profile
xpad = u(0x8B3210)
other = e.alloc(16)
HANDLERS = 0x8D8A20
FIELDS = (0x04, 0x1C, 0x14, 0x18, 0x20, 0x24, 0x28, 0x2C, 0x40, 0x44, 0xB4)

# the CTRLDATA records: the database list of the car's own one (nodes 0x20 before their record)
record = u(SLOT + 0x298)
first = record - 0x20
while u(first + 0xC):
    first = u(first + 0xC)
records = []
while first:
    records.append(first + 0x20)
    first = u(first + 0x10)

lines = [
    "# Race handlers of the original; made by scripts/reference/probes/input_controls_vectors.py.",
    "# table name: dpad input, joypad input | table controller automatic hold car-control : action phase xinput control value : model before = after",
    "# model: input, axis, accelerate target, brake target, their ramps, their XInput pedals, raw steer, steer, gear time",
]
for a in records:
    name = e.r(a, 24).split(b"\0")[0].decode()
    lines.append(f"table {name} " + " ".join(f"{x:08x}" for x in u(a + 0x20, 20)))
ev = e.alloc(0x1C)
handlers = [
    (a, k)
    for a in (1, 2, 4, 5, 6, 8, 9, 10)
    for k in range(5)
    if u(HANDLERS + 20 * a + 4 * k)
]


def value():
    r = rnd.random()
    if r < 0.5:
        return rnd.random()
    if r < 0.8:
        return rnd.choice(
            (
                0,
                0.02,
                0.04,
                0.05,
                0.1,
                0.2,
                0.39,
                0.4,
                0.5,
                0.51,
                0.49,
                0.61,
                0.9,
                0.95,
                1,
            )
        )
    return 0.5 + rnd.uniform(-0.02, 0.02)


while len(lines) < opt.calls:
    action, phase = rnd.choice(handlers)
    e.save()
    t = rnd.randrange(len(records))
    controller = rnd.choice((1, 2, 2, 3))
    automatic, hold = rnd.randrange(2), int(rnd.random() < 0.2)
    control = 5 if rnd.random() < 0.95 else rnd.choice((1, 6))
    xinput = rnd.randrange(2) if phase == 0 else 0
    axis = rnd.choice((0, 1, 2, 2, 5, 5)) if phase == 0 else 0
    v = value() if phase == 0 else 1.0 if phase in (1, 3) else 0.0
    w32(SLOT + 0x298, records[t])
    w32(P + 0x1AC, controller)
    w32(P + 0xE0, automatic)
    e.w(M + 0x12, bytes([hold]))
    w32(body + 0x11C, control)
    w32(0x8B3210, xpad if xinput else other)
    w32(M + 4, rnd.choice((1, 1 | rnd.randrange(0x1000))))
    for f in FIELDS[1:]:
        e.wf32(M + f, rnd.choice((0.0, rnd.uniform(-1, 1))))
    before = [u(M + f) for f in FIELDS]
    source = 2 if phase == 0 else 0
    w32(ev, 0, phase, source, axis, 0, struct.unpack("<I", struct.pack("<f", v))[0], 0)
    bits = u(ev + 0x14)
    e.call(u(HANDLERS + 20 * action + 4 * phase), eax=ev)
    after = [u(M + f) for f in FIELDS]
    e.restore()
    lines.append(
        f"{t} {controller} {automatic} {hold} {control} : {action} {phase} {xinput} {axis} {bits:08x} : "
        + " ".join(f"{x:x}" for x in before)
        + " = "
        + " ".join(f"{x:x}" for x in after)
    )
with open(opt.out, "w") as f:
    f.write("\n".join(lines) + "\n")
print(opt.out, len(lines), os.path.getsize(opt.out))
