#!/usr/bin/env python3
"""The front-end pages of the running original, pass by pass, in the format of `ui-front_port.py`: the real gameflow leads from page to page, the
FILE pages included. The handlers of the keys are called on the game's own thread while its main loop stands at the gate of navigate.py, between
gameflow and drawing. After every pass the words of all objects of the page are written.
usage: ui-front_walk.py INSTANCE [640x480|1280x720|race1|race2|title640x480|title1280x720|
calibration640x480|calibration1280x720|file640x480|file1280x720]...      writes rust/crates/fr3-ui/tests/data/ui-front_live.bin from these runs; those
not named are taken from the last time (artifacts/reference/work/ui-front/walk_*.txt)
pictures: with PICTURES=DIR each run also saves what the back buffer shows after steps `shot NAME`. The port writes what it draws there with
FR3_UI_FRONT=artifacts/reference/work/ui-front/walk_live_RUN.txt FR3_UI_LISTS=DIR cargo test --release -p fr3-ui further_runs, and
FR3_SCREENS=DIR cargo test --release -p fr3-render --test render-effects-2d_screens draws that and compares."""

import importlib.util
import os
import re
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import UISTATE, Game

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("front", HERE + "/ui-front_port.py")
front = importlib.util.module_from_spec(spec)
spec.loader.exec_module(front)


FILE_PAGES = (0xF, 0x10, 0x11, 0x12)
PICTURES = os.environ.get("PICTURES")


class Memory:
    """What Pages needs of an emulator, on the running game."""

    def __init__(s, g):
        s.g = g
        s.f = lambda x: struct.unpack("<I", struct.pack("<f", x))[0]

    def r(s, a, n):
        # a text can end just before the end of the memory
        while n:
            try:
                return s.g.rd(a, n)
            except OSError:
                n //= 2
        raise OSError(hex(a))


