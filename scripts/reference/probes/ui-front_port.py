#!/usr/bin/env python3
"""Test data of the front-end pages of `fr3-ui` (rust/crates/fr3-ui/src/screens/front): the original's own page code runs under emu.py on
artifacts/reference/snap_race0, with its gameflow's interpretation of the values and the plugin's name box. Replaced are memory allocation, files, sound,
drawing calls and the device driver, as in `ui-engine_port.py`, whose format this is. Each step is written with everything it did: sounds, speech, end
of the page with its values, the profile, every primitive, every changed word of every object of the page.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-front_port.py [--out FILE] pages [TITLE] | random [SEED COUNT]
pages:  every page with every key, at 640x480 and 1280x720 (with --out also 1024x768), into rust/crates/fr3-ui/tests/data/ui-front_pages.bin
random: walks through all pages with random keys, profiles and devices, into ui-front_random.bin (--out: as text, for longer runs)"""

import importlib.util
import os
import random
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("port", HERE + "/ui-engine_port.py")
port = importlib.util.module_from_spec(spec)
spec.loader.exec_module(port)

# init function of each module's screen
INIT = {
    0x3E: 0x4C35F0,
    0x0C: 0x4B2BB0,
    0x09: 0x4B67E0,
    0x0D: 0x4B46E0,
    0x33: 0x4B46E0,
    0x13: 0x4B42D0,
    0x14: 0x4B8A70,
    0x2A: 0x4BBF80,
    0x2B: 0x4A7AC0,
    0x31: 0x4AFC60,
    0x32: 0x4B19C0,
    0x2E: 0x4BD3C0,
    0x30: 0x4B08E0,
    0x2C: 0x4C9B20,
    0x2F: 0x4C7EB0,
    0x2D: 0x4A8BD0,
}
# 0x49b7dd, only of this group
NO_BACK = (0x3E, 0x0C, 0x09)
KEYS = {
    "up": 0x4A54C0,
    "down": 0x4A5580,
    "left": 0x4A5640,
    "right": 0x4A5700,
    "select": 0x4A53F0,
    "back": 0x4A5450,
}
ARROWS = {"up": 0xC8, "down": 0xD0, "left": 0xCB, "right": 0xCD}
SLOTS, STRIDE = 0x8B3210, 0x354
PROFILE = 0x8D9960
# fields of a profile that the pages show or change: offset and number of words
FIELDS = (
    (0x000, 1),
    (0x088, 1),
    (0x0E0, 1),
    (0x0E8, 1),
    (0x0F4, 1),
    (0x100, 7),
    (0x168, 16),
    (0x1AC, 12),
)


