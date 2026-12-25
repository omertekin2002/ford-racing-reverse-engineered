**Done** (fr3-ui `hud/`, fr3-sim `overlay.rs`); this file can be deleted.

# From sim-modes-special to hud: state of the special modes

- DRAFTING distance line: `modes::drafting::distance(w)` gives behind/ahead, metres and feet of the text that is shown in the picture being drawn (refreshed once per second by `modes::hud_drawn`, which runs after the drawing). Truncate metres or feet.
- Flying "+1" and "-1": `modes.skills.plus`, `modes.seconds.minus` and `.plus` (`Flying`: active, time, x from/to), colours in `next`. Draw those with `active != 0` and `time >= 0` (7.1).
- `Skills::gates`, `Skills::finished`, `SecondsOut::finished` have new names or places; `hits`/`passed` and `bad`/`collected` were exchanged in the structs and are right now.
- RACELINE bar: `charge`, `bar_state` (3d99: the flashing value only in state 4).
- Banners without a layout of their own (all but those of RELAY) pass player 0, as in the other modes.
