#!/usr/bin/env python3
"""Pages of ui-career_port.py that stand for a while before the first key: the bars of DRIVER RATING drain and grow row by row, the pictures of REWARDS have come.
In the short sequences of ui-career_screens.bin most pages end before that.

  ~/.local/share/fr3-tools/venv/bin/python ui-career_long.py OUT SEED RUNS FILTER [top]     top: drivers close to the last rating
  ... ui-career_long.py keep FILE:TITLE ...     these sequences become rust/crates/fr3-ui/tests/data/ui-career_long.bin

FR3_UI_CAREER=OUT cargo test --release -p fr3-ui --lib screens_like_the_original     compares any of them. A reward that is a car is left out: the place of its model comes from a function that
is not run here. A challenge may ask for a picture that its archive (GRAPHICS/GAME/CHALL/RWDn, n = challenges won) does not have: random careers go ways that no driver can go, and only the
port notices it (`rewrd 41.3`, 41.5, 41.26)."""

import importlib.util
import os
import random
import re
import sys

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H)
sys.path.insert(0, H + "/..")
spec = importlib.util.spec_from_file_location("career", H + "/ui-career_port.py")
career = importlib.util.module_from_spec(spec)
spec.loader.exec_module(career)
RATING = 0x0A


class Patient(career.Career):
    def visit(s, module):
        super().visit(module)
        if module not in career.INTROS:
            for _ in range(s.rng.choice([0, 60, 150, 300])):
                if s.ended:
                    break
                s.go(s.rng.choice([1 / 60, 1 / 30, 0.0166, 0.0333, 0.1]))


def near_the_top(s, module):
    k = career.states(s, module)
    if module == RATING:
        k = dict(
            k,
            flow=(2, 2),
            won=1,
            car=s.rng.choice([i for i, n in enumerate(s.cars) if s.u(n + 0x17C)]),
        )
        k.pop("active", None)
        k.pop("raced", None)

        def results(cups, challenges, v):
            cups[:] = [1] * len(cups)
            for c in challenges:
                challenges[c] = 3
            for c in s.rng.sample(list(challenges), s.rng.randrange(16)):
                challenges[c] = 0
            challenges[v["car"]] = s.rng.randrange(0, 3)
            v["level"] = s.rng.randrange(challenges[v["car"]] + 1, 4)
            s.word(s.profile + 0x88, v["level"])

        k["results"] = results
    return k


def main(out, seed, runs, flt, top=""):
    states = near_the_top if top else career.states
    lines, careers = [], {}
    for module, (name, _) in career.SCREENS.items():
        for run in range(int(runs) if re.search(flt, name) else 0):
            size = career.SIZES[(int(seed) - 1 + run) % len(career.SIZES)]
            rng = random.Random(f"{seed} {name} {run}")
            if size not in careers:
                careers[size] = Patient(size, rng, flt)
            s, begin = careers[size], len(lines)
            s.rng, s.out = rng, lines
            try:
                s.scenario(f"{name} {seed}.{run}")
                for visit in range(3):
                    s.state(**states(s, module))
                    if (
                        module == RATING
                        and s.u(s.gf + 0xB98) == 1
                        and not career.finish_cup(s)
                    ):
                        s.out.pop()
                        break
                    s.play(module, rng.randrange(1, 14), steady=visit == 0)
            except FileNotFoundError as x:
                print("left out:", name, run, x, file=sys.stderr)
                del lines[begin:]
            with open(out, "w") as f:
                f.write("\n".join(lines))


def keep(*wanted):
    kept = []
    for file, title in (w.rsplit(":", 1) for w in wanted):
        with open(file) as f:
            all_ = re.split(r"\n(?=\= )", f.read())
        kept.append(next(s for s in all_ if s.startswith(f"= {title} |")))
    career.port.write("ui-career_long.bin", "\n".join(kept))


if __name__ == "__main__":
    keep(*sys.argv[2:]) if sys.argv[1] == "keep" else main(*sys.argv[1:])
