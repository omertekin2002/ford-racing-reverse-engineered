#!/usr/bin/env python3
"""Vectors for `fr3-input`: random passes of the original's own polls, bindings, rebinding, vibration and device calls, with the
plugin's own XInput device and keyboard hook, on a race snapshot (emulator venv python).
usage: input_vectors.py [SNAPSHOT] [--out DIR] [--cases N]      writes input_passes.txt, input_rebind.txt, input_feedback.txt, input_tables.txt"""

import argparse
import os
import random
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

ROOT = os.path.realpath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
)
args = argparse.ArgumentParser()
args.add_argument(
    "snapshot",
    nargs="?",
    default=ROOT + "/artifacts/reference/work/numeric-oracle/snapA",
)
args.add_argument("--out", default=ROOT + "/rust/crates/fr3-input/tests/data")
args.add_argument("--cases", type=int, default=80)
args.add_argument("--seed", type=int, default=3)
opt = args.parse_args()
rnd = random.Random(opt.seed)
e = Emu(opt.snapshot, fpcw=0x1E7F)
u, w32 = e.ru32, e.wu32
D = (0x4AB480 + 5 + u(0x4AB481)) % 2**32 - 0x100014D0


def P(a):
    return (a + D) & 0xFFFFFFFF


# ---- places in the original
SLOTS, STRIDE = 0x8B3210, 0x354
PROFILE = 0x8D9960  # slot 0
USER, COUNT = 0x8D14F0, 0x8D8BD8
SESSION = 0x592278
w32(0x8D9830, 0)
xpad = u(SLOTS), u(SLOTS + 4)
XGUID = e.r(SLOTS + 0x214, 16)
XPRODUCT = e.r(SLOTS + 0x224, 16)
XNAME = e.r(SLOTS + 0x14, 0x200)

# ---- stubs
code = e.alloc(4096)
e.w(code, b"\xf4" * 4096)
free = [code]


def stub(fn, args_=0):
    a = free[0]
    free[0] += 16
    e.hook(a, fn, pop=4 * args_)
    return a


def stack(e, i, n=1):
    return e.ru32(e.reg("esp") + 4 + 4 * i, n)


now = [1000]
xin = {}  # XInput index -> 12 bytes
joys = {}  # object -> DIJOYSTATE2 bytes or None
keys = bytearray(256)
motors = []
clicks = [0]  # mouse buttons that go down in the pass
focus = [1]


def xget(e):
    i, p = stack(e, 0, 2)
    s = xin.get(i)
    e.w(p, s or bytes(12))
    return 1 if s else 0


e.hook(P(0x100082C0), xget)
w32(P(0x1002E068), stub(lambda e: now[0]))
e.hook(0x40B1B0, lambda e: now[0])


def motor(e):
    i, p = stack(e, 0, 2)
    motors.append((i, *struct.unpack("<2H", e.r(p, 4))))
    return 0


w32(P(0x100C94FC), stub(motor, 2))
e.w(P(0x100C9AA5), b"\1")  # its first rumble is in the log already


def com(methods):
    o, v = e.alloc(16), e.alloc(0x100)
    w32(o, v)
    for off, a in methods.items():
        w32(v + off, a)
    return o


OK1, OK3 = stub(lambda e: 0, 1), stub(lambda e: 0, 3)


def keystate(e):
    if not focus[0]:
        return 0x8007000C
    e.w(stack(e, 2), bytes(keys))
    return 0


keyboard = com({0x24: P(0x1000A0D0), 0x1C: OK1})
w32(P(0x100C9598), keyboard)
w32(P(0x100C9594), stub(keystate, 3))
w32(0x8B3200, keyboard)


def mousedata(e):
    """GetDeviceData(this, size, records, &count, flags): the buttons that went down"""
    if not focus[0]:
        return 0x8007000C
    _, size, to, count, _ = stack(e, 0, 5)
    n = 0
    for i in range(2):
        for down in (0x80, 0) if clicks[0] >> i & 1 else ():
            w32(to + size * n, 0xC + i, down)
            n += 1
    w32(count, n)
    return 0


w32(0x5907EC, com({0x28: stub(mousedata, 5), 0x1C: stub(lambda e: 0x80070005, 1)}))
w32(0x59077C, 7)
e.hook(0x47A7C0, lambda e: None)  # the picture of the cursor
e.w(
    0x477EDD, struct.pack("<I", 0x47A4A0 - 0x477EE1)
)  # without the plugin's cursor position
e.w(0x477EC0, b"\xb8\x01\x00\x00\x00")  # without the hook of the free camera


def joystate(e):
    o, _, p = stack(e, 0, 3)
    if joys[o] is None or not focus[0]:
        return 0x80004005
    e.w(p, joys[o])
    return 0


def joypoll(e):
    return 0x80004005 if joys[stack(e, 0)] is None or not focus[0] else 0


JGET, JPOLL = stub(joystate, 3), stub(joypoll, 1)
JACQ = stub(joypoll, 1)
eff = {}


