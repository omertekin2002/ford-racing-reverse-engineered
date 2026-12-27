#!/usr/bin/env python3
"""Models in menu pages of the running ORIGINAL: pictures, the scene lines for fr3-render, and snapshots for the draw calls.

  render-cars_menus.py N OUTDIR PAGE[@snapshot] ... [--size 640x480]
  render-cars_menus.py draws SNAPSHOT OUT.txt [X0 Y0 X1 Y1]   (run with the tools venv) scene lines and draw calls of the page in the snapshot, from the
                                                       emulator; with another area for the views of ui_3d.c, as fractions of the window
PAGE: car:CAR[:LIVERY[:ANGLE]] the page of the cars (0x4ab480), LIVERY 1..12, ANGLE in radians; for the areas of ui_3d.c (0x4a6830) any module name of navigate.py and keys to press there:
TROPHY_COLLECTION+Down+Return, CHALLENGE_SELECT+Return+Return (the instructions of a challenge); reward:KIND:NUMBER the page of a reward (0x4c0eb0: 1 car,
4 cup, 6 liveries, 9 shield, 10 token of a car, 12 trophy); trophies:ROW every model of a row of the trophy page, as PAGE-0, PAGE-1 ...
OUTDIR/PAGE.png is the page, PAGE.bare.png the same without the models, PAGE.txt has a line `model` (scene_file.rs) for each model on it."""

import importlib.util
import os
import struct
import sys
import time

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
B = 0x8FDC00
SEEN, CAVE = B + 0x2C0, B + 0x340  # the views that 0x4a6830 has drawn, and the code that notes them
DRAW, MODEL_DRAW = 0x4A6830, 0x51A830
MODEL, SHADOW, TX, TY, TZ, ANGLE = 0x591B08, 0x591B0C, 0x591B1C, 0x591B24, 0x591B28, 0x591B2C
LIVERIES = "INVALID A A1 A2 B B1 B2 C C1 C2 DEFAULT D1 D2".split()


def install(g):
    """0x4a6830 notes its argument: SEEN counts, SEEN + 4 .. hold the last four."""
    code = b"\x53\x8b\x1d" + struct.pack("<I", SEEN) + b"\x83\xe3\x03\x89\x04\x9d" + struct.pack("<I", SEEN + 4)
    code += b"\xff\x05" + struct.pack("<I", SEEN) + b"\x5b"
    code += g.rd(DRAW, 5)
    code += b"\xe9" + struct.pack("<i", DRAW + 5 - (CAVE + len(code) + 5))
    g.wr(CAVE, code)
    g.wr(DRAW, b"\xe9" + struct.pack("<i", CAVE - DRAW - 5))


def model_lines(rd, views, car_page):
    """`model` lines for the views of ui_3d.c, or the one of the car page."""

    def u(a):
        return struct.unpack("<I", rd(a, 4))[0]

    def f(a, n=1):
        v = struct.unpack(f"<{n}f", rd(a, 4 * n))
        return v[0] if n == 1 else list(v)

    def text(a):
        return rd(a, 0x40).split(b"\0")[0].decode("latin1")

    def shape(o):
        db = 0x751B40 + (u(o + 4) >> 8 & 15) * 0x118
        livery = text(u(u(db + 0x94) + 4 * (u(o + 8) >> 16))) if u(db + 0xC4) else "DEFAULT"
        name = text(u(u(db + 0x8C) + 4 * (u(o + 4) >> 16)))
        return name, LIVERIES.index(livery) if livery in LIVERIES else 0

    def line(o, directory, *v):
        name, livery = shape(o)
        return f"model {directory} {name} {livery} " + " ".join(x if isinstance(x, str) else repr(x) for x in v)

    size = [u(0x5B34A4), u(0x5B34A8)]
    out = []
    if car_page:
        o = u(MODEL)
        name = shape(o)[0]
        out.append(
            line(o, f"3DDATA/CARS/{name}", "raw", 0.0, 0.0, float(size[0]), float(size[1]), f(TX), f(TY), f(TZ), 0.0, 0.0, 0.0, 0.0, 0.0, -8.0, 0.0)
            + f" {struct.unpack('<f', struct.pack('<I', 0xBD9B2165))[0] * 57.29577951308232!r} 0.0 1.1344640254974365 ff80808c ffc0c0c0 1.0 85.0 30.0 1.0 1 1 {f(ANGLE)!r}"
        )
    for v in views:
        o = u(v + 0x10)
        if not o:
            continue
        area = f(0x8F3600 + 0x2A4, 4)
        rot, cam = f(v + 0x24, 3), f(v + 0x30, 6)
        name = shape(o)[0]
        kind = "CARS" if os.path.isdir(f"{H}/../../../game/3DDATA/CARS/{name}") else "UI"
        directory = "3DDATA/MISC" if name == "PAINT_CAN" else f"3DDATA/{kind}/{name}"
        out.append(
            line(o, directory, "menu", *area, *f(v + 0x18, 3), *rot, *cam, 1.1344640254974365, f"{u(v + 0x160):08x}", f"{u(v + 0x164):08x}", 0.7)
            + f" {f(v + 0x174)!r} {f(v + 0x178)!r} {(u(v + 0x16C) & 255) / 255 if u(v + 0x168) else 1.0!r} {int(u(v + 0x170) != 0)} {int(u(v + 0x17C) != 0)} 0.0"
        )
    return out


