#!/usr/bin/env python3
"""The Rust game (`fr3-play capture --live`) and the running original in one network game on this machine.

  multiplayer_live.py guest N OUT      the Rust game makes the session, the original joins it through INTERNET
  multiplayer_live.py host N OUT       the other way round
  multiplayer_live.py close N OUT      the Rust game closes its session, then it is killed: what the original makes of it
  multiplayer_live.py three N OUT      two originals, N and N + 1, join the Rust game
  multiplayer_live.py lan N OUT        LAN SEARCH both ways; also whether the original's question to all computers leaves the machine
N: instance number of the original, one of the machine's three slots, about 4 minutes. Root, for the packet recorder. Prints what both sides say about the
same thing and writes pictures, the ways and all datagrams to OUT. The Rust game has the address 127.0.0.2, the original its own.

`lan` needs the port 4097 twice: the Rust game then runs in a network namespace of its own. FR3_NETNS names it, FR3_LINK the interface to it, whose addresses
are 10.77.0.1 here and 10.77.0.2 there (a veth pair made with pyroute2 or `ip`). It must be the last interface: that is the one the original takes."""

import json
import os
import pickle
import socket
import struct
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import multiplayer_two as T
from navigate import Game

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.realpath(os.path.join(HERE, "../../.."))
PLAY = ROOT + "/rust/target/release/fr3-play"
NAMESPACE, LINK = os.environ.get("FR3_NETNS"), os.environ.get("FR3_LINK", "lo")
RUST = "10.77.0.2" if NAMESPACE else "127.0.0.2"

TO_NETWORK = """
wait module=62; sleep 1; key Return
wait module=12; sleep 1; key Return
wait module=19; sleep 1.5; key Down; key Return
wait module=20; sleep 1.5; key Down; key Return
wait module=33; sleep 1.5
"""
MAKE = """
key Return
wait module=30; sleep 1.5; key Return
wait module=32; sleep 1.5; dump alone
"""
RACE = """
wait raceState=6 timeout=90; sleep 1; dump grid; shot grid; key Return
wait raceState=3 timeout=90; dump go
down Up; sleep 4; up Up; sleep 5; dump rest; shot rest
sleep 1; key Escape; sleep 3; dump own_pause; shot own_pause; key Return; sleep 2; dump own_resumed
sleep 10; dump their_pause; shot their_pause; sleep 6; dump their_resumed
"""
FINISH = "force way 0.999 30; sleep 2; force way 1.999 30; sleep 2; force way 2.999 30; sleep 2; force way 3.999 30\n"
RESULTS = """
wait module=58; sleep 1.5; dump results; shot results; key Return; sleep 12; dump table; shot table; key Return
wait module=32 timeout=60; sleep 2; dump back; shot back
"""


def log(*a):
    print(f"{time.time() - T.T0:7.2f}", *a, flush=True)


def record():
    """As multiplayer_two.record, on any interface."""
    s = socket.socket(socket.AF_PACKET, socket.SOCK_RAW, socket.htons(3))
    s.bind((LINK, 0))
    while True:
        d, a = s.recvfrom(65535)
        if LINK == "lo" and a[2] == 4 or d[12:14] != b"\x08\0":
            continue
        i = d[14:]
        n = (i[0] & 15) * 4
        if i[9] != 17:
            continue
        sp, dp, ln = struct.unpack(">3H", i[n : n + 6])
        if {2300, 4097} & {sp, dp}:
            T.LOG.append((time.time() - T.T0, sp, dp, i[n + 8 : n + ln]))


