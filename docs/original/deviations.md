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
| 0x45c3e0, glossy translucent surfaces of movable objects in the reflection picture (TROCK, THOCKEN) | they reflect the picture that is being drawn: a texture that is its own render target, undefined in Direct3D 9 | they reflect black there |
| 0x447630, sun and lamps in split screen | both players share one occlusion query for the sun and for each lamp. A view shows the count of the test before, that of the other view, if the graphics card has answered in the meantime (so in the running reference), else the unset word above | always the count of the test before |
| 0x50b0f0, 0x4edcb0 | an awake prop that comes to rest at a lap fraction of 0.999999 or more has no lap segment to go to: a null pointer is read (read in the code, not seen) | it stays in the segment where it was |
| 0x49a110, attract demo | the stage of the gameflow stays 0x18 (menu) while the demo runs | `flow.stage` is 0xf like in a race and becomes 0x18 when the demo is over; that is how gameflow sees the end |
| 0x4f4490, RELAY with more than two active cars (only a race file of one's own) | the third and fourth car are written over the waiting partners | the first two run |
| 0x49b2f0, a goal of REWARD.DAT with two `:REWARD` blocks whose second one has nothing behind the item shown (only a file of one's own) | reads the item through a null pointer and crashes | the first item is shown alone |
| 0x4b39c0, the save file cannot be written | the file system stops the game with a system box, `Error opening file for writing`, and it does not come back; the text UNABLE TO SAVE GAME that the page has for this case never shows | the page shows that text in its box with OK, and Enter closes it (the original's input would stay switched off there) |
| 0x4b84c0, message box closed when no object had the focus before (no page does that) | the focus stays on the button of the closed box; Enter would run its handler again | no object has the focus |
| 0x471f30, the memory of a track list | has room for 16 entries, 18 or 41 are written: other memory is overwritten (nothing seen of it) | the list has the size it needs |
| 0x4a53f0, Enter on the page CALIBRATION | the page has no row for the focus, which still is on CALIBRATE of the hidden page before: its exit animation starts, takes the input away and never ends. The menus are locked for good, Escape too (seen live) | the sound of an accepted row, nothing else |
| 0x51b740, boost blur in split screen | the strength for a second player who does not boost is an unset word of the stack: 240 when speed streaks were drawn before, else about 0 | no blur for a player who does not boost |
| 0x48e840, 0x4f9630, a name without a text in the language file (French, German, Italian, Spanish: many add-on cars, so also their rows in the records of a track) | the text is a null pointer and the game crashes when it is drawn (seen live on the car and the track page) | the name itself is shown |
| 0x4336d0, LAN SEARCH | the socket may not send to all (no SO_BROADCAST), the system refuses the question and nobody is found (live) | it may; the port finds sessions of the original and of the port. Without an address of its own network it asks 255.255.255.255 |
| 0x433120, the network interface | the registry's or the last one that is not loopback | all interfaces, or `--address` and `--broadcast` |
| 0x433ffe, 0x493150, a port of the network game is taken | a box with an error, then the program ends (live) | the page NETWORK comes back |
| 0x431c80, 0x431b50, a computer leaves or falls silent before it was let in | is reported to everybody with number 0, the host's: his own program takes him off the list, the others lose him, and all crash sooner or later | nobody hears of it, and number 0 is ignored when somebody else says it |
| 0x493586, 0x4922df, 0x4923a2, messages for a member who is not there yet or no longer | a null pointer is read: a computer that joins while the others change car or status crashes | the message is left out |
| 0x4324aa, 0x4340a0, 0x4927f3, 0x4f7440 | the eleventh computer, the seventeenth session of a search, a message after the host has gone, a fader when none is free: crash | they are left out |
| 0x430390, a message of the network game of exactly 768, 1536 .. bytes (not seen) | announces one part too many; the stream stands still | the right number |
| 0x49f120, a network race ends behind the pause menu (the host's 90 s, or his message) | the menu stays without its keys, for good (live) | the pause is taken back and RACE RESULTS opens |
| 0x49eee8, 0x49f2b0, the window loses the focus in a network race | the race stops on this computer; CONTINUE tells the others of a pause that they never heard of, and the time stands for good (live) | it stops as well; with CONTINUE it goes on, and nobody is told anything |
| 0x4b3430, a race of the network game begins while the page of the save file opens | the lobby waits one more round | the port's file work takes no time |
| 0x493060, name of the driver in network games | `Player Name` of the registry key of the game | `--name`; without it `Unnamed Player`, as in the original without the key |
| 0x40c1f0, 0x490e60, the registry key of the game | language, sound, port number and graphics options are read from it | `--language` (`?language=` in the browser); all graphics options are on, as FR3AddOns sets them |
| 0x491280, arguments of the command line | `no_particles` switches particles off (0x58feec); others choose the window size or the card, which FR3AddOns does here | `nomusic`, `nosound` and `--window`; `nospeech`, `nostream`, `ff_scale`, `xcars`, `xtracks`, `xcocks` do nothing in the original (their variables are never read) |
