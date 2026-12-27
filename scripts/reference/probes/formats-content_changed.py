#!/usr/bin/env python3
"""Runs the original's loaders on CHANGED copies of the text files: single records with numbers in odd spellings, lines left out,
doubled, joined or in another order, comments in odd places. Shows whether the port reads files as the original does and not only
the shipped ones. Writes rust/crates/fr3-formats/tests/data/changed.bin for tests/changed_files.rs.

  ~/.local/share/fr3-tools/venv/bin/python formats-content_changed.py [SEED [CASES_PER_FILE [FILE]]]     (1 and 6 for the test's data)
OUT=folder/ writes elsewhere; `CHANGED=folder/changed.bin SHOW=20 cargo test --release -p fr3-formats --test changed_files` compares it.

A state holds one case: "PART PATH NUMBER", the text at 0x10000, its length at 0xfff0, 1 at 0xfff4 when the original stops at it (or never
ends), and what the original made of it: memory for the databases, lines (0x40000) for the others. Memory lies over databases.bin."""

import importlib
import os
import random
import re
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from unicorn import UcError

D = importlib.import_module("formats-content_dump")

TEXT, REPORT = 0x10000, 0x40000
SHIPPED = dict(D.FILES)
shipped_read = D.read
changed = {}  # path -> content
D.read = lambda p: changed[D.path(p)] if D.path(p) in changed else shipped_read(p)


def limits(e, f, eax=0, edx=0):
    """Calls a loader. False when the original stops or does not end."""
    try:
        e.call(f, eax=eax, edx=edx, max_insn=20_000_000)
        return True
    except (D.Refused, AssertionError, RuntimeError):
        return False


# Loader, file, the tag that begins a record, the longest part (records) of the file to use.
DATABASES = [
    (0x51DC80, "CARS/BODYDATA", "TYPE", 3),
    (0x51EBD0, "CARS/BRAKDATA", "TYPE", 5),
    (0x51FE30, "ENGSND", "NAME", 3),
    (0x5206B0, "CARS/CTRLDATA", "TYPE", 3),
    (0x520BA0, "CARS/ENGDATA", "TYPE", 4),
    (0x5215D0, "CARS/GEARDATA", "TYPE", 4),
    (0x521BD0, "CARS/TYREDATA", "TYPE", 3),
    (0x5224E0, "CARS/CARSETUP", "CAR_TYPE", 3),
    (0x5218A0, "CARS/MATDATA", "TYPE", 5),
    (0x522ED0, "TRACKS", "TRACK", 4),
    (0x523440, "SURFACE", "TYPE", 5),
    (0x521160, "GAMEPLAY/RULES", "TYPE", 4),
    (0x51EE10, "CARS/CARDATA", "CAR_TYPE", 4),
    (0x51FAD0, "COMP", "NAME", 3),
    (0x523AB0, "TUNING/OTLIMIT", "TRACK", 4),
]
TUNING = ["SECONDS", "SKILLS", "AIMOD", "RLMOD", "DRMOD", "DRTIME", "OTMOD", "OT_TIME", "OTSPC1", "OTSPC2"]


def part(rng, text, tag, most):
    """Some records of a file, with those they inherit from before them."""
    starts = [m.start() for m in re.finditer(rf"(?m)^:{tag}\b", text)]
    records = [text[a:b] for a, b in zip(starts, starts[1:] + [len(text)], strict=True)]
    name = [re.match(r"\s*:\w+\s+\"?([\w\-.]*)", r)[1] for r in records]
    first = rng.randrange(len(records))
    wanted = set(range(first, min(len(records), first + rng.randint(1, most))))
    todo = list(wanted)
    while todo:
        i = todo.pop()
        for p in re.findall(r"(?m)^[ \t]*:INHERIT_TYPE\s+([\w\-.]+)", records[i]):
            for j in range(i - 1, -1, -1):
                if name[j].lower() == p.lower():
                    if j not in wanted:
                        wanted.add(j)
                        todo.append(j)
                    break
    return "".join(records[i] for i in sorted(wanted))


