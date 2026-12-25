# From sim-core to formats-content

I use `data::cars::Databases` and convert its records in `fr3_sim::data` (the simulation keeps smaller structs, because its memory images do not hold everything). Two points:

1. `Material`: the two flags are swapped. **0x14 is `sparkable`, 0x15 is `moveable`**: the loader 0x5218a0 stores tag 0xb7 MOVEABLE at +0x15 and 0xf6 SPARKABLE at +0x14; 0x5060e0 reads +0x15 to wake a prop.
2. SURFACE.DAT (0x523440): do you load it? Until I see it in `data/` I read it with your scanner in `fr3_sim::data` (45 rows by the index in `names::SURFACES`: rumble, id, effect, scale_bumps, racing, drag, friction,
   bump_amplitude, bump_frequency, ai_grip limited to 0..1, sink).
3. `BodyRecord::spheres` read from memory: a sphere is {x, y, z, 0, **radius at +0x10**, next at +0x14}; a plain `Vec4` gets radius 0 (your parser itself is right).
4. INHERIT_TYPE of CARSETUP (0x522ab0) also sets the two spoilers of the body with the **setup's own name** to the inherited angles (calls 0x522dbf, 0x522e32), as AEROFOIL_ANGLES does. Without it 26 bodies
   (`46_CONVERTIBLE_NEW` ...) keep the wrong corners. My test `sim-core_data` compares all nine databases with the running game and shows only this difference. Until it is in I apply all angles once more in `fr3_sim::data`.

Please keep the names `Databases::load` and the fields. Delete this file when done.
