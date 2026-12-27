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

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn import UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EIP

R = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../.."))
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
    s.e.call(0x4A72B0)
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


SETTERS = {
    # name: slot of the original's function table, kinds of the arguments (f: float on the stack, i: edx, c: colour)
    "set_x": (0x8CB910, "f"),
    "set_y": (0x8CB670, "f"),
    "set_x_end": (0x8CB6D0, "f"),
    "set_y_end": (0x8CB6F0, "f"),
    "set_x_start": (0x8CB4F0, "f"),
    "set_y_start": (0x8CB510, "f"),
    "move_end_x": (0x8CB790, "f"),
    "move_end_y": (0x8CB750, "f"),
    "move_start_x": (0x8CB830, "f"),
    "move_start_y": (0x8CB810, "f"),
    "place_x": (0x8CB8F0, "f"),
    "place_y": (0x8CB8D0, "f"),
    "set_width": (0x8C8F10, "f"),
    "set_height": (0x8C8ED0, "f"),
    "grow_end_w": (0x8C9050, "f"),
    "grow_end_h": (0x8C8D50, "f"),
    "grow_start_w": (0x8C8EF0, "f"),
    "grow_start_h": (0x8C8DB0, "f"),
    "colour": (0x8C9FF0, "c"),
    "colour_end": (0x8C9FD0, "c"),
    "colour_start": (0x8C9F90, "c"),
    "high_colour": (0x8C9E70, "c"),
    "high_colour_end": (0x8C9FB0, "c"),
    "high_colour_start": (0x8C9EB0, "c"),
    "font_colour": (0x8CAA10, "c"),
    "font_colour_end": (0x8CA930, "c"),
    "font_colour_start": (0x8CAA30, "c"),
    "high_font_colour": (0x8CA770, "c"),
    "font": (0x8CABD0, "i"),
    "high_font": (0x8CA790, "i"),
    "text_id": (0x8CAA90, "i"),
    "justify": (0x8CAAD0, "i"),
    "texture_index": (0x8CAEB0, "i"),
    "drawable": (0x8C9CF0, "i"),
    "disabled": (0x8C9AB0, "i"),
    "clear": (0x8C9A90, "i"),
    "highlighted": (0x8C9B90, "i"),
    "state": (0x8C9C90, "i"),
}
CALLS = {
    # name: address, arguments: o object, i number, f float on the stack
    "show_standard": (0x4A2940, "oiii"),
    "show_plain": (0x4A29F0, "oi"),
    "show_overlay": (0x4A2A90, "o"),
    "menubar": (0x4A2AF0, "o"),
    "single_ring": (0x4A4D00, "o"),
    "disable": (0x4A4C50, "oi"),
    "text_colours": (0x4A4BA0, "o"),
    "button_colours": (0x4A2D30, "o"),
    "animate": (0x4A3950, "oi"),
    "move_bar": (0x4A2F10, "oo"),
    "copy_look": (0x4A2F90, "oo"),
    "accept": (0x4A3670, "o"),
    "quick_exit": (0x4A3860, "oi"),
    "value_row": (0x4A3D60, "ooii|i"),
    "arrows_at_slider": (0x4A3360, "oooi"),
    "arrows_at_label": (0x4A3150, "ooo"),
    "select_bar": (0x4A7340, "ooi"),
    "select_bar_2": (0x4A75C0, "oi"),
    "text_box_open": (0x4A7720, "o"),
    "text_box_delete": (0x4A78F0, "o"),
    "focus": (0x4A5920, "o"),
    "release": (0x4A6060, "o"),
    "up": (0x4A54E0, ""),
    "left": (0x4A5660, ""),
    "right": (0x4A5720, ""),
    "down": (0x4A55A0, ""),
    "animation": (0x481610, "oi"),
    "length": (0x4816D0, "o|f"),
    "offset": (0x481890, "o|f"),
    "elapsed": (0x4817B0, "o|f"),
    "restart_object": (0x4825D0, "o"),
    "restart": (0x4825F0, "o"),
    "restart_value": (0x482610, "o"),
    "restart_colour": (0x482640, "o"),
    "restart_position": (0x482670, "o"),
    "restart_size": (0x4826A0, "o"),
    "to_front": (0x4A3410, "o"),
    "list_clear": (0x48D260, "o"),
    "message_close": (0x4B84C0, ""),
}


