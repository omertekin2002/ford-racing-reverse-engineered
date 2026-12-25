#!/usr/bin/env python3
"""Opens every menu module directly, photographs it, then checks that real key presses and trace controls drive the car identically.
numeric-oracle_navtest.py N OUTDIR [keys]     (keys: only the second part)"""

import sys
import os
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game, MODULES

SCREENS = [
    1,
    0x3F,
    0x39,
    2,
    0x17,
    7,
    6,
    3,
    0x1B,
    0x3D,
    0x2A,
    0x2B,
    0x31,
    0x32,
    0x33,
    0x30,
    8,
    0x4A,
    0x40,
    0xC,
    0xD,
    9,
    0x18,
    0x3E,
    0x13,
]


def main():
    n, out = int(sys.argv[1]), sys.argv[2]
    os.makedirs(out, exist_ok=True)
    bad = []
    with Game(n) as g:
        g.unlock_all()
        for m in SCREENS if "keys" not in sys.argv else []:
            try:
                g.screen(m, **(dict(cup=1) if m == 6 else {}))
                g.shot(f"{out}/{m:02x}_{MODULES[m]}.png")
                print("ok", hex(m), MODULES[m], flush=True)
            except Exception as e:
                bad.append(m)
                print("FAILED", hex(m), MODULES[m], str(e)[:200], flush=True)
                if "crash" in str(e) or "assertion" in str(e) or "menu ready" in str(e):
                    g.stop()
                    g.boot()
                    g.unlock_all()
        # (no rivals: they are not needed here; they would drive the same way in both races) keys against controls(): model input word (0x02 left, 0x04 right, 0x08 accelerate), targets, pedals, gear and steering tick by tick
        r = {}
        for how in ("keys", "controls"):
            g.race("JAPBF", car="COBRA", ai=0)
            g.wait_go()
            g.drawing(False)
            c = g.cars()[0]
            rows = []
            if how == "keys":
                g.xdo("keydown", "Up")
                time.sleep(0.4)
            else:
                g.keyboard(False)
            for i in range(200):
                if i == 90 and how == "keys":
                    g.xdo("keydown", "Right")
                    time.sleep(0.4)
                if how == "controls":
                    g.controls(
                        c, float(i >= 2), steer=float(i >= 92)
                    )  # a key pressed before step t is read by the pass after tick t (one pass later through DirectInput) and acts in tick t + 2
                g.step()
                s = g.state(c)
                s["word"] = hex(g._u(c[0] + 4))
                s["raw"] = g.rd(c[0], 0x160).hex(" ", 4)
                rows.append(s)
            g.xdo("keyup", "Up")
            g.xdo("keyup", "Right")
            g.keyboard()
            r[how] = rows
        first = {}
        for i, (a, b) in enumerate(zip(r["keys"], r["controls"], strict=False)):
            for k in a:
                if k == "raw":
                    [
                        first.setdefault(f"model+{4 * q:#x}", (i, x, y))
                        for q, (x, y) in enumerate(
                            zip(a[k].split(), b[k].split(), strict=False)
                        )
                        if x != y
                    ]
                elif a[k] != b[k]:
                    first.setdefault(k, (i, a[k], b[k]))
        print(
            "first difference per field (tick, keys, controls); rows are sampled after the next pass has read the keys, so input fields (word, model+0x4..0x18, +0x40, +0x44, steer_in) lead by one row:"
            if first
            else "keys == controls"
        )
        for k, v in sorted(first.items(), key=lambda x: x[1][0]):
            print("  ", k, *v)
    print("failed modules", [hex(m) for m in bad])


if __name__ == "__main__":
    main()