class Rust:
    def __init__(s, out, script, broadcast):
        s.out = out
        os.makedirs(out, exist_ok=True)
        for f in os.listdir(out):
            os.remove(f"{out}/{f}")
        with open(out + "/script.txt", "w") as f:
            f.write(script)
        args = [
            PLAY,
            "capture",
            "--game",
            ROOT + "/game",
            "--out",
            out,
            "--script",
            out + "/script.txt",
            "--fast",
            "--live",
        ]
        args += [
            "--name",
            "Rust Driver",
            "--address",
            RUST,
            "--broadcast",
            broadcast,
            "--save",
            os.environ["FR3_SAVE"],
        ]
        if NAMESPACE:
            args = ["nsenter", "--net=/var/run/netns/" + NAMESPACE, *args]
        s.log = open(out + "/log", "w")
        s.p = subprocess.Popen(args, stdout=s.log, stderr=s.log, cwd=ROOT)

    def dump(s, name, timeout=120):
        path = f"{s.out}/{name}.json"
        end = time.time() + timeout
        while time.time() < end:
            if os.path.exists(path):
                time.sleep(0.05)
                return json.load(open(path))
            if s.p.poll() is not None:
                raise RuntimeError(
                    "the Rust game has ended: " + open(s.out + "/log").read()[:600]
                )
            time.sleep(0.05)
        raise RuntimeError(f"no {name} from the Rust game")

    def stop(s):
        if s.p.poll() is None:
            s.p.terminate()
        s.p.wait()


def rust_members(d):
    return [
        (
            m["id"],
            m["name"],
            m["status"],
            *m["car"],
            m["startPlace"],
            m["place"],
            round(m["time"], 3),
        )
        for m in d["members"]
    ]


def original_members(g):
    return [
        (m["id"], m["status"], m["car"], m["livery"], m["place"]) for m in T.member(g)
    ]


def original_table(g):
    n = g._u(0x5924E8)
    return [
        (
            g.rd(0x8E1640 + 0x30 * i, 0x20)
            .split(b"\0\0")[0]
            .replace(b"\0", b"")
            .decode("latin1"),
            *struct.unpack("<3if", g.rd(0x8E1660 + 0x30 * i, 16)),
        )
        for i in range(min(n, 6))
    ]


def original_cars(g):
    out = []
    for c in g.cars():
        s = g.state(c)
        out.append(
            dict(
                control=s["control"],
                progress=s["progress"],
                place=list(s["pos"]),
                rpm=s["rpm"],
                opacity=g._f(c[2] + 0x24C),
                solid=g.rd(c[1] + 2, 1)[0],
            )
        )
    return out


def compare(tag, rust, g):
    """Both see two cars: each side's own one and that of the other."""
    ours = {c["control"] == 5: c for c in rust["cars"]}
    theirs = {c["control"] == 5: c for c in original_cars(g)}
    for own in (True, False):
        r, o = ours.get(own), theirs.get(not own)
        if not r or not o:
            log(tag, "missing car", rust["cars"], theirs)
            continue
        far = (
            sum((a - b) ** 2 for a, b in zip(r["place"], o["place"], strict=False))
            ** 0.5
        )
        log(
            f"{tag}: {'Rust' if own else 'original'}'s car, distance of both views {far:.4f} m; Rust u {r['progress']:.6f} original u {o['progress']:.6f};",
            f"rpm {r['rpm']:.0f} {o['rpm']:.0f}; opacity {r['opacity']:.3f} {o['opacity']:.3f}; solid {int(r['solid'])} {o['solid']}",
        )


def say(tag, rust, g):
    s = g._u(0x59133C)
    log(
        tag,
        "Rust",
        rust_members(rust),
        "original",
        original_members(g),
        "states",
        g._u(0x591354),
        g._u(0x591350),
        g._u(0x58F68C),
        g.where(),
    )
    if s:
        log(
            tag,
            "original attributes",
            struct.unpack("<10i", g.rd(s + 0x24, 40)),
            "places",
            struct.unpack("<4i", g.rd(s + 0x54, 16)),
        )


def finish(g):
    me = next(x for x in g.cars() if g._u(x[2] + 0x11C) == 5)
    laps = g._u(g._u(0x5917B4) + 0x10)
    for k in range(laps):
        g.freeze()
        g.place(me, k + 0.9990, 0, 30)
        g.run()
        time.sleep(2.0)
        log("original lap", k + 1, g.state(me)["lap"], g.state(me)["finish"])


def network_menu(g):
    [g.setting(0x8C + 4 * i, 1) for i in range(1, 5)]
    g.screen("NET_MENU", settle=1.5, flow=6)


def focus(g):
    return [x["id"] for x in T.S.MM.T.tree(g.rd) if x["focus"]]


