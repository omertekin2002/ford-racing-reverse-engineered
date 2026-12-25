#!/usr/bin/env python3
"""Condenses the full live traces of numeric-oracle_selftest.py (WORKDIR/CASE.json) into docs/original/numeric-oracle-traces.json, the acceptance vectors of a
rebuild:  numeric-oracle_vectors.py WORKDIR (cases not in WORKDIR stay as they are).  Per case: the race, the control script, the start state, ticks 1, 2, 3, 5, 10, 20, 30, 60 and then every 60."""

import json
import sys
import os
import glob

F = "pos vel omega fwd speed gear rpm thr brk hb steer_in angle clutch progress place lap finish control off_line line wheel_rpm susp surface ss boost nboost".split()
d = os.path.join(
    os.path.dirname(os.path.abspath(__file__)),
    "../../../docs/original/numeric-oracle-traces.json",
)
out = json.load(open(d)) if os.path.exists(d) else {}
for p in sorted(glob.glob(sys.argv[1] + "/*.json")):
    t = json.load(open(p))
    m = t["meta"]
    m.pop("cars", None)
    m.pop("every", None)
    rows = []
    for r in t["ticks"]:
        k = r["tick"]
        if k in (0, 1, 2, 3, 5, 10, 20, 30, m["ticks"]) or k % 60 == 0:
            f = (
                F
                + [
                    "right",
                    "up",
                    "torque",
                    "drive",
                    "axle",
                    "pow",
                    "slip",
                    "catchup",
                    "behaviour",
                    "race_time",
                    "lap_time",
                ]
                if k == 0
                else F
            )
            w = r["world"]
            rows.append(
                dict(
                    tick=k,
                    game_time=w["game_time"],
                    race_state=w["race_state"],
                    rng=w["rng"],
                    cars=[{q: c[q] for q in f if q in c} for c in r["cars"]],
                )
            )
    out[m["case"]] = dict(meta=m, ticks=rows)
s = (
    "{\n"
    + ",\n".join(
        f'"{k}":' + json.dumps(v, separators=(",", ":")) for k, v in out.items()
    )
    + "\n}\n"
)
open(d, "w").write(s)
print(len(s), "bytes", list(out))
