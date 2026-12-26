#!/usr/bin/env python3
"""The cells of tracks with their radii and the lines that hide things, from the running ORIGINAL after loading: test data for fr3-render.

  ~/.local/share/fr3-tools/venv/bin/python render-world_grid.py N OUTDIR TRACK[:CAR[:AI]] ... [--snapshots]
OUTDIR/grid_TRACK.txt; numbers with a point are the bits of an f32 in hexadecimal:
  grid COLUMNS ROWS SIZE X Z
  cell COLUMN ROW GROUND RADIUS. RADIUS. WALL      the radii of 0x460f37 in space and on the ground; whether it has ground; whether a line goes through it
  wall end(3). end(3). normal(3). OFFSET.          0x8957cc
--snapshots: also a snapshot directory OUTDIR/snap_TRACK, 20 steps after GO, for render-world_random.py and render-cars_draws.py."""

import os
import struct
import sys

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")


def bits(numbers):
    return " ".join(struct.pack(">f", x).hex() for x in numbers)


def grid(g, track):
    u, f = g._u, g._f
    columns, rows, lines = u(0x894D20), u(0x894D24), u(0x894D00)
    out = [f"track {track}", f"grid {columns} {rows} {bits(f(0x894D38, 3))}"]
    for row in range(rows):
        line = u(lines + 4 * row)
        for column in range(columns):
            cell = u(line + 4 * column)
            if cell:
                out.append(f"cell {column} {row} {int(u(cell + 4) != 0)} {bits(f(cell + 8, 2))} {u(cell + 0x1C)}")
    for i in range(u(0x8957C0)):
        n = f(0x8957CC + 0x38 * i, 14)
        out.append(f"wall {bits([*n[:3], *n[4:7], *n[8:11], n[12]])}")
    return "\n".join(out) + "\n"


def main():
    from navigate import Game

    a = [x for x in sys.argv[1:] if x != "--snapshots"]
    with Game(int(a[0])) as g:
        g.unlock_all()
        for spec in a[2:]:
            track, car, ai = (spec.split(":") + ["COBRA", "1"])[:3] if ":" in spec else (spec, "COBRA", "1")
            g.race(track, car=car, laps=2, ai=int(ai))
            open(f"{a[1]}/grid_{track}.txt", "w").write(grid(g, track))
            if "--snapshots" in sys.argv:
                g.wait_go(timeout=400)
                g.handover()
                g.freeze()
                g.drawing(True)
                g.step(20)
                g.snapshot(f"{a[1]}/snap_{track}")
            print(track, flush=True)


if __name__ == "__main__":
    main()