class Frames(Ui):
    """Runs a scenario and writes what it does."""

    def __init__(s, size):
        super().__init__(size)
        e = s.e
        s.log = []
        e.hook(0x47E6F0, lambda e: 1)
        e.hook(0x47E7A0, lambda e: 1)
        e.hook(0x51CE00, lambda e: s.log.append(f"sound {e.reg('eax')}"))
        e.hook(0x477A90, lambda e: s.log.append("input off"))
        e.hook(0x4A6040, lambda e: s.log.append(f"module {e.reg('eax')}"))
        e.hook(0x418470, s.fill, 4)
        e.hook(0x401B80, s.sprintf)  # the C library's far pointers do not work under unicorn
        e.hook(0x48F720, s.quad, 24)
        a = e.alloc(16)
        e.u.mem_write(a, struct.pack("<f", 0))
        s.stub = e.alloc(16)
        e.u.mem_write(s.stub, b"\xd9\x05" + struct.pack("<I", a) + b"\xc2\x24\x00")
        e.u.hook_add(UC_HOOK_CODE, s.text, begin=0x40E960, end=0x40E961)
        s.cb = {}
        for n in ("activate", "event", "end", "draw", "message", "deferred", "row"):
            s.cb[n] = e.alloc(16)
            e.u.mem_write(s.cb[n], b"\xc3" * 16)
            e.hook(s.cb[n], lambda e, n=n: s.called(n))
        # the game makes the templates when the window is there: their size is the window's
        for t in TPL.values():
            d = s.u(s.u(t) + 4)
            for at in (8, 0x38, 0x68):
                e.u.mem_write(d + at, struct.pack("<2f", *map(float, size)))
        # FILE page: the work itself and the wait after it are not done; the sounds are only named
        s.result = s.module = 0
        e.hook(0x49C680, lambda e: s.module)
        e.hook(0x47D810, lambda e: s.root)
        for a in (0x4F8240, 0x4F82C0):
            e.hook(a, lambda e: s.result, 0)
        for a in (0x5414E8, 0x47C5C0, 0x412A00, 0x527910, 0x49CA30, 0x49C9E0, 0x4F8910, 0x4F8920, 0x4F88D0, 0x4F8850):
            e.hook(a, lambda e: 0, 4 if a == 0x5414E8 else 0)
        e.hook(0x4722C0, lambda e: s.log.append("sounds pause"))
        e.hook(0x4722E0, lambda e: s.log.append("sounds resume"))
        e.hook(0x51CE90, lambda e: s.log.append("sounds interface"))
        e.hook(0x472A90, lambda e: s.log.append("sounds mix"))
        s.fresh_templates()
        e.call(0x4A7220)
        e.call(0x4A72B0)
        for a in (0x591D54, 0x591D5C, 0x591D4C, 0x591D44, 0x591D58, 0x591D50, 0x591D48, 0x591D40):
            s.word(a, 0)
        before = len(s.used())
        e.call(0x4B7700)
        new = s.used()
        s.box = new[: len(new) - before][::-1]
        # no screen is open, nothing has the focus
        for a in (0x8CB970, 0x8CB974, 0x8CB978, 0x5918E4, 0x5918CC, 0x590948):
            s.word(a, 0)
        s.word(0x5918E0, 1)
        e.save()

    def word(s, a, v):
        s.e.u.mem_write(a, struct.pack("<I", v & 0xFFFFFFFF))

    def hexes(s, a, n):
        return " ".join(f"{x:08x}" for x in struct.unpack(f"<{n}I", s.e.r(a, 4 * n)))

    def name(s, o):
        return f"#{s.num[o]}" if o in s.num else "-"

    def called(s, n):
        e = s.e
        o = s.name(e.reg("eax"))
        if n == "event":
            d = e.reg("edx")
            s.log.append(f"direction {o} {s.u(d)}" if d else f"focus {o}")
        elif n == "row":
            s.log.append(f"row {o} {e.reg('edx')}")
        elif n in ("message", "deferred"):
            s.log.append(n)
        else:
            s.log.append(f"{n} {o}")

    def fill(s, e):
        v = [e.reg(x) for x in ("eax", "edx", "ebx", "ecx")]
        v = [x - (1 << 32) if x >> 31 else x for x in v]
        s.log.append("fill {} {} {} {} {:08x}".format(*v, s.u(e.reg("esp") + 4)))

    def sprintf(s, e):
        sp = e.reg("esp")
        to, size, form = struct.unpack("<3I", e.r(sp + 4, 12))
        form = s.ws(form)
        assert form.replace("%s", "") == "", form
        t = "".join(s.ws(s.u(sp + 16 + 4 * i)) for i in range(form.count("%s")))
        assert len(t) < size
        e.u.mem_write(to, t.encode("utf-16le") + b"\0\0")
        return len(t)

    def quad(s, e):
        sp = e.reg("esp")
        s.log.append(f"picture {s.texture(s.u(sp + 20))} {s.hexes(sp + 4, 4)} {s.u(sp + 24):08x} clip {s.hexes(0x73A470, 4)}")

    def text(s, uc, ad, n, _):
        if ad != 0x40E960:
            return
        e = s.e
        sp = e.reg("esp")
        t = s.ws(e.reg("eax"))
        slot, colour = s.u(0x58C7E4), s.u(0x5B1490)
        s.log.append(
            f"text {t!r} {s.hexes(sp + 4, 2)} font {slot} {s.u(sp + 12)} {colour:08x} about {s.hexes(sp + 28, 2)} scale {s.hexes(sp + 36, 1)} clip {s.hexes(0x73A470, 4)}"
        )
        uc.reg_write(UC_X86_REG_EIP, s.stub)

    def scenario(s, title, file, ops):
        """ops: tuples (name, arguments); objects by number or id."""
        e = s.e
        e.restore()
        heap = e.heap
        before = len(s.used())
        s.parse(file)
        new = s.used()
        s.objs = new[: len(new) - before][::-1]
        s.root = s.objs[0]
        s.word(0x590944, 0)
        s.num = {o: i for i, o in enumerate(s.objs)}
        s.out.append(f"= {title} | {file} | {s.size[0]} {s.size[1]}")
        s.seen = {}
        s.changes(False)
        for op in ops:
            s.log = []
            args = s.run(op[0], op[1:])
            s.out.append(f"> {op[0]} {' '.join(args)}".rstrip())
            s.out += s.log
            s.changes(True)
        e.heap = heap

    def drop_box(s):
        """The message box is closed: its objects are not the screen's any more."""
        for x in s.box:
            del s.num[x]
        s.objs = [x for x in s.objs if x in s.num]

    def by_id(s, k):
        if isinstance(k, int):
            return s.objs[k]
        return next(o for o in s.objs if s.ws(s.u(s.u(o + 4) + 0xB8)) == k)

    def run(s, name, args):
        e = s.e
        o = s.by_id(args[0]) if args and name not in ("pass", "message", "file_open", "event") else 0
        d = s.u(o + 4) if o else 0
        shown = [f"#{s.num[o]}"] if o else []
        if name == "pass":
            s.e.u.mem_write(0x5879F4, struct.pack("<f", args[0]))
            w, h = map(float, s.size)
            e.u.mem_write(0x73A470, struct.pack("<4f", 0, 0, w, h))
            e.call(0x48E690, stack=[e.f(0.0), e.f(0.0), e.f(w), e.f(h)])  # the object clip becomes the window
            e.call(0x48B6F0)
            return [f"{e.f(args[0]):08x}"]
        if name in SETTERS:
            slot, kinds = SETTERS[name]
            f = s.u(slot + 4 * s.u(o))
            v = args[1]
            if kinds == "f":
                e.call(f, eax=o, stack=[e.f(v)])
                return shown + [f"{e.f(v):08x}"]
            if kinds == "c":
                r, g, b, a = v
                e.call(f, eax=o, edx=r, ebx=g, ecx=b, stack=[a])
                return shown + [f"{a << 24 | r << 16 | g << 8 | b:08x}"]
            e.call(f, eax=o, edx=v)
            return shown + [str(v)]
        if name == "set_text":
            e.call(s.u(0x8CAC30 + 4 * s.u(o)), eax=o, edx=s.cstr(args[1], True))
            return shown + [args[1].replace("\t", "\\t").replace("\n", "\\n")]
        if name == "callbacks":
            # activate, event, draw, end of the four clocks
            for bit, (at, n) in enumerate(
                [(0xFC, "activate"), (0x104, "event"), (0x100, "draw")] + [(0x108 + 4 * i, "end") for i in range(4)]
            ):
                if args[1] >> bit & 1:
                    s.word(d + at, s.cb[n])
            return shown + [str(args[1])]
        if name == "list_callback":
            s.word(d + 0xFC, s.cb["row"])
            return shown
        if name == "flags":
            # stretch, flip x, flip y; offset of the picture
            _, bits, x, y = args
            at, low, off = (0x124, 1, 0x11C) if s.u(o) == 4 else (0x13C, 2, 0x124)
            s.word(d + at, s.u(d + at) & ~(7 << low) | bits << low)
            s.e.u.mem_write(d + off, struct.pack("<2f", x, y))
            return shown + [str(bits), f"{e.f(x):08x}", f"{e.f(y):08x}"]
        if name == "wrap":
            at, bit = (0x12C, 7) if s.u(o) == 5 else (0x13C, 15)
            s.word(d + at, s.u(d + at) & ~(1 << bit) | args[1] << bit)
            return shown + [str(args[1])]
        if name == "mode":
            s.word(d + 0xA4, s.u(d + 0xA4) & ~0xFF00 | args[1] << 12 | args[2] << 8)
            return shown + [str(args[1]), str(args[2])]
        if name == "show":
            e.call(0x48B280, eax=o)
            return shown
        if name == "file_init":
            e.call(0x4B34A0)
            return []
        if name == "file_open":
            s.module, s.result = args
            e.call(0x48B280, eax=s.root)
            if s.result < 0 and s.box[0] not in s.num and s.u(s.u(s.box[0] + 4) + 0x94) == s.root and s.u(s.u(s.box[0] + 4) + 0xA4) & 0x20:
                for x in s.box:
                    s.num[x] = len(s.objs)
                    s.objs.append(x)
            return [str(x) for x in args]
        if name == "file_close":
            e.call(0x48B4A0, eax=0)
            if s.box[0] in s.num:
                s.drop_box()
            return []
        if name == "deferred":
            s.word(0x5918CC, s.cb["deferred"])
            return shown
        if name == "select":
            a = e.alloc(16)
            s.word(a + 4, 1)  # pressed
            e.call(0x4A53F0, eax=a)
            if s.box[0] in s.num and not s.u(s.u(s.box[0] + 4) + 0xA4) & 0x20:
                s.drop_box()
            return []
        if name == "text_size":
            a = e.alloc(16)
            e.call(0x4A46A0, eax=o, edx=a, ebx=a + 4)
            s.log.append("= " + s.hexes(a, 2))
            return shown
        if name == "text_box":
            a = e.alloc(16)
            e.call(0x4A4480, eax=o, edx=a)
            s.log.append("= " + s.hexes(a, 4))
            return shown
        if name == "stack":
            objs = [s.by_id(k) for k in args]
            a, b = e.alloc(64), e.alloc(64)
            e.u.mem_write(a, struct.pack(f"<{len(objs) + 1}I", *objs, 0))
            e.call(0x4A4B00, eax=a, edx=b)
            s.log.append("= " + s.hexes(b, len(objs)))
            return [f"#{s.num[x]}" for x in objs]
        if name == "text_box_type":
            e.call(0x4A7760, eax=o, edx=s.cstr(args[1], True))
            return shown + [args[1].replace(" ", "space")]
        if name == "list_add":
            _, text, item, font, (r, g, b, a) = args
            before = len(s.used())
            e.call(0x48D2E0, eax=s.cstr(text, True), edx=o, ebx=0, ecx=item, stack=[font & 0xFFFFFFFF, a << 24 | r << 16 | g << 8 | b])
            new = s.used()
            for x in new[: len(new) - before][::-1]:
                s.num[x] = len(s.objs)
                s.objs.append(x)
            return shown + [str(item), str(font), f"{a << 24 | r << 16 | g << 8 | b:08x}", text]
        if name == "message":
            text, two = args
            if s.box[0] not in s.num:
                for x in s.box:
                    s.num[x] = len(s.objs)
                    s.objs.append(x)
            e.call(0x4B8020, eax=s.cstr(text, True), edx=two, ebx=s.cb["message"], ecx=1)
            return [str(two), text]
        a, kinds = CALLS[name]
        regs, _, stack = kinds.partition("|")
        v = []
        shown = []
        for k, x in zip(regs + stack, args, strict=True):
            if k == "o":
                x = s.by_id(x)
                shown.append(f"#{s.num[x]}")
            elif k == "f":
                x = e.f(x)
                shown.append(f"{x:08x}")
            else:
                shown.append(str(x))
            v.append(x)
        e.call(a, **dict(zip(("eax", "edx", "ebx", "ecx"), v[: len(regs)], strict=False)), stack=v[len(regs) :])
        if name == "select_bar_2" and s.u(0x8D9F70) not in s.num:
            todo = [s.u(0x8D9F70)]
            while todo:
                x = todo.pop(0)
                s.num[x] = len(s.objs)
                s.objs.append(x)
                kids = []
                c = s.u(s.u(x + 4) + 0x98)
                while c:
                    kids.append(c)
                    c = s.u(s.u(c + 4) + 0x9C)
                todo = kids + todo
        if name == "message_close" and s.box[0] in s.num:
            s.drop_box()
        if name == "list_clear":
            live = set(s.used())
            s.objs = [x for x in s.objs if x in live]
            s.num = {x: n for x, n in s.num.items() if x in live}
        return shown

    def changes(s, show):
        """The words of every object that are not what they were."""
        names = {s.cb[n]: 1 for n in s.cb}
        for o in s.objs:
            t, d = struct.unpack("<II", s.e.r(o, 8))
            w = {}
            for k in s.words(o, s.num):
                at, _, v = k.partition("=")
                if at in ("fc", "104") or at == "1b4" and t == 3 or at == "1a4" and t == 6:
                    continue
                if v[0] not in "#@" and int(v, 16) in names:
                    v = "1"
                w[at] = v
            tx = s.ws(s.u(d + TEXT[t])) if t in TEXT else None
            w["text"] = repr(tx)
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
        for k in list(s.seen):
            if k not in s.num.values():
                del s.seen[k]


