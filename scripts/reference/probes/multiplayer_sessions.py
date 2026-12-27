#!/usr/bin/env python3
"""Test data of rust/crates/fr3-net/tests/sessions.rs: whole sessions of up to seven computers, each one the original's own network code (0x4301c0..0x434660 and
0x491a70..0x493bb0) in an emulator of its own, with a network in between that loses, delays and repeats datagrams.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY multiplayer_sessions.py SNAPSHOT OUT.txt [SCENARIO...]      SCENARIO random:SEED does things by lot
SNAPSHOT: any race (its world is not used: the scenarios end where a race is loaded, or its cars are not touched). OUT holds, for every computer and every pass of its main
loop, what it was told to do, what came in, and what it then sent, to the byte, with the state of the session after it. Lines:
  garage CAR CLASS LIVERY OWNED ..  /  track ID CLASSES    the database as the network code asks it
  = SCENARIO
  computer N ADDRESS SEED NAME
  @ N DT            a pass of computer N
  do ACTION ARGS    before the network layer
  in PORT FROM HEX  a datagram that it reads in this pass (PORT 0: the socket of a client)
  out TO HEX        what it sent, in order
  say COMMAND       CloseMenu, LoadRace, LeaveRace
  is STATE HOST CLIENT PLACES ATTRIBUTES | member id,host,status,place,car,livery,name ..      state after the pass, only when it is another one than before;
                    at the end  # id,place,time ..   the table of the race"""

import os
import random
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn import UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EIP

DT = 1 / 60


