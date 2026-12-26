#!/usr/bin/env python3
"""Run the ORIGINAL fr3.exe (Wine, Xvfb, llvmpipe) as a reference oracle.

  fr3ref.py start  N [--size 1024x768] [--no-asi] [--save DIR] [--args "nomusic nostream"]
  fr3ref.py key    N Return Down ...        (each pressed 80 ms, 350 ms apart; hold with  Up:3.5  = seconds)
  fr3ref.py down   N Up     /  up N Up      (hold / release a key)
  fr3ref.py shot   N out.png
  fr3ref.py read   N 0xADDR COUNT [u8|u16|u32|i32|f32|f64|str|hex]
  fr3ref.py write  N 0xADDR f32|u32|u8 VALUE...
  fr3ref.py watch  N SECONDS HZ 0xADDR:f32 0xADDR:u32 ...    (TSV of samples)
  fr3ref.py snapshot N DIR    (whole-process memory for emu.py: run original functions offline)
  fr3ref.py log    N | pid N | stop N
At most 3 instances run at once machine-wide (start waits for a slot); each is killed after 15 minutes.
N is your instance number (display :100+N). One instance per agent; ALWAYS stop it when finished.
Importable: from fr3ref import Ref; r=Ref(3); r.start(); r.key('Return'); r.f32(0x5b36d0)
"""

import fcntl
import os
import sys
import subprocess
import time
import struct
import signal
import glob

S = os.environ.get("FR3_REF_ROOT") or os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "../../artifacts/reference"
)
S = os.path.realpath(S)
WINE = os.path.expanduser(
    "~/.local/share/fr3-tools/runtime/wine-11.0-amd64-wow64/bin/wine"
)
FMT = dict(u8="B", u16="H", u32="I", i8="b", i16="h", i32="i", f32="f", f64="d")


