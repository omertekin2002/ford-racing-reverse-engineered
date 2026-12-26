#!/usr/bin/env python3
"""What the page of the save file does when it loads (0x4b37c0), with a file and without one: the calls of the original in their order, under emu.py.
The question for room on the disk is the original's own: 0x40c3e0 always answers 8192 KB, and the file needs 343 (0x4f8850).
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/gameflow_file_page.py
writes rust/crates/fr3-play/tests/data/gameflow_file_page.txt: module, whether the file is there, calls."""

import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE + "/..")
from emu import Emu  # noqa: E402

MODULES = {0x10: "FileLoad", 0x11: "FileLoadAtBootup"}
# 0x40c430 when fopen fails
NO_FILE = -110


def calls(module, there):
    e, out = Emu(HERE + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F), []

    def note(name, result=0):
        return lambda e: (out.append(name), result)[1]

    def file(e):
        if e.reg("ecx"):
            return 1 if there else NO_FILE
        out.append("read")
        return 1

    def sleep(e):
        out.append(f"sleep {struct.unpack('<I', e.r(e.reg('esp') + 4, 4))[0]}")
        return 0

    e.hook(0x4B35C0, lambda e: None)
    e.hook(0x4F8240, file)
    e.hook(0x47C5C0, note("draw"))
    e.hook(0x412A00, note("present"))
    e.hook(0x5414E8, sleep, 4)
    e.hook(0x4A6040, lambda e: out.append(f"state {e.reg('eax')}"))
    e.hook(0x40A580, lambda e: None)
    e.hook(0x40A4E0, lambda e: None)
    e.hook(0x40A640, note("complaint"))
    e.hook(0x4F8920, lambda e: None)
    e.call(0x4B37C0, eax=module, edx=0, ebx=1, ecx=0)
    return out


def main():
    lines = [f"{module} {int(there)} {', '.join(calls(module, there))}".strip() for module in MODULES for there in (False, True)]
    path = HERE + "/../../../rust/crates/fr3-play/tests/data/gameflow_file_page.txt"
    with open(path, "w") as f:
        f.write("\n".join(lines) + "\n")
    print("\n".join(lines))


main()