class Pages(port.Frames):
    def __init__(s, size):
        s.templates = {}
        super().__init__(size)
        e = s.e
        s.templates = {}
        for a in (0x47D810, 0x4A6040, 0x477A90):
            del e.hooks[a]
        s.gf = s.u(0x5917B4)
        s.racing = s.dirty = s.player = 0
        s.humans = 1
        s.context, s.waits = [], False
        # contexts of the input: only which one is on top counts here
        e.hook(0x477A90, lambda e: s.context.append(e.reg("eax")))
        e.hook(0x477AA0, lambda e: None)
        e.hook(0x477AB0, lambda e: s.context.clear())
        e.hook(0x477C80, lambda e: s.context.clear())
        e.hook(0x477B80, lambda e: s.context.remove(e.reg("eax")) if e.reg("eax") in s.context else None)
        e.hook(0x478440, lambda e: None)
        e.hook(0x478480, lambda e: None)
        e.hook(0x49C960, lambda e: s.racing)
        e.hook(0x49C660, lambda e: 3 if s.racing else 4)
        e.hook(0x49C9A0, lambda e: s.player)
        e.hook(0x49C9B0, lambda e: s.set("player", e.reg("eax")))
        e.hook(0x49C5C0, lambda e: s.humans)
        e.hook(0x49CA30, lambda e: s.set("dirty", 1))
        e.hook(0x49C190, lambda e: None)
        e.hook(0x4214E0, s.quad, 24)
        e.hook(0x49A7D0, lambda e: s.log.append("quit"))
        for a in (0x52D8B0, 0x52D8C0, 0x4AC010, 0x47AB00):
            e.hook(a, lambda e: None)
        e.hook(0x47AA70, lambda e: s.set("waits", True), 4)
        e.hook(0x51D5D0, lambda e: s.log.append(f"speech {e.reg('eax')}"))
        e.hook(0x51DBB0, lambda e: s.log.append(f"speech {0x56}"))
        e.hook(0x51CF40, lambda e: s.log.append(f"effects {s.u(e.reg('esp') + 4):08x}"), 4)
        e.hook(0x51CF90, lambda e: s.log.append(f"menu music {s.u(e.reg('esp') + 4):08x}"), 4)
        e.hook(0x51CFE0, lambda e: s.log.append("volumes"))
        e.hook(0x401AE0, lambda e: 0)
        e.hook(0x401B80, s.format)
        e.hook(0x53A690, s.compare)
        # lstrlenA as the plugin imports it, in this snapshot
        e.hook(s.u(0x797AE098), lambda e: len(s.astr(s.u(e.reg("esp") + 4))), 4)
        # the pad is a device of our own: GetDeviceInfo, GetDeviceState
        s.raw = [32767] * 6
        s.axes = True
        s.vtable = e.alloc(0x100)
        for at, fn, pop in ((0x3C, s.device_info, 8), (0x24, s.device_state, 12)):
            f = e.alloc(16)
            e.u.mem_write(f, b"\xc3" * 16)
            e.hook(f, fn, pop)
            s.word(s.vtable + at, f)
        e.hook(0x4797F0, lambda e: None)
        e.hook(0x479890, lambda e: None)
        e.hook(0x479A50, lambda e: None, 4)
        # P:a1d0: width of the ring at the end of the name page's bar, which the plugin keeps for the size of the window
        e.w(s.u(0x4B69A6), struct.pack("<f", size[0] * 27.0 / 640.0))
        # no page was made yet: none is found by its name
        for a in (0x590844, 0x591A84, 0x8D9F30, 0x5918CC):
            s.word(a, 0)
        for a, v in ((0x591F70, 1), (0x591AB8, -1), (0x591C50, -1), (0x591C24, 0), (0x591E80, -1), (0x591E84, -1), (0x5918DC, 2)):
            s.word(a, v)
        e.u.mem_write(0x5918EC, bytes(0x20))
        e.u.mem_write(0x8CBA70, bytes(0x400))
        s.changed_slots()
        e.save()
        s.start = e.heap

    def word(s, a, v):
        """Unlike the one of ui-engine_port.py it is taken back at the next scenario."""
        s.e.w(a, struct.pack("<I", v & 0xFFFFFFFF))

    def set(s, k, v):
        setattr(s, k, v)

    def compare(s, e):
        """memcmp. Like the next one: the C library's segment registers do not work under unicorn."""
        a, b = (e.r(e.reg(x), e.reg("ebx")) for x in ("eax", "edx"))
        return (a > b) - (a < b)

    def format(s, e):
        """swprintf with %d and %s."""
        sp = e.reg("esp")
        to, size, form = struct.unpack("<3I", e.r(sp + 4, 12))
        args = [s.u(sp + 16 + 4 * i) for i in range(4)]
        t, i = "", 0
        form = iter(s.ws(form))
        for c in form:
            if c == "%":
                k, v = next(form), args[i]
                i += 1
                t += s.ws(v) if k == "s" else str(struct.unpack("<i", struct.pack("<I", v))[0])
                assert k in "sd", k
            else:
                t += c
        t = t[: size - 1]
        e.w(to, t.encode("utf-16le") + b"\0\0")
        return len(t)

    def device_info(s, e):
        o, p = s.u(e.reg("esp") + 4), s.u(e.reg("esp") + 8)
        kind = s.u(o + 4)
        e.w(p + 0x24, struct.pack("<I", kind))
        return 0

    def device_state(s, e):
        p = s.u(e.reg("esp") + 12)
        e.w(p, struct.pack("<6i", *s.raw))
        return 0

    def changed_slots(s):
        """Three empty drivers, no device but what a scenario gives."""
        for i in range(3):
            s.e.call(0x4A0A70, eax=i, max_insn=2_000_000_000)
            s.e.w(PROFILE + i * 0x1DC + 6, bytes(0x80))
        s.word(0x8D9830, -1)
        s.e.w(SLOTS, bytes(STRIDE * 8))
        s.word(0x8B67D4, 0)
        s.word(0x594BA4, 0)

    # ---- the page and its objects
    def tpl(s, t):
        if t not in s.templates:
            s.templates[t] = super().tpl(t)
        return s.templates[t]

    def ws(s, a):
        if not a:
            return None
        t = b""
        while True:
            b = s.e.r(a, 64)
            for i in range(0, 64, 2):
                if b[i : i + 2] == b"\0\0":
                    return (t + b[:i]).decode("utf-16le")
            t += b
            a += 64

    def top(s):
        return s.u(0x8CB970)

    def below(s, o):
        out = [o]
        c = s.u(s.u(o + 4) + 0x98)
        while c:
            out += s.below(c)
            c = s.u(s.u(c + 4) + 0x9C)
        return out

    def words(s, o, num):
        """The page's own callbacks count as `Callback::Screen`; the draw callback of the SCREEN is `Event::Frame`."""
        r = []
        for w in super().words(o, num):
            at, _, v = w.partition("=")
            if at == "100" and s.u(o) == 6:
                continue
            if at in ("100", "108", "10c", "110", "114"):
                x = int(v, 16)
                if 0x4A7A00 <= x < 0x4B7700 or 0x4B8A00 <= x < 0x4D2000:
                    w = f"{at}=1"
            r.append(w)
        return r

    def look(s):
        s.objs = s.below(s.top()) if s.top() else []
        s.num = {o: i for i, o in enumerate(s.objs)}
        s.changes(True)

    def profile(s):
        cur = struct.unpack("<i", s.e.r(0x8D9830, 4))[0]
        out = [f"profile {cur} changed {s.dirty} player {s.player}"]
        for i in range(3):
            a = PROFILE + i * 0x1DC
            name = s.ws(a + 6)
            if name or i == cur:
                out.append(f"slot {i} {name!r} {s.ws(a + 0x46)!r} " + " ".join(s.hexes(a + at, n) for at, n in FIELDS))
        return out

    # ---- steps
    def op(s, *a):
        """One step: what it does and what came of it."""
        if s.skip:
            return
        s.log = []
        before = s.profile()
        name, args = a[0], a[1:]
        try:
            getattr(s, "do_" + name)(*args)
        except RuntimeError as x:
            raise RuntimeError(f"{s.title}: {' '.join(map(str, a))}, focus {s.u(0x5918E4):x}: {x}") from None
        s.out.append("> " + " ".join(map(str, a)))
        s.out += s.log
        state = s.u(0x591A80)
        if state in (1, 2) and not s.ended:
            s.ended = True
            s.out.append("ended " + ("back" if state == 1 else "done " + s.values()))
            if state == 2:
                s.e.call(0x49CBB0, eax=s.module, max_insn=2_000_000_000)
            # 0x4a5ff0, which the gameflow calls in the same pass; it leaves the handlers alone here
            s.e.call(0x4A6060, eax=s.top())
            s.word(0x8D9F30, 0)
        after = s.profile()
        if after != before:
            s.out += after
        if name == "open":
            s.seen = {}
        if name not in ("poke", "name", "current", "race", "device", "raw", "player"):
            s.look()

    def values(s):
        out = []
        for i in range(s.u(s.gf + 0x94)):
            a = s.gf + 0x98 + 0x50 * i
            kind, sort = s.u(a), s.u(a + 4)
            v = {1: f"r{s.u(a + 0x48):08x}", 2: f"i{struct.unpack('<i', s.e.r(a + 0x4C, 4))[0]}", 3: f"t{s.astr(a + 8)}"}[sort]
            out.append(f"{kind}={v}")
        return "|".join(out)

    def do_open(s, module):
        s.module = module
        page = INIT[module]
        if page not in s.made:
            s.made.add(page)
            s.e.call(page, max_insn=2_000_000_000)
        s.word(0x5918D8, module not in NO_BACK)
        s.word(0x591A80, 3)
        s.word(s.gf + 0x90, module)
        s.word(0x5918E0, 1)
        s.ended = False
        s.waits = False
        s.e.call(0x4A5F70, eax=module, edx=s.gf + 0x90, max_insn=2_000_000_000)

    def takes(s, fn):
        return bool(s.context) and s.context[-1] == fn

    def do_key(s, key, phase, dt):
        """phase 1 press, 3 held. Pages that are ending take nothing (0x4a3940)."""
        s.e.w(0x5879F4, struct.pack("<I", int(dt, 16)))
        if s.takes(0x4A3940) or s.ended or s.waits:
            return
        ev = s.scratch
        s.e.w(ev, struct.pack("<7I", 0, phase, 0, 0, ARROWS.get(key, 0), 0x3F800000, 0))
        if s.takes(0x4C3650):
            if key == "select" and phase == 1:
                s.e.call(0x4C3780, eax=ev)
        elif s.takes(0x49FFE0):
            if key in ARROWS and phase == 1:
                s.e.call(0x4A0100, eax=ev, max_insn=2_000_000_000)
            elif key == "c" and phase == 2:
                s.e.call(0x49FF80, eax=ev)
        elif key == "c":
            if phase == 1 and s.module == 0x0C:
                s.e.call(0x4B2E30, eax=ev)
            elif phase == 1:
                s.e.call(0x49FF10, eax=ev)
        elif phase == 1 or key in ARROWS:
            s.e.call(KEYS[key], eax=ev, max_insn=2_000_000_000)

    def do_char(s, code):
        if s.module == 9 and not s.ended:
            s.e.call(0x4B6E50, eax=0, edx=0, ebx=code)

    def do_control(s, device, control, key, value):
        """A caught control for BUTTON MAPPING."""
        if not s.waits:
            return
        s.waits = False
        s.e.w(s.scratch, struct.pack("<5If", s.player, int(not (device == 2 and control < 8)), device, control, key, value))
        s.e.call(0x4C9DA0, eax=s.scratch, max_insn=2_000_000_000)
        if device == 2 and control < 8:
            # the first reading of an axis is only noted
            s.e.w(s.scratch + 20, struct.pack("<f", 1.0 - value))
            s.e.call(0x4C9DA0, eax=s.scratch, max_insn=2_000_000_000)

    def do_pass(s, dt):
        s.e.w(0x5879F4, struct.pack("<I", int(dt, 16)))
        w, h = map(float, s.size)
        f = s.e.f
        s.e.w(0x73A470, struct.pack("<4f", 0, 0, w, h))
        s.e.call(0x48E690, stack=[f(0.0), f(0.0), f(w), f(h)])
        s.e.call(0x48B6F0, max_insn=2_000_000_000)

    def do_poke(s, slot, at, *v):
        for i, x in enumerate(v):
            s.word(PROFILE + slot * 0x1DC + int(at, 16) + 4 * i, int(x, 16))

    def do_name(s, slot, name):
        a = PROFILE + slot * 0x1DC
        for at in (6, 0x46):
            s.e.w(a + at, name.encode("utf-16le") + b"\0\0")

    def do_current(s, slot):
        s.word(0x8D9830, slot)

    def do_race(s, racing, humans):
        s.racing, s.humans = racing, humans

    def do_player(s, player):
        s.player = player

    def do_device(s, guid, product, wheel, ff, name):
        """One more device of the list. It also takes the place of the player with the same number."""
        n = s.u(0x594BA4)
        lst = s.lst
        guid, product = bytes.fromhex(guid), bytes.fromhex(product)
        s.e.w(lst + 0x50 * n, guid + name.encode("latin1").ljust(0x40, b"\0"))
        s.word(0x594BA0, lst)
        s.word(0x594BA4, n + 1)
        o = s.e.alloc(16)
        s.e.w(o, struct.pack("<2I", s.vtable, 0x16 if wheel else 0x15))
        a = SLOTS + STRIDE * n
        s.word(a, o)
        s.e.w(a + 0x214, guid + product)
        s.word(a + 0x34C, ff)
        s.word(0x8B67D4, n + 1)

    def do_raw(s, *v):
        s.raw = list(v)

    # ---- scenarios
    def begin(s, title):
        s.skip = not re.search(s.only, title)
        if s.skip:
            return
        e = s.e
        e.restore()
        e.heap = s.start
        s.title = title
        s.scratch, s.lst = e.alloc(64), e.alloc(0x50 * 8)
        s.word(s.gf + 0x94, 0)
        s.made, s.seen = set(), {}
        s.context, s.waits, s.ended = [], False, False
        s.racing = s.dirty = s.player = 0
        s.humans, s.module = 1, 0
        s.raw = [32767] * 6
        s.out.append(f"= {title} | {s.size[0]} {s.size[1]}")

    def passes(s, n, dt=1 / 60):
        for _ in range(n):
            s.op("pass", f"{s.e.f(dt):08x}")

    def press(s, *keys, after=2, dt=1 / 60):
        for k in keys:
            s.op("key", k, 1, f"{s.e.f(dt):08x}")
            s.passes(after, dt)

    def close(s):
        if not s.skip and s.box_open():
            s.passes(12)
            s.press("select", after=1)

    def go_to(s, item):
        s.close()
        for _ in range(8):
            if s.skip or s.u(s.u(s.u(0x5918E4) + 4) + 0xB0) == item:
                return
            s.press("down", after=1)
        raise AssertionError(f"{s.title}: row {item}")

    def driver(s, slot=0, name="Tester"):
        s.op("name", slot, name)
        s.op("current", slot)

    def until_end(s, n=60, dt=1 / 30):
        while not s.skip and not s.ended and n:
            s.passes(1, dt)
            n -= 1
        assert s.skip or s.ended, s.title


