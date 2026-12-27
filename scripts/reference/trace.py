#!/usr/bin/env python3
"""Deterministic comparison rig: run the ORIGINAL game's simulation tick by tick, offline or live, with scripted controls, and print the cars.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY trace.py emu  SNAPSHOT TICKS [--script S] [--index I] [--every K] [--cars 0,1|all] [--fields pos,vel,..] [--json] [--out F] [--handover]
  $PY trace.py live N TICKS --race "TRACK car=.. mode=.. laps=.. ai=.." [same options] [--snapshot DIR]    lockstep on the running game (snapshot taken at GO)
  $PY trace.py check SNAPSHOT LIVE.json       replays a live JSON trace in the emulator from its snapshot and reports the first tick where any bit differs
  $PY trace.py diff A.json B.json [--tol T]   first divergence and largest difference per field of two traces (any program that writes the same JSON)

SCRIPT: comma list of  TICK:key=value[;key=value..]   keys t throttle, b brake, h handbrake, s steer (-1..1, + right), n boost, u gear up, d gear down; a value
holds until it is changed (u, d are one key press each: manual gears only). Example: "0:t=1,120:s=0.5,180:s=0;b=1;t=0". A file name works too (one entry per line).
JSON: {"meta":{...}, "ticks":[{"tick":n,"world":{...},"cars":[{field:value}]}]} ; floats are printed so that they parse back to the same f32.
SNAPSHOT is a directory written by navigate.py (between two ticks!). Importable: Sim(snapshot).tick(n), .cars(), .state(c), .controls(c,..), .call(..)."""

import os
import sys
import json
import struct
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from navigate import View, Game

KEYS = dict(
    t="throttle",
    b="brake",
    h="handbrake",
    s="steer",
    n="boost",
    u="gear_up",
    d="gear_down",
)


def script(s):
    if s and os.path.exists(s):
        s = ",".join(
            line.split("#")[0].strip() for line in open(s) if line.split("#")[0].strip()
        )
    ev = {}
    for e in filter(None, (s or "").split(",")):
        t, _, r = e.partition(":")
        d = ev.setdefault(int(t), {})
        for kv in r.split(";"):
            k, v = kv.split("=")
            d[KEYS[k.strip()]] = float(v)
    cur = {}

    def at(i):
        cur.pop("gear_up", 0)
        cur.pop("gear_down", 0)
        cur.update(ev.get(i, {}))
        return cur

    return at


def make_emu(snapshot, fpcw):
    """emu.Emu without its per-block and per-write Python callbacks (about 12 times faster) and with a flat GDT (the CRT pops segment registers)."""
    import emu
    from unicorn import Uc, UC_HOOK_BLOCK, UC_HOOK_MEM_WRITE, UC_HOOK_CODE
    import unicorn.x86_const as X

    add = Uc.hook_add
    Uc.hook_add = lambda u, t, f, *a, **k: (
        None if t in (UC_HOOK_BLOCK, UC_HOOK_MEM_WRITE) else add(u, t, f, *a, **k)
    )
    try:
        e = emu.Emu(snapshot, fpcw=fpcw)
    finally:
        Uc.hook_add = add
    u = e.u
    G = 0xF0000000
    u.mem_map(G, 0x1000)
    # FS -> the TEB of the game's main thread (found by its self pointer and stack), so that uncontended locks in the system DLLs work
    teb = 0
    esp = e.ru32(0x8FDC28)
    idx = json.load(open(snapshot + "/index.json")) if snapshot else []
    for a, n, _perm in idx:
        if 0x7F000000 <= a < 0x80000000 and n < 0x200000:
            b = e.r(a, n)
            for o in range(0, n, 0x1000):
                if struct.unpack_from("<I", b, o + 0x18)[0] == a + o:
                    hi, lo = struct.unpack_from("<II", b, o + 4)
                    if lo <= esp < hi or not teb:
                        teb = a + o

    def d(acc, base=0):
        return struct.pack(
            "<HHBBBB", 0xFFFF, base & 0xFFFF, base >> 16 & 255, acc, 0xCF, base >> 24
        )

    e.teb = teb
    u.mem_write(G, bytes(8) + d(0x9B) + d(0x93) + d(0x93, teb))
    u.reg_write(X.UC_X86_REG_GDTR, (0, G, 0x1F, 0))
    u.reg_write(X.UC_X86_REG_CS, 8)
    for r in ("SS", "DS", "ES", "FS", "GS"):
        u.reg_write(getattr(X, "UC_X86_REG_" + r), 24 if r == "FS" else 16)

    def hook(a, fn, pop=0):  # replace the function at a: fn(e) -> EAX or None
        def h(u, addr, size, _):
            v = fn(e)
            sp = u.reg_read(X.UC_X86_REG_ESP)
            (ret,) = struct.unpack("<I", u.mem_read(sp, 4))
            if v is not None:
                u.reg_write(X.UC_X86_REG_EAX, v & 0xFFFFFFFF)
            u.reg_write(X.UC_X86_REG_ESP, sp + 4 + pop)
            u.reg_write(X.UC_X86_REG_EIP, ret)

        return u.hook_add(UC_HOOK_CODE, h, None, a, a)

    def watch(a, fn):
        return u.hook_add(
            UC_HOOK_CODE, lambda u, addr, size, _: fn(e), None, a, a
        )  # fn runs when a is reached; nothing is replaced

    e.hook, e.watch = hook, watch
    e._wr = lambda *a: None
    return e


