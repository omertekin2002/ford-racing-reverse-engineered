#!/usr/bin/env python3
"""Is a recording of the original the sum of the voices that this specification predicts?
  ~/.local/share/fr3-tools/venv/bin/python audio-effects_recording.py CHANNELS.json REC.wav LOCATION/TRACK BANKS...     e.g. rec0.json rec0.wav ENGLAND/FLORB AI_Z06.spc ENGINE3.SPC AI_4T.spc
The recording was made while the game stood still between two ticks (audio-effects_snapshots.py: navigate's gate closed), so every loop runs on with
constant volume, pan and frequency. CHANNELS.json: name, state, kind, volume, pan, frequency and emitter of each channel at that moment.
For each voice the place in its loop is found by correlation; then both sides' factors of all voices are fitted at once (least squares) and compared
with those of docs/original/audio-effects.md 2.2. Wine's own rate converter differs from Windows', so the rest is not zero."""

import json
import math
import os
import struct
import sys
import wave

import numpy as np

GAME = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../game/SND/")


def bank(path):
    d = open(path, "rb").read()
    n = struct.unpack_from("<I", d)[0]
    out = {}
    for i in range(n):
        o = 4 + i * 0x4C
        name = d[o : o + 64].split(b"\0")[0].decode()
        off, size = struct.unpack_from("<2I", d, o + 0x44)
        w = d[4 + n * 0x4C + off :][:size]
        p = w.index(b"data")
        length = struct.unpack_from("<I", w, p + 4)[0]
        out[name] = np.frombuffer(w[p + 8 : p + 8 + length], "<i2") / 32768.0
    return out


def play(s, step, first, n):
    """n frames of the endless loop s from the frame `first` (a fraction) on, third-order interpolation."""
    x = (first + np.arange(n) * step) % len(s)
    i = x.astype(int)
    t = x - i
    a, b, c, d = (s[(i + k) % len(s)] for k in (-1, 0, 1, 2))
    return (
        ((d - a) / 6 + (b - c) / 2) * t**3
        + ((a + c) / 2 - b) * t**2
        + (c - a / 3 - b / 2 - d / 6) * t
        + b
    )


def level(v):
    return math.trunc(-1000 * math.log2(255 / int(v * 255))) if int(v * 255) else -10000


def main():
    channels = json.load(open(sys.argv[1]))
    w = wave.open(sys.argv[2])
    rate = w.getframerate()
    rec = np.frombuffer(w.readframes(w.getnframes()), "<i2").reshape(-1, 2) / 32768.0
    rec = rec[
        rate // 2 : rate // 2 + 2 * rate
    ]  # the middle: neither edge of the recording
    group, track = sys.argv[3].split("/")
    shared = bank(GAME + "GEN_ENG.SPC") | bank(GAME + "TYRES.SPC")
    folder = f"{GAME}TRACK/{group}/{track}/"
    shared |= bank(folder + "STATIC/STATIC.SPC") | bank(
        folder + "ANIMATED/ANIMATED.SPC"
    )
    own = [bank(GAME + c) for c in sys.argv[4:]]  # banks of the cars, first car first
    engines = []
    voices = []
    for c in channels:
        if c["kind"] == 2 and c["emitter"] not in engines:
            engines.append(c["emitter"])
        if c["state"] != 1:
            continue
        s = own[engines.index(c["emitter"])] if c["kind"] == 2 else shared
        lv, p = level(c["volume"]), c["pan"]
        side = (-level(1 - p), 0) if p >= 0 else (0, level(1 + p))
        gain = [10 ** ((lv - side[0]) / 2000), 10 ** ((lv + side[1]) / 2000)]
        voices.append(dict(c, s=s[c["name"]], gain=np.array(gain)))
    n = len(rec)
    rest = rec.copy()
    voices.sort(key=lambda v: -np.std(v["s"]) * v["gain"].max())
    columns = []
    for v in voices:
        # a channel below 1000 Hz started at its own rate (PitchFloor)
        v["frequency"] = v["frequency"] if v["frequency"] >= 1000 else v["rate"]
        step = v["frequency"] / rate
        long = play(v["s"], step, 0.0, n + int(len(v["s"]) / step) + 2)
        mix = rest @ v["gain"]
        size = 1 << (len(long) + n).bit_length()
        cc = np.fft.irfft(
            np.fft.rfft(long, size) * np.conj(np.fft.rfft(mix, size)), size
        )
        cc = cc[: len(long) - n]
        k = int(np.argmax(cc))
        best = max(
            (abs(play(v["s"], step, (k + f) * step, n) @ mix), k + f)
            for f in np.linspace(-1, 1, 41)
        )
        v["first"] = best[1] * step
        columns.append(play(v["s"], step, v["first"], n))
        a = np.array(columns).T
        fit = np.linalg.lstsq(a, rec, rcond=None)[0]
        rest = rec - a @ fit
    print(f"{len(voices)} voices, recording RMS {np.sqrt((rec**2).mean()):.4f}")
    print(f"{'voice':34}{'Hz':>7}  predicted L, R dB   found L, R dB")
    db = 20 * np.log10(np.maximum(np.abs(fit), 1e-6))
    for v, got in zip(voices, db, strict=True):
        want = 20 * np.log10(np.maximum(v["gain"], 1e-6))
        power = np.std(v["s"]) * v["gain"].max()
        print(
            f"{v['name'][-32:]:34}{v['frequency']:7}  {want[0]:7.2f} {want[1]:7.2f}   {got[0]:7.2f} {got[1]:7.2f}   RMS {power:.4f}"
        )
    predicted = np.array(columns).T @ np.array([v["gain"] for v in voices])
    for name, x in (("fitted", rest), ("predicted", rec - predicted)):
        ratio = 10 * np.log10((x**2).mean() / (rec**2).mean())
        print(f"rest with {name} factors: {ratio:.1f} dB of the recording")


if __name__ == "__main__":
    main()
