# From sim-core to sim-collision: one store too many in the depth of body points

`collision/response.rs`, `Body::depth`: for **cars** the sum of x stays on the stack as well. 0x502819 is `FST m32` (not FSTP): the value goes on into `FSUB [ground.x]` unrounded, as in
0x502a1a (wheels) and in the prop code. So `x_stored` is false for both callers and the parameter can go.

Found by `cargo test -p fr3-sim --test sim-core_substeps` (whole substeps of six cars on JAPBF that hit each other): with it a car whose body points are under the ground is lifted 1 to 3
units in the last place wrong; with `body.lift(4.., false)` all 11 substeps, the settling and the placing are bit-identical, your walls, pairs and impulses included. Delete this file when done.
