#!/usr/bin/env python3
"""Test data of the Rust UI engine (rust/crates/fr3-ui/tests/ui-engine*.rs), made by the original code under emu.py on
artifacts/reference/snap_race0. Nothing but memory allocation, file reading, sound and the three draw functions is replaced.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-engine_port.py scripts|frames [FILTER]

scripts: every .UI file parsed by 0x47dac0. One line per object: number, type, parent, id, text, then the data words that differ from
         the type's template as offset=value.
frames:  sequences of calls (lines "> ...", see OPS) and what the engine drew after them, one line per primitive."""

import os
import re
import struct
import sys
import zlib

H = os.path.dirname(os.path.abspath(__file__))
R = os.path.realpath(H + "/../../..")
sys.path.insert(0, H + "/..")
from emu import Emu
from unicorn import UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EIP, UC_X86_REG_ESP

DATA = R + "/rust/crates/fr3-ui/tests/data"
SIZE = {1: 0x1A4, 2: 0x11C, 3: 0x1B8, 4: 0x150, 5: 0x16C, 6: 0x1A8, 7: 0x1A8}
TPL = {1: 0x8B84F4, 3: 0x8B84FC, 4: 0x8B84F8, 5: 0x8B84F0, 6: 0x8B8500, 7: 0x8B8504}
# links, user pointer, id: shown in their own way
SKIP = {0x90, 0x94, 0x98, 0x9C, 0xA0, 0xB8}
TEXT = {1: 0x15C, 3: 0x15C, 6: 0x15C, 7: 0x15C, 5: 0x14C}
LINKS = (0x1A4, 0x1A8, 0x1AC, 0x1B0)
TEXTURE = {1: (0x164, 0x168, 0x16C), 3: (0x164, 0x168, 0x16C), 6: (0x164, 0x168, 0x16C), 7: (0x164, 0x168, 0x16C), 4: (0x128, 0x12C, 0x130)}


