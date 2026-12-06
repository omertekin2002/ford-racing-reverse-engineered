#!/usr/bin/env python3
"""Compares the TypeScript and Rust renders of drive_script.json by level and spectrum (not sample by sample: the
noise sources are random on both sides).

    python3 compare.py ts.wav rust.wav

Prints overall RMS, RMS per 0.5 s window, the spectral centroid per window, the waveform residual (informational), 1/3-octave band energies over the whole
render and octave band energies per 2 s segment, and exits non-zero unless every check is within tolerance:
  - per-window RMS within 1.5 dB (windows above -50 dBFS in the TS render),
  - 1/3-octave band energies within 3 dB (bands within 30 dB of the loudest band),
  - per-segment octave bands within 3 dB (bands within 30 dB of the segment's loudest band),
  - per-window spectral centroid within 10 % (windows above -50 dBFS).
"""
import struct
import sys

import numpy as np

WINDOW = 0.5
RMS_TOL_DB = 1.5
BAND_TOL_DB = 3.0
BAND_RANGE_DB = 30.0
CENTROID_TOL = 0.10
FLOOR_DBFS = -50.0


def read_wav(path):
    data = open(path, "rb").read()
    assert data[:4] == b"RIFF" and data[8:12] == b"WAVE", path
    at, fmt, samples = 12, None, None
    while at + 8 <= len(data):
        tag, size = data[at:at + 4], struct.unpack_from("<I", data, at + 4)[0]
        body = data[at + 8:at + 8 + size]
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", body)
        elif tag == b"data":
            samples = body
        at += 8 + size + (size & 1)
    codec, channels, rate, _, _, bits = fmt
    if codec == 3 and bits == 32:
        x = np.frombuffer(samples, dtype="<f4").astype(np.float64)
    elif codec == 1 and bits == 16:
        x = np.frombuffer(samples, dtype="<i2").astype(np.float64) / 32768.0
    else:
        raise SystemExit(f"{path}: unsupported WAV format {codec}/{bits}")
    return rate, x.reshape(-1, channels)


def db(power):
    return 10.0 * np.log10(np.maximum(power, 1e-20))


def mono(x):
    return x.mean(axis=1)


def spectrum(x, rate, nfft=8192):
    """Welch power spectrum (Hann, 50 % overlap)."""
    if len(x) < nfft:
        x = np.pad(x, (0, nfft - len(x)))
    window = np.hanning(nfft)
    hop = nfft // 2
    frames = [x[i:i + nfft] * window for i in range(0, len(x) - nfft + 1, hop)]
    power = np.mean([np.abs(np.fft.rfft(f)) ** 2 for f in frames], axis=0)
    return np.fft.rfftfreq(nfft, 1.0 / rate), power


def band_energies(freqs, power, centres, fraction):
    out = []
    for c in centres:
        lo, hi = c * 2 ** (-fraction / 2), c * 2 ** (fraction / 2)
        out.append(power[(freqs >= lo) & (freqs < hi)].sum())
    return np.array(out)


