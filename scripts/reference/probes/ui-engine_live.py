#!/usr/bin/env python3
"""The running original's main menu, pass by pass, in the format of `ui-engine_port.py frames`: opening animation, focus moves, the EXIT question,
the accept transition. Each step holds the calls that the page's code makes (0x4b42d0, 0x4b4430, 0x4b44b0, 0x4b4590) and, after every pass
of the main loop, the words of all objects. The Rust engine must reach the same words (rust/crates/fr3-ui/src/engine/tests.rs).
usage: ui-engine_live.py INSTANCE WIDTHxHEIGHT...     writes rust/crates/fr3-ui/tests/data/ui-engine_live.bin; takes a minute per size"""

import importlib.util
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import UISTATE, Game

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("ui_engine_port", H + "/ui-engine_port.py")
P = importlib.util.module_from_spec(sp)
sp.loader.exec_module(P)

SCREEN, BAR, ROWS, TEXTS = 0x591C9C, 0x591C98, 0x8DA460, 0x591CA0


class Memory:
    """What Ui needs of an emulator, on the running game."""

    def __init__(s, g):
        s.g = g

    def r(s, a, n):
        return s.g.rd(a, n)


class Live(P.Frames):
    def __init__(s, g, size):
        s.g, s.size, s.e = g, size, Memory(g)
        s.u = g._u
        s.seen, s.out, s.cb = {}, [], {}

    def below(s, o):
        """An object and what is below it, parents first: the order in which a script makes them."""
        out = [o]
        c = s.u(s.u(o + 4) + 0x98)
        while c:
            out += s.below(c)
            c = s.u(s.u(c + 4) + 0x9C)
        return out

    def number(s):
        s.objs = [o for o in s.below(s.u(SCREEN)) if o not in s.box] + s.box
        s.num = {o: i for i, o in enumerate(s.objs)}
        if s.box[0] not in s.below(s.u(SCREEN)):
            s.objs = [o for o in s.objs if o not in s.box]
            s.num = {o: i for i, o in enumerate(s.objs)}

    def op(s, *a):
        s.out.append("> " + " ".join(map(str, a)))

    def passes(s, n):
        """The gate holds the main loop between gameflow and drawing: the time of the frame can still be chosen."""
        for i in range(n):
            dt = struct.pack("<f", 1 / 60 if i % 4 else 1 / 45)
            s.g.wr(0x5879F4, dt)
            s.g.step()
            s.op("pass", dt[::-1].hex())
            s.number()
            s.changes(True)

    def words(s, o, num):
        """The page's own callbacks count as `Callback::Screen`."""
        r = []
        for w in super().words(o, num):
            at, _, v = w.partition("=")
            if at in ("100", "108", "10c", "110", "114") and 0x4A7A00 <= int(v, 16) < 0x4B7700:
                w = f"{at}=1"
            r.append(w)
        return r

    def run(s):
        g = s.g
        s.box = s.below(s.u(0x591D54))
        s.out.append(f"= live main menu | UI\\GAMEF.UI | {s.size[0]} {s.size[1]}")
        g.freeze()
        rows = [s.u(ROWS + 4 * i) for i in range(1, 8)]
        s.number()
        for i, o in enumerate(rows, 1):
            if o:
                n = f"#{s.num[o]}"
                s.op("drawable", n, 1)
                s.op("colour_animation", n, 3)
                s.op("item", n, i)
                s.op("callbacks", n, 3)
                s.op("text_id", n, s.u(TEXTS + 4 * i))
        s.op("callbacks", "#0", 4)
        s.op("mode", "#0", 3, 3)
        s.op("drawable", f"#{next(i for i, o in enumerate(s.objs) if s.ws(s.u(s.u(o + 4) + 0xB8)) == 'GAME_VERSION_INFO')}", 0)
        # the page opens again, forced by the exe's own variable
        g.w32(0x591CC0, 2)
        g.w32(0x5917D8, 0x13)
        g.w32(UISTATE, 2)
        for _ in range(20):
            g.step()
            # the page was shown and not drawn yet
            if s.u(UISTATE) == 4 and s.u(s.u(s.u(SCREEN) + 4) + 0xD0) == 0:
                break
        else:
            raise RuntimeError(f"the page did not open: {g.where()}")
        focus = s.num[s.u(0x5918E4)]
        bar = s.num[s.u(BAR)]
        s.op("focus", f"#{focus}")
        s.op("move_bar", f"#{bar}", f"#{focus}")
        # the rings go on with what they showed at the last visit
        for i, o in enumerate(s.objs):
            if (s.ws(s.u(s.u(o + 4) + 0xB8)) or "").startswith("MENUBAR_PULSE"):
                s.op("colour", f"#{i}", f"{s.u(s.u(o + 4) + 0x138):08x}")
        s.op("show_standard", "#0", 0x1AA, 1, 1)
        s.passes(40)

        def move(fn, name):
            g.call(fn)
            s.op(name)
            s.op("move_bar", f"#{bar}", f"#{s.num[s.u(0x5918E4)]}")

        move(0x4A55A0, "down")
        s.passes(3)
        move(0x4A55A0, "down")
        s.passes(14)
        move(0x4A54E0, "up")
        s.passes(2)
        for _ in range(3):
            move(0x4A54E0, "up")
        s.passes(12)
        # EXIT TO OS: the question
        g.wr(g.scratch(0) + 0x60, struct.pack("<II", 0, 1))
        assert s.u(s.u(s.u(0x5918E4) + 4) + 0xB0) == 7, "the focus is not on EXIT"
        g.call(0x4A53F0, eax=g.scratch(0) + 0x60)
        s.op("select")
        s.op("release", "#0")
        s.op("message", 1, s.text_of(0xB9))
        s.op("message_buttons", "|".join([s.text_of(0x2B9), s.text_of(0x2AA)]))
        s.passes(16)
        g.call(0x4A5660)
        s.op("left")
        s.passes(2)
        g.call(0x4A5720)
        s.op("right")
        s.passes(20)
        g.call(0x4A53F0, eax=g.scratch(0) + 0x60)
        s.op("select")
        s.op("message_close")
        s.op("move_bar", f"#{bar}", f"#{s.num[rows[5] or rows[6]]}")
        s.number()
        s.passes(4)
        # SINGLE PLAYER: the accept transition until the page ends
        for _ in range(2):
            move(0x4A55A0, "down")
        s.passes(12)
        g.call(0x4A53F0, eax=g.scratch(0) + 0x60)
        s.op("select")
        s.op("accept", "#0")
        n = 0
        while s.u(UISTATE) == 4:
            s.passes(1)
            n += 1
        print(s.size, "accept transition:", n, "passes", file=sys.stderr)
        g.run()
        return s.out

    def text_of(s, i):
        """0x4f9630 on the game's thread."""
        return s.ws(s.g.call(0x4F9630, eax=i)[0])


def main(n, sizes):
    out = []
    for size in sizes:
        w, h = map(int, size.split("x"))
        with Game(int(n), size=size) as g:
            g.screen("GAME_FLOW")
            out += Live(g, (w, h)).run()
    P.write("ui-engine_live.bin", "\n".join(out))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
