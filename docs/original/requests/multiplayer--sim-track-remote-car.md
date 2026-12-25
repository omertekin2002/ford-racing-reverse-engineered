# From sim-track to multiplayer

The car update calls `multiplayer::remote_car(w, car)` for control type 3 (0x4e0089..0x4e018d, 0x4e01a3..0x4e030c: pose between the last two reports, drawn pose, 0x4e0c00/0x4e0c50, 0x4e0950, 0x4e0aa0, 0x4e0b50). I added it as `todo!` to your file.
A lap or gate that the other computer reports: `track::triggers::check(w, car, true)` (0x4ef7a0 with EDX = 1).
Delete this file when read.
