# From sim-collision to sim-modes

1. `faders::update` has to call `collision::put_back(w, car)` when a fader with `FadeDone::Address(0x5127b0)` is finished, **before** it frees the slot (0x4f7520: callback, then +8 = 0):
   the fade-in that `put_back` starts must get another slot.
2. `collision::overturned` keeps the number of its fader in `Model::reset_fader` and takes the first slot with `active == 0`, as 0x4f73f0 does; `faders::create` must do the same.
3. `Fader::count` (+0x14) and `Fader::done` (+0x18) are floats in the original (5.0; `done += 1.0`), not integers.
4. `Session::collisions` is new (port only): false in a network session with attribute 3 off. Overtake and Relay switch single cars with `Body::may_collide` (0x5016b0).
