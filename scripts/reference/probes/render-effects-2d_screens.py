#!/usr/bin/env python3
"""Pictures of menus and of the race HUD of the ORIGINAL, each with the 2D primitives that it drew: test data for the 2D layer of fr3-render.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY render-effects-2d_screens.py N OUTDIR [--size 640x480] NAME ...       NAME: a module of navigate.py, or HUD (a race with its HUD, cars switched off)
OUTDIR/NAME.png is the picture, NAME.list the primitives in the lines of render-effects-2d_draws.py flat (`clip` in lines of their own), found by running the
drawing code of a snapshot of the same moment in the emulator. HUD has the scene file NAME.txt and the memory image NAME.bin, too."""

import glob
import importlib.util
import os
import shutil
import struct
import sys

H = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [H + "/..", H + "/../.."]


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


GAME = H + "/../../../game/"


def collections():
    """Entry name -> {picture data: folder} of all collections of the game."""
    from unpack_resources import decode, has_wrapper

    found = {}
    for path in sorted(glob.glob(GAME + "GRAPHICS/**/graphics.pcg", recursive=True)):
        b = open(path, "rb").read()
        b = decode(b, 1 << 30) if has_wrapper(b) else b
        n = struct.unpack_from("<I", b)[0]
        base = 16 + 16 * n + 127 & ~127
        entries = [struct.unpack_from("<I12s", b, 16 + 16 * i) for i in range(n)]
        starts = sorted({o for o, _ in entries} | {len(b) - base})
        folder = os.path.relpath(os.path.dirname(path), GAME).replace(os.sep, "/")
        for o, name in entries:
            data = b[base + o : base + starts[starts.index(o) + 1]]
            found.setdefault(name.split(b"\0")[0].decode("latin1").upper(), {}).setdefault(data, folder)
    return found


def number(x):
    return repr(float(x))


class List:
    """The primitives that code of a snapshot draws."""

    def __init__(self, snapshot):
        self.lines, self.clip, self.wait = [], None, None
        self.g = load("render-effects-2d_draws").Drawn(snapshot)
        self.g.t.any = True
        e = self.e = self.g.sim.e
        db = 0x751B40
        self.misc, self.pictures = {}, collections()
        for i in range(e.ru32(db + 0xF0)):
            name = e.r(e.ru32(e.ru32(db + 0x108) + 4 * i), 40).split(b"\0")[0].decode()
            self.misc[e.ru32(e.ru32(db + 0xF8) + 4 * i)] = name
        for address, what in (
            (0x420D90, self.picture),
            (0x41A940, self.corner),
            (0x41F140, self.text),
            (0x418470, self.fill),
            (0x4185D0, self.dot),
            (0x41A300, self.strip),
        ):
            e.watch(address, what)

    def args(self, n):
        return self.e.ru32(self.e.reg("esp") + 4, n)

    def f(self, v):
        return struct.unpack("<f", struct.pack("<I", v))[0]

    def add(self, line):
        clip = self.e.rf32(0x73A470, 4)
        if clip != self.clip:
            self.clip = clip
            self.lines.append("clip " + " ".join(map(number, clip)))
        self.lines.append(line)

    def picture(self, e):
        a = self.args(13)
        path = b""
        name = e.ru32(a[11] + 0x34)
        while b"\0" not in path:
            path += e.r(name + len(path), 16)
        folder, _, entry = path.split(b"\0")[0].decode("latin1").replace("\\", "/").rpartition("/")
        assert a[9] == 8, f"alpha test {a[9]}"
        entry = entry.rsplit(".", 1)[0]
        if not folder:
            # only the name is left; pictures of the same name in several collections cannot be told apart unless they are the same
            folders = self.pictures[entry.upper()]
            assert len(folders) == 1, f"{entry} is in {list(folders.values())}"
            (folder,) = folders.values()
        self.wait = [folder.upper(), entry, f"{a[12]:08x}", []]

    def corner(self, e):
        if self.wait:
            self.wait[3] += e.rf32(e.reg("esp") + 4, 2)
            if len(self.wait[3]) == 8:
                folder, entry, colour, at = self.wait
                self.wait = None
                self.add(f"picture {folder} {entry.replace(' ', '_')} {colour} " + " ".join(map(number, at)))

    def text(self, e):
        a, at, word = self.args(11), e.reg("eax"), b""
        if not at or not e.ru32(0x58C994):
            return
        while e.r(at + len(word), 2) != b"\0\0":
            word += e.r(at + len(word), 2)
        x, y, scale = self.f(a[0]), self.f(a[1]), self.f(a[10])
        assert not a[3] or a[6] & 0x7FFFFFFF == 0, "turned text"
        if not a[7]:
            x, y, scale = int(x), int(y), 1.0
        numbers = " ".join(map(number, (x, y, scale, self.f(a[8]), self.f(a[9]))))
        word = word.decode("utf-16le").encode("utf-16be").hex() or "-"
        self.add(f"text {e.ru32(0x58C7E4)} {a[2]} {e.ru32(0x5B1490):08x} {numbers} {word}")

    def fill(self, e):
        def signed(n):
            v = e.reg(n)
            return v - (1 << 32) if v >> 31 else v

        self.add(f"fill {self.args(2)[0]:08x} " + " ".join(number(signed(n)) for n in ("eax", "edx", "ebx", "ecx")))

    def dot(self, e):
        a = self.args(6)
        x0, y0, x1, y1 = map(self.f, a[:4])
        assert self.misc[a[5]] == "MAP_DOT"
        self.add(f"dot {a[4]:08x} " + " ".join(map(number, (x0, y0, x1, y0, x1, y1, x0, y1))))

    def strip(self, e):
        n, at = e.reg("eax"), e.reg("edx")
        points = [e.rf32(at + 16 * i, 4) for i in range(n)]
        colour = e.reg("ebx") & 0xFFFFFF | int(points[0][3] * 255) << 24
        # the plugin squeezes the points behind this call
        self.add(f"strip {colour:08x} {number(points[0][2])} " + " ".join(number(x) for p in points for x in p[:2]))

    def run(self, function):
        self.g.t.begin()
        self.e.wu32(0x58C994, 1)
        self.e.wu32(0x58F3C0, 1)
        self.e.call(function, eax=1, max_insn=0)
        assert not self.g.t.log, self.g.t.log
        return self.lines


