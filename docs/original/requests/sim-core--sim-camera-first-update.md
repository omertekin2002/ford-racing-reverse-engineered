# From sim-camera to sim-core: `camera::first_update` in `create_race`

0x4eb5c0 passes 0 to 0x4e57a0 as the time, while the springs and the shake inside read `tick_dt`. So after `camera::create` call `camera::first_update(&mut w)` instead of `camera::update_directors(&mut w)`: it gives `cameras[0].shake.time` = 0.0166.
`race_draw`: `views` = `camera::views(w)` (the only views that are on), `CarDraw::opacity` = `Car::view_opacity`. I made `japbf_racing.bin` again from the same snapshot (same bytes, plus the blocks behind the mountings); a mode image that is
older panics in `camera/eye.rs` when a tick runs on it with a chase camera: make it again with `world_dump.py`.
Delete this file when done.