def setparam(e):
    o, p, _ = stack(e, 0, 3)
    d = u(p, 14)
    eff[o] = struct.unpack("<i", e.r(d[12], 4))[0] if d[12] else 0
    return 0


def status(e):
    w32(stack(e, 0, 2)[1], 1)
    return 0


SETP, STAT = stub(setparam, 3), stub(status, 2)

# ---- handlers: what they are called with
HANDLERS = {
    0x496C80: "pedal",
    0x496D20: "accelerate_on",
    0x496D70: "accelerate_off",
    0x496DB0: "brake_on",
    0x496E00: "brake_off",
    0x4EBA00: "view",
    0x496A90: "down_on",
    0x496AD0: "down_off",
    0x496B10: "up_on",
    0x496B50: "up_off",
    0x496E40: "handbrake_on",
    0x496E80: "handbrake_off",
    0x4EB970: "look",
    0x497270: "steer",
    0x497300: "left_on",
    0x497360: "left_off",
    0x4973A0: "right_on",
    0x497400: "right_off",
    0x497140: "boost_on",
    0x4971C0: "boost_held",
    0x497180: "boost_off",
    0x4A5450: "back",
    0x49FF10: "cheat_on",
    0x49FF80: "cheat_off",
    0x4A5580: "menu_down",
    0x4A5640: "menu_left",
    0x49EF00: "pause",
    0x4A5700: "menu_right",
    0x4A53F0: "select",
    0x4A54C0: "menu_up",
    0x496A40: "pov",
    0x4978C0: "border",
    0x4AB260: "cheat_on",
    0x4AB230: "page_back",
    0x4C56A0: "page_back",
    0x4EB880: "skip",
    0x42FF90: "movie",
    0x4EBB00: "replay_player",
    0x4A0100: "cheat_key",
    0x4A0320: "cheat_key_held",
    0x499DB0: "any",
    0x51CB60: "splash",
    0x4C3780: "title",
}
calls = []


def logger(name):
    def h(e):
        a = e.reg("eax")
        player, event, source, control, key, value, _ = u(a, 7)
        calls.append(f"{name}:{player}:{event}:{source}:{control}:{key}:{value:08x}")

    return h


# select and back end the pass, a page's own back and the end of C return to the menu's bindings, the capture of the demo ends itself:
# their code is replaced by the call of the log and that part of the original
def rel(at, to):
    return b"\xe8" + struct.pack("<I", (to - at - 5) & 0xFFFFFFFF)


for a, name in HANDLERS.items():
    after = {
        "back": [0x47BC10],
        "select": [0x47BC10],
        "page_back": [0x479EB0, 0x4A53D0],
        "any": None,
    }.get(name, [])
    if name == "cheat_off":
        # 0x49ff80 takes 0x49ffe0 from the stack (0x477b80), which installs what is below it, but only if C began the code (0x591834)
        s = stub(logger(name))
        body = b"\x52" + rel(a + 1, s) + b"\x83\x3d" + struct.pack("<I", 0x591834) + b"\0\x74\x14"
        body += b"\xc7\x05" + struct.pack("<2I", 0x591834, 0)
        for f in (0x479EB0, 0x4A53D0):
            body += rel(a + len(body), f)
        e.w(a, body + b"\x5a\xc3")
    elif after:
        s = stub(logger(name))
        body = b"\x50" + b"\x52" + rel(a + 2, s)
        for f in after:
            body += rel(a + len(body), f)
        e.w(a, body + b"\x5a\x58\xc3")
    elif after is None:
        s = stub(logger(name))
        body = b"\x52" + rel(a + 1, s) + b"\x31\xc0\xba\x01\x00\x00\x00"
        body += rel(a + len(body), 0x47AB00)
        e.w(a, body + b"\x5a\xc3")
    else:
        e.hook(a, logger(name))
e.u.ctl_flush_tb()

bump = [0]


def alloc(e):
    a = heap + bump[0]
    n = (e.reg("edx") + 31) & ~15
    bump[0] += n
    e.w(a, bytes(n))
    assert bump[0] < 0x40000, "heap"
    return a


heap = e.alloc(0x40000)
e.hook(0x40B6E0, alloc)
e.hook(0x40B7A0, lambda e: None)


def scan(e):
    """sscanf(text, "%d", &n): the C library loads segment registers, which the emulator does not take."""
    text, _, to = stack(e, 0, 3)
    w32(to, int(e.r(text, 8).split(b"\0")[0]))
    return 1


e.hook(0x534578, scan)
snd = []
e.hook(0x51CE00, lambda e: snd.append(e.reg("eax")))
e.hook(0x49CA30, lambda e: None)

# ---- devices
WHEEL, GAMEPAD, STICK = 0x16, 0x15, 0x14
KNOWN = [3003384911, 3255567469, 3256222829, 3255698541]