class Sim(View):
    """The original's game tick 0x49a6a0(draw = 0, step = 1) on a snapshot."""

    def __init__(s, snapshot, index=None, fpcw=0x1E7F):
        s.e = make_emu(snapshot, fpcw)
        s.call = s.e.call
        s.n = 0
        # the announcer runs on the system's sound device: silent offline (is playing = no), so an intro that waits for speech goes on at once
        for a in (0x475C80, 0x475D40, 0x475D60):
            s.e.hook(a, lambda e: 0)
        for a in (0x40A4E0, 0x40A860):
            s.e.hook(a, lambda e: None)  # debug log and logfile_*.out: file output
        s.e.hook(0x40A640, s._assertion)
        if index:
            s.e.wu32(0x592C10, index)
        s.index = s.e.ru32(0x592C10)

    def _assertion(s, e):
        t = e.r(e.ru32(e.reg("esp") + 4), 200).split(b"\0")[0].decode("latin1")
        s.failed = f"the exe asserts: {t!r}"
        e.u.emu_stop()

    failed = None

    def rd(s, a, n):
        return s.e.r(a, n)

    def wr(s, a, d):
        s.e.w(a, d)

    def scratch(s, n):
        s._q = getattr(s, "_q", 0) or s.e.alloc(256)
        return s._q

    def tick(s, n=1):
        for _ in range(n):
            s.e.wu32(0x592C10, s.index)
            try:
                s.e.call(0x49A6A0, eax=0, edx=1, max_insn=0)
            except (RuntimeError, AssertionError) as x:
                raise RuntimeError(
                    f"tick {s.n}: {s.failed or x}; exe addresses on the stack: {s.stack()}"
                ) from None
            s.n += 1

    def stack(s, n=400):
        p = s.e.reg("esp")
        return " ".join(
            f"{v:x}"
            for v in struct.unpack(f"<{n}I", s.rd(p, 4 * n))
            if 0x401000 <= v < 0x542000 and s.rd(v - 5, 1) == b"\xe8"
        )

    def handover(s):
        for c in s.cars():
            if s._u(c[2] + 0x11C) == 5:
                s.e.call(0x4E6270, eax=s._u(c[1] + 0xC))


def run(x, ticks, ctl, every, which, step, rows=None, tail=None):
    """ctl None: write no controls (replay). tail: stop that many ticks after the race has ended (race state 1)."""
    rows = [] if rows is None else rows
    x._held = {}

    def snap(i):
        c = x.cars()
        rows.append(
            dict(
                tick=i,
                world=x.world(),
                cars=[
                    x.state(q) for k, q in enumerate(c) if which is None or k in which
                ],
            )
        )

    snap(0)
    for i in range(ticks):
        k = ctl(i) if ctl else {}
        human = [c for c in x.cars() if x._u(c[2] + 0x11C) == 5] if ctl else []
        if human:
            x.controls(human[0], **k)
        step()
        if (i + 1) % every == 0:
            snap(i + 1)
        if tail is not None and rows[-1]["world"]["race_state"] == 1:
            if not tail:
                break
            tail -= 1
    return rows


def rnd(o):
    """shortest decimal that is the same f32"""
    if isinstance(o, float):
        if o != o or o in (float("inf"), float("-inf")):
            return str(o)
        for d in (6, 7, 8, 9):
            v = float(f"%.{d}g" % o)
            if abs(v) < 3.4e38 and struct.pack("<f", v) == struct.pack("<f", o):
                return v
        return o
    if isinstance(o, dict):
        return {k: rnd(v) for k, v in o.items()}
    if isinstance(o, list):
        return [rnd(v) for v in o]
    return o


def flat(row):
    for k, v in row["world"].items():
        yield "world." + k, v
    for i, c in enumerate(row["cars"]):
        for k, v in c.items():
            if isinstance(v, list):
                yield from ((f"car{i}.{k}[{j}]", w) for j, w in enumerate(v))
            else:
                yield f"car{i}.{k}", v


