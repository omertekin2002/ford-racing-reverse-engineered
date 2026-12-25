#!/usr/bin/env python3
# ruff: noqa: B007, B023, E402, E731, E741, F403, F405
"""Runs the original's loaders of the text files (fr3.exe with the plugin's patches, in the emulator) on every shipped file and
writes what they put into memory as test data for rust/crates/fr3-formats (tests/data).

  ~/.local/share/fr3-tools/venv/bin/python formats-content_dump.py [part...]      parts: see PARTS at the end; none = all

The code comes from the clean race snapshot (artifacts/reference/work/numeric-oracle/snapA). Files, allocation and the assertion
are replaced: an assertion of the original ends the run with its message. Text keys are kept as pointers to their names."""

import os
import re
import struct
import sys
import zlib

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
from emu import Emu
from unicorn.x86_const import *

SNAP = R + "/artifacts/reference/work/numeric-oracle/snapA"
OUT = R + "/rust/crates/fr3-formats/tests/data/"
GAME = R + "/game/"
DISK = 0xD0000000
SESSION = DISK + 0xFF0000


def index():
    out = {}
    for d, _, files in os.walk(GAME):
        for f in files:
            p = os.path.join(d, f)
            out[os.path.relpath(p, GAME).upper()] = p
    return out


FILES = index()


def path(p):
    return p.replace("\\", "/").upper().lstrip("/")


def read(p):
    """The unpacked content of a file, None when there is none."""
    f = FILES.get(path(p))
    if f is None:
        return None
    b = open(f, "rb").read()
    if len(b) > 6 and b[4] == 0x78 and (b[4] * 256 + b[5]) % 31 == 0:
        try:
            u = zlib.decompress(b[4:])
            if len(u) == struct.unpack("<I", b[:4])[0]:
                return u
        except zlib.error:
            pass
    return b


class Refused(Exception):
    """The original stops at this file."""


class Original(Emu):
    def __init__(e):
        super().__init__(SNAP)
        e.opened = []
        e.hook(0x401880, Original.open)
        e.hook(0x401890, lambda e: None)
        e.hook(0x40B8B0, lambda e: int(path(e.string(e.reg("eax"))) in FILES))  # exists
        e.hook(0x40B6E0, lambda e: e.zero(e.reg("edx")))  # allocate
        e.hook(0x40B7A0, lambda e: None)  # free
        e.hook(0x40A640, Original.assertion)
        e.hook(0x42ECB0, Original.text_key)
        e.hook(0x4F7DD0, lambda e: None)  # log
        e.hook(0x401AE0, Original.sprintf)  # the C library's own does not run in the emulator
        e.flat_segments()
        e.start = e.heap
        e.disk = DISK
        e.u.mem_map(DISK, 0x1000000)

    def flat_segments(e):
        """Descriptors for the segment registers: the C library (sscanf) saves and loads ES, which without a table turns the
        emulator's stack into a 16-bit one."""
        gdt = 0xCF000000
        e.u.mem_map(gdt, 0x1000)
        flat = lambda access: struct.pack("<HHBBBB", 0xFFFF, 0, 0, access, 0xCF, 0)
        e.u.mem_write(gdt, bytes(8) + flat(0x9B) + flat(0x93))
        e.u.reg_write(UC_X86_REG_GDTR, (0, gdt, 0x17, 0))
        e.u.reg_write(UC_X86_REG_CS, 8)
        for r in (UC_X86_REG_SS, UC_X86_REG_DS, UC_X86_REG_ES):
            e.u.reg_write(r, 16)

    def string(e, a, wide=False):
        b = e.r(a, 512)
        if wide:
            return b.decode("utf-16-le", "replace").split("\0")[0]
        return b.split(b"\0")[0].decode("latin1")

    def zero(e, n):
        a = e.alloc(n)
        e.w(a, bytes(n)) if n <= 4096 else e.u.mem_write(a, bytes(n))
        return a

    def open(e):
        name = e.string(e.reg("edx"))
        data = read(name)
        e.opened.append(path(name))
        if data is None:
            return 0
        # Files lie apart, so that the images hold only what the loaders make.
        f, a = e.disk, e.disk + 16
        e.disk += (len(data) + 63) & ~15
        e.u.mem_write(a, data + bytes(16))
        e.wu32(f, a, a, len(data), 0)
        return f

    def assertion(e):
        a, b, c, d = e.ru32(e.reg("esp") + 4, 4)
        raise Refused(f"assertion: {e.string(a)!r} {b:#x} {e.string(b) if 0x400000 < b < 0xf0000000 else ''!r} files {e.opened[-3:]} esp {e.reg('esp'):#x}")

    def text_key(e):
        a = e.alloc(80)
        e.w(a, e.string(e.reg("eax"), wide=True).encode() + b"\0")
        return a

    def sprintf(e):
        to, size, fmt = e.ru32(e.reg("esp") + 4, 3)
        args = iter(e.ru32(e.reg("esp") + 16, 16))

        def one(m):
            v = next(args)
            return e.string(v) if m[1] == "s" else str(v - (v >> 31 << 32)) if m[1] in "di" else f"{v:x}"

        t = re.sub(r"%(?:0?\d*)([sdixX])", one, e.string(fmt)).encode("latin1")[: size - 1] + b"\0"
        e.w(to, t)
        return len(t) - 1

    def text(e, s):
        a = e.alloc(len(s) + 1)
        e.w(a, s.encode() + b"\0")
        return a

    def reset(e):
        """Gives the allocated memory back."""
        e.heap = e.start
        e.disk = DISK