def number(rng):
    return rng.choice(["0", "-0.0", ".5", "-.75", "1e3", "2.5f", "+3.125", "007.70", "1.23456789012", "98765.4321", "-12.3", "3.", "4,5", "0.1", "1.9", "255", "-1", "16777217", "0.0003"])


def change(rng, text):
    """One change."""
    lines = text.split("\r\n")
    i = rng.randrange(len(lines))
    kind = rng.randrange(13)
    if kind < 4:
        found = list(re.finditer(r"(?<![\w.])-?\d+(\.\d+)?f?(?![\w.])", text))
        if found:
            m = rng.choice(found)
            return text[: m.start()] + number(rng) + text[m.end() :]
    elif kind == 4:
        del lines[i]
    elif kind == 5:
        lines.insert(i, lines[i])
    elif kind == 6 and i:
        lines[i - 1 : i + 1] = [lines[i], lines[i - 1]]
    elif kind == 7 and i:
        lines[i - 1 : i + 1] = [lines[i - 1] + rng.choice([" ", "\t", ",", ";"]) + lines[i]]
    elif kind == 8:
        lines[i] = lines[i].swapcase()
    elif kind == 9:
        lines[i] = lines[i].replace(":", rng.choice(["", "::", "{ ", "\\", "/ "]))
    elif kind == 10:
        lines.insert(i, rng.choice(["// :TYPE nothing 5.0", "\t", "/ /", "//", "( ", "// " + "x" * 300, "]", "[ ", "%", "#"]))
    elif kind == 11:
        return "\n".join(lines)
    elif kind == 12:
        lines[i] += rng.choice([" // 7.5 more", "//", "  ", "!", " word", " 12", ".", "\x80"])
    return "\r\n".join(lines)


def changes(rng, text):
    for _ in range(rng.choice([0, 1, 1, 2, 3, 5])):
        text = change(rng, text)
    return text


class Cases:
    def __init__(c, only):
        c.image = D.Image()
        c.only = only
        c.stopped = 0

    def add(c, name, text, ok, ranges=(), lines=None):
        """`ranges` are memory of the original."""
        text = text.encode("latin1")
        seg = [(0xFFF0, struct.pack("<III", len(text), 0 if ok else 1, 0)), (TEXT, text)]
        if lines is not None:
            b = "\n".join(lines).encode("latin1")
            seg += [(0xFFE0, struct.pack("<I", len(b))), (REPORT, b)]
        c.stopped += not ok
        c.image.states.append((name, seg + list(ranges if ok else ())))


