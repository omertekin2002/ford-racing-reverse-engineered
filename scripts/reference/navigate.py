#!/usr/bin/env python3
"""Drive the ORIGINAL game to any screen or any race, freeze it between two simulation ticks, call its functions, read car state.

  navigate.py N shell                          boot, unlock everything, then read commands from stdin (one per line, `help`)
  navigate.py N screen MODULE OUT.png [--keys "Down Return"]     open a UI module (name or number, see `modules`) and photograph it
  navigate.py N race TRACK [--car C] [--mode M] [--laps L] [--ai C1,C2,..|N] [--p2 CAR] [--difficulty 1..3] [--flow 1|2|3] [--manual]
                [--index I] [--wait go|intro|ticks:N] [--shot OUT.png] [--snapshot DIR] [--handover]   start a race; optional screenshot / clean snapshot
  navigate.py modules | tracks | cars | modes
N is your instance number. The instance is stopped at the end.

Importable (all of it works on the running game's memory; see docs/original/numeric-oracle.md):
  from navigate import Game
  with Game(10) as g:                     # boots, installs the tick gate, waits for the menu
      g.unlock_all(); g.screen('TRACK_SELECT'); g.shot('x.png')
      g.race('JAPBF', car='COBRA', mode='RACING', laps=2, ai=5, difficulty=2); g.wait_go()
      g.freeze(); c = g.cars()[0]; g.controls(c, 1.0, 0, 0, 0.0); g.step(60); print(g.state(c)['pos'])
      g.call(0x4a0250); g.snapshot('/dir')     # any function of the exe, on the game's own thread; a snapshot between two ticks
"""

import os
import sys
import time
import struct
import re
import subprocess

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fr3ref import Ref

GF, SES, UISTATE = 0x5917B4, 0x592278, 0x591A80
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../game/DATA/ASCII")
# ids 1..75 of gf+0xba8 (0x4a5d50); the exe's string table 0x59192c lacks one comma, so 0x42 and 0x43 are split here
MODULES = dict(
    enumerate(
        """- CAR_SELECT CHALLENGE_SELECT COLLECTION_MODE COLLECTION_STATUS COMPETITION_CAR_SELECT COMPETITION_DESCRIPTION COMPETITION_SELECT DRIVER_DETAILS
 DRIVER_NAME_ENTRY DRIVER_RATING DRIVER_RECORDS DRIVER_SELECT DRIVER_SETTINGS DRIVER_STATS FILE_AUTOSAVE FILE_LOAD FILE_LOAD_AT_BOOTUP FILE_SAVE GAME_FLOW
 GAME_FLOW_MULTIPLAYER HIGH_SCORE_NAME_ENTRY HIGH_SCORE_TABLE INSTRUCTIONS LANGUAGE LOADING_ATTRACT_MODE LOADING_RACE MULTIPLAYER_MODE NET_ALTER_SETTINGS
 NET_CAR_SELECT NET_CREATE NET_GAMES NET_LOBBY NET_MENU NET_QUICK_MATCH NET_SEARCH NET_POSITIONS NET_QUICK_SEARCH NET_OPTI_SEARCH_SETTINGS NET_OPTI_SEARCH
 NET_OPTI_MATCH_LIST NET_CONNECTING_TO_SERVER OPTIONS OPTIONS_AUDIO OPTIONS_CONTROLS_BUTTON_CONFIG OPTIONS_CONTROLS_CALIBRATION OPTIONS_CONTROLS_PLAYER
 OPTIONS_CONTROLS_STEERING_WHEEL OPTIONS_CONTROLS_TYPE OPTIONS_CREDITS OPTIONS_DISPLAY OPTIONS_GAME PAUSE_INSTRUCTIONS PAUSE_OPTIONS_PLAYER_1
 PAUSE_OPTIONS_PLAYER_2 POSITION_SCREEN RACE_END RACE_OPTIONS RACE_RESULTS REWARDS SCREEN_FREQUENCY SINGLEPLAYER_MODE START TRACK_SELECT TROPHY_COLLECTION
 VIEW_CAR ROUND_INTRO COMPETITION_INTRO ROUND_RESULTS COMPETITION_STATUS COMPETITION_RESULTS END_OF_ROUND END_OF_COMPETITION_SEQUENCE
 END_OF_ALL_COMPETITIONS DRIVERP_HIGH_SCORES ENTER_GAME_SERVER""".split()
    )
)
MODES = "- RACING RACING_BOOST ELIMINATION OVERTAKE DUEL DRAFTING RACELINE RELAY DRIVING_SKILLS SECONDS_OUT TIMEATTACK".split()
STATES = {1: "post-race", 2: "loading", 3: "racing", 4: "front end", 6: "pre-race"}
# The tick gate: machine code put into the unused tail of .bss (0x8fdc00..0x8fdfff, rwx), called instead of 0x4f90f0 at 0x49a5db, i.e. once per pass of
# the main loop, after input and gameflow and before the simulation tick. B+00 passes allowed (-1 = run free), B+04 passes that arrived, B+08 call request,
# B+0c fn, B+10.. eax edx ebx ecx, B+20 stack count, B+24 result eax, B+38 result edx, B+30 x87 control word, B+34 forced frame-table index (0 = leave),
# B+40.. stack arguments, B+300 strings, B+340 scratch, B+200 x87 state after the call (ST0 at +28). While the budget is 0 it serves calls and sleeps 1 ms at a time.
B = 0x8FDC00
CAVE = bytes.fromhex(
    "9c60ff0504dc8f00d93d30dc8f00a134dc8f0085c07405a3102c5900833d08dc8f0000746bdd3580dc8f00d92d30dc8f00892528dc8f008b0d20dc8f"
    "00e30aff348d3cdc8f0049ebf4a110dc8f008b1514dc8f008b1d18dc8f008b0d1cdc8f00ff150cdc8f008b2528dc8f00fca324dc8f00891538dc8f00"
    "dd3500de8f00dd2580dc8f00c70508dc8f0000000000eb8c833d00dc8f0000750e6a01b8e8145400ffd0e975ffffff7806ff0d00dc8f00619db8f090"
    "4f00ffe0"
)
MODEL = dict(
    thr=(0x30, "f"),
    brk=(0x34, "f"),
    hb=(0x38, "f"),
    clutch=(0x3C, "f"),
    steer_in=(0x44, "f"),
    angle=(0xCC, "f"),
    gear=(0x11, "b"),
    rpm=(0x8C, "f"),
    torque=(0x88, "f"),
    drive=(0xA8, "f"),
    axle=(0xAC, "f"),
    boost=(0x74, "f"),
    ss=(0x50, "i"),
    pow=(0x154, "f"),
)
CAR = dict(
    control=(0x11C, "i"),
    progress=(0x64, "f"),
    speed=(0xD4, "f"),
    place=(0x1D8, "B"),
    lap=(0x1DA, "B"),
    nboost=(0x1D9, "B"),
    finish=(0x1F4, "i"),
    race_time=(0x1E0, "f"),
    lap_time=(0x1EC, "f"),
    off_line=(0x100, "f"),
    line=(0x104, "f"),
    catchup=(0xEC, "f"),
    behaviour=(0x1F8, "i"),
)