class Image:
    """A file for fr3_base::mem::Image: named states, each complete."""

    def __init__(i):
        i.states = []

    def state(i, name, e, ranges):
        seg = []
        for a, n in sorted(ranges):
            seg.append((a, e.r(a, n)))
        i.states.append((name, seg))

    def save(i, name):
        out = b"FR3MEM1\0" + struct.pack("<I", len(i.states))
        for n, seg in i.states:
            out += struct.pack("<I", len(n)) + n.encode() + struct.pack("<I", len(seg))
            out += b"".join(struct.pack("<II", a, len(x)) + x for a, x in seg)
        os.makedirs(OUT, exist_ok=True)
        with open(OUT + name, "wb") as f:
            f.write(struct.pack("<I", len(out)) + zlib.compress(out, 9))
        print(name, [n for n, _ in i.states][:8], len(i.states), os.path.getsize(OUT + name), "bytes")


# The globals of the database lists.
LISTS = (0x594C78, 0x600)


def cars(e):
    """0x51dbe0: all databases, one image."""
    e.reset()
    e.wu32(0x594CB0, 1)  # number of the next competition, as at the start of the program
    for f in (0x51DC80, 0x51EBD0, 0x51FE30, 0x5206B0, 0x520BA0, 0x5215D0, 0x521BD0, 0x5224E0, 0x5218A0, 0x522ED0, 0x523440, 0x521160, 0x51EE10, 0x51FAD0, 0x523AB0):
        e.call(f, max_insn=2_000_000_000)
        print(hex(f), e.opened[-1])
    e.call(0x4D1600)  # DIFFMULT, then the time targets of the tracks
    e.call(0x4D1790, max_insn=10**9)
    e.u.mem_write(0x8F90F8, bytes(0xC0))
    e.call(0x51D050)  # volumes
    e.u.mem_write(0x8D8C74, bytes(0xF4 * 11))
    e.call(0x497B30)  # vibration
    session = e.zero(8)
    e.wu32(session + 4, SESSION)
    e.u.mem_write(SESSION, bytes(0x400))
    e.hook(0x49C5A0, lambda e: 0)  # no mode, so no tuning
    e.hook(0x4EC3A0, lambda e: None)
    e.call(0x4EBF00, eax=session)
    world = e.zero(8)
    e.wu32(world + 4, SESSION + 0x200)
    e.call(0x4D2310, eax=world)
    i = Image()
    n = e.heap - e.start
    i.state("start", e, [(e.start, n), LISTS, (0x8F9574, 45 * 0x24), (0x8DB6E8, 0x60), (0x8F90F8, 0xC0), (0x8D8C74, 0xF4 * 11), (SESSION, 0x400)])
    i.save("databases.bin")


