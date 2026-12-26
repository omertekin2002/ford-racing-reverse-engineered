#!/usr/bin/env python3
"""Models of the career pages in the running original, with its own files, loader and main loop: INSTRUCTIONS, TROPHY COLLECTION and REWARDS, opened one
after the other, also when the page before was left while its files were still loading. After every pass: which models there are, where they stand, and
how many files are waiting.
usage: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui_loader_live_pages.py INSTANCE [SEED [OUT]]
writes rust/crates/fr3-ui/tests/data/ui_loader_live_pages.bin in the format of `ui-career_live_pages.py`; in the place of the objects each pass has a line
`models QUEUE NAME:X:TURN ...`"""

import importlib.util
import os
import random
import sys

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("career_live", H + "/ui-career_live_pages.py")
L = importlib.util.module_from_spec(sp)
sp.loader.exec_module(L)
P = L.P

INSTR, TROPHIES, REWARDS = 0x17, 0x40, 0x3B
# places of the pointers to the views of a page
VIEWS = {INSTR: (0x8DA530, 0x8DA538, 0x8DA528), TROPHIES: (0x8DABD8,), REWARDS: (0x591EF0,)}
QUEUE = 0x5A8F24


class Live(L.Live):
    def changes(s, show=True):
        waiting, f = 0, s.u(QUEUE)
        while f:
            waiting, f = waiting + 1, s.u(f + 0x12C)
        line = f"models {waiting}"
        for at in VIEWS[s.module_now]:
            v = s.u(at)
            if s.u(v + 0x10):
                line += f" {s.astr(v + 0x48).upper()}:{s.hexes(v + 0x18, 1)}:{s.hexes(v + 0x24, 1)}"
        s.out.append(line)

    def page(s, title, module, script, **state):
        print(title, flush=True)
        s.scenario(f"live0 {title}")
        s.module_next = module
        s.state(**{"race": 0, "playing": 0} | state)
        s.values, s.over, s.ended_now = {}, False, False
        before = len(s.out)
        steps, step = 0, s.g.step

        def counted(*a):
            nonlocal steps
            steps += 1
            return step(*a)

        s.g.step = counted
        s.visit(module)
        s.g.step = step
        s.out[before:before] = ["> load"] * max(steps - 1, 0)
        for w in script.split():
            if w.isdigit():
                for _ in range(int(w)):
                    if s.ended:
                        return
                    s.go(1 / 60)
            elif not s.ended and not s.input_off:
                s.key(w)


def record(g, seed, s):
    rng = s.rng
    challenges = [i for i, node in enumerate(s.cars) if s.u(node + 0x17C)]
    for k in range(8):
        wait = rng.choice([1, 2, 3, 6, 9, 12, 18, 40])
        script = f"{wait} down {rng.randrange(4)} right {rng.randrange(20)} right 25 back 30"
        s.page(f"instructions {k} {seed}", INSTR, script, flow=(2, 2), car=rng.choice(challenges))
    for k in range(4):
        keys = " ".join(f"{rng.choice(['right', 'right', 'down', 'left', 'up', 'select'])} {rng.randrange(1, 26)}" for _ in range(25))
        s.page(f"trophies {k} {seed}", TROPHIES, "30 " + "down 9 " * k + "select 40 " + keys + " back 40")
    # not a challenge: the archive of its pictures is not there for every number of won ones, and the game stops
    for kind, index in [(1, rng.randrange(len(s.cars))), (4, rng.randrange(1, 15)), (6, 12), (9, rng.randrange(1, 8)), (10, rng.choice(challenges)), (11, 5), (12, 3), (12, 4)]:
        s.page(f"rewards {kind} {index} {seed}", REWARDS, "170 select 60", reward=f"{kind}:{index}")


def main(n, seed=2, out=""):
    with L.Game(int(n), size="640x480") as g:
        g.screen("GAME_FLOW")
        g.freeze()
        s = Live(g, (640, 480), random.Random(int(seed)))
        try:
            record(g, seed, s)
        finally:
            if out:
                with open(out, "w") as f:
                    f.write("\n".join(s.out))
        g.run()
    if not out:
        P.port.write("ui_loader_live_pages.bin", "\n".join(s.out))


if __name__ == "__main__":
    main(*sys.argv[1:])
