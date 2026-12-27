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
    live = P.L(int(n), W)
    r = live.r
    seen = [0]

    def snd():
        c = live.u(CNT)
        v = [live.u(BUF + 4 * (i & 31)) for i in range(seen[0], c)]
        seen[0] = c
        return v

    def key(*k, t=0.25):
        r.key(*k)
        time.sleep(t)
        live.say(*k, live.st()[1:], "sounds", snd())

    def press(k, ok):
        for _ in range(8):
            r.key(k)
            if live.wait(ok, 1.5):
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
            live.say("dump", tag, live.st())

        def sample(tag, sec, pat):
            log = open(W + tag + ".jsonl", "w")
            t0 = time.time()
            while time.time() - t0 < sec:
                try:
                    print(
                        json.dumps(
                            [
                                round(time.time() - t0, 3),
                                live.st()[1],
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

        def j(a, b):
            return b"\xe9" + struct.pack("<i", b - a - 5)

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
        live.wait(lambda: live.mod() in (0x3E, 0x13))
        time.sleep(2)
        r.write(CAVE, code + j(CAVE + len(code), 0x51CE0A))
        r.write(0x51CE00, j(0x51CE00, CAVE))
        time.sleep(1)
        if live.mod() == 0x3E:
            r.key("Return")
            time.sleep(1.5)
        if live.mod() == 12:
            r.key("Return")
        live.go(0x13)
        r.key("Return")
        live.go(0x3D)
        snd()
        if "chall" in what:
            key("Down")
            key("Return")
            live.go(2)
            key("Return", t=1.2)
            dump("theme")
            key("Return", t=0.05)
            sample("accept_theme", 1.2, ("CAR_ICON", "CAR_BK", "TITLE", "THEME"))
            dump("cars")
            snd()
            live.w(0x8DA218, 0)
            key("Right")
            key("Left", t=0.6)
            dump("locked")
            key("Return")
            live.w(0x8DA218, 1)
            key("Right")
            key("Left", t=0.6)
            threading.Timer(0.1, lambda: r.key("Return")).start()
            sample("accept_car", 1.0, ("CAR_ICON", "CAR_BK", "ICON_SEL"))
            live.go(0x17)
            snd()
            dump("instr0")
            for k in ("Right", "Right", "Right"):
                key(k, t=1)
                dump("instr_%d" % live.i(0x8DA534))
            key("Escape", t=1.5)
            live.go(2)
            dump("back")
            key("Escape", t=1.5)
            key("Escape", t=1.5)
            live.go(0x3D)
            key("Up")
        if "cup" in what:
            live.w(live.u(P.GF) + 0xC34, 3)
            live.say("591be4 before", live.i(0x591BE4), "chosen", live.gf(0xC34))
            key("Return")
            live.go(7)
            live.say("first cup index", live.i(0x591BE0), live.i(0x591BE4))
            dump("cmpsl_first")
            key("Return", t=0.8)
            live.say("box closed", live.st())
            dump("cmpsl")
            for k in ("Right", "Left", "Up", "Down"):
                row = []
                for s in range(14):
                    live.w(0x591BE0, s)
                    snd()
                    r.key(k + ":.12", gap=0.16)
                    row.append((live.i(0x591BE0) + 1, snd()))
                live.say(k, row)
            live.w(0x591BE0, 1)
            key("Left")
            key("Return")
            live.go(6)
            dump("cmpds")
            b = 0x8F9C20 + live.i(0x8D9830) * 0xAC
            for o, v in (
                (12, 1),
                (28, 1),
                (52, 2),
                (76, 3),
                (100, 4),
                (124, 5),
                (148, 6),
            ):
                live.w(b + o, v)
            key("Escape", t=1.5)
            live.go(7)
            key("Return")
            live.go(6)
            snd()
            key("c", t=0.8)
            dump("cmpds_c")
            key("c", t=0.8)
            key("Return")
            live.wait(lambda: live.gf(0xC10) == 3 and live.gf(0xBA0) == 0xF, 90)
            time.sleep(2)
            d = live.car()
            live.w(d + 0x1F4, 1)
            live.w(0x8E12CC, 1)
            live.w(0x8E12E8, live.u(0x8E12EC))
            time.sleep(0.6)
            press("Escape", lambda: live.mod() == 0x35)
            time.sleep(1.5)
            dump("pause")

            def foc():
                return live.u(0x8DA7D8)

            press("Up", lambda: foc() == 6)
            r.key("Return")
            time.sleep(1.5)
            dump("pause_box")
            for _ in range(6):
                r.key("Left")
                time.sleep(0.5)
                r.key("Return")
                if live.wait(lambda: live.mod() not in (0x35, 0x42), 8):
                    break
                r.key("Up")
                time.sleep(0.5)
            live.go(0x3A)
            dump("rcres")
            key("Return", t=0.9)
            dump("rcres_t")
            key("Return")
            live.go(0x44)
            dump("cmpr")
            key("Return")
            live.go(0x45)
            key("Return")
            if live.wait(lambda: live.mod() in (0x16, 0x47), 10) and live.mod() == 0x16:
                live.go(0x16)
                dump("high")
                old = live.u(0x5B1CCC)
                live.say("5b1ccc", hex(old))
                live.w(0x5B1CCC, 0xFFFFFFFF)
                time.sleep(0.6)
                dump("high_white")
                live.w(0x5B1CCC, old)
            live.say("end", live.st())
    finally:
        r.stop()


if __name__ == "__main__":
    main()