def bits(e, a, n=1):
    return " ".join(f"{x:08x}" for x in (e.ru32(a, n) if n > 1 else [e.ru32(a)]))


def fnv(text):
    h = 0xCBF29CE484222325
    for c in text.encode("latin1"):
        h = (h ^ c) * 0x100000001B3 & (1 << 64) - 1
    return h


class Report:
    """What a loader hands on, one line per call; kept as the number of lines and a hash per file. The Rust test writes the same
    lines. `formats-content_dump.py PART FILE` prints them."""

    def __init__(r):
        r.files = []
        r.lines = None

    def begin(r, name):
        r.lines = []
        r.files.append((name, r.lines))

    def add(r, *words):
        r.lines.append(" ".join(str(w) for w in words))

    def save(r, name):
        for f, l in r.files:
            if f in sys.argv:
                print(f, *l, sep="\n")
        with open(OUT + name, "w") as o:
            for f, l in r.files:
                o.write(f"{f} {len(l)} {fnv(chr(10).join(l)):016x}\n")
        print(name, len(r.files), "files", sum(len(l) for _, l in r.files), "lines")


def signed(x):
    return x - (x >> 31 << 32)


def names(folder):
    return sorted(f[len(folder) : -4] for f in FILES if f.startswith(folder) and f.endswith(".DAT") and "/" not in f[len(folder) :])


def races(e):
    """0x526990 on every race file, token file, gate file and cone file."""
    r = Report()
    stack = lambda e, n: e.ru32(e.reg("esp") + 4 + 4 * n)

    def participant(e):  # name EDX, control EBX, player ECX, team on the stack; the caller writes the livery to +0x4c
        r.add("car", e.string(e.reg("edx")), e.reg("ebx"), signed(e.reg("ecx")), stack(e, 0))
        return e.zero(0x80)

    def pop(f, n):
        f.pop = n
        return f

    e.hook(0x525AE0, lambda e: r.add("track", e.string(e.reg("edx"))))
    e.hook(0x525AF0, lambda e: r.add("mode", e.reg("edx")))
    e.hook(0x525B00, lambda e: r.add("difficulty", e.reg("edx")))
    e.hook(0x525B10, lambda e: r.add("laps", e.reg("edx")))
    e.hook(0x525CA0, participant, 4)
    e.hook(0x525DA0, lambda e: r.add("bonus", e.reg("edx"), f"{stack(e, 0):08x} {stack(e, 1):08x}"), 8)
    e.hook(0x525DF0, lambda e: r.add("cone", bits(e, e.reg("edx"), 3), f"{stack(e, 0):08x}"), 4)
    e.hook(0x525E50, lambda e: r.add("trigger", e.reg("edx"), f"{stack(e, 0):08x} {stack(e, 1):08x} {stack(e, 2):08x}"), 12)
    e.hook(0x51F620, lambda e: e.zero(0x1BC))  # the car: only its first livery is read
    for folder in ("GAMEPLAY/", "BONUS/", "GATE/MAIN/", "CONES/"):
        for n in names("DATA/ASCII/" + folder):
            if n == "RULES":
                continue
            e.reset()
            r.begin(folder + n)
            try:
                e.call(0x526990, eax=e.zero(0x400), edx=e.text((folder + n).replace("/", "\\")), ebx=0, max_insn=10**9)
            except Refused:
                r.lines[:] = ["refused"]
    r.save("races.txt")


