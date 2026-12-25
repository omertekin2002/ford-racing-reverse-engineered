#!/usr/bin/env python3
"""Play a script of `fr3-play capture` (steps: rust/crates/fr3-play/src/capture.rs) in the running original, and compare what both left.

  gameflow_script.py run N SCRIPT OUT [--save FILE|none] [--size 640x480] [--keep]   plays it, writes OUT/way.jsonl, NAME.png, NAME.json, autosave
  gameflow_script.py compare ORIGINAL PORT [--png]                                    way, states, save files (and pictures) of two output folders
  gameflow_script.py golden SCRIPT ORIGINAL FILE                                      packs script, way, states and save file as test data

`compare` prints the ways side by side where they differ. A stage that lasts one pass can be missing in the original's log: it is read from
outside, about 2000 times a second."""

import itertools
import json
import os
import struct
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

GF, SESSION = 0x5917B4, 0x592278
WAY = ("stage", "module", "raceState", "kind", "single", "paused", "demo")
REWARD_STAGES = (2, 3, 4, 0x15, 0x17)  # one stage in the port
# keys are read once per pass, and a pass can take a tenth of a second here
PRESS, GAP, TIMEOUT = 0.2, 0.35, 180.0


class Game:
    def __init__(self, ref):
        self.f = os.open(f"/proc/{ref.pid()}/mem", os.O_RDONLY)

    def mem(self, a, n):
        return os.pread(self.f, n, a)

    def u(self, a, t="I"):
        return struct.unpack("<" + t, self.mem(a, struct.calcsize(t)))[0]

    def text(self, a, n):
        return self.mem(a, n).split(b"\0")[0].decode("latin1")

    def state(self, cars=False):
        g = self.u(GF)
        if not g:
            return dict.fromkeys(WAY, 0) | {"race": False, "depth": 0}
        b = self.mem(g, 0xCA0)

        def at(o, t="i"):
            return struct.unpack_from("<" + t, b, o)[0]

        s = self.u(SESSION)
        s = self.u(s + 4) if s else 0
        stage = at(0xBA0)
        out = {
            "stage": 2 if stage in REWARD_STAGES else stage,
            "module": at(0xBA8),
            "depth": at(0xBFC),
            "raceState": at(0xC10),
            "kind": at(0xB90),
            "single": at(0xB98),
            "paused": bool(s and self.u(s + 0x50)),
            "demo": bool(self.u(0x8D9780)),
            "race": bool(s),
            "page": self.u(0x591A80),
            "rng": self.u(0x592620),
            "gameTime": self.u(0x5917C4, "f"),
            "profile": self.u(0x8D9830, "i"),
            "track": self.text(g, 16) if s else "",
            "mode": at(0x30) if s else 0,
            "laps": at(0x10) if s else 0,
            "level": self.u(s + 0x7C) if s else 0,
        }
        if cars and s:
            out["cars"] = []
            p = at(0x44, "I")
            while p:
                r = self.mem(p, 0x6C)
                w = struct.unpack_from("<7i", r, 0x44)
                out["cars"].append(
                    {
                        "name": r[:64].split(b"\0")[0].decode("latin1"),
                        "player": w[0],
                        "livery": w[2],
                        "grid": w[5],
                    }
                )
                p = self.u(p + 0x68)
        return out


def force(r, g, what, value):
    """The step `force`: changes the results record or the race positions."""
    if what in ("won", "finished"):
        r.write(g.u(GF) + 0xC44 + 4 * (what == "finished"), struct.pack("<i", value))
        return
    s = g.u(g.u(SESSION) + 4)
    cars, own = [], g.u(g.u(s + 0x1B4) + 4)
    model = g.u(g.u(0x594AF0) + 0x10)
    while model:
        cars.append(g.u(g.u(g.u(model + 0x20) + 0xC) + 4))
        model = g.u(model + 0x10)
    now = g.mem(own + 0x1D8, 1)
    for c in cars:
        if now[0] != value and g.mem(c + 0x1D8, 1)[0] == value:
            r.write(c + 0x1D8, now)
    if now[0] != value:
        r.write(own + 0x1D8, bytes([value]))


def steps(text):
    """The steps of a script, as (word, rest)."""
    for line in text.splitlines():
        for step in line.split("#")[0].split(";"):
            if step.strip():
                word, _, rest = step.strip().partition(" ")
                yield word, rest.strip()


def holds(cond, state):
    for sign in (">=", "<=", "="):
        name, found, value = cond.partition(sign)
        if found:
            have = float(state.get(name) or 0)
            want = float(value)
            return {">=": have >= want, "<=": have <= want, "=": have == want}[sign]
    raise ValueError(cond)


