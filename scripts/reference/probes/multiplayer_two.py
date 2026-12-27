#!/usr/bin/env python3
"""Two copies of the running original in one network race on this machine: join through the INTERNET screen, lobby, START MATCH, race, pause, finish, leave; every datagram is recorded and decoded.
usage (root, for the packet recorder): multiplayer_two.py HOST_INSTANCE CLIENT_INSTANCE OUTDIR [lan]      takes two of the machine's three slots, about 6 minutes
Both copies have the same address; only the host binds ports (2300, 4097), so INTERNET works on one machine.
lan: LAN SEARCH with the client's listening port and the host's answer port moved from 0x1001 to 0x1002 in memory (one machine cannot bind 0x1001 twice: the exe
stops with "Unable to start a network session search") and the broadcast address set to the host's; list, join, leave, collisions off, END RACE, host closes."""

import sys
import os
import time
import socket
import struct
import threading

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from navigate import Game
import multiplayer_split as S
from multiplayer_menus import dump

H = os.path.dirname(os.path.abspath(__file__))

LOG = []
T0 = time.time()


def record():
    s = socket.socket(socket.AF_PACKET, socket.SOCK_RAW, socket.htons(0x800))
    s.bind(("lo", 0))
    while True:
        d, a = s.recvfrom(65535)
        if a[2] == 4:
            continue  # the outgoing copy of a loopback packet
        i = d[14:]
        n = (i[0] & 15) * 4
        if i[9] != 17:
            continue
        sp, dp, ln = struct.unpack(">3H", i[n : n + 6])
        if {2300, 4097, 4098} & {sp, dp}:
            LOG.append((time.time() - T0, sp, dp, i[n + 8 : n + ln]))


def decode(p):
    """-> (system?, slot, type, sequence, part, parts, payload, [game messages])"""
    r = struct.unpack_from("<4I", p)
    w, ln, ty, sq, pa, pn = struct.unpack_from("<HHBBBB", p, 16)
    b = p[24:]
    m = []
    if not w & 1 and pn == 1:
        o = 0
        while o + 8 <= len(b):
            t, k, who, n = struct.unpack_from("<fBBH", b, o)
            m.append((round(t, 3), k, who, b[o + 8 : o + 8 + n]))
            o += 8 + n
    return dict(
        ack=r,
        system=w & 1,
        slot=w >> 1,
        len=ln,
        type=ty,
        seq=sq,
        part=(pa, pn),
        data=b,
        msgs=m,
    )


def member(g):
    """the application's member list 0x591368: id, status, place, car, livery, finished"""
    n = g._u(0x591368)
    o = []
    while n:
        o.append(
            dict(
                id=g._u(g._u(n + 0xC) + 0x104),
                local=g._u(n),
                got=g._u(n + 8),
                status=g._u(n + 0x10),
                place=g._u(n + 0x14),
                car=g._u(n + 0x18),
                livery=g._u(n + 0x1C),
                fin=g._u(n + 0x20),
            )
        )
        n = g._u(n + 0x54)
    return o


def show(tag, *gs):
    for q, g in zip("hc", gs, strict=False):
        s = g._u(0x59133C)
        print(
            f"{time.time() - T0:7.2f} {tag} {q}",
            g.where(),
            "type",
            g._u(0x591358),
            "srv",
            g._u(0x591354),
            "cli",
            g._u(0x591350),
            "net",
            g._u(0x58F68C),
            "attr",
            struct.unpack("<10i", g.rd(s + 0x24, 40)) if s else None,
            "slots",
            struct.unpack("<4i", g.rd(s + 0x54, 16)) if s else None,
            "members",
            member(g),
            flush=True,
        )


def cars(tag, *gs):
    for q, g in zip("hc", gs, strict=False):
        for c in g.cars():
            s = g.state(c)
            print(
                f"{time.time() - T0:7.2f} {tag} {q}",
                "control",
                s["control"],
                "u %.5f" % s["progress"],
                "pos",
                [round(x, 2) for x in s["pos"]],
                "rpm %.0f" % s["rpm"],
                "gear",
                s["gear"],
                "finish",
                s["finish"],
                "place",
                s["place"],
                "opacity %.3f" % g._f(c[2] + 0x24C),
                "solid",
                g.rd(c[1] + 2, 1)[0],
                flush=True,
            )


def shots(out, n, h, c):
    h.shot(f"{out}/{n}_h.png")
    c.shot(f"{out}/{n}_c.png")