def databases(e, c, rng, count):
    """Every loader of 0x51dbe0 on changed files, with the databases before it as they are."""
    if c.only in (None, "CARS/CARSETUP"):  # the bodies as databases.bin has them: with the spoilers of all setups
        e.reset()
        for f, *_ in DATABASES[:8]:
            e.call(f, max_insn=2 * 10**9)
        final = e.r(e.start, e.heap - e.start)
    e.reset()
    e.u.mem_write(0x8F9574, bytes(45 * 0x24))
    e.wu32(0x594CB0, 1)
    tables = [D.LISTS, (0x8F9574, 45 * 0x24)]

    def case(name, path, text, loader, heap):
        """The state after a loader against the state before it."""
        e.save()
        before = {t: e.r(*t) for t in tables}
        ok = loader()
        ranges = []
        for a, n in tables:
            now = e.r(a, n)
            if a == 0x8F9574 and name == "SURFACE":
                ranges.append((a, now))
                continue
            ranges += [(a + o, now[o : o + 4]) for o in range(0, n, 4) if now[o : o + 4] != before[a, n][o : o + 4]]
        if name == "CARS/CARSETUP":
            now = e.r(e.start, heap - e.start)
            ranges += [(e.start + o, now[o : o + 64]) for o in range(0, len(now), 64) if now[o : o + 64] != final[o : o + 64]]
        ranges.append((heap, e.r(heap, e.heap - heap)))
        c.add(path, text, ok, ranges)
        e.restore()
        e.dirty = None
        e.heap = heap

    for f, name, tag, most in DATABASES:
        path = f"DATA/ASCII/{name}.DAT"
        text = shipped_read(path).decode("latin1")
        if c.only in (None, name):
            for i in range(count):
                changed.clear()
                t = changes(rng, part(rng, text, tag, most))
                changed[path] = t.encode("latin1")
                if name.startswith("TUNING"):
                    changed.update({f"DATA/ASCII/TUNING/{x}.DAT": b"" for x in TUNING})
                case(name, f"database {path} {i}", t, lambda f=f: limits(e, f), e.heap)
            print(name, len(c.image.states), "cases,", c.stopped, "stopped", flush=True)
        changed.clear()
        e.disk = D.DISK
        e.call(f, max_insn=2 * 10**9)
        e.disk = D.DISK

    # Files whose numbers go to places that are there already.
    e.call(0x4D1600)
    session, world = e.zero(8), e.zero(8)
    e.wu32(session + 4, D.SESSION)
    e.wu32(world + 4, D.SESSION + 0x200)
    e.u.mem_write(D.SESSION, bytes(0x400))
    e.hook(0x49C5A0, lambda e: 0)
    e.hook(0x4EC3A0, lambda e: None)
    e.u.mem_write(0x8F90F8, bytes(0xC0))
    e.u.mem_write(0x8D8C74, bytes(0xF4 * 11))
    places = [(0x8DB6E8, 0x60), (0x8F90F8, 0xC0), (0x8D8C74, 0xF4 * 11), (D.SESSION, 0x400)]
    for f, name, tag, most, eax in [
        (0x4D1790, "TIME/TIME", "TRACK", 4, 0),
        (0x51D050, "VOLUMES", "TYPE", 4, 0),
        (0x497B30, "VIBRATE/PC", "BEGIN_VIBRATION", 11, 0),
        (0x4EBF00, "GAMEDATA", None, 0, session),
        (0x4D2310, "WORLD", None, 0, world),
        (0x4D1600, "DIFFMULT/SECONDS", None, 0, 0),
        (0x4D1600, "DIFFMULT/SKILLS", None, 0, 0),
        (0x4D1600, "DIFFMULT/TIMEATTA", None, 0, 0),
    ]:
        if c.only not in (None, name):
            continue
        path = f"DATA/ASCII/{name}.DAT"
        text = shipped_read(path).decode("latin1")
        for i in range(count):
            changed.clear()
            t = changes(rng, part(rng, text, tag, most) if tag else text)
            changed[path] = t.encode("latin1")
            e.save()
            ok = limits(e, f, eax=eax)
            # The times go into the records of the tracks.
            tracks = []
            node = e.ru32(e.ru32(0x59522C) + 0x10)
            while node and name == "TIME/TIME":
                times = e.r(node + 0x20 + 0x9C, 0x60)
                tracks.append((node + 0x20 + 0x9C, times))
                node = e.ru32(node + 0x10)
            c.add(f"database {path} {i}", t, ok, [(a, e.r(a, n)) for a, n in places] + tracks)
            e.restore()
            e.dirty = None
            e.disk = D.DISK
        print(name, len(c.image.states), "cases,", c.stopped, "stopped", flush=True)
    changed.clear()


def effects(e, c, rng, count):
    """0x469b90 on .PSE files and 0x469380 on TRK_PART.TPE."""
    shipped = [f for f in sorted(SHIPPED) if f.endswith(".PSE")]
    for i in range(3 * count):
        table = i % 3 == 0
        path = "DATA/ASCII/TRK_PART.TPE" if table else rng.choice(shipped)
        text = shipped_read(path).decode("latin1")
        if table:  # the first two effects
            text = "END:EFFECT".join(text.split("END:EFFECT")[:2]) + "END:EFFECT\r\n"
        t = changes(rng, text)
        colours = re.findall(r"(?m)^\t*(?:START|END)_COLOUR:(.*?)(?://.*)?\r?$", t)
        if any(not re.match(r"\(\s*-?\d+,\s*-?\d+,\s*-?\d+,\s*-?\d+", x) for c in colours for x in c.split(":")):
            continue  # what the original makes of it was on its stack before
        changed.clear()
        changed[path] = t.encode("latin1")
        e.reset()
        number, records, size = (0x58FED0, 0x897190, 0xC0) if table else (0x590648, 0x899330, 0xF8)
        e.wu32(number, 0)
        e.u.mem_write(records, bytes(size * 6))
        ok = limits(e, 0x469380 if table else 0x469B90, eax=e.text(path.replace("/", "\\")))
        n = e.ru32(number)
        c.add(f"effects {path} {i}", t, ok, [(number, e.r(number, 4)), (records, e.r(records, size * max(n, 1)))])
    changed.clear()
    print("effects", len(c.image.states), "cases,", c.stopped, "stopped", flush=True)