def run(n, script, out, save=None, size="640x480", keep=False):
    os.makedirs(out, exist_ok=True)
    r = Ref(n)
    if not r.start(size=size, wait=3, ttl=1700):
        raise RuntimeError("no start")
    file = f"{r.game}/SAVEDATA/AUTOSAVE/autosave"
    if save == "none":
        if os.path.exists(file):
            os.remove(file)
    elif save:
        os.makedirs(os.path.dirname(file), exist_ok=True)
        with open(save, "rb") as f, open(file, "wb") as t:
            t.write(f.read())
    g = Game(r)
    t0 = time.time()
    done = threading.Event()

    forced = {}  # the cars race on behind the results and change places: held as long as RACE RESULTS is open

    def log():
        last = None
        with open(f"{out}/way.jsonl", "w") as f:
            while not done.is_set():
                try:
                    s = g.state()
                except (OSError, struct.error):
                    return
                if forced and s["module"] != 58:
                    forced.clear()
                for what, value in list(forced.items()):
                    force(r, g, what, value)
                way = [s[k] for k in WAY]
                if way != last:
                    last = way
                    f.write(json.dumps(s | {"time": round(time.time() - t0, 3)}) + "\n")
                    f.flush()
                time.sleep(0.0003)

    logger = threading.Thread(target=log)
    logger.start()
    try:
        for word, rest in steps(script):
            if word == "key":
                r.key(*(k if ":" in k else f"{k}:{PRESS}" for k in rest.split()))
            elif word in ("down", "up"):
                r.xdo("key" + word, rest)
            elif word == "type":
                for c in rest:
                    r.xdo("type", c)
                    time.sleep(0.15)
            elif word == "sleep":
                time.sleep(float(rest))
            elif word == "at":
                time.sleep(max(0, t0 + float(rest) - time.time()))
            elif word == "wait":
                parts = rest.split()
                limit = [float(p[8:]) for p in parts if p.startswith("timeout=")]
                conds = [p for p in parts if not p.startswith("timeout=")]
                end = time.time() + max(limit or [0] + [TIMEOUT])
                while True:
                    s = g.state()
                    # a page counts when it is open
                    ready = s.get("page") == 4 or not any(
                        c.startswith("module=") for c in conds
                    )
                    if ready and all(holds(c, s) for c in conds):
                        break
                    if time.time() > end:
                        r.shot(f"{out}/stuck.png")
                        raise TimeoutError(f"{rest}: {s}")
                    if not r.pid():
                        raise RuntimeError(f"the game is gone at: {word} {rest}")
                    time.sleep(0.005)
            elif word == "shot":
                r.shot(f"{out}/{rest}.png")
            elif word == "dump":
                with open(f"{out}/{rest}.json", "w") as f:
                    json.dump(g.state(cars=True), f, indent=1)
            elif word == "press":
                keys, gap, _, *conds = rest.split()
                turn = itertools.cycle(keys.split(","))
                end = time.time() + TIMEOUT
                while not all(holds(c, g.state()) for c in conds):
                    if time.time() > end or not r.pid():
                        raise TimeoutError(f"{word} {rest}: {g.state()}")
                    r.key(f"{next(turn)}:{PRESS}", gap=float(gap))
            elif word == "force":
                what, _, value = rest.partition(" ")
                forced[what] = int(value or 1)
            elif word == "click":
                r.xdo("click", 1)
            elif word == "wheel":
                r.xdo("click", 4 if float(rest) > 0 else 5)
            else:
                raise ValueError(f"the original cannot {word}")
        if os.path.exists(file):
            with open(file, "rb") as f, open(f"{out}/autosave", "wb") as t:
                t.write(f.read())
    finally:
        done.set()
        logger.join()
        if not keep:
            r.stop()


def ways(folder):
    """The states that stay for a while. Which stages of a single pass are seen depends on the moment of the look."""
    with open(f"{folder}/way.jsonl") as f:
        log = [json.loads(line) for line in f]
    out = []
    for s, after in zip(log, log[1:] + [None], strict=True):
        way = tuple(int(s[k]) for k in WAY)
        short = after and after["time"] - s["time"] < 0.075
        stays = s["stage"] == 24 or s["stage"] == 15 and s["raceState"] in (3, 6) and not short
        if stays and (not out or out[-1][0] != way):
            out.append((way, s))
    return out


