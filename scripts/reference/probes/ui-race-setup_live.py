#!/usr/bin/env python3
"""Drive the original through menus; dump the object tree + a screenshot after every key, and optionally sample at ~100 Hz.
usage: ui-race-setup_live.py INSTANCE SIZE TAG KEY[=label] ...   KEY: X keysym, X:secs (hold), '@secs' (wait), '!' (start sampling), '.' (stop),
 '?expr' (print a memory read, e.g. '?0x591aec:u32')
Output: artifacts/reference/work/ui-race-setup/TAG_NN_KEY.{png,txt}, TAG.jsonl"""

import sys
import time
import json
import threading
import os
import io
import contextlib
import importlib.util
import struct

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("t", H + "/ui-engine_tree.py")
T = importlib.util.module_from_spec(sp)
sp.loader.exec_module(T)
W = H + "/../../../artifacts/reference/work/ui-race-setup/"
VARS = [
    (0x591A80, "I"),
    (0x591AEC, "I"),
    (0x591AF0, "I"),
    (0x591B1C, "f"),
    (0x591B20, "f"),
    (0x591B2C, "f"),
    (0x591B24, "f"),
    (0x591B28, "f"),
    (0x5879F4, "f"),
    (0x591B08, "I"),
    (0x591FE8, "I"),
]


def main():
    n, size, tag, *keys = sys.argv[1:]
    r = Ref(n)
    try:
        print("pid", r.start(size, wait=13), flush=True)
        m = open(f"/proc/{r.pid()}/mem", "rb", 0)

        def rd(a, n):
            m.seek(a)
            return m.read(n)

        def dump(name):
            f = io.StringIO()
            with contextlib.redirect_stdout(f):
                try:
                    T.show(rd)
                except Exception as e:
                    print("ERR", e)
            open(W + f"{tag}_{name}.txt", "w").write(f.getvalue())
            r.shot(W + f"{tag}_{name}.png")

        log = open(W + f"{tag}.jsonl", "w")
        on = [0]
        cur = [""]

        def samp():
            t0 = time.time()
            while on[0] >= 0:
                if on[0]:
                    try:
                        L = [
                            (
                                x["type"],
                                x["id"],
                                round(x["x"], 2),
                                round(x["y"], 2),
                                round(x["w"], 2),
                                round(x["h"], 2),
                                x["visible"],
                                x["state"],
                                x["highlighted"],
                                x["focus"],
                                x["active"],
                                x["anim"],
                                [round(v, 3) for v in x["t"]],
                                x.get("col"),
                                x.get("col0"),
                            )
                            for x in T.tree(rd)
                            if x["visible"]
                        ]
                        print(
                            json.dumps(
                                [
                                    round(time.time() - t0, 4),
                                    cur[0],
                                    [
                                        round(struct.unpack("<" + f, rd(a, 4))[0], 5)
                                        for a, f in VARS
                                    ],
                                    L,
                                ]
                            ),
                            file=log,
                        )
                    except Exception as e:
                        print(json.dumps([time.time() - t0, "ERR", str(e)]), file=log)
                time.sleep(0.006)

        th = threading.Thread(target=samp)
        th.start()
        dump("00")
        i = 0
        try:
            for k in keys:
                if k[0] == "@":
                    time.sleep(float(k[1:]))
                    continue
                if k in "!.":
                    on[0] = int(k == "!")
                    continue
                if k[0] == "?":
                    for q in k[1:].split(","):
                        a, t = q.split(":")
                        print(q, r.get(int(a, 0), t))
                    continue
                k, _, lab = k.partition("=")
                i += 1
                cur[0] = f"{k}{i}"
                r.key(k)
                time.sleep(1.0)
                dump(f"{i:02d}_{lab or k.split(':')[0]}")
        finally:
            on[0] = -1
            th.join()
    finally:
        r.stop()


if __name__ == "__main__":
    main()
