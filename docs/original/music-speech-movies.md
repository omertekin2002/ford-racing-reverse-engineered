# Music, announcer and movies

Sources: code addresses of `game/fr3.exe`; LIVE = `probes/music-speech-movies_live.py` (the original with music and speech switched on; WMA and DirectMusic do not
play under this Wine, so the "play" calls were logged instead); EMU = `probes/music-speech-movies_vectors.py`; sample list = `probes/music-speech-movies_speech.py`; end of race = `probes/music-speech-movies_raceend.py`;
PORT = `probes/audio-music_vectors.py` (1757 calls of the functions below in random order, 40 fades, all lines, and 29192 calls and 450 fades from other seeds; the port gives the same); WIN = Windows' own DLLs, read, and run in the emulator (`probes/audio-music_windows.py`);
whole flow (pause, AUDIO page, RESTART, race end, replay, menus, demo) = `probes/music-speech-movies_flow.py`, marked FLOW.
What the player hears was therefore not recorded: levels below are the values the game gives to DirectShow / DirectMusic.

## 1. Volumes

### 1.1 The curve (0x4726c0, table `[0x8b1b40]`, i32[256], hundredths of a dB)

    table[0] = -10000;  table[i] = trunc(-1000 * log2(255 / i))  limited to [-10000, 0]     (i = 1..255; the lower limit is never reached)
    level(v) = table[trunc(v * 255)]          v = 0..1, amplitude = 10^(level / 2000)

Halving v is -10 dB, not -6 dB. The same table serves effects (`472a90`), music (`476fa0`), movies (`4277c0`) and speech. EMU, all 256 equal the formula:

| i | 1 | 2 | 25 | 51 | 80 | 89 | 114 | 127 | 142 | 178 | 204 | 254 | 255 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| level | -7994 | -6994 | -3350 | -2321 | -1672 | -1518 | -1161 | -1005 | -844 | -518 | -321 | -5 | 0 |

### 1.2 What each channel gets

Profile volume `p[k]` = f32 `[0x8d9a64 + slot*0x1dc + k*4]`, k = 2 race music, 3 menu music, 4 effects, 5 speech; all default 0.7 (`4a1670`; the getter gives 1.0 without a profile). Balance constants from `DATA/ASCII/VOLUMES.DAT` (0x51d050; f32
`[0x8f90f8 + mode*0x30 + type*4]`, mode 1 ATTRACT, 2 INGAME, 3 UI set by 0x51d140 in `[0x8f91c0]`, type 1 CAR_CRASH .. 6 ENVIRONMENT_ANIMATED, 7 MUSIC_INGAME, 8 MUSIC_FRONTEND, 9 MUSIC_REPLAY, 10 SPEECH, 11 UI):

| channel | v | default | level at default |
|---|---|---|---|
| race music, 0x51cf50 | p[2] * **0.8** (always the INGAME row) | 0.56 | i 142: -844 |
| menu music, 0x51cf90 | p[3] * **0.45** (always the UI row) | 0.315 | i 80: -1672 |
| speech, 0x51cfb0 | p[5] * SPEECH of the current mode (0.5 in all three) | 0.35 | i 89: -1518 **+ 1000** = -518 |
| movie sound, 0x4277a0 | p[4] (effects), no balance; boot movies 1.0 | 0.7 | i 178: -518 |

Speech always gets +1000 (0x476769): p = 1 gives -1005 + 1000 = -5, practically full level. LIVE: 0.315, 0.56, 0.35.

When they are applied:
- profile made current (0x4a0e80, slot 0..2): menu music and effects. **With no profile (-1) it changes nothing** (ASM 4a0e85, PORT): the 0.5 in 0x51cec0 and 0x51cf00 is never reached. So from the start of the program until
  DRIVER_SELECT the effects master `[5906f4]` is its initial **1.0** (START sounds louder than in the menus after it), and after a demo without a profile it stays that of slot 0. Only the start of the menu music (0x51d3b0)
  really uses 0.5 without a profile: 0.225 (LIVE), and then plays nothing.
  Selecting the profile does not change the speech or race music volume; 0x51cfe0 right after it does.
- 0x51cfe0 (profile chosen on DRIVER_SELECT, AUDIO page left): effects, speech and one music volume: race music if the race is running (session exists, its [+4]+0x44 and +0x1b4 not 0, race state 3 or 6: `49c960`), else menu music.
- AUDIO page, live while the bar moves (0x4a7d70): row 4 MENU MUSIC -> menu music volume at once (also in the pause menu, where the music is paused and the value is replaced when the page closes); row 1 ENGINE / EFFECTS -> effects at once. SPEECH and RACE MUSIC only when the page closes (FLOW, over a race: three bars one step down
  0.7 -> 0.6, nothing moves until Escape, then race music 0.48, speech 0.30).
- race music start and menu music start (2.3) set their own volume first.
- `51d200`, which would lower the music by 30 % while the announcer talks, is **dead code**: nothing calls it. No ducking. MUSIC_REPLAY and 0x51cf70 are never used either.

## 2. Music

### 2.1 Track lists

`SND/MUSIC/FRONTEND/FRONTEND.MPC` and `SND/MUSIC/INGAME/INGAME.MPC` (0x475640): u32 count, then 64-byte records, name at +0. File = `<dir>\<name>.WMA`.
**The count is larger than the file** (18 declared, 12 present; 41 declared, 29 present, the last one 1 byte short). The game reads `count` records into the same 64-byte buffer without checking, so every missing
record repeats the last name:

| list | n | order in the file | repeated |
|---|---|---|---|
| FRONTEND | 18 | BL_MENU1 BL_MENU2 PI_MENU1 PY_MENU1 FR2_MENU FSR_MENU BJ_MENU1 E6_MENU1 PH_MENU1 KZ_MENU1 TIRMENU1 TIRMENU2 | index 11..17 = TIRMENU2 (7 of 18) |
| INGAME | 41 | BL_RACE1 BL_RACE2 BL_RACE3 PI_RACE1 PI_RACE2 PY_RACE1 PY_RACE2 BJ_RACE1 BJ_RACE2 SB_RACE1 SB_RACE2 E6_RACE1 PH_RACE1 KZ_RACE1 PH_RACE2 E6_RACE2 KZ_RACE2 PI_RACE3 PI_RACE4 PY_RACE3 PI_RACE5 TIRRACE1 .. TIRRACE7 SB_RACE3 | index 28..40 = SB_RACE3 (13 of 41) |

LIVE: list lengths 18 and 41; entry 15 of FRONTEND opened `SND\MUSIC\FRONTEND\TIRMENU2.WMA`. The list memory (0x471f30) holds 16 entries = 128 bytes and
`playlist_add` does not check: 144 and 328 bytes are written. Nothing went wrong in any run; do not copy it.

### 2.2 Shuffle and order

Playlist `[0x8b0b20]`: array of {u32 mask, u32 handle (track index = bits 18..27)}, `[8b0b24]` n, `[8b0b2c]` cursor. Loading a list (0x51d370 front end, 0x51d330 race) clears it, adds all tracks, cursor 0, and shuffles (0x472040) with the engine's generator `[0x58f3d4]`:

    for i in 0..n:  s = s * 0x41C64E6D + 0x3039;  j = ((s >> 16) & 0x7FFF) % n;  swap(list[i], list[j])

`[0x58f3d4]` is seeded at start-up with the millisecond clock (0x42adc0; 0 -> 1) and is shared with visual effects, so the order differs every time.

Next track (0x4720d0): `c = cursor; cursor = (c + 1 < n) ? c + 1 : 0; play list[c]`: the list in order, then again from the start **without a new shuffle**.

| EMU: n, seed | order (track indices) |
|---|---|
| 18, 1 | 10 4 15 7 3 14 6 16 12 8 13 2 0 9 5 17 11 1 |
| 18, 123456 | 7 4 6 16 1 11 9 13 3 14 17 0 2 8 5 10 15 12 |
| 41, 1 | 28 0 35 22 1 34 13 39 17 37 31 16 23 9 40 36 4 21 14 12 30 6 32 29 27 3 38 18 11 20 19 24 15 8 10 5 7 2 25 33 26 |

seed after: 3535774167, 3248813934, 3040629214.

Lists are loaded (new shuffle, cursor 0):
- FRONTEND: once at start-up (0x51cba0 in 0x51c760), after every race is unloaded (0x49c360), at the end of a demo (0x49a2c0).
- INGAME: every time a race is created (0x51cc00 in 0x49f610): new race, restart, next cup round, demo, watching a replay.

### 2.3 Playing

A track is a DirectShow graph started from its beginning on a thread of its own (0x476ec0 -> 0x477030), once, no loop, no fade in, no cross-fade. When it ends (event 1, polled every mixer update, 0x4770f0) it is stopped and the callback starts the next one at the same volume.
Nothing shows the title of a track. `music_group` (profile +0x11c) has no widget and no effect on the choice.

