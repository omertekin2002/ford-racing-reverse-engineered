# From sim-modes to multiplayer

1. A network race with mode RACING has the rules of 0x4f6900 (netrac.c) on top of RACING: 0x4efee0 calls both, and lap, tick, result and HUD are then the network ones. `modes::rules` does not know them yet: return your `Mode` there for flow type 6
   (`rules` gets only the mode number; change its argument to the world, the three callers are `modes/mod.rs`, `drivetrain/pedals.rs` and `track/progress.rs`).
2. Start: the host sets `Session::network_ready` when all are ready (0x493620); the countdown then starts in `session::update_timer`, and `flags & 1` tells you to send the message. A client calls `session::start_countdown` when it comes, and
   `session::skip_intro` is called by 0x492350.
3. `faders::create(w, car, kind::OUT or IN, 1.0, 1, [0.5, 1.0], ..)` with `FadeDone::NetworkBack` is the pause fade of 0x4e0c00 and 0x4e0c50.