def open_page(g, part):
    """Shows a page of the command line and gives the areas of ui_3d.c on it a moment to load."""
    g.run()
    if part[0] == "car":
        # the class of the selected car has the focus, Enter goes to its cars
        g.screen("CAR_SELECT", car=part[1], settle=3)
        g.key("Return")
        g.wait(lambda: g._u(MODEL), 20, "model")
        time.sleep(2)
        if len(part) > 2:
            # as the page does it itself: 0x4abe10 with the object and the number of the letter
            g.freeze()
            g.call(0x4ABE10, eax=g._u(MODEL), edx=0, ebx=int(part[2]))
        return
    if part[0] == "reward":
        item = CAVE + 0x60
        g.wr(item, struct.pack("<2i", int(part[1]), int(part[2])))
        gameflow = g._u(0x5917B4)
        g.w32(gameflow + 0xC90, item)
        g.w32(gameflow + 0xC94, 0)
        g.screen("REWARDS", settle=5)
        return
    module, *keys = part[0].split("+")
    if module == "trophies":
        module, keys = "TROPHY_COLLECTION", [*["Down"] * int(part[1]), "Return"]
    g.screen(module, settle=3)
    for key in keys:
        g.key(key)
        time.sleep(2)
    time.sleep(3)


def photograph(g, path, car_page, angle, snap):
    """The page as it stands, with the scene lines, and without its models."""
    g.freeze()
    if car_page:
        # the turntable stands still at the wanted angle
        g.wr(0x55517C, bytes(4))
        g.wf(ANGLE, angle)
    g.w32(SEEN, 0)
    g.step(3)
    g.freeze()
    # no callback after drawing, which would turn the model
    turning = {}
    for i in range(min(4, g._u(SEEN))):
        v = g._u(SEEN + 4 + 4 * i)
        turning.setdefault(v, g._u(v + 0x150))
        g.w32(v + 0x150, 0)
    g.w32(SEEN, 0)
    g.step(3)
    g.freeze()
    views = sorted({g._u(SEEN + 4 + 4 * i) for i in range(min(4, g._u(SEEN)))})
    if snap:
        g.snapshot(f"{path}.snap")
    time.sleep(0.5)
    g.shot(f"{path}.png")
    lines = ["size %d %d" % tuple(struct.unpack("<2I", g.rd(0x5B34A4, 8)))]
    lines += model_lines(g.rd, views, car_page)
    open(f"{path}.txt", "w").write("\n".join(lines) + "\n")
    keep = g.rd(MODEL_DRAW, 1)
    g.wr(MODEL_DRAW, b"\xc3")
    g.step(3)
    g.freeze()
    time.sleep(0.5)
    g.shot(f"{path}.bare.png")
    g.wr(MODEL_DRAW, keep)
    for v, function in turning.items():
        g.w32(v + 0x150, function)
    print(os.path.basename(path), len(lines) - 1, "models", flush=True)


def live(n, out, pages, size):
    from navigate import Game

    os.makedirs(out, exist_ok=True)
    with Game(n, size=size) as g:
        g.unlock_all()
        install(g)
        for spec in pages:
            page, _, snap = spec.partition("@")
            name = page.replace(":", "-").replace("+", "-").lower()
            part = page.split(":")
            car = part[0] == "car"
            try:
                open_page(g, part)
                if part[0] != "trophies":
                    photograph(g, f"{out}/{name}", car, float(part[3]) if len(part) > 3 else 8.8, snap)
                    continue
                rows, columns = [(2, 14), (1, 7), (2, 7), (1, 3)][int(part[1])]
                for i in range(rows * columns):
                    if i:
                        g.run()
                        g.key("Right")
                        if i % columns == 0:
                            g.key("Down")
                        time.sleep(4)
                    photograph(g, f"{out}/{name}-{i}", False, 0.0, snap)
            except Exception as x:
                print("FAILED", name, repr(x), flush=True)