| moment | music |
|---|---|
| boot, splash, boot movies, first START, DRIVER_SELECT after it | silence (no profile yet) |
| profile chosen on DRIVER_SELECT (0x49dbc0; used -> main menu, empty -> name entry) | menu volume, first / next FRONTEND track |
| all menus | plays on; changing screens does nothing |
| Escape on the main menu -> START, Enter back; CHANGE PROFILE -> DRIVER_SELECT | **plays on**, the profile stays active (LIVE: no stop, no new start). Only choosing a profile starts the next track |
| COMPETITION INTRO 0x43 / ROUND INTRO 0x42 opens (0x4cba63, 0x4cbe23) | stopped at once, stays silent until the race's music |
| a race is about to load (stage 0xd, 0x49a9ca) or a demo (0x49a126) | fade out, 2.4 |
| demo running (0x49a09f) | a fresh INGAME shuffle, entry 0, at the race volume **of profile slot 0**, whichever profile was active: the demo selects slot 0 (0x49a083, before the fade) and puts the old one back at its end. FLOW: 0.56 |
| race created, before the intro cameras (0x49aa66) | race volume, INGAME list entry 0. Runs through intro, countdown, race. |
| pause menu opens (0x49ef30; network 0x49f1c0) / closes with CONTINUE (0x49f080; 0x49f2b0) | paused / goes on at the same place (0x475930 / 0x475950), each just before the effects' pause all / resume all. Leaving to END RACE also resumes it first |
| RESTART and watching a replay (both stage 0x14 -> 0xa, 0x49b40a) | stopped at once, no fade; the race is created again: freshly shuffled INGAME list, entry 0, at race volume. FLOW, both: new order, cursor 1 |
| race finished or ended (0x49eeb0, stage 0x10, with the results) | menu volume and the **next INGAME track** starts at once (the list is still the race's). LIVE: same order, cursor 1 -> 2, volume 0.56 -> 0.315. The same at the end of a watched replay (FLOW) |
| race unloaded: back to menus, ERND/ENDC, rewards, next round (0x49c360) | stopped, loading screen, then a new FRONTEND shuffle starts (only with a profile). FLOW: 18 entries, cursor 1, 0.315 |
| demo ends (0x49a311) | stopped, loading screen, FRONTEND loaded and shuffled anew. The profile from before the demo was active: its **menu music starts on START** (LIVE: 0.315, cursor 1); no profile: silence (LIVE: cursor 0, 0.225) |

(0x475950 is `Run` on the DirectShow graph, which would also start a track again that was stopped before. It cannot happen: only the pause menus call it, and race music has not been stopped there.)

(0x49c101 would stop the music when the main menu is closed backwards, but only if a demo is running then, which does not happen.)

The YES / NO boxes on the results and round pages (0x4bd980, 0x4cc440), the reward sequences (0x49c240, 0x49c2b0, 0x49c2f0) and the file screens pause only the sound effects (0x4722c0 / 0x4722e0), **not the music**.

### 2.4 Fade out (0x474330)

Blocking loop before the loading screen, input dead, the last picture stays:

    V0 = music volume;  t = V0
    loop:  t = clamp(t - dt, 0, 1); set volume t; sleep 5 ms;   until t == 0 and the announcer is silent      (nothing at all if V0 = 0 and it is silent)
    stop the music; set volume V0

dt = real frame time 0x5879f4, measured after the subtraction, so the first step uses the last menu frame's. The effects mixer also runs in the loop.
So the volume number falls by 1.0 per second (0.315 -> 0 in 0.315 s at defaults) and the game **waits for the current announcer line** ("LET'S RACE" 1.13 s). It also runs when nothing plays. LIVE: 0.2661, 0.1831, 0.0962, 0.0247 at 0.08 s steps.

## 3. Announcer

### 3.1 Data

- Language id -> directory (0x594c30): 3 `german`, 0, 1, 2, 4, 5, 6 `english`. Loaded: `SND\SPEECH\<dir>\<dir>.vpc` (0x475a50), reloaded when the language screen is confirmed (0x49d306). All languages except German speak English.
  Not used by the exe: `DATA/ASCII/SPEECH.DAT`, `SND/speech.vpc`, `SND/SPEECHXX.VPC` (no reference).
- vpc: u32 count (227), then records of 128 bytes: enum name [64], wav stem [64] -> `SND\SPEECH\<dir>\<stem>.wav`, mono 44100 Hz MS ADPCM (block 128).
- Sample id = index in the exe's name table 0x590ef8, ids 1..0xe1; looked up by name (case-sensitive) in the vpc. The German table names the same stems.

### 3.2 Rules

- One line at a time. A new line **cuts off** the running one and starts at once (0x51d5d0: playing -> stop; play). No queue, no priorities, no random choice: one wav for each id.
- `speech_play` 0x51d5d0: always. Used by the menus.
- `speech_play_race` 0x51d600(id, force): nothing while a **replay** is being played (`524680` = 3); nothing in **split screen** (flow type 3) unless force = 1. Only the countdown has force = 1.
- HUD text items carry their line and their force flag (0x52d050: item +0x3c, +0; only the four countdown items set 1): it is spoken on the first frame the item is drawn (0x52d3fb).
- A line is not stopped by the pause menu, by a screen change or by the end of the race. Unloading the speech bank (race load, restart, race unload, language change; 0x51d540) only clears
  the bank's handle and does not stop it either (ASM; not heard). It is stopped by: another line, closing a help box (0x51d650), skipping the race intro (0x49ee98).
- The race's pre-race state waits until the line has ended (0x4ec92d) before the countdown. The fade in 2.4 waits as well.

### 3.3 Which line when

Menus (0x51d5d0). "accept" = at the moment of the key, before the exit animation.

| event | id, name |
|---|---|
| START screen shown, first time after boot only (`[591f70]`, 0x51dbb0); speech v is set to 0.5 first if it is above 0.7 (it is 1.0 then) | 56 FR3_WELCOME |
| main menu GAMEF, accept (0x4b44a0): QUICK RACE / SINGLE PLAYER / MULTIPLAYER / OPTIONS / CHANGE PROFILE / EXIT (with its question box, not at YES) | c2 / c4 / ba / bd / ae / b6 |
| MULTI (0x4b8bf0): split screen, only if help flag 4 is set (else the help box line below) / network | c5 / bc |
| FORD (0x4b3d30): competition / challenge / collection / driver details; the first three only if help flag 3 / 1 / 2 is set | 9b / 81 / 8a / b5 |
| help box shown on first entry: challenge / collection / competition / split screen | ad / b0 / b1 / bb |
| OPTS (0x4bc190), in the menus and in the pause menu: audio / controls / credits / display / game | ac / b2 / b3 / b4 / b8 |
| DRDET (0x4b2650): summary / records / trophies | c7 / c3 / c8 |
| PLAYR (0x4bd500): player 1 / player 2 | bf / c0 |
| class chosen (0x51d6c0): CLASSIC, MODERN, OFFROAD, PERFORMANCE, VINTAGE; plugin classes HIGH_PERFORMANCE, RALLY | 89 8f 90 92 98; 37 38 |
| car accepted (0x4ab103) | record +0x160 `:SPEECH_TYPE`; all of them (03..3a) are the same GEN12.wav |
| mode accepted on CMODE (0x4add20) | RULES.DAT `:SPEECH_TYPE`, modes 1..11: 96 88 8e 91 8d 8b 93 94 8c 95 97 |
| location chosen (0x51d750): ALASKA, ARENA (plugin), ENGLAND, JAPAN, OVAL, PACIFIC | 79 7d 7b 7a 7d 7c |
| track accepted (0x4c55da) | 7e |
| cup accepted on CMPSL (also after the "drop the cup" question) | COMP.DAT `:SPEECH_TYPE`: cups in file order a2 a3 9a ab a8 99 9f 9e a4 9c a5 a9 a7 a0 |
| challenge theme 1..7 (0x51d7e0) / challenge accepted | 80 82 83 84 85 86 87 / 7f |
| RACE on ROPT (0x4c328e); RACE on the network game screen (0x4b6202) | ca |
| reward shown, type 1..12 (0x51d890): car, challenge, competition, cup, mode, livery, movie, picture, shield, token, track, trophy | d1 d2 d3 d4 dd da db dc de df e0 e1 |
| driver rating reached 2..6 (0x51db30, race rule version) | d5 d9 d8 d6 d7 |
| ENDC shown, player's cup place 1 / 2 / 3 / 4..6 | 9d a6 aa a1 |
| results shown (0x4bdd..): modes 3 and 5 lost / otherwise (not for DNF, split screen, network) | 52 / 53 |
| results page 0 -> 1 (Enter; quick race, single player, network, also after a DNF): won / lost (lost: silent in a competition) | 55 / 54 |
| unlock cheat | af |

Race (0x51d600; details of the triggers in the documents named).

| event | id |
|---|---|
| race intro starts (0x51d9c0, always): modes 6 / 7 / 9 / 10, no other mode | 3f / 6a / 4c / 6f |
| countdown 3, 2, 1, GO (force = 1) | 68 69 67 66 |
| RACING, RACELINE: 1 lap to go (0x51da40; 2..8 to go say nothing) | 65 |
| boosts empty / recharged (modes-standard) | 1 / 2 |
| ELIMINATION: 5th and 6th out / 3rd and 4th out | 51 / 50 |
| DUEL: beaten list with 1 opponent / more; new opponents | 4e / 4f; 4d |
| DRAFTING: time extension | 5d |
| OVERTAKE, streak 4 8 12 16 20 24 | 41 43 45 47 4a 4b |
| DRIVING_SKILLS, streak 5 10 .. 55 | 49 41 42 43 44 45 46 47 48 4a 4b |
| RELAY: draft to swap / draft complete / automatic change | 6c / 6d / 6b |
| TIME ATTACK: 1..8 laps left | 70..77 |

LIVE (0x51d5d0 / 0x51d600 logged): START 56; SINGLE c4; help b1; cup a2; car 13; countdown 68 69 67 66 about 1 s of game time apart; QUICK c2.

Never spoken by the exe although recorded: 3b-3e, 40, 57-5c (super start 0x51dab0 has no caller; lap record, out of time), 5e-64, 6e, 78, b7, b9, be, c1, c6, c9, cb-d0 (save / load). Also 56 wavs that no table names (`car47`..`car92`, `car103`..`car112`).

### 3.4 Sample table (English; German has the same stems)

GEN12 1.18 s is the sample of **every** car, ids 03..3a. Lengths in seconds.

| id name wav s | | |
|---|---|---|
| 01 BOOST_EMPTY BOO03 1.01 | 72 TIME_ATTACK_3_LAP_LEFT TIM05 1.30 | ab UI_COMP_TRUCK_TRIALS COMP16 1.02 |
| 02 BOOST_RECHARGED BOO02 1.38 | 73 TIME_ATTACK_4_LAP_LEFT TIM06 1.35 | ac UI_MAIN_AUDIO MAIN24 0.58 |
| 3b DRAFT_1_DOWN DRAF02 0.87 | 74 TIME_ATTACK_5_LAP_LEFT TIM07 1.47 | ad UI_MAIN_CHALLENGE_INTRO MAIN20 9.97 |
| 3c DRAFT_2_DOWN DRAF03 0.67 | 75 TIME_ATTACK_6_LAP_LEFT TIM08 1.46 | ae UI_MAIN_CHANGE_PROFILE MAIN07 1.09 |
| 3d DRAFT_3_DOWN DRAF04 0.88 | 76 TIME_ATTACK_7_LAP_LEFT TIM09 1.52 | af UI_MAIN_CHEAT_ACTIVATED MAIN31 1.29 |
| 3e DRAFT_4_DOWN DRAF05 0.91 | 77 TIME_ATTACK_8_LAP_LEFT TIM10 1.22 | b0 UI_MAIN_COLLECTION_INTRO MAIN21 6.04 |
| 3f DRAFT_INTRO DRAF01 3.06 | 78 TIME_ATTACK_DO_IT_IN_ONE TIM01 1.25 | b1 UI_MAIN_COMPETITION_INTRO MAIN23 8.61 |
| 40 DRAFT_PERFECT_DRAFT DRAF09 1.07 | 79 TRACK_CATEGORY_ARCTIC_BREEZE TRA01 1.01 | b2 UI_MAIN_CONTROLS MAIN27 0.74 |
| 41 DRIVING_SKILLS_10_GATES DS03 0.52 | 7a TRACK_CATEGORY_ASUKA_BATTLE TRA09 1.05 | b3 UI_MAIN_CREDITS MAIN28 0.67 |
| 42 DRIVING_SKILLS_15_GATES DS04 0.95 | 7b TRACK_CATEGORY_COLONIAL_RUN TRA16 1.02 | b4 UI_MAIN_DISPLAY MAIN25 0.70 |
| 43 DRIVING_SKILLS_20_GATES DS05 0.87 | 7c TRACK_CATEGORY_PACIFIC_DRIVE TRA05 1.02 | b5 UI_MAIN_DRIVER_DETAILS MAIN11 1.27 |
| 44 DRIVING_SKILLS_25_GATES DS06 1.08 | 7d TRACK_CATEGORY_RACEWAYS TRA17 0.89 | b6 UI_MAIN_EXIT MAIN08 0.61 |
| 45 DRIVING_SKILLS_30_GATES DS07 1.32 | 7e TRACK_SELECTED TRA20 1.14 | b7 UI_MAIN_GALLERY MAIN16 0.78 |
| 46 DRIVING_SKILLS_35_GATES DS08 1.28 | 7f UI_CHALL_CHALLENGE_SELECTED CHAL10 1.29 | b8 UI_MAIN_GAME MAIN26 0.54 |
| 47 DRIVING_SKILLS_40_GATES DS09 1.25 | 80 UI_CHALL_CONCEPT CHAL05 0.78 | b9 UI_MAIN_MOVIES MAIN18 0.77 |
| 48 DRIVING_SKILLS_45_GATES DS10 1.26 | 81 UI_CHALL_FORD_CHALLENGE CHAL01 1.10 | ba UI_MAIN_MULTIPLAYER MAIN04 1.01 |
| 49 DRIVING_SKILLS_5_GATES DS02 1.09 | 82 UI_CHALL_GENERATIONS CHAL09 1.06 | bb UI_MAIN_MULTIPLAYER_INTRO MAIN22 5.62 |
| 4a DRIVING_SKILLS_50_GATES DS11 1.58 | 83 UI_CHALL_GT CHAL06 0.79 | bc UI_MAIN_NETWORK MAIN10 0.74 |
| 4b DRIVING_SKILLS_55_GATES DS12 1.02 | 84 UI_CHALL_MUSTANG CHAL03 0.92 | bd UI_MAIN_OPTIONS MAIN06 0.75 |
| 4c DRIVING_SKILLS_INTRO DS01 2.44 | 85 UI_CHALL_SVT CHAL08 0.89 | be UI_MAIN_PICTURES MAIN17 0.69 |
| 4d DUEL_NEW_OPPONENTS DU01 1.47 | 86 UI_CHALL_TBIRD CHAL04 0.87 | bf UI_MAIN_PLAYER_1 MAIN29 0.85 |
| 4e DUEL_OPPONENT_BEATER DU03 1.45 | 87 UI_CHALL_TRUCK CHAL07 0.66 | c0 UI_MAIN_PLAYER_2 MAIN30 0.91 |
| 4f DUEL_OPPONENTS_BEATEN DU02 1.46 | 88 UI_COLL_BOOST COLL12 0.65 | c1 UI_MAIN_PROFILES MAIN19 1.29 |
| 50 ELIMINATED_3_AND_4 ELI20 2.67 | 89 UI_COLL_CLASSIC COLL13 0.69 | c2 UI_MAIN_QUICK_RACE MAIN02 0.86 |
| 51 ELIMINATED_5_AND_6 ELI19 2.72 | 8a UI_COLL_COLLECTION_INTRO COLL01 1.30 | c3 UI_MAIN_RECORDS MAIN14 0.84 |
| 52 ELIMINATED_YOU ELI01 1.46 | 8b UI_COLL_DRAFTING COLL04 0.76 | c4 UI_MAIN_SINGLE_PLAYER MAIN03 1.05 |
| 53 END_OF_RACE_FINISH EOR14 0.76 | 8c UI_COLL_DRIVING_SKILLS COLL09 1.20 | c5 UI_MAIN_SPLIT_SCREEN MAIN09 1.02 |
| 54 END_OF_RACE_YOU_LOSE EOR03 1.24 | 8d UI_COLL_DUEL COLL06 0.53 | c6 UI_MAIN_STATISTICS MAIN13 0.98 |
| 55 END_OF_RACE_YOU_WIN EOR02 1.13 | 8e UI_COLL_ELIMINATION COLL03 0.92 | c7 UI_MAIN_SUMMARY MAIN12 0.71 |
| 56 FR3_WELCOME STA04 2.02 | 8f UI_COLL_MODERN COLL14 0.65 | c8 UI_MAIN_TROPHIES MAIN15 1.17 |
| 57 GM_MISC_GOOD_START MIS19 0.92 | 90 UI_COLL_OFFROAD COLL16 0.79 | c9 UI_MAIN_XBOX_LIVE MAIN05 1.14 |
| 58 GM_MISC_LAP_RECORD MIS04 1.36 | 91 UI_COLL_OVERTAKE COLL11 0.83 | ca UI_MISC_LETS_RACE GEN01 1.13 |
| 59 GM_MISC_OUT_OF_TIME MIS06 1.14 | 92 UI_COLL_PERFORMANCE COLL15 0.94 | cb UI_MISC_LOAD_FAILED GEN11 1.06 |
| 5a GM_MISC_OVER_REVS MIS21 0.96 | 93 UI_COLL_RACING_LINE COLL05 0.96 | cc UI_MISC_LOAD_SUCCESS GEN09 1.24 |
| 5b GM_MISC_SHORT_REVS MIS20 1.05 | 94 UI_COLL_RELAY COLL10 0.71 | cd UI_MISC_LOADING GEN07 0.72 |
| 5c GM_MISC_SUPER_START MIS18 1.16 | 95 UI_COLL_SECONDS_OUT COLL07 0.99 | ce UI_MISC_SAVE_FAILED GEN10 1.08 |
| 5d GM_MISC_TIME_EXTENSION MIS02 1.16 | 96 UI_COLL_STANDARD COLL02 0.81 | cf UI_MISC_SAVE_SUCCESS GEN08 1.18 |
| 5e LAPS_TO_GO_2 EOL02 1.09 | 97 UI_COLL_TIME_ATTACK COLL08 0.97 | d0 UI_MISC_SAVING GEN06 0.71 |
| 5f LAPS_TO_GO_3 EOL03 1.23 | 98 UI_COLL_VINTAGE COLL17 0.82 | d1 UNLOCKED_CAR UNL05 1.06 |
| 60 LAPS_TO_GO_4 EOL04 1.18 | 99 UI_COMP_BATTLE_OF_THE_COUPES COMP18 1.10 | d2 UNLOCKED_CHALLENGE UNL02 1.23 |
| 61 LAPS_TO_GO_5 EOL05 1.37 | 9a UI_COMP_CLASSIC_COMPETITION COMP15 1.45 | d3 UNLOCKED_COMPETITION UNL03 1.36 |
| 62 LAPS_TO_GO_6 EOL06 1.35 | 9b UI_COMP_COMPETITION_INTRO COMP01 1.32 | d4 UNLOCKED_CUP UNL10 1.15 |
| 63 LAPS_TO_GO_7 EOL07 1.34 | 9c UI_COMP_DESIGN_CONCEPTS COMP22 1.30 | d5 UNLOCKED_DR_TO_AMATEUR UNL25 2.23 |
| 64 LAPS_TO_GO_8 EOL08 1.19 | 9d UI_COMP_FIRST COMP07 2.05 | d6 UNLOCKED_DR_TO_EXPERT UNL28 2.26 |
| 65 LAPS_TO_GO_FINAL EOL11 1.03 | 9e UI_COMP_FOCUS_VERSUS_GT COMP20 1.62 | d7 UNLOCKED_DR_TO_LEGEND UNL29 2.62 |
| 66 RACE_START_GO RS04 0.56 | 9f UI_COMP_GLOBAL_GEARS COMP28 1.06 | d8 UNLOCKED_DR_TO_PRO UNL27 2.11 |
| 67 RACE_START_ONE RS03 0.65 | a0 UI_COMP_GT_WORLD COMP26 1.23 | d9 UNLOCKED_DR_TO_SEMIPRO UNL26 2.42 |
| 68 RACE_START_THREE RS01 0.70 | a1 UI_COMP_LOST COMP06 1.79 | da UNLOCKED_LIVERY_PACK UNL18 1.58 |
| 69 RACE_START_TWO RS02 0.65 | a2 UI_COMP_MOVIE_CAR_CHASES COMP13 1.45 | db UNLOCKED_MOVIE UNL12 1.24 |
| 6a RACELINE_INTRO RAC01 2.17 | a3 UI_COMP_OFFROAD_RUMBLINGS COMP14 1.32 | dc UNLOCKED_PIC_PACK UNL13 1.46 |
| 6b RELAY_BAD_BATON REL02 1.45 | a4 UI_COMP_ORIGINAL_RACES COMP21 1.23 | dd UNLOCKED_RACE_TYPE UNL06 1.33 |
| 6c RELAY_CHANGE_OVER REL01 2.09 | a5 UI_COMP_RALLY_VERSUS_TRUCKS COMP29 1.52 | de UNLOCKED_SHIELD UNL08 1.28 |
| 6d RELAY_GOOD_BATON REL03 1.49 | a6 UI_COMP_SECOND COMP08 1.90 | df UNLOCKED_TOKEN UNL09 1.17 |
| 6e RELAY_PERFECT_BATON REL04 1.44 | a7 UI_COMP_SIZE_MATTERS COMP25 1.19 | e0 UNLOCKED_TRACK UNL04 1.14 |
| 6f SECONDS_OUT_INTRO SEC01 4.20 | a8 UI_COMP_SPECIAL_VEHICLES_TEAM COMP27 1.52 | e1 UNLOCKED_TROPHY UNL07 1.20 |
| 70 TIME_ATTACK_1_LAP_LEFT TIM03 1.24 | a9 UI_COMP_STOCK_CAR_CIRCUIT COMP24 1.49 |  |
| 71 TIME_ATTACK_2_LAP_LEFT TIM04 1.21 | aa UI_COMP_THIRD COMP09 2.09 |  |

### 3.5 What is heard of a line (WIN)

Under Wine FR3AddOns.asi plays the lines itself through DirectSound (it replaces 0x475c80, 0x475d40, 0x475d60, 0x475da0); on Windows the exe's DirectMusic code runs, with the plugin only handing over the game's DirectSound device in
`InitAudio` (0x476095). The following is Windows. Read from dmime, dmsynth, dsound and msadp32 10.0.19041.1 with Microsoft's symbols; dmime and dmsynth of DirectX 9.0c (2004) have the same default rate and the same boost.

- **The announcer has 22050 Hz.** `InitAudio(.., DMUS_APATH_DYNAMIC_STEREO, 128 channels, all features, no parameters)`: without parameters the synthesizer mixes 22050 frames per second (0x5622). The files have 44100, so the pitch factor
  is exactly 2 and it takes **every second frame, without a filter** (what lies above 11 kHz folds down). Its buffer then goes through DirectSound's rate converter like any other (`audio-effects.md` 2.5).
- MS ADPCM: the usual arithmetic, prediction `(s1*c1 + s2*c2) >> 8` (rounds down), step at least 16. Cut to the length in `fact`.
- Loudness of each side: `(master + 600 - 415 + pan) / 10` in steps of 0.1 dB (toward 0, at most 0 dB), factor `trunc(4095 * 10^(n/200)) / 4096`. master = the level of 1.2 with its +1000; 600 = the synthesizer's boost; -415 = channel volume
  100 of 127; pan = -304 left, -297 right (position 64 of 127). So at the default 0.7: -63 steps, **-6.3 dB on both sides**, 1.0: -1.2 left, -1.1 right. Every sample is `((s * factor) >> 13) * 2` in 16 bits.
- A voice starts and ends within 88 frames (4 ms), 22 steps of volume in a straight line.
- The synthesizer is ahead of the write cursor by L = 55 ms (`CDirectSoundSink` +0x630, registry "DirectMusic latency") + the time between two passes of its thread (0x510d0a38..0x510d0ab7: at least 11 ms, 14 ms from the table
  0x51088bc0 for the usual 10 to 12 ms; 24 ms if the play cursor of the system jumps by 10 ms now and then) + up to 20 ms after the thread was late. The port takes **L = 69 ms**.
- `Stop` for everything (dmime 0x7730a1ce) ends the line at T = max(now + L, E) and sets E = T + 60 ms (`ResetAllControllers`, 0x7730aa08; `GetLatency` 0x7730696d never gives less than E). `PlaySegment` with time 0 starts at
  `GetQueueTime` = E. 0x476340 stops once before each line, and 0x51d5d0 / 0x51d600 stop once more if a line is being heard. So **a line starts 129 ms after the call, one that cuts off another 189 ms**, and the old line ends
  69 ms after the call. A line called before the last one has started takes its place and starts 60 ms later than that one would have (or after 129 ms). 0x51d650 and 0x49eea3 (help box, skipped intro) count as stops too. Before the
  first line of all nothing is stopped (0x476700 tests +0x10).
- **The end of a line stops everything once more.** The game asks for notifications of the kind segment (0x4760cf), and every step of the mixer (0x472d20 -> 0x475da0 -> 0x476270) takes them out: for SEGEND, a line that
  has ended by itself, it calls `Stop` for everything (0x476327), at most once in a step. So a line called less than 60 ms after the end of the one before starts up to 60 ms later, one called right behind that `Stop` 189 ms after the call. And
  DirectMusic's thread delivers the message only in its next pass, up to 10 ms after the end (0x77306748; the wait 0x77305d3b), while `IsPlaying` is false from the end on: a line called in between, or in the last 69 ms of the one before (`FlushMainEventQueues`
  0x773083b6 only drops what lies at the time of the stop or later), is stopped at the time at which it starts and is **never heard**. That can hit THREE after the intro line of SECONDS_OUT, DRAFTING and, in German, RACELINE and
  DRIVING_SKILLS, whose countdown waits for the end of the line. The port has the thread look at every multiple of 10 ms of the announcer's clock. The game's code and the queue of dmime.dll together: `probes/audio-music_ends.py`;
  not observed on a running Windows.
