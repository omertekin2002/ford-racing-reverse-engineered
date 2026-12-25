#!/usr/bin/env python3
"""Test data of the race setup screens of the Rust port (rust/crates/fr3-ui/src/screens/setup): the original's code of CMODE, CAR, TRACK and ROPT runs in
the emulator from its init function on, with the plugin, and gets keys pass by pass. Written down after every pass: what it drew, sounds, speech, where it told
the gameflow to go, and every word of every object that changed. The 3D side is replaced: the pose of the car is written down in place of its picture.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-race-setup_port.py [OUT.bin [walks SEED COUNT | more SEED COUNT]]  |  times      default ui-race-setup_pages.bin; OUT with a leading / gets the text
itself, for `FR3_SETUP_TRACE=OUT cargo test -p fr3-ui setup`"""

import importlib.util
import json
import multiprocessing
import os
import random
import re
import struct
import sys
import traceback

from unicorn import UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EIP

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("ui_engine_port", H + "/ui-engine_port.py")
P = importlib.util.module_from_spec(sp)
sp.loader.exec_module(P)

GF, UISTATE = 0x5917B4, 0x591A80
CONSUME, CAR_KEYS, TRACK_KEYS = 0x4A3940, 0x4AB170, 0x4C5620
# screen: file, init, module
SCREENS = {
    "cmode": ("UI\\CMODE.UI", 0x4AD890, 3),
    "car": ("UI\\CAR.UI", 0x4A9630, 1),
    "track": ("UI\\TRACK.UI", 0x4C4140, 0x3F),
    "ropt": ("UI\\ROPT.UI", 0x4C27D0, 0x39),
}
PAGE_KEYS = {"pgup": 0xC9, "pgdn": 0xD1, "[": 0x1A, "]": 0x1B}
FOCUS = 0x5918E4
CARS, TRACKS, LIVERIES = 1, 0xB, 6
MODES = 5
PARTS = 3
CALLBACKS = {0x100 // 4, 0x108 // 4, 0x10C // 4, 0x110 // 4, 0x114 // 4}
RAW = False


class Pages(P.Frames):
    def __init__(s, size):
        super().__init__(size)
        e = s.e
        # COMOBJ.UI, the box and the templates as they are after the start; the init functions of the screens run in scenario()
        s.gf = s.u(GF)
        s.slot = s.u(0x8D9830)
        s.cars = s.nodes(0x51F690)
        s.tracks = s.nodes(0x523650)
        s.modes = s.nodes(0x521570)
        s.node = {a: i + 1 for list_ in (s.cars, s.tracks, s.modes) for i, a in enumerate(list_)}
        s.thumbs = {}
        table = s.u(0x8D9F00)
        for i, c in enumerate(s.cars):
            for k in range(e.r(c + 0x22, 1)[0]):
                p = s.u(table + i * 52 + 4 * k)
                name = e.r(c + 0x20 + 0x50 + 0x14 * k, 16).split(b"\0")[0].decode()
                if p:
                    s.thumbs[p] = "GRAPHICS\\GAME\\MATRIX\\" + name + ".PSD"
                    e.u.mem_write(p + 0x40, struct.pack("<I", 4))
        s.overlay = ""
        s.ignored = 0
        e.hook(0x477A90, lambda e: s.push(e.reg("eax")))
        e.hook(0x477AA0, lambda e: s.push(e.reg("eax")))
        e.hook(0x477B80, lambda e: s.pop(e.reg("eax")))
        e.hook(0x477930, lambda e: 0)
        e.hook(0x51D5D0, lambda e: s.log.append(f"speech {e.reg('eax')}"))
        e.hook(0x475D40, lambda e: s.log.append("speech stop"))
        e.hook(0x4A61C0, lambda e: s.value(e.reg("edx"), e.reg("ebx")))
        e.hook(0x4A6040, lambda e: s.end(e.reg("eax")))
        e.hook(0x47D810, lambda e: s.root)
        e.hook(0x40A580, lambda e: s.log.append("assertion"))
        e.hook(0x401AE0, lambda e: s.sprintf(e, False))
        # the plugin's C library wants a thread: swprintf and towlower
        e.hook(0x7978E230, s.sprintf)
        e.hook(0x79791FED, lambda e: ord(chr(s.u(e.reg("esp") + 4) & 0xFFFF).lower()))
        e.hook(0x421520, s.stretched, 24)
        for f in (0x43AC00, 0x4F7750, 0x4F77E0, 0x43E450, 0x4ABAD0, 0x516570, 0x516B50, 0x516B90, 0x516C10, 0x515C40, 0x516740, 0x429110, 0x51A830):
            e.hook(f, lambda e: 0)
        for f, pop in ((0x436070, 4), (0x436180, 12), (0x516C90, 16), (0x516D30, 8), (0x516D80, 8)):
            e.hook(f, lambda e: 0, pop)
        s.net = 0
        e.hook(0x4929B0, lambda e: int(s.net != 0))
        e.hook(0x431E80, lambda e: s.net)
        e.hook(0x429030, lambda e: 1)
        e.hook(0x438900, lambda e: 1)
        e.hook(0x438AB0, lambda e: s.loaded)
        s.loaded = 1
        s.object = e.alloc(0x200)
        s.box_of_car = e.alloc(0x40)
        e.hook(0x43D660, lambda e: 1 if not s.astr(e.reg("edx")).endswith("_SHADOW") else 0xFFFFFFFF)
        e.hook(0x4F77D0, lambda e: s.object)
        e.hook(0x43F240, lambda e: s.box_of_car)
        e.hook(0x43E360, lambda e: s.length())
        e.hook(0x4ABE10, s.livery)
        e.u.hook_add(UC_HOOK_CODE, s.pose, begin=0x4AB596, end=0x4AB597)
        # some records of the player, whose name is longer than its three letters
        e.u.mem_write(0x8D9960 + s.slot * 0x1DC + 0x46, "Freddy".encode("utf-16le") + b"\0\0")
        for i, t in enumerate(s.tracks):
            a = s.u(t + 0x20 + 0x50) + (1 + i % 7) * 0x64 + i % 5 * 0x14
            e.u.mem_write(a, b"\1")
            e.u.mem_write(a + 4, struct.pack("<iI", 100 + 7777 * i, s.u(s.cars[i] + 0x64) if i % 4 else 1648))
            e.u.mem_write(a + 12, ("FRE" if i % 3 else "ABC").encode("utf-16le") + b"\0\0")
        s.lengths = json.load(open(H + "/ui-race-setup_lengths.json"))
        s.quicken()

    def quicken(s):
        """Emu asks Python at every block of code and at every write; here only where something is replaced. Each scenario runs in a process of its own
        instead of taking its writes back."""
        e = s.e
        e.u.hook_del(e.blocks)
        e.u.hook_del(e.writes)
        e.dirty = None
        e.restore = lambda: None
        add = e.hook

        def at(a):
            e.u.hook_add(UC_HOOK_CODE, lambda u, ad, n, _: e._block(u, ad, n, _) if ad == a else None, begin=a, end=a + 1)

        def hook(a, fn, pop=0):
            if a not in e.hooks:
                at(a)
            add(a, fn, pop)

        for a in e.hooks:
            at(a)
        e.hook = hook

    def nodes(s, fn):
        out, p = [], s.u(s.e.call(fn).eax + 0x10)
        while p:
            out.append(p)
            p = s.u(p + 0x10)
        return out

    # ---- what the replaced functions write down
    def push(s, fn):
        if fn == CONSUME:
            s.ignored += 1
        elif fn in (CAR_KEYS, TRACK_KEYS):
            s.overlay = "car" if fn == CAR_KEYS else "track"

    def pop(s, fn):
        if fn == CONSUME and s.ignored:
            s.ignored -= 1
        elif fn in (CAR_KEYS, TRACK_KEYS):
            s.overlay = ""

    def value(s, kind, v):
        # nodes count from 1 here, numbers of the port from 0
        s.values[kind] = s.node[v] - (kind != 6) if v in s.node else struct.unpack("<i", struct.pack("<I", v))[0]

    def end(s, how):
        if how == 2:
            s.log += [f"value {k} {v}" for k, v in s.values.items()]
        s.log.append(f"module {how}")
        s.over = True

    def stretched(s, e):
        """0x421520 multiplies fractions with the window; the picture is drawn like all others."""
        a = struct.unpack("<4f", e.r(e.reg("esp") + 4, 16))
        t, c = s.u(e.reg("esp") + 20), s.u(e.reg("esp") + 24)
        p = [P.struct.pack("<f", 0)] * 4
        for i, v in enumerate(a):
            p[i] = s.truncated(v * s.size[i % 2])
        s.log.append(f"picture {s.texture(t)} {' '.join(p)} {c:08x} clip {s.hexes(0x73A470, 4)}")

    def sprintf(s, e, wide=True):
        """0x401b80, and 0x401ae0 for bytes, with %s and %d."""
        read = s.ws if wide else s.astr
        sp = e.reg("esp")
        to, size, form = struct.unpack("<3I", e.r(sp + 4, 12))
        args = iter(range(sp + 16, sp + 80, 4))

        def one(m):
            if m[0] == "%%":
                return "%"
            v = e.r(next(args), 4)
            if m[0][-1] == "s":
                return read(struct.unpack("<I", v)[0])
            return m[0] % struct.unpack("<i", v)[0]

        t = re.sub(r"%0?\d*[sd%]", one, read(form))
        assert "%" not in t and len(t) < size, t
        e.u.mem_write(to, t.encode("utf-16le") + b"\0\0" if wide else t.encode("latin1") + b"\0")
        return len(t)

    @staticmethod
    def truncated(v):
        b = struct.unpack("<I", struct.pack("<f", v))[0]
        if abs(struct.unpack("<f", struct.pack("<I", b))[0]) > abs(v):
            b -= 1
        return f"{b:08x}"

    def length(s):
        car = s.cars.index(s.u(0x591B14) - 0x20)
        z0, z1 = (struct.unpack("<f", bytes.fromhex(v)[::-1])[0] for v in s.lengths[car])
        s.e.u.mem_write(s.box_of_car + 0x10, struct.pack("<2f", z0, z1))
        return s.box_of_car

    def livery(s, e):
        s.shown = (s.astr(s.u(s.u(0x591B14) + 0x194) + 0x5C), e.reg("ebx"))

    def pose(s, uc, ad, n, _):
        if ad == 0x4AB596:
            angle, _, _, x, y, z = struct.unpack("<6I", s.e.r(s.e.reg("esp"), 24))
            s.log.append(f"model {s.shown[0]} {s.shown[1]} {angle:08x} {x:08x} {y:08x} {z:08x}")

    def words(s, o, num):
        """Those of `ui-engine_port.py`, read at once; nodes of the lists as numbers, callbacks of screens as 1."""
        kind, d = struct.unpack("<II", s.e.r(o, 8))
        n = P.SIZE[kind] // 4
        if kind not in s.templates:
            skip = {k // 4 for k in P.SKIP} | {P.TEXT.get(kind, 0x90) // 4} | ({0x1A4 // 4} if kind == 6 else set())
            pictures = {k // 4 for k in P.TEXTURE.get(kind, ())}
            links = {k // 4 for k in P.LINKS} if kind == 3 else set()
            s.templates[kind] = (struct.unpack(f"<{n}I", s.tpl(kind)), skip, pictures, links)
        template, skip, pictures, links = s.templates[kind]
        r = []
        for i, (x, y) in enumerate(zip(struct.unpack(f"<{n}I", s.e.r(d, 4 * n)), template, strict=True)):
            if i in links:
                if x:
                    r.append(f"{4 * i:x}=#{num.get(x, '?')}")
            elif i in pictures:
                if x:
                    r.append(f"{4 * i:x}=@{s.texture(x)}")
            elif x == y or i in skip:
                continue
            elif i == 0xB0 // 4 and x in s.node:
                r.append(f"b0={s.node[x]:x}")
            elif i in CALLBACKS and (0x4A7A00 <= x < 0x4B7700 or 0x4BBF80 <= x < 0x4D2000 or x > 0x70000000):
                r.append(f"{4 * i:x}=1")
            elif not (kind == 7 and i == 0x1A4 // 4 and x == 0):
                r.append(f"{4 * i:x}={x:x}")
        return r

    def changes(s, show):
        """The words of every object that are not what they were."""
        for o in s.objs:
            kind, d = struct.unpack("<II", s.e.r(o, 8))
            w = {}
            for k in s.words(o, s.num):
                at, _, v = k.partition("=")
                if not (at in ("fc", "104") or at == "1b4" and kind == 3 or at == "1a4" and kind == 6):
                    w[at] = v
            w["text"] = repr(s.ws(s.u(d + P.TEXT[kind])) if kind in P.TEXT else None)
            kids = []
            c = s.u(d + 0x98)
            while c:
                kids.append(str(s.num.get(c, "?")))
                c = s.u(s.u(c + 4) + 0x9C)
            w["kids"] = ",".join(kids)
            old = s.seen.get(s.num[o], {})
            if show and w != old:
                new = [f"{k}={v}" for k, v in w.items() if old.get(k) != v]
                gone = [k for k in old if k not in w]
                s.out.append(f"~ #{s.num[o]} " + " ".join(sorted(new) + sorted("-" + k for k in gone)))
            s.seen[s.num[o]] = w
        here = set(s.num.values())
        for k in [k for k in s.seen if k not in here]:
            del s.seen[k]

    def texture(s, p):
        if p not in s.names:
            s.names[p] = s.thumbs[p] if p in s.thumbs else P.Frames.texture(s, p)
        return s.names[p]

    # ---- numbering: rows of lists come and go
    def number(s):
        s.objs = [o for o in s.fixed]
        s.num = {o: i for i, o in enumerate(s.objs)}
        for o in s.fixed:
            if s.u(o) == 7:
                c, k = s.u(s.u(o + 4) + 0x98), 0
                while c:
                    s.num[c] = f"{s.num[o]}.{k}"
                    s.objs.append(c)
                    k += 1
                    c = s.u(s.u(c + 4) + 0x9C)
        if s.u(s.u(s.box[0] + 4) + 0x94) == s.root and s.u(s.u(s.box[0] + 4) + 0xA4) & 0x20:
            for k, o in enumerate(s.box):
                s.num[o] = f"box{k}"
                s.objs.append(o)

    # ---- scenarios
    def setup(s, state):
        """The state of the game around the screen; `state` is what the scenario's head line says."""
        gp = s.gf
        s.word(gp + 0xB90, state["flow"])
        s.word(gp + 0xB94, 3)
        s.word(gp + 0xB98, 3)
        s.word(gp + 0xBA4, 0)
        mode = s.modes[state["mode"] - 1]
        s.word(gp + 0xC2C, mode)
        s.word(gp + 0x48 + 0x30, state["mode"])
        s.word(gp + 0x48 + 0x20, 1 + (state["flow"] == 3))
        for p in range(2):
            c = state["cars"][p]
            s.word(gp + 0xC24 + 4 * p, s.cars[c - 1] if c else 0)
        for a in (0x591FE0, 0x591BB4, 0x591F68, 0x591B08, 0x591B0C, 0x591B30, 0x591FE8, 0x8DA928, 0x591FC8):
            s.word(a, 0)
        s.word(0x591FE8, 1)
        s.word(0x591B10, 0xFFFFFFFF)
        s.e.u.mem_write(0x591B04, b"\0\0\0\0")
        if state["track"]:
            s.word(0x591FE0, s.tracks[state["track"] - 1])
        profile = 0x8D9960 + s.slot * 0x1DC
        s.word(profile + 0x8C + 8, state["help"])
        s.word(profile + 0x8C + 16, state["help"])
        s.word(profile + 0x88, state["level"])
        e = s.e
        e.u.mem_write(profile + 5, bytes([state["catch"]]))
        s.word(0x8F9C34 + s.slot * 0xAC, s.cars[(state["cars"][0] or 1) - 1] + 0x20)
        s.net = state.get("net", 0)
        for kind, count in ((CARS, len(s.cars)), (LIVERIES, len(s.cars)), (TRACKS, len(s.tracks)), (MODES, 12)):
            for i in range(count):
                e.call(0x498870, eax=kind, edx=s.slot, ebx=i, ecx=1)
        for kind, lock in state["locks"].items():
            for i in lock:
                s.e.call(0x498870, eax=kind, edx=s.slot, ebx=i, ecx=0)
        for p in range(2):
            for i, c in enumerate(s.cars):
                s.e.call(0x4A2090, eax=p, edx=i, ebx=s.u(c + 0x20 + 0x60))
        # the plugin keeps the links of the slots from the first time on
        s.e.u.mem_write(0x79849988, b"\0" * 8)
        s.word(0x79825490, 0)
        s.word(0x79825488, 0)
        s.word(0x590804, 0)
        s.e.u.mem_write(0x8B3000, b"\0" * 256)
        s.word(0x5918E0, 1)
        s.word(0x8D9F30, 0)
        s.e.u.mem_write(0x5918D8, struct.pack("<I", 1))
        s.word(gp + 0xC9C, 0)

    def begin(s, title, screen, state):
        s.templates, s.names = {}, {}
        e = s.e
        e.restore()
        s.heap = e.heap
        s.setup(state)
        before = len(s.used())
        file, init, s.module = SCREENS[screen]
        if state.get("module"):
            s.module = state["module"]
        s.word(s.gf + 0xBA8, s.module)
        s.parse(file)
        new = s.used()
        s.root = new[: len(new) - before][::-1][0]
        s.word(0x590944, 0)
        s.log = []
        # as at the start of the program, before any flow type is chosen
        s.word(s.gf + 0xB90, 0)
        e.call(init)
        s.word(s.gf + 0xB90, state["flow"])
        new = s.used()
        s.fixed = new[: len(new) - before][::-1]
        s.over, s.overlay, s.ignored, s.shown = False, "", 0, (0, 0)
        head = f"{screen} {s.module} flow {state['flow']} mode {state['mode']} cars {state['cars'][0]},{state['cars'][1]} last {state['track']} help {state['help']} level {state['level']} catch {state['catch']} net {state.get('net', 0)}"
        locks = " ".join(f"{k}:{','.join(map(str, v))}" for k, v in state["locks"].items() if v)
        s.out.append(f"= {title} | {head} | {locks} | {s.size[0]} {s.size[1]}")
        s.seen = {}
        s.number()
        s.changes(True)
        s.mark()

    def shifted(s, line):
        """Corners of pictures are half a pixel up and left of the edges."""
        if not line.startswith("picture "):
            return line
        head, _, rest = line.partition(" clip ")
        f = head.split(" ")
        for i in range(len(f) - 5, len(f) - 1):
            f[i] = s.truncated(struct.unpack("<f", bytes.fromhex(f[i])[::-1])[0] - 0.5)
        return " ".join(f) + " clip " + rest

    def mark(s):
        s.modes_seen = (bool(s.ignored), s.overlay)

    def step(s, name, args, run):
        s.log = []
        was_over = s.over
        run()
        if s.over and not was_over:
            # 0x4a5ff0, which the gameflow calls next
            s.e.call(0x4A6060, eax=s.root)
        s.out.append(f"> {name} {args}".rstrip())
        if (bool(s.ignored), s.overlay) != s.modes_seen:
            keys = "" if s.module in (5, 0x1D) else s.overlay
            s.log.append(f"= input {'off' if s.ignored else 'on'} keys {keys or '-'}")
            s.mark()
        s.number()
        s.out += [s.shifted(x) for x in s.log]
        s.changes(True)

    def enter(s, how=0):
        """0x4a5f70; `how`: 1 when it was reached with ESC."""

        def run():
            was_over = s.over
            s.over, s.overlay, s.values = False, "", {}
            s.word(s.gf + 0xBA4, how)
            s.word(0x591A84, 0)
            s.ignored = 0
            s.word(s.gf + 0xC9C, 0)
            # the page before has been taken away
            if s.u(0x8CB970):
                if not was_over:
                    # a script opens it again before it has ended: 0x4a5ff0 comes first all the same
                    s.e.call(0x4A6060, eax=s.root)
                s.e.call(0x48B4A0, eax=0)
            s.word(0x5918CC, 0)
            s.e.call(0x48B280, eax=s.root)

        s.step("open", str(how), run)

    def press(s, key):
        e = s.e
        if s.over or s.ignored:
            return
        if key in ("left", "right", "up", "down"):
            e.call(dict(up=0x4A54E0, down=0x4A55A0, left=0x4A5660, right=0x4A5720)[key])
            return
        a = e.alloc(16)
        s.word(a + 4, 1)
        if key == "enter":
            e.call(0x4A53F0, eax=a)
        elif key == "back":
            fn = {"car": 0x4AB230, "track": 0x4C56A0}.get(s.overlay, 0x4A5450)
            if fn == 0x4AB230 and s.module in (5, 0x1D):
                fn = 0x4A5450
            e.call(fn, eax=a)
        elif key == "c" and s.overlay == "car":
            e.call(0x4AB260, eax=a)

    def frame(s, dt, keys=()):
        def run():
            e = s.e
            for k in keys:
                s.press(k)
            if s.u(s.gf + 0xC9C):
                # 0x49a92b
                s.word(s.gf + 0xC9C, 0)
                s.pop(CONSUME)
            if s.over:
                return
            for k, at in PAGE_KEYS.items():
                e.u.mem_write(0x8B3000 + at, b"\x80" if k in keys else b"\0")
            e.u.mem_write(0x590804, struct.pack("<f", ("wheelup" in keys) - ("wheeldown" in keys)))
            e.u.mem_write(0x5879F4, struct.pack("<f", dt))
            w, h = map(float, s.size)
            e.u.mem_write(0x73A470, struct.pack("<4f", 0, 0, w, h))
            e.call(0x48E690, stack=[e.f(0.0), e.f(0.0), e.f(w), e.f(h)])
            e.call(0x48B6F0)

        s.step("pass", f"{s.e.f(dt):08x} {' '.join(keys)}", run)

    def loading(s):
        """0x4b7400 with the first of its two phases. The parts of the bar are written down apart: they do not show."""
        e = s.e
        e.restore()
        s.heap = e.heap
        picture = e.alloc(0x60)
        s.word(0x591D2C, picture)
        s.word(0x591D24, e.alloc(0x60))
        s.word(0x591D28, e.alloc(0x60))
        s.word(0x591D38, 0)
        s.word(0x591D3C, 1)
        s.thumbs[picture] = "GRAPHICS\\LOADING\\LOAD.PSD"
        bars = []
        e.hook(0x423680, lambda e: (e.u.mem_write(e.reg("edx"), bytes(4)), e.u.mem_write(e.reg("ebx"), bytes(4)))[0])
        e.hook(0x421600, lambda e: bars.append(struct.unpack("<8I", e.r(e.reg("esp") + 4, 32))), 32)
        stub = e.alloc(16)
        e.u.mem_write(stub, b"\xd9\xee\xc2\x2c\x00")

        def text(uc, ad, n, _):
            if ad == 0x41F140:
                sp = e.reg("esp")
                x, y, _, _, _, _, _, scaled = struct.unpack("<2f6I", e.r(sp + 4, 32))
                assert not scaled
                # 0x41f1b8 cuts the place to whole pixels
                at = f"{s.truncated(int(x))} {s.truncated(int(y))}"
                s.log.append(
                    f"text {s.ws(e.reg('eax'))!r} {at} font {s.u(0x58C7E4)} {s.u(sp + 12)} {s.u(0x5B1490):08x} about {at} scale 3f800000 clip {s.hexes(0x73A470, 4)}"
                )
                uc.reg_write(UC_X86_REG_EIP, stub)

        hook = e.u.hook_add(UC_HOOK_CODE, text, begin=0x41F140, end=0x41F141)
        w, h = map(float, s.size)
        e.u.mem_write(0x73A470, struct.pack("<4f", 0, 0, w, h))
        s.names = {}
        s.out.append(f"= draws loading | loading 26 flow 2 mode 1 cars 0,0 last 0 help 0 level 1 catch 1 net 0 |  | {s.size[0]} {s.size[1]}")
        s.log = []
        s.out.append("> open 0")
        s.out.append("> pass 3c888889")
        e.call(0x4B7400)
        e.u.hook_del(hook)
        s.out += [s.shifted(x) for x in s.log]
        print("parts of the loading bar (x0 y0 x1 y1 test reference picture colour):", [[hex(v) for v in b] for b in bars[:2]], len(bars), file=sys.stderr)

    def play(s, title, screen, state, script):
        """script: numbers are passes, words are keys pressed together with `+`, `open`, `reopen`, `set:MODE,CAR,CAR` for what the gameflow notes between
        two visits. With `odd` in the state the passes have all sorts of lengths."""
        s.begin(title, screen, state)
        s.enter(state.get("how", 0))
        i = 0
        rng = random.Random(title)
        for w in script.split():
            if w.startswith("set:"):
                s.chosen(*map(int, w[4:].split(",")))
                continue
            if s.over and w not in ("open", "reopen"):
                continue
            if w in ("open", "reopen"):
                s.enter(int(w == "reopen"))
            elif w.isdigit():
                for _ in range(int(w)):
                    if s.over:
                        break
                    i += 1
                    s.frame(rng.choice([1 / 60, 1 / 60, 1 / 45, 1 / 120, 0.0, 0.05, 0.13]) if state.get("odd") else 1 / 60 if i % 5 else 1 / 45)
            else:
                s.frame(1 / 60, w.split("+"))
        s.e.heap = s.heap

    def chosen(s, mode, *cars):
        def run():
            s.word(s.gf + 0xC2C, s.modes[mode - 1])
            s.word(s.gf + 0x48 + 0x30, mode)
            for p, c in enumerate(cars):
                s.word(s.gf + 0xC24 + 4 * p, s.cars[c - 1] if c else 0)

        s.step("set", f"{mode} {cars[0]},{cars[1]}", run)


def state(flow=2, mode=1, cars=(0, 0), track=0, help_=1, locks=None, level=1, catch=1, **more):
    return dict(flow=flow, mode=mode, cars=cars, track=track, help=help_, locks=locks or {}, level=level, catch=catch, **more)


def header(s):
    """Records, names and settings of the profile: the same for all scenarios."""
    e = s.e
    out = [f"name {s.ws(0x8D9960 + s.slot * 0x1DC + 0x46)}"]
    for i, t in enumerate(s.tracks):
        rows = s.u(t + 0x20 + 0x50)
        for c in range(1, 8):
            for p in range(5):
                a = rows + c * 0x64 + p * 0x14
                used, _, _, _ = e.r(a, 4)
                time, car = struct.unpack("<iI", e.r(a + 4, 8))
                if used:
                    out.append(f"record {i} {c} {p} {time} {car} {s.ws(a + 12)}")
    return out


KEYS = ["left", "right", "up", "down", "enter", "back", "c", "pgup", "pgdn", "[", "]", "wheelup", "wheeldown"]


def walk(rng, n):
    """Keys at random, more of those that go on."""
    out = []
    for _ in range(n):
        k = rng.choices(KEYS, [8, 8, 8, 8, 4, 2, 3, 1, 1, 1, 1, 1, 1])[0]
        out.append(k)
        out.append(str(rng.choice([0, 0, 1, 2, 5, 14, 30])))
    return " ".join(w for w in out if w != "0")


def random_state(s, rng, screen):
    flow = rng.choice([2, 2, 3])
    locks = {}
    if rng.random() < 0.4:
        locks[CARS] = sorted(rng.sample(range(len(s.cars)), 60))
        locks[TRACKS] = sorted(rng.sample(range(len(s.tracks)), 50))
        locks[MODES] = sorted(rng.sample(range(1, 12), 4))
        if rng.random() < 0.5:
            locks[LIVERIES] = sorted(rng.sample(range(len(s.cars)), 70))
    cars = tuple(rng.randrange(1, len(s.cars) + 1) for _ in range(2))
    return state(flow, rng.randrange(1, 12), cars, rng.choice([0, rng.randrange(1, len(s.tracks) + 1)]), rng.randrange(2), locks, rng.randrange(1, 4), rng.randrange(2), how=rng.choice([0, 0, 0, 1]) if screen != "car" else 0)


def scenarios(s):
    big = s.size != (640, 480)
    yield "mode page", "cmode", state(), "30 right 3 right 14 left left left 10 up down 3 enter 40 reopen 5 left 10 back"
    if big:
        yield "class and car", "car", state(), "20 down 12 down 6 down 14 enter 60 right 12 down 14 enter 40"
        yield "locations", "track", state(cars=(20, 0)), "20 down 14 enter 60 right 12 enter 40"
        yield "options", "ropt", state(mode=1), "20 down 12 right 12 right 3 up 20 enter 10 enter 40"
        return
    yield "mode page, help", "cmode", state(help_=0), "30 enter 5 right 3 enter 40"
    yield "mode page, split screen", "cmode", state(flow=3, help_=0), "20 enter 20 " + "right 4 " * 12 + "enter 40"
    yield "mode page, locked", "cmode", state(locks={MODES: [1, 3, 5]}), "20 left 4 left 4 left 4 enter 4 left 4 enter 40"
    yield "classes", "car", state(), "20 " + "down 14 " * 8 + "up 14 up 14 enter 70 back 20"
    yield "refused class", "car", state(mode=5), "20 up 12 enter 10 down 14 enter 60"
    yield "car pages", "car", state(cars=(30, 0)), "20 enter 70 " + "right 6 " * 9 + "down 12 down 12 down 12 up 12 up 12 pgdn 10 ] 10 pgup 10 [ 10 wheelup 10 wheeldown 10 enter 40"
    yield "liveries", "car", state(cars=(60, 0)), "20 enter 60 " + "c 5 " * 14 + "right 40 c 20 c 30 back 10 enter 60 enter 50"
    yield "split screen", "car", state(flow=3), "20 enter 60 c 10 right 10 enter 30 c 10 right 10 c 10 enter 50 reopen 20 back 10"
    yield "split screen, back from player 2", "car", state(flow=3), "20 enter 60 enter 30 back 30 enter 60 enter 30 enter 50"
    yield "locked cars", "car", state(cars=(10, 0), locks={CARS: list(range(6, 24)), LIVERIES: [30, 31, 32]}), "20 enter 60 enter 4 c 4 right 5 right 5 right 30 enter 4 " + "right 9 " * 8
    yield "cup", "car", state(module=5), "60 right 20 c 20 back"
    yield "network", "car", state(module=0x1D, net=4), "60 right 20 c 20 back"
    # never without a visit before: the grid would be empty, and the original reads numbers as pointers then
    yield "cars opened with ESC", "car", state(cars=(75, 3)), "20 enter 60 enter 50 reopen 80 left 20 back 20 down 20 enter 60 enter 50"
    for c in range(len(s.classes)):
        yield f"class {c + 1}, all cars", "car", state(cars=(s.classes[c] + 1, 0)), "3 enter 50 " + "right 2 right 2 right 2 right 2 right 2 right 2 right 2 right 2 down 2 " * 2 + ("right 1 " * 8 + "down 1 ") * 2
    yield "tracks", "track", state(cars=(20, 0)), "20 " + "down 14 " * 7 + "enter 20 up 14 enter 60 " + "right 9 " * 12 + "left 9 left 300 enter 50"
    yield "off-road tracks", "track", state(cars=(100, 0)), "20 down 14 up 14 enter 60 " + "left 9 " * 8 + "260 back 20 up 20 enter 60 left 12 enter 50"
    yield "mode that needs a road", "track", state(mode=9, cars=(100, 0)), "20 enter 10 down 14 enter 60 back 30 up 14 enter 10"
    yield "locked tracks", "track", state(cars=(20, 0), locks={TRACKS: list(range(0, 111, 2))}), "20 enter 60 " + "right 9 enter 9 " * 3
    yield "tracks opened with ESC", "track", state(cars=(20, 0), track=50, how=1), "70 right 20 back 20 enter 60 enter 50"
    yield "record tables", "track", state(cars=(20, 0), track=3), "10 enter 40 " + "400 " * 5
    for m in range(1, 12):
        for flow in (2, 3):
            yield f"options {m} {flow}", "ropt", state(flow=flow, mode=m), "14 " + "down 4 right 4 right 4 left 4 left 3 left 3 " * 6 + "down 3 enter 3 enter 40"
    yield "options, limits", "ropt", state(flow=3), "14 down 8 " + "right 1 " * 100 + "down 8 " + "left 1 " * 8 + "right 1 " * 8 + "up 8 " + "left 1 " * 100 + "up 6 open 10 down 5 enter 5 enter 40"


def edges(s):
    """What the scenarios and the walks do not reach: nothing or nearly nothing unlocked, a page without the column that had the focus, no session."""
    modern = next(c for c in s.classes if s.u(s.cars[c] + 0x174) == 2)
    model_t = next(i for i, c in enumerate(s.cars) if s.astr(c + 0x23) == "MODEL_T")
    yield "no mode", "cmode", state(locks={MODES: list(range(1, 12))}), "20 enter 5 left 14 enter 5 right 3 right 14 enter 20"
    yield "a locked mode", "cmode", state(flow=3, locks={MODES: [1, 2, 4]}), "20 right 14 enter 5 left 4 left 4 enter 5 left 4 enter 40"
    yield "no car", "car", state(locks={CARS: list(range(len(s.cars)))}), "20 down 14 enter 70 enter 5 c 5 right 14 enter 5 pgdn 20 enter 5 back 20 enter 60"
    yield "a short page", "car", state(cars=(modern + 1, 0)), "20 enter 60 left 5 left 5 pgdn 30 right 5 down 20 left 30 pgup 20 left 5 down 5 wheeldown 30 enter 60"
    yield "a cup with one car", "car", state(module=5, cars=(model_t + 1, 0), locks={CARS: list(range(len(s.cars)))}), "60 c 20 right 20 enter 5 left 20 enter 60"
    yield "no session", "car", state(module=0x1D, cars=(20, 0)), "30"
    yield "no track", "track", state(cars=(20, 0), track=3, locks={TRACKS: list(range(len(s.tracks)))}), "20 enter 60 enter 5 left 14 enter 5 right 300 back 20 enter 50"


SIZES = [(800, 600), (1024, 768), (1280, 1024), (1366, 768), (1920, 1080), (2560, 1080), (1680, 1050), (3840, 2160)]


def long_walk(s, rng, name):
    """Visit after visit, with other choices of the gameflow in between, two keys at once, a cup, a network game."""
    screen = rng.choice(["cmode", "car", "car", "car", "track", "track", "track", "ropt", "ropt"])
    st = random_state(s, rng, screen)
    if screen == "car" and rng.random() < 0.3:
        st["module"] = rng.choice([5, 0x1D])
        st["flow"] = 2
        if st["module"] == 0x1D:
            st["net"] = rng.randrange(0, 8)
    if screen == "car" and rng.random() < 0.2:
        st["cars"] = (0, 0)
    st["odd"] = rng.random() < 0.5

    def keys(n):
        out = []
        for _ in range(n):
            k = rng.choices(KEYS, [8, 8, 8, 8, 5, 2, 4, 1.5, 1.5, 0.5, 0.5, 1, 1])[0]
            if rng.random() < 0.12:
                k += "+" + rng.choice(KEYS)
            out += [k, str(rng.choice([0, 0, 1, 2, 5, 14, 30, 45]))]
        return " ".join(w for w in out if w != "0")

    script = f"{rng.choice([1, 5, 20])} {keys(30)}"
    for _ in range(3):
        script += " enter" if screen == "cmode" else f" set:{rng.randrange(1, 12)},{rng.randrange(1, 149)},{rng.randrange(1, 149)}"
        script += f" {rng.choice(['open', 'open', 'open' if st.get('module') else 'reopen'])} {rng.choice([2, 20, 60])} {keys(18)}"
    return name, screen, st, script


def prepare(s):
    s.classes = []
    seen = set()
    for i, c in enumerate(s.cars):
        k = s.u(c + 0x174)
        if k not in seen:
            seen.add(k)
            s.classes.append(i)


GROUPS = (("sound ", "speech "), ("value ",), ("module ",), ("= input",), ("fill ", "picture ", "text ", "model "), ("~ ",))


def compact(text):
    """In place of what happened in a pass its hash (FNV-1a, 64 bits), of the lines by kind; those of the objects in alphabetical order."""
    out, lines, head = [], [], None

    def close():
        if head is not None:
            order = [[x for x in lines if x.startswith(g)] for g in GROUPS]
            order[-1].sort()
            h = 0xCBF29CE484222325
            for b in "\n".join(sum(order, [])).encode():
                h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
            out.append(f"{head} | {h:016x}")

    for x in text:
        if x.startswith("> ") or x.startswith("= ") and " | " in x:
            close()
            head, lines = x, []
            if x.startswith("= "):
                head = "> load"
                out.append(x)
        elif head is None:
            out.append(x)
        else:
            lines.append(x)
    close()
    return out


def apart(s, play, name):
    """Lines of a scenario, played by a copy of this process. With FR3_PROBE_CACHE, a folder, a run that was broken off goes on where it was."""
    cache = os.environ.get("FR3_PROBE_CACHE")
    cache = cache and f"{cache}/{s.size[0]}_{re.sub('[^a-z0-9]+', '_', name)}_{RAW}"
    if cache and os.path.exists(cache):
        with open(cache) as f:
            return f.read().split("\n")
    end, start = os.pipe()
    if os.fork() == 0:
        try:
            s.out = []
            play()
            with os.fdopen(start, "w") as f:
                f.write("\n".join(s.out if RAW else compact(s.out)))
            print(s.size, name, len(s.out), file=sys.stderr, flush=True)
            os._exit(0)
        except BaseException:
            traceback.print_exc()
            os._exit(1)
    os.close(start)
    with os.fdopen(end) as f:
        lines = f.read().split("\n")
    if os.wait()[1]:
        raise RuntimeError(name)
    if cache:
        with open(cache, "w") as f:
            f.write("\n".join(lines))
    return lines


def run(job):
    """Every third scenario of a size."""
    size, what, seed, count, part = job
    s = Pages(size)
    prepare(s)
    out = [header(s)] if part == 0 else []
    rng = random.Random(f"{seed} {size[0]}" if what == "more" else seed * 2 + (size[0] == 1280))
    if what == "walks":
        jobs = []
        for i in range(count):
            screen = rng.choice(["cmode", "car", "car", "track", "track", "ropt"])
            script = f"{rng.choice([1, 5, 20])} {walk(rng, 40)} open 5 {walk(rng, 10)} reopen 60 {walk(rng, 10)}"
            if screen == "cmode":
                # nothing opens over the help box: Enter takes it away
                script = script.replace(" open", " enter open").replace(" reopen", " enter reopen")
            jobs.append((f"walk {seed}.{i}", screen, random_state(s, rng, screen), script))
    elif what == "more":
        jobs = [long_walk(s, rng, f"long walk {seed}.{i}") for i in range(count)]
        if size == (640, 480):
            jobs = list(edges(s))
    else:
        jobs = [j for j in scenarios(s) if what in ("pages", j[0])]
    if what == "pages" and part == 0:
        out.append((-1, apart(s, s.loading, "loading")))
    for i, j in enumerate(jobs):
        if i % PARTS == part:
            out.append((i, apart(s, lambda j=j: s.play(*j), j[0])))
    return out


def times():
    """0x4f7a10: seconds, as f32 bits, and the text of the record table."""
    s = Pages((640, 480))
    e, rng = s.e, random.Random(3)
    text = e.alloc(64)
    values = [0.0, 0.001, 0.009, 0.01, 59.99, 59.999, 60.0, 3599.99, 3600.0, 35999.0, 36000.0, 99999.0]
    values += [rng.randrange(1, 400000) * 0.001 for _ in range(150)] + [rng.uniform(3000, 40000) for _ in range(40)]
    out = []
    for v in values:
        e.call(0x4F7A10, stack=[e.f(v), text])
        out.append(f"{e.f(v):08x} {s.ws(text)}")
    with open(P.DATA + "/ui-race-setup_times.txt", "w") as f:
        f.write("\n".join(out) + "\n")


def main(out="ui-race-setup_pages.bin", what="pages", seed="1", count="0", *_):
    global RAW
    RAW = out.startswith("/")
    text = []
    with multiprocessing.get_context("fork").Pool(PARTS) as pool:
        sizes = [(640, 480), *random.Random(int(seed)).sample(SIZES, 3)] if what == "more" else [(640, 480), (1280, 720)]
        for size in sizes:
            parts = pool.map(run, [(size, what, int(seed), int(count), part) for part in range(PARTS)], 1)
            head = parts[0].pop(0)
            if not text:
                text += head
            for _, lines in sorted(sum(parts, [])):
                text += lines
    if RAW:
        with open(out, "w") as f:
            f.write("\n".join(text))
    else:
        P.write(out, "\n".join(text))


if __name__ == "__main__":
    times() if sys.argv[1:] == ["times"] else main(*sys.argv[1:])
