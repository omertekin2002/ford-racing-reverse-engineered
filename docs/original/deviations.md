# Where the port knowingly differs from the original

Only crashes, memory corruption and things a rebuild cannot have. One row each: address, what the original does, what the port does.

| address | original | port |
|---|---|---|
| x87 transcendental instructions | results with 64 bits on the stack, last bit set by the processor | the exact value truncated to 53 bits (`fr3_base::num`); equal in every stored f32 tested |
| 0x4dd132, challenge WORK_4 | the rival POWERSTROKE_OFFROAD is not in CARDATA.DAT; the game crashes when the race is loaded | the rival is POWERSTROKE, the car whose off-road copy it was; so the 28th token, its shield and two trophies can be won |
| dsound.dll 0x32a50, Windows' rate converter | adds up the place between two frames in single precision and begins anew every 10 ms: off by about 1e-6 of a frame | the exact place; the sound differs by one step of 16 bits at most in the test (`audio-effects.md` 2.5) |
| 0x531ec8, OVERTAKE in split screen | both humans start on the same spot; their first contact calls the penalty banner before the HUD exists, and the game crashes right after loading | the penalty counts (clock, cooldown, sound), its banner is left out before GO |
| 0x44248b, tracks DTOWN3F and DTOWN3R | a texture record without its format flag; the game crashes while the track loads (`content-inventory.md` 9) | the reader recognises the record; both tracks can be raced |
| 0x4968b0, user bindings copied from the controller database | the key number of an axis entry is an unset word of the stack and goes into the save file; nothing reads it | 0 |
| DIPROP_CALIBRATION, 0x479a50 | DirectInput stretches the axes of a calibrated joystick | `fr3_input::calibration` does it with straight lines on both sides of the middle; Windows' own rounding was not compared |
| 0x4e5700, attract demo | when no car has a behaviour with a score, the choice of the next car reads address 4 and crashes (not seen: the AI always has one) | the view stays with its car |
| 0x41e6e0, visibility of flares | as long as the graphics card has not answered an occlusion query, the pixel count is an unset word of the stack, mostly huge: a hidden sun or lamp flashes at full strength for a frame, depending on the card's speed | the count of the frame before is used |