class Stopping(D.Original):
    """Goes on when the original stops at a file."""

    ok = True
    most = 20_000_000

    def call(e, *a, **k):
        k["max_insn"] = e.most
        try:
            return super().call(*a, **k)
        except (D.Refused, AssertionError, RuntimeError):
            e.ok = False


class Report(D.Report):
    """Ends the probe before the track without a file of its own, which it adds."""

    made = []

    def __init__(r):
        super().__init__()
        Report.made.append(r)

    def begin(r, name):
        if name == "NO_SUCH_TRACK":
            raise StopIteration
        super().begin(name)

    def save(r, _):
        pass


def reports(c, rng, count):
    """The loaders whose results are lines."""
    shipped = [f for f in sorted(SHIPPED) if f.startswith("DATA/ASCII/")]

    def of(pattern):
        return [f for f in shipped if re.fullmatch(pattern, f)]

    kinds = [
        ("races", of(r"DATA/ASCII/GAMEPLAY/(?!RULES).*") + of(r"DATA/ASCII/(BONUS|GATE/MAIN)/\w+.DAT")),
        ("cameras", ["DATA/ASCII/CAMERAS/CAMERAS.DAT", "DATA/ASCII/CAMERAS/CA_VPORT.DAT"]),
        ("rewards", ["DATA/ASCII/REWARD/REWARD.DAT"]),
        ("configs", [f for f in sorted(SHIPPED) if re.fullmatch(r"3DDATA/TRACKS/CONFIGS/\w+.CFG", f)]),
        ("sounds", of(r"DATA/ASCII/SOUND/\w+/\w+/(STATIC|ANIMATED|REVERB).DAT")),
        ("lines", of(r"DATA/ASCII/TRACKS/\w+.DAT")),
    ]
    D.Report = Report
    for kind, files in kinds:
        if c.only not in (None, kind):
            continue
        for i in range(count):
            path = files[rng.randrange(len(files))]
            changed.clear()
            D.FILES.update(SHIPPED)
            text = shipped_read(path).decode("latin1")
            if kind == "cameras" and "CAMERAS.DAT" in path:
                text = part(rng, text, "CAMERA_SYSTEM_CAMERA", 4)
            if kind == "rewards":
                text = part(rng, text, "OBJECTIVE", 3)
            if kind == "lines":  # the first points only
                n = re.search(r"NUM_RACING_LINE_POINTS\s+(\d+)", text)
                a = text.index(":TRACK_TOOL_RACING_LINE_POINTS_START")
                b = text.index(":TRACK_TOOL_RACING_LINE_POINTS_END")
                rows = text[a:b].split("\r\n")
                text = text[: n.start(1)] + "3" + text[n.end(1) : a] + "\r\n".join([r for r in rows if r.strip()][:19]) + "\r\n" + text[b:]
            t = changes(rng, text)
            changed[path] = t.encode("latin1")
            keep = [path] + (["DATA/ASCII/CAMERAS/CAMERAS.DAT", "DATA/ASCII/CAMERAS/CA_VPORT.DAT"] if kind == "cameras" else [])
            D.FILES.clear()
            D.FILES.update({f: SHIPPED[f] for f in keep})
            Report.made.clear()
            e = Stopping()
            try:
                D.PARTS[kind](e)
            except StopIteration:
                pass
            except (RuntimeError, OverflowError, UcError) as x:
                if e.ok:  # the probe looks for something that the file no longer has
                    print("left out:", kind, path, i, x)
                    continue
            want = {"cameras": path[len("DATA/ASCII/CAMERAS/") : -4]}.get(kind)
            found = [f for f in Report.made[0].files if want in (None, f[0])]
            lines = found[0][1] if found else []
            c.add(f"{kind} {path} {i}", t, e.ok and lines != ["refused"], lines=lines)
        print(kind, len(c.image.states), "cases,", c.stopped, "stopped", flush=True)
    changed.clear()
    D.FILES.update(SHIPPED)


