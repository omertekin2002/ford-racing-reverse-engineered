# Sound effects, engine sound, volumes, announcer

**Whole application:** `probes/sound_calls.py` plays scripts of keys in the running original and in the port with the same clock and compares every call that has to do with sound in every
pass of the main loop: buffers (play, stop, rewind, volume, pan, frequency, reverb), places, interface sounds, announcer, music, volumes, balances, pauses, and their order (`fr3-play/tests/sound_calls.rs`).
Compared so: menus and options, pause menu, results, replay, demo, a cup, a challenge, split screen and races of all eleven modes: about 106000 passes with 2.5 million calls, all equal
but 5 passes in which a one-shot ended at another moment. Since then both sides end one-shots by the rule of dsound.dll (2.5), and it was done again with other
tracks and cars: DESC, ENGBR, BAYB, ALASBR, JAPBR and WATCR (the last three at 144 Hz), two players who drive, bump and boost, German with its announcer (OVAL3, JUNGA), and the demo, the cup and five of the modes once more: 83000 passes with 2.1 million calls, not one different.

Evidence marks: ASM = read from the machine code at the address given; EMU = the exe's own code run in `emu.py`; LIVE = memory of the running game **with a sound device**
(`probes/audio-effects_live.py`: a private PulseAudio null sink; without a device every sound object stays empty). Probes:
`probes/audio-effects_passes.py` runs whole passes of the exe with the plugin's hooks (mixer, events, ambience, cars, tyres) on random races and notes every call to a sound buffer. **The port `fr3-audio/src/original` makes the
same calls bit for bit** (`tests/audio-effects_passes.rs`: 51900 calls in 940 passes on eight snapshots: six cars, one car, no human, split screen, reverb zones, RACELINE, OVERTAKE, TIME ATTACK; another 390000 with other seeds): where prose and port differ, the port is right.
`probes/audio-effects_race.py` lets real races run on, tick by tick, and the port makes the same calls from `fr3_sim::sound::race_sound` (`tests/audio-effects_race.rs`; 46000 calls in six races with impacts and boosts, short parts of three are kept).
`probes/audio-effects_model.py` is a Python version of sections 3 to 6 (1920 engine channels within 1 Hz, 9600 tyre channels, 500 positions) and makes `probes/audio-effects_vectors.json`. `probes/audio-effects_mixer.py` runs the bare exe's mixer
on fake sound buffers (section 2.1, 2.2); `probes/audio-effects_checks.py` reads the live game (results screens, split screen). `probes/audio-effects_windows.py` runs Windows' own dsound.dll and dsdmo.dll (WIN), `probes/audio-effects_recording.py` takes a recording of the original apart (2.5).
Music is only touched where it shares the volume mathematics. Which screen plays which cue: `ui-*.md`, `hud.md`, `modes-*.md`.

`trunc` = toward zero: 0x5336da, and also FISTP in 0x40a070, because the game's control word 0x1e7f truncates. All floats are f32 in memory. clamp01(x) = min(1, max(0, x)).

## 1. Samples

**.SPC bank** (0x472f50, `SND\<name>.spc`): u32 count; count records of 0x4c bytes: +0 name[0x40], +0x40 flags, +0x44 offset, +0x48 size; then the data, offsets from its start. Each sample is a whole RIFF WAVE file (`fmt `, `data`), always used
from first to last frame; there are no loop points. Flags: 1 loop, 2 "3D" (unused, no hardware voices), 4 may carry effects (reverb). **The loop flag of a playing channel is set by the play call, not by the file** (2.1).
Names are compared whole and exactly (0x4730b0). A name that is not in the bank gives no channel and no error, but for the ambience (6).

| bank | contents (all 16 bit) |
|---|---|
| `SND\<BANK>.spc` | engine: HIGH_LOADED, HIGH_UNLOADED, LOW_LOADED, LOW_UNLOADED, TICKOVER; mono; rates 22050..48000, sometimes different inside one bank |
| `SND\GEN_ENG.SPC` | GEARBOX_WHINE, SUPERCHARGER, TURBO, and `ENGINE_SAMPLE_TYPE_WIND` |
| `SND\TYRES.SPC` | SKID_GRAVEL, SQUEAK, SQUEAL, SQUALL, SURFACE_x (10) |
| `SND\MISC.spc` | exhaust pops 1..5, BOOSTING (7.00 s), waste gates 1..2, cones 1..3, HEAVY / LIGHT / MEDIUM 1..2 |
| `SND\UI.spc` | 17 interface sounds |
| `SND\TRACK\<ENGLAND, JAPAN, PACIFIC>\<track>\STATIC\STATIC.SPC`, `...\ANIMATED\ANIMATED.SPC` | ambience, for the tracks in `DATA\ASCII\SOUND\SND_TRKS.DAT` |

Two data faults with an audible result, both to be reproduced:
- **There is no wind sound.** The engine asks GEN_ENG for `ENGINE_SAMPLE_TYPE_WIND_NOISE`, the bank has `ENGINE_SAMPLE_TYPE_WIND` (EMU: invalid handle), and ENGSND.DAT has no wind record either. The code exists (section 3, type 9).
- `FSR_COSWORT.spc` spells one name `NGINE_SAMPLE_TYPE_LOW_UNLOADED`: cars with that bank have no low unloaded layer.

## 2. Mixer (0x472a90, once per main loop pass, after the input and before the menus and the game's own update)

**"Frame" in this document means one pass of the main loop, not one drawn picture.** With FR3AddOns a pass of a race is one simulation step (`addons-plugin.md` 3): 60 per second on a 60 Hz monitor (0.0166 s), 120 per second
(0.0083 s) from 120 Hz up; pictures drawn between two steps change no sound. This sets the speed of the only smoothing there is (tyres, section 4).

So what the menus and the race compute in one frame (section 9) is heard from the next frame on, and what an input handler triggers (0x477ec0 comes before the mixer: menu keys, BOOST_ON, BOOST_EMPTY) in the same frame.
The mixer also runs once more in the middle of a frame: right after pause all of the two pause menus (0x49ef89, 0x49f274), after a file screen has paused (0x4b3557) or resumed (0x4b3596) the sounds, and in the waiting loop of 0x474330.