class Live(front.Pages):
    def __init__(s, g, size):
        s.g, s.size, s.e = g, size, Memory(g)
        s.u = g._u
        s.templates, s.seen, s.out, s.cb = {}, {}, [], {}
        s.skip, s.waits = False, False
        s.states = []

    def shot(s, name):
        """The picture of the last pass."""
        if PICTURES:
            name = f"{name}_{s.size[0]}"
            s.note("shot", name)
            s.g.presented(f"PNG24:{PICTURES}/{name}.png")

    def note(s, *a):
        s.out.append("> " + " ".join(map(str, a)))

    def look(s):
        s.objs = s.below(s.top())
        s.num = {o: i for i, o in enumerate(s.objs)}
        s.changes(True)

    def profile_ops(s):
        """The state of the game, for the port to start with."""
        g = s.g
        n = s.u(0x594BA4)
        for i in range(n):
            a = s.u(0x594BA0) + 0x50 * i
            info = g.rd(a, 0x50)
            slot = next(k for k in range(4) if g.rd(0x8B3424 + 0x354 * k, 16) == info[:16])
            product = g.rd(0x8B3434 + 0x354 * slot, 16)
            ff = s.u(0x8B355C + 0x354 * slot)
            s.note("device", info[:16].hex(), product.hex(), 0, int(ff != 0), info[16:].split(b"\0")[0].decode("latin1"))
        for i in range(3):
            a = front.PROFILE + 0x1DC * i
            s.note("name", i, s.ws(a + 6) or "")
            for at, k in (*front.FIELDS, (0x8C, 5)):
                s.note("poke", i, f"{at:x}", *[f"{x:08x}" for x in struct.unpack(f"<{k}I", g.rd(a + at, 4 * k)) if at != 0x1A8])
        s.note("current", g.profile)

    def key(s, k):
        g = s.g
        ev = g.scratch(0) + 0x60
        g.wr(ev, struct.pack("<7I", 0, 1, 0, 0, front.ARROWS.get(k, 0), 0x3F800000, 0))
        dt = g.rd(0x5879F4, 4)[::-1].hex()
        if k == "c":
            fn = 0x4B2E30
        elif g.module == 0x3E:
            fn = 0x4C3780
        else:
            fn = front.KEYS[k]
        s.note("key", k, 1, dt)
        g.call(fn, eax=ev)
        # a page that ended lets go of the pressed row when the gameflow hears of it, in the pass that follows
        if s.u(UISTATE) == 4:
            s.look()

    def char(s, c):
        s.note("char", ord(c))
        s.g.call(0x4B6E50, ebx=ord(c))
        s.look()

    def rings(s):
        """The rings of DRIVER SELECT go on with what they showed when the game started: colour, progress and time of the four clocks."""
        out = []
        for i, o in enumerate(s.below(s.u(0x591C64))):
            d = s.u(o + 4)
            if (s.ws(s.u(d + 0xB8)) or "").startswith("MENUBAR_PULSE"):
                words = [0x138, *range(0xBC, 0xDC, 4)]
                out.append(("ring", i, *[f"{s.u(d + at):08x}" for at in words]))
        return out

    def passes(s, n, dts=(1 / 60, 1 / 45, 1 / 60, 1 / 30)):
        """One pass draws the page, then polls and lets the gameflow act."""
        g = s.g
        for i in range(n):
            state = s.u(UISTATE)
            rings = s.rings() if state == 3 and g.module == 0x0C else []
            dt = struct.pack("<f", dts[i % len(dts)])
            g.wr(0x5879F4, dt)
            g.step()
            s.states.append((g.module, s.u(UISTATE)))
            s.note("pass", dt[::-1].hex())
            if state == 3:
                # the page that was drawn is gone already
                for ring in rings:
                    s.note(*ring)
                s.note("open", g.module)
                s.seen = {}
                if g.module in FILE_PAGES:
                    # it draws itself once and then does its work, before it is open; written is how far its clocks are after that
                    failed = ["failed"] if s.u(UISTATE) == 4 else []
                    s.note("file", f"{s.u(s.u(s.top() + 4) + 0xD0):08x}", *failed)
                s.look()
                return True
            s.look()
        return False

    def until(s, module, n=90):
        """Goes on until a page is open; pages of files come and go."""
        for _ in range(n):
            s.passes(1, (1 / 30,))
            if s.g.module == module and s.u(UISTATE) == 4:
                print("module and state after each pass:", *(f"{m:x}:{n}" for m, n in s.states[-6:]), file=sys.stderr)
                return
        raise RuntimeError(f"module {module:x}: {s.g.where()}")

    def item(s):
        return s.u(s.u(s.u(0x5918E4) + 4) + 0xB0)

    def go_to(s, item):
        for _ in range(8):
            if s.item() == item:
                return
            s.key("down")
            s.passes(3)
        raise RuntimeError(f"row {item}: {s.g.where()}")

    def choose(s, item, module):
        s.go_to(item)
        s.key("select")
        s.passes(1)
        s.shot(f"leaving_{module:x}")
        s.until(module)
        s.passes(3)
        s.shot(f"coming_{module:x}")
        s.passes(9)
        s.shot(f"page_{module:x}")

    def leave(s, module):
        s.key("back")
        s.until(module)
        s.passes(4)

    def walk(s):
        g = s.g
        g.freeze()
        s.out.append(f"= live | {s.size[0]} {s.size[1]}")
        s.profile_ops()
        # the main menu was open while the game started: its page is not in its first state (ui-engine_live.py compares it)
        # so was DRIVER SELECT, for longer than its animations; what it was like is not written
        s.note("open", 0x0C)
        for _ in range(6):
            s.note("pass", "3e99999a")
        s.note("open", 0x13)
        s.look()
        s.go_to(4)
        s.choose(4, 0x2A)
        s.choose(1, 0x2B)
        for k in ("right", "right", "down", "left", "down", "right", "up", "up", "up", "left"):
            s.key(k)
            s.passes(3)
        s.leave(0x2A)
        s.choose(5, 0x32)
        for k in ("right", "down", "left", "down", "left", "select"):
            s.key(k)
            s.passes(4)
        s.leave(0x2A)
        s.choose(6, 0x33)
        for k in ("left", "down", "right", "select", "up", "left"):
            s.key(k)
            s.passes(4)
        s.leave(0x2A)
        s.choose(4, 0x31)
        s.passes(8, (0.4, 0.5))
        s.passes(8, (0.4, 0.5))
        s.shot("credits")
        s.leave(0x2A)
        s.choose(3, 0x2E)
        s.key("down")
        s.passes(12)
        s.key("up")
        s.passes(2)
        s.key("select")
        s.until(0x30)
        s.passes(12)
        s.go_to(3)
        s.key("select")
        s.until(0x2C)
        for k in ("down", "down", "up"):
            s.key(k)
            s.passes(4)
        s.shot("mapping")
        s.leave(0x2E)
        s.key("select")
        s.until(0x30)
        s.go_to(1)
        s.key("right")
        s.passes(14)
        s.shot("device_pad")
        s.go_to(2)
        s.key("right")
        s.passes(4)
        s.key("left")
        s.passes(4)
        s.go_to(4)
        s.passes(12)
        s.key("select")
        s.until(0x2F)
        s.passes(12)
        s.shot("setup")
        for k in ("right", "down", "left", "down", "right", "down", "left", "down", "up"):
            s.key(k)
            s.passes(4)
        s.leave(0x30)
        s.go_to(1)
        s.key("left")
        s.passes(4)
        s.leave(0x2E)
        s.leave(0x2A)
        # something changed: the autosave
        s.leave(0x13)
        s.choose(3, 0x14)
        s.key("down")
        s.passes(12)
        s.leave(0x13)
        s.choose(5, 0x0C)
        used = [bool(s.ws(front.PROFILE + 0x1DC * i + 6)) for i in range(3)]
        for k in ("back", "down", "down", "up", "c"):
            s.key(k)
            s.passes(4)
        s.passes(12)
        s.shot("question" if s.box_open() else "driver")
        if s.box_open():
            s.key("left")
            s.passes(3)
            s.key("right")
            s.passes(3)
            s.key("select")
            s.passes(3)
        if False in used:
            s.go_to(used.index(False))
            s.key("select")
        else:
            # the instance keeps the driver of an earlier run: he is overwritten
            s.go_to(1 if g.profile != 1 else 2)
            s.key("c")
            s.passes(12)
            s.key("left")
            s.passes(2)
            s.key("select")
        s.until(9)
        s.passes(12)
        for c in "Li-ve 1":
            s.char(c)
            s.passes(3, (0.1, 0.3))
        s.char("\b")
        s.passes(1)
        s.shot("name")
        s.key("back")
        s.passes(2)
        s.key("select")
        s.until(0x0D)
        s.passes(14)
        s.shot("new_driver")
        for k in ("right", "down", "right", "down", "up", "right"):
            s.key(k)
            s.passes(4)
        s.key("select")
        s.until(0x13)
        s.passes(12)
        s.shot("main")
        s.go_to(7)
        s.key("select")
        s.passes(3)
        s.shot("exit_opens")
        s.passes(12)
        s.shot("exit")
        s.key("left")
        s.passes(2)
        s.shot("exit_ok")
        s.key("right")
        s.passes(1)
        s.key("select")
        s.passes(3)
        return s.out

    def walk_title(s):
        """START, opened again from the main menu by the exe's own variable for a forced module (0x5917d8)."""
        s.g.freeze()
        s.out.append(f"= live title | {s.size[0]} {s.size[1]}")
        s.profile_ops()
        # both were shown at the start of the game: the title for a time that its clocks still tell when it opens again
        s.note("open", 0x3E)
        shown = len(s.out)
        s.note("open", 0x13)
        for _ in range(6):
            s.note("pass", "3e99999a")
        s.g.w32(0x5917D8, 0x3E)
        s.g.w32(UISTATE, 2)
        s.until(0x3E)
        # in two halves, as a frame of more than half a second counts as a short one
        (time,) = struct.unpack("<f", s.g.rd(s.u(s.top() + 4) + 0xD0, 4))
        half = struct.pack(">f", time / 2).hex()
        s.out[shown:shown] = [f"> pass {half}"] * 2
        # the text goes up in a second, then down and up between other limits
        s.passes(12)
        s.passes(24, (0.1, 0.15))
        s.shot("title")
        s.key("select")
        s.passes(1)
        return s.out

    def walk_calibration(s):
        """CALIBRATION of the pad that Wine reports; nobody touches it."""
        s.g.freeze()
        s.out.append(f"= live calibration | {s.size[0]} {s.size[1]}")
        s.profile_ops()
        s.note("open", 0x13)
        for _ in range(6):
            s.note("pass", "3e99999a")
        s.look()
        s.choose(4, 0x2A)
        s.choose(3, 0x2E)
        s.go_to(0)
        s.key("select")
        s.until(0x30)
        s.passes(12)
        s.go_to(1)
        s.key("right")
        s.passes(4)
        s.go_to(4)
        s.key("select")
        s.until(0x2F)
        s.passes(12)
        s.go_to(7)
        s.key("select")
        s.until(0x2D)
        opened = len(s.out) - 1 - s.out[::-1].index("> open 45")
        s.passes(20)
        s.out.insert(opened, "> raw " + " ".join(s.axes()))
        # the question, first with NO, then with YES
        for k in ("right", "left"):
            s.key("back")
            s.passes(8)
            s.passes(12)
            s.shot(f"calibration_{k}")
            s.key(k)
            s.passes(3)
            s.key("select")
            s.passes(1)
        s.until(0x2F)
        s.passes(8)
        return s.out

    def walk_file(s):
        """The FILE pages: saving by hand, loading, and loading a damaged file with its box."""
        g = s.g
        g.freeze()
        s.out.append(f"= live file | {s.size[0]} {s.size[1]}")
        s.profile_ops()
        # shown while the game started
        s.note("open", 0x0C)
        for _ in range(6):
            s.note("pass", "3e99999a")
        s.note("open", 0x13)
        for _ in range(6):
            s.note("pass", "3e99999a")
        s.look()
        save = f"{g.dir}/game/SAVEDATA/AUTOSAVE/autosave"
        good = None
        for module in (0x12, 0x11, 0x11):
            if module == 0x12:
                # as the player does: SINGLE PLAYER, SAVE GAME
                s.choose(2, 0x3D)
                s.go_to(5)
                s.key("select")
            else:
                g.w32(0x5917D8, module)
                g.w32(UISTATE, 2)
            if module == 0x11 and good is None:
                good = b""
            elif module == 0x11:
                good = open(save, "rb").read()
                with open(save, "r+b") as f:
                    f.seek(24)
                    f.write(b"\1\2\3\4")
            for _ in range(30):
                if s.passes(1, (1 / 30,)) and g.module == module:
                    break
            else:
                raise RuntimeError(f"file page {module:x}: {g.where()}")
            s.shot(f"file_{module:x}{'_bad' if good else ''}_first")
            if good:
                s.passes(4)
                s.shot("file_box_opens")
                s.passes(10)
                s.shot("file_box")
                for k in ("back", "left", "select"):
                    s.key(k)
                    s.passes(2)
            for _ in range(20):
                if s.u(UISTATE) == 4 and g.module not in FILE_PAGES:
                    break
                s.passes(1, (1 / 30,))
            s.passes(4)
        with open(save, "wb") as f:
            f.write(good)
        return s.out

    def axes(s):
        """The readings of the pad at rest, from the texts of the page: the lower ends of the six axes."""
        objects = s.below(s.top())
        name = [s.ws(s.u(s.u(o + 4) + 0xB8)) or "" for o in objects]
        out = []
        for i in range(1, 7):
            n = name.index(f"AXIS{i}MINVAL")
            texts = [re.search(rf"^~ #{n} .*text='(-?\d+)'", line) for line in s.out]
            out.append([t[1] for t in texts if t][-1])
        return out

    def walk_race(s, humans):
        """OPTIONS, AUDIO and DISPLAY from the pause menu, on a game that has not shown them yet."""
        g = s.g
        s.out.append(f"= live race {humans} | {s.size[0]} {s.size[1]}")
        s.profile_ops()
        s.note("race", 1, humans)
        two = dict(p2="COBRA", flow=3) if humans > 1 else {}
        g.race("JAPBF", car="COBRA", mode="RACING", laps=2, ai=1, **two)
        g.wait_go(timeout=400)
        g.call(0x49EF00, eax=g.scratch(0) + 0x60)
        # the pages in between are not written
        notes, s.out = s.out, []
        for _ in range(60):
            s.passes(1, (1 / 30,))
            if g.module == 0x35 and s.u(UISTATE) == 4:
                break
        else:
            raise RuntimeError(f"no pause menu: {g.where()}")
        s.passes(12)
        s.go_to(4)
        s.key("select")
        s.until(0x2A)
        last = max(i for i, line in enumerate(s.out) if line == "> open 42")
        s.out = notes + s.out[last:]
        s.passes(14)
        for k in ("down", "up", "down"):
            s.key(k)
            s.passes(3)
        s.choose(1, 0x2B)
        for k in ("right", "down", "down", "left", "down", "right", "up"):
            s.key(k)
            s.passes(3)
        s.leave(0x2A)
        if humans == 1:
            s.choose(5, 0x32)
            for k in ("right", "up", "down", "left", "select"):
                s.key(k)
                s.passes(3)
            s.leave(0x2A)
        return s.out