class Computer:
    def __init__(s, snapshot, number, name, seed):
        s.n, s.ip = number, f"10.0.0.{number + 1}"
        s.e = e = Emu(snapshot)
        s.sockets, s.waiting, s.sent, s.said = {}, [], [], []
        s.free = 100
        s.port0 = 40000 + 100 * number
        s.busy = 0
        s.dead = False
        s.last = None
        s.lines = [f"computer {number} {s.ip} {seed} {name}"]
        e.wu32(0x58F6A4, s.number(s.ip))
        e.wu32(0x7512F0, s.number("10.0.0.255"))
        e.wu32(0x59261C, seed)
        e.w(0x5B36B0, name.encode() + b"\0" * (32 - len(name)))
        for a, fn, words in (
            (0x5412BA, s.socket, 3),
            (0x5412B4, lambda e: 0, 3),
            (0x5412C6, s.bind, 3),
            (0x5412AE, s.connect, 3),
            (0x54129C, s.recvfrom, 6),
            (0x541296, s.recv, 4),
            (0x541290, s.sendto, 6),
            (0x54128A, s.send, 4),
            (0x5412C0, lambda e: 10035, 0),
            (0x541302, lambda e: s.number(s.text(s.arg(0))), 1),
            (0x5412D2, lambda e: 0, 2),
            (0x5412CC, s.close, 1),
            (0x541440, lambda e: 0, 0),
        ):
            e.hook(a, fn, 4 * words)
        e.hook(
            0x40B6E0, s.allocate
        )  # the library's own pops segments, which the emulator cannot
        e.hook(0x40B7A0, lambda e: None)
        e.hook(0x4B3430, lambda e: s.busy)
        e.hook(0x4BE080, lambda e: None)
        e.hook(0x4A6040, lambda e: s.said.append("CloseMenu"))
        e.hook(0x49F550, lambda e: s.said.append("LoadRace"))
        e.hook(0x49F570, lambda e: s.said.append("LeaveRace"))
        e.hook(0x401AE0, lambda e: None)  # sprintf: only names that nobody reads
        e.hook(0x492BA0, lambda e: None)  # puts the cars into the race record
        # One mistake of the original is taken out: when the host gives up a computer that was never let in, it tells all members that number 0 has left. That is
        # the host himself; after that everybody's program crashes sooner or later. A computer that leaves before it was let in says the same of itself.
        s.stubs = e.alloc(16)
        e.w(s.stubs, b"\xc3\x90\x90\x90\xc2\x04\x00")
        e.u.hook_add(UC_HOOK_CODE, s.not_told, None, 0x431C80, 0x431C80)
        e.u.hook_add(UC_HOOK_CODE, s.not_heard, None, 0x431B50, 0x431B50)
        e.u.hook_add(UC_HOOK_CODE, s.not_reported, None, 0x431260, 0x431260)
        e.hook(0x492520, lambda e: e.wf32(0x8D0C50, 0.0))  # the report of the own car
        e.hook(0x4EE650, lambda e: None)  # END_RACE
        e.wu32(0x8D0C54, 0x4F6D60, 0, 0x4F6E80, 0x4F6E10, 0x4F6EA0)  # 0x4f6900
        e.hook(0x492930, lambda e: None)  # the cars of the others
        e.hook(0x40A640, lambda e: s.fatal())

    def not_told(s, u, a, n, _):
        e = s.e
        if e.ru32(e.reg("eax") + 0x104) == 0:
            u.reg_write(UC_X86_REG_EIP, s.stubs)

    def not_heard(s, u, a, n, _):
        e = s.e
        if e.r(e.reg("edx"), 1) == b"\0":
            u.reg_write(UC_X86_REG_EIP, s.stubs)

    def not_reported(s, u, a, n, _):
        e = s.e
        if e.reg("ebx") == 0x14 and e.ru32(e.reg("ecx")) == 0:
            u.reg_write(UC_X86_REG_EIP, s.stubs + 4)

    def allocate(s, e):
        n = e.reg("edx")
        a = e.alloc(n)
        e.w(a, b"\xdd" * n)
        return a

    def fatal(s):
        raise SystemExit("assertion of the original in computer %d" % s.n)

    @staticmethod
    def number(ip):
        try:
            return struct.unpack("<I", bytes(int(x) for x in ip.split(".")))[0]
        except ValueError:
            return 0xFFFFFFFF

    def text(s, a):
        return s.e.r(a, 64).split(b"\0")[0].decode()

    def arg(s, i):
        return s.e.ru32(s.e.reg("esp") + 4 + 4 * i)

    def address(s, a):
        _, port = struct.unpack(">HH", s.e.r(a, 4))
        return ".".join(map(str, s.e.r(a + 4, 4))), port

    def socket(s, e):
        s.free += 1
        s.sockets[s.free] = [0, None]
        return s.free

    def bind(s, e):
        s.sockets[s.arg(0)][0] = s.address(s.arg(1))[1]
        return 0

    def connect(s, e):
        k = s.sockets[s.arg(0)]
        k[1] = s.address(s.arg(1))
        k[0] = s.port(k)
        return 0

    def port(s, k):
        if not k[0]:
            s.port0 += 1
            k[0] = s.port0
        return k[0]

    def close(s, e):
        s.sockets.pop(s.arg(0), None)
        return 0

    def take(s, k, size):
        for i, (port, _, data) in enumerate(s.waiting):
            if port == k[0] and k[0]:
                assert len(data) <= size
                got = s.waiting.pop(i)
                _, (ip, p), data = got
                s.lines.append(f"in {0 if k[1] else port} {ip}:{p} {data.hex()}")
                return got
        return None

    def recvfrom(s, e):
        got = s.take(s.sockets.get(s.arg(0), [0]), s.arg(2))
        if not got:
            return -1
        _, (ip, port), data = got
        e.w(s.arg(1), data)
        e.w(
            s.arg(4),
            struct.pack("<H", 2)
            + struct.pack(">H", port)
            + bytes(int(x) for x in ip.split("."))
            + bytes(8),
        )
        return len(data)

    def recv(s, e):
        got = s.take(s.sockets.get(s.arg(0), [0]), s.arg(2))
        if not got:
            return -1
        e.w(s.arg(1), got[2])
        return len(got[2])

    def sendto(s, e):
        k = s.sockets.get(s.arg(0))
        n = s.arg(2)
        if k is None:
            return -1
        s.sent.append(((s.ip, s.port(k)), s.address(s.arg(4)), e.r(s.arg(1), n)))
        return n

    def send(s, e):
        k = s.sockets.get(s.arg(0))
        n = s.arg(2)
        if k is None:
            return -1
        s.sent.append(((s.ip, k[0]), k[1], e.r(s.arg(1), n)))
        return n

    # --- what the screens do ---

    def do(s, what, *a):
        c, u = s.e.call, s.e.ru32
        if what == "host":  # 0x4b9ae0
            track, klass, collisions, laps, places = a
            t = c(0x431DE0).eax
            c(0x431EB0, eax=t, edx=places)
            c(0x431ED0, eax=t, edx=0)
            for i, v in enumerate((track, klass, -1, collisions, laps, 0, 0, 0, 0, 0)):
                c(0x431E90, eax=t, edx=i, ebx=v & 0xFFFFFFFF)
            w = s.e.alloc(64)
            s.e.w(w, s.text(0x5B36B0).encode("utf-16le").ljust(64, b"\0"))
            c(0x431F20, eax=t, edx=w)
            c(0x4929A0, eax=t)
            c(0x493150)
            assert c(0x430930, eax=t).eax
            c(0x491AF0)
        elif what == "join":  # 0x49b790 for module 0x25
            t = c(0x431DE0).eax
            s.e.wu32(t + 0x64, 2, 0, 0, 0, 1)
            s.e.w(t + 0x7C, a[0].encode() + b"\0")
            c(0x4929A0, eax=t)
            c(0x493120)
            c(0x491AF0)
        elif what == "search":
            t = c(0x433EC0).eax
            c(0x4929C0, eax=t)
            c(0x433FE0, eax=t)
        elif what == "enter":  # the session that is first in the list
            t = c(0x4340F0, eax=u(0x591344)).eax
            c(0x4929A0, eax=t)
            c(0x493120)
            c(0x491AF0)
        elif what == "leave":  # the question of the lobby
            c(0x430A20, eax=1)
        elif what == "status":
            if a[0] == 2:  # 0x4f6900
                s.e.w(0x8E1760, bytes(0x34))
                s.e.wu32(0x8E1768, 0xFFFFFFFF)
            c(0x4934A0, eax=a[0])
        elif what == "ready":
            c(0x4934A0, eax=3)
        elif what == "car":
            c(0x4936B0, eax=a[0], edx=a[1])
        elif what == "settings":
            track, klass, collisions, laps = a
            t = u(0x59133C)
            other = (u(t + 0x24), u(t + 0x28)) != (track, klass)
            for i, v in enumerate((track, klass, 0, collisions, laps)):
                c(0x431E90, eax=t, edx=i, ebx=v)
            c(0x492B10)
            if other:
                c(0x492E30)
                m = u(0x591364)
                c(0x492CE0, eax=u(m + 0x18), edx=u(m + 0x1C), ebx=m)
        elif what == "busy":
            s.busy = a[0]
        elif what == "lap":  # 0x4f6af0 of a client
            w = s.e.alloc(16)
            s.e.w(w, struct.pack("<iffi", *a))
            m = u(u(0x591364) + 0xC)
            c(0x4924A0, eax=0, edx=13, ebx=u(m + 0x104), ecx=w, stack=[16])
        elif what == "pause":
            c(0x492FE0)
        elif what == "back":  # the race is taken down (0x49f8f0), then the lobby
            c(0x4934A0, eax=5)
            c(0x491A90)
            c(0x492B10)
        else:
            raise ValueError(what)
        s.lines.append(" ".join(["do", what, *map(str, a)]))

    def step(s, dt):
        e = s.e
        e.wf32(0x5879F4, dt)
        e.call(0x4302A0, stack=[e.f(dt)])
        e.call(0x491B40)
        s.waiting = []
        for _frm, to, data in s.sent:
            # what a question holds before its number comes from the stack of the function
            if data[0x14] in (8,) and to[1] == 4097:
                data = bytes(16) + data[16:]
            s.lines.append(f"out {to[0]}:{to[1]} {data.hex()}")
        s.lines += [f"say {x}" for x in s.said]
        s.said = []
        now = s.state()
        if now != s.last:
            s.lines.append(now)
            s.last = now
        out, s.sent = s.sent, []
        return out

    def state(s):
        e, u = s.e, s.e.ru32
        t = u(0x59133C)
        if not t:
            return "is none"
        words = struct.unpack("<14i", e.r(t + 0x24, 40) + e.r(t + 0x54, 16))
        members = []
        m = u(0x591368)
        while m:
            k = u(m + 0xC)
            p = u(k + 0x2BC)
            name = ""
            if p:
                name = e.r(u(p + 0xC) + 4, 32).decode("utf-16le").split("\0")[0]
            v = [u(k + 0x104), u(m), *struct.unpack("<4i", e.r(m + 0x10, 16))]
            members.append(",".join(map(str, v)) + "," + name.replace(" ", "_"))
            m = u(m + 0x54)
        table = [
            struct.unpack("<iii", e.r(0x8E1660 + 0x30 * i, 12))
            + (u(0x8E166C + 0x30 * i),)
            for i in range(u(0x5924E8))
        ]
        return " ".join(
            [
                "is",
                str(u(0x58F68C)),
                str(u(0x591354)),
                str(u(0x591350)),
                ",".join(map(str, words[10:])),
                ",".join(map(str, words[:10])),
                "|",
                *members,
                "#",
                *(f"{i},{place},{time:08x}" for i, _, place, time in table),
            ]
        )


