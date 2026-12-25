#!/usr/bin/env python3
"""Walks every class, car, location and track of the live original (Ford Collection > STANDARD RACE), one picture and the name shown for each.
content-inventory_tour.py INSTANCE cars|tracks OUTDIR   (picks an OFF-ROAD car for the tracks, so that all locations are open)"""

import sys
import os
import time
import json
import importlib.util

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("t", H + "/ui-engine_tree.py")
T = importlib.util.module_from_spec(sp)
sp.loader.exec_module(T)
n, what, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
r = Ref(n)
CL = [
    ("VINTAGE", 6),
    ("CLASSIC", 27),
    ("MODERN", 20),
    ("PERFORMANCE", 28),
    ("HIGH_PERFORMANCE", 24),
    ("OFFROAD", 30),
    ("RALLY", 13),
]
LO = [
    ("ENGLAND", 11),
    ("PACIFIC", 18),
    ("JAPAN", 15),
    ("OVAL", 38),
    ("ALASKA", 24),
    ("ARENA", 19),
]
INV = json.load(
    open(H + "/../../../artifacts/reference/work/content-inventory/inv.json")
)
TX = {c["text_id"]: c["name"] for c in INV["cars"]}
TX.update({t["text_id"]: t["name"] for t in INV["tracks"]})
try:
    print("pid", r.start("640x480", wait=14), flush=True)
    m = open(f"/proc/{r.pid()}/mem", "rb", 0)
    log = open(f"{out}/{what}.tsv", "w")

    def rd(a, k):
        m.seek(a)
        return m.read(k)

    def tree():
        for _ in range(20):
            try:
                return list(T.tree(rd))
            except Exception:
                time.sleep(0.05)
        return []

    def st():
        t = {x["id"]: x for x in tree() if x["id"]}

        def g(i):
            return t.get(i, {})

        f = [x for x in t.values() if x["focus"]]
        nm = g("CARNAME") or g("TRACKNAME")
        name = nm.get("text") or TX.get(nm.get("textid"), nm.get("textid"))
        return dict(
            ids=set(t),
            item=bool(g("GLOWBUTTON").get("visible"))
            if what == "cars"
            else bool(g("TRACKINFOWINDOW").get("visible")),
            name=name,
            focus=f[0]["id"] if f else None,
            page=g("FR3_PAGE_COUNTER").get("text"),
        )

    def press(k, ok, w=1.5, tries=6):
        for _ in range(tries):
            r.key(k + ":0.15", gap=0.05)
            t0 = time.time()
            while time.time() - t0 < w:
                if ok(st()):
                    return True
                time.sleep(0.05)
        print("STUCK", k, st(), flush=True)
        r.shot(f"{out}/stuck_{k}.png")
        return False

    def snap(tag, w=0.5):
        time.sleep(w)
        r.shot(f"{out}/{tag}.png")
        s = st()
        print(tag, s["name"], s["focus"], s["page"], sep="\t", file=log, flush=True)
        return s

    def go(k):
        a = st()
        return press(
            k,
            lambda s: (
                (s["name"], s["focus"], s["page"]) != (a["name"], a["focus"], a["page"])
            ),
        )

    sel = "MATRIXWINDOW"
    for i in range(12):
        s = st()
        if "MATRIXWINDOW" in s["ids"]:
            break
        r.shot(f"{out}/nav{i}.png")
        if "SHUFFLE" in "":
            pass
        if i == 3:
            r.key("Down:0.15")
            time.sleep(0.4)
            r.key("Down:0.15")
            time.sleep(0.4)
        r.key("Return:0.15")
        time.sleep(1.6)
    print("class page", st()["focus"], i, flush=True)
    if what == "cars":
        go("Up")
        for ci, (c, cnt) in enumerate(CL):
            snap(f"class{ci}_{c}")
            press("Return", lambda s: s["item"] and s["name"], 3)
            i = 0
            while i < cnt:
                row = min(8, cnt - i)
                for j in range(row):
                    snap(f"{c}_{i + j:02d}")
                    if row > 1:
                        go("Right")
                i += row
                if i < cnt:
                    go("Down" if i % 16 else "Next")
            press("Escape", lambda s: not s["item"], 2)
            go("Down")
    else:
        for _ in range(4):
            go("Down")
        r.shot(f"{out}/cls.png")
        press("Return", lambda s: "CARNAME" in s["ids"] and s["name"], 3)
        time.sleep(1)
        press("Return", lambda s: "TRACKNAME" in s["ids"], 4)
        time.sleep(1.5)
        print("loc", st()["focus"], flush=True)
        done = 0
        for _ in range(3):
            go("Up") if st()["focus"] not in ("BUTTON1",) else None
        for li in range(6):
            snap(f"loc{li}")
            press("Return", lambda s: s["item"], 3)
            time.sleep(0.8)
            seen = []
            while (nm := st()["name"]) not in seen:
                seen.append(nm)
                snap(f"loc{li}_{len(seen) - 1:02d}", 0.4)
                go("Right")
            print(li, len(seen), seen, flush=True)
            press("Escape", lambda s: not s["item"], 2)
            go("Down")
finally:
    r.stop()