def lines(e):
    """0x5283c0: the racing lines. The ground is left out (y is not compared), and so is the camber."""
    r = Report()
    e.hook(0x4676B0, lambda e: 0)
    e.hook(0x529E10, lambda e: None)
    for n in names("DATA/ASCII/TRACKS/") + ["NO_SUCH_TRACK"]:
        e.reset()
        r.begin(n)
        e.call(0x5283C0, eax=e.text(n), max_insn=2 * 10**9)
        t = e.ru32(0x8F9E30)
        r.add(bits(e, t + 0x14, 3), bits(e, t + 0x40, 11), bits(e, t + 0x70, 7), bits(e, t + 0x90), *(e.ru32(t + o) for o in (0x94, 0x98, 0x9C)), signed(e.ru32(t + 0xA4)))
        p = e.ru32(t, 13)
        for k in range(e.ru32(t + 0x94)):
            cell = lambda a: e.ru32(a + 16 * k, 3)
            a, b, c = cell(p[0]), cell(p[1]), cell(p[2])
            r.add(*(f"{x:08x}" for x in (a[0], a[2], *b, *c)), *(bits(e, p[o] + 4 * k) for o in (9, 10, 11, 12)))
        for o, n in ((3, 0x98), (4, 0x9C)):
            for k in range(e.ru32(t + n)):
                r.add(*(f"{e.ru32(p[o] + 16 * k + d):08x}" for d in (0, 8)))
    r.save("lines.txt")


def configs(e):
    """0x462600 on every configuration, and on a track without one."""
    r = Report()
    e.hook(0x45DCB0, lambda e: e.text("3DDATA\\TRACKS"))
    for n in sorted(f[len("3DDATA/TRACKS/CONFIGS/") : -4] for f in FILES if f.startswith("3DDATA/TRACKS/CONFIGS/") and f.endswith(".CFG")) + ["FUKUOKA"]:
        e.reset()
        r.begin(n)
        e.call(0x462600, eax=e.text(n), max_insn=10**8)
        r.add(bits(e, 0x894E1C, 7), bits(e, 0x894E38))
    r.save("configs.txt")


def sounds(e):
    """The three sound files of every listed track, and SND_TRKS.DAT."""
    r = Report()
    stack = lambda e, n: e.ru32(e.reg("esp") + 4 + 4 * n)
    sample = [""]

    def find(e):
        sample[0] = e.string(e.reg("edx"))
        return 1

    e.hook(0x4DACF0, find)
    e.hook(0x474880, lambda e: 1)
    animated = e.zero(17 * 40)
    for k in range(17):
        e.wu32(animated + 40 * k, k)
    e.hook(0x45E670, lambda e: animated)
    e.hook(0x45E660, lambda e: 17)

    def static(e):  # EDX -> sample, EBX loop, ECX -> position; stack: progress, volume, min, max, play type ...
        r.add("static", sample[0], e.reg("ebx"), bits(e, e.reg("ecx"), 3), " ".join(f"{stack(e, k):08x}" for k in range(7)))

    e.hook(0x4DAF60, static, 28)
    e.hook(0x4DAF20, lambda e: r.add("animated", sample[0], e.ru32(e.reg("ebx")), " ".join(f"{stack(e, k):08x}" for k in range(4))), 16)
    e.hook(0x4DB1C0, lambda e: r.add("reverb", bits(e, e.reg("edx"), 3), f"{stack(e, 0):08x}"), 4)
    e.start = e.heap
    for f in sorted(FILES):
        m = re.fullmatch(r"DATA/ASCII/(SOUND/\w+/\w+/(STATIC|ANIMATED|REVERB)).DAT", f)
        if not m:
            continue
        e.reset()
        r.begin(m[1])
        entity, data = e.zero(16), e.zero(64)
        e.wu32(entity + 4, data)
        e.wu32(data + 12, {"REVERB": 1, "ANIMATED": 2, "STATIC": 3}[m[2]])
        e.call(0x4DB8C0, eax=entity, edx=e.text(m[1].replace("/", "\\")), max_insn=10**9)
    r.save("sounds.txt")


