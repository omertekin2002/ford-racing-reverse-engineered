#!/usr/bin/env python3
"""Live checks of ui-career.md with a log of every UI sound (51ce00 is redirected into the unused tail of .bss, which records its argument):
all 56 arrow keys of CMPSL, first cup on show, C on CMPDS, INSTR models per difficulty, accept on the challenge car page, lines of HIGH.UI (line colour forced to white).
usage: ui-career_check.py INSTANCE SIZE OUTDIR [cup|chall]...     (OUTDIR under artifacts/reference/work/ui-career-check/)"""

import sys
import os
import signal
import time
import json
import struct
import io
import contextlib
import importlib.util
import threading

H = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [H + "/..", H]


def imp(n, f):
    s = importlib.util.spec_from_file_location(n, H + "/" + f)
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


T = imp("T", "ui-engine_tree.py")
P = imp("P", "progression_live.py")
CAVE, CNT, BUF = 0x8FDD00, 0x8FDD40, 0x8FDD80


def main():
    n, size, out, *what = sys.argv[1:]
    W = (
        os.path.realpath(H + "/../../../artifacts/reference/work")
        + "/ui-career-check/"
        + out
        + "/"
    )
    l = P.L(int(n), W)
    r = l.r
    seen = [0]

    def snd():
        c = l.u(CNT)
        v = [l.u(BUF + 4 * (i & 31)) for i in range(seen[0], c)]
        seen[0] = c
        return v

    def key(*k, t=0.25):
        r.key(*k)
        time.sleep(t)
        l.say(*k, l.st()[1:], "sounds", snd())

    def press(k, ok):
        for _ in range(8):
            r.key(k)
            if l.wait(ok, 1.5):
                return

    signal.signal(signal.SIGTERM, lambda *a: sys.exit("terminated"))
    try:
        print("pid", r.start(size=size), flush=True)
        m = open(f"/proc/{r.pid()}/mem", "rb", 0)

        def rd(a, k):
            m.seek(a)
            return m.read(k)

        def dump(tag):
            f = io.StringIO()
            with contextlib.redirect_stdout(f):
                try:
                    T.show(rd)
                except Exception as e:
                    print("ERR", e)
            open(W + tag + ".txt", "w").write(f.getvalue())
            r.shot(W + tag + ".png")
            l.say("dump", tag, l.st())

        def sample(tag, sec, pat):
            log = open(W + tag + ".jsonl", "w")
            t0 = time.time()
            while time.time() - t0 < sec:
                try:
                    print(
                        json.dumps(
                            [
                                round(time.time() - t0, 3),
                                l.st()[1],
                                {
                                    x["id"]: [round(x[k], 1) for k in "xywh"]
                                    + [x.get("col"), x.get("fcol"), x.get("text")]
                                    for x in T.tree(rd)
                                    if x["visible"]
                                    and any((x["id"] or "").startswith(p) for p in pat)
                                },
                            ]
                        ),
                        file=log,
                    )
                except Exception as e:
                    print(json.dumps(str(e)), file=log)
                time.sleep(0.01)

        j = lambda a, b: b"\xe9" + struct.pack("<i", b - a - 5)
        code = (
            bytes.fromhex("5251")
            + b"\x8b\x0d"
            + struct.pack("<I", CNT)
            + bytes.fromhex("83e11f")
            + b"\x89\x04\x8d"
            + struct.pack("<I", BUF)
            + b"\xff\x05"
            + struct.pack("<I", CNT)
            + bytes.fromhex("59c1e0028b90b0908f00")
        )
        l.wait(lambda: l.mod() in (0x3E, 0x13))
        time.sleep(2)
        r.write(CAVE, code + j(CAVE + len(code), 0x51CE0A))
        r.write(0x51CE00, j(0x51CE00, CAVE))
        time.sleep(1)
        if l.mod() == 0x3E:
            r.key("Return")
            time.sleep(1.5)
        if l.mod() == 12:
            r.key("Return")
        l.go(0x13)
        r.key("Return")
        l.go(0x3D)
        snd()
        if "chall" in what:
            key("Down")
            key("Return")
            l.go(2)
            key("Return", t=1.2)
            dump("theme")
            key("Return", t=0.05)
            sample("accept_theme", 1.2, ("CAR_ICON", "CAR_BK", "TITLE", "THEME"))
            dump("cars")
            snd()
            l.w(0x8DA218, 0)
            key("Right")
            key("Left", t=0.6)
            dump("locked")
            key("Return")
            l.w(0x8DA218, 1)
            key("Right")
            key("Left", t=0.6)
            threading.Timer(0.1, lambda: r.key("Return")).start()
            sample("accept_car", 1.0, ("CAR_ICON", "CAR_BK", "ICON_SEL"))
            l.go(0x17)
            snd()
            dump("instr0")
            for k in ("Right", "Right", "Right"):
                key(k, t=1)
                dump("instr_%d" % l.i(0x8DA534))
            key("Escape", t=1.5)
            l.go(2)
            dump("back")
            key("Escape", t=1.5)
            key("Escape", t=1.5)
            l.go(0x3D)
            key("Up")
        if "cup" in what:
            l.w(l.u(P.GF) + 0xC34, 3)
            l.say("591be4 before", l.i(0x591BE4), "chosen", l.gf(0xC34))
            key("Return")
            l.go(7)
            l.say("first cup index", l.i(0x591BE0), l.i(0x591BE4))
            dump("cmpsl_first")
            key("Return", t=0.8)
            l.say("box closed", l.st())
            dump("cmpsl")
            for k in ("Right", "Left", "Up", "Down"):
                row = []
                for s in range(14):
                    l.w(0x591BE0, s)
                    snd()
                    r.key(k + ":.12", gap=0.16)
                    row.append((l.i(0x591BE0) + 1, snd()))
                l.say(k, row)
            l.w(0x591BE0, 1)
            key("Left")
            key("Return")
            l.go(6)
            dump("cmpds")
            b = 0x8F9C20 + l.i(0x8D9830) * 0xAC
            for o, v in (
                (12, 1),
                (28, 1),
                (52, 2),
                (76, 3),
                (100, 4),
                (124, 5),
                (148, 6),
            ):
                l.w(b + o, v)
            key("Escape", t=1.5)
            l.go(7)
            key("Return")
            l.go(6)
            snd()
            key("c", t=0.8)
            dump("cmpds_c")
            key("c", t=0.8)
            key("Return")
            l.wait(lambda: l.gf(0xC10) == 3 and l.gf(0xBA0) == 0xF, 90)
            time.sleep(2)
            d = l.car()
            l.w(d + 0x1F4, 1)
            l.w(0x8E12CC, 1)
            l.w(0x8E12E8, l.u(0x8E12EC))
            time.sleep(0.6)
            press("Escape", lambda: l.mod() == 0x35)
            time.sleep(1.5)
            dump("pause")
            foc = lambda: l.u(0x8DA7D8)
            press("Up", lambda: foc() == 6)
            r.key("Return")
            time.sleep(1.5)
            dump("pause_box")
            for _ in range(6):
                r.key("Left")
                time.sleep(0.5)
                r.key("Return")
                if l.wait(lambda: l.mod() not in (0x35, 0x42), 8):
                    break
                r.key("Up")
                time.sleep(0.5)
            l.go(0x3A)
            dump("rcres")
            key("Return", t=0.9)
            dump("rcres_t")
            key("Return")
            l.go(0x44)
            dump("cmpr")
            key("Return")
            l.go(0x45)
            key("Return")
            if l.wait(lambda: l.mod() in (0x16, 0x47), 10) and l.mod() == 0x16:
                l.go(0x16)
                dump("high")
                old = l.u(0x5B1CCC)
                l.say("5b1ccc", hex(old))
                l.w(0x5B1CCC, 0xFFFFFFFF)
                time.sleep(0.6)
                dump("high_white")
                l.w(0x5B1CCC, old)
            l.say("end", l.st())
    finally:
        r.stop()


if __name__ == "__main__":
    main()
