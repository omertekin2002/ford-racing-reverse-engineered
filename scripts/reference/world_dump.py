#!/usr/bin/env python3
"""Writes the state of the original's race as a small image file for the Rust tests (fr3_base::mem::Image, fr3_sim::World::load).

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY world_dump.py SNAPSHOT OUT.bin                                     the snapshot itself, state "start"
  $PY world_dump.py SNAPSHOT OUT.bin --ticks 1,2,60 --script "0:t=1"     states "start", "1", "2", "60": after that many ticks of trace.py's control script
  $PY world_dump.py SNAPSHOT OUT.bin --around 0x50c910 --hit 3 [--script S]   states "before" and "after" one call of a function during a tick (the 3rd call)

In a probe:   from world_dump import Dump;  from trace import Sim
  s = Sim(SNAP); d = Dump(SNAP)
  d.state('before', s.rd); s.call(0x4fdbf0, eax=body); d.state('after', s.rd); d.save('rust/crates/fr3-sim/tests/data/x.bin')
  Dump(SNAP, extra=[(addr, len)])    adds memory that World::load does not read (arguments, results); in Rust: Loader::get
SNAPSHOT is a directory of navigate.py, taken between two ticks. Which memory a world needs is asked from the Rust loader itself (example world_ranges), so the
crate must compile; the answer is kept in SNAPSHOT/world_ranges.txt (delete it after a change of the structs, or pass --fresh).
An image is about 100 to 200 KB. File: u32 size + zlib of: "FR3MEM1\\0", u32 states; each: u32 n, name, u32 segments, each u32 address, u32 length, bytes. States after
the first hold only what differs from the first."""

import argparse
import os
import struct
import subprocess
import sys
import zlib

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../..")
sys.path.insert(0, R + "/scripts/reference")


def ranges(snapshot, fresh=False):
    f = snapshot + "/world_ranges.txt"
    if fresh or not os.path.exists(f):
        env = dict(
            os.environ, CARGO_TARGET_DIR=R + "/rust/target", CARGO_BUILD_JOBS="2"
        )
        t = subprocess.run(
            [
                "cargo",
                "run",
                "-q",
                "--release",
                "-p",
                "fr3-sim",
                "--example",
                "world_ranges",
                os.path.abspath(snapshot),
            ],
            cwd=R + "/rust",
            env=env,
            stdout=subprocess.PIPE,
            text=True,
            check=True,
        ).stdout
        open(f, "w").write(t)
    return [tuple(int(x, 16) for x in line.split()) for line in open(f)]


class Dump:
    def __init__(d, snapshot, extra=(), fresh=False):
        d.ranges = []
        for a, n in sorted(ranges(snapshot, fresh) + list(extra)):  # merge what touches
            if d.ranges and a <= d.ranges[-1][0] + d.ranges[-1][1]:
                b, m = d.ranges[-1]
                d.ranges[-1] = (b, max(m, a + n - b))
            else:
                d.ranges.append((a, n))
        d.states = []

    def state(d, name, rd):
        """rd(address, length) -> bytes: Sim.rd, Game.rd or Emu.r"""
        d.states.append((name, [rd(a, n) for a, n in d.ranges]))

    def save(d, path):
        out = b"FR3MEM1\0" + struct.pack("<I", len(d.states))
        first = d.states[0][1]
        for i, (name, data) in enumerate(d.states):
            seg = []
            for (a, n), x, y in zip(d.ranges, data, first, strict=False):
                if i == 0:
                    seg.append((a, x))
                    continue
                o = 0
                while o < n:  # runs of 64-byte blocks that differ
                    if x[o : o + 64] == y[o : o + 64]:
                        o += 64
                        continue
                    b = o
                    while o < n and x[o : o + 64] != y[o : o + 64]:
                        o += 64
                    seg.append((a + b, x[b:o]))
            nm = name.encode()
            out += struct.pack("<I", len(nm)) + nm + struct.pack("<I", len(seg))
            out += b"".join(struct.pack("<II", a, len(x)) + x for a, x in seg)
        os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
        with open(path, "wb") as f:
            f.write(struct.pack("<I", len(out)) + zlib.compress(out, 9))
        print(path, [n for n, _ in d.states], os.path.getsize(path), "bytes")


def main():
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument("snapshot")
    p.add_argument("out")
    p.add_argument("--ticks", default="")
    p.add_argument("--script", default="")
    p.add_argument("--index", type=int)
    p.add_argument("--around", type=lambda x: int(x, 16))
    p.add_argument("--hit", type=int, default=1)
    p.add_argument(
        "--after-ticks",
        type=int,
        default=0,
        help="with --around: run this many ticks first",
    )
    p.add_argument("--fresh", action="store_true")
    a = p.parse_args()
    from trace import Sim, script

    ctl = script(a.script)

    def step(s, i):
        human = [c for c in s.cars() if s._u(c[2] + 0x11C) == 5]
        if human and a.script:
            s.controls(human[0], **ctl(i))
        s.tick()

    def around(back, seen):
        """One run; hooks must exist before the code is first translated, so the return address comes from a run before."""
        s = Sim(a.snapshot, index=a.index)
        n = {"calls": 0, "sp": None, "armed": False}

        def enter(e):
            if not n["armed"]:
                return
            n["calls"] += 1
            if n["calls"] == a.hit:
                n["sp"] = e.reg("esp")
                seen("before", s, e.ru32(n["sp"]))

        def leave(e):
            if n["sp"] is not None and e.reg("esp") > n["sp"]:
                n["sp"] = None
                seen("after", s, 0)

        s.e.watch(a.around, enter)
        if back:
            s.e.watch(back, leave)
        for i in range(a.after_ticks + 1):
            n["armed"] = i == a.after_ticks
            step(s, i)
        return n["calls"]

    if a.around:
        back = []
        calls = around(0, lambda name, s, b: back.append(b))
        assert back, f"the function ran only {calls} times in this tick"
        d = Dump(a.snapshot, fresh=a.fresh)

        def seen(name, s, b):
            d.state(name, s.rd)
            if name == "before":
                e = s.e
                print(
                    "call",
                    hex(a.around),
                    "eax edx ebx ecx",
                    *(hex(e.reg(r)) for r in ("eax", "edx", "ebx", "ecx")),
                    end=" ",
                )
                print(
                    "stack",
                    *(hex(x) for x in e.ru32(e.reg("esp") + 4, 6)),
                    "tick_dt substep",
                    *map(s._f, (0x8E3550, 0x5948C8)),
                )

        around(back[0], seen)
        assert len(d.states) == 2, "the function did not return to its caller"
    else:
        s = Sim(a.snapshot, index=a.index)
        d = Dump(a.snapshot, fresh=a.fresh)
        d.state("start", s.rd)
        ticks = [int(x) for x in a.ticks.split(",") if x]
        for i in range(max(ticks, default=0)):
            step(s, i)
            if i + 1 in ticks:
                d.state(str(i + 1), s.rd)
    d.save(a.out)


if __name__ == "__main__":
    main()
