# Input: devices, bindings, shaping, rebinding, rumble and force feedback

Scope: `controls\controls.c`, `controls\vibrate\vibrate.c`, `modules5\input\pc\*`, CTRLDATA curves, CTRLLERS database. Screens are in `ui-front.md` 7.4 to 7.8
(only their input semantics are here), menu key handling in `ui-engine.md` 7, the pedal ramps, gearbox and clutch in `car-drivetrain.md` 4 and 10,
the steering-angle filter in `car-tyres-suspension.md` 8, the XInput replacement in `addons-plugin.md` 9.
Evidence: asm at the given addresses; **[emu]** = `scripts/reference/probes/input-controls_vectors.py` on the race snapshot; **[live]** = `input-controls_live.py`
(real key presses, one main-loop pass at a time); **[pads]** = `input-controls_pads.py`, the original poll, bindings, rebinding and force call on a faked DirectInput device;
**[vectors]** = `input_vectors.py` and `input_controls_vectors.py`: random devices, profiles and passes through the original's polls, `0x4c9da0`, `0x4966e0`, vibration, device calls and race handlers, with the plugin's own XInput device,
keyboard hook and trigger hook; the port (`fr3-input`, `fr3_sim::controls`) equals all of it, see 10. All arithmetic f32 stores, x87 53 bit, truncating (`FPCW 0xe7f`).

## 1. Poll, once per main-loop pass

`0x477ec0`, called at 0x49a574 before vibration (0x497ed0), sound and gameflow, and before the simulation tick: keyboard 0x4781f0, mouse 0x47a4a0, pads 0x478800, then
idle seconds `[0x590784]` += frame time (set to 0 by any key change, button change or **any** axis change; **not** by the POV [pads]).
Without the window's focus DirectInput gives nothing (key states stay as they were) and the plugin's pads are at rest.
**Mouse** (0x47a4a0, between keyboard and pads; the plugin keeps it and only replaces the cursor position): nothing of the game is bound to it, and the mapping page ignores it (source 1). But its button events reach the hooks of player 1
(0x47aff0), even when SELECT or BACK has ended the pass for keys and pads. So **a click ends the demo** ([live], `input_live_mouse.py`) and the splash picture. Movement and clicks do not touch the idle time [live], [vectors].
If reading a pad fails, all pads after it are skipped in that pass too. While the CALIBRATION page is open pads are not polled at all (`[0x590790]` = 1).

### 1.1 Keyboard 0x4781f0 (DirectInput state, 256 bytes; now 0x8b3000, before 0x8b3100)

1. Modifier mask: left Alt (0x38) -> 0x200, left Ctrl (0x1d) -> 0x400, left Shift (0x2a) -> 0x800. Then **those three bytes are set to 0**: they never produce an
   event of their own and cannot be bound.
2. For DIK = 0..255 ascending, for each player index: exactly one of the four edge events, then event 0 "any":

| event | condition | value |
|---|---|---|
| 1 pressed | up -> down, that pass only | 1.0 |
| 2 released | down -> up, that pass only | 0 |
| 3 held | down and was down | 1.0 |
| 4 idle | up and was up | 0 |
| 0 any | always | 1 or 0 |