class Device:
    def __init__(self, xinput=None):
        self.xinput = xinput
        if xinput is None:
            self.product = struct.pack(
                "<I12s",
                rnd.choice([*KNOWN, 0x12345678]),
                b"\0\0\0\0\0\0PIDVID",
            )
            self.guid = bytes(rnd.randrange(256) for _ in range(16))
            self.kind = rnd.choice((WHEEL, GAMEPAD, STICK))
            self.ff = rnd.choice((0, 0x100))
            self.ranges = []
            for _ in range(8):
                self.ranges += rnd.choice(
                    ([0, 65535], [0, 1023], [-1000, 1000], [-32768, 32767], [0, 255])
                )
            o = com({0x64: JPOLL, 0x24: JGET, 0x1C: JACQ, 0x34: OK3})
            joys[o] = bytes(0x110)
            self.object, self.effect = (
                o,
                com({0x24: STAT, 0x18: SETP, 0x28: OK1}) if self.ff else 0,
            )
        else:
            self.product, self.kind, self.ff = XPRODUCT, GAMEPAD, 0x100
            self.guid = XGUID[:4] + struct.pack("<H", xinput + 1) + XGUID[6:]
            self.ranges = [0, 65535] * 8
            self.object, self.effect = e.alloc(16), e.alloc(32)
            e.w(self.object, e.r(xpad[0], 12))
            w32(self.object + 8, xinput)
            w32(P(0x100C9584) + 4 * xinput, self.object)
            e.w(self.effect, e.r(xpad[1], 20))
            w32(self.effect + 8, xinput)

    def install(self, slot):
        a = SLOTS + slot * STRIDE
        e.w(a, bytes(STRIDE))
        w32(a, self.object, self.effect)
        e.w(a + 0x14, XNAME)
        e.w(a + 0x214, self.guid)
        e.w(a + 0x224, self.product)
        r = e.alloc(64)
        e.w(r, struct.pack("<16i", *self.ranges))
        w32(a + 0x234, r)
        w32(a + 0x34C, self.ff)
        w32(a + 0x350, int(self.ff != 0))  # 0x479090 at the start

    def text(self):
        kind = f"x{self.xinput}" if self.xinput is not None else "j"
        return " ".join(
            map(
                str,
                [
                    "device",
                    kind,
                    self.guid.hex(),
                    self.product.hex(),
                    {WHEEL: 3}.get(self.kind, 2),
                    int(self.ff != 0),
                    *self.ranges,
                ],
            )
        )


def random_xinput(old):
    if rnd.random() < 0.08:
        return None
    b, lt, rt, *sticks = struct.unpack("<HBB4h", old or bytes(12))
    r = rnd.random()
    if r < 0.25:
        b ^= 1 << rnd.choice((0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 14, 15))
    elif r < 0.35:
        b = rnd.randrange(65536)
    elif r < 0.45:
        b = 0
    r = rnd.random()
    if r < 0.3:
        lt = rnd.choice((0, 5, 12, 13, 14, 127, 128, 254, 255, rnd.randrange(256)))
    elif r < 0.6:
        rt = rnd.choice((0, 5, 12, 13, 14, 127, 128, 254, 255, rnd.randrange(256)))
    if rnd.random() < 0.5:
        i = rnd.randrange(4)
        sticks[i] = rnd.choice(
            (0, 1600, -1700, 32767, -32768, 16000, -17000, rnd.randrange(-32768, 32768))
        )
    return struct.pack("<HBB4h", b, lt, rt, *sticks)


