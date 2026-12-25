#!/usr/bin/env python3
"""The original with a working sound device (a private PulseAudio null sink), for sound probes.
  audio-effects_live.py N setup                    fetch PulseAudio into the work directory (apt-get download + dpkg -x: nothing is installed)
  audio-effects_live.py N snapshot DIR [TRACK CAR] race, 60 ticks after GO at full throttle, whole-process snapshot with live sound objects (for audio-effects_model.py)
  audio-effects_live.py N record OUT.wav SECONDS [TRACK CAR]   what the original plays from GO on (music and speech off)
  audio-effects_live.py N channels [TRACK CAR]     list every sound channel of a running race
Without a device DirectSoundCreate8 fails and every sound object stays empty: fr3ref.py's normal runs cannot show sound state."""

import os
import sys
import subprocess
import time
import wave
import glob

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import S as REFROOT
from navigate import Game

W = REFROOT + "/work/audio-effects/pa"


def setup():
    os.makedirs(W + "/deb", exist_ok=True)
    pk = [
        line.split()[1]
        for line in subprocess.run(
            [
                "apt-get",
                "install",
                "-s",
                "--no-install-recommends",
                "pulseaudio",
                "pulseaudio-utils",
            ],
            capture_output=True,
            text=True,
        ).stdout.splitlines()
        if line.startswith("Inst")
    ]
    subprocess.run(
        ["apt-get", "download"]
        + [p for p in pk if p not in ("systemd", "dbus", "adduser")],
        cwd=W + "/deb",
        check=True,
    )
    for d in glob.glob(W + "/deb/*.deb"):
        subprocess.run(["dpkg", "-x", d, W], check=True, stderr=-3)


class Pulse:
    def __enter__(s):
        m = glob.glob(W + "/usr/lib/pulse*/modules")[0]
        L = W + "/usr/lib/x86_64-linux-gnu"
        for d in ("run", "home"):
            os.makedirs(f"{W}/{d}", mode=0o700, exist_ok=True)
        s.sock = f"{W}/run/sock{os.getpid()}"
        s.env = dict(
            os.environ,
            LD_LIBRARY_PATH=f"{L}:{L}/pulseaudio:{m}",
            HOME=W + "/home",
            XDG_RUNTIME_DIR=W + "/run",
            PULSE_RUNTIME_PATH=W + "/run",
            PULSE_SERVER="unix:" + s.sock,
        )
        s.p = subprocess.Popen(
            [
                W + "/usr/bin/pulseaudio",
                "-n",
                "--daemonize=no",
                "--exit-idle-time=-1",
                "--disable-shm=1",
                "--use-pid-file=no",
                "-p",
                m,
                "-L",
                "module-null-sink sink_name=n rate=44100 channels=2 format=s16le",
                "-L",
                f"module-native-protocol-unix auth-anonymous=1 socket={s.sock}",
            ],
            env=s.env,
            stdout=-3,
            stderr=-3,
        )
        time.sleep(1.5)
        return s

    def __exit__(s, *a):
        s.p.terminate()

    def record(s, seconds, out):
        q = subprocess.Popen(
            [
                W + "/usr/bin/pacat",
                "-r",
                "-d",
                "n.monitor",
                "--rate=44100",
                "--channels=2",
                "--format=s16le",
                "--raw",
            ],
            env=s.env,
            stdout=subprocess.PIPE,
        )
        d = b""
        n = int(seconds * 44100) * 4
        while len(d) < n:
            d += q.stdout.read(65536)
        q.terminate()
        w = wave.open(out, "wb")
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(44100)
        w.writeframes(d[:n])
        w.close()


class SoundGame(Game):
    def __init__(g, n, pulse, **k):
        super().__init__(n, **k)
        g.env["PULSE_SERVER"] = "unix:" + pulse.sock


def channels(g):
    """(sample, state 0 start 1 playing 2 stopped 3 paused, flags, volume type, volume with balance, final volume, pan, frequency)"""
    o = []
    em = g._u(0x5906CC)
    while em:
        E = g._u(em)
        ch = g._u(E + 0x30)
        while ch:
            o.append(
                (
                    g.rd(ch + 8, 64).split(b"\0")[0].decode(),
                    g._u(ch + 0x54),
                    g._u(ch + 0x4C),
                    g._u(ch + 0x60),
                    g._f(ch + 0x7C),
                    g._f(ch + 0x88),
                    g._f(ch + 0x8C),
                    g._u(ch + 0x6C),
                )
            )
            ch = g._u(ch + 0x9C)
        em = g._u(em + 8)
    return o


if __name__ == "__main__":
    n, what, *a = sys.argv[1:]
    if what == "setup":
        setup()
        sys.exit()
    k = {"snapshot": 1, "record": 2, "channels": 0}[what]
    track, car = (a[k:] + ["JAPAF", "COBRA"])[:2] if len(a) > k else ("JAPAF", "COBRA")
    with Pulse() as p, SoundGame(int(n), p) as g:
        g.race(track, car=car, ai=5)
        g.wait_go()
        c = g.cars()[0]
        if what == "record":
            g.controls(c, 1.0)
            g.run()
            p.record(float(a[1]), a[0])
        else:
            for _ in range(60):
                g.controls(c, 1.0)
                g.step(1)
            if what == "snapshot":
                print(g.snapshot(a[0]), "bytes")
            else:
                for x in channels(g):
                    print(*x)
