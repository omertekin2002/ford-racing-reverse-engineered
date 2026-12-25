#!/usr/bin/env python3
"""The front-end pages from the devices up: random keys and pads go through the original's own poll (0x477ec0), its stack of bindings, the plugin's XInput pad and
keyboard hook, the capture of BUTTON MAPPING and the reading of CALIBRATION into the page code of `ui-front_port.py`, whose format this is. The order of a
pass is that of the main loop (0x49a530): typed characters, poll, gameflow, picture. A page that ended is drawn once more, then the next one opens.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-front_keys.py [--out FILE SEED COUNT [PASSES]]
Without arguments it writes the walks KEPT into rust/crates/fr3-ui/tests/data/ui-front_keys.bin."""

import importlib.util
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("front", HERE + "/ui-front_port.py")
front = importlib.util.module_from_spec(spec)
spec.loader.exec_module(front)

SLOTS, STRIDE, PROFILE = front.SLOTS, front.STRIDE, front.PROFILE
SESSION = 0x592278
MOVES = (0xC8, 0xD0, 0xCB, 0xCD)
ENTER, ESCAPE, C, B = 0x1C, 0x01, 0x2E, 0x30
XINPUT_PRODUCT = struct.pack("<I12s", 1481199184, b"\0\0\0\0\0\0PIDVID").hex()
ORDER = ("up", "down", "up", "up", "down", "left", "right", "left", "down", "up", "right", "down", "up")


