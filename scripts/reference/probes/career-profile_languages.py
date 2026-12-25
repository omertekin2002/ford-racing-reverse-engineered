#!/usr/bin/env python3
"""Names, ids and texts of the live original with other language files: each shipped language in the place of the English file (the language number stays 0),
and English files with odd lines.   career-profile_languages.py N OUTDIR
Writes OUTDIR/<case>.txt (id, name, text) and rust/crates/fr3-career/tests/data/career-profile_languages.txt (number of names, FNV-1a of those lines)
with the odd files beside it. fr3-career's test makes the same lines."""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import GF, Game

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
DATA = R + "/rust/crates/fr3-career/tests/data/"
# put behind the English file; new names, names without text, comments, blanks and tabs in all places
ODD = (
    "\r\n// a comment\r\nTXT_ODD_A plain text\r\n  TXT_ODD_B   two  blanks  inside and behind  \r\n\r\n\r\nTXT_ODD_C\r\ntext on the next line\r\n"
    "TXT_ODD_D //not a comment\r\n//TXT_ODD_E comment\r\nTXT_ODD_F\ttab behind the name\r\nTXT_ODD_G text\twith tab\t\r\nTXT_ODD_H lone\nTXT_ODD_I line feeds\n\n"
    "TXT_ODD_A second text\r\nTXT_ODD_J / one slash\r\n /TXT_ODD_K / x\r\nTXT_ODD_L last without line end"
)
ODD_ADDON = (
    "\ufeff// comment\r\nTXT_ODD_A from the addon\r\n\tTXT_ADD_A   blanks \t around \t \r\nTXT_ADD_B\r\nTXT_ADD_C\ttab\r\n\r\n   \r\n // comment behind blanks\r\n"
    "TXT_ADD_D one\r\nTXT_ADD_D two\r\nTXT_CARS_RANGER ranger of the addon\r\ntxt_add_d small letters\r\nTXT_ADD_E // text\r\nTXT_TRACKS_THEME_ARENA arena of the addon\r\n"
    "TXT_ADDON_MISSING_CAR missing of the addon\r\nTXT_ADD_F lone\nTXT_ADD_G no line end  "
)


def utf16(name):
    b = open(f"{R}/game/LANGUAGE/{name}.DAT", "rb").read()
    return b


def main():
    n, out = int(sys.argv[1]), sys.argv[2]
    os.makedirs(out, exist_ok=True)
    english = utf16("TLATE_EN")
    odd = english + ODD.encode("utf-16le")
    addon = ODD_ADDON.encode("utf-16le")
    open(DATA + "career-profile_odd_tlate.bin", "wb").write(ODD.encode("utf-16le"))
    open(DATA + "career-profile_odd_addon.bin", "wb").write(addon)
    cases = {k: (utf16("TLATE_" + k), None) for k in ("US", "FR", "GR", "IT", "SP")}
    cases |= {"odd": (odd, None), "addon": (english, addon)}
    lines = []
    for name, (table, extra) in cases.items():
        g = Game(n)
        g.start(size="640x480", wait=0)  # makes the private copy
        g.stop()
        folder = g.game + "/LANGUAGE/"
        try:
            for f, data in (("TLATE_EN.DAT", table), ("ADDON_EN.DAT", extra)):
                if os.path.lexists(folder + f):
                    os.remove(folder + f)
                if data is not None:
                    open(folder + f, "wb").write(data)
            g.start(size="640x480", wait=0)
            g._mem = open(f"/proc/{g.pid()}/mem", "r+b", 0)
            g.wait(lambda g=g: g._u(GF) and g.ui == 4, 90, "first menu")
            u = g._u

            def plugin(a, u=u):
                return a - 0x100014D0 + (0x4AB480 + 5 + u(0x4AB481)) % 2**32

            def text(a, g=g):
                b = g.rd(a, 4096)
                end = next(i for i in range(0, len(b), 2) if b[i : i + 2] == b"\0\0")
                return b[:end].decode("utf-16le").replace("\n", "\\n")

            o = []
            for i in range(u(plugin(0x10046004))):
                t = u(plugin(0x10089404) + 4 * i)
                key = text(u(plugin(0x1008D408) + 4 * i))
                o.append(
                    f"{i}\t{key}\t{text(t) if t else key if i else ''}\n"
                )  # 0x4f9630 shows the name when there is no text
            all_ = "".join(o)
            open(f"{out}/{name}.txt", "w").write(all_)
            h = 0xCBF29CE484222325
            for b in all_.encode():
                h = (h ^ b) * 0x100000001B3 % 2**64
            lines.append(f"{name} {len(o)} {h:016x}")
            print(lines[-1], flush=True)
        except (RuntimeError, TimeoutError) as x:
            print(name, x, flush=True)
        finally:
            g.stop()
            for f in ("TLATE_EN.DAT", "ADDON_EN.DAT"):
                if os.path.lexists(folder + f):
                    os.remove(folder + f)
            open(folder + "TLATE_EN.DAT", "wb").write(english)
    open(DATA + "career-profile_languages.txt", "w").write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
