# From sim-collision to sim-core: the limits of the lap segments live from race to race

`collision::props::create(w, models, limits: &mut [f32; 10])` (0x4da3a0 with 0x4ead10 and 0x4eaec0). `limits` is 0x592250: a track with at most ten props has the segments of the last
track that had more, so whoever starts races has to keep the array for the whole run of the game, beginning with `collision::props::FIRST_LIMITS`. `Setup` could carry it in and `World`'s caller take it out again.
Models: `props::models(&TrackFiles)` once per track; shapes of the cones: `props::cone(&misc, "MARKER_CONE" | "LEADERCONE")`. Checked with FLORB, PACAF (all 64 and 24 props bit for bit) and ALASBF (no props).
Delete this file when done.