RUNS = ["640x480", "1280x720", "race1", "race2", "title640x480", "title1280x720", "calibration640x480", "calibration1280x720", "file640x480", "file1280x720"]
KEEP = HERE + "/../../../artifacts/reference/work/ui-front"


def main(n, runs):
    for run in runs or RUNS:
        humans = int(run[4:]) if run.startswith("race") else 0
        size = "640x480" if humans else run.removeprefix("title").removeprefix("calibration").removeprefix("file")
        with Game(int(n), size=size) as g:
            g.screen("GAME_FLOW")
            g.every_step_draws()
            live = Live(g, tuple(map(int, size.split("x"))))
            try:
                if humans:
                    live.walk_race(humans)
                elif run.startswith("title"):
                    live.walk_title()
                elif run.startswith("calibration"):
                    live.walk_calibration()
                elif run.startswith("file"):
                    live.walk_file()
                else:
                    live.walk()
            finally:
                with open(f"{KEEP}/walk_{run}.txt", "w") as f:
                    f.write("\n".join(live.out))
            print(run, len(live.out), "lines", file=sys.stderr)
    text = "\n".join(open(f"{KEEP}/walk_{run}.txt").read() for run in RUNS)
    front.port.write("ui-front_live.bin", "\n".join(line for line in text.split("\n") if not line.startswith("> shot ")))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