An event reaches a binding only if the binding's modifier mask is **equal** to the current one (0x47ab30; flag 0x1000 = any, unused). All bindings have mask 0, so
**while left Shift, left Ctrl or left Alt is down no key does anything**, in menus and in races: held keys stay as they were. [live] Up held, Shift_L down, Up released:
the throttle stays on; when Shift_L is released it goes off at once.
Harness artefact: under Wine a *right* Shift, Ctrl or Alt also sets the byte of the left one ([live] 0x2a + 0x36, 0x1d + 0x9d, 0x38 + 0xb8), so the default BOOST key is dead and right Shift mutes all keys there.
By the code (and with Windows' DirectInput, which reports only the right key; not run) right Ctrl boosts and right Shift and right Alt are ordinary keys. Implement that.

### 1.2 Consequence: one pass of delay

Accelerate, brake, handbrake, steering and look-behind are bound to *held* (3) and *idle* (4), not to press and release. So a key acts from the **second** pass on, and lets go
one pass after the release. Gears, change view, pause and boost start on *pressed* (1), in the same pass. [live], dt 0.0166 (word = MODEL+4 after the pass's poll):

| pass | Up pressed: word, acc, thr | Up released: word, acc, thr |
|---|---|---|
| 1 | 0x01, 0, 0 | 0x09, .66400, .66275 |
| 2 | 0x09, 0, 0 | 0x01, 0, .83137 |
| 3 | 0x09, .16600, .16471 | 0x01, 0, 0 |
| 4 | 0x09, .33200, .33333 | |

(The pass order is tick, next poll: the row's word is used by the next row's tick.) Period key: word 0xc1 in pass 1, gear changes in pass 2.
Boost on W: word 0x401 in pass 1 (the start routine runs in the next tick), 0x801 from pass 2, 0x801 in the release pass, 0x001 after it.

### 1.3 Pads 0x478800 (DIJOYSTATE2, per player slot, stride 0x354 at 0x8b3210)

Only slots attached by `0x4796e0(player, GUID)` (+0x348 = 1; +0x34c device has force feedback, +0x350 force feedback on). Every pass, events of type 0 for the eight axes with v in 0..1,
`n = (raw - min)/(max - min)`; for `1 - n` the quotient is stored as f32 before the subtraction [vectors]. min, max are the range the device reports once at start-up (DIPROP_RANGE, 0x478f80; 0, 0xffff if it reports none). Calibration does not change them, see 5.1:

| control id | axis | v |
|---|---|---|
| 0 | X | n |
| 1 | Y | 1 - n |
| 2 | Z | 1 - n |
| 3, 4 | RX, RY | n |
| 5 | RZ | 1 - n |
| 6, 7 | slider 1, 2 | 1 - n |
| 8 | POV: event 1, only when it changes, v = angle in hundredths of a degree (-1 centred) | |
| 9 | button 0..127: events 1, 2, 3, 4 as for keys | 1 or 0 |

The state of the pass before is 0 for a device that was never polled, so its first poll reports a POV event (-1 against 0) [vectors].
**Slots.** `0x4796e0` finds the device by GUID and **exchanges its whole slot with the player's**, state, "attached" flag and force included. If the new device was the other player's, he gets the old one, attached.
`0x4796e0(player, 0)` only clears the flag. A movie (0x430110) attaches the device in slot 0 to player 1, and it stays attached.

Order of a pass: axes 0..7, POV, buttons 0..127 [pads]. Buttons have the one-pass delay of 1.2. The POV has **only event 1**, for every new angle and also for the return to the centre (-1). A POV binding ignores its angle, and all POV actions
of a player share one slot (the last one bound stays), so a driving action put on the POV hardly works: accelerate, brake, steer, handbrake and look behind do nothing, change view fires on every change, boost sets 0x400 and never clears it [pads].

RX: the exe has a fault, in the pass in which RX changes it sends RZ's raw value for control 3 (0x4789cf). **FR3AddOns repairs it** (byte 0x4789d1 d8 -> d0), so the shipped game sends RX [pads, both ways]. Implement RX.
The plugin also replaces the pedal axis handler for XInput pads, see 3.

### 1.4 Event record (0x1c bytes, passed in EAX)

+0 player, +4 event 0..4, +8 source (0 keyboard, 2 pad), +0xc control id (pads), +0x10 key or button number, +0x14 value f32, +0x18 user data.
After any handler that rebinds (`[0x5907e8]` = 1) the rest of that key's handlers are skipped. 0x47bc10 stops all further events of the pass (used by menu select and back).
Other sets of bindings (all pushes in the exe were looked at), each a function that the event stack (0x477a90 push, 0x477aa0 push on top, 0x477b80 pop, which calls the functions left again) runs: car page 0x4ab170 = context 5, then Escape, Backspace, pad button 1 = back to the class page, C = livery; in a cup (`[0x591b18]` = 5) and in a network game (module 0x1d) only C, BACK stays the menu's;
track page 0x4c5620, the same without C (back pops the set at once: what follows in the pass is context 5's, and unlike BACK it does not end the pass); intro 0x4eb6a0: Return, pad button 0; movie 0x430110: Escape, Return, pad button 0; replay 0x5255c0: Escape pause, F1, F2;
cheat 0x49ffe0 while C is held on the main menu: arrows and the release of C; demo 0x499d90: hook of event 1 of player 1 (keys, buttons, POV, mouse buttons); splash 0x51cb70: the same hook for both players; title 0x4c3650: Return only (its handler 0x4c3780 is not SELECT); 0x4a3940: nothing.
Driver select (0x4b2e00) and competition details (0x4aee30) give C a handler of their own for the press. Without a caller: 0x490360, 0x499dd0, 0x499e70, 0x4a5360, the box 0x4b3320 with 0x4b33e0; 0x4f8d10 and 0x4b3bf0 bind nothing.
SELECT and BACK end the pass in every case, also when they are refused.
Capture: 0x47aa70(player, event, handler, user, pass_on) hooks all events of a type before the bindings; pass_on 0 swallows them.

## 2. Actions and handlers

Handler table 0x8d8a20 + action*0x14, five slots indexed by event (slot 0 is used **only** for pad axes, slots 1..4 for keys, buttons and POV, chosen when the binding is installed, 0x4963f0). Filled by 0x495ad0. Names 0x5916b0.

| id | name | axis | pressed | released | held | idle |
|---|---|---|---|---|---|---|
| 1 | ACCELERATOR | 496c80 | | | 496d20 | 496d70 |
| 2 | BRAKE | 496c80 | | | 496db0 | 496e00 |
| 3 | CHANGE_VIEW | | 4eba00 | | | |
| 4 | GEAR_DOWN | | 496a90 | | | 496ad0 |
| 5 | GEAR_UP | | 496b10 | | | 496b50 |
| 6 | HANDBRAKE | | | | 496e40 | 496e80 |
| 7 | LOOK_BEHIND | | | | 4eb970 | 4eb970 |
| 8 | STEER_LEFT | 497270 | | | 497300 | 497360 |
| 9 | STEER_RIGHT | 497270 | | | 4973a0 | 497400 |
| 10 | BOOST | | 497140 | | 4971c0 | 497180 |
| 11 | BACK | | 4a5450 | | | |
| 12 | CHEAT | | 49ff10 | 49ff80 | | |
| 13 | DOWN | 4a5870 | 4a5580 | | 4a5580 | |
| 14 | EXIT | | 49a7d0 (quits the program) | | | |
| 15 | LEFT | 4a57c0 | 4a5640 | | 4a5640 | |
| 16 | PAUSE | | 49ef00 | | | |
| 17 | RIGHT | 4a57c0 | 4a5700 | | 4a5700 | |
| 18 | SELECT | | 4a53f0 | | | |
| 19 | UP | 4a5870 | 4a54c0 | | 4a54c0 | |
| 20 | POV | | 496a40 | | 496a40 | |
| 21 | DEBUG_BORDER | | 4978c0 | | | |

Race handlers act only if the player's car exists and its control type (car+0x11c) is 5; after the finish or in an attract race keys do nothing.
POV 496a40: value 0 -> UP, 9000 -> RIGHT, 18000 -> DOWN, 27000 -> LEFT; diagonals nothing. DEBUG_BORDER toggles `[0x58c894]`, the safe-area frame (visible with the plugin, `addons-plugin.md`), in races too, on the press [live].
EXIT is bound to nothing.

### 2.1 Bindings (lists 0x8d8bf0 + context*4, built by 0x496090(context, action, device, control, key))

| action | 1: keyboard, player 1 | 2: keyboard, player 2 | 4: any other pad or wheel |
|---|---|---|---|
| ACCELERATOR | 0xc8 Up | 0x10 Q | Y axis (up) |
| BRAKE | 0xd0 Down | 0x1e A | Y axis (down) |
| STEER_LEFT / RIGHT | 0xcb / 0xcd Left / Right | 0x2c Z / 0x2d X | X axis |
| HANDBRAKE | 0x39 Space | 0x1f S | button 0 |
| LOOK_BEHIND | 0x0e Backspace | 0x0f Tab | button 1 |
| CHANGE_VIEW | 0x1c Return | 0x02 `1` | button 2 |
| BOOST | 0x9d right Ctrl | 0x11 W | button 4 |
| GEAR_UP | 0x34 `.` | 0x2f V | button 5 |
| GEAR_DOWN | 0x33 `,` | 0x2e C | button 6 |

Context 3, always active in a race for player 1's keyboard: **PAUSE = P (0x19) and Escape (0x01)**, DEBUG_BORDER = B (0x30). Context 5, menus: BACK Escape, SELECT Return, CHEAT C (0x2e), UP, DOWN, LEFT, RIGHT the arrows,
DEBUG_BORDER B; pad: BACK button 1, SELECT button 0, POV. No other key has any function: no W A S D driving, no numpad, no key to reset the car, mute or show a help text ([live] W, A, E: nothing).
(FR3AddOns adds the free-camera and radio keys of its own document.)

0x4969e0 (installed when a race view opens or closes its pause menu, 0x49f9c0): player 0 gets `mapping type` of the profile, with two humans player 1 his, then player 0 context 3.
All earlier bindings are dropped first. Menus: 0x4a53d0 installs context 5 for player `[0x5918e8]` (0 except on the controls pages of player 2).

A key holds **one** binding: binding it again replaces the earlier one (0x479b60). Lists are walked from the last entry added to the first (BOOST, STEER_RIGHT, STEER_LEFT, LOOK_BEHIND, HANDBRAKE, GEAR_UP, GEAR_DOWN, CHANGE_VIEW, BRAKE, ACCELERATOR);
a user mapping keeps that order. So with duplicate keys **the action with the lowest number wins**, and P, Escape and B always keep their fixed function even if the user put a driving action on them.
A user mapping that started from the pad preset has the order GEAR_DOWN, GEAR_UP, BOOST, CHANGE_VIEW, LOOK_BEHIND, HANDBRAKE, STEER_RIGHT, STEER_LEFT, BRAKE, ACCELERATOR (again the last one wins); one that started from a database entry (2.2, so every
XInput pad) is in ascending order, there **the action with the highest number wins** (0x496530) [vectors].
Bindings are per player: with two humans the same key may serve both, and P, Escape and B belong to player 0's keyboard.
[live] BRAKE and ACCELERATOR both on A: only the accelerator works. CHANGE_VIEW on P: P pauses, the view does not change.

### 2.2 Controller database `data\ascii\ctrllers\ctrllers.cdb` (0x51c760, parser 0x47bc30)

`BEGIN:<product id>-0-0-0,0,80,73,68,86,73,68` then `ACTION:CONTROL` lines, `END`. Controls `BUTTONn` (0 based), XAXIS YAXIS ZAXIS X_RAXIS Y_RAXIS Z_RAXIS SLIDER1 SLIDER2 = ids 0..7. The key is the DirectInput **product** GUID.
With mapping type 4 and a known device the entries replace context 4 (0x496100). Shipped: Thrustmaster Firestorm 3003384911, Wingman Precision 3255567469, Logitech Dual Action 3256222829, Formula GP 3255698541 (see the file). The plugin uses `fr3addons.cdb`, the same
plus product 1481199184 "XInput Controller": ACCELERATOR Z_RAXIS, BRAKE ZAXIS, steer XAXIS, HANDBRAKE 0, BOOST 1, LOOK_BEHIND 2, CHANGE_VIEW 3, GEAR_DOWN 4, GEAR_UP 5, PAUSE 7.

## 3. What the race handlers do (MODEL record as in `car-drivetrain.md` 2; `clamp01`)

| handler | effect |
|---|---|
| ACCELERATOR held 496fc0 | word \|= 8; accT(+14) = clamp01((v - 0.05)/((1 - 0.8) - 0.05)). First v = 1 if "pressure sensitive buttons" is off (0x4a12c0; the same in BRAKE held and both STEER held handlers); a key or button is always 1 anyway |
| ACCELERATOR idle 497040 | if word & 8: acc(+20) = 0, word &= ~8 |
| BRAKE held 497060 / idle 4970e0 | the same with bit 0x10, brkT(+18), brk(+24) |
| ACCELERATOR or BRAKE on an axis 496c80 | x = 2v - 1. x > 0: axis(+1c) = clamp01((x - 0.22)/((1 - 0.1) - 0.22)); x < 0: axis = -clamp01((-x - 0.22)/((1 - 0.01) - 0.22)); **x = 0 exactly: axis keeps its old value** |
| GEAR_UP 496b90 | only with manual gears (0x5126d0 = 0): word \|= 0x80, open clutch, tg(+b4) = 0. idle 496bc0: if the bit is still set and hold = 0: clear it, close clutch |
| GEAR_DOWN 496c00 / 496c30 | the same with 0x100 |
| HANDBRAKE 497100 / 497110 | word \|= 0x20, open clutch / if 0x20 and hold = 0: clear, close clutch |
| BOOST pressed 497140, held 4971c0, idle 497180 | word \|= 0x400 / word = (word & ~0xc00) \| 0x800 / word &= ~0xc00. The pedal step then calls the mode's start (0x497210), run (0x497250) or off (0x497230) routine each tick |
| open / close clutch 496c60 / 496c70 | word \|= 0x40 / &= ~0x40, both only when hold(+12) = 0 |
| STEER_LEFT held 497300 -> 4976c0 | word \|= 2; raw(+40) = v; input(+44) = -dpad(clamp01((v - 0.02)/(1 - 0.02))) |
| STEER_RIGHT held 4973a0 -> 4977c0 | word \|= 4; input = +dpad(...) |
| STEER idle 497360 -> 4977a0 / 497400 -> 4978a0 | raw = 0 always; if the own bit (2 / 4) is set: input = 0, clear it. (So with Left alone raw ends the pass at 0, with Right alone at 1 [live]. No reader of raw was found in the car model) |
| STEER on an axis 497270 | controller type 2: 497440; type 3 (steering wheel): 497590; type 1 (a pad axis while the profile says keyboard): nothing, only a debug assert |

Dead-zone globals: 0x591678 0.1, 0x59167c 0.22, 0x591680 0.22, 0x591684 0.01, 0x591688 0.8, 0x59168c 0.05, 0x591690 0.8, 0x591694 0.05, 0x591698 1, 0x59169c 0.02, 0x5916a0 1, 0x5916a4 0.1 (the plugin writes 0.02), 0x5916a8 1, 0x5916ac 0.01.

**XInput pads (plugin hook on 0x496c80, code at 0x7978c970 of the loaded plugin) [vectors].** For player 0 or 1, control 5, an axis event of control 5 (Z_RAXIS, right trigger) or 2 (ZAXIS, left trigger) from an XInput slot does this instead of the row above:
`f = clamp01((v - d)/(1 - d))` with d = 0x3d4ccccc (0.05 of the ini, converted with the game's truncating number mode; the plugin itself computes with SSE: single precision, to nearest); axis(+1c) = 0; control 5: accA(+28) = f; control 2: brkA(+2c) = f, whatever action the axis is bound to among accelerate and brake. Bits 8 and 0x10 stay clear, there is no ramp (`thr = max(axis, accA, acc)`, `car-drivetrain.md` 4), and both pedals work at once.
All other axes and devices go through the original handler.

**Both steering keys.** DIK 0xcb (Left) is handled before 0xcd (Right) and each sets the whole value, so with both held the higher scan code wins: **RIGHT**, for the arrows and also for Z / X.
Right released first [live]: -1 (its *released* pass), **0** (its idle handler runs after Left's held one), then -1. Left released first [pads]: +1 throughout, no gap.

**Steering curves** (record of the car's CONTROL type, CTRLDATA; second column only, `lerp10(T, 10*|x|)`: i = trunc, limited to 0..8, fraction limited to 0..1, so x = 0.9 already gives the last value):

| type | DPAD_INPUT | JOYPAD_PC_INPUT |
|---|---|---|
| OLD_ROAD, MODERN_ROAD | 0 .04 .10 .18 .28 .40 .54 .70 .85 1 | 0 .02 .06 .12 .20 .30 .43 .59 .78 1 |
| OFFROAD | 0 .05 .12 .20 .29 .40 .52 .66 .82 1 | 0 .04 .10 .18 .28 .40 .53 .68 .83 1 |
| TRACK, EXPERIMENT | 0 .04 .10 .18 .28 .40 .53 .68 .83 1 | 0 .03 .08 .15 .25 .37 .51 .66 .82 1 |

- Pad 0x497440: a = 2v - 1; raw = a; d = 0.1; a > d: u = (a - d)/(1 - d); a < -d: u = (a + d)/(1 - d); else 0. u limited to -1..1; input = sgn(u) * lerp10(JOYPAD_PC_INPUT, 10|u|), limited again.
- Wheel 0x497590: the same with d = 0.01 and no table: input = u. (The wheel's angle law and linearity: `car-tyres-suspension.md` 8.)
- A key gives +-1 at once; the visible ramp is the wheel-angle rate limit (STEERING_SPEED_ARRAY, return factor 4.5) there. Throttle and brake ramp by T*ACCELERATOR_SPEED and T*BRAKE_SPEED up, and drop to 0 at once.
- Quantisation (human cars): pedals 1/255, steering input 1/127, in the pedal step.

Profile settings that **have no effect on driving**: joystick dead zone (+180), joystick linearity (+188), wheel dead zone (+190), combine pedals (+160): their getters 0x4a1c00, 0x4a1ca0, 0x4a1d40, 0x4a1ad0 are called only by the settings pages. Effective are wheel linearity (+1a0), force feedback on (+170) and strength (+198), vibration (+168), pressure (+178).

### 3.1 Automatic, manual, reverse

`0x5126d0`: automatic if the profile's gear setting (+0e0) is not 0 or the car is AI. With the automatic both gear keys are dead. In manual, `,` from first goes to neutral, then reverse (range -1..max); from the grid the driver is in neutral and must press `.` himself.
The automatic takes reverse with the brake key at a standstill and exchanges the pedals in reverse or when rolling backwards faster than 2 m/s: `car-drivetrain.md` 4 and 10.

## 4. Test vectors [emu] (EXPERIMENT car, MODEL of the player)

| v | left 4976c0 | right 4977c0 |   | v | pad 497440 | wheel 497590 |
|---|---|---|---|---|---|---|
| 0.02 | 0 | 0 | | 0 | -1 | -1 |
| 0.1 | -0.0326530561 | 0.0326530561 | | 0.05 | -0.996326387 | -0.898989916 |
| 0.25 | -0.127755076 | 0.127755076 | | 0.1 | -0.813469291 | -0.797979772 |
| 0.5 | -0.387755007 | 0.387755007 | | 0.25 | -0.357755065 | -0.49494952 |
| 0.75 | -0.747346759 | 0.747346759 | | 0.4 | -0.0718367249 | -0.191919178 |
| 0.9 | -0.996530354 | 0.996530354 | | 0.45 | -0.0244898032 | -0.090909116 |
| 0.95, 1 | -1 | 1 | | 0.5 | 0 | 0 |
| | | | | 0.52 | 0.00612243731 | 0.0303029921 |
| | | | | 0.6 | 0.0718367547 | 0.191919237 |
| | | | | 0.8 | 0.498571396 | 0.595959604 |
| | | | | 0.95 | 0.996326387 | 0.898989916 |

This emulator run is with the plugin's dead zone 0.02 written to 0x5916a4 (as in the running game); compute with d = 0.1 only for the game without the plugin.

| v | accT, brkT | | x | 496ec0 (+) | 496f40 (-) | | axis v | MODEL+1c |
|---|---|---|---|---|---|---|---|---|
| 0.05 | 0 | | 0.21 | 0 | 0 | | 0 | -1 |
| 0.06 | 0.0666666552 | | 0.3 | 0.117647074 | 0.103896119 | | 0.25 | -0.363636345 |
| 0.1 | 0.333333343 | | 0.5 | 0.411764681 | 0.363636345 | | 0.4 | -0 |
| 0.125 | 0.5 | | 0.9 | 0.99999994 | 0.883116841 | | 0.5 | unchanged |
| 0.15 | 0.666666746 | | 0.95 | 1 | 0.948051929 | | 0.62 | 0.0294117797 |
| 0.19 | 0.933333337 | | 1 | 1 | 1 | | 0.75 | 0.411764681 |
| 0.2 .. 1 | 1 | | | | | | 0.95 | 0.99999994 |

## 5. Rebinding

User table 0x8d14f0 + slot*10000 + player*5000 + set*500, saved with the profile; count 0x8d8bd8 + slot*8 + player*4. One set per controller, 10 sets, the oldest index reused after 10. Set: +0 controller type, +4 device GUID[16],
+0x14 twenty entries of 0x18 bytes: device (0 keyboard, 2 pad), control id, key or button, POV angle f32, action, 0.

- 0x496920(player): the set whose type matches (keyboard: type 1 alone; else type and GUID), or -1.
- Mapping type (profile +1b4): choosing a controller sets 6 if a set exists, else 1 / 2 (keyboard, player 1 / 2), else 4 (0x49e3d0). Type 6 without a set falls back to 1 / 2 (0x496100).
- The rows of the page in its code (0x592048): ACCELERATOR, BOOST, BRAKE, STEER_LEFT, STEER_RIGHT, HANDBRAKE, CHANGE_VIEW, LOOK_BEHIND, GEAR_UP, GEAR_DOWN; the file places them in the order of `ui-front.md` 7.6.
- Capture 0x4c9d10 / 0x4c9da0 on the mapping page: every key press (event 1), button press, POV change, or axis whose value leaves its first reading by more than 0.1. The page does not check the source: with a pad selected a **keyboard key is stored in the pad's set** too, and works. No key is refused: **Escape, Return, P bind too** (Escape is shown as `???`); only left Shift, Ctrl, Alt give no event and the box stays.
  A modifier held while pressing is not stored. The rest of the keys of that pass goes to the menu again. The menu's bindings come back **before** the page names its player (0x4c9e73, 0x4c9e7a), so on the page of player 2 the pad that works the menu
  is that of player 1 after the first control of a visit, and that of player 2 after every further one [vectors].
- Stored are the event's words: value 1.0 with a key or button, the present value with an axis, the angle with a POV. Entries copied from a preset have 0 there; an axis copied from the database has an unset stack word as its key number, which nothing reads.
- Commit 0x4966e0: new set if none; if the mapping was not yet 6 the active preset (or database entry) is copied first (0x496530); then the action's entry is overwritten; mapping type = 6. An axis given to an action without axis handler (gears, handbrake, view, look, boost): sound 9 LOCKED, the action keeps its entry, the box closes.
  Fault of the original [pads]: if this refused axis is the very **first** change of a controller without a set, the preset has been copied and an index used up, but the set's type and GUID are not written, while the mapping type still becomes 6 (0x4c9f2f). The set is then not found:
  the keyboard preset (1 / 2) is installed until the controller is chosen again. The next accepted capture opens another set that holds **only that one action**.
- Conflict test 0x4ca100: two actions with the same device, control **and** number, control id >= 8, for POV also the same angle. So duplicate **pad buttons and POV** are refused on leaving; duplicate keys and duplicate axes are accepted (2.1 says what they do). (`ui-front.md` 7.6 says POV only; the code compares control >= 8, and buttons are control 9, 0x4ca22b.)
- Text of a row (0x4c9f50) [vectors]: `-` when the controller database has no control for the action; with the player's own bindings and no entry for the action the **last** of the 20 entries is shown (`?` when it is empty).
- PAUSE, BACK, SELECT cannot be changed.
- A stored controller that is missing when the main menu opens becomes the keyboard with its own user set or preset (0x4a1920). Player 1 is settled before player 2's device is attached (0x4a18a0), which changes what is left in the slots [vectors].

### 5.1 Calibration (0x479920 run [vectors]; the rest code only)

Opening the page (0x4a8d70) sets DIPROP_CALIBRATIONMODE to raw and stops the pad poll; each frame 0x479920 reads X Y Z RX RY RZ and keeps minimum, maximum and value; leaving restores the mode (0x479890).
YES (0x4a9040) calls 0x479a50(player, axis, min, max) for the six axes: **DIPROP_CALIBRATION** (property 0xb, not DIPROP_RANGE) with lower = min, centre = trunc((min + max)/2), upper = max; the current value passed on the stack is unused. The sliders are not calibrated.
DirectInput then maps raw to the reported range, piecewise linear on both sides of the centre; the game's own min and max stay as they were. Nothing is saved in the profile.

## 6. Rumble (vibrate.c)

Effects `data\ascii\vibrate\pc.dat`, table 0x8d8c74 + id*0xf4: +0 id, +0x44 step count (max 10), +0x48 i32[2] running per player, +0x50 total = max(delay + duration), steps of 0x10 at +0x54: motor (ignored), delay, strength, duration.
(File order: motor, delay, duration, strength.)

| id | name | delay | duration | strength | used by |
|---|---|---|---|---|---|
| 1 | SCOLLIDE | 0 | 0.5 | 0.5 | car contact v < 3; wall v < 1 |
| 2 | MCOLLIDE | 0 | 0.5 | 0.75 | car v < 10; wall v < 3 |
| 3 | HCOLLIDE | 0 | 0.75 | 1 | harder |
| 4, 5, 6 | SRUMBLE, MRUMBLE, HRUMBLE | 0.05 | 0.1 | 0.5, 0.75, 1 | surface, looped (0.15 s period) |
| 7 | GEAR_CHANGE | 0 | 0.1 | 1 | **never started** |
| 8 | HIGH_RPM | 0 | 0.1 | 0.75 | looped |
| 9 | SKID | 0 | 0.1 | 0.5 | looped |
| 10 | THUMP | 0 | 0.5 | 0.5 | suspension bottoms out by > 0.035 m |

BOOST_EMPTY and BOOST_RECHARGED are in the name table but not in the file. Ten records shared by both players (0x20 bytes: loop flag, player, remaining, total, scale 1.0, effect, next, previous).

**Start** 0x497db0(player, id, loop): nothing if the profile's vibration (+168) is off, in a replay (0x524680 = 3), if **that effect already runs for this player**, or if no record is free. New records go to the head of the list. The effect counts as running before a record is looked for, so one that found none cannot start again for that player until the race ends (0x497a50) [vectors].
**Stop a loop** 0x497e50. **Scale** 0x497eb0.

**Per pass** 0x497ed0, only in race state 3 and not paused: update the surface loops, out[player] = 0, then for each record from the newest: t = total - remaining; for each step with delay <= t < delay + duration: if **strength > out** then out = strength * scale
(compared before scaling); remaining -= frame time; if <= 0: loops restart with remaining = total, others end. Then 0x4984c0 sends out[player] to the device if it differs from the last value sent.
A pause sets the device to 0 but not that "last value": **an effect that goes on after the pause is not felt until the strength changes** [vectors].

**Triggers** (human, control 5):
- Collisions 0x507c40: car speed > 2 m/s (0x57bebc / 0x57bec0), v = impact speed as in `collision.md` 9; never in a replay. Only when state+0x2f4 = 0, which is then set to 0.5 (cars 0x507c40, walls 0x508010) or 0.2 s (props); it is one timer for sounds, rumble and THUMP.
  Car pair: only the **first** body's timer is tested and set, then both cars rumble, each if human and itself faster than 2 m/s. Props use the car limits 3 and 10; walls 1 and 3, v = |car velocity . wall normal|.
- THUMP 0x5082e0 (from 0x4ff653, once per car step if any wheel's suspension travel exceeds its maximum by > 0.035 m (0x4ff553), `[0x5948fc]`): only on tracks of the locations ALASKA (1) and PACIFIC (6), and when state+0x2f4 = 0; sets that to 0.5. No speed limit.
- Surface 0x498010, front wheels 0 and 1, each its own loop handle: wheel on the ground and SURFACE.RUMBLE (+0) > 0: loop that effect, scale = clamp01(ve4 * 0.04), for surfaces with SCALE_BUMPS (+9) != 0 first multiplied by lateral / half track width (0x4e8a40 = car+0x100 + car+0x104, **signed**, / track+0x28[segment]): with a negative lateral the scale is 0, those surfaces rumble only on the positive side of the track.
  A different effect replaces the loop, no contact ends it. RUMBLE by surface id 0..23: 0 4 4 5 4 6 0 4 0 5 4 4 6 0 0 0 4 5 0 0 4 5 5 0.
- HIGH_RPM, per tick 0x498280: scale = clamp01((rpm - 0.99*MAX_RPM)/(0.01*MAX_RPM)); > 0 loops, 0 stops.
- SKID, per tick, per wheel: gear < 3, wheel spin state (wheel+0x108) 1, 2 or 3 (0x4983fc: `JNC` to `JBE`, so 2 counts too), and (|speed| > 5 m/s or throttle >= 0.25 or brake >= 0.25) (0x5134d0): loop; the loop ends when the state or the gear changes, not when the last condition fails. Four handles, but one effect: when the wheel that owns the loop stops, the next skidding wheel starts it anew.

**Device** 0x4792e0(player, s): needs a device in the player's slot with force feedback and "force feedback on" (+0x350, which 0x479090 sets for every such device at the start): constant force of magnitude trunc(s * 10000), endless, updated in place and not limited (1.4 gives 13999 [pads]; the callers stay within 1). A lost device is acquired again and the effect restarted. With XInput both motors = trunc(65535 * min(1, |magnitude| / 10000)), so a wheel force of either direction shakes them (`addons-plugin.md`).
On/off 0x498510(player, on): pause and finish 0; resume, GO and race start 1, a human's car that is taken out or handed over (RELAY, race end) 0: stored flag, force 0, then device enabled = on and profile force feedback and controller type != keyboard and the player's car still has control 5 (or there is no car). **Force feedback OFF in CONTROLLER SETUP therefore also silences the rumble**; the VIBRATION value has no visible widget and stays 1.

Vectors [emu], strength per pass:
- MCOLLIDE, dt 1/60: 0.75 for 30 passes, then 0.
- SRUMBLE loop, scale 0.6, dt 1/60: 0 0 0 .3 .3 .3 .3 .3 .3, repeating every 9 passes.
- SKID loop, GEAR_CHANGE at pass 3: .5 .5 .5 1 1 1 1 1 1 .5 ...
- SCOLLIDE at pass 0, HCOLLIDE at 2, dt 0.1: .5 .5 1 1 1 1 1 1 1 1 0 0
- HIGH_RPM loop with scale 0.3, SKID loop started 2 passes later: 0.225 throughout (0.75 beats 0.5 unscaled, then is scaled).
- SCOLLIDE again at pass 2 while it runs: ignored (5 passes of 0.5 at dt 0.1).

## 7. Force feedback of a steering wheel (controller type 3 only)

Per tick for each human car in race state "running" (0x50c96c): 0x498280, 0x512d80 (collect), 0x5133e0 (send). Phys p, wheels i = 0 FL, 1 FR, 2 RL, 3 RR with W[i]; g[i] = on the ground; ve4 = MODEL+0xe4 (driven wheel speed, m/s).

`add(l, r)` 0x513320: not in a replay; F(+100) = clamp(F + (|l| > |r| ? l : r), -1, 1).

1. If (g0 or g1) and |ve4| > 1: f = sum over grounded front wheels of W.e4 * (W.dc < 0 ? -1 : 1); f *= 0.5; add(f, f).
2. If |ve4| > 2: m = max of W.d8 over grounded wheels, else m = 0. If m > 50 and |speed| > 1: add(max(W0.d8, W2.d8)*2*(g0 ? W0.c8 : 0), max(W1.d8, W3.d8)*2*(g1 ? -W1.c8 : 0)).
3. d = (g0 ? DRAG(surface of wheel 0) : 0) - (g1 ? DRAG(surface 1) : 0); f = -(|ve4|/100)*d; if |f| > 0.01: add(f, f).
4. Neutral only: f = sin(crank angle +0x90) * rpm / MAX_RPM; if |f| > 0.25: add(f, f).
5. Bumps: a_i = g_i ? |W_i.ec| : 0 for the front wheels; if |wheel travel speed (phys wheel +0xf0)| < 0.0001: a_i = 0 when a_i < T*0.5, then a_0 *= -20, a_1 *= 20; otherwise a_0 *= -15, a_1 *= 15.
   If the smaller SCALE_BUMPS of the two surfaces is not 0: both *= clamp01(|car+0x100 / half track width| * 3). add(a_0, a_1).

Send 0x5133e0: other types or control: F = 0. Else F = clamp(F, -1, 1) * strength (profile +198, default 0.666666) and 0x479210: sum += F, n += 1 (n is shared by all players); when 100 ms have passed since the last update: device force = -sum / n (magnitude * 10000), sum = n = 0. F = 0 after each tick. When the time stops (0x4f8ee0 with 0: pause, F7, focus) 0x4f8d50 adds a force of 0 for each human.

Vectors [emu] (the calls of add; |ve4| 20, speed 20, second gear, all wheels grounded): W.e4 = 0.4 both -> (0.4, 0.4); with W.dc = -1 -> (-0.4, -0.4); W.d8 = 80, W.c8 = 0.1 -> (16, -16); neutral, crank 1 rad, 3000 of 10000 rpm -> (0.25244, 0.25244);
W.ec = 0.02, travel speed 0 -> (-0.4, 0.4); travel speed 0.01 -> (-0.3, 0.3); W.ec = 0.004, travel 0 -> 0 (T = 0.0166); wheel 0 on surface 3, wheel 1 on 0 -> (-0.2, -0.2).
Accumulator from 0: add(.2, -.5) -> -0.5; add(.4, .1) -> -0.1; add(-.9, -.2) -> -1; add(1.5, 0) -> 0.5; add(.3, .3) -> 0.8.

## 8. Menus

Key repeat, focus and select are in `ui-engine.md` 7. Additions: the repeat timer runs only in the *held* event, and *pressed* resets it to 0.4 s; the select handler has only a *pressed* slot, so the "pressed" look ends with the button's own animation.
Axes (only if a binding uses them; no default menu binding does): move when v < 0.3 or v > 0.7, once, re-armed in between (0x4a57c0, 0x4a5870).
Pause: `0x49ef00` on P or Escape, from the intro on; ignored while already paused (session +0x50). In a network game (flow type 6) the key calls 0x49f1c0 instead: it opens the menu while the race runs on and the car turns into a ghost, see `multiplayer.md`. Resuming reinstalls the race bindings: a key released during the pause is cleared by its first idle event, one held is taken as held.

## 9. Not determined

- UNVERIFIED on real hardware: pads, wheels, rumble and force feedback were run with a faked device and with the plugin's code on a faked `XInputGetState`, in the emulator only.
- UNVERIFIED: right Ctrl, Shift and Alt on real Windows (1.1), read from the code; Wine's artefact hides it.
- UNVERIFIED at run time: what DirectInput makes of the calibration (5.1), the network pause (8).

## 10. The port against the original

`rust/crates/fr3-input/src/tests.rs`, `rust/crates/fr3-sim/tests/input.rs`; equal bit for bit, no differences:

| what | in the crate | larger runs |
|---|---|---|
| polls, bindings of all contexts, slots, XInput device, pad as keys, idle time, mouse, passes without focus, controllers of the profile at the main menu | 1920 passes, 4473 handler calls | 18720 passes, 48438 calls |
| mapping page: control caught, bindings after it | 624 passes, 456 calls | 6216 passes, 5052 calls |
| stored bindings, refusals, sets, conflicts; device and type choice; texts of the page | 1313 controls | 13118 controls |
| vibration, on / off, wheel force mean, device values | 2592 calls | 25272 calls |
| presets, handler table, names of all 256 keys and the pad controls, calibration page | all, 320 readings | |
| race handlers on the car model, two snapshots | 1492 calls | 14984 calls |
| keys to throttle by passes, boost word, Shift: the live rows of 1.1 and 1.2 (`fr3-input/tests/input_live.rs`, 5 decimals) | 3 scripts | |

Larger runs: `input_vectors.py --cases N --seed S --out DIR`, then `INPUT_VECTORS=DIR cargo test --release -p fr3-input`.
