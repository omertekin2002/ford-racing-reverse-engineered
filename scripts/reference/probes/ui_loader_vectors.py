#!/usr/bin/env python3
"""The background loader of the original (0x408960, 0x438900, 0x408bd0, 0x43ac00) under emu.py: model sets and single files that are asked for and
dropped at random, and after every pass what is there and whether the queue is empty.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui_loader_vectors.py
writes rust/crates/fr3-ui/tests/data/ui_loader.txt. Lines: `new`, `set`, `file`, `drop NUMBER`, `step OPEN IDLE THERE`; THERE has a digit for each
request since `new`, `x` for a dropped one."""

import importlib.util
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import ui_loader  # noqa: E402

spec = importlib.util.spec_from_file_location("port", HERE + "/ui-engine_port.py")
port = importlib.util.module_from_spec(spec)
spec.loader.exec_module(port)


def main():
    s = port.Frames((640, 480))
    e, rng, out = s.e, random.Random(7), []
    names = 0

    def sprintf(e):
        nonlocal names
        names += 1
        e.u.mem_write(s.u(e.reg("esp") + 4), f"FILE{names}\0".encode())
        return 8

    e.hook(0x401AE0, sprintf)
    ui_loader.install(s)
    name = s.cstr("SET")
    for _ in range(40):
        ui_loader.reset(s)
        out.append("new")
        there = []
        for _ in range(rng.randrange(10, 60)):
            open_sets = sum(k == "set" and not e.call(0x438AB0, eax=h).eax for k, h in there)
            what = rng.random()
            if what < 0.15 and open_sets < 4 and sum(k == "set" for k, _ in there) < 15:
                there.append(("set", e.call(0x438900, eax=0, edx=name).eax))
                out.append("set")
            elif what < 0.2 and len(there) < 20:
                names += 1
                there.append(("file", e.call(0x408960, eax=0, edx=s.cstr(f"FILE{names}"), ebx=0, ecx=1).eax))
                out.append("file")
            elif what < 0.28 and there:
                i = rng.randrange(len(there))
                kind, handle = there[i]
                if kind == "set" and not e.call(0x438AB0, eax=handle).eax:
                    e.call(0x43AC00, eax=0, edx=handle, ebx=1)
                    there[i] = ("dropped", 0)
                    out.append(f"drop {i}")
            else:
                opens = int(rng.random() < 0.9)
                e.call(0x408BD0, eax=opens)
                state = ""
                for i, (kind, handle) in enumerate(there):
                    if kind == "dropped":
                        state += "x"
                    elif kind == "set":
                        state += str(e.call(0x438AB0, eax=handle).eax)
                    else:
                        done = kind == "read" or s.u(handle + 0x10C) == 1
                        if done and kind == "file":
                            # its place in the table is free for others once it is taken
                            assert e.call(0x408B10, eax=handle).eax == 1
                            there[i] = ("read", 0)
                        state += str(int(done))
                out.append(f"step {opens} {e.call(0x408AF0).eax} {state}")
    with open(port.DATA + "/ui_loader.txt", "w") as f:
        f.write("\n".join(out) + "\n")
    print(len(out), "lines")


main()