def escape(g):
    """ESC until a page or a box answers: a short press can fall between two passes."""
    before = (g.module, focus(g))
    for _ in range(6):
        g.key("Escape:0.2", gap=1.2)
        if (g.module, focus(g)) != before:
            return
    log("no answer to ESC", g.where())


def leave(g):
    escape(g)
    g.key("Left:0.2", gap=0.5)
    g.key("Return:0.2")


def go(g, key, wanted, n=8):
    for _ in range(n):
        if focus(g) == [wanted]:
            return
        g.key(key + ":0.2", gap=0.6)
    log("focus", focus(g), "wanted", wanted)


def address(g):
    return socket.inet_ntoa(struct.pack("<I", g._u(0x58F6A4)))


def race(g, r, out, rust_first):
    for name in ("grid", "go"):
        d = r.dump(name)
        states = (6, 3) if name == "grid" else (3,)
        g.wait(lambda states=states: g.race_state in states, 60, name)
        say(name, d, g)
        compare(name, d, g)
    g.shot(out + "/o_go.png")
    d = r.dump("rest")
    compare("at rest", d, g)
    g.shot(out + "/o_rest.png")
    d = r.dump("own_pause")
    compare("Rust pauses", d, g)
    g.shot(out + "/o_rust_pause.png")
    d = r.dump("own_resumed")
    time.sleep(0.5)
    compare("Rust goes on", d, g)
    time.sleep(3)
    escape(g)
    d = r.dump("their_pause")
    log("original", g.where())
    compare("original pauses", d, g)
    g.shot(out + "/o_pause.png")
    for _ in range(5):
        if g.stage == 0xF:
            break
        g.key("Return:0.2", gap=1)
    d = r.dump("their_resumed")
    compare("original goes on", d, g)
    if not rust_first:
        finish(g)
    d = r.dump("results")
    say("Rust finished", d, g)
    log("original's table", original_table(g))
    if rust_first:
        finish(g)
    time.sleep(1.5)
    g.shot(out + "/o_results.png")
    d = r.dump("table")
    say("both finished", d, g)
    log("original's table", original_table(g))
    g.shot(out + "/o_table.png")
    for _ in range(4):
        if g.module == 0x20:
            break
        g.key("Return", gap=2.5)
    d = r.dump("back")
    time.sleep(1)
    say("lobby again", d, g)
    g.shot(out + "/o_back.png")


def type_address(g):
    g.key("Return", gap=0.8)
    g.key(*["period" if k == "." else k for k in RUST], gap=0.25)
    g.key("Return", gap=0.8)
    g.key("Down", gap=0.6)


def join(g, out):
    """INTERNET with the address of the Rust game."""
    go(g, "Up", "BUTTON1")
    g.key("Return")
    g.wait(lambda: g.module == 0x4B and g.ui == 4, 20, "address")
    time.sleep(1)
    if focus(g) != ["CONNECT_BUTTON"]:  # else it was here before and has kept the text
        type_address(g)
    g.key("Return")
    time.sleep(0.4)
    g.shot(out + "/o_connecting.png")
    g.wait(lambda: g.module == 0x20 and g.ui == 4, 40, "lobby")
    time.sleep(1.5)


def guest(n, out):
    """The original joins."""
    with Game(n, index=0) as g:
        network_menu(g)
        script = (
            TO_NETWORK
            + MAKE
            + "wait netMembers=2 timeout=120; sleep 2; dump joined; shot joined\nwait netReady=1 timeout=120; sleep .5; key Return\n"
        )
        script += RACE + FINISH + RESULTS
        script += "wait netMembers=1 timeout=60; sleep .5; dump left\n"
        r = Rust(out + "/rust", script, address(g))
        try:
            r.dump("alone")

            join(g, out)
            say("joined", r.dump("joined"), g)
            g.shot(out + "/o_joined.png")
            g.key("Return")
            race(g, r, out, True)
            leave(g)
            say("original left", r.dump("left"), g)
        except Exception as e:
            log("ERR", repr(e), g.where())
            g.shot(out + "/o_err.png")
        finally:
            r.stop()


