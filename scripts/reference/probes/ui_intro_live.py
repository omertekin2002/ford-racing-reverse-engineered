#!/usr/bin/env python3
"""COMPETITION INTRO and ROUND INTRO in the running original: finished pictures of the band and its lines over black, while they slide and at rest, in
the format of `ui-career_pictures.py`. The game's own functions draw them (0x4cbae0, 0x4cbea0), called between two passes, because the film that calls them
runs in a loop of its own. Then the passes that the page of the save file stands when it loads, without a file and with one.
usage: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui_intro_live.py INSTANCE DIR [WIDTHxHEIGHT]"""

import importlib.util
import os
import random
import struct
import sys

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("pictures", H + "/ui-career_pictures.py")
V = importlib.util.module_from_spec(sp)
sp.loader.exec_module(V)
L, P = V.L, V.P

# module: texts, drawing, words that are cleared when the page is shown, the word for the first picture
PAGES = {
    0x43: (0x4CBD60, 0x4CBAE0, (0x8DB280, 0x8DB288, 0x8DB284), 0x5920B4),
    0x42: (0x4CC2C0, 0x4CBEA0, (0x8DB4D0, 0x8DB4E0, 0x8DB4DC, 0x8DB4D4, 0x8DB4D8), 0x5920BC),
}
LOAD, FILE_THERE = 0x11, 0x40C430


class Intro(V.Pictures):
    def draw(s, module, dt):
        g = s.g
        dev = s.u(0x5B36F4)
        g.call(s.u(s.u(dev) + 4 * 43), stack=(dev, 0, 0, 1, 0xFF000000, 0x3F800000, 0))
        g.wr(0x5879F4, struct.pack("<f", dt))
        g.call(PAGES[module][1])

    def film(s, module, name, seed):
        s.rng = random.Random(f"intro {seed}")
        s.page = name
        s.scenario(name)
        s.state(**P.states(s, module) | {"race": 0, "playing": 0})
        s.word(s.gf + 0xBA8, module)
        texts, _, zero, first = PAGES[module]
        s.g.call(texts)
        for a in zero:
            s.word(a, 0)
        s.word(first, 1)
        s.out.append(f"> open {module}")
        for i in range(240):
            if i in (100, 118, 239):
                s.draw(module, 0.0)
                s.g.call(0x412A00)  # shown, as behind each picture of the film
                s.out.append(f"shot {name}_{i}")
                s.g.presented(f"{s.dir}/{name}_{i}.png")
            dt = P.f32(1 / 60)
            s.draw(module, dt)
            s.out.append(f"> pass {P.bits(dt)} {P.bits(dt)}")


def file_page(g, there):
    """Modules and states of the menus, pass by pass."""
    old = g.rd(FILE_THERE, 6)
    if not there:
        g.patch(FILE_THERE, b"\xb8" + struct.pack("<i", -110) + b"\xc3", old)
    g.w32(L.FORCED, LOAD)
    g.w32(L.UISTATE, 2)
    out = []
    for _ in range(12):
        g.step()
        out.append(f"{g.module:x}:{g._u(L.UISTATE)}")
    if not there:
        g.patch(FILE_THERE, old, g.rd(FILE_THERE, 6))
    return " ".join(out)


def record(g, out, size):
    s = Intro(g, size, random.Random(1))
    s.dir = out
    kept = g.rd(s.gf + 0xB90, 0xB0)
    for i, (module, name) in enumerate([(0x43, "cup_intro"), (0x42, "round_intro"), (0x43, "cup_intro2"), (0x42, "round_intro2")]):
        s.film(module, name, i)
    with open(out + "/script.txt", "w") as f:
        f.write("\n".join(s.out) + "\n")
    g.wr(s.gf + 0xB90, kept)


def main(n, out, size="640x480"):
    os.makedirs(out, exist_ok=True)
    with L.Game(int(n), size=size) as g:
        g.screen("GAME_FLOW")
        g.freeze()
        g.every_step_draws()
        record(g, out, tuple(map(int, size.split("x"))))
        for there in (False, True):
            print("save file" if there else "no save file", file_page(g, there), flush=True)
        g.run()


if __name__ == "__main__":
    main(*sys.argv[1:])