def menu(g, name, out, snapshot):
    g.unlock_all()
    g.screen(name, settle=3.0)
    g.freeze()
    g.step(3)
    g.snapshot(snapshot)
    g.step(1)
    g.presented(f"{out}/{name}.png")
    return "menu", 0x47C5C0


def hud(g, name, out, snapshot, size):
    from trace import script
    from world_dump import Dump

    pictures = load("render-world_pictures")
    g.unlock_all()
    g.race("JAPBF", car="COBRA", laps=2, ai=3)
    g.wait_go()
    g.scripted(True, draw=False)
    ctl = script("0:t=1,200:s=1;h=1")
    human = next(c for c in g.cars() if g._u(c[2] + 0x11C) == 5)
    # drawn long enough for the messages of the start to be gone, which move on when they are drawn
    for i in range(620):
        if i == 380:
            g.drawing(True)
            g.every_step_draws()
            pictures.off(g, "car_shadows", "ground_shadows", "cars", "lamps", *pictures.ANIMATE)
        g.controls(human, **ctl(i))
        g.step(1)
    g.snapshot(snapshot)
    dump = Dump(snapshot)
    dump.state("0", g.rd)
    dump.save(f"{out}/{name}.bin")
    text = pictures.scene_text(g.rd, "JAPBF", size)
    q = g._u(pictures.VIEW + 0x298)
    text += "centre " + " ".join(repr(x) for x in g._f(q + 0x30, 3)) + "\n"
    open(f"{out}/{name}.txt", "w").write(text)
    g.step(1)
    g.presented(f"{out}/{name}.png")
    # the 3D scene shows the state before the step, the HUD the one after it
    shutil.rmtree(snapshot)
    g.snapshot(snapshot)
    return "hud", 0x52BCD0


def main():
    from navigate import Game

    a, size = sys.argv[1:], "640x480"
    if "--size" in a:
        i = a.index("--size")
        size = a[i + 1]
        del a[i : i + 2]
    n, out = int(a[0]), os.path.abspath(a[1])
    os.makedirs(out, exist_ok=True)
    wh = tuple(map(int, size.split("x")))
    for name in a[2:]:
        snapshot = f"{out}/{name}.snap"
        try:
            with Game(n, size=size) as g:
                layer, function = hud(g, name, out, snapshot, wh) if name == "HUD" else menu(g, name, out, snapshot)
            lines = List(snapshot).run(function)
            open(f"{out}/{name}.list", "w").write("\n".join([f"size {wh[0]} {wh[1]} {layer}", *lines]) + "\n")
            print(name, len(lines), "primitives", flush=True)
        except Exception as x:
            print("FAILED", name, repr(x), flush=True)
        shutil.rmtree(snapshot, ignore_errors=True)


if __name__ == "__main__":
    main()
