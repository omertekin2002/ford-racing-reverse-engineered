#!/usr/bin/env python3
"""Passes of the main loop from the wish for a model to the model, in the running original with its own files and its own loader: the car page with keys
that come while a car is still loading, then the first icons of TROPHY COLLECTION.
usage: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui_loader_live.py INSTANCE
writes rust/crates/fr3-ui/tests/data/ui_loader_live.txt: what `ui-race-setup_live_pages.py` writes, and behind each pass `table X`: the place of the car, or `-`;
then `trophy PASSES`: from the key to the object."""

import importlib.util
import os
import sys

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("live_pages", H + "/ui-race-setup_live_pages.py")
L = importlib.util.module_from_spec(sp)
sp.loader.exec_module(L)

CAR = (
    "cars that are still loading",
    "car",
    dict(cars=(60, 0)),
    "20 enter 60 right 3 right 14 c 12 right 1 right 20 right 8 right 12 right 9 c 4 right 7 c 2 c 30 right right right 25 left 2 right 11 back 20",
)
TROPHIES = 0x8DABD8


class Table(L.Live):
    def one(s, dt, keys):
        more = super().one(dt, keys)
        if more:
            s.out.append(f"table {s.hexes(0x591B1C, 1) if s.u(0x591B08) else '-'}")
        return more


def trophies(g):
    """The rows open with the tokens; Enter goes to the icons, each `right` to the next one."""
    out = []
    view = g._u(TROPHIES)
    a = g.scratch(0) + 0x60
    g.wr(a, bytes((0, 0, 0, 0, 1, 0, 0, 0)))
    g.step(60)
    g.call(0x4A53F0, eax=a)
    g.step(90)
    for _ in range(3):
        g.call(L.HANDLERS["right"])
        n = 0
        while not g._u(view + 0x10):
            g.step()
            n += 1
            assert n < 100, "no model"
        out.append(f"trophy {n}")
        g.step(30)
    return out


def main(n):
    with L.Game(int(n), size="640x480") as g:
        g.unlock_all()
        g.screen("GAME_FLOW")
        g.freeze()
        s = Table(g, (640, 480))
        title, screen, state, script = CAR
        s.play(title, screen, L.Q.state(**state), script)
        text = [x for x in s.out if not x.startswith("~")]
        g.run()
        g.screen("TROPHY_COLLECTION")
        g.freeze()
        text += trophies(g)
        g.run()
    with open(L.P.DATA + "/ui_loader_live.txt", "w") as f:
        f.write("\n".join(text) + "\n")
    print("\n".join(text[-60:]))


if __name__ == "__main__":
    main(*sys.argv[1:])
