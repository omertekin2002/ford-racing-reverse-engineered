# Where the port knowingly differs from the original

Only crashes, memory corruption and things a rebuild cannot have. One row each: address, what the original does, what the port does.

| address | original | port |
|---|---|---|
| x87 transcendental instructions | results with 64 bits on the stack, last bit set by the processor | the exact value truncated to 53 bits (`fr3_base::num`); equal in every stored f32 tested |
| 0x4dd132, challenge WORK_4 | the rival POWERSTROKE_OFFROAD is not in CARDATA.DAT; the game crashes when the race is loaded | the rival is POWERSTROKE, the car whose off-road copy it was; so the 28th token, its shield and two trophies can be won |
| dsound.dll 0x32a50, Windows' rate converter | adds up the place between two frames in single precision and begins anew every 10 ms: off by about 1e-6 of a frame | the exact place; the sound differs by one step of 16 bits at most in the test (`audio-effects.md` 2.5) |
