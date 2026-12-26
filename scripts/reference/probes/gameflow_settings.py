#!/usr/bin/env python3
"""What the original takes from its registry key and its command line (fr3-play/src/settings.rs): starts it with both, prints the numbers they leave behind.

gameflow_settings.py N [PICTURE]"""

import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import WINE, S, Ref

KEY = r"HKLM\Software\Empire Interactive\Ford Racing 3"
RUNS = [
    ({}, "nomusic nostream"),
    (
        {"Language": 7, "Player Name": "ALICE", "Interface": "127.0.0.1"},
        "fs NoMusical ff_scale nosound",
    ),
    ({"Language": 16, "Enable Sound": 0}, "no_particles -nomusic"),
]


def main():
    n = int(sys.argv[1])
    for i, (values, arguments) in enumerate(RUNS):
        g = Ref(n)
        if not os.path.exists(g.dir + "/prefix"):
            os.makedirs(g.dir + "/prefix")
            for e in os.listdir(S + "/wp"):
                how = "-al" if e == "drive_c" else "-a"
                subprocess.run(
                    ["cp", how, f"{S}/wp/{e}", g.dir + "/prefix/"], check=True
                )
        env = dict(g.env, WINEDLLOVERRIDES="mscoree,mshtml=")
        env.pop("DISPLAY")

        def reg(*a, env=env):
            quiet = subprocess.DEVNULL
            subprocess.run(
                [WINE, "reg", *a, "/reg:32", "/f"], env=env, stdout=quiet, stderr=quiet
            )

        reg("delete", KEY)
        for name, value in values.items():
            kind = "REG_SZ" if isinstance(value, str) else "REG_DWORD"
            reg("add", KEY, "/v", name, "/t", kind, "/d", str(value))
        try:
            g.start("640x480", args=arguments)
            word = {k: g.get(a) for k, a in WORDS.items()}
            name = g.mem(0x5B36B0, 16).split(b"\0")[0].decode()
            print(values, repr(arguments), "->", word, name, flush=True)
            if len(sys.argv) > 2:
                g.shot(f"{sys.argv[2]}{i}.png")
        finally:
            g.stop()
            reg("delete", KEY)  # the copy of the registry stays for the next one with this number


WORDS = {
    "language": 0x5B12C0,
    "texts": 0x8ECF24,
    "sound": 0x591294,
    "music": 0x8B2CC0,
    "particles": 0x58FEEC,
    "interface": 0x58F6A8,
}

if __name__ == "__main__":
    main()