class Ref:
    def __init__(self, n):
        self.n = int(n)
        self.disp = f":{100 + self.n}"
        self.dir = f"{S}/inst/{self.n}"
        self.game = self.dir + "/game"
        self.env = dict(
            os.environ,
            DISPLAY=self.disp,
            WINEPREFIX=self.dir + "/prefix",
            WINEDEBUG="-all",
            LP_NUM_THREADS="2",
            WINEDLLOVERRIDES="dinput8=n,b;mscoree,mshtml=;winemenubuilder.exe=d",
        )

    def start(
        self, size="1024x768", asi=True, args="nomusic nostream", wait=9, ttl=900
    ):
        self.claim()
        self.stop()
        os.makedirs(self.dir, exist_ok=True)
        open(self.dir + "/owner", "w").write(str(os.getpid()))
        self.slot()

        # big read-only trees are hard links to the shared copies: never edit files in place there
        def clone(src, dst, links):
            os.makedirs(dst)
            for e in os.listdir(src):
                subprocess.run(
                    ["cp", "-al" if e in links else "-a", f"{src}/{e}", dst + "/"],
                    check=True,
                )

        if not os.path.exists(self.dir + "/prefix"):
            clone(f"{S}/wp", self.dir + "/prefix", ("drive_c",))
        if not os.path.exists(self.game):
            clone(f"{S}/fr3run", self.game, ("3DDATA", "SND", "GRAPHICS", "ANIMS"))
        if not asi:
            self.env["WINEDLLOVERRIDES"] = self.env["WINEDLLOVERRIDES"].replace(
                "dinput8=n,b;", "dinput8=b;"
            )
        x = subprocess.Popen(
            ["Xvfb", self.disp, "-screen", "0", size + "x24", "-nolisten", "tcp"],
            stdout=-3,
            stderr=-3,
            start_new_session=True,
        )
        time.sleep(1)
        w = subprocess.Popen(
            [
                "timeout",
                "-k",
                "5",
                str(ttl),
                WINE,
                "explorer.exe",
                f"/desktop=FR3_{self.n},{size}",
                self.game + "/fr3.exe",
                *args.split(),
            ],
            cwd=self.game,
            env=self.env,
            stdout=open(self.dir + "/wine.log", "w"),
            stderr=-2,
            start_new_session=True,
        )
        open(self.dir + "/pids", "w").write(f"{x.pid} {w.pid}")
        t = time.time()
        while time.time() - t < 40 and not self.pid():
            time.sleep(0.3)
        time.sleep(wait)
        return self.pid()

    def claim(self):
        # start() stops what runs under this number: refuse while another live script uses it
        try:
            owner = int(open(self.dir + "/owner").read())
        except (OSError, ValueError):
            return
        if (
            os.path.exists(self.dir + "/pids")
            and owner not in (os.getpid(), os.getppid())
            and os.path.exists(f"/proc/{owner}")
        ):
            raise RuntimeError(
                f"instance {self.n} is in use by process {owner}: take another number"
            )

    def slot(self, limit=3):
        # the machine has 4 cores: at most `limit` originals run at once; wait for a free slot, first come first served
        ticket = f"{S}/inst/.wait-{time.time_ns()}-{os.getpid()}"
        open(ticket, "w").close()
        try:
            self._wait(limit, ticket)
        finally:
            os.remove(ticket)

    def _wait(self, limit, ticket):
        def first():
            for t in sorted(glob.glob(f"{S}/inst/.wait-*")):
                if t == ticket:
                    return True
                if os.path.exists("/proc/" + t.rpartition("-")[2]):
                    return False
                if os.path.exists(t):  # its script was killed
                    os.remove(t)
            return True

        while True:
            with open(f"{S}/inst/.lock", "w") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX)
                live = 0
                for f in glob.glob(f"{S}/inst/*/pids"):
                    try:
                        w = open(f).read().split()[1]
                        live += (
                            os.path.exists(f"/proc/{w}")
                            or time.time() - os.path.getmtime(f) < 5
                        )
                    except (OSError, IndexError):
                        live += 1
                if live < limit and first():
                    open(self.dir + "/pids", "w").write("0 0")
                    return
            time.sleep(1)

    def snapshot(self, out):
        """Dump all writable+code memory of the running game to out (npz-free: a directory of regions + index.json) for emu.py"""
        import json

        os.makedirs(out, exist_ok=True)
        p = self.pid()
        idx = []
        os.kill(p, signal.SIGSTOP)
        try:
            with open(f"/proc/{p}/mem", "rb", 0) as m:
                for line in open(f"/proc/{p}/maps"):
                    (
                        r,
                        perm,
                        *_,
                    ) = line.split()[:2]
                    a, b = (int(x, 16) for x in r.split("-"))
                    if b > 1 << 32 or "r" not in perm or b - a > 600 << 20:
                        continue
                    try:
                        m.seek(a)
                        d = m.read(b - a)
                    except OSError:
                        continue
                    if len(d) != b - a or not d.strip(b"\0"):
                        continue
                    o = open(f"{out}/{a:08x}", "wb")
                    for i in range(0, len(d), 65536):  # sparse
                        c = d[i : i + 65536]
                        if c.count(0) == len(c):
                            o.seek(len(c), 1)
                        else:
                            o.write(c)
                    o.truncate(len(d))
                    o.close()
                    idx.append([a, b - a, perm])
        finally:
            os.kill(p, signal.SIGCONT)
        json.dump(idx, open(out + "/index.json", "w"))
        return sum(x[1] for x in idx)

    def pid(self):
        for p in glob.glob("/proc/[0-9]*/cmdline"):
            try:
                c = open(p, "rb").read().replace(b"\0", b" ").decode("latin1")
                if c.startswith((self.game + "/fr3.exe",)):
                    return int(p.split("/")[2])
            except OSError:
                pass
        return None

    def stop(self):
        try:
            x, w = map(int, open(self.dir + "/pids").read().split())
        except OSError:
            return
        subprocess.run(
            [os.path.dirname(WINE) + "/wineserver", "-k"],
            env=self.env,
            stdout=-3,
            stderr=-3,
            timeout=20,
        )
        try:
            if "Xvfb" in open(f"/proc/{x}/cmdline").read():
                os.kill(x, signal.SIGTERM)
        except OSError:
            pass
        os.remove(self.dir + "/pids")
        time.sleep(0.5)

    def xdo(self, *a):
        subprocess.run(["xdotool", *map(str, a)], env=self.env, check=True)

    def key(self, *ks, gap=0.35):
        for k in ks:
            k, _, h = k.partition(":")
            self.xdo("keydown", k)
            time.sleep(float(h) if h else 0.08)
            self.xdo("keyup", k)
            time.sleep(gap)

    def shot(self, out):
        subprocess.run(
            ["import", "-window", "root", "-depth", "8", out], env=self.env, check=True
        )

    def mem(self, addr, size):
        with open(f"/proc/{self.pid()}/mem", "rb", 0) as f:
            f.seek(addr)
            return f.read(size)

    def write(self, addr, data):
        with open(f"/proc/{self.pid()}/mem", "r+b", 0) as f:
            f.seek(addr)
            f.write(data)

    def get(self, addr, t="u32", n=1):
        if t == "str":
            return self.mem(addr, 256 if n == 1 else n).split(b"\0")[0].decode("latin1")
        if t == "hex":
            return self.mem(addr, n).hex()
        f = FMT[t]
        v = struct.unpack(f"<{n}{f}", self.mem(addr, n * struct.calcsize(f)))
        return v[0] if n == 1 else v

    def f32(self, a, n=1):
        return self.get(a, "f32", n)

    def u32(self, a, n=1):
        return self.get(a, "u32", n)


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) < 2:
        sys.exit(__doc__)
    c, r = a[0], Ref(a[1])
    a = a[2:]

    def opt(k, d):
        return a[a.index(k) + 1] if k in a else d

    if c == "start":
        print(
            "pid",
            r.start(
                opt("--size", "1024x768"),
                "--no-asi" not in a,
                opt("--args", "nomusic nostream"),
            ),
        )
    elif c == "key":
        r.key(*a)
    elif c == "down":
        [r.xdo("keydown", k) for k in a]
    elif c == "up":
        [r.xdo("keyup", k) for k in a]
    elif c == "shot":
        r.shot(a[0])
    elif c == "read":
        print(r.get(int(a[0], 0), a[2] if len(a) > 2 else "u32", int(a[1], 0)))
    elif c == "write":
        r.write(
            int(a[0], 0),
            b"".join(
                struct.pack(
                    "<" + FMT[a[1]],
                    (float if a[1][0] == "f" else lambda v: int(v, 0))(v),
                )
                for v in a[2:]
            ),
        )
    elif c == "watch":
        sp = [(int(x.split(":")[0], 0), x.split(":")[1]) for x in a[2:]]
        t0 = time.time()
        print("t", *a[2:], sep="\t")
        while (t := time.time() - t0) < float(a[0]):
            print(f"{t:.4f}", *[r.get(*s) for s in sp], sep="\t")
            time.sleep(1 / float(a[1]))
    elif c == "log":
        print(open(r.game + "/DEBUG.LOG", errors="replace").read()[-6000:])
    elif c == "pid":
        print(r.pid())
    elif c == "stop":
        r.stop()
    elif c == "snapshot":
        print(r.snapshot(a[0]), "bytes")
