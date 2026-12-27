#!/usr/bin/env python3
"""The window of the original as Windows sees it: its title and icon, WM_CLOSE (Alt+F4), the screen saver, and what a second copy does.

gameflow_window.py N     needs x86_64-w64-mingw32-gcc"""

import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import WINE, Ref

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    g = Ref(int(sys.argv[1]))
    try:
        print("pid", g.start(size="640x480", wait=25))
        exe = g.game + "/window.exe"
        subprocess.run(
            ["x86_64-w64-mingw32-gcc", "-O1", "-o", exe, HERE + "/gameflow_window.c"],
            check=True,
        )
        desktop = f"/desktop=FR3_{g.n},640x480"

        def ask(*a):
            subprocess.run(
                [
                    WINE,
                    "explorer.exe",
                    desktop,
                    "cmd.exe",
                    "/c",
                    " ".join(["window.exe", *a, ">", "window.txt"]),
                ],
                cwd=g.game,
                env=g.env,
                timeout=60,
            )
            time.sleep(8)
            with open(g.game + "/window.txt") as f:
                print(f.read())

        print(
            "interface",
            ".".join(map(str, g.mem(0x58F6A4, 4))),
            "wanted",
            hex(g.u32(0x58F6A8)),
        )
        before = g.u32(0x5917C4), g.u32(0x5878E0)
        ask("close")
        print(
            "pid",
            g.pid(),
            "closing",
            before[1],
            "->",
            g.u32(0x5878E0),
            "game time",
            before[0],
            "->",
            g.u32(0x5917C4),
        )
        g.shot(g.dir + "/after_close.png")
        second = subprocess.Popen(
            [WINE, "explorer.exe", desktop, g.game + "/fr3.exe", "nomusic"],
            cwd=g.game,
            env=g.env,
        )
        time.sleep(20)
        ask()
        g.shot(g.dir + "/second.png")
        second.kill()
    finally:
        g.stop()


if __name__ == "__main__":
    main()