def passes(n, dt=1 / 60):
    return [("pass", dt)] * n


def random_changes(rng, s, file, n):
    """Setters with values from anywhere, a pass after each few."""
    s.e.restore()
    before = len(s.used())
    s.parse(file)
    count = len(s.used()) - before
    kinds = [s.u(o) for o in s.used()[:count][::-1]]
    ops = [("show", 0)]
    floats = [n for n, v in SETTERS.items() if v[1] == "f"]
    colours = [n for n, v in SETTERS.items() if v[1] == "c"]
    for _ in range(n):
        o = rng.randrange(count)
        k = rng.random()
        if k < 0.4:
            ops.append((rng.choice(floats), o, struct.unpack("<f", struct.pack("<f", rng.uniform(-0.3, 1.2)))[0]))
        elif k < 0.55:
            ops.append((rng.choice(colours), o, tuple(rng.randrange(256) for _ in range(4))))
        elif k < 0.65:
            ops.append(("animation", o, rng.randrange(5)))
        elif k < 0.72:
            ops.append((rng.choice(["length", "offset", "elapsed"]), o, rng.uniform(0, 0.4)))
        elif k < 0.8:
            ops.append((rng.choice(["restart_object", "restart", "restart_value", "restart_colour", "restart_position", "restart_size"]), o))
        elif k < 0.84:
            ops.append(("callbacks", o, rng.randrange(1, 128)))
        elif k < 0.88:
            o = rng.choice([i for i in range(count) if kinds[i] not in (2, 5)])
            ops.append(("flags", o, rng.randrange(8), rng.uniform(-0.5, 0.5), rng.uniform(-0.5, 0.5)))
        elif k < 0.9:
            o = rng.choice([i for i in range(count) if kinds[i] not in (2, 4)])
            ops.append(("wrap", o, rng.randrange(2)))
        elif k < 0.93:
            ops.append(("set_text", o, rng.choice(["one two three four five six", "A\tB\tC", "", "Ford\nRacing", "x"])))
        else:
            n_, v = rng.choice(
                [
                    ("font", rng.randrange(6)),
                    ("high_font", rng.randrange(6)),
                    ("text_id", rng.choice([0, 0x2A8, 0x1AB])),
                    ("justify", rng.randrange(9)),
                    ("texture_index", rng.choice([0, 1, 5, 41])),
                    ("drawable", 1),
                    ("clear", rng.randrange(2)),
                    ("highlighted", rng.randrange(2)),
                    ("state", rng.randrange(3)),
                    ("disabled", rng.randrange(2)),
                ]
            )
            ops.append((n_, o, v))
        if rng.random() < 0.3:
            ops.append(("pass", rng.choice([1 / 60, 1 / 30, 0.0083, 0.1, 0.6, 0.0])))
    return ops