class Keys(front.Pages):
    def __init__(s, size):
        super().__init__(size)
        e = s.e
        for a in (0x477A90, 0x477AA0, 0x477AB0, 0x477C80, 0x477B80, 0x47AB00, 0x47AA70, 0x4797F0, 0x479890, 0x479A50, 0x47BC10):
            del e.hooks[a]
        plugin = (0x4AB480 + 5 + s.u(0x4AB481)) % 2**32 - 0x100014D0
        at = s.plugin = lambda a: (a + plugin) & 0xFFFFFFFF
        s.session = s.u(SESSION)
        s.now, s.focus, s.keys, s.xin, s.joys = 1000, 1, bytearray(256), None, {}
        # the plugin's pad 1 as the snapshot has it
        e.hook(at(0x100082C0), s.xget)
        s.word(at(0x1002E068), s.func(lambda e: s.now))
        e.hook(0x40B1B0, lambda e: s.now)
        s.word(at(0x100C94FC), s.func(lambda e: 0, 2))
        e.w(at(0x100C9AA5), b"\1")
        # wsprintfA and lstrcpyA, for the names in the pad's GetDeviceInfo, which nobody reads
        s.word(at(0x1002E1CC), s.func(lambda e: 0))
        s.word(at(0x1002E090), s.func(lambda e: 0, 2))
        ok = [s.func(lambda e: 0, n) for n in range(4)]
        board = s.com({0x24: at(0x1000A0D0), 0x1C: ok[1]})
        s.word(at(0x100C9598), board)
        s.word(at(0x100C9594), s.func(s.key_state, 3))
        s.word(0x8B3200, board)
        s.word(0x5907EC, s.com({0x28: s.func(s.no_clicks, 5), 0x1C: ok[1]}))
        s.word(0x59077C, 7)
        e.hook(0x47A7C0, lambda e: None)
        e.hook(0x534578, s.scan)
        # without the plugin's cursor position and its hook of the free camera
        e.w(0x477EDD, struct.pack("<I", 0x47A4A0 - 0x477EE1))
        e.w(0x477EC0, b"\xb8\x01\x00\x00\x00")
        s.stick = {0x64: s.func(s.joy_poll, 1), 0x24: s.func(s.joy_state, 3), 0x1C: ok[1], 0x20: ok[1], 0x34: ok[3], 0x18: s.func(s.property, 3)}
        s.stick[0x3C] = s.func(s.device_info, 2)
        # a pool of objects for this walk's pages alone: that of the snapshot holds the pages of the game, too
        e.call(0x47D150, eax=4000, max_insn=2_000_000_000)
        s.effect = {0x24: ok[2], 0x18: ok[3], 0x28: ok[1], 0x1C: ok[3], 0x20: ok[1]}
        e.save()
        s.start = e.heap

    def changed_slots(s):
        e = s.e
        s.xpad = s.u(SLOTS), s.u(SLOTS + 4)
        s.xobject = e.r(s.xpad[0], 16), e.r(s.xpad[1], 32)
        s.xguid, s.xproduct, s.xname = e.r(SLOTS + 0x214, 16), e.r(SLOTS + 0x224, 16), e.r(SLOTS + 0x14, 0x200)
        super().changed_slots()

    def func(s, fn, args=0):
        a = s.e.alloc(16)
        s.e.u.mem_write(a, b"\xf4" * 16)
        s.e.hook(a, fn, pop=4 * args)
        return a

    def args(s, n):
        return struct.unpack(f"<{n}I", s.e.r(s.e.reg("esp") + 4, 4 * n))

    def com(s, methods):
        o, v = s.e.alloc(16), s.e.alloc(0x100)
        s.word(o, v)
        for off, a in methods.items():
            s.word(v + off, a)
        return o

    # ---- devices
    def xget(s, e):
        i, p = s.args(2)
        state = s.xin if i == 0 else None
        e.w(p, state or bytes(12))
        return int(state is not None)

    def key_state(s, e):
        if not s.focus:
            return 0x8007000C
        e.w(s.args(3)[2], bytes(s.keys))
        return 0

    def scan(s, e):
        """sscanf(text, "%d", &n) of the controller database: the C library loads segment registers, which the emulator does not take."""
        text, _, to = s.args(3)
        s.word(to, int(s.astr(text)))
        return 1

    def no_clicks(s, e):
        s.word(s.args(5)[3], 0)
        return 0 if s.focus else 0x8007000C

    def joy_poll(s, e):
        return 0x80004005 if s.joys[s.args(1)[0]] is None or not s.focus else 0

    def joy_state(s, e):
        o, _, p = s.args(3)
        if s.joys[o] is None or not s.focus:
            return 0x80004005
        e.w(p, s.joys[o])
        return 0

    def property(s, e):
        """The calibration that YES sends to the device: axis, lower end, middle, upper end."""
        _, prop, p = s.args(3)
        if prop == 0xB:
            _, _, axis, _, *ends = struct.unpack("<4I3i", e.r(p, 28))
            s.log.append(f"calibration {axis} {' '.join(map(str, ends))}")
        return 0

    def do_device(s, guid, product, wheel, ff, name):
        n = s.u(0x594BA4)
        guid, product = bytes.fromhex(guid), bytes.fromhex(product)
        a = SLOTS + STRIDE * n
        e = s.e
        if guid == s.xguid:
            o, effect = s.xpad
            e.w(o, s.xobject[0])
            e.w(effect, s.xobject[1])
            s.word(s.plugin(0x100C9584), o)
        else:
            o, effect = s.com(s.stick), s.com(s.effect) if ff else 0
            s.word(o + 4, 0x16 if wheel else 0x15)
            s.joys[o] = struct.pack("<8iI", *[32767] * 8, 0xFFFFFFFF) + bytes(0x110 - 36)
        s.pads.append(o)
        e.w(a, bytes(STRIDE))
        e.w(a, struct.pack("<2I", o, effect))
        e.w(a + 0x14, s.xname)
        e.w(a + 0x214, guid + product)
        r = e.alloc(64)
        e.w(r, struct.pack("<16i", *[0, 65535] * 8))
        s.word(a + 0x234, r)
        s.word(a + 0x34C, ff)
        s.word(a + 0x350, int(ff != 0))
        s.word(0x8B67D4, n + 1)
        e.w(s.lst + 0x50 * n, guid + name.encode("latin1").ljust(0x40, b"\0"))
        s.word(0x594BA0, s.lst)
        s.word(0x594BA4, n + 1)

    # ---- the pass
    def begin(s, title):
        super().begin(title)
        s.pads, s.joys, s.keys[:], s.xin, s.focus, s.now = [], {}, bytes(256), None, 1, 1000
        s.e.w(0x8B3000, bytes(512))
        s.word(SESSION, 0)
        s.word(0x5918E8, 0)
        s.word(0x590770, 0)
        s.e.w(0x8B2FF0, bytes(12))
        s.e.call(0x479EB0)

    def do_race(s, racing, humans):
        super().do_race(racing, humans)
        s.word(SESSION, s.session if racing else 0)

    def do_poll(s, dt, ms, focus, keys, *pads):
        s.now += ms
        s.focus = focus
        s.word(0x5878AC, focus)
        s.keys[:] = bytes(0x80 if f"{k:02x}" in keys.split(",") else 0 for k in range(256))
        for o, state in zip(s.pads, pads, strict=True):
            if o == s.xpad[0]:
                s.xin = None if state == "-" else bytes.fromhex(state)
            elif state == "-":
                s.joys[o] = None
            else:
                *axes, pov, buttons = state.split(",")
                on = int(buttons, 16)
                data = struct.pack("<9i", *map(int, axes), int(pov)).ljust(0x30, b"\0")
                s.joys[o] = (data + bytes(0x80 if on >> i & 1 else 0 for i in range(128))).ljust(0x110, b"\0")
        s.e.w(0x5879F4, struct.pack("<I", int(dt, 16)))
        s.e.call(0x477EC0, max_insn=2_000_000_000)

    def do_char(s, code):
        """WM_CHAR reaches the box until the page is hidden, also when it has ended."""
        if s.module == 9:
            s.e.call(0x4B6E50, eax=0, edx=0, ebx=code)

    def op(s, *a):
        was = s.ended
        super().op(*a)
        if s.ended and not was:
            # what 0x4a5ff0 does behind the values
            s.e.call(0x477C80)

    def box_open(s):
        return front.box_open(s)


