#!/usr/bin/env python3
"""Drive the original's setup screens and log every interface sound (51ce00) and announcer sample (51d5d0) it asks for, by patching
two small recorders into the running copy's memory (its data section is executable). Prints, per key: focus object, state, sounds.
usage: ui-race-setup_sounds.py INSTANCE STEP...    STEP: X keysym[*count]; '@s' wait; '#name' screenshot + tree; '?0xADDR:type' read; '!liv' stored livery letters; '!cars' race participants;
  '~0xADDR=value' write u32; '%name:secs:keysym' press and sample 200 Hz (track table, turntable) into name.tl; '=text' prints a remark; '+text' waits until SCREEN/focus contains text
Output directory: artifacts/reference/work/ui-race-setup-check/"""

import sys
import time
import json
import struct
import os
import io
import contextlib
import importlib.util

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("t", H + "/ui-engine_tree.py")
T = importlib.util.module_from_spec(sp)
sp.loader.exec_module(T)
W = H + "/../../../artifacts/reference/work/ui-race-setup-check/"
CAVE = 0x5A4000
BUF = CAVE + 0x100


def recorder(r, at, n, tag, cave):
    orig = r.mem(at, n)

    def u(v):
        return struct.pack("<I", v)

    # sampler columns: time, frame dt, exit pending, module state, record class, table on, track info on, track slot 0 y, slot 5 y, slot 5 on, car slot 0 y, turntable x
    # pushfd; push ecx; mov ecx,[BUF]; and ecx,1023; mov [BUF+8+ecx*8],eax; mov dword [BUF+12+ecx*8],tag; inc dword [BUF]; pop ecx; popfd; original; jmp back
    c = (
        b"\x9c\x51\x8b\x0d"
        + u(BUF)
        + b"\x81\xe1"
        + u(1023)
        + b"\x89\x04\xcd"
        + u(BUF + 8)
        + b"\xc7\x04\xcd"
        + u(BUF + 12)
        + u(tag)
        + b"\xff\x05"
        + u(BUF)
        + b"\x59\x9d"
        + orig
    )
    c += b"\xe9" + struct.pack("<i", at + n - (cave + len(c) + 5))
    r.write(cave, c)
    r.write(at, b"\xe9" + struct.pack("<i", cave - at - 5))


