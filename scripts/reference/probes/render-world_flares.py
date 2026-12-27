#!/usr/bin/env python3
"""The quad whose pixels tell how much of a flare is hidden (0x447790), at many sizes of the view, from the ORIGINAL's code.

  ~/.local/share/fr3-tools/venv/bin/python render-world_flares.py > rust/crates/fr3-render/tests/data/flare-quads.txt
One line for each call: width and height of the view, size of the kind (8 sun, 4 lamps), centre; the quad's left, top, right, bottom; the number of pixels that it counts for."""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu  # noqa: E402

SIZES = [(640, 480), (640, 240), (1280, 720), (1920, 1080), (3840, 2160), (5120, 1440), (5120, 2160), (7680, 2160), (7680, 4320), (10240, 4320)]


def main():
    e = Emu(None)
    vertices, kind, place = e.alloc(4 * 0x1C), e.alloc(0x60), e.alloc(16)
    e.hook(0x41E260, lambda e: vertices)
    for a in (0x41E310, 0x416650, 0x416840, 0x416A10, 0x41DFC0):
        e.hook(a, lambda e: 0)
    for w, h in SIZES:
        for size in (8, 4):
            e.wf32(0x73A470, 0.0, 0.0, float(w), float(h))
            e.wu32(kind + 0x40, size)
            x, y = w / 2, h / 2
            e.wf32(place, x, y, 0.5, 1.0)
            total = e.call(0x447790, eax=kind, edx=place).eax
            corners = [e.rf32(vertices + 0x1C * i, 2) for i in range(4)]
            xs, ys = zip(*corners, strict=True)
            print(w, h, size, x, y, min(xs), min(ys), max(xs), max(ys), total)


if __name__ == "__main__":
    main()