PAD = ("11" * 16, "22" * 16, 0, 1, "XInput Controller 1")
STICK = ("33" * 16, "44" * 16, 0, 0, "Old Stick")
WHEEL = ("55" * 16, "66" * 16, 1, 1, "A Wheel With A Very Long Name That Does Not Fit Into Its Row")


def every_page(s, full):
    """Each page once. `full`: with all keys, else opening and a few keys."""
    n = 14 if full else 11

    s.begin("start")
    s.op("open", 0x3E)
    s.passes(6 if full else 2, 0.25)
    s.press("back", "down", "c", after=1)
    s.passes(10 if full else 2, 0.35)
    s.press("select", after=0)
    s.op("open", 0x0C)
    s.passes(2)
    s.op("open", 0x3E)
    s.passes(2)

    s.begin("drivers")
    s.driver(1, "Second One")
    s.op("name", 2, "3rd")
    s.op("open", 0x0C)
    s.passes(n)
    s.press("back", "down", "down", "down", "up", "c")
    s.op("key", "c", 2, "3c888889")
    if full:
        s.passes(12)
        s.press("back", "right", "left", "up", "right", "select", "c", after=1)
        s.passes(12)
    s.press("down", "c", after=1)
    s.passes(12)
    s.press("left", "select", after=1)

    s.begin("name")
    s.driver(0, "")
    s.op("open", 9)
    s.passes(4)
    s.press("back", "left", "up", "right", "down", after=1)
    s.passes(3, 0.2)
    for c in "Ab 9-._x?\u00e4":
        s.op("char", ord(c))
    s.op("char", 8)
    s.passes(6, 0.2)
    for c in "0123456789" if full else "012":
        s.op("char", ord(c))
        s.passes(1, 0.1)
    s.op("char", 13)
    s.press("select", after=0)
    s.op("open", 9)
    s.passes(2)
    for c in (8, 32, 32, 8):
        s.op("char", c)
    s.press("select", after=0)
    s.op("open", 9)
    s.op("char", 32)
    s.op("char", 66)
    s.op("char", 32)
    s.press("select", after=0)

    s.begin("settings of a new driver")
    s.driver()
    s.op("open", 0x0D)
    s.passes(n)
    s.press("right", "down", "left", "down", "up", "up", "select")
    s.op("open", 0x33)
    s.passes(3)

    s.begin("game options")
    s.driver()
    s.op("poke", 0, "e0", "0")
    s.op("open", 0x33)
    s.passes(n)
    s.press("left", "left", "up", "right", "select", "back")

    s.begin("main menu")
    s.driver()
    s.op("open", 0x13)
    s.passes(3)
    s.press("left", "down", "c", after=1)
    s.press("up", "back", "select", "down", after=1)
    s.op("key", "c", 2, "3c888889")
    s.passes(2)
    s.press("up", "up", "up", after=4)
    s.press("select")
    s.passes(12)
    s.press("select")
    s.press("select", "left", after=2)
    s.press("select", after=1)
    for i in range(5) if full else (2,):
        s.begin(f"main menu row {i}")
        s.driver()
        s.op("open", 0x13)
        s.passes(2, 0.4)
        s.press(*["down"] * i, after=1)
        s.press("select", after=0)
        s.press("down", "select", "back", after=1)
        s.until_end(dt=1 / 60 if i == 2 else 1 / 25)
        s.op("open", 0x13)
        s.passes(1)

    s.begin("cheat")
    s.driver()
    s.op("open", 0x13)
    s.passes(1)
    s.press("c", after=0)
    s.press("up", "down", "up", "up", "down", "left", "right", "left", "down", "up", "right", "down", "up", after=0)
    s.op("key", "c", 2, "3c888889")
    s.passes(1)

    s.begin("missing controller")
    s.driver()
    s.op("poke", 0, "1b0", "2")
    s.op("poke", 0, "1b8", "4")
    s.op("poke", 0, "1cc", "12345678")
    s.op("open", 0x13)
    s.passes(13)
    s.press("back", "select", "down")

    s.begin("multiplayer")
    s.driver()
    s.op("open", 0x14)
    s.passes(n + 6)
    s.press("down", "down", "up", "select", after=1)
    s.until_end()
    s.op("poke", 0, "9c", "1")
    s.op("open", 0x14)
    s.press("select", after=1)
    s.until_end()
    s.op("open", 0x14)
    s.press("down", "select", after=1)
    s.until_end()

    s.begin("options")
    s.driver()
    s.op("open", 0x2A)
    s.passes(n)
    for _ in range(5):
        s.press("select", after=1)
        s.until_end()
        s.op("open", 0x2A)
        s.passes(2)
        s.press("down", after=1)
    s.press("back")
    for humans in (1, 2):
        s.op("race", 1, humans)
        s.op("open", 0x2A)
        s.passes(n)
        s.press("down", "up", "down", "select", after=1)
    s.op("race", 0, 1)
    s.op("open", 0x2A)
    s.passes(3)

    for racing in (0, 1):
        s.begin(f"audio, race {racing}")
        s.driver()
        s.op("race", racing, 1)
        s.op("open", 0x2B)
        s.passes(n)
        s.press("right", "right", "right", "right", "down", "left", "up", "up", "left", "up", "right", "select")
        s.press("back", after=0)
        s.op("open", 0x2A)
        s.passes(1)

        s.begin(f"display, race {racing}")
        s.driver()
        s.op("race", racing, 1)
        s.op("open", 0x32)
        s.passes(n)
        s.press("right", "left", "down", "left", "right", "right", "up", "select", "up", "back")
        s.op("open", 0x32)
        s.passes(2)

    s.begin("credits")
    s.driver()
    s.op("open", 0x31)
    s.passes(4)
    s.passes(3, 0.5)
    s.press("select", "down", after=1)
    if full:
        s.passes(140, 0.5)
    s.press("back", after=0)
    s.op("open", 0x2A)
    s.op("open", 0x31)
    s.passes(2)

    s.begin("player")
    s.driver()
    s.op("open", 0x2E)
    s.passes(n)
    s.press("down", "left", "up", "up", "select", after=1)
    s.until_end()
    s.op("open", 0x2E)
    s.passes(1)
    s.press("up", "select", after=1)
    s.until_end()

    s.begin("device")
    s.driver()
    for d in (PAD, STICK, WHEEL):
        s.op("device", *d)
    s.op("poke", 0, "1b0", "2")
    s.op("poke", 0, "1b8", "4")
    s.op("poke", 0, "1cc", "11111111", "11111111", "11111111", "11111111")
    s.op("open", 0x30)
    s.passes(n)
    s.press("select", "up", "right", "down", "down", after=2)
    s.go_to(1)
    # the device of the other player
    s.press("right", "select", after=1)
    s.passes(12)
    s.press("back", "select", after=1)
    s.go_to(3)
    s.press("select", "select", "back", after=1)
    s.press("select", "up", "right", "down", "right", "left", "left", "right", "down", "down", "up", after=3)
    s.press("up", "up", "right", "right", "right", "left", after=3)
    s.go_to(1)
    while not s.skip and s.u(0x591C04) != 1:
        s.press("right", after=1)
    s.go_to(3)
    s.press("select", after=1)
    s.until_end()
    s.op("open", 0x30)
    s.passes(3)
    s.go_to(4)
    s.press("select", after=1)
    s.until_end()
    s.op("open", 0x30)
    s.press("back", after=0)

    s.begin("mapping")
    s.driver()
    s.op("device", *PAD)
    s.op("open", 0x2C)
    s.passes(3)
    s.press("select", after=1)
    s.passes(12)
    s.op("control", 0, 0, 1, 1.0)
    s.passes(2)
    s.press("down", "down", "select", after=1)
    s.op("control", 0, 0, 0x30, 1.0)
    s.passes(1)
    s.press("back", after=0)
    s.op("player", 1)
    s.op("poke", 0, "1b0", "2")
    s.op("poke", 0, "1b8", "4")
    s.op("poke", 0, "1cc", "11111111", "11111111", "11111111", "11111111")
    s.op("open", 0x2C)
    s.passes(3)
    for c in ((2, 9, 6, 1.0), (2, 9, 6, 1.0), (2, 0, 0, 0.0), (2, 8, 0, 9000.0)):
        s.press("select", after=1)
        s.op("control", *c)
        s.passes(1)
        s.press("back", after=1)
        s.press("select", after=1)
        if not s.skip and s.waits:
            s.op("control", 0, 0, 0x10, 1.0)
        if not s.skip and s.ended:
            s.op("open", 0x2C)
        s.press(*["up"] * 3, after=1)

    s.begin("controller setup")
    s.driver()
    for d in (PAD, STICK, WHEEL):
        s.op("device", *d)
    for i, d in enumerate((PAD, STICK, WHEEL)):
        s.op("poke", 0, "1ac", "3" if d[2] else "2")
        # the player's place holds his device
        s.op("poke", 0, "1bc", *[d[0][:8]] * 4)
        s.op("open", 0x2F)
        s.passes(n if i == 0 else 3)
        s.press("select", "right", "down", "left", "left", "down", "right", "right", "right", "right", "down", "left", "down", "right", "down", "up", after=2)
        s.press("up", "up", after=1)
        s.press("back", after=0)
        s.op("open", 0x2F)
        s.passes(1)
        s.go_to(7)
        s.press("select", after=1)
        s.until_end()

    s.begin("calibration")
    s.driver()
    s.op("device", *STICK)
    s.op("poke", 0, "1ac", "2")
    s.op("poke", 0, "1bc", *[STICK[0][:8]] * 4)
    # there is always an object that had the focus before
    s.op("open", 0x2F)
    s.go_to(7)
    s.press("select", after=1)
    s.until_end()
    s.op("open", 0x2D)
    s.passes(3)
    for raw in ((0, 100, 65535, 5, 32767, 1), (65535, 40000, 0, -5, 32768, 2), (30000, 30000, 30000, 0, 32769, 7)):
        s.op("raw", *raw)
        s.passes(4)
    s.press("back")
    s.passes(12)
    s.press("select")
    s.press("back", "left", "select", after=1)


