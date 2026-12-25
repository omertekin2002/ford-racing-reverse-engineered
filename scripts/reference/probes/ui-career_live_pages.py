#!/usr/bin/env python3
"""The career pages of the running original, pass by pass, in the format of `ui-career_port.py`: the words of all objects after every pass of the main loop.
Real files, real loading, the game's own main loop; the careers and the keys are random as there. What is drawn is not written down.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-career_live_pages.py INSTANCE [OUT [SIZE [SEED [FILTER]]]]
       writes rust/crates/fr3-ui/tests/data/ui-career_live.bin; six starts of the game, about ten minutes"""

import importlib.util
import os
import random
import re
import struct
import sys
import types

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import UISTATE, Game

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("career", HERE + "/ui-career_port.py")
P = importlib.util.module_from_spec(spec)
spec.loader.exec_module(P)

FORCED, CONSUME = 0x5917D8, 0x4A3940
# One start of the game for each group. The first two need nothing but what the state holds, the others the cars of a race. Two pages of one
# file are never in one group: the last pass of a page is not written, and its places show when the file is opened again. A page that ends a race or a cup
# leaves the gameflow on its way to somewhere else and is the last of its group.
PAGES = [
    group.split()
    for group in (
        "ford drdet stats cmpsl cmpds chall instr pause rcend ernd rcres dhsc troph rewrd",
        "drrat",
        "rules cmpr",
        "status",
        "endc",
        "high",
    )
]
FRONT_END = 2


class Process:
    """What the probe asks its emulator, answered by the running game."""

    def __init__(s, g):
        s.g = g
        s.u = types.SimpleNamespace(mem_write=g.wr)
        s.r, s.w = g.rd, g.wr

    def call(s, fn, eax=0, edx=0, ebx=0, ecx=0):
        return types.SimpleNamespace(
            eax=s.g.call(fn, eax=eax, edx=edx, ebx=ebx, ecx=ecx)[0]
        )


class Live(P.Career):
    def __init__(s, g, size, rng):
        s.g, s.size, s.rng = g, size, rng
        s.e = Process(g)
        s.u = g._u
        s.word = lambda a, v: g.w32(a, v & 0xFFFFFFFF)
        s.templates, s.out, s.log, s.fakes, s.known = {}, [], [], {}, {}
        s.used_scratch = 0
        s.gf = s.u(0x5917B4)
        s.slot = s.u(0x8D9830)
        s.profile = 0x8D9960 + s.slot * 0x1DC
        s.cup = 0x8F9C20 + s.slot * 0xAC
        s.cars, s.cups, s.tracks, s.modes = (
            s.nodes(h) for h in (0x594C90, 0x594CB4, 0x59522C, 0x594CE4)
        )
        s.lists = {
            t: s.u(g.call(0x42F0E0, eax=s.u(0x59170C), edx=t)[0] + 0x48)
            for t in range(1, 13)
        }
        s.sizes = {t: g.call(0x4989C0, eax=t)[0] for t in range(1, 13)}
        s.names = {
            s.u(s.u(0x590854) + 4 * i): str(i) for i in reversed(range(s.u(0x59085C)))
        }
        s.module_now, s.values, s.seen = 0, {}, {}

    def malloc(s, n):
        a = s.g.scratch(0) + s.used_scratch
        s.used_scratch = (s.used_scratch + 16) % 0x60
        assert n <= 16
        return a

    def texture(s, p):
        for k, a in (("enter", 0x8D9F08), ("escape", 0x8D9F0C), ("c", 0x8D9F04)):
            if s.u(a) == p:
                return k
        return s.names.get(p, "?")

    def thumbnail_table(s):
        return 0

    def racing_car(s, car):
        if s.g.race_state == P.RACING:
            super().racing_car(car)

    def replay(s, v):
        r = s.u(0x595260)
        s.g.wr(r + 0x46C, b"\1")
        s.word(0x595264, int(not v["replay"]))

    @property
    def input_off(s):
        return s.u(s.u(0x8B2FF0)) == CONSUME

    @property
    def ended(s):
        return s.u(UISTATE) != 4 or s.g.module != s.module_now

    def flush(s, op):
        s.out.append(f"> {op}")
        s.changes()

    def visit(s, module):
        g = s.g
        s.module_now = module
        g.w32(FORCED, module)
        if g.stage == 0x18:
            g.w32(UISTATE, 2)
        else:
            g.call(0x49C190, 0x18, module, 2)
        for _ in range(300):
            g.step()
            if g.module == module and s.u(UISTATE) == 4:
                root = s.u(0x8CB974)
                # shown, not drawn yet
                if s.u(s.u(root + 4) + 0xD0) == 0:
                    break
        else:
            raise RuntimeError(f"the page did not open: {g.where()} {module:x}")
        # the gameflow has said how the page was reached
        s.out[-1] = re.sub(
            r"back=\d+", f"back={int(s.u(s.gf + 0xBA4) == 1)}", s.out[-1]
        )
        s.flush(f"open {module}")

    def go(s, dt):
        dt = P.f32(1 / 60)
        s.g.wr(0x5879F4, struct.pack("<f", dt))
        s.g.step()
        if not s.ended:
            s.flush(f"pass {P.bits(dt)}")

    def key(s, name):
        if name == "cheat":
            return
        super().key(name)

    def scenario(s, title):
        s.seen = {}
        s.out.append(f"= {title} | {s.size[0]} {s.size[1]}")


def record(s, run, names, seed, race):
    g = s.g
    kept = g.rd(s.gf + 0xB90, 0xB0)
    if race:
        # the race goes on under the pages: its own track, mode and car stay
        player = s.u(s.u(s.u(s.u(0x592278) + 4) + 0x1B4) + 4)
        tracks = [s.astr(t + 0x21) for t in s.tracks]
        own = {
            "car": s.cars.index(s.u(player + 0x208) - 0x20),
            "track": tracks.index(s.astr(s.gf)),
            "mode": s.u(s.gf + 0x30),
        }
    numbers = {name: m for m, (name, _) in P.SCREENS.items()}
    for name in names:
        m = numbers[name]
        s.rng = random.Random(f"{seed} {name}")
        s.scenario(f"live{run} {name} {seed}")
        # one player only: nobody drives for a second one
        k = {"flow": (2, 3)} if race else {}
        k |= P.states(s, m) | {"race": race, "playing": 0}
        s.state(**k | (own if race else {}))
        if m == 0x0A and s.u(s.gf + 0xB98) == 1:
            P.finish_cup(s)
        s.play(m, s.rng.randrange(3, 10), steady=True)
        # the gameflow must not act on what the page answered
        g.wr(s.gf + 0xB90, kept)
        print(name, len(s.out), "lines", flush=True)


def main(n, out="", size="640x480", seed=1, flt=""):
    w, h = map(int, size.split("x"))
    text = []
    for run, names in enumerate(PAGES):
        names = [p for p in names if re.search(flt, p)]
        if not names:
            continue
        with Game(int(n), size=size) as g:
            g.screen("GAME_FLOW")
            g.freeze()
            race = run >= FRONT_END
            if race:
                g.race("JAPBF", ai=5)
                g.wait_go()
                g.call(0x49EF30)  # the pause menu; time stands still
                g.step(3)
            s = Live(g, (w, h), random.Random(int(seed)))
            try:
                record(s, run, names, seed, int(race))
            finally:
                text += s.out
                if out:
                    open(out, "w").write("\n".join(text))
    if not out:
        P.port.write("ui-career_live.bin", "\n".join(text))


if __name__ == "__main__":
    main(*sys.argv[1:])