def lan(a, b, out):
    os.makedirs(out, exist_ok=True)
    threading.Thread(target=record, daemon=True).start()

    def focus(g):
        return [x["id"] for x in S.MM.T.tree(g.rd) if x["focus"]]

    def go(g, key, f, n=8):
        for _ in range(n):
            if focus(g) == [f]:
                return
            g.key(key, gap=0.6)
        print("focus", focus(g), "wanted", f)

    def search():
        go(c, "Up", "BUTTON2")
        c.key("Return", gap=0.4)
        c.shot(out + "/searching.png")
        time.sleep(4)
        print("search", c.where())
        dump(c, out, "list")

    def lobby():
        c.key("Return")
        c.wait(lambda: c.module == 0x20 and c.ui == 4, 40, "client lobby")
        time.sleep(1.5)

    def state(t):
        show(t, h, c)
        shots(out, t.replace(" ", "_"), h, c)

    with Game(a, index=0) as h, Game(b, index=0) as c:
        try:
            for g in (h, c):
                [g.setting(0x8C + 4 * i, 1) for i in range(1, 5)]
                g.screen("NET_MENU", settle=1.5, flow=6)
            h.key("Return")
            h.wait(lambda: h.module == 0x1E and h.ui == 4, 20, "create")
            time.sleep(1)
            h.key("Return")
            h.wait(lambda: h.module == 0x20 and h.ui == 4, 30, "lobby")
            time.sleep(1)
            h.w32(
                h._u(0x59133C) + 0x24 + 12, 0
            )  # attribute 3: collisions off (no visible row in the menus)
            c.patch(0x433743, bytes.fromhex("b802100000"), bytes.fromhex("b801100000"))
            h.patch(0x433C68, bytes.fromhex("b802100000"), bytes.fromhex("b801100000"))
            c.w32(0x7512F0, h._u(0x58F6A4))
            search()
            lobby()
            state("joined by LAN")
            c.key("Escape", gap=1.2)
            c.shot(out + "/leave_question.png")
            print(focus(c))
            c.key("Left", gap=0.4)
            c.key("Return", gap=0.3)
            c.shot(out + "/leaving.png")
            time.sleep(3)
            state("client left lobby")
            c.screen("NET_MENU", settle=1.5, flow=6)
            search()
            lobby()
            state("joined again")
            c.key("Return", gap=1)
            go(h, "Down", "START_MATCH_BUTTON")
            h.key("Return")
            for g in (h, c):
                g.wait(lambda g=g: g.race_state == 6 and g.stage == 0xF, 90, "loaded")
            time.sleep(1)
            h.key("Return")
            c.key("Return")
            for g in (h, c):
                g.wait(lambda g=g: g.race_state == 3, 60, "go")
            time.sleep(1)
            me = next(x for x in c.cars() if c._u(x[2] + 0x11C) == 5)
            hm = next(x for x in h.cars() if h._u(x[2] + 0x11C) == 5)
            h.freeze()
            h.place(hm, 0.2, 0, 0)
            h.run()
            for d in (12.0, 3.0, 1.0):
                c.freeze()
                c.place(me, 0.2 - d / 4097.0, 0, 0)
                c.run()
                time.sleep(1.5)
                cars(f"apart {d}", h, c)
                shots(out, f"apart{d:.0f}", h, c)
            c.key("Escape", gap=1.5)
            go(c, "Down", "RETIRE")
            dump(c, out, "pause")
            c.key("Return", gap=1)
            c.key("Left", gap=0.4)
            c.key("Return")
            time.sleep(3)
            state("client ended race")
            cars("client ended race", h)
            for _k in range(3):
                c.key("Return", gap=2.5)
            state("client after results")
            h.key("Escape", gap=1.5)
            go(h, "Down", "RETIRE")
            h.key("Return", gap=1)
            h.key("Left", gap=0.4)
            h.key("Return")
            time.sleep(3)
            state("host ended race")
            for _k in range(3):
                if h.module != 0x20:
                    h.key("Return", gap=2.5)
            state("host after results")
            if h.module == 0x20:
                h.key("Escape", gap=1.2)
                h.shot(out + "/close_question.png")
                h.key("Left", gap=0.4)
                h.key("Return", gap=0.3)
                h.shot(out + "/closing.png")
                time.sleep(1)
                shots(out, "closed1", h, c)
                time.sleep(3)
            state("host closed session")
        except Exception as e:
            print("ERR", repr(e), flush=True)
            shots(out, "err", h, c)
            show("err", h, c)
        finally:
            import pickle

            pickle.dump(LOG, open(out + "/packets.pkl", "wb"))
            print(len(LOG), "datagrams")


