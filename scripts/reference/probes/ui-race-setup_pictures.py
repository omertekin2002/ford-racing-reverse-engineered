#!/usr/bin/env python3
"""Pictures of the race setup pages of the running original, with the script of passes and keys that leads to each, so that the port can draw the same ones.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-race-setup_pictures.py INSTANCE DIR [WIDTHxHEIGHT] [more]
       `INSTANCE rust/crates/fr3-render/tests/data/ui-race-setup_pictures 640x480 more` makes the data of the test in fr3-render.
       Writes DIR/script.txt (lines of `ui-race-setup_port.py` and `shot NAME X ANGLE`) and DIR/NAME.png. The car stands at x 0.75, angle 9.2 unless the
       script says otherwise (`!NAME,X,ANGLE`)."""

import importlib.util
import os
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("live", H + "/ui-race-setup_live_pages.py")
L = importlib.util.module_from_spec(sp)
sp.loader.exec_module(L)

PAGES = (
    ("mode", "cmode", {}, "40 !mode right 4 right 14 !mode3"),
    ("mode2", "cmode", dict(flow=3, help_=0), "40 !help enter 4 right 4 right 20 !mode_split"),
    ("car", "car", dict(cars=(60, 0)), "30 !class down 14 down 14 !class2 up 14 enter 90 !car right 60 !car2 c 60 !livery down 60 !car3 pgdn 70 !car4"),
    ("track", "track", dict(cars=(20, 0)), "30 !location down 14 !refused down 14 down 14 enter 90 !track right 30 !track2 right 260 !track3"),
    ("ropt", "ropt", {}, "30 !options down 20 !laps down 20 !opponents down 14 right 20 !field"),
)
# other cars, also on their way in, a locked one, the cup, the loading page
MORE = (
    ("cup", "car", dict(module=5, cars=(149 - 8, 0)), "90 left 60 !cup2,3.5,4.0"),
    ("mode_road", "track", dict(cars=(112, 0), mode=9), "30 down 20 !mode_refused up 14 up 14 enter 90 left 30 !track4"),
    ("truck", "car", dict(cars=(135, 0)), "30 enter 90 right 3 right 60 c 40 !truck2,0.75,6.0 pgdn 70 right 40 !truck3,0.75,0.3"),
    ("ropt2", "ropt", dict(flow=3, mode=8), "30 !relay down 14 down 14 right 14 !catch_up2"),
    ("loading", None, {}, "!loading"),
)


class Pictures(L.Live):
    def changes(s, show):
        pass

    def show(s):
        """Like the one of the live pages, but the passes that still draw the page before are written down: the blinking of the selection ring goes on in them."""
        g = s.g
        g.w32(L.FORCED, s.module)
        g.w32(L.UISTATE, 2)
        for _ in range(200):
            g.wr(0x5879F4, struct.pack("<f", 1 / 60))
            g.step()
            if g.module == s.module and s.u(L.UISTATE) == 4:
                break
            if s.shown:
                s.out.append(f"> pass {struct.pack('>f', 1 / 60).hex()}")
        else:
            raise RuntimeError(f"the page did not open: {g.where()}")
        s.shown = True
        s.out.append(f"> open {s.u(s.gf + 0xBA4)}")

    def one(s, dt, keys):
        # the plugin reads its page keys from the keyboard itself
        if keys == ["pgdn"]:
            s.g.xdo("keydown", "Next")
            time.sleep(0.4)
            keys_ = ()
        else:
            keys_ = keys
        n = len(s.out)
        r = super().one(dt, keys_)
        if keys_ is not keys:
            s.g.xdo("keyup", "Next")
            s.out[n] += " pgdn"
        return r

    def take(s, name, x=0.75, angle=9.2):
        g = s.g
        g.wf(0x591B2C, float(angle))
        g.wf(0x591B1C, float(x))
        g.wr(0x5879F4, struct.pack("<f", 0.0))
        g.step()
        s.out.append(f"shot {name} {x} {angle}")
        # the back buffer: a screenshot of the window can show an older picture
        g.presented(f"{s.dir}/{name}.png")

    def loading(s):
        """0x4b7660 draws the page twice and shows it."""
        g = s.g
        s.out += [f"= loading | loading 26 flow 2 mode 1 cars 0,0 last 0 help 1 level 1 catch 1 net 0 |  | {s.size[0]} {s.size[1]}", "> open 0", "> pass 3c888889", "shot loading 0.75 9.2"]
        g.call(0x4B7660, stack=[0, 1])
        g.presented(f"{s.dir}/loading.png")
        g.call(0x4B76C0)

    def play(s, title, screen, state, script):
        if not screen:
            s.loading()
            return
        s.screen = screen
        s.begin(title, screen, state)
        s.show()
        i = 0
        for w in script.split():
            if w[0] == "!":
                s.take(*w[1:].split(","))
            elif w.isdigit():
                for _ in range(int(w)):
                    i += 1
                    s.one(1 / 60 if i % 5 else 1 / 45, ())
            else:
                s.one(1 / 60, [w])


def main(n, out, size="640x480", more=""):
    os.makedirs(out, exist_ok=True)
    with Game(int(n), size=size) as g:
        g.screen("GAME_FLOW")
        g.freeze()
        g.every_step_draws()
        s = Pictures(g, tuple(map(int, size.split("x"))))
        s.dir, s.shown = out, False
        text = L.Q.header(s)
        for title, screen, state, script in MORE if more else PAGES:
            s.play(title, screen, L.Q.state(**state), script)
        g.run()
    with open(out + "/script.txt", "w") as f:
        f.write("\n".join(text + s.out) + "\n")


if __name__ == "__main__":
    main(*sys.argv[1:])