def cameras(e):
    """0x4e4770 and 0x4e4800. The objects are blocks of our own; the values given to them are read back after each camera."""
    r = Report()
    made = []

    def create(e):  # subtype EDX
        c, data = e.zero(8), e.zero(0x200)
        e.wu32(c, 3, data)
        e.w(data, b"\xaa" * 0x200)
        e.wu32(data + 0xC, e.reg("edx"))
        for o in (0xE4, 0xE8):
            b = e.zero(0x40)
            e.w(b, b"\xaa" * 0x40)
            e.wu32(data + o, b)
        made.append([c, data, 0])
        return c

    def mounting(e):
        m, data = e.zero(8), e.zero(0x200)
        e.wu32(m, 9, data)
        e.w(data, b"\xaa" * 0x200)
        for o in (0xA8, 0xAC, 0xB0, 0xB4, 0xC4):
            b = e.zero(0x40)
            e.w(b, b"\xaa" * 0x40)
            e.wu32(data + o, b)
        made[-1][2] = data
        return m

    e.hook(0x4D2960, create)
    e.hook(0x4D6220, mounting)
    e.hook(0x4D2E00, lambda e: None)  # reset of the shake blocks, which follows their allocation
    e.hook(0x4D6480, lambda e: None)
    e.hook(0x4D4EA0, lambda e: e.wu32(made[-1][1] + 0xF4, *e.ru32(e.reg("edx"), 6)))
    camera_of = e.alloc(16)
    e.hook(camera_of, lambda e: made[-1][0])
    e.wu32(0x8DE8CC + 9 * 0x68, camera_of)
    r.begin("CAMERAS")
    e.call(0x4E4770, eax=e.zero(8), edx=e.text("cameras\\cameras"), max_insn=10**9)
    fresh = lambda v: ["-" if x == 0xAAAAAAAA else f"{x:08x}" for x in v]
    for c, d, m in made:
        word = lambda *o: fresh(e.ru32(d + x) for x in o)
        r.add("camera", *word(0xC, 0xAC), e.string(d + 0x134), *word(0xA8, 0x10C, 0xC0, 0xC4, 0x124, 0x128, 0x12C, 0xB0, 0xCC, 0xD0, 0xFC, 0x100, 0x104, 0x108))
        r.add("type", *fresh(e.ru32(e.ru32(d + 0xE4), 1) for _ in "x"), *fresh(e.ru32(e.ru32(d + 0xE8), 4)))
        for o, at in ((0xB8, d), (0xBC, m)):
            p = e.ru32(at + o)
            if p != 0xAAAAAAAA:
                r.add("shake", e.ru32(p + 0x14) & 1, *(f"{e.ru32(p + x):08x}" for x in (0xC, 0, 8, 0x10)))
        r.add("mounting", *fresh(e.ru32(m + 0xCC, 3)))
        if e.ru32(m + 0xA4) != 0xAAAAAAAA:
            for k in range(e.ru32(m + 0xA4)):
                a = e.ru32(m + 0xC8) + 0x24 * k
                r.add("scale", e.string(a), bits(e, a + 0x20))
        for o, n in ((0xA8, 4), (0xAC, 7), (0xB0, 1), (0xB4, 5), (0xC4, 2)):
            b = fresh(e.ru32(e.ru32(m + o), n)) if n > 1 else fresh([e.ru32(e.ru32(m + o))])
            if set(b) != {"-"}:
                r.add("block", f"{o:x}", *b)
    r.begin("CA_VPORT")
    director, data = e.zero(8), e.zero(0x200)
    e.wu32(director + 4, data)
    e.call(0x4E4800, eax=director, edx=e.text("cameras\\ca_vport"), max_insn=10**9)
    for config in (1, 2):
        block = e.ru32(data + 0xF8 + 4 * config)
        for shape in (1, 2):
            for players in (0, 1):
                for k in range(players + 1):
                    r.add(bits(e, block + 0x60 * shape + 0x30 * players + 0x18 * k, 6))
    r.save("cameras.txt")