class Ui:
    def __init__(s, size=(640, 480)):
        e = s.e = Emu(R + "/artifacts/reference/snap_race0")
        assert e.fpcw == 0x1E7F  # the control word of the game
        s.u = lambda a: struct.unpack("<I", e.r(a, 4))[0]
        s.size = size
        e.hook(0x401880, s.open)
        e.hook(0x401890, lambda e: 0)
        e.hook(0x40B6E0, lambda e: s.malloc(e.reg("edx")))
        e.hook(0x40B7A0, lambda e: 0)
        s.out = []
        s.sounds = []
        # message texts of the original's own complaints
        e.hook(0x40A580, lambda e: 0)
        e.hook(0x40A640, lambda e: 0)
        e.hook(0x40A4E0, lambda e: 0)
        e.hook(0x51CE00, lambda e: s.out.append(f"sound {e.reg('eax')}"))
        e.hook(0x47BC10, lambda e: 0)
        s.set_size(*size)
        # the snapshot is of a race, which has thrown the pixels of most menu pictures away; in the menus all are there
        for i in range(1, s.u(0x59085C)):
            e.u.mem_write(s.u(s.u(0x590854) + 4 * i) + 0x40, struct.pack("<I", 4))

    def set_size(s, w, h):
        s.size = (w, h)
        e = s.e
        for a in (0x5B34A4,):
            e.u.mem_write(a, struct.pack("<II", w, h))
        e.hook(0x418150, lambda e: w)
        e.hook(0x418170, lambda e: h)

    def malloc(s, n):
        a = s.e.alloc(n)
        s.e.u.mem_write(a, bytes(n))
        return a

    def open(s, e):
        p = s.astr(e.reg("edx")).replace("\\", "/").upper()
        q = R + "/game"
        for part in p.split("/"):
            q += "/" + next((x for x in os.listdir(q) if x.upper() == part), part)
        if not os.path.exists(q):
            return 0
        d = open(q, "rb").read()
        b = e.alloc(len(d) + 16)
        e.u.mem_write(b, d + bytes(8))
        f = e.alloc(16)
        e.u.mem_write(f, struct.pack("<III", b, b, len(d)))
        return f

    def astr(s, a):
        b = b""
        while (c := s.e.r(a + len(b), 1)) != b"\0":
            b += c
        return b.decode("latin1")

    def ws(s, a):
        if not a:
            return None
        b = b""
        while (c := s.e.r(a + len(b), 2)) != b"\0\0":
            b += c
        return b.decode("utf-16le")

    def cstr(s, t, wide=False):
        b = t.encode("utf-16le") + b"\0\0" if wide else t.encode("latin1") + b"\0"
        a = s.e.alloc(len(b))
        s.e.u.mem_write(a, b)
        return a

    def used(s):
        r = []
        p = s.u(0x590844)
        while p:
            r.append(p)
            p = s.u(p + 8)
        return r

    def parse(s, path, parent=0):
        return s.e.call(0x47DAC0, eax=s.cstr(path), edx=parent, max_insn=2_000_000_000).eax

    def fresh_templates(s):
        """COMOBJ.UI as it is after loading, before the screens' code touched it."""
        s.e.u.mem_write(0x8B8510, struct.pack("<I", 0))
        s.e.u.mem_write(0x8B8510, struct.pack("<I", s.parse("UI\\COMOBJ\\COMOBJ.UI")))

    def tpl(s, t):
        return s.e.r(s.u(s.u(TPL[t]) + 4), 0x11C if t == 2 else SIZE[t]) if t != 2 else s.e.r(s.u(s.u(TPL[1]) + 4), 0x11C)

    def texture(s, p):
        n = s.u(0x59085C)
        for i in range(n):
            if s.u(s.u(0x590854) + 4 * i) == p:
                return i
        for k, a in (("enter", 0x8D9F08), ("escape", 0x8D9F0C), ("c", 0x8D9F04)):
            if s.u(a) == p:
                return k
        return hex(p)

    def words(s, o, num):
        t, d = struct.unpack("<II", s.e.r(o, 8))
        n = SIZE[t]
        a, b = s.e.r(d, n), s.tpl(t)
        r = []
        for k in range(0, n, 4):
            if k in SKIP or k == TEXT.get(t):
                continue
            x, y = struct.unpack_from("<I", a, k)[0], struct.unpack_from("<I", b, k)[0]
            if t == 3 and k in LINKS:
                if x:
                    r.append(f"{k:x}=#{num.get(x, '?')}")
            elif k in TEXTURE.get(t, ()):
                if x:
                    r.append(f"{k:x}=@{s.texture(x)}")
            elif t == 6 and k == 0x1A4:
                continue  # the original's counter
            elif x != y:
                r.append(f"{k:x}={x:x}")
        return r

    def dump(s, objs):
        num = {o: i for i, o in enumerate(objs)}
        out = []
        for o in objs:
            t, d = struct.unpack("<II", s.e.r(o, 8))
            kids = []
            c = s.u(d + 0x98)
            while c:
                kids.append(num.get(c, "?"))
                c = s.u(s.u(c + 4) + 0x9C)
            tx = s.ws(s.u(d + TEXT[t])) if t in TEXT else None
            out.append(
                f"{num[o]} t{t} p{num.get(s.u(d + 0x94), '-')} c[{','.join(map(str, kids))}] {s.ws(s.u(d + 0xB8))!r} {tx!r} " + " ".join(s.words(o, num))
            )
        return out


def write(name, text):
    os.makedirs(DATA, exist_ok=True)
    b = text.encode()
    with open(f"{DATA}/{name}", "wb") as f:
        f.write(struct.pack("<I", len(b)) + zlib.compress(b, 9))
    print(name, len(b), "->", os.path.getsize(f"{DATA}/{name}"))


def scripts(flt=""):
    s = Ui()
    files = []
    for d, _, fs in os.walk(R + "/game/UI"):
        files += [os.path.relpath(os.path.join(d, f), R + "/game").replace("/", "\\") for f in fs if f.upper().endswith(".UI")]
    # textures are registered already; the ids of the snapshot are what the scripts find
    s.e.hook(0x47E6F0, lambda e: 1)
    s.e.hook(0x47E7A0, lambda e: 1)
    out = []
    names = [s.ws(s.u(s.u(0x590858) + 4 * i)) for i in range(s.u(0x59085C))]
    out.append("textures " + "|".join(names))
    s.e.save()
    s.fresh_templates()
    s.e.call(0x4A7220)
    s.e.save()
    for f in sorted(files):
        if not re.search(flt, f):
            continue
        s.e.restore()
        heap = s.e.heap
        before = len(s.used())
        try:
            root = s.parse(f)
        except RuntimeError as x:
            # XBSET.UI names a text that the PC version does not have; the exe never opens it
            print(f, x, file=sys.stderr)
            out.append(f"! {f}")
            s.e.heap = heap
            continue
        new = s.used()
        new = new[: len(new) - before][::-1]
        out.append(f"= {f} root {new.index(root) if root in new else '-'}")
        out += s.dump(new)
        s.e.heap = heap
        print(f, len(new), file=sys.stderr)
    write("ui-engine_scripts.bin", "\n".join(out))


if __name__ == "__main__":
    dict(scripts=scripts)[sys.argv[1]](*sys.argv[2:])