def draws(snap, out, area=None):
    s = importlib.util.spec_from_file_location("render_cars_draws", H + "/render-cars_draws.py")
    cars = importlib.util.module_from_spec(s)
    s.loader.exec_module(cars)
    t = cars.trace.Tracer(snap, None)
    e = t.e
    count = e.ru32(SEEN)
    size = tuple(e.ru32(0x5B34A4, 2))
    views = sorted({e.ru32(SEEN + 4 + 4 * i) for i in range(min(4, count))})
    car = e.ru32(MODEL) != 0 and not views
    objects = [e.ru32(MODEL), e.ru32(SHADOW)] if car else [x for v in views for x in e.ru32(v + 0x10, 2)]
    m = cars.Memory(e.r)

    def handle(o):
        return e.ru32(o + (0x28 if m.b(o + 11) & 0x80 else 0x1C))

    for o in filter(None, objects):
        d = m.u(o + 4) >> 8 & 15
        if not d:
            continue  # the spray can of 3DDATA/MISC: the names of its textures are clear already
        db = 0x751B40 + d * 0x118
        model = m.text(m.u(m.u(db + 0x8C) + 4 * (m.u(o + 4) >> 16))).removesuffix("_SHADOW")
        for i in range(m.u(db + 0xF0)):
            texture = m.u(m.u(db + 0x100) + 12 * i + 8)
            if texture:
                t.names[handle(texture)] = f"{d}:{model}#{i}[00]"
    for a, n in ((0x63A034, "BLACK"),):
        t.names[handle(e.ru32(a))] = n
    state = dict(t.state)
    keep = dict(cars.draws.PASS)
    cars.draws.PASS.clear()
    # everything that 0x51a830 draws
    cars.draws.PASS.update({f"{x:x}": 1 for x in range(0x51A830, 0x51A8C0)})
    if area:
        # the arguments of 0x516c90 (edges) and 0x516d80 (4 width, 3 height)
        def other(u, address, size, _):
            values = {0x516C90: area, 0x516D80: [4 * (area[2] - area[0]), 3 * (area[3] - area[1])]}.get(address)
            if values:
                e.wf32(e.reg("esp") + 4, *values)

        e.u.hook_add(cars.UC_HOOK_CODE, other, begin=0x516C90, end=0x516D80)
    calls = [(0x4AB480, 0)] if car else [(DRAW, v) for v in views]
    for number, (fn, a) in enumerate(calls):
        e.save()
        t.log.clear()
        lines = model_lines(e.r, [a] if a else [], car)
        e.call(fn, eax=a, max_insn=100_000_000)
        if a:
            # the drawing has set the area; the plugin moves it later, as the renderer does
            words = lines[0].split(" ")
            words[5:9] = [repr(x) for x in e.rf32(0x8F3600 + 0x2A4, 4)]
            if area:
                words[4] = "raw"
            lines = [" ".join(words)]
        rows = cars.world.rows(t.log, state)
        areas = {" ".join(x.split()[1:5]) for x in t.log if x.startswith("VIEWPORT")}
        rows += [f"viewport {x}" for x in sorted(areas)]
        if os.environ.get("KEEP_LOG"):
            open(out + ".log", "w").write("\n".join(t.log))
        e.restore()
        name = out if len(calls) == 1 else out.replace(".txt", f"-{number}.txt")
        open(name, "w").write("\n".join(["size %d %d" % size, *lines, *rows]) + "\n")
        print(name, len(rows), "rows")
    cars.draws.PASS.clear()
    cars.draws.PASS.update(keep)


def main():
    a = sys.argv[1:]
    if a[0] == "draws":
        return draws(a[1], a[2], [float(x) for x in a[3:7]])
    size = "640x480"
    if "--size" in a:
        i = a.index("--size")
        size = a[i + 1]
        del a[i : i + 2]
    live(int(a[0]), a[1], a[2:], size)


if __name__ == "__main__":
    main()