def centroid(x, rate):
    spec = np.abs(np.fft.rfft(x * np.hanning(len(x)))) ** 2
    freqs = np.fft.rfftfreq(len(x), 1.0 / rate)
    return (spec * freqs).sum() / max(spec.sum(), 1e-20)


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    rate_a, a = read_wav(sys.argv[1])
    rate_b, b = read_wav(sys.argv[2])
    assert rate_a == rate_b, "sample rates differ"
    rate = rate_a
    n = min(len(a), len(b))
    a, b = a[:n], b[:n]
    failures = []

    overall_a, overall_b = db(np.mean(a ** 2)), db(np.mean(b ** 2))
    print(f"overall RMS: TS {overall_a:7.2f} dBFS   Rust {overall_b:7.2f} dBFS   diff {overall_b - overall_a:+.2f} dB")
    lr = [db(np.mean((a[:, 0] - a[:, 1]) ** 2)), db(np.mean((b[:, 0] - b[:, 1]) ** 2))]
    print(f"L-R difference power: TS {lr[0]:7.2f} dB   Rust {lr[1]:7.2f} dB")
    print(f"peak: TS {np.abs(a).max():.3f}   Rust {np.abs(b).max():.3f}")
    residual = db(np.mean((a - b) ** 2)) - overall_a
    print(f"waveform residual (TS - Rust) re TS: {residual:7.2f} dB  (informational: random noise sources differ)")

    print("\nwindow    TS dBFS  Rust dBFS   diff   TS centroid  Rust centroid  ratio  residual")
    step = int(WINDOW * rate)
    ma, mb = mono(a), mono(b)
    worst_rms, worst_centroid = 0.0, 0.0
    for i in range(0, n - step + 1, step):
        wa, wb = ma[i:i + step], mb[i:i + step]
        ra, rb = db(np.mean(wa ** 2)), db(np.mean(wb ** 2))
        ca, cb = centroid(wa, rate), centroid(wb, rate)
        mark = ""
        if ra > FLOOR_DBFS:
            worst_rms = max(worst_rms, abs(rb - ra))
            worst_centroid = max(worst_centroid, abs(cb / ca - 1))
            if abs(rb - ra) > RMS_TOL_DB:
                mark += "  RMS!"
                failures.append(f"window {i / rate:.1f}s RMS {rb - ra:+.2f} dB")
            if abs(cb / ca - 1) > CENTROID_TOL:
                mark += "  CENTROID!"
                failures.append(f"window {i / rate:.1f}s centroid ratio {cb / ca:.3f}")
        res = db(np.mean((wa - wb) ** 2)) - ra
        print(f"{i / rate:5.1f}s  {ra:8.2f}  {rb:8.2f}  {rb - ra:+6.2f}  {ca:9.0f} Hz  {cb:9.0f} Hz  {cb / ca:6.3f}  {res:7.1f} dB{mark}")

    print("\n1/3-octave bands over the whole render")
    centres = 1000.0 * 2 ** (np.arange(-15, 13) / 3.0)  # 31.5 Hz .. 16 kHz
    fa, pa = spectrum(ma, rate)
    _, pb = spectrum(mb, rate)
    ea, eb = db(band_energies(fa, pa, centres, 1 / 3)), db(band_energies(fa, pb, centres, 1 / 3))
    top = ea.max()
    worst_band = 0.0
    print("  centre     TS dB   Rust dB    diff")
    for c, x, y in zip(centres, ea, eb):
        checked = x > top - BAND_RANGE_DB
        mark = ""
        if checked:
            worst_band = max(worst_band, abs(y - x))
            if abs(y - x) > BAND_TOL_DB:
                mark = "  BAND!"
                failures.append(f"1/3-octave {c:.0f} Hz {y - x:+.2f} dB")
        print(f"{c:8.0f}  {x - top:8.2f}  {y - top:8.2f}  {y - x:+6.2f}{'' if checked else '   (below range)'}{mark}")

    print("\noctave bands per 2 s segment (dB re the TS segment's loudest band; diff Rust - TS)")
    octaves = 1000.0 * 2.0 ** np.arange(-5, 5)  # 31.25 Hz .. 16 kHz
    print("segment " + "".join(f"{c:>8.0f}" for c in octaves))
    seg = 2 * rate
    worst_segment = 0.0
    for i in range(0, n - seg + 1, seg):
        fa, pa = spectrum(ma[i:i + seg], rate, 4096)
        _, pb = spectrum(mb[i:i + seg], rate, 4096)
        ea, eb = db(band_energies(fa, pa, octaves, 1)), db(band_energies(fa, pb, octaves, 1))
        top = ea.max()
        cells = []
        for c, x, y in zip(octaves, ea, eb):
            if x > top - BAND_RANGE_DB:
                worst_segment = max(worst_segment, abs(y - x))
                cells.append(f"{y - x:+7.2f}" + ("!" if abs(y - x) > BAND_TOL_DB else " "))
                if abs(y - x) > BAND_TOL_DB:
                    failures.append(f"segment {i / rate:.0f}s octave {c:.0f} Hz {y - x:+.2f} dB")
            else:
                cells.append("      . ")
        print(f"{i / rate:5.0f}s  " + "".join(cells))

    print(f"\nworst: window RMS {worst_rms:.2f} dB (tol {RMS_TOL_DB}), 1/3-octave {worst_band:.2f} dB (tol {BAND_TOL_DB}),"
          f" segment octave {worst_segment:.2f} dB (tol {BAND_TOL_DB}), centroid {worst_centroid * 100:.1f} % (tol {CENTROID_TOL * 100:.0f} %)")
    if failures:
        print("FAIL")
        for f in failures:
            print("  " + f)
        sys.exit(1)
    print("PASS")


if __name__ == "__main__":
    main()