def text_of(state):
    return "-" if state is None else state


class Hands:
    """Somebody who plays with the keys and pads."""

    def __init__(s, page, rng):
        s.page, s.rng = page, rng
        s.down, s.pads, s.cheat = set(), [], None

    def state(s):
        """Keys and pads of the next pass."""
        rng, page = s.rng, s.page
        r = rng.random()
        if s.cheat is not None:
            # C is held, the cursor keys come one after the other
            s.down &= {C}
            if s.cheat < len(ORDER) and rng.random() < 0.97:
                s.down = {C, front.ARROWS[ORDER[s.cheat]]} if not s.gap else {C}
                s.cheat += s.gap
                s.gap = not s.gap
            else:
                s.cheat, s.down = None, set()
        elif page.module == 0x13 and r < 0.04:
            s.cheat, s.gap, s.down = 0, True, {C}
        elif s.down and r < 0.65:
            s.down.pop()
        elif r < 0.9 or not s.down:
            keys = [*MOVES * 2, 0xD0, 0xCD, ENTER, ENTER, ENTER, C, B, 0x10, 0x3B, 0x47]
            if rng.random() < 0.4:
                keys += [ESCAPE] * 4
            if rng.random() < 0.1:
                keys += [0x2A, 0x1D, 0x38, 0x36, 0x9D, 0x0E, 0x0F]
            for _ in range(rng.choice((0, 1, 1, 1, 2))):
                s.down.add(rng.choice(keys))
        locks = page.module == 0x2D
        if locks and not page.box_open():
            # Enter on CALIBRATION locks the menus of the original for good
            s.down.discard(ENTER)
        for pad in s.pads:
            r = rng.random()
            if r < 0.02:
                pad["gone"] = not pad["gone"]
            if pad["x"]:
                if r < 0.5:
                    pad["buttons"] = 0
                elif r < 0.7:
                    pad["buttons"] = 1 << rng.choice((0, 1, 2, 3, 4, 5, 8, 9, 12, 12, 13, 14, 15))
                if rng.random() < 0.2:
                    pad["axes"] = [rng.choice((0, 0, 32767, -32768, 20000, -17000)) for _ in range(4)]
                if rng.random() < 0.2:
                    pad["triggers"] = [rng.choice((0, 0, 127, 128, 255)) for _ in range(2)]
            else:
                if r < 0.5:
                    pad["buttons"] = 0
                elif r < 0.7:
                    pad["buttons"] = 1 << rng.choice((0, 0, 1, 2, 3, 4, 5, 6))
                if rng.random() < 0.2:
                    pad["pov"] = rng.choice((-1, -1, 0, 9000, 18000, 27000, 4500))
                if rng.random() < 0.25:
                    pad["axes"][rng.randrange(8)] = rng.choice((0, 32767, 65535, rng.randrange(65536)))
            if locks and not page.box_open():
                pad["buttons"] &= ~1 if not pad["x"] else ~0x1001
        return s.text()

    def text(s):
        keys = ",".join(f"{k:02x}" for k in sorted(s.down)) or "-"
        out = []
        for p in s.pads:
            if p["gone"]:
                out.append("-")
            elif p["x"]:
                out.append(struct.pack("<H2B4h", p["buttons"], *p["triggers"], *p["axes"]).hex())
            else:
                out.append(",".join(map(str, [*p["axes"], p["pov"]])) + f",{p['buttons']:x}")
        return keys, out


