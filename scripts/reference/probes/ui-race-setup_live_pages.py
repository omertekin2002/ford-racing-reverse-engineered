#!/usr/bin/env python3
"""The race setup pages of the running original, pass by pass, in the format of `ui-race-setup_port.py`: the words of all objects after every pass of the main
loop. Real files, real loading, the game's own main loop; keys go to the handlers that the bindings call. The Rust pages must reach the same words.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-race-setup_live_pages.py INSTANCE [OUT] [alone] [wide] [split] [wide_split] [others] [others_wide] [net] [net_wide]
       with FR3_LANGUAGE=GR (FR, IT, SP) in the environment the language file of that name stands in the place of the English one
       writes rust/crates/fr3-ui/tests/data/ui-race-setup_live.bin; about five minutes"""

import importlib.util
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import UISTATE, Game

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("port", H + "/ui-race-setup_port.py")
Q = importlib.util.module_from_spec(sp)
sp.loader.exec_module(Q)
P = Q.P

FORCED = 0x5917D8
LANGUAGE = os.environ.get("FR3_LANGUAGE", "EN")
ROOTS = {"cmode": 0x591BB0, "car": 0x591AE0, "track": 0x591F9C, "ropt": 0x591F64}
# made by code, in this order, behind those of the script: frame and pictures
MADE = {"car": (0x8DA1E4, 0x8DA168, 16), "track": (0x591FB0, 0x8DA910, 6)}
HANDLERS = {"up": 0x4A54E0, "down": 0x4A55A0, "left": 0x4A5660, "right": 0x4A5720}


class Memory:
    def __init__(s, g):
        s.g = g

    def r(s, a, n):
        return s.g.rd(a, n)


