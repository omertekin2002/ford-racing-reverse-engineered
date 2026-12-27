#!/usr/bin/env python3
"""Drive the live original through the career screens: object tree + picture per step, optional timeline of what changes.
usage: ui-career_live.py INSTANCE SIZE OUTDIR STEP...      (OUTDIR under artifacts/reference/work/ui-career/)
STEP: KeyName | dump:TAG | wait:MODULE | sleep:S | on:TAG / off (sample the visible tree to TAG.jsonl) | poke:ADDR:VALUE | pokep:PROFILE_OFFSET:VALUE
 | cheat | race:PLACE | to:MODULE (Return until) | cup:FIELD_OFFSET:VALUE | unlock:TYPE:INDEX:ON | get:ADDR:TYPE"""

import sys
import os
import time
import json
import threading
import io
import contextlib
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [H + "/..", H]


def imp(n, f):
    s = importlib.util.spec_from_file_location(n, H + "/" + f)
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


T = imp("T", "ui-engine_tree.py")
P = imp("P", "progression_live.py")


def main():
    n, size, out, *steps = sys.argv[1:]
    W = H + "/../../../artifacts/reference/work/ui-career/" + out + "/"
    live = P.L(int(n), W)
    r = live.r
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

        run = [None]
        mark = [""]

        def samp(log):
            t0 = time.time()
            last = {}
            while run[0]:
                try:
                    now = {}
                    for x in T.tree(rd):
                        if x["visible"]:
                            now[x["id"] or hex(x["obj"])] = [
                                round(x[k], 1) for k in "xywh"
                            ] + [
                                x["state"],
                                x["highlighted"],
                                round(x["t"][1], 2),
                                x.get("text") or "",
                                x.get("fcol"),
                                x.get("col"),
                            ]
                    ch = {k: v for k, v in now.items() if last.get(k) != v}
                    ch.update({k: None for k in last if k not in now})
                    last = now
                    print(
                        json.dumps(
                            [round(time.time() - t0, 3), mark[0], live.st(), ch]
                        ),
                        file=log,
                    )
                except Exception as e:
                    print(
                        json.dumps([round(time.time() - t0, 3), "ERR", str(e)]),
                        file=log,
                    )
                time.sleep(0.004)
            log.close()

        live.wait(lambda: live.mod() in (0x3E, 0x13))
        time.sleep(3)
        if live.mod() == 0x3E:
            r.key("Return")
            time.sleep(1.5)
        if live.mod() == 12:
            r.key("Return")
        live.go(0x13)
        for a in steps:
            k, _, v = a.partition(":")
            mark[0] = a
            if k == "dump":
                dump(v)
            elif k == "wait":
                live.go(int(v, 0))
            elif k == "sleep":
                time.sleep(float(v))
            elif k == "on":
                run[0] = threading.Thread(
                    target=samp, args=(open(W + v + ".jsonl", "w"),)
                )
                run[0].start()
                time.sleep(0.2)
            elif k == "off":
                t = run[0]
                run[0] = None
                t.join()
            elif k == "poke":
                x, y = v.split(":")
                live.w(int(x, 0), int(y, 0))
            elif k == "pokep":
                x, y = v.split(":")
                live.w(0x8D9960 + live.i(0x8D9830) * 0x1DC + int(x, 0), int(y, 0))
            elif k == "result":
                c, x, y = v.split(":")
                live.w(
                    live.u(
                        0x8D9960
                        + live.i(0x8D9830) * 0x1DC
                        + (0xAC if c == "cup" else 0xB0)
                    )
                    + 4 * int(x),
                    int(y),
                )
            elif k == "cup":
                x, y = v.split(":")
                live.w(0x8F9C20 + live.i(0x8D9830) * 0xAC + int(x, 0), int(y, 0))
            elif k == "get":
                x, y = v.split(":")
                live.say(a, r.get(int(x, 0), y))
            elif k == "race":
                live.race(int(v))
            elif k == "cheat":
                r.xdo("keydown", "c")
                time.sleep(0.4)
                r.key(
                    "Up",
                    "Down",
                    "Left",
                    "Right",
                    "Left",
                    "Down",
                    "Up",
                    "Right",
                    "Down",
                    "Up",
                    gap=0.25,
                )
                r.xdo("keyup", "c")
                time.sleep(1)
            elif k == "to":
                for _ in range(20):
                    if live.mod() == int(v, 0):
                        break
                    r.key("Return")
                    live.wait(lambda v=v: live.mod() == int(v, 0), 2.5)
                time.sleep(1.5)
            else:
                r.key(a)
                time.sleep(0.15)
            if k not in ("sleep", "dump"):
                live.say(a, live.st())
    finally:
        run[0] = None
        r.stop()


if __name__ == "__main__":
    main()