- `IsPlaying` (0x475d60, dmime 0x7730ba90) compares with the time that is heard: it is **false until the line starts**, then true for `trunc(frames / 44100 / 60 * 120 * 768)` ticks of 1/1536 s (0x4767f0).

## 4. Movies

### 4.1 Files

All pictures are **greyscale** but for traces of colour in `comp` (pictures 102 to 137: U and V up to 3 steps off 128 in at most 790 samples of a picture; all other files have
U = V = 128 everywhere). Codecs: `empire25` and `razor25`, which are the same file twice, are WMV3 (main profile, 8 intra pictures, every Y = 17), **all others are WMV1**. The sound is
WMA 2: 48 kbit/s in `comp`, `round`, `sting`, 96 kbit/s in the two black ones; the 41 music files are WMA 2 too, 64 to 320 kbit/s, 7 of them with 48000 Hz, the others 44100 Hz.
`fr3-video` decodes all of them; its pictures equal ffmpeg's bit for bit (`probes/video_vectors.py compare`).

| file in ANIMS | size | frames, picture length s (sound s) | header length s | sound | used |
|---|---|---|---|---|---|
| EUROPEAN/empire25, razor25 | 640x480, 25 fps | 8, 0.32 (0.33) | 0.365 | silent | boot, both only black |
| EUROPEAN/intro25 | 256x256, 25 fps | 84, **3.36** | 6.07 | none | boot: a waving chequered flag |
| UI/comp | 288x384, 29.92 fps | 233, **7.76** (7.80) | 11.474 | stereo 44.1 kHz | COMPETITION INTRO: race scenes, then the cup |
| UI/round | 288x384, 29.92 fps | 169, **5.63** (5.67) | 9.233 | stereo 44.1 kHz | ROUND INTRO: racing |
| UI/sting, stinga, stingb | 640x480, 30 fps | 101, 141, 144: 3.37, 4.70, 4.80 | 7.3, 7.4, 7.5 | sting only | **never used** (no reference in exe, UI files or data) |