def walk(s, rng, passes):
    s.begin("keys")
    if s.skip:
        return
    for i in range(3):
        if rng.random() < 0.6:
            s.op("name", i, rng.choice(["A", "Max", "Some Driver", "WWWWWWWWWWWW", "x-_. 12345678"]))
    hands = Hands(s, rng)
    first = (s.xguid.hex(), s.xproduct.hex(), 0, 0x100, "XInput Controller 1")
    others = [
        ("33" * 16, "44" * 16, 0, 0, "Old Stick"),
        ("55" * 16, "66" * 16, 1, 1, "A Wheel With A Very Long Name That Does Not Fit Into Its Row"),
        ("77" * 16, struct.pack("<I12s", 3256222829, b"\0\0\0\0\0\0PIDVID").hex(), 0, 0, "Logitech Dual Action"),
        ("88" * 16, struct.pack("<I12s", 3255698541, b"\0\0\0\0\0\0PIDVID").hex(), 1, 1, "Formula GP"),
    ]
    devices = [first, *rng.sample(others, rng.randrange(3))]
    for d in devices:
        s.op("device", *d)
        x = d is first
        pad = dict(x=x, gone=x and rng.random() < 0.4, buttons=0, pov=-1, triggers=[0, 0], axes=[0] * 4 if x else [32767] * 8)
        hands.pads.append(pad)

    def unit():
        return f"{s.e.f(rng.choice([rng.random(), rng.randrange(11) / 10])):08x}"

    for i in range(3):
        s.op("poke", i, "0", str(rng.randrange(2)))
        s.op("poke", i, "e0", str(rng.randrange(2)))
        s.op("poke", i, "e8", str(rng.randrange(2)))
        s.op("poke", i, "f4", str(rng.randrange(1, 3)))
        s.op("poke", i, "100", str(rng.randrange(3)))
        s.op("poke", i, "104", *[unit() for _ in range(6)])
        s.op("poke", i, "180", *[unit() for _ in range(10)])
        s.op("poke", i, "9c", str(rng.randrange(2)))
        s.op("poke", i, "168", *[str(rng.randrange(2)) for _ in range(6)])
        for player, d in enumerate(rng.sample(devices, min(2, len(devices)))):
            if rng.random() < 0.7:
                # now and then the device of another day
                guid = "99" * 16 if rng.random() < 0.1 else d[0]
                s.op("poke", i, f"{0x1AC + 4 * player:x}", rng.choice("23"))
                s.op("poke", i, f"{0x1B4 + 4 * player:x}", "4")
                words = [bytes.fromhex(guid[8 * k : 8 * k + 8])[::-1].hex() for k in range(4)]
                s.op("poke", i, f"{0x1BC + 16 * player:x}", *words)
    if rng.random() < 0.8:
        s.driver(rng.randrange(3), "Somebody")
        # the main menu first: it gives the players their devices
        s.op("open", 0x13)
    else:
        s.op("open", 0x3E)
    over = False
    for _ in range(passes):
        dt = f"{s.e.f(rng.choice([1 / 60, 1 / 60, 1 / 30, 0.0083, 0.1, 0.3])):08x}"
        keys, pads = hands.state()
        if s.module == 9 and rng.random() < 0.5:
            for _ in range(rng.choice((1, 1, 2))):
                s.op("char", rng.choice([8, 32, 45, 65, 66, 97, 98, 48, 95, 33, 46, 13, 27, 0xE4, max(rng.randrange(1, 0x180) % 0x100, 1)]))
        s.op("poll", dt, rng.choice((16, 17, 33, 60)), int(rng.random() < 0.98), keys, *pads)
        if "quit" in s.log:
            return
        if over:
            follow(s, rng)
        # the gameflow hears of the end in this pass, or in the next one when the picture brought it
        over = s.ended
        s.op("pass", dt)


