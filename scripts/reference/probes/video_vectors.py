#!/usr/bin/env python3
"""Test data of `fr3-video`, made by ffmpeg from the game's movies and music and from synthetic films (`video_synthetic.py`).

    video_vectors.py [compare]

Writes `rust/crates/fr3-video/tests/data`. With `compare`: decodes every movie, every music file and 120 synthetic films
completely with `rust/target/release/examples/decode` and with ffmpeg and prints the differences.
ffmpeg runs with `-flags bitexact`: without it, some of its x86 code rounds half pixels differently."""

import glob
import os
import subprocess
import sys
import tempfile
import zlib

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from video_synthetic import film

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
DATA = os.path.join(ROOT, "rust/crates/fr3-video/tests/data")
DECODE = os.path.join(ROOT, "rust/target/release/examples/decode")
# Every pixel by itself, exact arithmetic: the chroma sample that belongs to it, no dither.
SCALE = "neighbor+accurate_rnd+full_chroma_int+bitexact"
MUSIC = ["FRONTEND/FSR_MENU.WMA", "FRONTEND/BJ_MENU1.wma", "FRONTEND/E6_MENU1.wma", "INGAME/PY_RACE3.wma"]
STRIDE = 97
MUSIC_SAMPLES = 5 * 44100 * 2


def run(*command):
    return subprocess.run(command, capture_output=True, check=True).stdout


def ffmpeg(path, *options, before=()):
    return run("ffmpeg", "-v", "fatal", "-flags", "bitexact", *before, "-i", path, *options, "-")


def pictures(path, form, before=()):
    scale = ("-sws_flags", SCALE) if form == "rgba" else ()
    return ffmpeg(path, "-map", "0:v", "-fps_mode", "passthrough", *scale, "-f", "rawvideo", "-pix_fmt", form, before=before)


def samples(path):
    return np.frombuffer(ffmpeg(path, "-vn", "-f", "f32le"), "<f4")


def times(path):
    out = run("ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "packet=pts", "-of", "csv=p=0", path)
    return [int(line.strip(",")) for line in out.decode().split()]


def checks(data, count):
    size = len(data) // count
    return [f"{zlib.crc32(data[i * size : (i + 1) * size]):08x}" for i in range(count)]


def movies():
    return sorted(glob.glob(os.path.join(ROOT, "game/ANIMS/*/*.wmv")))


def asf(kind, seed, directory):
    """A synthetic film in the container of the game's movies."""
    source, path = os.path.join(directory, "film.avi"), os.path.join(directory, "film.asf")
    with open(source, "wb") as file:
        file.write(film(kind, seed))
    run("ffmpeg", "-y", "-v", "fatal", "-i", source, "-c", "copy", "-flags", "bitexact", "-f", "asf", path)
    return path


def write():
    lines = ["# file, then for each picture: time in ms, CRC-32 of the planes, CRC-32 of the RGBA pixels"]
    for path in movies():
        at = times(path)
        rows = zip(at, checks(pictures(path, "yuv420p"), len(at)), checks(pictures(path, "rgba"), len(at)), strict=True)
        lines.append("> " + os.path.relpath(path, os.path.join(ROOT, "game")))
        lines += [f"{time} {yuv} {rgba}" for time, yuv, rgba in rows]
    with open(os.path.join(DATA, "video_movies.txt"), "w") as file:
        file.write("\n".join(lines) + "\n")

    lines, kept = [f"# file, samples of all channels compared (all, or the first ones); every {STRIDE}th is in video_audio.bin"], []
    sounds = [path for path in movies() if b"audio" in run("ffprobe", "-v", "error", "-show_entries", "stream=codec_type", path)]
    for path in sounds + [os.path.join(ROOT, "game/SND/MUSIC", name) for name in MUSIC]:
        data = samples(path)
        if "MUSIC" in path:
            data = data[:MUSIC_SAMPLES]
        lines.append(f"{os.path.relpath(path, os.path.join(ROOT, 'game'))} {len(data)}")
        kept.append(data[::STRIDE])
    with open(os.path.join(DATA, "video_audio.txt"), "w") as file:
        file.write("\n".join(lines) + "\n")
    np.concatenate(kept).astype("<f4").tofile(os.path.join(DATA, "video_audio.bin"))

    lines = ["# synthetic film, then the CRC-32 of the planes of each picture"]
    with tempfile.TemporaryDirectory() as directory:
        for kind in ("wmv1", "wmv3"):
            for seed in range(1, 13):
                path = asf(kind, seed, directory)
                name = f"video_{kind}_{seed:02}.asf"
                with open(path, "rb") as source, open(os.path.join(DATA, name), "wb") as file:
                    file.write(source.read())
                planes = pictures(path, "yuv420p", before=("-cpuflags", "0"))
                lines.append(" ".join([name, *checks(planes, len(times(path)))]))
    with open(os.path.join(DATA, "video_synthetic.txt"), "w") as file:
        file.write("\n".join(lines) + "\n")


def compare():
    for path in movies():
        for what, form in (("video", "yuv420p"), ("rgba", "rgba")):
            ours, theirs = (np.frombuffer(data, "u1") for data in (run(DECODE, path, what), pictures(path, form)))
            same = len(ours) == len(theirs)
            wrong = np.abs(ours.astype("i2") - theirs) if same else np.array([999])
            print(os.path.basename(path), what, len(times(path)), "pictures,", (wrong != 0).sum(), "values differ, by at most", wrong.max())
        if b"audio" in run("ffprobe", "-v", "error", "-show_entries", "stream=codec_type", path):
            compare_sound(path)
    for path in sorted(glob.glob(os.path.join(ROOT, "game/SND/MUSIC/*/*.[wW][mM][aA]"))):
        compare_sound(path)
    with tempfile.TemporaryDirectory() as directory:
        for kind in ("wmv1", "wmv3"):
            wrong = 0
            for seed in range(1, 61):
                path = asf(kind, seed, directory)
                wrong += run(DECODE, path, "video") != pictures(path, "yuv420p", before=("-cpuflags", "0"))
            print("synthetic", kind, wrong, "of 60 films differ")


def compare_sound(path):
    ours, theirs = np.frombuffer(run(DECODE, path, "audio"), "<f4"), samples(path)
    # Ours has 16 bits, like Microsoft's decoder; halfway values may round to either side.
    theirs = np.clip(np.rint(theirs * 32768.0), -32768, 32767) / 32768
    count = min(len(ours), len(theirs))
    print(os.path.basename(path), "samples", len(ours), len(theirs), "steps of 16 bits: largest difference", np.abs(ours[:count] - theirs[:count]).max() * 32768, "in", (ours[:count] != theirs[:count]).sum())


if __name__ == "__main__":
    if sys.argv[1:] == ["compare"]:
        compare()
    else:
        write()