def main(a, b, out):
    os.makedirs(out, exist_ok=True)
    threading.Thread(target=record, daemon=True).start()
    with Game(a, index=0) as h, Game(b, index=0) as c:
        try:
            for g in (h, c):
                [g.setting(0x8C + 4 * i, 1) for i in range(1, 5)]
            for g in (h, c):
                g.screen("NET_MENU", settle=1.5, flow=6)
                print(g.where())
            h.key("Return")
            h.wait(lambda: h.module == 0x1E and h.ui == 4, 20, "create")
            time.sleep(1)
            h.key("Return")
            h.wait(lambda: h.module == 0x20 and h.ui == 4, 30, "lobby")
            time.sleep(1)
            ip = socket.inet_ntoa(struct.pack("<I", h._u(0x58F6A4)))
            print("host address", ip)
            show("created", h, c)
            for _ in range(4):
                f = [x["id"] for x in S.MM.T.tree(c.rd) if x["focus"]]
                if f == ["BUTTON1"]:
                    break
                c.key("Up", gap=0.6)
            c.key("Return")
            c.wait(lambda: c.module == 0x4B and c.ui == 4, 20, "address")
            time.sleep(1)
            c.key("Return", gap=0.8)
            c.key(*["period" if k == "." else k for k in ip], gap=0.25)
            time.sleep(0.5)
            dump(c, out, "c_address")
            c.key("Return", gap=0.8)
            dump(c, out, "c_address2")
            c.key("Down", gap=0.6)
            c.key("Return")
            time.sleep(0.5)
            c.shot(out + "/c_connecting.png")
            c.wait(lambda: c.module == 0x20 and c.ui == 4, 40, "client lobby")
            time.sleep(2)
            show("joined", h, c)
            dump(h, out, "lobby_h")
            dump(c, out, "lobby_c")
            c.key("Return")
            time.sleep(2)
            show("client start", h, c)
            shots(out, "ready1", h, c)
            for _ in range(5):
                f = [x["id"] for x in S.MM.T.tree(c.rd) if x["focus"]]
                print("client focus", f)
                if [m["status"] for m in member(h)].count(3):
                    break
                c.key("Down", gap=0.5)
                c.key("Return", gap=1.2)
                if c.module != 0x20:
                    c.key("Escape", gap=1.5)
            show("client ready", h, c)
            shots(out, "ready2", h, c)
            for _ in range(6):
                f = [x["id"] for x in S.MM.T.tree(h.rd) if x["focus"]]
                print("host focus", f)
                if f == ["START_MATCH_BUTTON"]:
                    break
                h.key("Down", gap=0.6)
            h.key("Return")
            t = time.time()
            last = None
            while time.time() - t < 100:
                now = tuple(
                    (g._u(0x591354), g._u(0x591350), g.stage, g.race_state)
                    for g in (h, c)
                )
                if now != last:
                    print(
                        f"{time.time() - T0:7.2f} states host/client (srv, cli, stage, race)",
                        now,
                        flush=True,
                    )
                    last = now
                if all(g.race_state == 6 and g.stage == 0xF for g in (h, c)):
                    break
                time.sleep(0.05)
            show("loaded", h, c)
            cars("grid", h, c)
            shots(out, "grid", h, c)
            time.sleep(1)
            h.key("Return")
            c.key("Return")
            t = time.time()
            while time.time() - t < 60 and not all(g.race_state == 3 for g in (h, c)):
                now = tuple(
                    (g._u(0x591354), g._u(0x591350), g.stage, g.race_state)
                    for g in (h, c)
                )
                if now != last:
                    print(f"{time.time() - T0:7.2f} states", now, flush=True)
                    last = now
                time.sleep(0.03)
            show("go", h, c)
            h.xdo("keydown", "Up")
            time.sleep(4)
            cars("drive", h, c)
            shots(out, "drive", h, c)
            time.sleep(2)
            h.xdo("keyup", "Up")
            cars("drive2", h, c)
            shots(out, "drive2", h, c)
            c.key("Escape")
            time.sleep(2.5)
            show("client paused", h, c)
            cars("client paused", h, c)
            shots(out, "paused", h, c)
            c.key("Return")
            time.sleep(2)
            show("client resumed", h, c)
            cars("client resumed", h, c)
            laps = h._u(h._u(0x5917B4) + 0x10)
            print("laps", laps)
            for g, q in ((h, "host"), (c, "client")):
                me = next(x for x in g.cars() if g._u(x[2] + 0x11C) == 5)
                for k in range(laps):
                    g.freeze()
                    g.place(me, k + 0.9990, 0, 30)
                    g.run()
                    time.sleep(2.0)
                    print(
                        q,
                        "lap",
                        k + 1,
                        g.state(me)["lap"],
                        g.state(me)["finish"],
                        flush=True,
                    )
                time.sleep(2)
                show(q + " done", h, c)
                shots(out, q + "_done", h, c)
                time.sleep(2)
            for k in range(5):
                show(f"end{k}", h, c)
                shots(out, f"end{k}", h, c)
                h.key("Return")
                c.key("Return")
                time.sleep(3)
            for g in (h, c):
                print(
                    "ranking",
                    struct.unpack("<5i", g.rd(0x8D9840, 20)),
                    "wins",
                    struct.unpack("<4i", g.rd(0x8D9960 + g.profile * 0x1DC + 0xC4, 16)),
                )
            if c.module == 0x20:
                c.key("Escape", gap=1.2)
                c.shot(out + "/leave_c.png")
                c.key("Left", "Return")
                time.sleep(2.5)
                show("client left", h)
                h.shot(out + "/leave_h.png")
        except Exception as e:
            print("ERR", repr(e), flush=True)
            shots(out, "err", h, c)
            show("err", h, c)
        finally:
            import pickle

            pickle.dump(LOG, open(out + "/packets.pkl", "wb"))
            print(len(LOG), "datagrams")


if __name__ == "__main__":
    (lan if sys.argv[4:] == ["lan"] else main)(
        int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
    )