def scanner(c, rng, count):
    """0x42cfc0..0x42dab0 themselves on random text."""
    e = Stopping()
    e.most = 200_000
    names = {}
    for k in range(1, 363):  # 0 and 1 of the second list are UNUSED and INVALID
        names[k] = e.string(e.ru32(0x59265C + 4 * k))
    for k in range(2, 18):
        names[-k & 0xFFFFFFFF] = e.string(e.ru32(0x58F3E0 + 4 * k))
    pieces = [":TYPE", ":CAR", "MASS", "Track_9", "word", "\"a b\"", "\"", "//", "/", "\\", "!x", "END", "value", "[", "]", "=", "}", "{", ".", ",", ";", ":", "(", ")", "\t", "\r\n", "\r\n\r\n", "\n", "\n\n", "\r", "-", "+", "\x80", "\xe9t"]
    for i in range(count):
        text = "".join(rng.choice([number(rng), rng.choice(pieces), rng.choice(pieces), " "]) for _ in range(rng.randint(4, 40))) + " end \r\n"
        ops = "".join(rng.choice("ttttpiiffwWs") for _ in range(12))
        e.reset()
        e.ok = True
        file = open_scan(e, text.encode("latin1"))
        lines = []
        for op in ops:
            lines.append(one(e, file, op, names))
            if not e.ok:
                lines[-1] = "stop"
                break
        c.add(f"scanner {ops} {i}", text, True, lines=lines)


def open_scan(e, text):
    """The scanner's own record: kind of file, open file (text, position, length)."""
    e.u.mem_write(e.disk + 16, text + bytes(16))
    e.wu32(e.disk, e.disk + 16, e.disk + 16, len(text), 0)
    f = e.zero(64)
    e.wu32(f, 0, e.disk)
    return f


def one(e, f, op, names):
    buffer = e.zero(256)
    if op in "tp":
        r = e.call({"t": 0x42D0A0, "p": 0x42D350}[op], eax=f, edx=2)
        v = "" if r is None else names.get(r.eax) or str(D.signed(r.eax))
    elif op == "i":
        r = e.call(0x42D380, eax=f)
        v = "" if r is None else str(D.signed(r.eax))
    elif op == "f":
        r = e.call(0x42D430, eax=f)
        negative = e.u.reg_read(D.UC_X86_REG_FP0 + (e.reg("fpsw") >> 11 & 7))[1] >> 15  # `call` loses the sign of a zero
        v = "" if r is None else f"{struct.unpack('<I', struct.pack('<f', abs(r.st0)))[0] | negative << 31:08x}"
    else:
        size = {"w": 64, "W": 4, "s": 32}[op]
        e.call(0x42D650 if op == "s" else 0x42D7B0, eax=f, edx=buffer, ebx=size)
        v = e.string(buffer).replace("\n", "~")
    position = e.ru32(f + 4)
    return f"{op} {v} @{e.ru32(position + 4) - e.ru32(position)}"


def main():
    seed = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 8
    c = Cases(sys.argv[3] if len(sys.argv) > 3 else None)
    if c.only is None or c.only.upper() == c.only:
        databases(D.Original(), c, random.Random(seed), count)
    if c.only in (None, "effects"):
        effects(D.Original(), c, random.Random(seed + 3), count)
    reports(c, random.Random(seed + 1), count)
    if c.only in (None, "scanner"):
        scanner(c, random.Random(seed + 2), 25 * count)
    D.OUT = os.environ.get("OUT", D.OUT)
    c.image.save("changed.bin")


if __name__ == "__main__":
    main()