def names(kind):
    f, tag = dict(
        tracks=("TRACKS.DAT", "TRACK"), cars=("CARS/CARDATA.DAT", "CAR_TYPE")
    )[kind]
    return re.findall(
        r'(?m)^\s*:%s\s+"?([^"\s]+)' % tag,
        open(f"{DATA}/{f}", encoding="latin1").read(),
    )


class View:
    """Car state readers shared by the live game (Game) and the emulator (trace.Sim). Needs rd(addr, n) and wr(addr, bytes)."""

    def _u(s, a):
        return struct.unpack("<I", s.rd(a, 4))[0]

    def _f(s, a, n=1):
        v = struct.unpack(f"<{n}f", s.rd(a, 4 * n))
        return v[0] if n == 1 else v

    def models(s):
        root = s._u(0x594AF0)
        n = s._u(root + 0x10) if root else 0
        o = []
        while n:
            o.append(n + 0x20)
            n = s._u(n + 0x10)
        return o

    def cars(s):
        """[(model, phys, car, state)] ordered by grid index (phys+0); the human is index 0."""
        o = []
        for m in s.models():
            p = s._u(m)
            i = s.rd(p, 1)[0]
            o.append((i, m, p, s._u(s._u(p + 0xC) + 4), 0x8ECF88 + i * 0x31C))
        return [x[1:] for x in sorted(o)]

    def state(s, c):
        """Everything a trace prints for one car, as Python floats of the exact f32 values."""
        m, p, car, st = c
        b = s._u(p + 0x2C)
        M, C, D = s.rd(m, 0x160), s.rd(car, 0x210), s.rd(b, 0x670)

        def u(d, o, t="f", n=1):
            return (lambda v: v[0] if n == 1 else list(v))(
                struct.unpack_from(f"<{n}{t}", d, o)
            )

        r = dict(
            pos=u(D, 0x580, "f", 3),
            vel=u(D, 0x5D0, "f", 3),
            omega=u(D, 0x530, "f", 3),
            right=u(D, 0, "f", 3),
            up=u(D, 16, "f", 3),
            fwd=u(D, 32, "f", 3),
        )
        for k, (o, t) in MODEL.items():
            r[k] = u(M, o, t)
        for k, (o, t) in CAR.items():
            r[k] = u(C, o, t)
        r["wheel_rpm"] = []
        r["susp"] = []
        r["ground"] = []
        r["surface"] = []
        r["slip"] = []
        for i in range(4):
            P = s.rd(s._u(p + 0x9C) + i * 0x10C, 0x10C)
            W = s.rd(u(P, 0x100, "I"), 0x158)
            r["wheel_rpm"].append(u(W, 0xC4))
            r["slip"].append(u(W, 0xD8))
            r["susp"].append(u(P, 4))
            r["ground"].append(P[0xFC])
            r["surface"].append(P[0x106])
        return r

    def world(s):
        ses = s._u(SES)
        d = s._u(ses + 4) if ses else 0
        gf = s._u(GF)
        return dict(
            game_time=s._f(0x5917C4),
            tick_dt=s._f(0x8E3550),
            substep=s._f(0x5948C8),
            index=s._u(0x592C10),
            race_state=s._u(gf + 0xC10),
            stage=s._u(gf + 0xBA0),
            rng=s._u(0x592620),
            rng_app=s._u(0x59261C),
            frozen=s._u(0x5948A8),
            pre_timer=s._f(d + 0x78) if d else None,
        )

    def is_auto(s, c):
        """0x5126d0: automatic gears = the profile's setting +0xe0, or control type 1 or 2 (AI)."""
        return (
            s._u(c[2] + 0x11C) in (1, 2)
            or s._u(0x8D9A40 + s._u(0x8D9830) * 0x1DC & 0xFFFFFFFF) != 0
        )

    def controls(
        s,
        c,
        throttle=0.0,
        brake=0.0,
        handbrake=0,
        steer=0.0,
        boost=0,
        gear_up=0,
        gear_down=0,
    ):
        """Put a human car's controls where the input handlers put them (call before every tick; values 0..1, steer -1..1, + = right).
        Mirrors, bit for bit, the held / idle handlers 0x496fc0 0x497040 (throttle), 0x497060 0x4970e0 (brake), 0x497100 0x497110 (handbrake), 0x4976c0 .. 0x4978a0
        (steering), 0x497140 pressed / 0x4971c0 held / 0x497180 idle (boost) and 0x496b90 .. 0x496c30 (gears: only with manual gears, only on the call where the
        argument becomes non-zero); the dead zones and the pad curve are not applied (a key is 1.0). Proof: probes/numeric-oracle_check.py controls."""
        m = c[0]
        f = s._u(m + 4)
        hold = s.rd(m + 0x12, 1)[0]
        q = s.__dict__.setdefault("_held", {})
        was = q.get(m, 0)
        now = (1 if gear_up else 0) | (2 if gear_down else 0)
        q[m] = now

        def clutch(on):
            return f if hold else f | 0x40 if on else f & ~0x40

        for v, bit, tgt, ramp in ((throttle, 8, 0x14, 0x20), (brake, 0x10, 0x18, 0x24)):
            if v > 0:
                f |= bit
                s.wr(m + tgt, struct.pack("<f", v))
            elif f & bit:
                f &= ~bit
                s.wr(
                    m + ramp, bytes(4)
                )  # the target keeps its last value (without effect while the bit is clear)
        if handbrake:
            f |= 0x20
            f = clutch(1)
        elif f & 0x20 and not hold:
            f &= ~0x20
            f = clutch(0)
        if (now or f & 0x180) and not s.is_auto(c):
            for k, bit in ((1, 0x80), (2, 0x100)):
                if now & k:
                    if not was & k:
                        f |= bit
                        f = clutch(1)
                        s.wr(m + 0xB4, bytes(4))
                elif f & bit and not hold:
                    f &= ~bit
                    f = clutch(
                        0
                    )  # normally the gearbox has already taken the request and closes the clutch itself
        if steer or f & 6:
            f = f & ~6 | (2 if steer < 0 else 4 if steer > 0 else 0)
            s.wr(m + 0x44, struct.pack("<f", steer))
        f = f & ~0xC00 | (0 if not boost else 0x800 if f & 0xC00 else 0x400)
        s.wr(m + 4, struct.pack("<I", f))

    def place(s, c, laps, lateral=0.0, speed=0.0):
        """Reset a car and put it on the track: laps = total progress (0.25 = a quarter of the first lap), lateral metres from the centre (+ = right), speed m/s
        along the track with the matching gear and revs (0x50b1f0, what the game's own placements use). Wheels touch down in the next ticks."""

        def v(x):
            return struct.unpack("<I", struct.pack("<f", x))[0]

        u = laps % 1.0
        q = s.scratch(32)
        node = s.call(0x5284D0, stack=[v(u), 0])[0]
        s.call(0x5296E0, stack=[v(u), node, q])
        f = s._f(q, 3)
        s.wr(q + 16, struct.pack("<4f", *(x * speed for x in f), 0.0))
        s.call(
            0x50B1F0, eax=c[0], stack=[v(laps), v(lateral), q, q + 16 if speed else 0]
        )


