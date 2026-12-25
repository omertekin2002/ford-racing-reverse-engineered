#!/usr/bin/env python3
"""Random films that use every feature of the WMV1 and WMV3 syntax that `fr3-video` decodes, more than the game's films do.

    video_synthetic.py wmv1|wmv3 SEED OUT.avi

The code tables come from the Rust sources, so a wrong entry shows as a difference to ffmpeg. `video_vectors.py` makes
the test data of the crate with this. Not generated: a plain coefficient with the value 0, which ffmpeg turns into a small
negative value in predicted blocks."""

import os
import random
import re
import struct
import sys

SOURCES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../rust/crates/fr3-video/src")
FRAMES = 12
ESCAPE_DC = 119


def tables(name):
    with open(os.path.join(SOURCES, name)) as file:
        found = re.findall(r"const (\w+): \[\w+; \d+\] = \[(.*?)\];", file.read(), re.S)
    return {k: [int(x, 0) for x in v.split(",") if x.strip()] for k, v in found}


def codes(table, name):
    return list(zip(table[name + "_CODES"], table[name + "_BITS"], strict=True))


class Coefficients:
    def __init__(self, table, name, first_last):
        self.codes = codes(table, name)
        self.values = list(zip(table[name + "_RUNS"], table[name + "_LEVELS"], strict=True))
        self.first_last = first_last
        self.most_level, self.most_run = {}, {}
        for i, (run, level) in enumerate(self.values):
            last = i >= first_last
            self.most_level[last, run] = max(self.most_level.get((last, run), 0), level)
            self.most_run[last, level] = max(self.most_run.get((last, level), 0), run)


W1 = tables("wmv1_tables.rs")
W3 = tables("wmv3_tables.rs")
INTRA_PATTERN = codes(W1, "INTRA_CBP")
INTER_PATTERN = codes(W1, "INTER_CBP")
DC = [[codes(W1, f"DC_{plane}_{i}") for plane in ("LUMA", "CHROMA")] for i in (0, 1)]
COEF = [Coefficients(W1, f"COEF_{i}", last) for i, last in enumerate((85, 119, 67, 81, 99, 58))]
AC = [Coefficients(W3, f"AC_{i}", last) for i, last in enumerate(W3["AC_LAST"])]
MOTION = [codes(W1, f"MOTION_{i}") for i in (0, 1)]