class World:
    """The computers and the wires between them."""

    def __init__(s, snapshot, names, seed, loss=0.0, delay=(0, 0), twice=0.0):
        s.rnd = random.Random(seed)
        s.c = [
            Computer(snapshot, i, n, s.rnd.randrange(1 << 32))
            for i, n in enumerate(names)
        ]
        s.loss, s.delay, s.twice = loss, delay, twice
        s.way = []  # (pass, number, to, from, data)
        s.now = 0
        s.count = 0
        s.log = []
        s.order = []

    def do(s, n, *a):
        c = s.c[n]
        try:
            if not c.dead:
                c.do(*a)
        except RuntimeError as x:
            s.crash(c, x)

    def crash(s, c, x):
        """The original crashes: this pass and all later ones are left out."""
        print(f"   computer {c.n} crashes in pass {s.now}: {x}")
        del c.lines[s.mark(c) :]
        c.dead = True

    def run(s, passes, dt=DT, stop=None):
        for _ in range(passes):
            if stop and stop():
                return
            for c in s.c:
                if c.dead:
                    continue
                here = sorted(w for w in s.way if w[0] <= s.now and w[2][0] == c.ip)
                s.way = [w for w in s.way if w not in here]
                c.waiting = [(w[2][1], w[3], w[4]) for w in here]
                step = dt(s.rnd) if callable(dt) else dt
                step = struct.unpack("<f", struct.pack("<f", step))[0]
                c.lines.insert(s.mark(c), f"@ {step:.9g}")
                try:
                    out = c.step(step)
                except RuntimeError as x:
                    s.crash(c, x)
                    continue
                for frm, to, data in out:
                    ips = (
                        [d.ip for d in s.c if d is not c]
                        if to[0].endswith(".255")
                        else [to[0]]
                    )
                    for ip in ips:
                        for _ in range(1 + (s.rnd.random() < s.twice)):
                            if s.rnd.random() >= s.loss:
                                s.count += 1
                                at = s.now + 1 + s.rnd.randint(*s.delay)
                                s.way.append((at, s.count, (ip, to[1]), frm, data))
                c.mark = len(c.lines)
            s.now += 1

    @staticmethod
    def mark(c):
        return getattr(c, "mark", 1)

    def text(s, name):
        # what was done after the last pass belongs to none
        return [f"= {name}"] + [x for c in s.c for x in c.lines[: s.mark(c)]]