ROUTES = {
    0x3E: lambda s, v: 0x0C if s.u(0x8D9830) > 2 else 0x13,
    0x0C: lambda s, v: 0x13 if s.ws(PROFILE + s.u(0x8D9830) * 0x1DC + 6) else 9,
    9: lambda s, v: 0x0D,
    0x0D: lambda s, v: 0x13,
    0x33: lambda s, v: 0x2A,
    0x13: lambda s, v: {4: 0x2A, 5: 0x0C, 3: 0x14}.get(v[0x1B], 0x13),
    0x14: lambda s, v: 0x13,
    0x2A: lambda s, v: {6: 0x33, 1: 0x2B, 5: 0x32, 3: 0x2E, 4: 0x31}[v[0x30]],
    0x2B: lambda s, v: 0x2A,
    0x31: lambda s, v: 0x2A,
    0x32: lambda s, v: 0x2A,
    0x2E: lambda s, v: 0x30,
    0x30: lambda s, v: 0x2C if 0xF in v else 0x2F if 0x12 in v else 0x2E,
    0x2C: lambda s, v: 0x2E,
    0x2F: lambda s, v: 0x2D if 8 in v else 0x30,
    0x2D: lambda s, v: 0x2F,
}
BACK = {0x0D: 9, 0x33: 0x2A, 0x13: 0x3E, 0x14: 0x13, 0x2A: 0x13, 0x31: 0x2A, 0x2E: 0x2A}


