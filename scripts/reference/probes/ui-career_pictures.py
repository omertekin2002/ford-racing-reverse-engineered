#!/usr/bin/env python3
"""Pictures of the career pages of the running original, with the state, the passes and the keys that lead to each, so that the port can draw the same
ones (rust/crates/fr3-render/tests/ui-career_pictures.rs).
usage: ~/.local/share/fr3-tools/venv/bin/python ui-career_pictures.py INSTANCE DIR [WIDTHxHEIGHT [FILTER]]
       writes DIR/script.txt (lines of `ui-career_more.py` and `shot NAME X,YAW ..`, place and angle of each model area of the page) and DIR/NAME.png.
The pages that lie over a race stand here over black. A page should come once in a run: the passes of an old page while the next one is forced are not
written down, and its selection ring goes on in them."""

import importlib.util
import os
import random
import re
import struct
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("live", HERE + "/ui-career_live_pages.py")
L = importlib.util.module_from_spec(spec)
spec.loader.exec_module(L)
P = L.P

# title, page, seed of the state, what is fixed in the state, script: passes, keys, !NAME for a picture
PAGES = (
    ("ford", "ford", 1, {}, "8 !ford_opening 40 !ford down 3 !ford_moving 20 !ford2"),
    ("drdet", "drdet", 1, {}, "40 down 20 !drdet"),
    ("stats", "stats", 2, {}, "20 !stats_counting 60 !stats"),
    (
        "cmpsl",
        "cmpsl",
        3,
        {"active": 0},
        "40 !cmpsl right 14 right 14 down 14 !cmpsl2 right 14 right 14 right 14 !cmpsl3",
    ),
    ("cmpds", "cmpds", 4, {"raced": 2}, "4 !cmpds_opening 60 !cmpds"),
    (
        "chall",
        "chall",
        5,
        {"open": (2,)},
        "40 !themes down 5 !themes_moving 20 down 20 !themes2 select 50 !cars right 30 !cars2",
    ),
    (
        "chall_locked",
        "chall",
        6,
        {},
        "40 select 50 right 4 !cars_locking 30 !cars_locked",
    ),
    (
        "instr",
        "instr",
        7,
        {"flow": (2, 2)},
        "60 !instr right 14 !instr2 right 14 !instr3 down 14 !instr4",
    ),
    ("dhsc", "dhsc", 8, {}, "6 !dhsc_opening 50 !dhsc down 14 right 14 !dhsc2"),
    (
        "troph",
        "troph",
        9,
        {"open": (4, 9, 10, 12)},
        "60 !tokens select 100 !token right 60 !token2 down 60 !token3",
    ),
    (
        "troph2",
        "troph",
        10,
        {"open": (4, 9, 10, 12)},
        "40 down 60 !shields select 100 right 60 !shield",
    ),
    (
        "troph3",
        "troph",
        11,
        {"open": (4, 9, 10, 12)},
        "40 down 14 down 60 !cups select 100 right 60 down 60 !cup",
    ),
    (
        "troph4",
        "troph",
        12,
        {"open": (4, 9, 10, 12)},
        "40 up 60 !trophies select 100 !trophy",
    ),
    (
        "troph5",
        "troph",
        13,
        {"open": ()},
        "60 !tokens_locked select 100 !token_locked right 20 !token_locked2",
    ),
    (
        "rewrd_token",
        "rewrd",
        14,
        {"reward": "10:20"},
        "10 !reward_opening 90 !reward_token",
    ),
    ("rewrd_shield", "rewrd", 15, {"reward": "9:3"}, "100 !reward_shield"),
    ("rewrd_cup", "rewrd", 16, {"reward": "4:5"}, "100 !reward_cup"),
    ("rewrd_trophy", "rewrd", 17, {"reward": "12:3"}, "100 !reward_trophy"),
    ("rewrd_car", "rewrd", 18, {"reward": "1:30"}, "100 !reward_car"),
    ("rewrd_can", "rewrd", 19, {"reward": "6:30"}, "100 !reward_can"),
    ("rewrd_track", "rewrd", 20, {"reward": "11:12"}, "100 !reward_track"),
    ("rewrd_mode", "rewrd", 21, {"reward": "5:4"}, "100 !reward_mode"),
    ("rewrd_comp", "rewrd", 22, {"reward": "3:4"}, "100 !reward_competition"),
    (
        "ernd",
        "ernd",
        23,
        {"replay": 1, "raced": 1},
        "50 up 14 select 40 !question left 14 !question2",
    ),
)
# the pages that lie over a race, here over black: nothing else clears the window for them in the front end
PAGES += (
    (
        "pause",
        "pause",
        24,
        {"race": 0, "flow": (1, 0), "replay": 1},
        "8 !pause_opening 40 !pause down 14 !pause2",
    ),
    ("rcend", "rcend", 25, {"replay": 1}, "40 !race_end up 14 !race_end2"),
    (
        "rcres",
        "rcres",
        26,
        {"flow": (2, 3), "won": 1},
        "14 !emblem_opening 30 !emblem_falling 60 !emblem select 6 !table_opening 40 !table select 10 !table_leaving",
    ),
    ("round", "cmpr", 28, {}, "8 !round_opening 40 !round"),
)
# the model areas of each page: a pointer to the view
VIEWS = {
    "instr": (0x8DA530, 0x8DA538, 0x8DA528),
    "troph": (0x8DABD8,),
    "rewrd": (0x591EF0,),
}