def close(n, out):
    """The original has joined; the Rust game closes the session, and another one is killed."""
    with Game(n, index=0) as g:
        network_menu(g)
        script = (
            TO_NETWORK
            + MAKE
            + "wait netMembers=2 timeout=90; sleep 2; dump joined; key Escape; sleep 1; key Left; key Return; wait module=19; sleep 1; dump closed; sleep 1\n"
        )
        r = Rust(out + "/rust", script, address(g))
        try:
            r.dump("alone")
            join(g, out)
            say("joined", r.dump("joined"), g)
            say("Rust closes", r.dump("closed"), g)
            g.shot(out + "/o_closed.png")
            time.sleep(3)
            log("original afterwards", g.where(), original_members(g))
            r = Rust(out + "/rust2", TO_NETWORK + MAKE + "sleep 200\n", address(g))
            r.dump("alone")
            network_menu(g)
            join(g, out)
            r.p.kill()
            t = time.time()
            g.wait(lambda: g.module != 0x20, 60, "end of the session")
            log(
                f"the Rust game is killed: the original gives the session up after {time.time() - t:.1f} s",
                g.where(),
            )
        except Exception as e:
            log("ERR", repr(e), g.where())
            g.shot(out + "/o_err.png")
        finally:
            r.stop()


def three(n, out):
    """Two originals, N and N + 1, join the Rust game."""
    with Game(n, index=0) as a, Game(n + 1, index=0) as b:
        script = (
            TO_NETWORK
            + MAKE
            + "wait netReady=2 timeout=200; sleep 1; dump joined; shot joined; key Return\n"
        )
        script += "wait raceState=6 timeout=90; sleep 1; dump grid; key Return; wait raceState=3 timeout=90; sleep 4; dump go; shot go\n"
        script += "sleep 12; dump middle; sleep 20\n" + FINISH + RESULTS
        r = Rust(out + "/rust", script, address(a))
        try:
            r.dump("alone")
            for g in (a, b):
                network_menu(g)
                join(g, out)
                g.key("Return:0.2", gap=1)
            d = r.dump("joined")
            for _i, name in enumerate(
                ("joined", "grid", "go", "middle", "results", "table", "back")
            ):
                d = r.dump(name, 200)
                if name == "go":
                    for g in (a, b):
                        g.wait(lambda g=g: g.race_state == 3, 60, "go")
                log(
                    name,
                    "Rust",
                    rust_members(d),
                    [
                        (
                            c["control"],
                            round(c["progress"], 5),
                            [round(x, 2) for x in c["place"]],
                        )
                        for c in d["cars"]
                    ],
                )
                for g in (a, b):
                    log(name, "original", original_members(g), original_table(g))
                    if d["cars"]:
                        log(
                            "   ",
                            [
                                (
                                    c["control"],
                                    round(c["progress"], 5),
                                    [round(x, 2) for x in c["place"]],
                                )
                                for c in original_cars(g)
                            ],
                        )
                    g.shot(f"{out}/{name}_{g.n}.png")
                if name == "middle":
                    finish(a)
                if name == "results":
                    finish(b)
                if name == "table":
                    for g in (a, b):
                        for _ in range(4):
                            if g.module == 0x20:
                                break
                            g.key("Return:0.2", gap=2.5)
        except Exception as e:
            log("ERR", repr(e), a.where(), b.where())
        finally:
            r.stop()


def host(n, out):
    """The Rust game joins."""
    with Game(n, index=0) as g:
        network_menu(g)
        g.key("Return")
        g.wait(lambda: g.module == 0x1E and g.ui == 4, 20, "create")
        time.sleep(1)
        g.key("Return")
        g.wait(lambda: g.module == 0x20 and g.ui == 4, 30, "lobby")
        join = f"key Up; key Up; key Return\nwait module=75; sleep 1; key Return; type {address(g)}; key Return; key Down; key Return\n"
        script = (
            TO_NETWORK
            + join
            + "wait module=32 timeout=60; sleep 2; dump joined; shot joined; key Return; sleep .5; dump ready\n"
        )
        script += RACE + "sleep 12\n" + FINISH + RESULTS
        script += "key Escape; sleep 1; key Left; key Return; wait module=19; sleep 1.5; dump left; key Return; wait module=20; sleep 1.5; key Return\n"
        r = Rust(out + "/rust", script, address(g))
        try:
            say("joined", r.dump("joined"), g)
            g.shot(out + "/o_joined.png")
            r.dump("ready")
            time.sleep(1)
            go(g, "Down", "START_MATCH_BUTTON")
            g.key("Return")
            race(g, r, out, False)
            say("Rust left", r.dump("left"), g)
            g.shot(out + "/o_left.png")
        except Exception as e:
            log("ERR", repr(e), g.where())
            g.shot(out + "/o_err.png")
        finally:
            r.stop()