def main():
    n, *steps = sys.argv[1:]
    os.makedirs(W, exist_ok=True)
    r = Ref(n)
    try:
        print("pid", r.start("640x480", wait=13), flush=True)
        m = open(f"/proc/{r.pid()}/mem", "rb", 0)

        def rd(a, n):
            m.seek(a)
            return m.read(n)

        assert not any(rd(CAVE, 0x2200)), "cave in use"
        recorder(r, 0x51CE00, 10, 1, CAVE)
        recorder(r, 0x51D5D0, 10, 2, CAVE + 0x80)
        last = 0

        def report(k):
            nonlocal last
            n = r.u32(BUF)
            s = [
                struct.unpack("<2I", rd(BUF + 8 + 8 * (i & 1023), 8))
                for i in range(last, n)
            ]
            last = n
            name = ""
            try:
                t = list(T.tree(rd))
                x = [o for o in t if o["focus"]]
                name = f"{t[0]['id']} / {(x[0]['id'] or '%.0f,%.0f' % (x[0]['x'], x[0]['y'])) if x else '-'}"
            except Exception as e:
                name = repr(e)
            print(
                f"{k:14s} {name:34s} state {r.u32(0x591A80)} ",
                " ".join(("sound " if t == 1 else "speech ") + hex(v) for v, t in s),
                flush=True,
            )

        def where():
            t = list(T.tree(rd))
            x = [o for o in t if o["focus"]]
            return f"{t[0]['id']}/{x[0]['id'] if x else '-'}"

        report("start")
        for k in steps:
            if k[0] == "@":
                time.sleep(float(k[1:]))
            elif k[0] == "+":
                t0 = time.time()
                while time.time() - t0 < 20:
                    try:
                        if k[1:] in where():
                            break
                    except Exception:
                        pass
                    time.sleep(0.1)
                else:
                    print("NOT REACHED", k, where(), flush=True)
                time.sleep(0.5)
            elif k[0] == "=":
                print(k[1:], flush=True)
            elif k[0] == "?":
                a, t = k[1:].split(":")
                print(k, r.get(int(a, 0), t), flush=True)
            elif (
                k == "!liv"
            ):  # stored letters of the car on show, per profile slot and player
                c = rd(r.u32(0x591B14), 1)[0]
                print(
                    "car index",
                    c,
                    "player",
                    r.u32(0x591AEC),
                    "letters",
                    [
                        [
                            r.u32(r.u32(0x8D9A58 + 476 * s + 4 * p) + 4 * c)
                            if r.u32(0x8D9A58 + 476 * s + 4 * p)
                            else None
                            for p in (0, 1)
                        ]
                        for s in range(3)
                    ],
                    flush=True,
                )
            elif (
                k == "!cars"
            ):  # race participants: car, player index, control, livery letter
                g = r.u32(0x5917B4)
                q = r.u32(g + 0x8C)
                print("menu letters", r.u32(g + 0xC08, 2), end=" ")
                while q:
                    b = rd(q, 0x6C)
                    print(
                        b[:0x40].split(b"\0")[0].decode(),
                        struct.unpack_from("<3i", b, 0x44),
                        end=" ",
                    )
                    q = struct.unpack_from("<I", b, 0x68)[0]
                print(flush=True)
            elif k[0] == "~":
                a, v = k[1:].split("=")
                r.write(
                    (r.u32(0x5917B4) if a[0] == "g" else 0) + int(a.lstrip("g"), 0),
                    struct.pack("<I", int(v, 0)),
                )
            elif k[0] == "#":
                f = io.StringIO()
                with contextlib.redirect_stdout(f):
                    T.show(rd)
                open(W + k[1:] + ".txt", "w").write(f.getvalue())
                r.shot(W + k[1:] + ".png")
            elif k[0] == "%":
                name, secs, key = k[1:].split(":")
                r.xdo("keydown", key)
                time.sleep(0.2)
                r.xdo("keyup", key)
                t0 = time.time()
                prev = None
                with open(W + name + ".tl", "w") as f:
                    while time.time() - t0 < float(secs):
                        try:

                            def vis(p):
                                return struct.unpack_from(
                                    "<4f", rd(r_u(rd, r_u(rd, p) + 4), 16)
                                ) + (rd(r_u(rd, r_u(rd, p) + 4) + 0xA4, 1)[0] >> 5 & 1,)

                            s = [
                                r_u(rd, 0x5918CC),
                                r_u(rd, 0x591A80),
                                r_u(rd, 0x591FE8),
                                vis(0x591FC0)[4],
                                vis(0x591FBC)[4],
                                round(vis(0x8DA910)[1], 4),
                                round(vis(0x8DA924)[1], 4),
                                vis(0x8DA924)[4],
                                round(vis(0x8DA168)[1], 4),
                                round(struct.unpack("<f", rd(0x591B1C, 4))[0], 3),
                            ]
                        except Exception as e:
                            s = [repr(e)]
                        if s != prev:
                            print(
                                json.dumps(
                                    [
                                        round(time.time() - t0, 4),
                                        round(
                                            struct.unpack("<f", rd(0x5879F4, 4))[0], 4
                                        ),
                                    ]
                                    + s
                                ),
                                file=f,
                            )
                            prev = s
                        time.sleep(0.004)
                report(k)
            else:
                key, _, c = k.partition("*")
                for _ in range(int(c or 1)):
                    r.key(key + ":.28")
                    time.sleep(0.6)
                    report(key)
    finally:
        r.stop()


def r_u(rd, a):
    return struct.unpack("<I", rd(a, 4))[0]


if __name__ == "__main__":
    main()
