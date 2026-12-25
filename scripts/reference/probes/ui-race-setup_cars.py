#!/usr/bin/env python3
"""Every car on the turntable of the running original: the box of its model along z (0x43e360) and the place that the car page gives it (0x591b24, 0x591b28).
usage: ui-race-setup_cars.py INSTANCE     writes ui-race-setup_lengths.json here (z of the box, f32 bits, by car index; used by ui-race-setup_port.py) and
       rust/crates/fr3-ui/tests/data/ui-race-setup_cars.txt (index, folder, box min z, max z, ty, tz as f32 bits). About three minutes."""

import json
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import GF, Game

H = os.path.dirname(os.path.abspath(__file__))


def main(n):
    out, lengths = [], []
    with Game(int(n)) as g:
        g.screen("CAR_SELECT", car="COBRA")
        u = g._u
        cars, p = [], u(g.call(0x51F690)[0] + 0x10)
        while p:
            cars.append(p)
            p = u(p + 0x10)
        g.call(0x4A53F0, eax=press(g))
        g.wait(lambda: u(0x591B08), 30, "the first car")
        for i, c in enumerate(cars):
            g.w32(u(GF) + 0xC24, c)
            button = u(0x7982765C + 4 * u(c + 0x174))
            g.call(0x797890F0, eax=button)
            slots = [u(0x8DA168 + 4 * k) for k in range(16)]
            slot = next(s for s in slots if u(u(s + 4) + 0xB0) == c)
            g.call(0x4A5920, eax=slot)
            g.wait(lambda c=c: u(0x591B14) == c + 0x20 and u(0x591B08), 30, f"car {i}")
            body = u(c + 0x20 + 0x194) + 0x5C
            shape = g.call(0x43D660, eax=u(0x591B10), edx=body)[0]
            box = g.call(0x43E360, eax=shape)[0]
            z = [v[::-1].hex() for v in (g.rd(box + 0x10, 4), g.rd(box + 0x14, 4))]
            place = [g.rd(a, 4)[::-1].hex() for a in (0x591B24, 0x591B28)]
            folder = g.rd(body, 32).split(b"\0")[0].decode()
            out.append(" ".join([str(i), folder, *z, *place]))
            lengths.append(z)
            if i % 20 == 0:
                print(out[-1], struct.unpack(">f", bytes.fromhex(place[1])), flush=True)
    with open(H + "/ui-race-setup_lengths.json", "w") as f:
        json.dump(lengths, f)
        f.write("\n")
    with open(H + "/../../../rust/crates/fr3-ui/tests/data/ui-race-setup_cars.txt", "w") as f:
        f.write("\n".join(out) + "\n")


def press(g):
    a = g.scratch(0) + 0x60
    g.wr(a, struct.pack("<II", 0, 1))
    return a


if __name__ == "__main__":
    main(*sys.argv[1:])