def rewards(e):
    """0x498f90. Cars, competitions, modes and tracks are looked up by names, so their hooks keep the name."""
    r = Report()
    given = [None]
    keep = lambda e: (given.__setitem__(0, e.string(e.reg("eax"))), e.zero(16))[1]

    def number(e):  # finds the list node of a competition or mode by its record
        n = e.zero(16)
        e.wu32(n + 4, NAMED)
        return n

    NAMED = 0x4E414D45
    e.hook(0x51FDF0, keep)
    e.hook(0x521590, keep)
    e.hook(0x42F120, number)
    for f in (0x51F620, 0x523250):
        e.hook(f, lambda e: (keep(e), e.text("*"))[1])
    r.begin("REWARD")
    e.hook(0x498CE0, lambda e: (r.add("objective", e.string(e.reg("eax"))), 1)[1])
    show = lambda v: "current" if v == 0xFFFFFFFF else given[0] if v in (NAMED, 0x2A) else v

    def goal(e):
        if e.reg("eax") == 0:
            raise Refused("a goal without objective: the original reads address 0x40")
        a = [e.reg("edx"), e.reg("ebx"), e.reg("ecx"), e.ru32(e.reg("esp") + 4)]
        r.add("goal", a[0], *map(show, a[1:]))
        return 1

    goal.pop = 4
    e.hook(0x498DD0, goal, 4)
    e.hook(0x498E50, lambda e: (r.add("reward", e.reg("edx"), show(e.reg("ebx"))), 1)[1])
    e.hook(0x498EC0, lambda e: r.lines.__setitem__(-1, r.lines[-1] + f" block {e.ru32(e.reg('esp') + 8)}"))
    e.call(0x498F90, max_insn=10**9)
    r.save("rewards.txt")


def effects(e):
    """0x4699e0: the .PSE files of INCLUDE.INC; 0x469380: TRK_PART.TPE."""
    e.reset()
    e.u.mem_write(0x899330, bytes(0xF8 * 32))
    e.wu32(0x590648, 0)
    e.call(0x4699E0, eax=e.text("EFFECTS\\INCLUDE.INC"), max_insn=10**9)
    n = e.ru32(0x590648)
    i = Image()
    i.state("effects", e, [(0x899330, 0xF8 * n), (0x590648, 4)])
    # Track effects: 0xc0 bytes each at 0x897190, their number at 0x58fed0.
    e.call(0x469380, eax=e.text("DATA\\ASCII\\TRK_PART.TPE"), max_insn=10**9)
    m = e.ru32(0x58FED0)
    i.states[0][1].extend([(0x58FED0, e.r(0x58FED0, 4)), (0x897190, e.r(0x897190, 0xC0 * m))])
    i.save("effects.bin")


def models(e):
    """The TV cameras in the loaded models of the snapshot: the track's (0x45e5d0) and GENERIC_CAR's (0x43d660), with their curves
    and volumes."""
    r = Report()
    misc = e.call(0x517340).eax
    for name, shape in (("JAPBF", e.call(0x45E5D0).eax), ("GENERIC_CAR", e.call(0x43D660, eax=misc, edx=e.text("GENERIC_CAR")).eax)):
        r.begin(name)
        root, db = e.call(0x438810, eax=shape).eax, e.call(0x4387E0, eax=shape).eax
        for k in range(e.r(root + 0x10, 1)[0]):
            role, at = e.ru32(e.ru32(root + 0x2C) + 8 * k, 2)
            c = e.ru32(db + 0x24) + 0x68 * at
            r.add("camera", role >> 16, bits(e, c, 21))
            curves = e.ru32(c + 0x60)
            if curves:
                for j in range(e.ru32(curves)):
                    v = e.ru32(curves + 4) + 12 * j
                    n, _, _, channel = struct.unpack("<4H", e.r(v, 8))
                    keys = e.ru32(v + 8)
                    r.add("curve", channel, *(bits(e, keys + 0x34 * i, 2) for i in range(n)))
            volume = e.ru32(c + 0x54) >> 16
            if volume != 0xFFFF:
                n, p = e.ru32(e.ru32(db + 0x28) + 8 * volume, 2)
                for i in range(n):
                    r.add("volume", bits(e, p + 24 * i, 6))
    r.save("model_cameras.txt")


PARTS = {"models": models, "cars": cars, "effects": effects, "races": races, "lines": lines, "configs": configs, "sounds": sounds, "cameras": cameras, "rewards": rewards}


def main():
    for p in [p for p in sys.argv[1:] if p in PARTS] or PARTS:
        PARTS[p](Original())


if __name__ == "__main__":
    main()