**Emitter** (0x38 bytes, made by 0x472160): +0 position, +0x10 velocity m/s, +0x24 minimum distance (1.0), +0x28 maximum distance (50.0), +0x2c listener or 0, +0x30 first channel. Setters: 0x4723f0 position, 0x472410 velocity, 0x472450 (min, max), 0x4723e0 listener.
**Channel** (0xa0 bytes, 0x4731f0): +0 DirectSound buffer, +8 sample name, +0x4c flags, +0x54 state (0 to start, 1 playing, 2 stopped, 3 paused), +0x60 volume type, +0x68 wanted frequency, +0x6c frequency, +0x70 sample rate,
+0x78 priority (always 1.0), +0x7c wanted volume (balance included), +0x80 wanted pan (always 0), +0x88 final volume, +0x8c final pan, +0x94 emitter, +0x9c next. New channels are in state 2.
**Listener**: +0, +0x10, +0x20 the camera's three axis rows, +0x30 camera position, +0x40 **velocity of the camera's mounting** (its +0x54: the car's velocity for a camera on a car; EMU), +0x50 effect bits (section 8). Written by 0x4e4ba0 (from director_update 0x4e57a0) from the camera entity's matrix (+0x14).
There is one listener and one set of emitters per human, at least 1 (the demo, which has no human) and at most 2 (0x494180, 0x493c00).

### 2.1 Play, stop, pause
- 0x472250(emitter, bits) play: loop flag = bit 0; if bit 1, stop and rewind first; state = 0. One-shots use 2, engine, tyre and ambient loops 1. A sound played again while it sounds starts over (one voice per channel); with FR3AddOns it is rewound in every state, also paused (P:db20).
  Stop (0x472300) does nothing to a channel in state 0: a loop that is started and stopped within one pass still starts.
- 0x4733d0 stop: only from state 1; stops, rewinds, state 2.
- 0x4722c0 pause all: every channel not in state 2 -> 3, position kept. 0x4722e0 resume all: 3 -> 0, playing on from the same position (EMU: no rewind; FR3AddOns exempts resumed channels from its rewind, P:db60). A channel that was in state 0 also becomes 3 and then 0. Interface sounds
  that are sounding are paused too; new ones start normally. LIVE: in the pause menu all race channels are 3 while the interface sounds keep playing (they start after the pause).
- Pause all is not only the pause menu. Every caller (ASM; LIVE for the EXIT question: all race channels 3 while it is open, back to 0 / 1 after NO; the music goes on in all but the first row):

| pause all | resume all |
|---|---|
| pause menu 0x49ef30, network pause 0x49f1c0 | CONTINUE 0x49f080, 0x49f2b0 |
| the YES / NO question on the race end page (EXIT, RESTART ...: 0x4bd999, 0x4bd9de) and on the end of round page (0x4cc64c, 0x4cc68a) | answer NO (0x4bda3d, 0x4bda8d, 0x4cc6dd, 0x4cc75d) |
| a load / save screen (FILE.UI, 0x4b354d) opened while a session exists and is not paused; the interface sounds are resumed at once (0x51ce90) | when that screen closes (0x4b3591) |
| start of the reward sequences: 0x49c240 challenge, 0x49c2b0 competition, 0x49c2f0 round | round rewards finished (0x49af01, 0x49af44). After challenge and competition rewards there is no resume: the race stays silent until it is unloaded |
| end of round page, "continue" (0x49d1ec); leaving module 0x46 COMPETITION_RESULTS (0x49bfbd) or 0x48 END_OF_COMPETITION_SEQUENCE without a new rating (0x49c055); 0x49 -> DRIVER_RATING (0x49c081) | DRIVER_RATING (module 10) opened after a challenge (0x49bc86, 0x49bd2b) or after module 0x48 (0x49c022); leaving it (0x49b975) resumes and the reward sequence pauses again in the same frame |

### 2.2 Per frame
For every channel:
1. State 1 and not looping: ask the buffer; if it has ended, state 2.
2. States 2 and 3: skip.
3. frequency = wanted frequency; pan = wanted pan (0); volume = wanted volume * **master** (0x5906f4 = profile volume 4 "engine / effects"; **1.0** from the start of the program until a profile is chosen, `music-speech-movies.md` 1.2). Emitter has a listener: section 2.3.
4. Volume <= 0: a **playing** channel is stopped and rewound: a loop goes back to state 0, a one-shot to state 2 (lost). So a **loop that becomes inaudible starts again from its first frame** when it is heard again.
   A one-shot that has **not started yet** (state 0: triggered out of earshot, e.g. an AI crash 60 m away) stays in state 0 and **starts, at the volume of that moment, when the listener comes within its range**, however much later, unless the
   same voice of the ring was used again meanwhile (EMU: `audio-effects_mixer.py`, first case). A volume of 0 from the balance (crash type in mode 3) is part of its wanted volume and stays 0.
5. Else into the list (at most 512) with key 2 * volume * priority.

The list is sorted loudest first. The first N are played: volume, frequency and pan are sent if they changed, a channel in state 0 is started. A playing channel at rank N or later is stopped, rewound and set to state 0.
N is 16 in the exe (0x472d37); **64 with FR3AddOns** (LIVE), which in practice means no limit.

What the device gets:
- volume: `tab[trunc(volume * 255)]` in 1/100 dB; `tab[0] = -10000`, `tab[i] = trunc(clamp(-1000 * log2(255 / i), -10000, 0))`: **10 dB per halving** (linear gain = (i/255)^1.661). tab[1, 2, 4, 64, 128, 200, 254, 255] = -7994, -6994, -5994, -1994, -994, -350, -5, 0.
- pan p in -1..1: p >= 0: `-tab[trunc((1 - p) * 255)]` (left channel attenuated by that much), p < 0: `tab[trunc((1 + p) * 255)]` (right channel attenuated). The louder side is never raised; p = 0.5 is 10 dB down on the far side; |p| = 1 silences it.
- frequency in Hz (playback rate = frequency / sample rate). Limits at 0x8b1330: device minimum * 1.2 and maximum * 0.95 = **120 and 190000** (LIVE).

FR3AddOns (P:da70, at every start): a channel that is **started** (or resumed) while its buffer's frequency is below 1000 plays at its own sample rate (`PitchFloor`), and starting always begins at the first frame, except after a pause. This decides the pitch of all MISC sounds: their wanted frequency is never set (0, raised to 120 by 2.3; LIVE), so they
**play at their recorded pitch, without Doppler**. A later change of an engine channel's frequency is applied as computed.
What the buffers make of these calls: 2.5.

### 2.3 Distance, pan, Doppler (0x473f20)
d = |position - listener position|. d^2 >= max^2: volume 0. d = 0: full volume, pan 0 (EMU). If d > min: `volume *= clamp01((1 - (d - min) / (max - min))^2)` (full inside min).
pan = clamp(dot(direction to the sound, listener row 0), -1, 1): fully left or right at 90 degrees, no front/back difference.
Doppler: d0 = |(listener pos - listener vel) - (position - velocity)|; `frequency = clamp(trunc(((340 - (d - d0)) * 0.0029411765) * frequency), 120, 190000)`. This compares with one second ago using this frame's velocities, so it is not the exact radial speed.
| sound | min | max |
|---|---|---|
| car engine group (types 1..9) | 5 | 125 |
| tyres, impacts, pops, waste gate, boost | 1 | 50 |
| ambience | from the file | |
| interface | no listener: no distance, pan or Doppler | |

Split screen: every world sound exists once per human (emitter k has player k's listener) and all are mixed into the same stereo output.

### 2.4 Volume balance (`DATA\ASCII\VOLUMES.DAT`, 0x51d050 -> f32[4 modes][12] at 0x8f90f8, current mode 0x8f91c0)
Wanted volume = computed volume * balance[mode][type] (0x51d180). Set by 0x51d140, which also resets all interface channels to 1.0 * balance[UI].
| mode | when | crash 1 | engine 2 | secondary 3 | tyres 4 | ambient 5 | animated 6 | race music 7 | menu music 8 | replay 9 | speech 10 | UI 11 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 ATTRACT | demo race (0x49a1fd) | 0.5 | 0.85 | 0.85 | 0.875 | 0.9 | 1.0 | 0 | 1.0 | 0 | 0.5 | 1.0 |
| 2 INGAME | race loaded (0x49aa61) | 0.8 | 0.85 | 0.85 | 1.0 | 0.9 | 0.9 | 0.8 | 0 | 0 | 0.5 | 1.0 |
| 3 UI | boot; the race is over (0x49eed2, at once when the player's race ends); back in the menus | 0 | 0.2 | 0.25 | 0.2 | 0 | 0 | 0 | 0.45 | 0 | 0.5 | 1.0 |

The types are multiplied in whenever a volume is computed, i.e. every frame for engine, tyres and ambience: **behind the results screens the cars go on at 0.2 and the ambience is silent**. The pause menu does not change the mode.
Profile volumes (0x4a1670, defaults 0.7 each, 1.0 without a profile): 2 race music, 3 menu music, 4 engine / effects (= master of everything in this document, also of the interface sounds), 5 speech.
Race music plays at profile[2] * 0.8, menu music at profile[3] * 0.45 (always these two table cells), speech at profile[5] * balance[mode][10].

### 2.5 The sound buffers (Windows' side)
WIN = the code of dsound.dll and dsdmo.dll 10.0.19041.1 (x86, from Microsoft's symbol server) read and run. Windows Vista and later mix DirectSound buffers in this DLL; Windows XP did it in the kernel mixer, which was not looked at.
- **Rate conversion** (0x32a50): third-order interpolation through four frames, no low-pass filter: `y = ((c3 t + c2) t + c1) t + x1` with c1 = x2 - x0/3 - x1/2 - x3/6, c2 = (x0 + x2)/2 - x1, c3 = (x3 - x0)/6 + (x1 - x2)/2; samples / 32768, step = 1 / f32(output rate / frequency). Two silent frames come before the first start of a buffer. **The converter is never cleared** (CAudioSRC::Reset 0x2cc0 +0xc is the empty 0x2e5c0; Stop 0x63bd0, SetPosition 0x63b89 and Start 0x2ec80 move only the reading place):
  a buffer that starts again, from its first frame or after a pause, goes on from the last frames it had read, with the same phase. The DLL has a second converter with a filter (CAudioSRC_CMPT); it is used only until a device has three buffers (0x558bd, 0x59d25), so never here.
- **Levels** (0x3372e): a table in steps of 0.1 dB: n = clamp(trunc((level + 5) / 10), -964, -1), factor = floor(65536 * 10^(n / 200)) / 65535, 1 at level 0. Left = level - max(pan, 0), right = level + min(pan, 0) (0x34a5a); a mono sample goes to both sides at full level (0x71613).
- **A new level is reached in 4 ms**, in a straight line (0x64690); the first one of a buffer at once. A new frequency counts at once.
- Effects run on the sample's own frames, **before** rate conversion, level and pan (CEffectChain 0x4c8ac). Each start clears them and feeds them the 32 frames before the first one (0x4c93a); when a one-shot ends or the effect goes off, the tail is cut.
- **Blocks of 10 ms** (CSWVoice::Process 0x63700): a call counts from the next block on. In each block the converter works out how many frames it needs, `trunc(f32(step * frames) + phase + index) + 1` (0x65190), with index 0 in the first block of a buffer and
  -1 later, and adds up its phase in single precision. If the product is rounded up over a whole number, one frame of the sample is read and lost (44100 Hz at 48000 Hz: at the end of the first block). The weights of the four frames are products of three
  straight lines that go on from frame to frame (0x32c0f, mono), so the last bits depend on the place in the block. `original/device.rs` does the same.
- **A one-shot has ended** for the game (`GetStatus`, 0x585e0, 0x58480) as soon as the block is mixed in which its last frame is read (0x639a3 -> 0x58f60); the rest of the block is silence. The place of the blocks against the game's clock is chance.
- The sum is a float; Windows' audio engine limits it. The port cuts at full scale.

**Whole races, mixed by dsound.dll itself** (`probes/audio-effects_mix.py`): its own voices (CSWVoice, CAudioSRC, CSWFilter, CAudioSuperMix) run in the emulator and get the calls of moving races: DESC with six cars, bumps and countdown (46 s), JUNGC through
the tunnels with reverb going on and off (26 s), split screen on the first class' track (25 s). **The port's sum is equal in every bit** (`tests/audio-effects_mix.rs` keeps 8 s of JUNGC). When reverb is processed, ahead of the block, was read (0x4c8ac), the effect itself is dsdmo.dll's.

**Recorded** (`audio-effects_recording.py`): the original under Wine with the game standing still, FLORB, 13 to 16 loops, three times: the sum of the predicted voices leaves a rest of **-34 dB**; every voice above RMS 0.004 has the predicted level on both sides within 0.2 dB.
(Wine has its own converter and rounds levels a little differently; it has no reverb.)

## 3. Engine (0x4948d0, once per frame and car)

**Voice** of a car (0x4943f0, 0x1b0 bytes): one emitter per human with (5, 125); channels from the car's ENGSND record. For every `SOUND_INFO` of the record: types 1..5 from the car's bank, volume type 2; types 6..9 from GEN_ENG, volume type 3, **only for a human's car** (control 5 or 6).
All start at once as loops with volume 0 when the car is created. AI cars therefore have the five basic layers and rolling noise only, no whine, supercharger, turbo or skids (LIVE).
Which channels exist is fixed at creation, but the rules below read the control type every frame: when the AI takes over the player's car at the end of a race it keeps whine, turbo and skids and gets the AI's formulas.
Several cars with the same bank share the data, not the channels.

**ENGSND.DAT record** (0x51fe30, 0xec bytes): +0 BANK, +0x40 NAME, +0x80 ENGINE_PITCH_MODIFIER, +0x9c / +0xb0 / +0xc4 / +0xd8 the four values of CROSSFADE HIGH_LOAD_IN / HIGH_LOAD_OUT / LOW_LOAD_IN / LOW_LOAD_OUT, +0xe8 list of SOUND_INFO.
**SOUND_INFO** (0x2c): +0 type, +4 RPM_TO_HZ, +8 START_RPM, +0xc MAX_VOLUME, +0x14 EDIT_POINTS[4] (absent: 0, 0, 1, 1). The car's record is `CAR_SOUND_TYPE` = NAME (CARDATA +0x1a0).

**fade(x; a, b, c, d)** (0x520180): x < b: sin(pi/2 * clamp01((x - a)/(b - a))), 0 if b <= a; x < c: 1; x <= d: cos(pi/2 * clamp01((x - c)/(d - c))), 1 if d <= c; else 0. (An option squares the result; no caller uses it.)

Inputs: rpm = car +0xdc, speed = car +0xd4, top = car +0xd8 (top speed), gear = MODEL +0x11, load = MODEL +0x94 (smoothed engine load, `car-drivetrain.md`), thr = MODEL +0x30, MAX = ENGDATA +0x30 MAX_RPM.
r = clamp01(rpm / MAX), L = clamp01(load), AI = control type 1, OT = the mode is OVERTAKE (4) (counted as "no" while the race state is 4, front end), V(x) = fade(x; EDIT_POINTS) * MAX_VOLUME, xf(..) = fade(L; ..).
k = sample rate / START_RPM; **in neutral (gear 0) k *= max(0.95, L)**; k *= RPM_TO_HZ; f = trunc(k * rpm). P = pitch modifier.

| type | frequency | volume |
|---|---|---|
| 1 HIGH_LOADED | trunc(f * P) | V(r) * xf(HIGH_LOAD_IN); 0 if OT and AI |
| 2 HIGH_UNLOADED | trunc(f * P) | **V(r) at any load**; only for an AI car outside OT: * xf(HIGH_LOAD_OUT) |
| 3 LOW_LOADED | trunc(f * P) | V(r) * xf(LOW_LOAD_IN); 0 if OT and AI |
| 4 LOW_UNLOADED | trunc(f * P) | V(r); AI outside OT: * xf(LOW_LOAD_OUT) |
| 5 TICKOVER | trunc(trunc(k * R) * P), R = max(rpm, TICKOVER_RPM) | V(clamp01(R / MAX)) |
| 6 GEARBOX_WHINE | trunc(**f** / START_RPM * RPM_TO_HZ * w): the variable that held the rate holds f by then (0x494fe9; EMU), so the pitch goes with engine speed times axle speed | V(g) * g, g = clamp01(w / MAX) |
| 7 SUPERCHARGER | f | L * MAX_VOLUME * thr * (1 - r) |
| 8 TURBO | f + trunc(f * 0.5 * turbo * 0.00001), turbo = MODEL +0x58 (turbine speed) | MODEL +0x60 (pressure) / MAX_TURBO_PRESSURE * MAX_VOLUME (0 if that is 0) |
| 9 WIND_NOISE | f * trunc(1 + abs speed / 300) | abs speed / top * (1 - MODEL +0xe8 slipstream) * MAX_VOLUME; never exists, section 1 |

w = MODEL +0xac (driven axle rpm) * final drive * f32[SETUP + 0x14 + 4 * rows]: with the rows of GEARING_ARRAY this is the ratio of the **last but one** gear, whatever gear is engaged. The neutral factor gets into type 6 through f.
Then frequency is clamped to 100..50000, volume to 0..1, volume * balance (type 2 or 3) is set, and the emitter gets the car's position (+0x44) and velocity (+0x54). There is **no smoothing**: load and rpm carry it.
**Split screen**: the balance is multiplied in inside the loop over the listeners into the same variable (0x494e2f..0x494e37), so the second listener's engine channels get `volume * balance^2` (0.85 -> 0.7225 of the computed volume): the cars are
quieter by 2.3 dB for player 2 (ASM; LIVE: ratio 0.85 on every engine channel of both cars).
If the car's model is not visible (render object +0x70 bit 0 clear) all its engine channels get volume 0 and the emitter stays.

There is **no gear change sound**: the flag state +0x2e4 set by a change is only printed in a debug text (0x50941b). What is heard is the neutral factor, the load and the rpm drop.

## 4. Tyres (0x4951d0, called per car at the end of section 3)

Channels: SQUEAK etc. (types 1..4) only for human cars, SURFACE_x (5..14) for every car; volume type 4; one emitter **per type** (per human), min 1, max 50. Data: `:SOUND_INFO` of the FRONT tyre's record (inherited from the parent record if it has none), table +0x3c START_RPM[type], +0x78 VALUE[type][10].
curve(t, x) (0x522350): X = min(9, abs(9x)), i = min(8, trunc X), linear between VALUE[t][i] and [i + 1].

| type | sample | volume factor (0x59141c) | | type | sample | factor |
|---|---|---|---|---|---|---|
| 1 | SKID_GRAVEL | 0.5 | | 8 | KERB | 0.8 |
| 2 | SQUEAK | 1.0 | | 9 | MUD | 0.6 |
| 3 | SQUEAL | 1.0 | | 10 | SAND | 0.6 |
| 4 | SQUALL | 1.0 | | 11 | SNOW | 0.45 |
| 5 | CONCRETE | 0.8 | | 12 | TARMAC | 0.5 |
| 6 | GRASS | 0.6 | | 13 | WATER | 0.7 |
| 7 | GRAVEL | 0.6 | | 14 | WOOD | 0.7 |

Surface table 0x591458 (`skid / roll` type by surface id; skid 0 = all of 1..4 may sound):
0 INVALID 0/0, 1 DIRT_ALASKA 1/9, 2 GRAVEL_ALASKA 1/7, 3 SNOW_ALASKA 1/11, 4 SNOW_DRIVEABLE_ALASKA 1/11, 5 STREAM_ALASKA 1/13, 6 TARMAC_ALASKA 0/12, 7 WOOD_ALASKA 14/14, 8 CONCRETE_ENGLAND 0/5, 9 DIRT_ENGLAND 1/9, 10 GRASS_ENGLAND 1/6, 11 GRASS_GRIPPY_ENGLAND 1/6, 12 GRAVEL_ENGLAND 1/7, 13 LEAVES_ENGLAND 0/6, 14 TARMAC_ENGLAND 0/12, 15 TARMAC_MOTORWAY_ENGLAND 0/12, 16 DIRT_JAPAN 1/9, 17 GRASS_JAPAN 1/6, 18 TARMAC_JAPAN 0/12, 19 CONCRETE_OVAL 0/5, 20 GRASS_OVAL 1/6, 21 KERB_OVAL 0/8, 22 SAND_OVAL 1/10, 23 TARMAC_OVAL 0/12, 24 DIRT_PACIFIC 1/9, 25 GRASS_LONG_PACIFIC 1/6, 26 GRASS_SHORT_PACIFIC 1/6, 27 SAND_PACIFIC 1/10, 28 SAND_WET_PACIFIC 1/9, 29 SEA_BED_PACIFIC 1/13, 30 SEA_SHORE_PACIFIC 1/13, 31 STREAM_FAST_PACIFIC 1/13, 32 STREAM_PACIFIC 1/13, 33 TARMAC_PACIFIC 0/12, 34 WOOD_PACIFIC 0/14, 35 CONCRETE 0/5, 36 GRASS 1/6, 37 GRAVEL 1/7, 38 PAVING 0/12, 39 STONE 1/5, 40 STREAM 1/13, 41 TARMAC 0/12, 42 WATERFALL 1/13, 43 WOOD 0/14, 44 UNKNOWN 0/0.

```
sp = clamp01(|speed| / top); surface = 0
for wheel in 0..3:
    S = 0
    if wheel grounded:
        m = W.slip_percent * 0.01 if max(thr, brake, handbrake) > 0 else 0        # W+0xd8; MODEL +0x30, +0x34, +0x38
        S = clamp01(max(0, W.slip_angle, m)); surface = wheel.surface             # W+0xd4, radians
    if |MODEL.ve4| <= 2.0 or S <= 0.01: continue                                  # MODEL+0xe4; rolling noise needs slip too
    for t in 1..4  if skid[surface] in (0, t):  v = curve(t, S) * factor[t];  f = rate - trunc(START_RPM[t]) + trunc(S * 6000)
    for t == roll[surface]:                      v = curve(t, sp) * factor[t]; f = rate
    if v > 0: sum[t] += v; n[t]++; pos[t] += hub in world axes; F[t] = clamp(max(F[t], f), 100, 50000)
for t in 1..14 that has a channel:
    v = sum[t] / n[t]  (0, position 0, frequency 0 if n[t] == 0)
    if |speed| < 5 and thr < 0.25 and brake < 0.25: v = 0                         # 0x5134d0
    channel volume = 0.5 * (its present volume + v) * balance[tyres]              # present = +0x7c, i.e. with the balance already in it
    frequency = F[t]; emitter = car position + pos[t]/n[t], car velocity
```
The hub is the **last** node with the wheel's HUB name in the car model (0x495381: list of car +0x288, entry count - 1), that of the coarsest detail level, posed like the others (`render-cars.md` 3.1). It is not always where the first one is: F150 rear 15 cm further out.
The averaging runs once per **frame** (not per tick) and the present volume already contains the balance; at balance 1.0 a skid fades by half per frame. In split screen the second human's channel is fed with the first one's result (balance included) instead of v (ASM: the variable is reused): `c2 = 0.5 * (c2 + c1_new) * balance`.
WOOD_ALASKA (14/14) has no skid sound at all. Not visible car: tyre volumes 0.

## 5. One-shots at a place (0x493f80: sample id, position, velocity, volume)

MISC samples, volume type 1 (crash) for all of them, min 1 max 50, own pitch (2.2). Each sample has a ring of voices; a new hit takes the next one and restarts it. Ring sizes (0x49f610, n = clamp(cars in the race, 1, 3)): pops and cones 1; waste gates, HEAVY, LIGHT, MEDIUM n; BOOSTING n, only in the modes RACING_BOOST and RACELINE.
Ids: 1..5 EXHAUST_POP, 6 BOOSTING, 7..8 WASTE_GATE, 9..11 CONE, 12..13 HEAVY, 14..15 LIGHT, 16..17 MEDIUM. The variant is `first + (r % count)`, `rng = rng * 0x41c64e6d + 0x3039; r = (rng >> 16) & 0x7fff` (one draw of the game's generator 0x592620 per event, also when the sound is not audible or its sample is missing: it changes the following random numbers).

| event | who | condition | sample | volume | cooldown |
|---|---|---|---|---|---|
| car against car 0x507c40 | every pair | v = change of closing speed, state +0x2f4 == 0 | v < 3 LIGHT; v < 10 MEDIUM; else HEAVY | clamp01(v * 0.33333334); clamp(v * 0.1, 0.8, 1); 1 | +0x2f4 = 0.5 s |
| cone / prop against car 0x507c40 | car with control 5 only | the car's +0x2f4 == 0 | CONE 1..3 | clamp01(v * 0.1) | 0.2 s |
| wall 0x508010 | control 5 only | +0x2f4 == 0 | v < 1 LIGHT; v < 3 MEDIUM; else HEAVY | v; max(v * 0.33333334, 0.8); 1 | 0.5 s |
| waste gate 0x4dd3e0 | control 5, ASPIRATION TURBO | MODEL +0x5c < -0.7 * MAX_TURBO_PRESSURE, +0x2f0 == 0 | WASTE_GATE 1..2 | 1 | 1.0 s |
| backfire 0x4dd3e0 | control 5, model has exhaust flames | state +0x2e0 == 1, +0x2f8 == 0 | EXHAUST_POP 1..5 | 1 | 0.16666667 s |
| boost 0x4f3c40 (RACELINE), 0x4f40f0 (RACING_BOOST) | the player (RACING_BOOST: `control == 5` tested at 0x4f4128; RACELINE: only the player has a boost). **AI boosts are silent** | while the boost burns (car +0x1e4 != 0) | BOOSTING, looped; position and velocity follow the car; stopped when the burn ends | 1 | - |

v for car pairs is |(v1 - v2) . n| of the bodies at the contact, position = contact point, velocity = first body's (for a prop hit the prop's, so nearly 0). For car pairs only the first car's +0x2f4 is tested and set. For walls v = |velocity . n|. The three cooldowns count down by tick_dt in 0x4dd3e0, waste gate and backfire already in the tick that sets them; +0x2f4 is shared by all impacts of a car.
(HEAVY volumes are meant to be v/17 and v/5, but the clamp is inverted: always 1.)
No other sound belongs to the car: no horn, no landing, no gear change, no starter.

## 6. Ambience (entity type 13, sub types 1 REVERB_ZONE, 2 SAMPLE_ANIMATED, 3 SAMPLE_STATIC)

Only for tracks listed in SND_TRKS.DAT (46). Files `DATA\ASCII\SOUND\<group>\<track>\`. Emitters per human. **Volume 0 while that human's camera is of sub type 2 ARTIST_TRACK or 14 TRACK** (0x4dad70): silent under trackside cameras (intro, replay, demo).

**STATIC.DAT**: `:SOUND_EFFECT "sample" index, x, y, z, progress, volume, min, max, loop, play_type [n]`, index unused. Volume type 5, frequency = sample rate (so with Doppler).
- loop = 1: played as a loop from the creation of the track on (LIVE: also when a replay is loaded, whose first camera is a trackside one); every frame volume = volume * balance. (407 records)
- loop = 0 (256 records): one-shot, triggered when a human's car is just before the point: `0 < progress - car.progress(+0x68) < 0.001` (0x4daaf0); armed again when the condition is false. It plays from the start. While that player's camera is a trackside one it is not started, but counts as played (0x4daa60). The difference is not wrapped at the line. A fast frame can jump over the window (0.001 lap = 3 m on 3 km), then there is no sound.
  Split screen: the "armed" flag is shared by both players (0x4dbf60), the second player is looked at first (EMU), and the player outside the window clears it, so while exactly one player is inside, the sound is restarted every frame and is heard from the moment that player leaves the window. A pass with a tick updates the entities twice, at the end of the tick (0x49a7b6) and at the end of the pass (0x49a5fb), so there are two such restarts in it (LIVE, sound_calls.py). A director whose view is off (+0x108 = 0) starts nothing, and his listener stays where it was (0x4e57a0).
- play_type 1 always (242 of the 256), 2 every n-th lap (14 records, n = 2 or 3), 3 at random (none shipped; would draw from the game's generator): evaluated (0x4dab60) but **the result is ignored** (0x4dc00b compares a register with itself), so every pass plays. The lines are looked at from the last one of the file to the first.

**ANIMATED.DAT**: `:SOUND_EFFECT <TRACK_ANIMATING_OBJECT type>, "sample", volume, min, max`: a loop (whatever the file flag says) on **each** animated track object of that type; each frame the position is the object's matrix translation (+0x40), velocity 0 (never set). Volume type 6, frequency = sample rate (0x4db1a2; EMU), so the listener's own speed gives them Doppler. **A sample name that is missing from the bank does not stay silent**: the handle for "not found" (`[59070c]` = 15) is used without a check
(0x4db169 ignores the answer of 0x474880) and leads to sample 0 of bank 0, TYRE_SQUEAK of TYRES.SPC, the first bank that is loaded. LIVE on DESA: a tyre squeak at 22050 Hz flies in a loop with each C130, beside the real sound of the plane, which has
a line of its own. The same with the F15 of DESC and the trains of BAYAF and BAYB; the HELICOPTER of DESA has no object. No other shipped name is missing (but in the two tracks that are not in TRACKS.DAT).

## 7. Interface sounds (0x51ce00 play; 0x51ce20 the same but silent while a replay plays (0x524680 == 3); 0x51ce50 loop; 0x51ce70 stop)

`UI.spc`, volume 1.0 * balance (1.0) * master, centre, own rate, one voice per id.

| id | sample | used for |
|---|---|---|
| 1 | ACCEPT 1.01 s | Enter on an active item (default of 0x5918e0), START |
| 2 | BACK 1.04 s | ESC (0x5918dc), sub-page back |
| 3 | BOOST_EMPTY 1.50 s | boost key without charge |
| 4 | BOOST_ON 0.68 s | boost fired (RACING_BOOST; not RACELINE) |
| 5 | CLOCK 0.17 s | lap completed (`modes-standard.md`) |
| 6 | COUNTDOWN 0.66 s | 3, 2, 1: twice per digit, see below |
| 7 | GO 0.85 s | GO, third step |
| 8 | HORIZONTAL 0.14 s | left / right, every changed value |
| 9 | LOCKED 0.61 s stereo | refused Enter or ESC |
| 10 | NEGATIVE 0.89 s stereo | missed gate, penalty, bad token |
| 11 | POSITIVE 0.81 s | gate, overtake, target caught, token, cheat |
| 12 | RACE_ICON_ON 0.11 s | **never played** |
| 13 | RECHARGE 1.02 s | boosts refilled at the line |
| 14 | SLIDE 0.93 s | result lists coming in and going (0x530ea1..0x53157a) |
| 15 | TIMER_SLIDE 0.15 s | looped while the driver rating bar grows (0x4d0320), else stopped |
| 16 | VERTICAL 0.14 s | up / down, Enter on a value row |
| 17 | WARNING 0.79 s stereo | **never played** |

(12 and 17: all 63 + 16 + 3 calls of the play functions, the ids of `hud_item_set_sound` (6, 7, 14 only) and the two id variables 0x5918dc = 2 and 0x5918e0 = 0, 1, 9 were checked; no pointer to the play functions exists in the exe or its data.)

**Countdown.** Per item (3, 2, 1, GO): at 0 s speech (RACE_START_THREE, TWO, ONE, GO); 0.15 s: COUNTDOWN; 0.20 s: COUNTDOWN again, for GO: GO (timing and drawing: `race-flow.md`, `hud.md`). The second start cuts the first off after 0.05 s.

## 8. Reverb (FR3AddOns only; the exe's own switch 0x4e4c30 is an empty function)

`REVERB.DAT`: `:SOUND_EFFECT x, y, z, radius`. The **camera** (listener position, not the car) of a player within the radius (d <= r) of any zone switches the effect on for that player's listener, else off (0x4dc100: director -> camera +0x44, every step; EMU: a 1 m zone at the camera counts, one at the car does not). 46 files, 415 zones in 36 of them. It applies to every channel with that listener whose sample has flag 4: engine, tyres and MISC, **not** the ambience (flags 0..3) and not the interface.
When the effect changes, a sounding channel is stopped and started again without a rewind (P:bc30).
Effect: DirectX WavesReverb on the sample's own frames (2.5) with input gain -1 dB, reverb mix -8 dB, time 1500 ms, high-frequency ratio 0.3 (P:46058; EMU: these four reach SetAllParameters).

WIN, `SVerbMonoToMonoShort` (dsdmo.dll 0x11790, all numbers 15-bit integers; port: `original/reverb.rs`, equal in every bit at the six rates of the banks): four delay lines with a decay of 60 dB in 1.5 s, whose ends pass two pairs of all-pass filters (factor 0.618)
and go back damped. First delay 45 ms, each next one 1.189 times longer; 0.1155 of the sum of two of them is in the all-pass. **The dry sound does not stay at full level**: its factor is sqrt(1 - 10^(mix/10)) * 10^(gain/20) = 0.818, that is -1.75 dB, so a car also gets a little quieter in a tunnel.
Under Wine this effect is an empty function.

## 9. Order and life cycle
- Frame (0x49a530): input -> mixer 0x472a90 (also music and speech) -> gameplay and ticks -> ambience update (entity list 0xb) -> engine and tyres 0x4948d0.
- Loading a race (0x49f610 -> 0x51cc00): menu sounds and menu music are released, the race's banks are read, mode 2 after loading. All loops run from creation, so engines are heard during the intro cameras and the countdown (rpm from the start procedure).
- The loops of the track are heard one pass before the cars: they start with the volume of the file, without the balance (0x4da9e0), for the cameras with which the race
  is made (0x4eb5fb: those of the drivers, not yet those of the intro). A moving object still stands at the origin then. LIVE.
- The sounds of the menus are released right after that fade (0x51cbd6), those of a race when it is taken down (0x51cc50, also for RESTART and VIEW REPLAY): all channels are cut off, and there is silence
  while the next ones load. Only the announcer goes on.
- Leaving the front end (0x51cbd0 -> 0x474330): waits for a running announcement to end while the menu music volume falls from v to 0 at 1.0 per second; the game stands still meanwhile.
- Pause, questions, file and reward screens: 2.1. End of the race: mode 3 at once, sounds go on.
- Losing the window focus outside state 3 (behind the results) only stops the time (`race-flow.md` 7), it pauses no sound. **But Windows makes the effects silent as long as another window has the focus**: the buffers are made with the flags 0x400e0 or 0x402e0
  (0x473989, 0x4739a1, 0x473a3d; FR3AddOns leaves them), without DSBCAPS_GLOBALFOCUS (0x8000) and STICKYFOCUS (0x4000), and the window belongs to the device (SetCooperativeLevel, 0x472731). dsound.dll looks every 500 ms (0x39770, 0x2ccc1) which thread the window in front
  belongs to (0x398c8, 0x3924e) and sets the levels to 0 in the usual 4 ms (0x59990); the buffers go on. The announcer is heard on: dmime.dll makes its buffers with 0x480c0 / 0x480e0. Music and films too (UNVERIFIED: the default of DirectShow's renderer, not read).

## 10. Announcer
One announcement at a time: a new one cuts the old one off (0x51d5d0, 0x51d600). 0x51d600(id, force) is the in-race call: nothing during a replay (0x524680 == 3), and nothing in split screen (flow 3) unless force is set. 0x475d60 "still speaking" holds the countdown (`race-flow.md`). Volume: 2.4. No position, no reverb.
Folder by language 0x594c30: German (3) `SND\SPEECH\german`, all others `english`. `<folder>\<folder>.vpc`: u32 count, records of 0x80: name[0x40], file[0x40] without extension; the file is `<folder>\<file>.wav` (MS ADPCM). Table 0x590ef8 id -> name; English files:
3..58 CAR_* (every car): GEN12; 1 BOOST_EMPTY=BOO03, 2 BOOST_RECHARGED=BOO02, 59 DRAFT_1_DOWN=DRAF02, 60 DRAFT_2_DOWN=DRAF03, 61 DRAFT_3_DOWN=DRAF04, 62 DRAFT_4_DOWN=DRAF05, 63 DRAFT_INTRO=DRAF01, 64 DRAFT_PERFECT_DRAFT=DRAF09, 65 DRIVING_SKILLS_10_GATES=DS03, 66 DRIVING_SKILLS_15_GATES=DS04, 67 DRIVING_SKILLS_20_GATES=DS05, 68 DRIVING_SKILLS_25_GATES=DS06, 69 DRIVING_SKILLS_30_GATES=DS07, 70 DRIVING_SKILLS_35_GATES=DS08, 71 DRIVING_SKILLS_40_GATES=DS09, 72 DRIVING_SKILLS_45_GATES=DS10, 73 DRIVING_SKILLS_5_GATES=DS02, 74 DRIVING_SKILLS_50_GATES=DS11, 75 DRIVING_SKILLS_55_GATES=DS12, 76 DRIVING_SKILLS_INTRO=DS01, 77 DUEL_NEW_OPPONENTS=DU01, 78 DUEL_OPPONENT_BEATER=DU03, 79 DUEL_OPPONENTS_BEATEN=DU02, 80 ELIMINATED_3_AND_4=ELI20, 81 ELIMINATED_5_AND_6=ELI19, 82 ELIMINATED_YOU=ELI01, 83 END_OF_RACE_FINISH=EOR14, 84 END_OF_RACE_YOU_LOSE=EOR03, 85 END_OF_RACE_YOU_WIN=EOR02, 86 FR3_WELCOME=STA04, 87 GM_MISC_GOOD_START=MIS19, 88 GM_MISC_LAP_RECORD=MIS04, 89 GM_MISC_OUT_OF_TIME=MIS06, 90 GM_MISC_OVER_REVS=MIS21, 91 GM_MISC_SHORT_REVS=MIS20, 92 GM_MISC_SUPER_START=MIS18, 93 GM_MISC_TIME_EXTENSION=MIS02, 94 LAPS_TO_GO_2=EOL02, 95 LAPS_TO_GO_3=EOL03, 96 LAPS_TO_GO_4=EOL04, 97 LAPS_TO_GO_5=EOL05, 98 LAPS_TO_GO_6=EOL06, 99 LAPS_TO_GO_7=EOL07, 100 LAPS_TO_GO_8=EOL08, 101 LAPS_TO_GO_FINAL=EOL11, 102 RACE_START_GO=RS04, 103 RACE_START_ONE=RS03, 104 RACE_START_THREE=RS01, 105 RACE_START_TWO=RS02, 106 RACELINE_INTRO=RAC01, 107 RELAY_BAD_BATON=REL02, 108 RELAY_CHANGE_OVER=REL01, 109 RELAY_GOOD_BATON=REL03, 110 RELAY_PERFECT_BATON=REL04, 111 SECONDS_OUT_INTRO=SEC01, 112 TIME_ATTACK_1_LAP_LEFT=TIM03, 113 TIME_ATTACK_2_LAP_LEFT=TIM04, 114 TIME_ATTACK_3_LAP_LEFT=TIM05, 115 TIME_ATTACK_4_LAP_LEFT=TIM06, 116 TIME_ATTACK_5_LAP_LEFT=TIM07, 117 TIME_ATTACK_6_LAP_LEFT=TIM08, 118 TIME_ATTACK_7_LAP_LEFT=TIM09, 119 TIME_ATTACK_8_LAP_LEFT=TIM10, 120 TIME_ATTACK_DO_IT_IN_ONE=TIM01, 121 TRACK_CATEGORY_ARCTIC_BREEZE=TRA01, 122 TRACK_CATEGORY_ASUKA_BATTLE=TRA09, 123 TRACK_CATEGORY_COLONIAL_RUN=TRA16, 124 TRACK_CATEGORY_PACIFIC_DRIVE=TRA05, 125 TRACK_CATEGORY_RACEWAYS=TRA17, 126 TRACK_SELECTED=TRA20, 127 UI_CHALL_CHALLENGE_SELECTED=CHAL10, 128 UI_CHALL_CONCEPT=CHAL05, 129 UI_CHALL_FORD_CHALLENGE=CHAL01, 130 UI_CHALL_GENERATIONS=CHAL09, 131 UI_CHALL_GT=CHAL06, 132 UI_CHALL_MUSTANG=CHAL03, 133 UI_CHALL_SVT=CHAL08, 134 UI_CHALL_TBIRD=CHAL04, 135 UI_CHALL_TRUCK=CHAL07, 136 UI_COLL_BOOST=COLL12, 137 UI_COLL_CLASSIC=COLL13, 138 UI_COLL_COLLECTION_INTRO=COLL01, 139 UI_COLL_DRAFTING=COLL04, 140 UI_COLL_DRIVING_SKILLS=COLL09, 141 UI_COLL_DUEL=COLL06, 142 UI_COLL_ELIMINATION=COLL03, 143 UI_COLL_MODERN=COLL14, 144 UI_COLL_OFFROAD=COLL16, 145 UI_COLL_OVERTAKE=COLL11, 146 UI_COLL_PERFORMANCE=COLL15, 147 UI_COLL_RACING_LINE=COLL05, 148 UI_COLL_RELAY=COLL10, 149 UI_COLL_SECONDS_OUT=COLL07, 150 UI_COLL_STANDARD=COLL02, 151 UI_COLL_TIME_ATTACK=COLL08, 152 UI_COLL_VINTAGE=COLL17, 153 UI_COMP_BATTLE_OF_THE_COUPES=COMP18, 154 UI_COMP_CLASSIC_COMPETITION=COMP15, 155 UI_COMP_COMPETITION_INTRO=COMP01, 156 UI_COMP_DESIGN_CONCEPTS=COMP22, 157 UI_COMP_FIRST=COMP07, 158 UI_COMP_FOCUS_VERSUS_GT=COMP20, 159 UI_COMP_GLOBAL_GEARS=COMP28, 160 UI_COMP_GT_WORLD=COMP26, 161 UI_COMP_LOST=COMP06, 162 UI_COMP_MOVIE_CAR_CHASES=COMP13, 163 UI_COMP_OFFROAD_RUMBLINGS=COMP14, 164 UI_COMP_ORIGINAL_RACES=COMP21, 165 UI_COMP_RALLY_VERSUS_TRUCKS=COMP29, 166 UI_COMP_SECOND=COMP08, 167 UI_COMP_SIZE_MATTERS=COMP25, 168 UI_COMP_SPECIAL_VEHICLES_TEAM=COMP27, 169 UI_COMP_STOCK_CAR_CIRCUIT=COMP24, 170 UI_COMP_THIRD=COMP09, 171 UI_COMP_TRUCK_TRIALS=COMP16, 172 UI_MAIN_AUDIO=MAIN24, 173 UI_MAIN_CHALLENGE_INTRO=MAIN20, 174 UI_MAIN_CHANGE_PROFILE=MAIN07, 175 UI_MAIN_CHEAT_ACTIVATED=MAIN31, 176 UI_MAIN_COLLECTION_INTRO=MAIN21, 177 UI_MAIN_COMPETITION_INTRO=MAIN23, 178 UI_MAIN_CONTROLS=MAIN27, 179 UI_MAIN_CREDITS=MAIN28, 180 UI_MAIN_DISPLAY=MAIN25, 181 UI_MAIN_DRIVER_DETAILS=MAIN11, 182 UI_MAIN_EXIT=MAIN08, 183 UI_MAIN_GALLERY=MAIN16, 184 UI_MAIN_GAME=MAIN26, 185 UI_MAIN_MOVIES=MAIN18, 186 UI_MAIN_MULTIPLAYER=MAIN04, 187 UI_MAIN_MULTIPLAYER_INTRO=MAIN22, 188 UI_MAIN_NETWORK=MAIN10, 189 UI_MAIN_OPTIONS=MAIN06, 190 UI_MAIN_PICTURES=MAIN17, 191 UI_MAIN_PLAYER_1=MAIN29, 192 UI_MAIN_PLAYER_2=MAIN30, 193 UI_MAIN_PROFILES=MAIN19, 194 UI_MAIN_QUICK_RACE=MAIN02, 195 UI_MAIN_RECORDS=MAIN14, 196 UI_MAIN_SINGLE_PLAYER=MAIN03, 197 UI_MAIN_SPLIT_SCREEN=MAIN09, 198 UI_MAIN_STATISTICS=MAIN13, 199 UI_MAIN_SUMMARY=MAIN12, 200 UI_MAIN_TROPHIES=MAIN15, 201 UI_MAIN_XBOX_LIVE=MAIN05, 202 UI_MISC_LETS_RACE=GEN01, 203 UI_MISC_LOAD_FAILED=GEN11, 204 UI_MISC_LOAD_SUCCESS=GEN09, 205 UI_MISC_LOADING=GEN07, 206 UI_MISC_SAVE_FAILED=GEN10, 207 UI_MISC_SAVE_SUCCESS=GEN08, 208 UI_MISC_SAVING=GEN06, 209 UNLOCKED_CAR=UNL05, 210 UNLOCKED_CHALLENGE=UNL02, 211 UNLOCKED_COMPETITION=UNL03, 212 UNLOCKED_CUP=UNL10, 213 UNLOCKED_DR_TO_AMATEUR=UNL25, 214 UNLOCKED_DR_TO_EXPERT=UNL28, 215 UNLOCKED_DR_TO_LEGEND=UNL29, 216 UNLOCKED_DR_TO_PRO=UNL27, 217 UNLOCKED_DR_TO_SEMIPRO=UNL26, 218 UNLOCKED_LIVERY_PACK=UNL18, 219 UNLOCKED_MOVIE=UNL12, 220 UNLOCKED_PIC_PACK=UNL13, 221 UNLOCKED_RACE_TYPE=UNL06, 222 UNLOCKED_SHIELD=UNL08, 223 UNLOCKED_TOKEN=UNL09, 224 UNLOCKED_TRACK=UNL04, 225 UNLOCKED_TROPHY=UNL07.

Fixed choices (ASM): class chosen 0x51d6c0: 0x89, 0x8f, 0x90, 0x92, 0x98 for class 1..5; location 0x51d750: 0x79, 0x7d (nothing without FR3AddOns, LIVE patch at 0x51d734), 0x7b, 0x7a, 0x7d, 0x7c for location 1..6; challenge theme 1..7 0x51d7e0: 0x80, 0x82..0x87; new rating 0x51db30: 0xd5, 0xd9, 0xd8, 0xd6, 0xd7 for rating 2..6;
reward kinds 1..12 (0x51d890): 0xd1, 0xd2, 0xd3, 0xd4, 0xdd, 0xda, 0xdb, 0xdc, 0xde, 0xdf, 0xe0, 0xe1; mode intro 0x51d9c0: `modes-special.md` 1.7; one lap to go 0x51da40: 0x65; welcome 0x51dbb0: 0x56, and if the speech volume is above 0.7 it is first set to 0.5.

## 11. Test vectors
All in `probes/audio-effects_vectors.json` (made at the game's control word; the samples below are older, their frequencies can be 1 Hz higher): `volume_table` (256), `crossfade` (24), `engine` (60: record, rate, inputs -> frequency, volume), `tyre_curve` (98), `tyres` (25 whole cars, 4 wheels -> all channels), `spatial` (40). Samples:

| fade x | points | out |
|---|---|---|
| 0.49444 | [0.26, 0.5, 0.76, 0.85] | 0.999338 |
| 0.919342 | [0.03, 0.09, 0.65, 0.79] | 0.0 |
| 0.793694 | [0.0, 0.43, 0.45, 0.76] | 0.0 |
| 0.251638 | [0.0, 0.0, 0.14, 0.4] | 0.78104 |
| 0.595554 | [0.03, 0.03, 0.9, 0.95] | 1.0 |
| 0.031945 | [0.22, 0.38, 0.42, 0.94] | 0.0 |

| sound - listener | sound vel | listener vel | right row | min, max | volume, Hz in | volume, pan, Hz out |
|---|---|---|---|---|---|---|
| [3.42799, -2.027632, 2.330905] | [20.404184, 52.696499, -31.965776] | [59.415791, -8.136304, -11.393744] | [0.929199, 0.0, -0.369581] | 1.0, 50.0 | 0.376362, 15561 | [0.322882, 0.503569, 18975] |
| [23.416325, 22.098206, -91.995487] | [23.485039, -33.387039, 53.923069] | [-9.765246, 50.326839, 51.816925] | [0.966335, 0.0, -0.257286] | 34.5, 100.5 | 0.483712, 18411 | [0.001021, 0.475004, 20819] |
| [0.316202, -0.248276, -3.303404] | [-7.876473, -11.884562, 16.195696] | [-18.51214, 30.350945, 51.716537] | [-0.999284, 0.0, 0.037836] | 1.0, 50.0 | 0.120901, 1820 | [0.109687, -0.13251, 2090] |
| [0.584453, -4.19684, -14.04352] | [32.304546, 25.42239, 49.046677] | [-17.93811, 3.760354, 4.854671] | [-0.497441, 0.0, -0.867498] | 1.0, 50.0 | 0.140387, 14882 | [0.072988, 0.810697, 17775] |
| [28.628773, -1.618181, -50.196201] | [31.459167, -6.184086, 10.44418] | [12.528214, 18.763212, -5.812543] | [-0.993449, 0.0, 0.114273] | 5.0, 125.0 | 0.895319, 38917 | [0.280697, -0.591211, 40437] |
| [-3.786011, 2.062085, -1.81118] | [-29.262339, 48.749638, -3.115017] | [-14.114176, 22.275965, 3.862381] | [0.975444, 0.0, -0.22025] | 1.0, 50.0 | 0.760491, 26951 | [0.650662, -0.704452, 28753] |

| engine layer | rate, START, RPM_TO_HZ, MAX, points | pitch | rpm, MAX_RPM, load, gear, thr, control | Hz, volume (balance in) |
|---|---|---|---|---|
| LOW_UNLOADED [0.0, 0.0, 0.04, 0.56] | 22050, 6198.0, 1.0, 0.66, [0.22, 0.41, 0.4, 0.91] | 1.0 | 6158.303711, 9000.0, 0.324831, 0, 0.784871, 5 | 20813, 0.359381 |
| LOW_LOADED [0.04, 0.56, 1.0, 1.0] | 22050, 6198.0, 1.0, 0.8, [0.22, 0.41, 0.4, 0.91] | 1.0 | 6158.303711, 9000.0, 0.324831, 0, 0.784871, 5 | 20813, 0.330242 |
| HIGH_UNLOADED [0.0, 0.0, 0.03, 0.87] | 22050, 6198.0, 1.0, 0.69, [0.4, 0.91, 1.0, 1.0] | 1.0 | 6158.303711, 9000.0, 0.324831, 0, 0.784871, 5 | 20813, 0.450355 |
| HIGH_LOADED [0.03, 0.87, 1.0, 1.0] | 22050, 6198.0, 1.0, 0.8, [0.4, 0.91, 1.0, 1.0] | 1.0 | 6158.303711, 9000.0, 0.324831, 0, 0.784871, 5 | 20813, 0.273514 |
| LOW_UNLOADED [0.0, 0.0, 0.03, 0.87] | 44100, 5802.0, 0.95, 0.6, [0.14, 0.41, 0.4, 0.89] | 1.0 | 2854.152832, 7000.0, 0.170588, 0, 0.081737, 1 | 19579, 0.492434 |
| LOW_LOADED [0.03, 0.87, 1.0, 1.0] | 44100, 5802.0, 0.95, 0.65, [0.14, 0.41, 0.4, 0.89] | 1.0 | 2854.152832, 7000.0, 0.170588, 0, 0.081737, 1 | 19579, 0.143572 |
| HIGH_UNLOADED [0.0, 0.0, 0.03, 0.87] | 44100, 5802.0, 0.9, 0.6, [0.4, 0.69, 1.0, 1.0] | 1.0 | 2854.152832, 7000.0, 0.170588, 0, 0.081737, 1 | 18548, 0.02063 |
| HIGH_LOADED [0.04, 0.86, 1.0, 1.0] | 44100, 5402.0, 1.0, 0.9, [0.42, 0.91, 1.0, 1.0] | 1.01 | 5992.205566, 7000.0, 0.291593, 2, 0.96239, 5 | 49407, 0.349292 |
| TICKOVER  | 22050, 1599.0, 1.0, 0.85, [0.0, 0.0, 0.22, 0.41] | 0.98 | 2259.618652, 7000.0, 0.912567, 3, 0.857924, 1 | 30537, 0.476889 |
| SUPERCHARGER  | 22050, 4000.0, 1.0, 0.9, [0.0, 0.0, 1.0, 1.0] | 1.1 | -88.586792, 7000.0, 0.168714, 3, 0.146386, 5 | 120, 0.018894 |
| TICKOVER  | 22050, 2901.0, 1.0, 0.7, [0.0, 0.0, 0.16, 0.44] | 1.1 | -88.586792, 7000.0, 0.168714, 3, 0.146386, 5 | 10033, 0.593777 |

LIVE, JAPAF, 1 s after GO, camera at (55.9, 10.1, 358.0) facing +x, right row (-0.071, 0, -0.998): the opponent at (89.8, 8.4, 361.4), 19.4 m/s, HIGH_LOADED wanted 25365 Hz, 0.552 -> played 24142 Hz, 0.222, pan -0.168.

## 12. Not determined
- UNVERIFIED: DirectSound of Windows XP (kernel mixer) and the limiter of Windows' audio engine after the sum. It would act only above full scale: at profile volume 0.7 five races of one player stayed below 0.94, split screen on FLORB passed it in 0.1 % of the values, which the port cuts off. That a one-shot is cut at its end with the reverb on is read from dsound.dll, not heard.
- `SPEECHXX.VPC` and `SND\speech.vpc` are not read by the code found.
- 0x474d20 / 0x474c60 (distortion, echo of the exe) are never switched on; not specified. 0x474e00 (the exe's reverb) is what FR3AddOns replaces by WavesReverb (listener bit 4).