def diff(a, b, tol=0.0, show=12):
    B = {r["tick"]: r for r in b["ticks"]}
    first = None
    big = {}
    n = 0
    for r in a["ticks"]:
        if r["tick"] not in B:
            continue
        n += 1
        q = dict(flat(B[r["tick"]]))
        bad = []
        for k, v in flat(r):
            w = q.get(k)
            if w is None or v is None or isinstance(v, str) or isinstance(w, str):
                d = 0 if v == w else 1.0
            else:
                d = abs(v - w)
            if d > tol:
                bad.append((k, v, w))
                big[k] = max(big.get(k, (0, 0)), (d, r["tick"]))
        if bad and first is None:
            first = (r["tick"], bad)
    print(f"{n} common ticks")
    if not n:
        print("NOTHING COMPARED")
        return False
    if not first:
        print("identical" if tol == 0 else f"equal within {tol}")
        return True
    print(f"first difference at tick {first[0]}: {len(first[1])} fields")
    [print("  ", k, v, w) for k, v, w in first[1][:show]]
    print("largest differences:")
    [
        print(f"   {k}: {d:g} at tick {t}")
        for k, (d, t) in sorted(big.items(), key=lambda x: -x[1][0])[:show]
    ]
    return False


def show(t, fields, out):
    rows = [
        [
            "tick",
            "time",
            "car",
            *sum(
                (
                    [f"{f}.{j}" for j in range(len(t["ticks"][0]["cars"][0][f]))]
                    if isinstance(t["ticks"][0]["cars"][0][f], list)
                    else [f]
                    for f in fields
                ),
                [],
            ),
        ]
    ]
    for r in t["ticks"]:
        for i, c in enumerate(r["cars"]):
            rows.append(
                [
                    r["tick"],
                    "%.4f" % r["world"]["game_time"],
                    i,
                    *sum(
                        (
                            list(c[f]) if isinstance(c[f], list) else [c[f]]
                            for f in fields
                        ),
                        [],
                    ),
                ]
            )
    print(
        "\n".join(
            "\t".join("%.9g" % v if isinstance(v, float) else str(v) for v in r)
            for r in rows
        ),
        file=out,
    )


def main():
    a = sys.argv[1:]

    def opt(k, d=None):
        return a[a.index(k) + 1] if k in a else d

    if len(a) < 3:
        sys.exit(__doc__)
    if a[0] == "diff":
        sys.exit(
            0
            if diff(
                json.load(open(a[1])), json.load(open(a[2])), float(opt("--tol", 0))
            )
            else 1
        )
    if a[0] == "check":
        L = json.load(open(a[2]))
        m = L["meta"]
        s = Sim(a[1], m["index"])
        if m.get("handover"):
            s.handover()
        r = run(s, m["ticks"], script(m["script"]), m["every"], m["cars"], s.tick)
        sys.exit(0 if diff(L, dict(ticks=rnd(json.loads(json.dumps(r))))) else 1)
    n = int(a[2])
    which = (
        None
        if opt("--cars", "0") == "all"
        else [int(x) for x in opt("--cars", "0").split(",")]
    )
    every = int(opt("--every", 1))
    sc = opt("--script", "")
    f = opt("--fields", "pos,vel,fwd,speed,gear,rpm,thr,brk,steer_in,angle").split(",")
    out = open(opt("--out"), "w") if "--out" in a else sys.stdout
    meta = dict(
        source=a[0],
        ticks=n,
        script=sc,
        every=every,
        cars=which,
        handover="--handover" in a,
    )
    t0 = time.time()
    if a[0] == "emu":
        s = Sim(a[1], int(opt("--index", 0)))
        meta.update(snapshot=a[1], index=s.index)
        if meta["handover"]:
            s.handover()
        rows = run(s, n, script(sc), every, which, s.tick)
    elif a[0] == "live":
        from navigate import kv

        r = opt("--race", "JAPBF").split()
        meta.update(race=" ".join(r), index=int(opt("--index", 13)))
        with Game(int(a[1]), index=meta["index"]) as g:
            g.unlock_all()
            g.race(r[0], **kv(r[1:]))
            g.wait_go()
            meta["fpcw"] = g.fpcw
            if "--snapshot" in a:
                g.snapshot(opt("--snapshot"))
            if meta["handover"]:
                g.handover()
            g.scripted()
            t0 = time.time()
            rows = run(g, n, script(sc), every, which, g.step)
    else:
        sys.exit(__doc__)
    t = rnd(dict(meta=meta, ticks=rows))
    if "--json" in a:
        json.dump(t, out)
    else:
        show(t, f, out)
    print(f"{n} ticks in {time.time() - t0:.1f} s", file=sys.stderr)


if __name__ == "__main__":
    main()
