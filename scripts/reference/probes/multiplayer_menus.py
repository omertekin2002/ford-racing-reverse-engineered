#!/usr/bin/env python3
"""Walk the MULTIPLAYER menu, the network menus and the split-screen setup of the running original with the keyboard; dump tree + PNG of each step.
usage: multiplayer_menus.py INSTANCE OUTDIR net|split|ghost STEP...    STEP = NAME=KEY,KEY  (key -1.5 waits; module and state are printed)"""

import sys
import os
import io
import contextlib
import importlib.util
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("t", H + "/ui-engine_tree.py")
T = importlib.util.module_from_spec(sp)
sp.loader.exec_module(T)


def dump(g, out, name):
    b = io.StringIO()
    with contextlib.redirect_stdout(b):
        T.show(g.rd)
    open(f"{out}/{name}.txt", "w").write(b.getvalue())
    g.shot(f"{out}/{name}.png")
    print(
        name,
        g.where(),
        "focus",
        [
            (x["id"], round(x["x"], 1), round(x["y"], 1))
            for x in T.tree(g.rd)
            if x["focus"]
        ],
        flush=True,
    )


def steps(g, out, ss):
    os.makedirs(out, exist_ok=True)
    for s in ss:
        n, _, ks = s.partition("=")
        for k in filter(None, ks.split(",")):
            time.sleep(float(k[1:])) if k[0] == "-" else g.key(k)
        time.sleep(0.9)
        try:
            g._crash()
            dump(g, out, n)
        except Exception as e:
            print(n, "ERR", e)
            raise


if __name__ == "__main__":
    with Game(int(sys.argv[1])) as g:
        steps(g, sys.argv[2], sys.argv[3:])
