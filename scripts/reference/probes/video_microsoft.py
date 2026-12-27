#!/usr/bin/env python3
"""Microsoft's own WMA 2 decoder against ffmpeg, which `fr3-video` follows.

    video_microsoft.py DIRECTORY

DIRECTORY holds `wmaencdata.bin`, `wmadecdata.bin`, `audiodata.bin` and `transform.c` of dlls/mf/tests in the Wine sources
(gitlab.winehq.org/wine/wine). They were recorded on Windows: a second of sound, what CLSID_CWMAEncMediaObject made of it, and
what CLSID_CWMADecMediaObject gave for the first block of that. Prints where Microsoft's samples lie in ffmpeg's output
without its cut at the beginning, and in the sound that was encoded. 22050 Hz: a frame has 1024 samples."""

import os
import re
import struct
import subprocess
import sys
import tempfile

import numpy as np

BLOCK = 1487


def wav(data, extra):
    form = struct.pack("<HHIIHHH", 0x161, 2, 22050, 4003, BLOCK, 16, len(extra)) + extra
    body = b"WAVEfmt " + struct.pack("<I", len(form)) + form + b"data" + struct.pack("<I", len(data)) + data
    return b"RIFF" + struct.pack("<I", len(body)) + body


def main():
    def read(name):
        with open(os.path.join(sys.argv[1], name), "rb") as file:
            return file.read()

    values = re.search(rb"wma_codec_data\[\d*\]\s*=\s*\{([^}]*)\}", read("transform.c")).group(1)
    extra = bytes(int(value, 0) for value in values.split(b",") if value.strip())
    with tempfile.NamedTemporaryFile(suffix=".wav") as file:
        file.write(wav(read("wmaencdata.bin"), extra))
        file.flush()
        command = ["ffmpeg", "-v", "error", "-flags2", "+skip_manual", "-i", file.name, "-f", "f32le", "-"]
        whole = np.frombuffer(subprocess.run(command, capture_output=True, check=True).stdout, "<f4").reshape(-1, 2) * 32768.0
    microsoft = np.frombuffer(read("wmadecdata.bin"), "<i2").reshape(-1, 2).astype(float)
    source = np.frombuffer(read("audiodata.bin"), "<f4").reshape(-1, 2) * 32768.0
    count = len(microsoft)
    for frames in range(5):
        difference = np.abs(whole[frames * 1024 :][:count] - microsoft)
        print(f"ffmpeg from frame {frames}: largest difference {difference.max():.3f} steps of 16 bits")
    print("not the nearest step:", int((np.rint(whole[2048:][:count]) != microsoft).sum()), "of", microsoft.size)
    print("against the encoded sound from its first sample: RMS", round(float(np.sqrt(((microsoft - source[:count]) ** 2).mean())), 1))


if __name__ == "__main__":
    main()
