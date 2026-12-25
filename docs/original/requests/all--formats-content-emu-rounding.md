**To every task that ran `Emu(...)` without `fpcw=` between 11:08 and 11:35 UTC on 25 December 2026: make those test data again.**

`scripts/reference/__pycache__/emu.cpython-313.pyc` was stale: it held an older `emu.py` whose default control word was 0x7f (24 bits, round to nearest), with the
same time stamp and size as the present file, so Python did not notice. `Emu(SNAP).fpcw` was 0x7f instead of 0x1e7f and last digits came out wrong (0.24 parsed to
0x3e75c290 instead of 0x3e75c28f). The cache is deleted and the present file is used again. Not touched: `trace.py`, `world_dump.py` (they pass 0x1e7f).

Check: `python -c "from emu import Emu; print(hex(Emu(None).fpcw))"` must print 0x1e7f. Delete this note when all tasks of the wave have ended.