def lan(n, out):
    """LAN SEARCH, both ways."""
    with Game(n, index=0) as g:
        broadcast = socket.inet_ntoa(struct.pack("<I", g._u(0x7512F0)))
        log("original's address", address(g), "asks", broadcast)
        network_menu(g)
        script = (
            TO_NETWORK
            + MAKE
            + "wait netMembers=2 timeout=120; sleep 1; dump joined; wait netMembers=1 timeout=60; sleep .5; dump left; key Escape; sleep 1; key Left; key Return\n"
        )
        script += "wait module=19; sleep 1; key Return; wait module=20; sleep 1.5; key Return; wait module=33; dump menu; sleep 25\n"
        script += "key Up; key Return; wait module=40 timeout=20; sleep 1; dump list; shot list; key Return; wait module=32; sleep 1.5; dump lobby; shot lobby\n"
        script += "wait netMembers=0 timeout=60; dump lost; sleep 1; dump lost2\n"
        r = Rust(out + "/rust", script, "10.77.0.255" if NAMESPACE else address(g))
        try:
            r.dump("alone")
            before = len(T.LOG)
            go(g, "Up", "BUTTON2")
            g.key("Return", gap=0.4)
            time.sleep(4)
            log(
                "original searches as it is: datagrams",
                [(x[1], x[2], len(x[3])) for x in T.LOG[before:] if 4097 in x[1:3]],
                g.where(),
            )
            g.shot(out + "/o_none.png")
            g.key("Return", gap=1.5)
            # the question goes to the address of the Rust game instead of to all
            g.w32(0x7512F0, struct.unpack("<I", socket.inet_aton(RUST))[0])
            go(g, "Up", "BUTTON2")
            g.key("Return", gap=0.4)
            time.sleep(4)
            log("original searches at the Rust game's address", g.where())
            g.shot(out + "/o_list.png")
            g.key("Return")
            g.wait(lambda: g.module == 0x20 and g.ui == 4, 40, "lobby")
            time.sleep(1.5)
            say("joined by LAN", r.dump("joined"), g)
            g.shot(out + "/o_lobby.png")
            leave(g)
            say("original left", r.dump("left"), g)
            time.sleep(2)
            network_menu(g)
            r.dump("menu")
            go(g, "Down", "BUTTON3")
            g.key("Return")
            g.wait(lambda: g.module == 0x1E and g.ui == 4, 20, "create")
            time.sleep(1)
            g.key("Return")
            g.wait(lambda: g.module == 0x20 and g.ui == 4, 30, "lobby")
            r.dump("list")
            log("the Rust game has found the original")
            say("Rust joined by LAN", r.dump("lobby"), g)
            g.freeze()
            t = time.time()
            d = r.dump("lost")
            log(
                f"the original stands still: the Rust game gives the session up after {time.time() - t:.1f} s",
                d["module"],
                r.dump("lost2")["module"],
            )
            g.run()
        except Exception as e:
            log("ERR", repr(e), g.where())
            g.shot(out + "/o_err.png")
        finally:
            r.stop()


if __name__ == "__main__":
    what, number, folder = sys.argv[1], int(sys.argv[2]), os.path.abspath(sys.argv[3])
    os.makedirs(folder, exist_ok=True)
    threading.Thread(target=record, daemon=True).start()
    try:
        {"guest": guest, "host": host, "close": close, "three": three, "lan": lan}[
            what
        ](number, folder)
    finally:
        with open(folder + "/packets.pkl", "wb") as f:
            pickle.dump(T.LOG, f)
        log(len(T.LOG), "datagrams")
