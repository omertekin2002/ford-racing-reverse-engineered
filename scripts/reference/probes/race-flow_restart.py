#!/usr/bin/env python3
"""Live: is the loading picture shown during a RESTART? Stops the process while race state = 2 and takes a picture.   race-flow_restart.py N OUTDIR"""

import sys
import os
import time
import signal

sys.argv += ["0", "--keep"]
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import importlib.util

sp = importlib.util.spec_from_file_location(
    "rp",
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "race-flow_replay.py"),
)
m = importlib.util.module_from_spec(sp)
sp.loader.exec_module(m)
r, log, key, flow, wait, cursor, shot, f = (
    m.r,
    m.log,
    m.key,
    m.flow,
    m.wait,
    m.cursor,
    m.shot,
    m.f,
)
try:
    key("Return", 1, lambda o: o["mod"] == "0xc")
    key("Return", 1, lambda o: o["mod"] == "0x13")
    cursor("Up", 300, 97)
    key("Return", 0, lambda o: o["stage"] != "0x18")
    wait(lambda o: o["state"] == 6)
    key("Return", 0, lambda o: o.get("cd"))
    wait(lambda o: o["state"] == 3, 60)
    if not flow().get("paused"):
        key("Escape", 0, lambda o: o.get("paused"))
    time.sleep(3)
    cursor("Down", 300, 128)
    key("Return", 2)
    cursor("Left", 75, 193)
    r.xdo("keydown", "Return")
    ok = wait(lambda o: o["state"] == 2, 15)
    os.kill(r.pid(), signal.SIGSTOP)
    r.xdo("keyup", "Return")
    log("stopped while loading", ok, flow())
    shot("restart_loading")
    os.kill(r.pid(), signal.SIGCONT)
    wait(lambda o: o["state"] == 6)
    time.sleep(0.5)
    shot("restart_after")
finally:
    r.stop()