class Live(Q.Pages):
    def __init__(s, g, size):
        s.g, s.size, s.e, s.u = g, size, Memory(g), g._u
        s.out, s.cb = [], {}
        s.gf = s.u(Q.GF)
        s.slot = g.profile
        s.cars, s.tracks, s.modes = (s.nodes_of(f) for f in (0x51F690, 0x523650, 0x521570))
        s.node = {a: i + 1 for list_ in (s.cars, s.tracks, s.modes) for i, a in enumerate(list_)}
        s.thumbs = {}
        table = s.u(0x8D9F00)
        for i, c in enumerate(s.cars):
            for k in range(g.rd(c + 0x22, 1)[0]):
                name = g.rd(c + 0x20 + 0x50 + 0x14 * k, 16).split(b"\0")[0].decode()
                s.thumbs[s.u(table + i * 52 + 4 * k)] = "GRAPHICS\\GAME\\MATRIX\\" + name + ".PSD"
        s.box = s.below(s.u(0x591D54))
        s.fixed_of = {}

    def nodes_of(s, fn):
        out, p = [], s.u(s.g.call(fn)[0] + 0x10)
        while p:
            out.append(p)
            p = s.u(p + 0x10)
        return out

    def below(s, o):
        out = [o]
        c = s.u(s.u(o + 4) + 0x98)
        while c:
            out += s.below(c)
            c = s.u(s.u(c + 4) + 0x9C)
        return out

    def begin(s, title, screen, state):
        """Before the first visit of a page: its objects are those of the script and of the init function."""
        s.templates, s.names = {}, {}
        g = s.g
        s.module = state.get("module", Q.SCREENS[screen][2])
        s.root = s.u(ROOTS[screen])
        made = []
        if screen in MADE:
            frame, slots, n = MADE[screen]
            made = [s.u(frame)] + [s.u(slots + 4 * i) for i in range(n)]
        s.fixed = [o for o in s.below(s.root) if o not in made and o not in s.box] + made
        for p in range(2):
            c = state["cars"][p]
            g.w32(s.gf + 0xC24 + 4 * p, s.cars[c - 1] if c else 0)
        g.w32(s.gf + 0xC2C, s.modes[state["mode"] - 1])
        g.w32(s.gf + 0x48 + 0x30, state["mode"])
        g.w32(s.gf + 0x48 + 0x20, 1 + (state["flow"] == 3))
        g.w32(s.gf + 0xB90, state["flow"])
        if s.module == 5:
            # the car of the cup
            g.w32(0x8F9C34 + s.slot * 0xAC, s.cars[(state["cars"][0] or 1) - 1] + 0x20)
        net = state.get("net", 0)
        if net:
            # as in a session whose class is chosen: 0x4929b0 and 0x431e80 answer
            g.patch(0x4929B0, b"\xb8\1\0\0\0\xc3", g.rd(0x4929B0, 6))
            g.patch(0x431E80, b"\xb8" + struct.pack("<I", net) + b"\xc3", g.rd(0x431E80, 6))
        profile = 0x8D9960 + s.slot * 0x1DC
        for i in range(1, 5):
            g.w32(profile + 0x8C + 4 * i, state["help"])
        level, catch = s.u(profile + 0x88), g.rd(profile + 5, 1)[0]
        locks = []
        for kind, first, count in ((Q.CARS, 0, len(s.cars)), (Q.MODES, 1, 12), (Q.LIVERIES, 0, len(s.cars)), (Q.TRACKS, 0, len(s.tracks))):
            shut = [i for i in range(first, count) if not g.call(0x4988F0, eax=kind, edx=i)[0]]
            if shut:
                locks.append(f"{kind}:{','.join(map(str, shut))}")
        head = f"{screen} {s.module} flow {state['flow']} mode {state['mode']} cars {state['cars'][0]},{state['cars'][1]} last 0 help {state['help']} level {level} catch {catch} net {net}"
        s.out.append(f"= live {title} | {head} | {' '.join(locks)} | {s.size[0]} {s.size[1]}")
        s.seen = {}
        s.number()
        s.changes(True)

    def show(s):
        g = s.g
        g.w32(FORCED, s.module)
        g.w32(UISTATE, 2)
        for _ in range(200):
            g.step()
            # shown and not drawn yet
            if g.module == s.module and s.u(UISTATE) == 4:
                break
        else:
            raise RuntimeError(f"the page did not open: {g.where()}")
        s.out.append(f"> open {s.u(s.gf + 0xBA4)}")
        s.number()
        s.changes(True)

    def one(s, dt, keys):
        g = s.g
        # the bindings would not call anything while the top of the stack takes all events
        ignored = s.u(s.u(0x8B2FF0)) == Q.CONSUME
        for k in () if ignored else keys:
            a = g.scratch(0) + 0x60
            g.wr(a, struct.pack("<II", 0, 1))
            if k in HANDLERS:
                g.call(HANDLERS[k])
            elif k == "enter":
                g.call(0x4A53F0, eax=a)
            elif k == "c":
                g.call(0x4AB260, eax=a)
            elif k == "back":
                own = {"car": 0x4AB230, "track": 0x4C56A0}[s.screen]
                g.call(0x4A5450 if s.module in (5, 0x1D) else own, eax=a)
        if s.u(UISTATE) != 4:
            return False
        g.wr(0x5879F4, struct.pack("<f", dt))
        g.step()
        if s.u(UISTATE) != 4 or g.module != s.module:
            # over: the gameflow has taken the page away already
            return False
        s.out.append(f"> pass {struct.pack('>f', dt).hex()} {' '.join(keys)}".rstrip())
        s.number()
        s.changes(True)
        return True

    def play(s, title, screen, state, script):
        s.screen = screen
        s.begin(title, screen, state)
        s.show()
        i = 0
        for w in script.split():
            if w.isdigit():
                for _ in range(int(w)):
                    i += 1
                    if not s.one(1 / 60 if i % 5 else 1 / 45, ()):
                        return
            elif not s.one(1 / 60, w.split("+")):
                return