**Do not use the length in the file header** (what players and ffprobe show): except for the two black ones it is 2.7 to 4 s longer than the content. Measured from the packets' times: no picture or sound sample exists after the lengths
in the third column. The game does not read any length; it waits for EC_COMPLETE (when that comes: 4.2).
**The sound with Microsoft's decoder** is known from recordings of it on Windows (the test data of Wine, `probes/video_microsoft.py`; that decoder is a later version of the same component): it drops
the first two frames of the stream (4096 samples here), the next sample has the time of the first packet (0; 40 ms in the black films) and is the first sample that was encoded. It gives **16 bits**:
ffmpeg's values rounded to the nearest step (14290 of 14336 values; the others lie halfway between two). So `fr3-video` gives multiples of 1/32768 and limits them to the 16-bit range *before* any volume
(some music goes up to 1.6 times full scale before that). That the version of 2004 also gave 16 bits for these files is Microsoft's documented default, not observed.

`getkey.dll` (`create_wmv_graph(graph, path, sound on, 32 or 16 bits)` at 100014bd, `clean_up`) only builds the DirectShow graph and carries the WM reader key: WM ASF reader -> DMO wrapper with Microsoft's
video decoder {82D353DF-90BD-4382-8BC2-3F6192B76E34} -> sample grabber (RGB32 or RGB565) -> **null renderer** (C1F400A4); the sound pin, if wanted, is rendered by default filters. The exe asks for 32 bits when
texture format 10 (`[63a060]`) is X8R8G8B8 (0x426903), which it is (snapshot: 0x16); 16 bits only if the card has no such textures. `moviesys.dll` is not referenced by the exe.

