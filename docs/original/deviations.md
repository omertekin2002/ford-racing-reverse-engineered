# Where the port knowingly differs from the original

Only crashes, memory corruption and things a rebuild cannot have. One row each: address, what the original does, what the port does.

| address | original | port |
|---|---|---|
| x87 transcendental instructions | results with 64 bits on the stack, last bit set by the processor | the exact value truncated to 53 bits (`fr3_base::num`); equal in every stored f32 tested |
| 0x4dd132, challenge WORK_4 | the rival POWERSTROKE_OFFROAD is not in CARDATA.DAT; the game crashes when the race is loaded | the rival is POWERSTROKE, the car whose off-road copy it was; so the 28th token, its shield and two trophies can be won |
