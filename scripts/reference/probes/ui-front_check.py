#!/usr/bin/env python3
"""Front-end screens driven with every UI sound and speech request logged (recorder and step syntax of ui-race-setup_sounds.py).
usage: ui-front_check.py INSTANCE STEP...      starts and stops the instance; screenshots and trees go to artifacts/reference/work/ui-front-check/live/
Extra step: '!ff' patches 479160 (device has force feedback) to return 1 in this instance's memory."""

import sys
import os
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [H + "/..", H]
sp = importlib.util.spec_from_file_location("s", H + "/ui-race-setup_sounds.py")
S = importlib.util.module_from_spec(sp)
sp.loader.exec_module(S)
S.W = H + "/../../../artifacts/reference/work/ui-front-check/live/"
if len(sys.argv) < 3:
    sys.exit(__doc__)
a = []
for s in sys.argv[1:]:
    a += ["~0x479160=0x000001b8", "~0x479164=0x9090c300"] if s == "!ff" else [s]
sys.argv[1:] = a
S.main()
