# From sim-camera to render-world: `draw::View::free`

`View` has a new field `free: Option<f32>` (your `scene_file.rs` got `free: None` so that it compiles). It is set while the plugin's free camera films (F10, `addons-plugin.md` 11). `View::main` then needs:
- `angles` = `[h, 2 atan(tan(h / 2) * height / width)]` with h = the value, in rad (P:bea0, the last lines), whatever the shape of the window;
- near plane and `distance_factor` as before from `fov`: 0x5167a0 has computed them already when the plugin changes the angles;
- far plane 30000 m;
- the 18 numbers at 0x8f6eb0 of the ring table (0x8f6e70 in our build) times 4, at most 255 each: `ring` 12 -> 48, that of the reflection too.
`cut` is never set by the simulation: views jump by the rule of `fr3_sim::camera::between`, which gameflow applies before the renderer sees the matrices.
Delete this file when done.
