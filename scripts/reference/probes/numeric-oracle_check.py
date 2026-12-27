#!/usr/bin/env python3
"""Second proof of the rig, offline.  ~/.local/share/fr3-tools/venv/bin/python numeric-oracle_check.py controls|rng SNAPSHOT [TICKS [manual]]
controls: drives the human car once through the exe's own input handlers and once through View.controls(); the whole model, car data, body and every car must stay bit-equal.
live:   numeric-oracle_check.py live N WORKDIR [pages] [replay] [keys]
  pages: opens the controls pages 0x2c 0x2d 0x2e 0x2f 0x30.  keys: manual gears with real key presses against View.controls().
  replay: records a race (WEAVE), plays it, compares the replay with the race car by car and the replay in the emulator with the live one.
rng: changes both random generators in the start state; prints whether any car moves differently.
SNAPSHOT: a clean one (navigate.py ... --snapshot)."""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import trace as T


def handlers(s, c, k, st):
    """what one input poll does for a player whose keys are in state k: pressed (1) on the first pass, held (3) after it, idle (4); here held also acts on the first pass"""
    q = s.scratch(64)
    s.wr(q, bytes(64))
    s.wr(q + 0x14, struct.pack("<f", 1.0))
    m = c[0]

    def F(a, v=1.0):
        return (s.wr(q + 0x14, struct.pack("<f", v)), s.call(a, eax=m, edx=q))

    def new(n):
        return k.get(n) and not st.get(n)

    F(0x496FC0) if k.get("throttle") else F(0x497040)
    F(0x497060) if k.get("brake") else F(0x4970E0)
    if new("gear_down"):
        F(0x496C00)
    elif not k.get("gear_down"):
        F(0x496C30)
    if new("gear_up"):
        F(0x496B90)
    elif not k.get("gear_up"):
        F(0x496BC0)
    F(0x497100) if k.get("handbrake") else F(0x497110)
    z = k.get("steer", 0)
    F(0x4976C0) if z < 0 else F(0x4977A0)
    F(0x4977C0) if z > 0 else F(0x4978A0)
    p = q + 0x20
    s.wr(p, bytes(4))
    s.call(
        0x497140 if new("boost") else 0x4971C0 if k.get("boost") else 0x497180,
        eax=p,
        edx=q,
    )
    st.clear()
    st.update({a: b for a, b in k.items() if b})


SC = "0:t=1,20:n=1,40:n=0,90:u=1,100:s=1,130:s=0,150:u=1,200:s=-1,220:s=0,260:h=1,290:h=0,300:b=1;t=0,330:d=1,360:b=0;t=1,400:n=1,460:n=0,480:h=1;s=1,500:h=0;s=0"


def raw(s):
    return [
        (s.rd(c[0], 0x160), s.rd(c[2], 0x210), s.rd(s._u(c[1] + 0x2C), 0x670))
        for c in s.cars()
    ]


def controls(snap, n):
    ok = True
    for manual in (0, 1) if len(sys.argv) < 5 else (1,):
        S = [T.Sim(snap), T.Sim(snap)]
        st = {}
        ctl = T.script(SC)
        shift = []
        miss = {}
        for s in S:
            s.wr(0x8D9A40 + s._u(0x8D9830) * 0x1DC, struct.pack("<I", 1 - manual))
            for c in s.cars():
                s.wr(c[2] + 0x1D9, b"\2")
            s.call(
                0x496500, eax=0x4F4050
            )  # RACING_BOOST's start routine, so that the boost button does something
        for i in range(n):
            k = dict(ctl(i))
            a, b = S
            handlers(a, a.cars()[0], k, st)
            b.controls(b.cars()[0], **k)
            wa, wb = (x._u(x.cars()[0][0] + 4) for x in S)
            a.tick()
            b.tick()
            g = a.state(a.cars()[0])["gear"], b.state(b.cars()[0])["gear"]
            if not shift or shift[-1][1] != g[0]:
                shift.append((i + 1, g[0]))
            if wa != wb:
                miss.setdefault("input word", (i, hex(wa), hex(wb)))
            for j, (x, y) in enumerate(zip(raw(a), raw(b), strict=False)):
                for nm, u, v in zip(("model", "car", "body"), x, y, strict=False):
                    for o in range(0, len(u), 4):
                        if u[o : o + 4] != v[o : o + 4]:
                            miss.setdefault(
                                f"car{j} {nm}+{o:#x}",
                                (i + 1, u[o : o + 4].hex(), v[o : o + 4].hex()),
                            )
        print(
            "manual" if manual else "automatic",
            "gears (tick, gear):",
            shift,
            "charges left",
            S[0].state(S[0].cars()[0])["nboost"],
            "speed",
            S[0].state(S[0].cars()[0])["speed"],
        )
        ok &= not miss
        print("  ", "bit-equal over", n, "ticks" if not miss else f"ticks: NO {miss}")
    return ok