# each page once: what a page keeps from visit to visit belongs to the first one here
ALONE = (
    ("mode page", "cmode", {}, "30 right 3 right 14 left 10 enter 40"),
    ("cars", "car", dict(cars=(60, 0)), "20 down 14 up 14 enter 90 c 5 right 40 c 30 down 20 down 30 right 30 back 20 up 20 enter 70 enter 60"),
    ("tracks", "track", dict(cars=(20, 0)), "20 down 14 enter 10 up 14 enter 70 right 10 right 260 left 20 left 20 left 30 back 20 enter 70 enter 60"),
    ("options", "ropt", {}, "20 down 12 right 12 left 6 down 12 left 5 left 10 down 10 right 10 down 10 right 10 enter 20 enter 40"),
)
SPLIT = (
    ("mode page, split screen", "cmode", dict(flow=3, help_=0), "20 enter 20 " + "right 6 " * 12 + "enter 40"),
    ("cars, split screen", "car", dict(flow=3, mode=5, cars=(10, 30)), "20 up 14 enter 6 down 14 enter 60 c 20 right 60 enter 40 c 30 back 30 enter 60 enter 40 right 30 enter 60"),
    ("tracks for off-road cars", "track", dict(flow=3, mode=9, cars=(100, 100)), "20 enter 8 up 14 enter 8 down 14 down 14 enter 60 left 20 right 300 enter 60"),
    ("options, split screen", "ropt", dict(flow=3, mode=1), "20 down 10 down 10 left 8 left 8 " + "right 5 " * 7 + "left 5 left 5 left 5 left 5 left 5 down 8 down 8 right 5 down 8 left 5 enter 10 enter 40"),
)
# the cup's page asks for the class of the car that stands in the record of the cup; the network's leaves BACK to the menu as well
OTHERS = (
    ("track after ESC", "track", dict(cars=(112, 0), mode=2), "20 enter 70 back 20 down 20 enter 70 left 25 enter 60"),
    ("cars of a cup", "car", dict(module=5, cars=(75, 0)), "70 right 25 c 20 down 25 up 25 left 30 c 5 c 30 enter 60"),
)
# alone: from here on the program takes itself for one of a network
NET = (
    ("cars of a network game", "car", dict(module=0x1D, net=1, cars=(10, 0)), "70 down 25 right 25 c 20 left 30 enter 60"),
)
RUNS = {"alone": ("640x480", ALONE), "wide": ("1280x720", ALONE), "split": ("640x480", SPLIT), "wide_split": ("1280x720", SPLIT), "others": ("640x480", OTHERS), "others_wide": ("1280x720", OTHERS), "net": ("640x480", NET),
        "net_wide": ("1280x720", NET)}


def in_language(n, size):
    """The private copy of the game gets another language file in the place of the English one, or the English one back."""
    g = Game(n, size=size)
    if not os.path.exists(g.game):
        g.start(size=size, wait=0)
        g.stop()
    at, game = "/LANGUAGE/TLATE_EN.DAT", os.path.join(H, "../../../game")
    with open(f"{game}/LANGUAGE/TLATE_{LANGUAGE}.DAT", "rb") as f:
        data = f.read()
    os.remove(g.game + at)
    with open(g.game + at, "wb") as f:
        f.write(data)
    return g


def main(n, out="ui-race-setup_live.bin", *runs):
    text = []
    for run in runs or RUNS:
        size, pages = RUNS[run]
        w, h = map(int, size.split("x"))
        with in_language(int(n), size) as g:
            g.screen("GAME_FLOW")
            g.freeze()
            s = Live(g, (w, h))
            if not text:
                text += [f"language {LANGUAGE}"] * (LANGUAGE != "EN") + Q.header(s)
            for title, screen, state, script in pages:
                s.play(title, screen, Q.state(**state), script)
            text += s.out
            print(run, len(s.out), "lines", flush=True)
            g.run()
    text = text if out.startswith("/") else Q.compact(text)
    if out.startswith("/"):
        with open(out, "w") as f:
            f.write("\n".join(text))
    else:
        P.write(out, "\n".join(text))


if __name__ == "__main__":
    main(*sys.argv[1:])