class Game(Ref, View):
    def __init__(g, n, size="640x480", index=13, **kw):
        super().__init__(n)
        g.size = size
        g.index = index
        g.kw = kw
        g._mem = None

    def __enter__(g):
        g.boot()
        return g

    def __exit__(g, *a):
        g.stop()

    # memory through one open handle (fast enough to follow every tick)
    def rd(g, a, n):
        g._mem.seek(a)
        d = g._mem.read(n)
        if len(d) != n:
            raise OSError(f"read {a:#x}")
        return d

    def wr(g, a, d):
        g._mem.seek(a)
        g._mem.write(d)

    def mem(g, a, n):
        return g.rd(a, n)

    def write(g, a, d):
        return g.wr(a, d)

    def w32(g, a, *v):
        g.wr(a, struct.pack(f"<{len(v)}I", *(x & 0xFFFFFFFF for x in v)))

    def wf(g, a, *v):
        g.wr(a, struct.pack(f"<{len(v)}f", *v))

    def gf(g, o):
        return g._u(g._u(GF) + o)

    module = property(lambda g: g.gf(0xBA8))
    stage = property(lambda g: g.gf(0xBA0))
    race_state = property(lambda g: g.gf(0xC10))
    ui = property(lambda g: g._u(UISTATE))

    def where(g):
        return dict(
            stage=g.stage,
            module=MODULES.get(g.module, g.module),
            ui=g.ui,
            race_state=STATES.get(g.race_state, g.race_state),
            flow=g.gf(0xB90),
            fr_type=g.gf(0xB98),
            paused=g._u(0x8E3544) == 0,
        )

    def wait(g, f, t=60, what="condition"):
        t1 = time.time() + t
        tc = time.time() + 2
        while time.time() < t1:
            try:
                if f():
                    return
            except (OSError, struct.error):
                pass
            if time.time() > tc:
                g._crash()
                tc = time.time() + 2
            time.sleep(0.02)
        g._crash()
        raise TimeoutError(f"{what}: {g.where()}")

    def _crash(g):
        w = [
            line
            for line in open(g.dir + "/wine.log", errors="replace")
            if line.startswith("wine: ")
        ]
        q = subprocess.run(
            ["xdotool", "search", "--name", "^ERROR$"],
            env=g.env,
            capture_output=True,
            text=True,
        ).stdout.split()
        if q:
            g.shot(g.dir + "/assert.png")
            raise RuntimeError(
                f"the game stopped on an assertion: see {g.dir}/assert.png"
            )
        if w or not g.pid():
            raise RuntimeError(f"the game crashed or quit: {w}; see {g.game}/DEBUG.LOG")

    def boot(g):
        """Start, install the gate, wait for the first menu, go to the main menu with a profile. Returns after about 20 s."""
        for _ in range(2):
            if not g.start(size=g.size, wait=0, **g.kw):
                continue
            g._mem = open(f"/proc/{g.pid()}/mem", "r+b", 0)
            try:
                g.wait(
                    lambda: g._u(GF) and g.ui == 4 and g.module in (0x3E, 0x13, 0xC),
                    90,
                    "first menu",
                )
                break
            except (TimeoutError, RuntimeError):
                g.stop()
        else:
            raise RuntimeError("boot failed twice")
        assert g.rd(0x49A5DB, 5) == bytes.fromhex("e810eb0500"), "main loop changed"
        g.wr(B, bytes(0x400))
        g.w32(B, 0xFFFFFFFF)
        g.w32(B + 0x34, g.index)
        g.wr(B + 0x140, CAVE)
        g.wr(0x49A5DB, b"\xe8" + struct.pack("<i", B + 0x140 - 0x49A5E0))
        a = g._u(B + 4)
        g.wait(lambda: g._u(B + 4) != a, 20, "gate")
        time.sleep(0.5)
        for _ in range(
            15
        ):  # START -> load the save -> (DRIVER_SELECT ->) main menu: the profile must be loaded, so walk it with Enter
            if g.module == 0x13 and g.ui == 4 and g.profile >= 0:
                break
            if g.ui == 4:
                g.key("Return")
            time.sleep(1.2)
        else:
            raise RuntimeError(f"no main menu: {g.where()}")
        time.sleep(0.8)
        return g

    def attach(g):
        """Use an instance another process booted with navigate.py (the gate is in place)."""
        g._mem = open(f"/proc/{g.pid()}/mem", "r+b", 0)
        assert g._u(0x49A5DC) == (B + 0x140 - 0x49A5E0) & 0xFFFFFFFF, (
            "no gate in this instance"
        )
        return g

    # ---- gate
    def freeze(g):
        """Stop the main loop just before its next tick. The process keeps answering call()."""
        g.w32(B, 0)
        a = g._u(B + 4)
        time.sleep(0.03)
        for _ in range(4000):  # parked: the arrival count no longer moves
            b = g._u(B + 4)
            if g._parked() and a == b:
                return
            a = b
            time.sleep(0.01)
        raise TimeoutError("freeze")

    def _parked(
        g,
    ):  # the gate raised B+04 and is waiting: ask it to answer a no-op call
        if g._u(B + 8):
            return False
        g.w32(B + 0xC, 0x4F9320)
        g.w32(B + 0x20, 0)
        g.w32(B + 8, 1)
        t = time.time()  # 0x4f9320 is a bare RET
        while g._u(B + 8):
            if time.time() - t > 30:
                g.w32(B + 8, 0)
                return False
            time.sleep(0.0005)
        return True

    def step(g, n=1):
        """Run n passes of the main loop (= n ticks while racing) and stop again."""
        t = (g._u(B + 4) + n) & 0xFFFFFFFF
        g.w32(B, n)
        t0 = time.time()
        while g._u(B + 4) != t or g._u(B):
            if time.time() - t0 > 30 + n:
                g._crash()
                raise TimeoutError("step")
            time.sleep(0.0004)

    def presented(g, out=None):
        """What the last drawn frame of the stopped main loop looks like, from Direct3D's back buffer -> (width, height, RGB bytes); out: also save it.
        Equal to the X screen byte for byte, without a wait. It is an OLD frame when the last step was not drawn: see every_step_draws()."""
        dev, tmp = g._u(0x5B36F4), B + 0x340

        def com(this, slot, *args):
            hr = g.call(g._u(g._u(this) + 4 * slot), stack=(this, *args))[0]
            if hr & 0x80000000:
                raise RuntimeError(f"Direct3D method {slot}: {hr:#x}")

        com(dev, 18, 0, 0, 0, tmp + 4)  # GetBackBuffer
        back = g._u(tmp + 4)
        com(
            back, 12, tmp + 0x10
        )  # GetDesc: format, type, usage, pool, samples, quality, width, height
        w, h = g._u(tmp + 0x28), g._u(tmp + 0x2C)
        com(
            dev, 36, w, h, g._u(tmp + 0x10), 2, tmp, 0
        )  # CreateOffscreenPlainSurface SYSTEMMEM
        surface = g._u(tmp)
        try:
            com(dev, 32, back, surface)  # GetRenderTargetData
            com(surface, 13, tmp + 8, 0, 0x10)  # LockRect, read only: pitch, bits
            pitch, bits = g._u(tmp + 8), g._u(tmp + 12)
            raw = g.rd(bits, pitch * h)
            com(surface, 14)  # UnlockRect
        finally:
            for x in (surface, back):
                g.call(g._u(g._u(x) + 8), stack=(x,))  # Release
        rgb = bytearray(w * h * 3)
        for y in range(h):
            row = raw[y * pitch : y * pitch + 4 * w]
            for c in range(3):
                rgb[3 * w * y + c : 3 * w * (y + 1) : 3] = row[2 - c :: 4]
        if out:
            ppm = b"P6 %d %d 255\n" % (w, h) + rgb
            subprocess.run(["convert", "ppm:-", out], input=ppm, check=True)
        return w, h, bytes(rgb)

    def run(g):
        g.w32(B, 0xFFFFFFFF)

    def patch(g, a, new, old):
        """Replace code bytes; `old` guards against patching twice or in the wrong place."""
        if g.rd(a, len(old)) not in (old, new):
            raise RuntimeError(f"unexpected bytes at {a:#x}: {g.rd(a, len(old)).hex()}")
        g.wr(a, new)

    def every_step_draws(g, on=True):
        """In a race the plugin keeps its own clock and leaves the drawing out for up to 8 steps while it is behind real time, so after any pause step(1) steps
        WITHOUT drawing and a screenshot shows an old frame. It does that only at a time scale of exactly 1.0 (addons-plugin.md 3): one bit more gives the game's own
        loop, one drawing per step. The cars' states stay bit-equal (210 steps compared); 0x5143b0 multiplies by the scale."""
        g.w32(0x8E3544, 0x3F800001 if on else 0x3F800000)

    def drawing(g, on=True):
        """off: 0x5257e0 (all 3D and 2D drawing) returns at once. A software-rendered race runs at 4 to 30 passes a second, without drawing at 60. Nothing in the simulation changes."""
        g.patch(0x5257E0, b"\x53" if on else b"\xc3", b"\xc3" if on else b"\x53")

    def keyboard(g, on=True):
        """off: the main loop no longer reads keyboard and pads, whose release handlers would overwrite controls() on every pass."""
        a, b = bytes.fromhex("e847d9fdff"), b"\x90" * 5
        g.patch(0x49A574, a if on else b, b if on else a)

    def scripted(g, on=True, draw=False):
        g.keyboard(not on)
        g.drawing(draw or not on)

    def passes(g, n, t=60):
        """Wait until the running main loop has made n more passes (menus over a race move by game time, not by real time)."""
        a = g._u(B + 4)
        g.wait(lambda: (g._u(B + 4) - a) & 0xFFFFFFFF >= n, t, f"{n} passes")

    def call(g, fn, eax=0, edx=0, ebx=0, ecx=0, stack=(), wait=60):
        """Call a function of the exe on the game's main thread, between two ticks. Watcom ABI; stack[0] ends at [ESP+4]. -> (eax, edx, st0)"""
        while g._u(B + 8):
            time.sleep(0.001)
        g.w32(B + 0xC, fn, eax, edx, ebx, ecx, len(stack))
        if stack:
            g.w32(B + 0x40, *stack)
        g.w32(B + 8, 1)
        g.wait(lambda: not g._u(B + 8), wait, f"call {fn:#x}")
        d = g.rd(B + 0x200 + 28, 10)
        m, x = struct.unpack("<QH", d)
        e = (x & 0x7FFF) - 16383 - 63
        return (
            g._u(B + 0x24),
            g._u(B + 0x38),
            (-1 if x & 0x8000 else 1) * m * 2.0**e if m and abs(e) < 1000 else 0.0,
        )

    fpcw = property(lambda g: g._u(B + 0x30) & 0xFFFF)

    # ---- menus
    def scratch(g, n):
        return B + 0x340  # 0xc0 bytes

    def cstr(g, text):
        g.wr(B + 0x300, text.encode("latin1") + b"\0")
        return B + 0x300

    def select(
        g, car="COBRA", track="JAPBF", mode="RACING", cup=None, flow=2, fr_type=3
    ):
        """What the menus remember while a race is being set up: selected car, track, mode (or cup 1..14, which starts that cup). flow 1 quick, 2 single
        player (fr_type 1 competition, 2 challenge, 3 collection), 3 split screen."""
        gp = g._u(GF)
        was = g._u(B)
        g.freeze()
        g.call(0x49FCE0, flow)
        g.w32(gp + 0xB98, 1 if cup else fr_type)
        c = g.call(0x51F620, g.cstr(car), 2)[0]
        if not c:
            raise ValueError(f"no car {car}")
        g.w32(gp + 0xC24, c - 0x20)
        if cup:
            g.w32(gp + 0xC34, cup)
            g.call(0x527700)
            g.call(0x527770)
        else:
            q = gp + 0x48
            g.call(0x525B20, q)
            g.wr(q, track.encode() + bytes(16 - len(track)))
            g.w32(q + 0x10, 2)
            g.w32(q + 0x30, MODES.index(mode))
            g.call(0x525CA0, q, g.cstr(car), 5, 0, (0,))
            g.call(0x526F50, q)
        if was:
            g.run()
        return g

    def screen(g, m, settle=2.0, help=False, **sel):
        """Open UI module m directly (name or id): the exe's own forced-module variable 0x5917d8, honoured when the open module reports DONE.
        Keyword arguments go to select(); the screens between car select and the race need it (done with its defaults on first use).
        help=False marks the first-visit help boxes as seen. The controls pages (0x2c .. 0x30, not 0x2a, 0x2b) need the player chosen on the page before: reached by keys."""
        m = m if isinstance(m, int) else next(k for k, v in MODULES.items() if v == m)
        if g.race_state in (2, 3, 6) or g.stage != 0x18:
            g.leave_race()
        if sel or (m != 0x13 and not g._u(g._u(GF) + 0xC24)):
            g.select(**sel)
        if not help and g.profile >= 0:
            [g.setting(0x8C + 4 * i, 1) for i in range(1, 5)]
        if m in (0x2C, 0x2D, 0x2E, 0x2F, 0x30):
            for k in range(
                5
            ):  # OPTIONS remembers its cursor: try the rows until the controls page opens
                g.screen(0x2A)
                g.key(*["Down"] * k, "Return")
                time.sleep(settle)
                if g.module in (0x30, 0x2E):
                    break
            else:
                raise TimeoutError(f"controls page: {g.where()}")
            for k in (
                0x30,
                m,
            ):  # PLAYER -> TYPE by Enter, from there button mapping, wheel page and calibration directly
                if m == 0x2E or g.module == m:
                    break
                g.wait(lambda: g.stage == 0x18 and g.ui == 4, 15, "controls ready")
                if k == 0x30:
                    g.key("Return")
                else:
                    g.w32(0x5917D8, m)
                    g.w32(UISTATE, 2)
                g.wait(lambda k=k: g.module == k and g.ui == 4, 15, "controls")
                time.sleep(settle)
            g._crash()
            return g  # 0x2d and 0x2f assert ("Input device not found with that GUID") when the player's device is the keyboard
        g.wait(lambda: g.stage == 0x18 and g.ui == 4, 30, "menu ready")
        g.w32(0x5917D8, m)
        g.w32(UISTATE, 2)
        g.wait(lambda: g.module == m and g.ui == 4, 30, "module")
        time.sleep(settle)
        g._crash()
        return g

    def unlock_all(g):
        """Cars, tracks, cups, modes ... of the current profile (what the hidden key sequence does, 0x4a0250), best rating."""
        g.call(0x4A0250)
        return g

    profile = property(lambda g: struct.unpack("<i", g.rd(0x8D9830, 4))[0])

    def setting(g, off, v):
        g.w32(0x8D9960 + g.profile * 0x1DC + off, v)

    # ---- races
    def leave_race(g):
        """From anywhere in or after a race back to the main menu, without results or saves."""
        if g.stage == 0x18 and g.race_state == 4:
            return
        g.keyboard()
        g.drawing(False)
        g.w32(B + 0x34, g.index)
        g.run()
        g.wait(
            lambda: g.race_state != 2 and g.stage in (0xF, 0x18, 0x10),
            90,
            "race loaded",
        )
        if g.race_state in (3, 6):
            if g._u(0x8E3544) == 0:
                g.call(0x4A5FF0)
                g.call(0x49F050)  # paused: close the pause menu and resume for END RACE
            else:
                g.call(0x49F120)
            g.wait(lambda: g.stage == 0x18 and g.ui == 4, 30, "results")
        if (
            g.race_state == 1
        ):  # RACE_END, cursor on EXIT -> "are you sure", cursor on NO

            def box():
                return g.call(0x4B8770)[0] != 0

            for _ in range(6):
                g.wait(lambda: g.stage == 0x18 and g.ui == 4, 60, "after the race")
                if g.module != 0x38:
                    g.w32(0x5917D8, 0x38)
                    g.w32(UISTATE, 2)
                    g.wait(lambda: g.module == 0x38 and g.ui == 4, 30, "race end")
                    g.passes(90)
                try:
                    if not box():
                        g.key("Return")
                        g.wait(box, 6, "question")
                    g.passes(60)
                    g.key("Left")
                    g.passes(40)
                    g.key("Return")
                    g.wait(lambda: g.race_state == 4, 15, "exit")
                    break
                except TimeoutError:
                    pass
        g.wait(
            lambda: (
                g.race_state == 4
                and g.stage == 0x18
                and g.ui == 4
                and g.module not in (0x38, 0x47)
            ),
            90,
            "main menu",
        )
        g.drawing()
        time.sleep(0.5)

    def race(
        g,
        track,
        car="COBRA",
        mode="RACING",
        laps=2,
        ai=5,
        p2=None,
        difficulty=None,
        flow=1,
        fr_type=3,
        manual=None,
        difficulty_tag=None,
        file=None,
        freeze_at_load=True,
    ):
        """Start a race through the quick-race stage 0xe with our own DATA/ASCII/GAMEPLAY/QRACE_1.DAT (in this instance's private copy).
        file: use this race file of DATA/ASCII/GAMEPLAY as it is instead (e.g. 'OLD_1' for a challenge, with car= its car, flow=2, fr_type=2; 'QRACE_3').
        ai: number of opponents (same class, database order after the player's car) or a list of car names. car=None: AI only (like the demo).
        flow 1 quick race, 2 single player (fr_type 1 competition 2 challenge 3 collection), 3 split screen (give p2).
        Returns with the race loaded and frozen in race state 6, before its first tick (freeze_at_load) ."""
        if g.race_state != 4 or g.stage != 0x18:
            g.leave_race()
        g.run()
        g.wait(lambda: g.stage == 0x18 and g.ui == 4, 30, "menu")
        if difficulty:
            g.setting(0x88, difficulty)
        if manual is not None:
            g.setting(0xE0, 0 if manual else 1)
        allc = names("cars")
        for c in [car, p2] + (list(ai) if not isinstance(ai, int) else []):
            if c and c not in allc:
                raise ValueError(f"no car {c}")
        if track not in names("tracks"):
            raise ValueError(f"no track {track}")
        if isinstance(ai, int):
            ai = same_class(car or "COBRA", ai)
        t = [f":TRACK {track}", f":GAMEPLAY {mode}", f":NUMBER_OF_LAPS {laps}"]
        if difficulty_tag:
            t.append(f":DIFFICULTY {difficulty_tag}")

        def part(c, ctl, ix=None):
            t.extend(
                [
                    ":PARTICIPANT",
                    *([f"\t:PLAYER_INDEX {ix}"] if ix else []),
                    f"\t:CAR {c}",
                    f"\t:CONTROL {ctl}",
                ]
            )

        if car:
            part(car, "PLAYER_ACTIVE", "PLAYER_ONE")
        if p2:
            part(p2, "PLAYER_ACTIVE", "PLAYER_TWO")
        for c in ai:
            part(c, "AI_ACTIVE")
        f = g.game + "/DATA/ASCII/GAMEPLAY/QRACE_1.DAT"
        if os.path.lexists(f):
            os.remove(f)  # never write through a link
        if file:
            open(f, "wb").write(open(f"{DATA}/GAMEPLAY/{file}.DAT", "rb").read())
        else:
            open(f, "w", newline="\r\n").write("\n".join(t + [":END", ""]))
        g._held = {}
        gp = g._u(GF)
        g.freeze()
        g.w32(gp + 0xC38, 1)
        g.w32(gp + 0xB98, fr_type)
        if p2 and not g._u(gp + 0xC0C):
            # the livery letter that player 2's car page leaves (0 before it was ever open: his ghost of TIMEATTACK would end the program)
            g.w32(gp + 0xC0C, 10)
        if car:
            g.w32(gp + 0xC24, g.call(0x51F620, g.cstr(car), 2)[0] - 0x20)
        g.call(0x4A5FF0)
        g.call(0x49FCE0, flow)
        g.call(0x49C190, 0xE, 0, 2)
        return g._loaded(freeze_at_load)

    def _loaded(g, freeze):
        g.run()
        g.wait(lambda: g.race_state in (3, 6) and g.stage == 0xF, 120, "race start")
        if freeze:
            g.freeze()
        return g

    def challenge(g, file, difficulty=1, freeze_at_load=True):
        """One of the 28 challenges by its race file (OLD_1 .. HATCH_4), in the challenge flow (rewards, results)."""
        c = dict(
            re.findall(
                r'(?ms)^:CAR_TYPE\s+(\S+)(?:(?!^:CAR_TYPE).)*?^:CHALLENGE_FILENAME\s+"?([^"\s]+)',
                open(DATA + "/CARS/CARDATA.DAT", encoding="latin1").read(),
            )
        )
        car = next(k for k, v in c.items() if v.upper().split(".")[0] == file.upper())
        return g.race(
            "JAPBF",
            car=car,
            file=file,
            flow=2,
            fr_type=2,
            difficulty=difficulty,
            freeze_at_load=freeze_at_load,
        )

    def cup_race(g, cup, round=1, freeze_at_load=True):
        """Round 1.. of cup 1..14 in the competition flow (starts the cup anew with its recommended car)."""
        if g.race_state != 4 or g.stage != 0x18:
            g.leave_race()
        g.select(cup=cup)
        g.freeze()
        g.w32(0x8F9C2C + g.profile * 0xAC, round - 1)
        g.call(0x527770)
        g.call(0x4A5FF0)
        g.call(0x49C190, 0xD, 0, 2)
        g.call(0x49A7F0)
        return g._loaded(freeze_at_load)

    def replay(g, freeze_at_load=True):
        """End the race and play its recording (RACE_END, VIEW REPLAY: stage 0x19). Do not write controls while it plays. Returns like race()."""
        if g.race_state in (3, 6):
            g.freeze()
            g.call(0x49F120)
        g.keyboard()
        g.drawing()
        g.run()
        g.wait(
            lambda: g.race_state == 1 and g.stage == 0x18 and g.ui == 4, 60, "results"
        )
        g.freeze()
        g.call(0x4A5FF0)
        g.call(0x49C190, 0x19, 0, 2)
        return g._loaded(freeze_at_load)

    def skip_intro(g):
        """End the intro cameras (what Enter does, 0x49ee70); the countdown starts on the next tick."""
        if g.race_state == 6:
            g.call(0x49EE70, g._u(SES))

    def wait_go(g, timeout=120, skip=True, freeze=True):
        """Run to the first tick of race state 3 (GO)."""
        if skip:
            g.skip_intro()
        g.freeze()
        t = time.time()
        while g.race_state == 6:
            g.step(1)
            if time.time() - t > timeout:
                raise TimeoutError("no GO")
        if not freeze:
            g.run()
        return g

    def handover(g):
        """Give every human car to the AI (control 5 -> 1), as the end of a race does: an all-AI race."""
        for c in g.cars():
            if g._u(c[2] + 0x11C) == 5:
                g.call(0x4E6270, g._u(c[1] + 0xC))

    def snapshot(g, out):
        """Whole-process snapshot for emu.py / trace.py, taken between two ticks."""
        was = g._u(B)
        g.freeze()
        n = super().snapshot(out)
        if was:
            g.run()
        return n


