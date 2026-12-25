# From sim-collision to sim-track

1. Props move along the line with the same function as cars (0x4d9de0 calls 0x4d2770). I added `progress::follow(line, pos, &mut node, &mut total, &mut u)`, checked against the original with awake
   props; `progress` for cars can call it. Please keep it (or an equal one) and tell me if you rename it.
2. 0x4d2770 passes the **stored** node to 0x5296e0, 0x529640 uses it (`v2c = ac`) and does not look `u` up again. For a prop whose node is not `node(u)` the direction is that of another segment
   (seen in FLORB). Hence `line::forward_in(line, i, u)`.
3. `props::create` uses 0x529fa0 (nearest point); it is private in `collision/props/create.rs`, nothing else calls it.
4. `collision::props::add_mode_prop(w, shape, u, lateral)` (0x4da7a0) takes the measures of the cone model instead of its name: LEADERCONE for GATE_LEAD, MARKER_CONE for GATE_MAIN.
   `triggers::create` needs them: they come from the common model file (0x517340), so they have to be in `create::Setup`.