def member(c, n):
    """Line of the member with this number in the last state of a computer."""
    return next(
        (
            m.split(",")
            for m in (c.last or "").split("|")[-1].split("#")[0].split()
            if m.split(",")[0] == str(n)
        ),
        None,
    )


def scenarios(snap):
    def lobby(w, settings=(24, 3, 1, 3, 6), others=None):
        w.do(0, "host", *settings)
        w.run(5)
        for i in others or range(1, len(w.c)):
            w.do(i, "join", "10.0.0.1")
            w.run(12)
        w.run(60)

    def start(w):
        for i in range(1, len(w.c)):
            w.do(i, "ready")
            w.run(7)
        w.do(0, "ready")
        w.run(30)

    def two():
        """Two computers: lobby, another car, other settings, ready, taken back, start."""
        w = World(snap, ["Ann", "A name with fift"[:15]], 1)
        lobby(w)
        w.do(1, "status", 1)
        w.run(20)
        w.do(1, "car", 40, 2)
        w.do(1, "status", 5)
        w.run(20)
        w.do(1, "ready")
        w.run(20)
        w.do(0, "status", 4)
        w.run(20)
        w.do(0, "settings", 24, 1, 0, 5)
        w.do(0, "status", 5)
        w.run(40)
        start(w)
        w.do(0, "status", 2)
        w.do(1, "status", 2)
        w.run(30)
        w.do(1, "lap", 0, 71.5, 72.25, 0)
        w.run(10)
        w.do(1, "pause")
        w.run(10)
        w.do(1, "lap", 2, 70.25, 213.5, 1)
        w.run(30)
        w.do(1, "back")
        w.run(30)
        w.do(0, "back")
        w.run(60)
        start(w)
        return w

    def six():
        """Six computers and a seventh who finds no place; two leave, one comes back; start."""
        w = World(snap, ["Host", "B", "C", "D", "E", "F", "G"], 2)
        lobby(w, (30, 4, 1, 2, 6))
        w.do(3, "leave")
        w.run(70)
        w.do(6, "join", "10.0.0.1")
        w.run(60)
        w.do(1, "leave")
        w.run(80)
        w.do(3, "join", "10.0.0.1")
        w.run(60)
        w.c[1].dead = True
        for i in (2, 3, 4, 5, 6):
            w.do(i, "ready")
            w.run(3)
        w.do(0, "ready")
        w.run(40)
        for i in (0, 2, 3, 4, 5, 6):
            w.do(i, "status", 2)
        w.run(20)
        for i, t in ((4, 200.0), (2, 201.5), (6, 199.0), (3, 230.0)):
            w.do(i, "lap", 1, 90.0, t, 1)
            w.run(6)
            w.do(i, "back")
            w.run(6)
        w.do(0, "back")
        w.run(20)
        w.do(5, "lap", 1, 91.0, 240.0, 1)
        w.run(20)
        w.do(0, "leave")
        w.run(90)
        return w

    def bad_wires():
        """Three computers over wires that lose a fifth, delay and repeat."""
        w = World(snap, ["Host", "Lossy", "Slow"], 3, 0.2, (0, 9), 0.1)
        w.do(0, "host", 24, 3, 1, 3, 6)
        w.run(5)
        w.do(1, "join", "10.0.0.1")
        w.do(2, "join", "10.0.0.1")
        w.run(200)
        for _ in range(30):
            i = w.rnd.randrange(3)
            if member(w.c[i], i if i == 0 else 1) is None:
                w.run(20)
                continue
            w.do(i, "status", w.rnd.choice([1, 4, 5]))
            w.run(w.rnd.randrange(1, 30))
        # more in one pass than fits into a datagram, and more than 32 under way
        for k in range(90):
            w.do(1, "lap", k, 1.5 * k, 2.5 * k, 0)
        w.run(100)
        for k in range(120):
            w.do(1, "lap", k, 1.5 * k, 2.5 * k, 0)
            w.run(1)
        w.run(200)
        for i in (1, 2, 0):
            w.do(i, "ready")
            w.run(60)
        w.run(200)
        return w

    def silence():
        """A client that dies, then the host: twenty seconds each."""
        w = World(snap, ["Host", "Stays", "Dies"], 4)
        lobby(w)
        w.c[2].dead = True
        w.run(220, 0.1)
        w.c[0].dead = True
        w.run(220, 0.1)
        return w

    def nobody():
        """Nobody answers at the address; a host that closes with a client in the race; a start while a menu page opens."""
        w = World(snap, ["Host", "Client", "Alone"], 5)
        w.do(2, "join", "10.0.0.77")
        lobby(w, others=[1])
        w.do(1, "busy", 1)
        w.do(1, "ready")
        w.run(5)
        w.do(0, "ready")
        w.run(20)
        w.do(0, "back")
        w.do(1, "busy", 0)
        w.run(20)
        w.do(0, "busy", 1)
        w.do(1, "ready")
        w.run(5)
        w.do(0, "ready")
        w.run(20)
        w.do(0, "busy", 0)
        w.run(5)
        w.do(0, "ready")
        w.run(20)
        w.do(0, "status", 2)
        w.do(1, "status", 2)
        w.run(20)
        w.do(0, "leave")
        w.run(170, 0.1)
        w.run(60, 0.1)
        return w

    def search():
        """LAN SEARCH: two hosts answer, the first in the list is entered."""
        w = World(snap, ["One", "Two", "Seeker"], 6)
        w.do(0, "host", 24, 3, 1, 3, 6)
        w.do(1, "host", 30, 4, 0, 9, 2)
        w.run(10)
        w.do(2, "search")
        w.run(70)
        w.do(2, "enter")
        w.run(90)
        w.do(2, "leave")
        w.run(70)
        return w

    def clocks():
        """Passes of very different length, small losses."""
        w = World(snap, ["Host", "B", "C", "D"], 7, 0.05, (0, 3))
        w.do(0, "host", 27, 5, 1, 4, 6)
        w.run(5)
        for i in (1, 2, 3):
            w.do(i, "join", "10.0.0.1")

        def dt(r):
            return r.choice([0.004, 0.0166, 0.03, 0.1, 0.25, 1.1])

        w.run(150, dt)
        for i in (1, 2, 3, 0):
            if w.c[i].last != "is none":
                w.do(i, "ready")
            w.run(20, dt)
        w.run(100, dt)
        return w

    return dict(
        two=two,
        six=six,
        bad_wires=bad_wires,
        silence=silence,
        nobody=nobody,
        search=search,
        clocks=clocks,
    )


