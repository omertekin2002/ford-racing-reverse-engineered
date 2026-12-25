#!/usr/bin/env python3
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

SNAP = R + "/artifacts/reference/work/numeric-oracle/snapA"
OUT = R + "/rust/crates/fr3-formats/tests/data/"
GAME = R + "/game/"
DISK = 0xD0000000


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
        e.start = e.heap
        e.disk = DISK
        e.u.mem_map(DISK, 0x1000000)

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
        raise SystemExit(f"assertion: {e.string(a)!r} {b:#x} {e.string(b) if 0x400000 < b < 0xf0000000 else ''!r} files {e.opened[-3:]} esp {e.reg('esp'):#x}")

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
    for f in (0x51DC80, 0x51EBD0, 0x51FE30, 0x5206B0, 0x520BA0, 0x5215D0, 0x521BD0, 0x5224E0, 0x5218A0, 0x522ED0, 0x523440, 0x521160, 0x51EE10, 0x51FAD0, 0x523AB0):
        e.call(f, max_insn=2_000_000_000)
        print(hex(f), e.opened[-1])
    i = Image()
    n = e.heap - e.start
    i.state("start", e, [(e.start, n), LISTS, (0x8F9574, 45 * 0x24)])
    i.save("databases.bin")


PARTS = {"cars": cars}


def main():
    e = Original()
    for p in sys.argv[1:] or PARTS:
        PARTS[p](e)


if __name__ == "__main__":
    main()
