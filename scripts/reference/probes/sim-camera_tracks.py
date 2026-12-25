#!/usr/bin/env python3
"""Poses of the stored cameras of all tracks from the original's own code: the curves are prepared by the loader's loop (0x43a104 .. 0x43a2b9) and read by 0x4380e0.
FR3_CAMERA_RECORDS=IN cargo test --release -p fr3-sim --test sim-camera_tracks      writes the records of the model files
PY sim-camera_tracks.py SNAPSHOT IN OUT                                             a line per track: name, checksum of each camera (fr3-sim/tests/data/sim-camera_tracks.txt)"""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from importlib import import_module  # noqa: E402

from emu import Emu  # noqa: E402

TIMES = (0.0, 0.0166, 0.37, 1.1, 1.93, 2.9, 5.03, 7.7, 21.0)


def main():
    snap, src, out = sys.argv[1:]
    e = Emu(snap)
    import_module("sim-camera_data").hardware_sines(e)
    m = e.alloc(64)
    scene, curves, keys, record, group = (
        e.alloc(n) for n in (0x100, 12 * 16, 0x34 * 4000, 0x68, 8)
    )
    code = 0x8FDC00  # unused tail of .bss: a frame for the loader's loop, which ends at 0x43a2b9
    late = 0
    lines, result = open(src).read().splitlines(), []
    while lines:
        name, count = lines.pop(0).split()
        sums = []
        for _ in range(int(count)):
            words, *tracks = lines.pop(0).split("|")
            w = [int(x, 16) for x in words.split()]
            e.wu32(record, *w[15:22], *w[1:15])
            e.wu32(record + 0x60, group if tracks else 0)
            e.wu32(group, len(tracks), curves)
            at = 0
            for i, t in enumerate(tracks):
                channel, *v = t.split()
                v = [int(x, 16) for x in v]
                n = len(v) // 6
                e.w(
                    curves + 12 * i,
                    struct.pack("<HHBBHI", n, 0, 0, 0, int(channel), keys + 0x34 * at),
                )
                for k in range(n):
                    q = v[6 * k : 6 * k + 6]
                    e.w(keys + 0x34 * (at + k), bytes(0x34))
                    e.wu32(keys + 0x34 * (at + k), q[0], q[1], *q[2:])
                late += v[0] != 0
                at += n
            if tracks:
                e.wu32(scene + 0x4C, curves)
                old = e.ru32(0x752D08)
                e.wu32(0x752D08, scene)
                prepare(e, code, len(tracks))
                e.wu32(0x752D08, old)
            s = 0x811C9DC5
            for t in TIMES:
                fov = e.call(0x4380E0, eax=record, stack=[e.f(t), m]).st0
                for x in [
                    *(x for r in range(4) for x in e.ru32(m + 16 * r, 3)),
                    e.f(fov),
                ]:
                    s = ((s ^ x) * 0x01000193) & 0xFFFFFFFF
            sums.append(f"{s:x}")
        result.append(" ".join([name, *sums]))
    with open(out, "w") as f:
        f.write("\n".join(result) + "\n")
    print(
        sum(len(r.split()) - 1 for r in result),
        "cameras,",
        late,
        "curves that begin after 0",
    )


def prepare(e, code, count):
    """A little routine in place of the loader's beginning: a frame, EBX = the number of curves, then its loop. It ends in our hook."""
    if not hasattr(e, "loop"):
        # push ebp; pushad; mov ebp,esp; sub esp,0x200; mov ebx,eax; jmp 0x43a0ed
        body = b"\x55\x60\x89\xe5\x81\xec\x00\x02\x00\x00\x89\xc3"
        body += b"\xe9" + struct.pack("<i", 0x43A0ED - (code + len(body) + 5))
        end = code + 0x80  # mov esp,ebp; popad; pop ebp; ret
        e.w(end, b"\x89\xec\x61\x5d\xc3")
        e.w(code, body)
        e.w(0x43A2B9, b"\xe9" + struct.pack("<i", end - 0x43A2BE))
        e.loop = True
    e.call(code, eax=count)


if __name__ == "__main__":
    main()