class Picture:
    """The bits of a picture, and what its syntax remembers."""

    def __init__(self, rng, long_bits):
        self.rng, self.long_bits = rng, long_bits
        self.bits = []
        self.quantizer = 0
        self.lengths = None  # bits of the run and of the level of plain coefficients
        self.coded = {}

    def put(self, value, count):
        self.bits += [value >> i & 1 for i in range(count - 1, -1, -1)]

    def code(self, code):
        self.put(*code)

    def flag(self):
        value = self.rng.randrange(2)
        self.put(value, 1)
        return value

    def one_of_three(self):
        value = self.rng.randrange(3)
        self.put((0, 2, 3)[value], (1, 2, 2)[value])
        return value

    def data(self):
        bits = self.bits + [0] * (-len(self.bits) % 8)
        return bytes(int("".join(map(str, bits[i : i + 8])), 2) for i in range(0, len(bits), 8)) + bytes(4)

    def intra_pattern(self, pattern, x, y):
        """The luma bits are sent as the difference to what the neighbours let expect."""
        sent = pattern & 3
        for n in range(4):
            bx, by, flag = x * 2 + n % 2, y * 2 + n // 2, pattern >> (5 - n) & 1
            left, corner, above = (self.coded.get(at, 0) for at in ((bx - 1, by), (bx - 1, by - 1), (bx, by - 1)))
            sent |= (flag ^ (left if corner == above else above)) << (5 - n)
            self.coded[bx, by] = flag
        self.code(INTRA_PATTERN[sent])

    def dc(self, table, chroma, finer=0):
        size = self.rng.choice((0, 0, 1, 2, 3, 5, 9, 20, ESCAPE_DC))
        self.code(DC[table][chroma][size])
        if size == ESCAPE_DC:
            self.put(self.rng.randrange(40), 8 + finer)
        elif size and finer:
            self.put(self.rng.randrange(1 << finer), finer)
        if size:
            self.flag()

    def new_lengths(self):
        rng = self.rng
        if self.quantizer >= 8:
            return rng.randrange(3, 7), rng.randrange(2, 9)
        short = rng.random() < 0.7
        return rng.randrange(3, 7), rng.randrange(1, 8) if short else 8 + rng.randrange(1 << self.long_bits)

    def put_lengths(self, run_bits, level_bits):
        if self.quantizer < 8:
            if level_bits < 8:
                self.put(level_bits, 3)
            else:
                self.put(0, 3)
                self.put(level_bits - 8, self.long_bits)
        else:
            self.put(0, level_bits - 2)
            if level_bits < 8:
                self.put(1, 1)
        self.put(run_bits - 3, 2)

    def choose(self, table, last, escape, room, largest):
        """A coefficient that fits: its code, run, level and the lengths it needs."""
        for _ in range(200):
            code = self.rng.randrange(table.first_last, len(table.values)) if last else self.rng.randrange(table.first_last)
            run, level = table.values[code]
            lengths = None
            if escape == 1:
                level += table.most_level[last, run]
            elif escape == 2:
                run += table.most_run[last, level] + 1
            elif escape == 3:
                lengths = self.lengths or self.new_lengths()
                run = self.rng.randrange(min(1 << lengths[0], 64))
                level = self.rng.randrange(1, max(2, min(1 << lengths[1], largest + 1)))
            if run <= room and level <= max(largest, 3):
                return code, run, level, lengths
        return None

    def block(self, table, place):
        # Values beyond this overflow the 16 bits of the transforms, where decoders may differ.
        largest = max(1, 1500 // (2 * self.quantizer))
        count = self.rng.choice((1, 1, 2, 3, 6, 20))
        last = False
        while not last:
            count -= 1
            last = count <= 0 or place >= 60
            escape = self.rng.choice((0, 0, 0, 0, 1, 2, 3))
            found = None
            while found is None:
                found = self.choose(table, last, escape, (63 if last else 62) - place, largest)
                if found is None:
                    last, escape = True, 0
            code, run, level, lengths = found
            if escape:
                self.code(table.codes[-1])
                self.put((1, 1, 0)[escape - 1], (1, 2, 2)[escape - 1])
            if escape == 3:
                self.put(last, 1)
                if self.lengths is None:
                    self.lengths = lengths
                    self.put_lengths(*lengths)
                self.put(run, lengths[0])
                self.flag()
                self.put(level, lengths[1])
            else:
                self.code(table.codes[code])
                self.flag()
            place += run + 1


def wmv1(rng, width, height):
    columns, rows = (width + 15) // 16, (height + 15) // 16
    rate = rng.choice((20, 45, 60, 120, 200, 900))
    for number in range(FRAMES):
        intra_picture = number == 0 or rng.random() < 0.15
        p = Picture(rng, 1)
        p.put(0 if intra_picture else 1, 2)
        p.quantizer = rng.randrange(1, 32)
        p.put(p.quantizer, 5)
        skip = False
        if intra_picture:
            p.put(0x16 + rng.randrange(1, min(rows, 4) + 1), 5)
            p.put(25, 5)
            p.put(rate, 11)
            p.flag()
        else:
            skip = p.flag()
        table_per_macroblock = p.flag() if rate > 50 else 0
        if not table_per_macroblock:
            chroma = luma = p.one_of_three()
            if intra_picture:
                luma = p.one_of_three()
        dc_table = p.flag()
        motion = MOTION[p.flag()] if not intra_picture else None
        sides = not intra_picture and width * height < 320 * 240 and rate <= 128
        for y in range(rows):
            for x in range(columns):
                pattern = rng.choice((0, rng.randrange(64), rng.randrange(64)))
                intra = intra_picture or rng.random() < 0.3
                if intra_picture:
                    p.intra_pattern(pattern, x, y)
                else:
                    if skip:
                        if rng.random() < 0.2:
                            p.put(1, 1)
                            continue
                        p.put(0, 1)
                    p.code(INTER_PATTERN[(0 if intra else 64) | pattern])
                if intra:
                    p.flag()
                    if sides:
                        p.code(rng.choice(((0, 1), (2, 2), (6, 3), (7, 3))))
                if table_per_macroblock and pattern:
                    chroma = luma = p.one_of_three()
                if not intra:
                    code = rng.randrange(len(motion))
                    p.code(motion[code])
                    if code == len(motion) - 1:
                        p.put(rng.randrange(64), 6)
                        p.put(rng.randrange(64), 6)
                for n in range(6):
                    if intra:
                        p.dc(dc_table, n > 3)
                    if pattern >> (5 - n) & 1:
                        table = luma if n < 4 or not intra else chroma
                        p.block(COEF[table + (0 if intra and n < 4 else 3)], 1 if intra else 0)
        yield intra_picture, p.data()


def wmv3_options(quantizer_mode, loop_filter):
    fields = ((1, 2), (0, 2), (6, 3), (18, 5), (loop_filter, 1), (0, 2), (1, 1), (0, 4), (1, 1), (0, 7))
    p = Picture(None, 2)
    for value, count in (*fields, (quantizer_mode, 2), (0, 1), (1, 1)):
        p.put(value, count)
    return p.data()[:4] + b"\0"


def wmv3(rng, width, height, quantizer_mode):
    for number in range(FRAMES):
        p = Picture(rng, 2)
        p.put(number & 3, 2)
        p.put(0, 1 + 7)
        index = rng.choice((1, 2, rng.randrange(1, 9), rng.randrange(1, 32)))
        p.put(index, 5)
        if index < 9:
            p.flag()
        if quantizer_mode == 1:
            p.flag()
        p.quantizer = W3["QUANTIZER_IMPLICIT"][index] if quantizer_mode == 0 else index
        chroma, luma = p.one_of_three(), p.one_of_three()
        sets = (6 if index < 9 else 2, 0, 4)
        dc_table = p.flag()
        finer = 3 - p.quantizer if p.quantizer < 3 else 0
        for y in range((height + 15) // 16):
            for x in range((width + 15) // 16):
                pattern = rng.choice((0, rng.randrange(64), rng.randrange(64)))
                p.intra_pattern(pattern, x, y)
                p.flag()
                for n in range(6):
                    p.dc(dc_table, n > 3, finer)
                    if pattern >> (5 - n) & 1:
                        p.block(AC[sets[luma] if n < 4 else sets[chroma] + 1], 1)
        yield True, p.data()


def chunk(tag, data):
    return tag + struct.pack("<I", len(data)) + data + bytes(len(data) & 1)


def avi(codec, width, height, extra, frames):
    head = struct.pack("<14I", 40000, 0, 0, 0x10, len(frames), 0, 1, 0, width, height, 0, 0, 0, 0)
    stream = struct.pack("<4s4s10I4h", b"vids", codec, 0, 0, 0, 1, 25, 0, len(frames), 0, 0, 0, 0, 0, width, height)
    info = struct.pack("<IiiHH4sIiiII", 40 + len(extra), width, height, 1, 24, codec, width * height * 3, 0, 0, 0, 0)
    streams = chunk(b"LIST", b"strl" + chunk(b"strh", stream) + chunk(b"strf", info + extra))
    movie, index = b"movi", b""
    for key, data in frames:
        index += struct.pack("<4sIII", b"00dc", 0x10 if key else 0, len(movie), len(data))
        movie += chunk(b"00dc", data)
    body = b"AVI " + chunk(b"LIST", b"hdrl" + chunk(b"avih", head) + streams) + chunk(b"LIST", movie)
    return chunk(b"RIFF", body + chunk(b"idx1", index))


def film(kind, seed):
    """An AVI file."""
    rng = random.Random(seed)
    width, height = rng.choice(((64, 48), (70, 50), (96, 80), (176, 144), (33, 130)))
    if kind == "wmv1":
        return avi(b"WMV1", width, height, b"", list(wmv1(rng, width, height)))
    mode = rng.randrange(4)
    extra = wmv3_options(mode, rng.randrange(2))
    return avi(b"WMV3", width, height, extra, list(wmv3(rng, width, height, mode)))


if __name__ == "__main__":
    with open(sys.argv[3], "wb") as output:
        output.write(film(sys.argv[1], int(sys.argv[2])))