def random_joy(d, old):
    if rnd.random() < 0.05:
        return None
    js = bytearray(
        old or struct.pack("<8iI", *(0,) * 8, 0xFFFFFFFF) + bytes(0x110 - 36)
    )
    for i in range(8):
        lo, hi = d.ranges[2 * i : 2 * i + 2]
        if rnd.random() < 0.3:
            struct.pack_into(
                "<i",
                js,
                4 * i,
                rnd.choice((lo, hi, (lo + hi + 1) // 2, rnd.randint(lo, hi))),
            )
    if rnd.random() < 0.3:
        struct.pack_into(
            "<i", js, 0x20, rnd.choice((-1, 0, 4500, 9000, 18000, 27000, 31500))
        )
    if rnd.random() < 0.5:
        js[0x30 + rnd.choice((0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 30, 127))] ^= 0x80
    return bytes(js)


# ---- profile
def clear_users():
    e.w(USER, bytes(10000))
    e.w(COUNT, bytes(8))


def profile(p, field, *v):
    w32(PROFILE + field + (16 if field == 0x1BC else 4) * p, *v)


ACTIONS = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10)
BOUND = (0xC8, 0xD0, 0xCB, 0xCD, 0x39, 0x0E, 0x1C, 0x9D, 0x34, 0x33, 0x01, 0x19, 0x30)
KEYS = (
    *BOUND,
    0x10,
    0x1E,
    0x2C,
    0x2D,
    0x1F,
    0x0F,
    0x02,
    0x11,
    0x2F,
    0x2E,
    0x3B,
    0x3C,
    0x36,
    0xB8,
    0x45,
    0xFF,
)
MODIFIERS = (0x2A, 0x1D, 0x38)


def random_entry(action, pad):
    r = rnd.random()
    if not pad or r < 0.2:
        return (0, 0, rnd.choice(KEYS), 0x3F800000, action, 0)
    if r < 0.5 and action in (1, 2, 8, 9):
        return (2, rnd.randrange(8), 0, 0, action, 0)
    if r < 0.6:
        return (2, 8, 0, struct.unpack("<I", struct.pack("<f", 9000.0))[0], action, 0)
    return (2, 9, rnd.randrange(12), 0x3F800000, action, 0)


def set_of(p, i):
    return USER + 5000 * p + 500 * i


CONTEXTS = {
    "race1": (),
    "race2": (),
    "menu0": (0x4A53D0,),
    "menu1": (0x4A53D0,),
    "car": (0x4A53D0, 0x4AB170),
    "track": (0x4A53D0, 0x4C5620),
    "intro": (0x4EB6A0,),
    "replay": (0x5255C0,),
    "movie": (0x430110,),
    "cheat": (0x49FFE0,),
    "none": (0x4A3940,),
    "demo": (0x4A3940,),
    "splash": (0x51CB70,),
    "title": (0x4A53D0, 0x4C3650),
    "carcup": (0x4A53D0, 0x4AB170),
}
players = [1]
e.hook(0x49C5C0, lambda e: players[0])


# the mapping page: its own code from Enter to the caught control, with the event stack; only the screen is left out
page = {"map0": 0, "map1": 1}
asked = [0]


def page_open(p):
    asked[0] = p
    w32(0x8B2FF0, 0, 0, 0)
    e.call(0x477AB0)
    e.call(0x477A90, eax=0x4A53D0, edx=0x5546FC)
    w32(0x5918E8, p)
    e.call(0x477A90, eax=0x4A53D0, edx=0x55A644)
    w32(0x59209C, 0)


def page_accept():
    """Enter on a row: 0x4c9d10"""
    e.call(0x4C9D10, eax=row)


row = e.alloc(16)
w32(row, 0)
w32(0x8C9B10, stub(lambda e: 1))


def store(e):
    """0x4966e0, from 0x4c9da0"""
    _, _, device, control, key, value, _ = u(e.reg("ebx"), 7)
    calls.append(f"store:{e.reg('eax')}:0:{device}:{control}:{key}:{value:08x}")


def context(name):
    bump[0] = 0
    e.call(0x479EB0)
    e.w(0x8B67E0, bytes(0x50))
    w32(0x5918E8, 1 if name == "menu1" else 0)
    w32(0x591834, int(name == "cheat"))
    w32(0x591B18, 5 if name == "carcup" else 4)
    if name in page:
        page_open(page[name])
    elif name.startswith("race"):
        players[0] = int(name[-1])
        e.call(0x4969E0)
    for f in CONTEXTS.get(name, ()):
        if name == "title":  # the title replaces the menu's keys
            e.call(0x479EB0)
        e.call(f)
    if name == "demo":
        e.call(0x499D90)
    w32(0x5907E8, 0)


def capture():
    """Passes on the mapping page: Enter asks for a control."""
    e.hook(0x4966E0, store)
    screen = (0x4A1700, 0x4B84C0, 0x4F9630, 0x4B8630, 0x4A6060, 0x401AE0, 0x4C9F50)
    for f in screen:
        e.hook(f, lambda e: None)
    e.hook(0x49C9A0, lambda e: asked[0])
    out = passes(tuple(page), max(6, opt.cases // 3))
    for f in (0x4966E0, 0x49C9A0, *screen):
        del e.hooks[f]
    return out


def check():
    """0x4a18a0, when the main menu opens"""
    done = e.call(0x4A18A0).eax
    text = [f"check = {done}"]
    for p in range(2):
        a = PROFILE + 4 * p
        guid = e.r(PROFILE + 0x1BC + 16 * p, 16).hex()
        text.append(f"{u(a + 0x1AC)} {u(a + 0x1B4)} {guid}")
    for i in range(max(2, u(0x8B67D4))):
        a = SLOTS + STRIDE * i
        text.append(f"{e.r(a + 0x214, 16).hex()}:{u(a + 0x348)}")
    return " ".join(text)


def passes(contexts=tuple(CONTEXTS), cases=opt.cases):
    out = [
        "# Random passes of the original's polls 0x477ec0 on a race snapshot; made by scripts/reference/probes/input_vectors.py.",
        "# device kind guid product type force-feedback 8 x (min max) | profile 2 x (mapping type guid) | set player place type guid entries",
        "# attach player guid result | context name | check = result 2 x (type mapping guid) slots:attached (0x4a18a0) | pass ms race focus clicks keys pads... = handler:player:event:source:control:key:value ... idle",
    ]
    session = u(SESSION)
    for case in range(cases):
        e.save()
        out.append(f"case {case}")
        devices = [Device(0)]
        if rnd.random() < 0.6:
            devices.append(Device(1))
        devices += [Device() for _ in range(rnd.randrange(3))]
        if rnd.random() < 0.3:
            rnd.shuffle(devices)
        e.w(SLOTS, bytes(STRIDE * 8))
        for i, d in enumerate(devices):
            d.install(i)
            out.append(d.text())
        w32(0x8B67D4, len(devices))
        w32(0x590790, 0)
        clear_users()
        line = ["profile"]
        for p in range(2):
            d = rnd.choice(devices) if rnd.random() < 0.75 else None
            kind = 1 if d is None else rnd.choice((2, 2, 3))
            mapping = rnd.choice((1, 2) if d is None else (4, 4, 6))
            if rnd.random() < 0.35:
                mapping = 6
            profile(p, 0x1AC, kind)
            profile(p, 0x1B4, mapping)
            g = d.guid if d else bytes(16)
            if d and rnd.random() < 0.15:  # unplugged
                g = b"gone" * 4
            e.w(PROFILE + 0x1BC + 16 * p, g)
            line += [str(mapping), str(kind), g.hex()]
        out.append(" ".join(line))
        for p in range(2):
            if rnd.random() < 0.7:
                i = rnd.randrange(10)
                kind = u(PROFILE + 0x1AC + 4 * p)
                a = set_of(p, i)
                e.w(a, struct.pack("<I", kind) + e.r(PROFILE + 0x1BC + 16 * p, 16))
                order = rnd.sample(ACTIONS, rnd.randrange(3, 11))
                entries = [random_entry(x, kind != 1) for x in order]
                for k, x in enumerate(entries):
                    w32(a + 0x14 + 24 * k, *x)
                out.append(
                    f"set {p} {i} {kind} {e.r(a + 4, 16).hex()} "
                    + " ".join(":".join(map(str, x[:5])) for x in entries)
                )
        real = contexts != tuple(page)  # the mapping page runs without 0x4a1700
        if real and rnd.random() < 0.6:
            out.append(check())
        for p in range(2) if rnd.random() < 0.7 else ():
            a = PROFILE + 0x1BC + 16 * p
            g = e.r(a, 16)
            d = any(g)
            r = e.call(0x4796E0, eax=p, edx=a if d else 0).eax
            out.append(f"attach {p} {g.hex() if d else '-'} {r}")
        xin.clear()
        keys[:] = bytes(256)
        e.w(0x8B3000, bytes(512))
        some = (
            contexts
            if rnd.random() < 0.6 or "race1" not in contexts
            else ("race1", "race2")
        )
        name = rnd.choice(some)
        context(name)
        out.append(f"context {name}")
        down = set()
        for n in range(24):
            now[0] += rnd.choice((16, 17, 33, 60, 150))
            r = rnd.random()
            if n and r < 0.05:
                name = rnd.choice(contexts)
                context(name)
                out.append(f"context {name}")
            elif n and r < 0.08:
                p, d = rnd.randrange(2), rnd.choice([*devices, None])
                g = e.alloc(16)
                e.w(g, d.guid if d else bytes(16))
                got = e.call(0x4796E0, eax=p, edx=g if d else 0).eax
                out.append(f"attach {p} {d.guid.hex() if d else '-'} {got}")
            elif n and real and r < 0.09:
                out.append(check())
            focus[0] = int(rnd.random() < 0.94)
            w32(0x5878AC, focus[0])
            clicks[0] = rnd.randrange(1, 4) if rnd.random() < 0.15 else 0
            if name in page and rnd.random() < 0.3:
                down ^= {0x1C}
            for _ in range(rnd.randrange(3)):
                down ^= {rnd.choice(KEYS if rnd.random() < 0.93 else MODIFIERS)}
            if rnd.random() < 0.1:
                down.clear()
            keys[:] = bytes(0x80 if k in down else 0 for k in range(256))
            race = rnd.random() < 0.5
            w32(SESSION, session if race else 0)
            state = []
            for d in devices:
                if d.xinput is not None:
                    s = (
                        random_xinput(xin.get(d.xinput))
                        if rnd.random() < 0.7
                        else xin.get(d.xinput)
                    )
                    xin.pop(d.xinput, None)
                    if s:
                        xin[d.xinput] = s
                    state.append(s.hex() if s else "-")
                else:
                    if rnd.random() < 0.6:
                        joys[d.object] = random_joy(d, joys[d.object])
                    s = joys[d.object]
                    if s is None:
                        state.append("-")
                    else:
                        b = sum(1 << i for i in range(128) if s[0x30 + i])
                        state.append(
                            ",".join(map(str, struct.unpack_from("<9i", s))) + f",{b:x}"
                        )
            calls.clear()
            e.wf32(0x590784, 5.0)
            e.wf32(0x5879F4, 0.25)
            e.call(0x477EC0)
            idle = e.rf32(0x590784)
            k = "".join(f"{x:02x}" for x in sorted(down)) or "-"
            out.append(
                f"pass {now[0]} {int(race)} {focus[0]} {clicks[0]} {k} {' '.join(state)} = {' '.join(calls)} {idle}"
            )
            if name in page and any(c.startswith("select") for c in calls):
                page_accept()
        e.restore()
        w32(SESSION, session)
    focus[0], clicks[0] = 1, 0
    w32(0x5878AC, 1)
    return out


def table(p, places=range(10)):
    """The sets that are not empty, without the number that the original leaves unset in copied axis entries."""
    text = []
    for i in places:
        b = e.r(set_of(p, i), 500)
        if any(b):
            entries = []
            for k in range(20):
                x = list(struct.unpack_from("<6I", b, 0x14 + 24 * k))
                if x[0] == 2 and x[1] < 8:
                    x[2] = 0
                if any(x):
                    entries.append(f"{k}:" + ":".join(map(str, x[:5])))
            text.append(f"{i}/{u(set_of(p, i))}/{b[4:20].hex()}/" + ",".join(entries))
    return " ".join(text) or "-"


def rebind():
    out = [
        "# Captured controls stored by 0x4966e0, then 0x4a1700(6) as the page does, the set found and the conflicts of 0x4ca100.",
        "# start device kind guid product .. | profile .. | bind player action control-device control key value = sounds count set-found conflicts | table",
        "# choose player device-index type = type mapping | bind shows the changed set only, table all sets of a player | texts player = rows (0x4c9f50)",
    ]
    e.hook(0x4C9F50, lambda e: None)
    painted = []

    def paint(e):
        painted.append(e.reg("eax"))

    widget = e.alloc(64)
    w32(widget, 0)
    old = u(0x8CAA10)
    for case in range(max(6, opt.cases // 3)):
        e.save()
        out.append(f"case {case}")
        devices = [Device(0), Device(1), Device(), Device()]
        e.w(SLOTS, bytes(STRIDE * 8))
        for i, d in enumerate(devices):
            d.install(i)
            out.append(d.text())
        w32(0x8B67D4, 4)
        clear_users()
        for p in range(2):
            profile(p, 0x1AC, 1)
            profile(p, 0x1B4, p + 1)
            e.w(PROFILE + 0x1BC + 16 * p, bytes(16))
        w32(0x594BA4, 4)
        lst = e.alloc(0x50 * 4)
        for i, d in enumerate(devices):
            e.w(lst + 0x50 * i, d.guid)
        w32(0x594BA0, lst)
        ev = e.alloc(0x1C)
        for _ in range(60):
            p = rnd.randrange(2)
            r = rnd.random()
            if r < 0.16:
                # the values of the device page: device index, then type (0x49e380)
                e.hook(0x49C9A0, lambda e, p=p: p)
                for f in (0x49C190, 0x49CA30):
                    e.hook(f, lambda e: None)
                i = rnd.randrange(-1, 4)
                kind = 1 if i < 0 else rnd.choice((2, 3))
                msg = e.alloc(8 + 0x50 * 2)
                w32(msg + 4, 2)
                vals = {msg + 8: i & 0xFFFFFFFF, msg + 8 + 0x50: kind}
                w32(msg + 8, 0xB)
                w32(msg + 8 + 0x50, 0x13)
                e.hook(0x4A6210, lambda e, vals=vals: vals[e.reg("eax")])
                e.call(0x49E380, eax=msg)
                del e.hooks[0x49C9A0]
                out.append(
                    f"choose {p} {i} {kind} = {u(PROFILE + 0x1AC + 4 * p)} {u(PROFILE + 0x1B4 + 4 * p)}"
                )
                out.append(f"texts {p} = {page_texts(p)}")
                continue
            action = rnd.choice(ACTIONS)
            r = rnd.random()
            if r < 0.4:
                c = (0, 0, rnd.randrange(1, 256), 1.0)
            elif r < 0.6:
                c = (2, rnd.randrange(8), 0, rnd.random())
            elif r < 0.7:
                c = (2, 8, 0, rnd.choice((0.0, 9000.0, 18000.0, 27000.0, -1.0)))
            else:
                c = (2, 9, rnd.randrange(6), 1.0)
            w32(ev, p, 1 if c[1] > 7 or c[0] == 0 else 0, c[0], c[1], c[2], 0, 0)
            e.wf32(ev + 0x14, c[3])
            snd.clear()
            e.call(0x4966E0, eax=p, edx=action, ebx=ev)
            e.call(0x4A1700, eax=p, edx=6)
            found = struct.unpack("<i", struct.pack("<I", e.call(0x496920, eax=p).eax))[
                0
            ]
            place = found if found >= 0 else e.call(0x496900, eax=p).eax
            conflicts = "-"
            if place < 10:
                painted.clear()
                ws = [e.alloc(16) for _ in range(11)]
                for i, x in enumerate(ws):
                    w32(x, 0)
                    w32(0x8DB1A4 + 4 * i, x)
                w32(0x8CAA10, stub_paint)
                e.hook(stub_paint, paint, pop=4)
                e.call(0x4CA100, eax=p, edx=place, ebx=6)
                w32(0x8CAA10, old)
                # every row is painted once at first, a row in conflict again
                rows = sorted(
                    {ws.index(x) for x in set(painted) if painted.count(x) > 1}
                )
                conflicts = f"{u(0x5920A0)}:" + ",".join(
                    str(u(0x592044 + 4 * r)) for r in rows
                )
            out.append(
                f"bind {p} {action} {c[0]} {c[1]} {c[2]} {u(ev + 0x14):08x} = {len(snd)} {u(COUNT + 4 * p)} {found} {conflicts} | {table(p, [place]) if place < 10 else '-'}"
            )
            if rnd.random() < 0.3:
                out.append(f"texts {p} = {page_texts(p)}")
        out += [f"table {p} {table(p)}" for p in range(2)]
        e.restore()
    return out


shown = []


def wide(a):
    return e.r(a, 160).decode("utf-16-le", "replace").split("\0")[0]


def printed(e):
    """swprintf(buffer, size, format, x) with %s or %d; a text of the language file is its number"""
    to, _, form, x = stack(e, 0, 4)
    form = wide(form)
    if "%d" in form:
        text = form.replace("%d", str(x - 2**32 if x >> 31 else x))
    else:
        text = f"text:{x & 0xFFFF:x}" if x >> 24 == 0x7E else wide(x)
    e.w(to, text.encode("utf-16-le") + b"\0\0")
    return 0


STUB_TEXT = stub(lambda e: shown.append((e.reg("eax"), wide(e.reg("edx")))))
STUB_NONE = stub(lambda e: None)


def page_texts(p):
    """0x4c9f50 for a player: the last text that each row gets"""
    keep = dict(e.hooks)
    old = u(0x8CAC30), u(0x8CAEB0)
    del e.hooks[0x4C9F50]
    e.hook(0x49C9A0, lambda e: p)
    e.hook(0x401B80, printed)
    e.hook(0x4F9630, lambda e: 0x7E000000 | e.reg("eax"))
    for f in (0x4A2F90, 0x4CA100):
        e.hook(f, lambda e: None)
    rows = [e.alloc(16) for _ in range(11)]
    for i, a in enumerate(rows):
        w32(a, 0)
        w32(0x8DB1A4 + 4 * i, a)
        w32(0x8DB1D0 + 4 * i, a)
    w32(0x8CAC30, STUB_TEXT)
    w32(0x8CAEB0, STUB_NONE)
    shown.clear()
    e.call(0x4C9F50)
    w32(0x8CAC30, old[0])
    w32(0x8CAEB0, old[1])
    e.hooks.clear()
    e.hooks.update(keep)
    texts = dict(shown)
    return "/".join(texts[a] for a in rows[1:])


stub_paint = stub(lambda e: None, 1)


def feedback():
    out = [
        "# Vibration and wheel force: 0x497db0, 0x497e50, 0x497eb0, 0x497ed0, 0x498510, 0x479210 with the plugin's effect object.",
        "# device .. | on player on force-setting type control | start player id loop = ok | stop player id | scale player id bits",
        "# wheel player bits ms | pass dt humans = out0 out1 | then on every line the device values: slot:magnitude (joystick) or index:motor (XInput)",
    ]
    e.hook(0x498010, lambda e: None)
    e.hook(0x49C660, lambda e: 3)
    e.hook(0x524680, lambda e: 1)
    session = u(SESSION)
    w32(u(session + 4) + 0x50, 0)
    car = u(u(u(session + 4) + 0x1B4) + 4)
    second = e.alloc(8)
    body2 = e.alloc(0x400)
    w32(second + 4, body2)
    w32(u(session + 4) + 0x1B8, second)
    for case in range(max(6, opt.cases // 5)):
        e.save()
        eff.clear()
        level = {}
        out.append(f"case {case}")
        devices = [Device(0), Device()] if rnd.random() < 0.7 else [Device(), Device(0)]
        e.w(SLOTS, bytes(STRIDE * 8))
        for i, d in enumerate(devices):
            d.install(i)
            out.append(d.text())
        w32(0x8B67D4, 2)
        for p in range(2):
            e.w(PROFILE + 0x1BC + 16 * p, devices[p].guid)
            e.call(0x4796E0, eax=p, edx=PROFILE + 0x1BC + 16 * p)
            profile(p, 0x168, 1)
        bump[0] = 0
        e.call(0x497A50)
        w32(0x8D8C20, 1, 1)
        w32(0x59078C, 0)
        e.w(0x8B6750, bytes(8))
        e.w(0x8B6790, bytes(8))
        handles = {}

        def line(s, level=level, devices=devices):
            for i, a, b in motors:
                assert a == b
                level[i] = a
            motors.clear()
            text = []
            for d in devices:
                v = (
                    level.get(d.xinput, 0)
                    if d.xinput is not None
                    else eff.get(d.effect, 0)
                )
                text.append(str(v))
            out.append(f"{s} ; {' '.join(text)}")

        def enable():
            p, on = rnd.randrange(2), rnd.random() < 0.8
            ff, kind = rnd.random() < 0.85, rnd.choice((1, 2, 2, 3, 3))
            control = rnd.choice((5, 5, 5, 5, 6, 1))
            profile(p, 0x170, int(ff))
            profile(p, 0x1AC, kind)
            w32((car if p == 0 else body2) + 0x11C, control)
            e.call(0x498510, eax=p, edx=int(on))
            line(f"on {p} {int(on)} {int(ff)} {kind} {control}")

        enable()
        enable()
        dt = rnd.choice((1 / 60, 0.0166, 1 / 30, 0.1))
        for _ in range(160):
            r = rnd.random()
            if r < 0.02:
                enable()
            elif r < 0.17:
                p, i = rnd.randrange(2), rnd.randrange(1, 11)
                loop = int(i in (4, 5, 6, 8, 9))
                h = e.call(0x497DB0, eax=p, edx=i, ebx=loop).eax
                if h and loop:
                    handles[p, i] = h
                line(f"start {p} {i} {loop} = {int(h != 0)}")
            elif r < 0.22 and handles:
                p, i = rnd.choice(sorted(handles))
                e.call(0x497E50, eax=handles.pop((p, i)))
                line(f"stop {p} {i}")
            elif r < 0.35 and handles:
                p, i = rnd.choice(sorted(handles))
                s = rnd.choice((0.0, 0.3, 0.6, 1.0, rnd.random()))
                e.call(0x497EB0, eax=handles[p, i], stack=[e.f(s)])
                line(f"scale {p} {i} {e.f(s):08x}")
            elif r < 0.5:
                now[0] += rnd.choice((8, 16, 17, 40, 110))
                p, f = rnd.randrange(2), rnd.uniform(-1, 1)
                e.call(0x479210, eax=p, stack=[e.f(f)])
                line(f"wheel {p} {e.f(f):08x} {now[0]}")
            else:
                if rnd.random() < 0.05:
                    dt = rnd.choice((1 / 60, 0.0166, 1 / 30, 0.1))
                e.wf32(0x5879F4, dt)
                players[0] = rnd.choice((1, 2, 2))
                e.call(0x497ED0)
                a, b = u(0x8D8C68, 2)
                line(f"pass {u(0x5879F4):08x} {players[0]} = {a:08x} {b:08x}")
        e.restore()
    return out


def tables():
    """The lists that 0x495ad0 made, the handler table, the names of the controls, and calls of the calibration page's 0x479920."""
    out = [
        "# list number: action device control key | handlers action: slots | key, pad: names | travel: raw = slider min max now"
    ]
    for c in range(7):
        p = u(0x8D8BF0 + 4 * c)
        while p:
            x = u(p, 6)
            out.append(f"list {c} {x[4]} {x[0]} {x[1]} {x[2]}")
            p = x[5]
    for a in range(1, 22):
        out.append(
            f"handlers {a} " + "".join("01"[h != 0] for h in u(0x8D8A20 + 20 * a, 5))
        )
    said = []

    def said_too(e):
        printed(e)
        said.append(wide(stack(e, 0)))
        return 0

    e.hook(0x401B80, said_too)
    e.hook(0x4F9630, lambda e: 0x7E000000 | e.reg("eax"))
    buffer = e.alloc(128)
    for key in range(256):
        said.clear()
        e.call(0x4CA610, eax=key, edx=buffer, ebx=32)
        out.append(f"key {key} {said[-1]}")
    for control in range(10):
        for number, value in ((0, 0.0), (6, 9000.0), (127, -1.0), (3, 31500.7)):
            said.clear()
            e.call(
                0x4CB150,
                eax=buffer,
                edx=32,
                ebx=control,
                ecx=number,
                stack=[e.f(value)],
            )
            out.append(f"pad {control} {number} {e.f(value):08x} {said[0]}")
    d = Device()
    d.install(0)
    lo, hi, value = e.alloc(16), e.alloc(16), e.alloc(16)
    for _ in range(40):
        axis = rnd.randrange(6)
        w32(lo, 99999)
        e.w(hi, struct.pack("<i", -99999))
        out.append("travel")
        for _ in range(8):
            raw = rnd.choice((rnd.randint(-40000, 70000), rnd.randint(-5, 5), 32767))
            state = bytearray(0x110)
            struct.pack_into("<i", state, 4 * axis, raw)
            joys[d.object] = bytes(state) if rnd.random() < 0.95 else None
            v = e.call(0x479920, eax=0, edx=axis, ebx=lo, ecx=hi, stack=[value]).st0
            n = struct.unpack("<3i", e.r(lo, 4) + e.r(hi, 4) + e.r(value, 4))
            shown = "-" if joys[d.object] is None else raw
            out.append(f"read {shown} = {e.f(v):08x} {n[0]} {n[1]} {n[2]}")
    return out


for name, make in (
    ("passes", passes),
    ("capture", capture),
    ("rebind", rebind),
    ("feedback", feedback),
    ("tables", tables),
):
    lines = make()
    path = f"{opt.out}/input_{name}.txt"
    os.makedirs(opt.out, exist_ok=True)
    with open(path, "w") as f:
        f.write("\n".join(lines) + "\n")
    print(path, len(lines), "lines", os.path.getsize(path), "bytes")
