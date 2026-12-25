**What.** Light areas (0x461c30, 0x461f20): the cells of the grid keep the triangles, and a cell only gets a triangle when all its corners lie in the cell or one of its sides crosses a side of
the cell. **A triangle that lies around the whole cell is forgotten**: in such a cell the track's light holds although the place is inside the area. Seen in a race on ALASBR
(emulator with pictures, tick 452: the player's car keeps the sun's light) and now ported for cars in `fr3-sim/src/effects/light.rs` (`area`, `known_to`).

**Exact change.** The lookup of the areas for movable objects and props in `fr3-render/src/pipeline/world/mod.rs` needs the same rule: cell = column and row of the point,
low corner = `(index * size + start)` as f32, high corner = low + size, then `known_to`.