### 4.2 Player `42ffb0(path, skippable)`

    open "<path>.wmv" (0x426410); if skippable push key set "INTRO EVENTS"
    while playing: read input; dt; copy the newest decoded frame to a texture (0x426e80); begin scene;
                   draw it over the whole screen (0,0)-(W,H), the whole frame, any aspect, white, bilinear, clamp; end scene;
                   call the overlay callback [58f67c] (4301b0) if set; present
    if skipped: t = 0; do { draw the last frame, no overlay, with grey level trunc(255 * (1 - t/0.25)), sound volume * (1 - t/0.25); t += dt } while t <= 0.25;  clear to black; present
    free everything; idle timer = 0

- Skip keys (0x430110): **Escape, Enter** and pad button 0. No other key, no mouse. The first press ends the film; keys act on press.
- End: at the end of the stream (EC_COMPLETE), no fade, no black frame (the last picture stays until the next screen draws), no loop. Everything else in the game stands still: these are blocking calls.
- The film is never letterboxed: 288x384 is stretched to the full window (plugin setting Backgrounds=stretch keeps it so).
- A decoded frame stays until the next one: no blending.
- **Every picture is shown one early**: the picture n+1 from the time of picture n on. The game copies what the sample grabber holds (GetCurrentBuffer, 0x426e80), and the grabber sits in front of the null renderer,
  which keeps each picture until its time has come (Microsoft's description of the filter); then the next one is decoded and passes the grabber at once. So picture 0 is seen at most before the clock starts.
  From the graph in `getkey.dll` and Microsoft's documentation, not watched. `fr3_video::Player` does this.
- **EC_COMPLETE** comes when the picture and the sound have ended. A DirectShow renderer signals its end at the end of the last sample, but at once if that is less than 50 ms away (`CBaseRenderer::SendEndOfStream` in Microsoft's
  published base classes). The last picture lasts 33 or 40 ms, so the pictures end at the *time* of the last one: intro25 lasts 3.32 s, comp 7.80 s and round 5.67 s (their sound is longer).
- The quad (0x4274a0): vertices at (0,0) to (W,H) without a half-pixel shift (Direct3D 9: pixel centres at whole numbers), texture 0 to w/tw across and h/th at the top to 0 at the bottom, where tw, th are the next powers of two
  from 32 on (0x427200: 1024x512 for 640x480, 512x512 for 288x384, 256x256 for intro25). The decoder's rows are copied unturned, the bottom one first. Clamping acts at the edges of the *texture*: at the top and the right
  edge of the screen the filter mixes in texels outside the picture, up to one half. Nothing writes them after creation (black unless the driver says otherwise: UNVERIFIED), so the first line is darkened.

### 4.3 Boot order (0x491280)

splash picture `graphics\boot` `pclegleu` (0x51c990: fades in, 0.25 s), then `51cae0(0, 5.0)`: until 5.0 s (frame time after the fade), or at once on a key -> empire25 -> razor25 -> intro25 (each skippable separately, volume 1.0) -> loading picture (0x51c470) -> data -> START.

### 4.4 Cup intros

Module 0x43 (`anims\ui\comp`) when a cup is started, then 0x42 (`anims\ui\round`) before every round. On open: music stopped, overlay set, movie volume = effects volume, film, module DONE -> next module / race loading. Overlay texts, band and motion:
`ui-career.md` section 4; the overlay is drawn after the movie's quad in each loop pass, and not during the skip fade.

## 5. Command line

Arguments (0x491280): `nomusic` (0x4918d4: 0x8b2cc0 = 0; nothing is loaded or played, volumes and the fade work on) and `nosound` (0x491950, 0x491a1f: effects, music, speech and the sound of the movies off; the mixer step 0x472a90
returns at once). **`nospeech` does nothing**: it clears 0x8b2cd0 (0x49195f), and 0x49146f sets it again after all arguments have been read. The registry value "Enable Sound" = 0 works like `nosound`. `nostream` only blocks 0x42fd80, a background film
nothing calls: **it does not switch off the boot and intro movies** (0x42ffb0 does not test it).
`no_particles` (0x469830): 0x58feec = 0, the particle groups are neither moved (0x4697f0) nor drawn (0x469820); sparks, snow, leaves and skid marks stay. An argument counts by its beginning,
in capitals or not (0x534310: `NoMusical` is `nomusic`); the first name of the list that fits is taken; `ff_scale` takes the next argument with it. `gameflow_settings.py` starts the original with registry values and arguments.

## 6. Not determined

- (WMA is settled but for the end of a stream: 4.1.) The heard and seen result of DirectMusic and WMV with Microsoft's decoders (not playable in this harness): the port follows ffmpeg, whose arithmetic (inverse transform of WMV1, YUV to RGB) can differ from theirs by a step or two of 255, and post-processing in their decoder is unknown; the real gap between two tracks (graph set-up on a thread, some 10 ms to 100 ms) is UNVERIFIED.
- Movie screens were not seen (stubbed): section 4 is from the code, the files and Microsoft's documentation of the DirectShow filters; the one-picture lead and the moment of EC_COMPLETE follow from these and were not watched.
- Whether an announcer line really keeps sounding while its bank is unloaded (3.2) is UNVERIFIED by ear.
- 3.5 was not recorded: DirectMusic does not work under this Wine. The arithmetic was run, the delays are only read: the 60 ms are exact, L is 69 ms at the least that is usual, 5 to 30 ms more on some systems.
- `PI_RACE5.wma` has no duration in its header (0); it decodes to 123.25 s.