def frames(flt=""):
    out = []
    for size in ((640, 480), (1280, 720), (1920, 1080), (1024, 768)):
        s = Frames(size)
        s.out = out
        for title, file, ops in scenarios(s, size):
            if re.search(flt, title):
                s.scenario(title, file, ops)
                print(size, title, len(out), file=sys.stderr)
    write("ui-engine_frames.bin", "\n".join(out))


def scenarios(s, size):
    import random

    rows = [f"BUTTON{i}" for i in range(1, 7)]
    first = size == (640, 480)
    G = "UI\\GAMEF.UI"
    shown = [("drawable", i, 1) for i in rows]
    yield "standard page", G, shown + [("show", 0), ("focus", "BUTTON1"), ("show_standard", 0, 0x1CF, 1, 1), ("callbacks", "BUTTON1", 3), ("callbacks", "BUTTON2", 3)] + passes(
        30 if first else 12
    ) + [("down",), ("move_bar", "MENUBAR", "BUTTON2")] + passes(4) + [("up",), ("up",), ("left",), ("right",), ("select",), ("focus", "BUTTON1"), ("select",), ("accept", 0)] + passes(24 if first else 3)
    if not first:
        for i in range(2):
            rng = random.Random(size[0] + i)
            yield f"random {i}", G, random_changes(rng, s, G, 60)
        return
    yield "fast page", G, [("show", 0), ("focus", "BUTTON3"), ("show_standard", 0, 0x1CF, 0, 0)] + passes(4, 0.1) + [("deferred", 0), ("quick_exit", 0, 1)] + passes(4, 0.1) + [("quick_exit", 0, 0)]
    yield "overlay", "UI\\PAUSE.UI", [("show", 0), ("show_overlay", 0)] + passes(6, 0.05) + [("animate", 0, 0)] + passes(6, 0.05)
    yield "plain", "UI\\OPTS.UI", [("show", 0), ("show_plain", 0, 1)] + passes(6, 0.05)
    yield "message", G, shown + [("show", 0), ("focus", "BUTTON2"), ("show_standard", 0, 0x1CF, 1, 1)] + passes(14) + [("message", "Do you want to quit the game and lose everything?", 1)] + passes(14) + [
        ("left",),
        ("pass", 1 / 60),
        ("select",),
        ("message_close",),
    ] + passes(2) + [("message", "Not possible.", 0)] + passes(12, 1 / 30) + [("select",), ("message_close",), ("pass", 1 / 60)]
    options = "UI\\GMOPT.UI"
    yield "value rows", options, [
        ("show", 0),
        ("focus", "SAVE"),
        ("show_plain", 0, 1),
        ("set_text", "SAVENUMBER", "ON"),
        ("set_text", "GEARSNUMBER", "AUTOMATIC"),
        ("copy_look", "SAVENUMBER", "SAVE"),
        ("value_row", 0, "SAVENUMBER", 1, 1, 0),
        *passes(8, 1 / 30),
        ("text_box", "SAVENUMBER"),
        ("text_size", "GEARSNUMBER"),
        ("text_size", "SAVE"),
        ("text_box", "GEARSNUMBER"),
        ("focus", "GEARS"),
        ("copy_look", "GEARSNUMBER", "GEARS"),
        ("copy_look", "SAVENUMBER", "SAVE"),
        ("value_row", 0, "GEARSNUMBER", 1, 1, 1),
        *passes(8, 1 / 30),
        ("value_row", 0, "SAVE", 0, 1, 1),
        *passes(8, 1 / 30),
        ("value_row", 0, "GEARSNUMBER", 1, 0, 1),
        *passes(3, 1 / 30),
        ("arrows_at_slider", "GEARSNUMBER", "LEFTARROW", "RIGHTARROW", 5),
        ("arrows_at_label", "GEARSNUMBER", "LEFTARROW", "RIGHTARROW"),
        ("justify", "GEARSNUMBER", 1),
        ("arrows_at_label", "GEARSNUMBER", "LEFTARROW", "RIGHTARROW"),
        *[x for j in range(9) for x in [("justify", "GEARSNUMBER", j), ("text_box", "GEARSNUMBER")]],
        ("disable", "SAVE", 1),
        ("text_colours", "SAVE"),
        ("text_colours", "GEARS"),
        ("disable", "SAVE", 0),
        ("stack", "SAVE", "GEARS", "SAVENUMBER"),
        ("single_ring", 0),
        *passes(2),
        ("to_front", "SAVE"),
        ("release", 0),
        *passes(1),
    ]
    yield "select bars", "UI\\KEYBD.UI", [
        ("show", 0),
        ("focus", "BUTTON1"),
        ("button_colours", 0),
        *passes(3),
        ("select_bar_2", "BUTTON2", 1),
        *passes(3),
        ("select_bar_2", "OK", 2),
        *passes(20),
        ("text_box_open", "PROFILE_NAME_TEXTBOX"),
        *passes(2, 0.3),
        *[("text_box_type", "PROFILE_NAME_TEXTBOX", c) for c in "FORD"],
        *passes(3, 0.3),
        ("focus", "PROFILE_NAME_TEXTBOX"),
        *passes(6, 0.3),
        *[x for c in "RACING 3 AND THEN SOME MORE" for x in [("text_box_type", "PROFILE_NAME_TEXTBOX", c), ("pass", 0.2)]],
        *[x for _ in range(24) for x in [("text_box_delete", "PROFILE_NAME_TEXTBOX"), ("pass", 0.2)]],
        *[("text_box_delete", "PROFILE_NAME_TEXTBOX")] * 8,
        *passes(4, 0.3),
    ]
    yield "select bar", "UI\\REWRD.UI", [
        ("show", 0),
        ("select_bar", 0, 4, 1),
        *passes(2, 0.1),
        ("select_bar", 0, 4, 2),
        *passes(2, 0.1),
        ("select_bar", 0, 4, 3),
        *passes(6, 0.1),
    ]
    F = "UI\\FILE.UI"
    for module, result in ((0xF, 1), (0x12, 1), (0x10, 1), (0x11, 1), (0x11, -103), (0x10, -103)):
        yield f"file page {module:x} {result}", F, [("file_init",), ("file_open", module, result), *passes(3), ("file_close",)]
    yield "file page, bad file", F, [
        ("file_init",),
        ("file_open", 0x11, -105),
        *passes(14),
        ("select",),
        ("pass", 1 / 60),
        ("file_close",),
    ]
    row = (155, 155, 155, 255)
    yield "lists", "UI\\CMPR.UI", [
        ("show", 0),
        *passes(2, 0.2),
        *[("list_add", "CAR_NAME_LIST", t, i, 2, row) for i, t in enumerate(["FORD GT", "MUSTANG", "A LONG NAME THAT DOES NOT FIT INTO THE LIST AT ALL"])],
        *[("list_add", "POSITION_LIST", str(i), i, 1, (1, 2, 3, 200)) for i in range(4)],
        *passes(3, 0.2),
        ("wrap", "CAR_NAME_LIST", 1),
        *[("list_add", "CAR_NAME_LIST", t, i, 3, row) for i, t in enumerate(["ONE TWO THREE FOUR FIVE SIX SEVEN EIGHT NINE TEN ELEVEN TWELVE", "T-BUCKET"])],
        ("highlighted", "POSITION_LIST", 1),
        ("list_callback", "POSITION_LIST"),
        ("focus", 22),
        ("select",),
        ("pass", 1 / 60),
        ("release", 22),
        ("focus", 17),
        ("select",),
        *passes(3, 0.2),
        ("list_clear", "CAR_NAME_LIST"),
        *passes(1),
    ]
    for i, f in enumerate([G, "UI\\AUDIO.UI", "UI\\RCRES.UI", "UI\\NTGMS.UI", "UI\\CAR.UI", "UI\\START.UI", "UI\\TRACK.UI", "UI\\STATS.UI"]):
        yield f"random {i}", f, random_changes(random.Random(i), s, f, 160)


