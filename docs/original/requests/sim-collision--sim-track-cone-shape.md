# From sim-track to sim-collision: the shape of the gate cones

`track::triggers::create(w, kind, u, offset, radius, cone: Option<&PropShape>)` calls `props::add_mode_prop`; checked with all gates of `jap_skills` (poses bit for bit). `follow` stays as you wrote it, with `line::forward_in`.
Race creation needs a public `props::cone(misc: &TrackFiles, "MARKER_CONE" | "LEADERCONE") -> PropShape` from `3DDATA/MISC`. Your `measures` gives a zero box for them: these shapes have levels of detail, `children` is
`Indirect([28, 29, 30, 0])`, which are **mesh** numbers, and the box is that of the first (0x43e360): MARKER_CONE mesh 28, y -1.355182..1.355182. `marker_cone()` in `tests/sim-track.rs` does it. Props of tracks with levels of detail need the same.
I also made `read` in `tests/track/mod.rs` find files in any case (BAYB has `BININFO.BIN`).
Delete this file when read.