def same_class(car, n):
    t = open(DATA + "/CARS/CARDATA.DAT", encoding="latin1").read()
    r = re.findall(r"(?ms)^:CAR_TYPE\s+(\S+).*?^:CAR_GROUP_TYPE\s+(\S+)", t)
    k = dict(r)[car]
    cars = [c for c, q in r if q == k]
    i = cars.index(car)
    cars = cars[i + 1 :] + cars[:i]
    return (cars * 6)[:n]


def kv(a):
    return {
        q: (int(v) if v.isdigit() else v.split(",") if q == "ai" else v)
        for q, v in (x.split("=") for x in a)
    }


HELP = """screen M [car= track= mode= cup=N flow= fr_type=] | keys K K:2 .. | shot FILE | race TRACK car=.. mode=.. laps=.. ai=N|A,B difficulty=N flow=N manual=0|1 | go | intro | freeze | step N | run | handover | leave
cup N ROUND | challenge FILE [DIFFICULTY] | cars | state | where | world | controls THR BRK HB STEER | call ADDR [eax edx ebx ecx] | read ADDR TYPE N | write ADDR f32|u32 V.. | snapshot DIR | sleep S | unlock | quit"""


def shell(g, lines):
    for line in lines:
        a = line.split()
        if not a or a[0][0] == "#":
            continue
        c, a = a[0], a[1:]

        def n(x):
            return int(x, 0)

        try:
            if c == "help":
                print(HELP)
            elif c == "quit":
                return
            elif c == "screen":
                g.screen(n(a[0]) if a[0][0].isdigit() else a[0], **kv(a[1:]))
                print(g.where())
            elif c == "keys":
                g.key(*a)
            elif c == "shot":
                g.shot(a[0])
            elif c == "race":
                g.race(a[0], **kv(a[1:]))
                print(g.where())
            elif c == "cup":
                g.cup_race(*map(n, a))
                print(g.where())
            elif c == "challenge":
                g.challenge(a[0], *map(n, a[1:]))
                print(g.where())
            elif c == "go":
                g.wait_go()
                print(g.world())
            elif c == "intro":
                g.skip_intro()
            elif c == "freeze":
                g.freeze()
            elif c == "step":
                g.step(n(a[0]) if a else 1)
            elif c == "run":
                g.run()
            elif c == "handover":
                g.handover()
            elif c == "leave":
                g.leave_race()
                print(g.where())
            elif c == "cars":
                [
                    print(
                        i,
                        *(
                            f"{k}={v}"
                            for k, v in (
                                ("pos", [round(x, 2) for x in w["pos"]]),
                                ("speed", round(w["speed"], 2)),
                                ("gear", w["gear"]),
                                ("rpm", round(w["rpm"])),
                                ("place", w["place"]),
                                ("lap", w["lap"]),
                                ("prog", round(w["progress"], 4)),
                                ("ctl", w["control"]),
                            )
                        ),
                    )
                    for i, w in enumerate(map(g.state, g.cars()))
                ]
            elif c == "state":
                [
                    print(
                        i,
                        {
                            k: (
                                [round(x, 3) for x in v]
                                if isinstance(v, list)
                                else round(v, 4)
                            )
                            for k, v in g.state(q).items()
                        },
                    )
                    for i, q in enumerate(g.cars())
                ]
            elif c == "where":
                print(g.where())
            elif c == "world":
                print(g.world())
            elif c == "controls":
                g.controls(g.cars()[0], *map(float, a))
            elif c == "call":
                print([hex(x) if isinstance(x, int) else x for x in g.call(*map(n, a))])
            elif c == "read":
                print(g.get(n(a[0]), a[1], n(a[2]) if len(a) > 2 else 1))
            elif c == "write":
                (
                    g.wf(n(a[0]), *map(float, a[2:]))
                    if a[1] == "f32"
                    else g.w32(n(a[0]), *map(n, a[2:]))
                )
            elif c == "snapshot":
                print(g.snapshot(a[0]))
            elif c == "sleep":
                time.sleep(float(a[0]))
            elif c == "unlock":
                g.unlock_all()
            else:
                print("?", c)
        except (
            TimeoutError,
            ValueError,
            KeyError,
            StopIteration,
            IndexError,
            AssertionError,
        ) as e:
            print("ERROR", line.strip(), repr(e))
        sys.stdout.flush()


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    if a[0] in ("tracks", "cars"):
        return print(*names(a[0]))
    if a[0] == "modes":
        return print(*MODES[1:])
    if a[0] == "modules":
        return print("\n".join(f"{k:#04x} {v}" for k, v in MODULES.items() if k))
    n, cmd, a = int(a[0]), a[1], a[2:]

    def opt(k, d=None):
        return a[a.index(k) + 1] if k in a else d

    with Game(n, size=opt("--size", "640x480"), index=int(opt("--index", 13))) as g:
        print("booted", g.where(), flush=True)
        g.unlock_all()
        if cmd == "shell":
            shell(g, sys.stdin)
        elif cmd == "screen":
            g.screen(int(a[0], 0) if a[0][0].isdigit() else a[0])
            g.key(*(opt("--keys", "").split()))
            time.sleep(0.8)
            g.shot(a[1])
            print(g.where())
        elif cmd == "race":
            ai = opt("--ai", "5")
            d = opt("--difficulty")
            g.race(
                a[0],
                car=opt("--car", "COBRA"),
                mode=opt("--mode", "RACING"),
                laps=int(opt("--laps", 2)),
                ai=int(ai) if ai.isdigit() else ai.split(","),
                p2=opt("--p2"),
                difficulty=int(d) if d else None,
                flow=int(opt("--flow", 1)),
                manual=True if "--manual" in a else None,
            )
            w = opt("--wait", "go")
            if w != "intro":
                g.wait_go()
            if "--handover" in a:
                g.handover()
            if w.startswith("ticks:"):
                g.step(int(w[6:]))
            print(g.where(), g.world())
            if opt("--snapshot"):
                print(g.snapshot(opt("--snapshot")), "bytes")
            if opt("--shot"):
                g.run()
                time.sleep(0.3)
                g.shot(opt("--shot"))
        else:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