def compare(a, b, png=False):
    import difflib

    wa, wb = ways(a), ways(b)
    m = difflib.SequenceMatcher(a=[w for w, _ in wa], b=[w for w, _ in wb], autojunk=False)
    same = sum(x.size for x in m.get_matching_blocks())
    print(f"way: original {len(wa)}, port {len(wb)}, {same} in common  {WAY}")
    for op, i0, i1, j0, j1 in m.get_opcodes():
        if op != "equal":
            print(" ", op, "original", [w for w, _ in wa[i0:i1]], "port", [w for w, _ in wb[j0:j1]])
    for name in sorted(os.listdir(a)):
        if name.endswith(".json") and os.path.exists(f"{b}/{name}"):
            with open(f"{a}/{name}") as f, open(f"{b}/{name}") as h:
                x, y = json.load(f), json.load(h)
            keys = ["stage", "module", "depth", "raceState", "kind", "single", "rng", "profile", "track", "mode", "laps", "level"]
            y["profile"] = -1 if y["profile"] is None else y["profile"]
            bad = {k: (x[k], y[k]) for k in keys if x[k] != y[k]}
            if "cars" in x:
                cx = sorted((c["grid"], c["name"], c["livery"], c["player"]) for c in x["cars"])
                cy = [(i, c["name"], c["livery"], c["player"]) for i, c in enumerate(sorted_by_grid(y))]
                if cx != cy:
                    bad["cars"] = (cx, cy)
            print(f"{name}: {'equal' if not bad else bad}")
    saves = [f"{a}/autosave", f"{b}/autosave"]
    if all(map(os.path.exists, saves)):
        x, y = (open(p, "rb").read() for p in saves)
        # the header holds a buffer address and rubbish
        x, y = x[:4] + x[24:], y[:4] + y[24:]
        diff = [i for i in range(min(len(x), len(y))) if x[i] != y[i]]
        print(f"save file: {len(x)} and {len(y)} bytes, {len(diff)} differ {[i + 20 for i in diff[:12]]}")
    if png:
        from PIL import Image, ImageChops, ImageStat

        for name in sorted(os.listdir(a)):
            if name.endswith(".png") and os.path.exists(f"{b}/{name}"):
                x, y = (Image.open(f"{d}/{name}").convert("RGB") for d in (a, b))
                d = ImageChops.difference(x, y)
                far = sum(d.convert("L").histogram()[3:])
                mean = sum(ImageStat.Stat(d).mean) / 3
                print(f"{name}: mean difference {mean:.3f}, {far} of {x.width * x.height} pixels by more than 2, largest {max(e[1] for e in d.getextrema())}")


def golden(script, folder, out):
    """Test data for fr3-play/tests/gameflow.rs. The game generator is the same up to the first race; there it also draws sounds and cameras,
    which depend on the moment."""
    import base64
    import zlib

    dumps = []
    with open(script) as f:
        text = f.read()
    same = True
    for word, name in steps(text):
        if word == "dump":
            with open(f"{folder}/{name}.json") as f:
                s = json.load(f)
            keep = ["stage", "module", "depth", "raceState", "kind", "single", "profile", "track", "mode", "laps", "level", "cars"]
            d = {k: s[k] for k in keep if k in s} | {"name": name}
            if same:
                d["rng"] = s["rng"]
            same = same and not s["race"]
            dumps.append(d)
    with open(f"{folder}/autosave", "rb") as f:
        save = f.read()
    save = save[:4] + bytes(20) + save[24:]
    packed = zlib.compress(save, 9)
    data = {
        "script": text,
        "way": [list(w) for w, s in ways(folder) if s["race"] or s["raceState"] == 4 and s["module"] not in (56, 71)],
        "dumps": dumps,
        "save": base64.b64encode(packed).decode(),
    }
    with open(out, "w") as f:
        json.dump(data, f)
    print(f"{out}: {len(data['way'])} states, {len(dumps)} dumps, save file {len(packed)} bytes")


def sorted_by_grid(state):
    cars = state["cars"]
    return sorted(cars, key=lambda c: c.get("grid", 0))


def main():
    a = sys.argv[1:]
    if len(a) < 3 or a[0] not in ("run", "compare", "golden"):
        sys.exit(__doc__)

    def opt(k, d=None):
        return a[a.index(k) + 1] if k in a else d

    if a[0] == "run":
        with open(a[2]) as f:
            run(a[1], f.read(), a[3], opt("--save"), opt("--size", "640x480"), "--keep" in a)
    elif a[0] == "golden":
        golden(*a[1:4])
    else:
        compare(a[1], a[2], "--png" in a)


if __name__ == "__main__":
    main()