class Pictures(L.Live):
    def malloc(s, n):
        return super().malloc(n) + 0x60  # presented() uses what is before

    def flush(s, op):
        s.out.append(f"> {op}")

    def go(s, dt):
        g = s.g
        g.wr(0x5879F4, struct.pack("<f", dt))
        g.step()
        if not s.ended:
            tick = g.rd(0x8E3550, 4)
            s.out.append(f"> pass {P.bits(dt)} {tick[::-1].hex()}")

    def take(s, name):
        g = s.g
        s.go(0.0)
        views = [s.u(p) for p in VIEWS.get(s.page, ())]
        # the next pass draws with these and changes them behind it
        at = [
            g.rd(v + 0x18, 4)[::-1].hex() + "," + g.rd(v + 0x24, 4)[::-1].hex()
            for v in views
        ]
        dev = s.u(0x5B36F4)
        clear = s.u(s.u(dev) + 4 * 43)
        g.call(clear, stack=(dev, 0, 0, 1, 0xFF000000, 0x3F800000, 0))
        s.go(0.0)
        s.out.append(f"shot {name} " + " ".join(at))
        g.presented(f"{s.dir}/{name}.png")

    def play_script(s, module, script):
        s.visit(module)
        for w in script.split():
            if w[0] == "!":
                s.take(w[1:])
            elif w.isdigit():
                for i in range(int(w)):
                    s.go(P.f32(1 / 60 if i % 5 else 1 / 45))
                    if s.page in VIEWS:
                        time.sleep(0.01)
            else:
                assert not s.input_off, (w, s.page)
                s.key(w)


def main(n, out, size="640x480", flt=""):
    os.makedirs(out, exist_ok=True)
    text = []
    numbers = {name: m for m, (name, _) in P.SCREENS.items()}
    with L.Game(int(n), size=size) as g:
        g.screen("GAME_FLOW")
        g.freeze()
        g.every_step_draws()
        s = Pictures(g, tuple(map(int, size.split("x"))), random.Random(1))
        s.dir = out
        kept = g.rd(s.gf + 0xB90, 0xB0)
        for title, page, seed, fixed, script in PAGES:
            if not re.search(flt, title):
                continue
            s.rng = random.Random(f"pictures {seed}")
            s.page = page
            s.out = []
            s.scenario(title)
            m = numbers[page]
            state = P.states(s, m) | {"race": 0, "playing": 0, "back": 1} | fixed
            state.pop("other", None) if page == "rewrd" else None
            s.state(**state)
            # no help box over the pages
            s.w_help()
            s.play_script(m, script)
            g.wr(s.gf + 0xB90, kept)
            text += s.out
            print(title, len(s.out), flush=True)
            with open(out + "/script.txt", "w") as f:
                f.write("\n".join(text) + "\n")


def w_help(s):
    """Every help box has been seen."""
    for i in range(4):
        s.word(s.profile + 0x90 + 4 * i, 1)
    s.out[-1] = re.sub(r"help=\S+", "help=1,1,1,1", s.out[-1])


Pictures.w_help = w_help

if __name__ == "__main__":
    main(*sys.argv[1:])