def by_lot(snap, seed):
    """Two to eight computers that do whatever a player can do at that moment, over wires of any quality."""
    r = random.Random(seed)
    names = ["Host"] + [f"Guest_{i}" for i in range(1, r.randint(2, 8))]
    w = World(
        snap,
        names,
        seed,
        r.choice([0, 0, 0.02, 0.1, 0.3]),
        r.choice([(0, 0), (0, 2), (0, 12), (5, 30)]),
        r.choice([0, 0, 0.05, 0.3]),
    )
    pace = r.choice([DT, 0.03, lambda r: r.choice([0.004, 0.0166, 0.05, 0.4])])
    laps = [0] * len(names)
    for _ in range(r.randint(60, 160)):
        i = r.randrange(len(names))
        c = w.c[i]
        if c.dead:
            continue
        last = c.last or "is none"
        if last == "is none":
            if i == 0:
                w.do(
                    0,
                    "host",
                    r.choice([24, 27, 30]),
                    r.randint(1, 5),
                    r.randint(0, 1),
                    r.randint(1, 9),
                    r.randint(2, 6),
                )
            else:
                w.do(i, "join", "10.0.0.1")
            w.run(1, pace)
        else:
            net, server, client = last.split()[1:4]
            own = c.e.ru32(0x591364)
            now = c.e.ru32(own + 0x10) if own else 0
            x = r.random()
            if net not in ("1", "5"):
                pass
            elif x < 0.03:
                w.do(i, "leave")
            elif x < 0.035:
                c.dead = True
            elif not own:
                pass
            elif now == 2:
                if x < 0.2:
                    w.do(i, "back")
                elif x < 0.3:
                    w.do(i, "pause")
                elif i:
                    for _ in range(r.choice([1, 1, 1, 2, 40, 150])):
                        laps[i] += 1
                        w.do(
                            i,
                            "lap",
                            laps[i],
                            70.5,
                            80.25 * laps[i],
                            int(r.random() < 0.3),
                        )
            elif (server, client)[i > 0] in "35" and i == 0 or client == "5":
                w.do(i, "status", 2)
            elif x < 0.4:
                w.do(i, "ready")
            elif x < 0.5 and i == 0:
                w.do(
                    0,
                    "settings",
                    r.choice([24, 27, 30]),
                    r.randint(1, 5),
                    r.randint(0, 1),
                    r.randint(1, 9),
                )
            elif x < 0.6:
                w.do(i, "car", r.randint(1, 120), r.randint(0, 3))
            elif x < 0.65:
                w.do(i, "busy", 1 - c.busy)
            else:
                w.do(i, "status", r.choice([1, 4, 5]))
        w.run(r.choice([0, 1, 2, 5, 10, 40]), pace)
    w.run(100, pace)
    return w