def numbers():
    """Key repeat, font metrics and the border of the B key."""
    import random

    rng = random.Random(1)
    out = []
    s = Ui()
    e = s.e
    ev = e.alloc(16)
    for player in range(2):
        for i in range(400):
            pressed = i == 0 or rng.random() < 0.03
            dt = rng.choice([1 / 60, 1 / 30, 0.0083, 0.1, 0.9])
            e.u.mem_write(ev, struct.pack("<II", player, 1 if pressed else 2))
            e.u.mem_write(0x5879F4, struct.pack("<f", dt))
            r = e.call(0x4A59A0, eax=ev).eax
            out.append(f"repeat {player} {int(pressed)} {e.f(dt):08x} {r}")
    letters = [chr(c) for c in range(0x20, 0x7F)] + list("\u00c4\u00e9\u00df\u00f1\u4e00")
    for size in ((640, 480), (1280, 720), (1024, 768), (1366, 768), (1920, 1080)):
        s.set_size(*size)
        at = f"{size[0]} {size[1]}"
        for slot in range(6):
            e.call(0x40E0C0, eax=slot)
            out.append(f"height {at} {slot} {bits(e.call(0x420CA0).st0)}")
            for _ in range(40):
                t = "".join(rng.choice(letters) for _ in range(rng.randrange(1, 24)))
                out.append(f"width {at} {slot} {bits(e.call(0x40E5E0, eax=s.cstr(t, True)).st0)} {t}")
        # the window of a 3D view: an AREA of GAMEF.UI with other places and sizes
        e.hook(0x47E6F0, lambda e: 1)
        before = len(s.used())
        s.parse("UI\\GAMEF.UI")
        new = s.used()
        area = new[: len(new) - before][::-1][13]
        for _ in range(60):
            v = [rng.uniform(-0.3, 1.2), rng.uniform(-0.3, 1.2), rng.uniform(0, 1), rng.uniform(0, 1)]
            for name, x in zip(("set_x", "set_y", "set_width", "set_height"), v, strict=True):
                e.call(s.u(SETTERS[name][0] + 4 * s.u(area)), eax=area, stack=[e.f(x)])
            e.call(0x4A4190, eax=area)
            r = struct.unpack("<4I", e.r(0x8F3600 + 0x2A4, 16))
            out.append(f"view {at} {' '.join(f'{e.f(x):08x}' for x in v)} {' '.join(f'{x:08x}' for x in r)}")
        # the border: four polygons of four corners
        polygons = []

        def polygon(e, polygons=polygons):
            p, corners = e.reg("eax"), []
            first = p
            while p and len(corners) < 8:
                corners.append(e.r(p + 0x10, 8).hex())
                p = s.u(p + 0x28)
                if p == first:
                    break
            polygons.append(" ".join(corners) + f" {e.reg('edx'):08x} {e.reg('ebx'):08x}")

        e.hook(0x41B960, polygon)
        for a in (0x414C00, 0x415CA0, 0x4162D0, 0x414C80, 0x414CD0):
            e.hook(a, lambda e: 1)
        e.u.mem_write(0x58C894, struct.pack("<I", 1))
        e.u.mem_write(0x5B36F0, struct.pack("<I", 0))
        e.call(0x412A20, ecx=0)
        out += [f"border {at} {p}" for p in polygons]
    write("ui-engine_numbers.bin", "\n".join(out))


def bits(v):
    return struct.pack(">f", v).hex()


if __name__ == "__main__":
    dict(scripts=scripts, frames=frames, numbers=numbers)[sys.argv[1]](*sys.argv[2:])
