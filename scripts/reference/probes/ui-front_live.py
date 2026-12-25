#!/usr/bin/env python3
"""Drive the running original and dump each front-end screen (tree text + PNG).
usage: ui-front_live.py INSTANCE OUTDIR STEP...     STEP = NAME=KEY[,KEY..]   (NAME= alone just dumps; key '-1.5' waits 1.5 s, '@ID' presses Down until object ID has the focus, '~ID' waits until a screen named ID is up, 30 s at most)
Writes OUTDIR/NAME.txt (ui-engine_tree.py listing) and OUTDIR/NAME.png, prints module id, state and focus."""

import sys
import os
import io
import contextlib
import importlib.util
import struct
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("t", H + "/ui-engine_tree.py")
T = importlib.util.module_from_spec(sp)
sp.loader.exec_module(T)


def main(n, out, steps):
    r = Ref(n)
    m = open(f"/proc/{r.pid()}/mem", "rb", 0)
    os.makedirs(out, exist_ok=True)

    def rd(a, k):
        m.seek(a)
        return m.read(k)

    def u(a):
        return struct.unpack("<I", rd(a, 4))[0]

    for s in steps:
        name, _, ks = s.partition("=")
        for k in filter(None, ks.split(",")):
            if k[0] == "-":
                time.sleep(float(k[1:]))
            elif k[0] == "~":
                for _ in range(150):
                    try:
                        if (
                            any(
                                x["id"] == k[1:] and x["visible"]
                                for x in T.tree(rd)
                                if x["type"] == 6
                            )
                            and u(0x591A80) == 4
                        ):
                            break
                    except Exception:
                        pass
                    time.sleep(0.2)
                time.sleep(0.4)
            elif k[0] == "@":
                for _ in range(12):
                    if [x["id"] for x in T.tree(rd) if x["focus"]] == [k[1:]]:
                        break
                    r.key("Down:.2")
            else:
                r.key(k)
        time.sleep(0.6)
        b = io.StringIO()
        with contextlib.redirect_stdout(b):
            T.show(rd)
        open(f"{out}/{name}.txt", "w").write(b.getvalue())
        r.shot(f"{out}/{name}.png")
        f = [x for x in T.tree(rd) if x["focus"]]
        print(
            name,
            "state",
            u(0x591A80),
            "focus",
            [(x["id"], x["x"], round(x["y"], 1)) for x in f],
            [x["id"] for x in T.tree(rd) if x["type"] == 6 and x["visible"]],
        )


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3:])
