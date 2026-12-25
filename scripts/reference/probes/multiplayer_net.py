#!/usr/bin/env python3
"""Network part of the running original without a second copy of the game: lobby, search, INTERNET screen, and the LAN discovery packet.
usage: multiplayer_net.py INSTANCE OUTDIR
Creates a session through the menus, reads its state, tries the LAN question (type 8) from 127.0.0.1:4097 (fails on the same machine: the port is taken), then dumps the lobby screens."""

import sys
import os
import socket
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from navigate import Game
from multiplayer_menus import steps

H = os.path.dirname(os.path.abspath(__file__))


def ask(ip):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.settimeout(2)
    try:
        s.bind(("127.0.0.1", 0x1001))
    except OSError as e:
        print("bind", e)
        return
    # header: 4 u32 acknowledgement words, u16 slot*2 (0xfff = none), u16 payload length, u8 type, sequence, part, parts
    p = struct.pack("<4IHHBBBB", 0, 0, 0, 0, 0x1FFE, 0, 8, 0, 0, 1)
    s.sendto(p, (ip, 0x1001))
    try:
        d, a = s.recvfrom(2048)
        print("answer", a, len(d), d.hex())
        return d
    except OSError as e:
        print("no answer", e)
    finally:
        s.close()


def main(n, out):
    with Game(n) as g:
        steps(
            g,
            out,
            [
                "n0_net=Down,Return,-1,Down,Return,-1.5",
                "n1_create=Return,-1",
                "n1b_creating=Return",
            ],
        )
        g.wait(lambda: g.module == 0x20 and g.ui == 4 and g._u(0x59133C), 30, "lobby")
        steps(g, out, ["n2_lobby=-1"])
        ip = socket.inet_ntoa(struct.pack("<I", g._u(0x58F6A4)))
        se = g._u(0x59133C)
        print(
            "local ip",
            ip,
            "port",
            g._u(se + 0x78),
            "attributes",
            struct.unpack("<10i", g.rd(se + 0x24, 40)),
            "slots",
            struct.unpack("<4i", g.rd(se + 0x54, 16)),
            "state srv/cli/type",
            g._u(0x591354),
            g._u(0x591350),
            g._u(0x591358),
            "net state",
            g._u(0x58F68C),
        )
        print(open("/proc/net/udp").read())
        d = ask(ip)
        if d:
            print(
                "name",
                d[0x1C:0x3C].decode("utf-16le"),
                "port",
                struct.unpack_from("<I", d, 0x18),
                "attributes",
                struct.unpack_from("<10i", d, 0x3C),
                "slots",
                struct.unpack_from("<4i", d, 0x64),
            )
        steps(
            g,
            out,
            [
                "n3_start_alone=Return,-1.5",
                "n4_up=Up",
                "n5_settings=Return,-1.5",
                "n6_settings_back=Escape,-1.5",
                "n7_up=Up",
                "n8_car=Up,Return,-2",
            ],
        )
        print(struct.unpack("<23I", g.rd(g._u(0x591364), 0x5C)))
        steps(
            g,
            out,
            [
                "n9_car2=Right,Return,-1.5",
                "p0_leave=Escape,-1",
                "p1_yes=Left,Return,-2",
            ],
        )


if __name__ == "__main__":
    main(int(sys.argv[1]), sys.argv[2])