def every_character(s):
    """What the name box takes and what it refuses, and letters behind its end."""
    s.begin("keys: characters")
    s.driver(0, "")
    s.op("open", 9)
    for code in range(1, 0x100):
        s.op("char", code)
        if chr(code) in " -._" or chr(code).isascii() and chr(code).isalnum():
            s.op("char", 8)
    for code in (*b"  A b-c.d_e1  2 3", 8, 8, 32, 32):
        s.op("char", code)
        s.op("poll", "3c888889", 16, 1, "-")
        s.op("pass", "3dcccccd")
    s.op("poll", "3c888889", 16, 1, "1c")
    # the page has ended, but its window still gets what is typed
    for code in (8, 8, 65, 66):
        s.op("char", code)
    s.op("pass", "3c888889")


def follow(s, rng):
    """The next page, as the gameflow leads."""
    back = s.u(0x591A80) == 1
    v = {}
    for i in range(s.u(s.gf + 0x94)):
        a = s.gf + 0x98 + 0x50 * i
        v[s.u(a)] = struct.unpack("<i", s.e.r(a + 0x4C, 4))[0]
    racing = s.racing
    to = front.BACK[s.module] if back else front.ROUTES[s.module](s, v)
    if racing and to == 0x13:
        s.op("race", 0, 1)
    elif s.module == 0x13 and to == 0x2A and rng.random() < 0.4:
        s.op("race", 1, rng.randrange(1, 3))
    if to in (0x13, 0x3E, 0x0C) and not s.racing and s.u(0x8D9830) < 3 and rng.random() < 0.7:
        # straight to the pages behind OPTIONS, which chance finds rarely
        s.op("player", rng.randrange(2))
        pad = s.u(PROFILE + s.u(0x8D9830) * 0x1DC + 0x1AC + 4 * s.player) != 1 and s.u(SLOTS + STRIDE * s.player)
        to = rng.choice([0x2E, 0x30, 0x2C, 0x2C, 0x2B, 0x32, 9, *([0x2F, 0x2F, 0x2C] if pad else [])])
    s.op("open", to)


# walks of the crate's test: in each something was once different from the port
KEPT = (2000, 4000, 4001, 4002, 4004, 4005, 5004)
SIZES = ((640, 480), (1280, 720), (1024, 768))


def main(argv):
    out_file, walks, passes = None, KEPT, 300
    if argv:
        _, out_file, seed, count, *more = argv
        walks = [int(seed) * 1000 + i for i in range(int(count))]
        passes = int(more[0]) if more else passes
    made, out = {}, []
    for n, number in enumerate(walks):
        size = SIZES[number % 1000 % 3]
        if size not in made:
            made[size] = Keys(size)
        s = made[size]
        s.out, s.only = out, ""
        before = len(out)
        if n == 0:
            every_character(s)
        walk(s, random.Random(number), passes)
        print(size, number, len(out) - before, file=sys.stderr, flush=True)
        if out_file:
            with open(out_file, "w") as f:
                f.write("\n".join(out))
    if not out_file:
        front.port.write("ui-front_keys.bin", "\n".join(out))


if __name__ == "__main__":
    main(sys.argv[1:])