def walk(s, rng, steps):
    """Through the pages with random keys, as the gameflow leads."""
    s.begin("walk")
    for i in range(3):
        if rng.random() < 0.6:
            s.op("name", i, rng.choice(["A", "Max", "Some Driver", "x-_. 12345678"]))
    devices = [PAD, STICK, WHEEL][: rng.randrange(4)]
    for d in devices:
        s.op("device", *d)

    def unit():
        return f"{s.e.f(rng.choice([rng.random(), rng.randrange(11) / 10])):08x}"

    for i in range(3):
        s.op("poke", i, "e0", str(rng.randrange(2)))
        s.op("poke", i, "e8", str(rng.randrange(2)))
        s.op("poke", i, "f4", str(rng.randrange(1, 3)))
        s.op("poke", i, "10c", *[unit() for _ in range(4)])
        s.op("poke", i, "180", *[unit() for _ in range(10)])
        s.op("poke", i, "9c", str(rng.randrange(2)))
    if rng.random() < 0.8:
        s.driver(rng.randrange(3), "Somebody")
        s.op("open", rng.choice([0x2A, 0x2E]))
    else:
        s.op("open", 0x3E)
    for _ in range(steps):
        if s.ended:
            back = s.u(0x591A80) == 1
            v = {}
            for i in range(s.u(s.gf + 0x94)):
                a = s.gf + 0x98 + 0x50 * i
                v[s.u(a)] = struct.unpack("<i", s.e.r(a + 0x4C, 4))[0]
            racing = s.racing
            to = BACK[s.module] if back else ROUTES[s.module](s, v)
            if racing and to == 0x13:
                s.op("race", 0, 1)
            elif s.module == 0x13 and to == 0x2A and rng.random() < 0.4:
                s.op("race", 1, rng.randrange(1, 3))
            if to == 0x2F and s.player >= len(devices):
                to = 0x30
            if to == 0x2D and s.player >= len(devices):
                to = 0x30
            if to in (0x2F, 0x2D, 0x2C) and devices and s.u(PROFILE + s.u(0x8D9830) * 0x1DC + 0x1AC + 4 * s.player) != 1:
                s.op("raw", *[rng.randrange(65536) for _ in range(6)])
            s.op("open", to)
            continue
        r = rng.random()
        dt = f"{s.e.f(rng.choice([1 / 60, 1 / 60, 1 / 30, 0.0083, 0.1, 0.3])):08x}"
        if s.waits:
            if r < 0.5:
                s.op("control", 0, 0, rng.choice([1, 0x10, 0x1C, 0x30, 0xC8, 0x47]), 1.0)
            elif s.player >= len(devices) or s.u(PROFILE + s.u(0x8D9830) * 0x1DC + 0x1AC + 4 * s.player) == 1:
                s.op("pass", dt)
            elif r < 0.7:
                s.op("control", 2, rng.randrange(8), 0, rng.choice([0.0, 1.0]))
            elif r < 0.9:
                s.op("control", 2, 9, rng.randrange(4), 1.0)
            else:
                s.op("pass", dt)
        elif r < 0.45:
            s.op("pass", dt)
        elif s.module == 9 and r < 0.8:
            s.op("char", rng.choice([8, 32, 45, 65, 66, 97, 48, 95, 33, 46]))
        else:
            leave = ["back"] if rng.random() < 0.3 else []
            menu = ["select"] * 3 if s.module in (0x3E, 0x0C, 9, 0x13, 0x14, 0x2A, 0x2E, 0x30) else []
            keys = ["up", "down", "left", "right", "down", "right", "select", "c", *leave, *menu]
            k = rng.choice(keys)
            phase = 2 if k == "c" and rng.random() < 0.7 else 3 if k in ARROWS and rng.random() < 0.3 else 1
            # Enter on CALIBRATION presses the hidden CALIBRATE of the page before and locks the menus for good (live)
            if k == "select" and s.module == 0x2D and not s.box_open():
                continue
            # the quick race and the network are not here
            if k == "select" and s.module == 0x13 and not s.box_open():
                item = s.u(s.u(s.u(0x5918E4) + 4) + 0xB0)
                if item in (1, 2, 7):
                    continue
            s.op("key", k, phase, dt)


