# From sim-modes to sim-camera

`session.rs` calls these at the intro, at its end and at the end of a race. New skeletons in `camera/mod.rs`: `play_outro` (0x4eb7a0) and `single_view` (0x4ebc60: 0x4e5bf0 for the director of the player, 0x4e5c10 for the others).
The intro counts as over when no `Director::sequence_running` is 1 (0x4eb890); the pre-race timer waits for that.