def rng(snap, n):
    R = []
    for d in ((0, 0), (0x1234567, 0), (0, 0x1234567)):
        s = T.Sim(snap)
        for a, x in zip((0x592620, 0x59261C), d, strict=False):
            s.wr(a, struct.pack("<I", s._u(a) ^ x))
        R.append(
            dict(ticks=T.run(s, n, T.script("0:t=1,200:s=.4,260:s=0"), 1, None, s.tick))
        )
    for r, nm in zip(
        R[1:], ("game generator changed", "app generator changed"), strict=False
    ):
        for a in R[0]["ticks"] + r["ticks"]:
            a["world"].pop("rng", 0)
            a["world"].pop("rng_app", 0)
        print("==", nm)
        T.diff(R[0], r)


def live(n, w, what):
    from navigate import Game, MODULES
    import shutil

    os.makedirs(w, exist_ok=True)
    W = "0:t=1,100:s=0.35,140:s=-0.35,180:s=0,260:t=0;b=1,300:b=0;t=1;s=0.6,330:s=0;h=1,350:h=0;s=-0.5,400:s=0"
    import time

    with Game(n) as g:
        g.unlock_all()
        for m in (0x2E, 0x30, 0x2C, 0x2F, 0x2D) if "pages" in what else ():
            try:
                g.screen(m)
                g.shot(f"{w}/{m:02x}.png")
                print("ok", hex(m), MODULES[m], flush=True)
            except Exception as e:
                print("FAILED", hex(m), repr(e)[:200], flush=True)
            if m == 0x2D:
                g.stop()
                g.boot()
                g.unlock_all()  # its question box would stay open
        if "keys" in what:
            r = {}
            plan = {2: "Up", 150: "period", 300: "period", 440: "comma"}
            for how in ("keys", "controls"):
                g.race("JAPBF", car="COBRA", ai=0, manual=True)
                g.wait_go()
                g.drawing(False)
                c = g.cars()[0]
                rows = []
                if how == "controls":
                    g.keyboard(False)
                for i in range(520):
                    if how == "keys":
                        if i in plan:
                            g.xdo("keydown", plan[i])
                            time.sleep(0.25)
                        if i - 6 in plan and plan[i - 6] != "Up":
                            g.xdo("keyup", plan[i - 6])
                            time.sleep(0.25)
                    else:
                        k = r["plan"].get(i, {})
                        g.controls(
                            c, float(i >= r["t0"]), gear_up=k == "u", gear_down=k == "d"
                        )
                    wd = g._u(c[0] + 4)
                    g.step()
                    s = g.state(c)
                    s["word"] = g._u(c[0] + 4)
                    rows.append((wd, s))
                g.xdo("keyup", "Up")
                g.keyboard()
                r[how] = rows
                if (
                    how == "keys"
                ):  # the tick in which a request was served: gear requests show in the word read before that tick
                    r["t0"] = next(i for i, (x, _) in enumerate(rows) if x & 8)
                    r["plan"] = {
                        i: "u" if x & 0x80 else "d"
                        for i, (x, _) in enumerate(rows)
                        if x & 0x180
                    }
                    print(
                        "requests seen before tick", r["plan"], "throttle from", r["t0"]
                    )
            for how in ("keys", "controls"):
                print(
                    how,
                    "gears",
                    [
                        (i, s["gear"])
                        for i, (_, s) in enumerate(r[how])
                        if i == 0 or r[how][i - 1][1]["gear"] != s["gear"]
                    ],
                )
            d = next(
                (
                    (i, f, a[f], b[f])
                    for i, ((_, a), (_, b)) in enumerate(
                        zip(r["keys"], r["controls"], strict=False)
                    )
                    for f in a
                    if a[f] != b[f] and f not in ("word", "steer_in")
                ),
                None,
            )
            print(
                "keys == controls, 520 ticks" if d is None else f"first difference {d}",
                flush=True,
            )
        if "replay" in what:
            g.w32(0x8FDC34, 13)
            g.race("JAPBF", car="COBRA", ai=5)
            g.wait_go()
            g.scripted()
            a = T.run(g, 600, T.script(W), 1, None, g.step)
            g.scripted(False)
            g.replay()
            print(
                "replay loaded",
                g.where(),
                "mode",
                g._u(g._u(0x595260) + 12),
                flush=True,
            )
            g.snapshot(w + "/snap")
            g.scripted()
            b = T.run(g, 780, None, 1, None, g.step)
            go = next(i for i, x in enumerate(b) if x["world"]["race_state"] == 3)
            print("GO at replay tick", go)

            def strip(rows, o):
                return dict(
                    ticks=[
                        dict(tick=i, world={}, cars=x["cars"])
                        for i, x in enumerate(rows[o : o + 580])
                    ]
                )

            print("== the replay against the race it recorded")
            T.diff(strip(a, 0), strip(b, go))
            s = T.Sim(w + "/snap", 13)
            e = []
            try:
                T.run(s, 780, None, 1, None, s.tick, e)
            except RuntimeError as x:
                print("EMULATOR STOPPED", x)
            print("== the replay: live against emulator")
            T.diff(dict(ticks=b), dict(ticks=e))
            shutil.rmtree(w + "/snap")
    return True


if __name__ == "__main__":
    if sys.argv[1:2] == ["live"]:
        live(int(sys.argv[2]), sys.argv[3], sys.argv[4:] or ["pages", "keys", "replay"])
        sys.exit()
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    n = int(sys.argv[3]) if len(sys.argv) > 3 else 600
    sys.exit(not dict(controls=controls, rng=rng)[sys.argv[1]](sys.argv[2], n))