def box_open(s):
    return bool(s.u(s.u(s.u(0x591D54) + 4) + 0xA4) & 0x20)


Pages.box_open = box_open


def main(argv):
    out_file = None
    if argv[0] == "--out":
        out_file, argv = argv[1], argv[2:]
    out = []
    if argv[0] == "pages":
        # the third size is for longer comparisons only, the crate's tests stay quick
        for i, size in enumerate(((640, 480), (1280, 720), (1024, 768))[: 3 if out_file else 2]):
            s = Pages(size)
            s.out, s.only = out, (argv[1:] or [""])[0]
            every_page(s, i == 0)
            print(size, len(out), file=sys.stderr)
        name = "ui-front_pages.bin"
    else:
        seed, count = (int(x) for x in (argv[1:] + ["1", "12"])[:2]) if len(argv) > 2 else (1, 12)
        sizes = ((640, 480), (1280, 720), (1366, 768), (640, 400))
        made = {}
        for i in range(count):
            size = sizes[i % 4]
            if size not in made:
                made[size] = Pages(size)
            s = made[size]
            s.out, s.only = out, ""
            walk(s, random.Random(seed * 1000 + i), 220)
            print(size, i, len(out), file=sys.stderr)
        name = "ui-front_random.bin"
    text = "\n".join(out)
    if out_file:
        with open(out_file, "w") as f:
            f.write(text)
    else:
        port.write(name, text)


if __name__ == "__main__":
    main(sys.argv[1:])
