#!/usr/bin/env python3
"""Box (0x43e360) and radius (0x43f2b0) of every shape of the loaded track and of 3DDATA/MISC, for tests/sim-collision_props.rs.
venv python sim-collision_shapes.py OUT.json TRACK=SNAPSHOT...    values are f32 bit patterns"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from emu import Emu


def shapes(e, container):
    table = 0x751B40 + (container >> 8 & 15) * 0x118
    models = e.ru32(table + 0x1C)
    out = []
    # the models end at the first that has not the handle of the container
    for i in range(4000):
        handle = i << 16 | container & 0xFFF | 0x2000
        try:
            m = models + 0x5C * i
            if e.ru32(m) & 0xFFFF != container & 0xFFF | 0x3000:
                break
        except Exception:
            break
        box = e.call(0x43E360, eax=handle).eax
        out.append([e.ru32(m + 0x48), *(e.ru32(box, 6) if box else [])])
    return out


if __name__ == "__main__":
    data = {}
    for a in sys.argv[2:]:
        name, snapshot = a.split("=")
        e = Emu(snapshot)
        data[name] = shapes(e, e.call(0x45E5B0).eax)
        data["MISC"] = shapes(e, e.call(0x517340).eax)
        print(name, len(data[name]), "MISC", len(data["MISC"]))
    json.dump(data, open(sys.argv[1], "w"), separators=(",", ":"))