def database(snapshot):
    c = Computer(snapshot, 0, "x", 1)
    e, u = c.e, c.e.ru32
    out = []
    a = u(e.call(0x51F690).eax + 0x10)
    while a:
        number = e.r(a + 0x20, 1)[0]
        owned = e.call(0x4988F0, eax=1, edx=number).eax
        out.append(f"garage {number} {u(a + 0x174)} {u(a + 0x80)} {int(owned != 0)}")
        a = u(a + 0x10)
    a = u(e.call(0x523650).eax + 0x10)
    while a:
        allowed = [
            k
            for k in range(1, 8)
            if e.call(0x490B50, eax=k, edx=u(a + 0x6C)).eax & 0xFF
        ]
        out.append(f"track {e.r(a + 0x20, 1)[0]} {','.join(map(str, allowed))}")
        a = u(a + 0x10)
    return out


def main():
    snapshot, path = sys.argv[1:3]
    all_of_them = scenarios(snapshot)
    out = database(snapshot)
    for name in sys.argv[3:] or all_of_them:
        if name.startswith("random:"):
            w = by_lot(snapshot, int(name[7:]))
        else:
            w = all_of_them[name]()
        out += w.text(name)
        print(name, w.now, "passes", w.count, "datagrams", flush=True)
        for c in w.c:
            print("  ", c.last)
    open(path, "w").write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
