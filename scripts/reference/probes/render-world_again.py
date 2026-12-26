#!/usr/bin/env python3
"""What moves on a track when the ORIGINAL makes a race again (RESTART): test data for fr3-render, from the running game.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY render-world_again.py N TRACK OUT.txt [PICTURES]
Races PICTURES (120) drawn steps after GO, then takes the way of RESTART (stage 0x14 of 0x49a8e0) and stops before the first tick of the new race. Lines:
  track NAME
  before KIND ..   state at the end of the first race: motion N PHASE | texture NAME TIMER INDEX SHOWN | mover N TIME SKELETON PLAYING INSIDE | skeleton N TIME
  after KIND ..    the same in the new race
Between the two lie the last step of the old race and the first of the new one. It also prints both states and that at the start of the first race, with the leaves in the
boxes (0x89b2f0)."""

import os
import sys

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
KIND = "- WATERFALL WATER ARROWSLEFT ROTOR SURF WAVES WAVES2".split()


def main():
    from navigate import Game

    def state(first):
        u, f = g._u, g._f
        def text(a):
            return g.rd(a, 40).split(b"\0")[0].decode("latin1").upper()
        db = 0x751B40 + (u(0x894DA0) >> 8 & 15) * 0x118
        out = []
        names = [text(u(u(db + 0x98) + 4 * i)) for i in range(u(db + 0xC8))]
        for i in range(u(0x896C00)):
            a = 0x896C04 + 0x4C * i
            out.append(f"motion {names.index(KIND[u(a)])} {f(a + 4)!r}")
        textures, titles, count = u(db + 0xF8), u(db + 0x108), u(db + 0xF0)
        now = [u(textures + 4 * j) for j in range(count)]
        first = first or now
        for i in range(16):
            a = 0x894E40 + 0x98 * i
            own = u(a)
            if own >= count:
                continue
            others = [j for j in range(count) if j != own and first[j] == now[own]]
            shown = others[0] if others else own
            out.append(f"texture {text(u(titles + 4 * own))} {f(a + 12)!r} {u(a + 20)} {text(u(titles + 4 * shown))}")
        for i in range(u(0x894D34)):
            a = u(0x894D10) + 0x28 * i
            out.append(f"mover {i} {f(a + 8)!r} {f(a + 12)!r} {u(a + 0x20)} {u(a + 0x24)}")
        times, a = [], u(0x894D14)
        while a:
            times.append(f(a + 8))
            a = u(a + 16)
        out += [f"skeleton {i} {t!r}" for i, t in enumerate(reversed(times))]
        # leaves of each box that have moved, and the age of the oldest
        leaves = []
        for i in range(u(0x590680)):
            at = u(0x89B340 + 128 * i)
            leaves.append((sum(u(at + 64 * k + 0x30) for k in range(128)), max(f(at + 64 * k + 0x38) for k in range(128))))
        return now, out, leaves

    n, track, path = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    pictures = int(sys.argv[4]) if len(sys.argv) > 4 else 120
    with Game(n) as g:
        g.unlock_all()
        g.race(track, laps=2, ai=1)
        fresh = state(None)
        g.wait_go(timeout=400)
        g.every_step_draws()
        human = g.cars()[0]
        g.scripted(True, draw=True)
        for _ in range(pictures):
            g.controls(human, throttle=1.0)
            g.step(1)
        before = state(fresh[0])
        g.scripted(False)
        g.call(0x49C190, 0x14, 0, 2)
        g.run()
        g.wait(lambda: g.race_state == 2, 30, "restart")
        g._loaded(True)
        after = state(fresh[0])
    lines = [f"track {track}"] + ["before " + x for x in before[1]] + ["after " + x for x in after[1]]
    open(path, "w").write("\n".join(lines) + "\n")
    for a, b, c in zip(fresh[1], before[1], after[1], strict=True):
        print(a, "|", b, "|", c)
    for i, x in enumerate(zip(fresh[2], before[2], after[2], strict=True)):
        print("leaf box", i, "moving, oldest:", *x)


if __name__ == "__main__":
    main()
