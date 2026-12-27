# Driver profiles, records, options and the save file

Evidence: `game/fr3.exe` + FR3AddOns, static addresses as `4f8940`. "Live" = seen on the running original (640x480).
Probes: `save-profile_dump.py` (list a save), `save-profile_records.py` (rebuild the default records), `save-profile_emu.py`
(vectors), `save-profile_check.py` (results, reset, damaged files), `save-profile_build.py` (writes a whole save from section 2.1 alone; reference for an implementation),
`save-profile_live.py` (live checks), `save-profile_text.py` (text ids), `save-profile_tables.json` (the 148 cars and 125 tracks in the original's order).
Screens' geometry: `ui-front.md`; unlock rules, ratings and rewards: `progression.md`.

## 1. Data model

One file holds everything: 3 profile slots, their records, cup in progress, unlocks, options. There is no registry or ini copy.

**Globals**: `8d9830` current profile (-1 none, 0..2) · `8d9834` screen mode (1 normal, 2 wide; default 1) · `8d9838`,
`8d983c` screen offset x, y (0; console only). Set by `4a0330` at start-up, which then clears the slots, allocates the arrays,
resets the slots 0, 1, 2 (`4a0a70`) and registers all chunks (`4a03a0`).

**Profile** at `8d9960 + slot * 0x1dc`. "Default" is what `4a0a70(slot)` writes. p = player 0 or 1 (`+4p`).

| offset | type | field | default | written by (UI value type) |
|---|---|---|---|---|
| +000 | i32 | autosave | 1 | GMOPT AUTOSAVE (0x21): `4a0ed0` writes **all three slots** |
| +004 | u8 | cheat flag | 0 | nobody |
| +005 | u8 | multiplayer catch-up | 1 | nobody (read by the engine, `50e062`) |
| +006 | u16[32] | name | "" | name screen (0x17). **A slot is empty when the name is empty** (`4a0e60`) |
| +046 | u16[32] | high score name | = name | with the name; the screen that would change it alone (module 0x15) is never opened |
| +088 | i32 | skill level, 1 easy 2 medium 3 hard | **1** | RACE_OPTIONS DIFFICULTY (0x1c, `49d6b0`: does **not** set the changed flag), INSTRUCTIONS (`49d630`: sets it), setting up a cup round overwrites it with the cup's difficulty (`527770`). Races read it through `4a1520`: demo 2, cup the cup's own, else this field |
| +08c | i32[5] | item used before ([0] unused) | 0 | set to 1 when results close: [1] challenge, [2] collection, [3] cup, [4] quick race or split screen (`4a0d80`). While 0 the matching menu page opens with a help box (`4a0db0`; `progression.md` 7) |
| +0a0 | f32 | best drift, m | 0 | HUD, §5 |
| +0a4 | f32 | best wheel spin, s | 0 | HUD |
| +0a8 | f32 | best air, m | 0 | HUD |
| +0ac | i32* | cup results [15]: 0 none, else best place **1..6** | 0 | index = cup id (0 unused); stored if none yet or lower (`4a26d0`); 4..6 are kept too but score nothing (`527340`) |
| +0b0 | i32* | challenge results [148]: difficulty won, 0 none | 0 | index = challenge (= car) id; higher kept (`4a2710`) |
| +0b4, +0b8 | i32 | their counts | 148, 15 | |
| +0bc, +0c0 | i32 | rating points, driver rating | 0, 0 | |
| +0c4 | i32 | online ranking points | 0 | |
| +0c8 | i32[3] | online results in place 1, 2, 3 | 0 | +1 after a network race (`4a27a0`) |
| +0d4 | i32 | driving model | 2 | no widget in the shipped GMOPT.UI |
| +0d8, +0dc | i32 | traction control, ABS | 0, 0 | no widget |
| +0e0 | i32 | automatic gears | 1 | GMOPT GEARS (0x1e) |
| +0e4 | i32 | mirror | 1 | no widget |
| +0e8 | i32 | track map | 1 | DISP TRACKMAP (0x43) |
| +0ec | i32[2] | camera view | 3 (chase) | also **changing the view in a race** (`4d3610`, views 1..3; does not mark the profile changed) |
| +0f4 | i32 | speed units, 1 km/h 2 mph | 2 for languages 0 and 1 (English), else 1 | DISP SPEEDO (0x42) |
| +0f8 | ptr[2] | colour last chosen per car | data default | **not saved** |
| +100 | i32 | audio output | 0 | no widget |
| +104 | f32[6] | volumes: [2] race music, [3] menu music, [4] engine/effects, [5] speech ([0], [1] unused) | [1]..[5] **0.7**; [0] is not written (0 from start-up) | AUDIO: 0x3a, 0x3b, 0x38, 0x3e |
| +11c | i32 | music group | 2 | no widget |
| +120 | u16[32] | soundtrack name | "DEFAULT" | nobody |
| +160 | i32[2] | combine pedal axes | 1 | wheel screen (9) |
| +168 | i32[2] | vibration | 1 | controls (0x14) |
| +170 | i32[2] | force feedback | 1 | (0xc) |
| +178 | i32[2] | pressure sensitive buttons | 1 | (0x10) |
| +180 | f32[2] | joystick dead zone | bits 3f2aaa3b (0.6666600) | (0xa) |
| +188 | f32[2] | joystick linearity | 0.5 | (0xe) |
| +190 | f32[2] | wheel dead zone | 0.2 | (0xa, controller type 3) |
| +198 | f32[2] | force feedback strength | bits 3f2aaa9f (0.6666660) | (0xd) |
| +1a0 | f32[2] | wheel linearity | 0.8 | (0xe, type 3) |
| +1a8 | ptr | record tables (§4) | §4.2 | |
| +1ac | i32[2] | controller type: 1 keyboard, 2 pad or stick, 3 wheel | 1, 1 | (0xf family) |
| +1b4 | i32[2] | key mapping: 1, 2 keyboard presets, 6 user defined, 4 other controllers (`49e380`: user defined bindings present -> 6; else keyboard -> 1 for player 1, 2 for player 2; else 4) | 1, 2 | |
| +1bc | u8[16][2] | DirectInput device GUID | 0 | (0xb) |

Other per-slot data: key bindings count `8d8bd8 + slot*8` (i32[2]) and table `8d14f0 + slot*10000`, cleared by the reset; cup in progress §1.1;
unlock bits §1.2.

`4a0a70(slot)` order: options, results (counts kept), cup (`5271b0`), unlock bits off (`498c00`), rewards with goal type 7 "at start" granted
(`4994e0`), records bound, cleared and filled with defaults (this draws random numbers, §4.2). It runs for all slots at start-up,
again when the overwrite question is answered YES, and **again when the name is confirmed**, before the name is stored (`49db40`). It writes autosave of its own slot only.

Volume in the UI: `n = trunc(v * 10 + 0.5)`, 0..10, one step per press, no wrap, `v = n * 0.1`; menu music applies
at once while it is moved. No profile: the profile's volume getter gives 1.0 (`4a1670`), but effects (`51cec0`) and menu music (`51cf00`) are set to 0.5. Values are compared before writing (volumes with tolerance 0.001).

### 1.1 Cup in progress, `8f9c20 + slot * 0xac`

+00 valid · +04 player's car index (-1) · +08 cup id · +0c stage (rounds raced) · +10 livery · +14 car ptr, +18 cup ptr (not saved,
restored by `527910` after a load, in every slot with valid != 0, from +04 and +08) · +1c i32 place[entrant 0..5][round 0..5] (entrant 0 = player; places 1..6, 0 none).
Standings are always recomputed from the places with the points table `5952a4[place]`: 10, 6, 4, 2, 1, 0 for places 1..6 (entry 0 is reused as a "standings sorted" flag).

### 1.2 Unlock bits

12 byte arrays, one byte an item, **bit s = slot s**. Lists (names from the exe, `498590`) and counts here: 1 cars 148, 2 challenges 148, 3 competitions 15, 4 cups won 15,
5 game modes 12, 6 liveries 148, 7 movies 12, 8 picture packs 11, 9 shields 8, 10 tokens 148, 11 tracks 125, 12 trophies 5 (what sets them: `progression.md` 1, 2). Index 0 is unused in lists 3, 4, 5 and 12.
A new profile (live, all three slots the same): list 1 all; 2: 28 of 148; 3: 1..14; 5: 1..11; 6: 145 of 148; 11 all; the others none.
Leaving DRIVER_SELECT runs `499b00`, which marks challenge-count goals with several reward choices as done when one is unlocked; the shipped REWARD.DAT has none, so it does nothing.
The reward goals' done bits are **not saved**: after a restart they are clear.
A reset of a slot clears its done bits too (`499ab0`, called by `498c00`), then the INITIALISATION goal marks itself done.

## 2. Save file

Path `savedata\autosave\autosave` under the game folder; the plugin creates the folder. Size with this data **336457** bytes. All little endian.

| offset | value |
|---|---|
| 0 | u32 file size |
| 4 | u32 0x20000 (buffer size), u32 8, u32 0, u8 0 + 3 garbage bytes, u32 a memory pointer: all ignored when loading (all but the first can be 0; live) |
| 24 | u32 layout hash |
| 28 | chunks: `i32 id, u32 size, size bytes`, no padding, to the end of the file |

**Chunk id** (`4f8ba0`), name bytes b[0..len), registered size and index: `id = sum(b[i] * (i + 1)) - (index + 1) * size * len` (i32, wraps).

**Hash** (`4f8940`): starts at 0; for chunk number k (from 0): k even: `H += size * len - sum(b)`; k odd: `H += size * len + sum(b)`.
Here 0x010434C4 (17052868); rebuilt from the names by the probe.

**Load** (`4f84a0`): read the file; hash != own hash -> result 0 (so a save of another car or track set is refused as a whole).
Then for every registered chunk in order (`4f8aa0`), with one read position that is never reset between chunks:

    searched = false
    while position < end of buffer (336457, the plugin's size; zeros behind a shorter file):
      read id, size
      id == chunk's id: copy the REGISTERED size; next chunk
      not searched: searched = true; position = first chunk          // the bad header is thrown away
      id == 0 and size == 0: next chunk (position stays behind the zeros)
      else: position += size

So a missing chunk keeps its value and, thanks to the zeros at the end, the following ones are still found; extra bytes push the last chunks out of the buffer.
Emulated: one chunk missing -> only that one is lost; two neighbours swapped -> all read; an unknown 16-byte chunk in front -> only the last chunk (222) is lost;
all chunks in reverse order -> only chunk 0 is read; file cut after chunk 40 -> chunks 0..40 read, result still a success; empty file -> 0.

**Write** (`40c500`): the file is opened for writing and the buffer written in one go. No backup, no check of the result: it always returns 1.

| case (`4f82c0`, `4f8240`) | result |
|---|---|
| fine | > 0 |
| file missing | -110: not an error, no message |
| hash wrong (0), unreadable (0, -20, -104, -105) | "UNABLE TO LOAD GAME" (0x2d4) |
| write failed | the screen has "UNABLE TO SAVE GAME" (0x2d5) for 0 and -105, "not enough space" (0x2d6) for -106, but on PC neither can happen: if the file cannot be opened the game **stops** with a system box, title `ERROR`, text `FILES:618: Error opening file for writing: savedata\autosave\autosave` (live), and does not come back |

### 2.1 Chunk order, 223 chunks

Names are the C expressions in the exe, exactly as below, including the leading `&`. With s = slot, `DP` = `driver_profiles [profile_index].`,
`DR` = `DP` + `driver_rating_data.`:

0..3 (index 0, 4 bytes): `&game_settings.current_driver_profile`, `&game_settings.screen_mode_type`, `&game_settings.screen_position_offset_x`, `..._y`.

Then for s = 0, 1, 2 (69 chunks each):

| # | name | size | index |
|---|---|---|---|
| 0 | `&DP item_used_before` | 20 | s |
| 1, 2 | `&DP cheat_flag`, `&DP multiplayer_catchup_flag` | 1 | s |
| 3, 4, 5 | `&DP mirror_enabled`, `autosave_enabled`, `track_map_enabled` | 4 | s |
| 6, 7 | `DP name`, `DP high_score_name` (no `&`) | 64 | s |
| 8 | `&DP music_group_type` | 4 | s |
| 9 | `&DP soundtrack_name` | 64 | s |
| 10..13 | `&DP skill_level`, `best_drifting_distance`, `best_wheel_spin_time`, `best_air_distance` | 4 | s |
| 14 | `DR competition_results` (no `&`) | 4 * 15 | s |
| 15 | `DR challenge_results` (no `&`) | 4 * 148 | s |
| 16..19 | `&DR num_challenges`, `num_competitions`, `points`, `driver_rating` | 4 | s |
| 20 | `&DR online_position_wins` | 12 | s |
| 21 | `&DR online_ranking_points` | 4 | s |
| 22..27 | `&DP speed_units`, `audio_output_type`, `driving_model`, `model_traction_control_enabled`, `model_anti_lock_brakes_enabled`, `model_automatic_gearbox_enabled` | 4 | s |
| 28 | `DP high_score_database` (no `&`) | 800 * 125 | s |
| 29..41 | for p = 0: `&DP default_camera [player_index]`, `combine_pedal_axis`, `controller_vibration`, `force_feedback_enabled`, `joystick_deadzone`, `joystick_linearity`, `steering_wheel_deadzone`, `steering_wheel_linearity`, `force_feedback_strength`, `model_pressure_sensitive_button_enabled`, `controller_mapping_type`, `controller_type` (each + ` [player_index]`), `device_guid [player_index]` | 4 (guid 16) | 3s+4 |
| 42..54 | the same for p = 1 | | 3s+5 |
| 55..60 | `&DP volumes [volume_type_index]`, 6 values | 4 | 6s+7 .. 6s+12 |
| 61 | `user_defined_mapping_count [driver_profile_index]` | 8 | s |
| 62 | `user_defined_controls_array [driver_profile_index]` | 10000 | s |
| 63..67 | `&competition [driver_profile_index].setup_valid`, `current_stage`, `player_car_id`, `player_car_livery`, `current_comp_id` | 4 | s |
| 68 | `competition [driver_profile_index].positions` | 144 | s |

Last 12: `unlocking_item->unlocking_array`, index 1..12, sizes of §1.2. In the ids `DP x` has no space between `].` and the field.

The bare exe uses 600 * tracks for the records chunk (6 class slots) and stops with an error for a repeated id.

| vector | value |
|---|---|
| id of `&game_settings.current_driver_profile`, 4, 0 | 74388 |
| id of `driver_profiles [profile_index].name`, 64, 0 / 1 / 2 | 64581 / 62277 / 59973 |
| id of the records chunk, 100000, 0 | -4964938 |
| id of `user_defined_controls_array [driver_profile_index]`, 10000, 0 / 2 | -367211 / -1367211 |
| id of `unlocking_item->unlocking_array`, 148, 1 | 42163 |
| offset of chunk 4 / 32 / 66 / 211 | 76 / 1254 / 101686 / 335566 |

A program that writes this layout can exchange saves with the original (live: a file written by `save-profile_build.py` with a new name, volume, cup results and a record was loaded with all values and slot 1 selected). A car in a record is the car's *name text id* (`text` in
`save-profile_tables.json`; ids from 1649 on are given by the plugin when the language files are read, `addons-plugin.md` 7: **they depend on the language**, so a save made in English names other cars in another language).

Unused bytes, needed only for a byte-identical file: byte +3 of every record place is always 0xdd (the heap's fill, nothing writes it), header bytes 17..19 are dd dd dd. A text field keeps the end of an older, longer text behind its zero
(`532cf0` copies up to the zero and no further). With this a new profile, a lap record and an overwritten profile written by the port are byte-identical to the original's file but for the memory pointer at 20..23 (`career-profile_live.py`, live). The reset clears the soundtrack field completely.

## 3. When it is loaded and saved

Module numbers as in `race-flow.md` §4. "Changed" flag = bit 1 of gameflow +0xc98 (`49ca30`); it is not saved. Set by every changed option, by waiting for a control on BUTTON MAPPING (`ui-front.md` 7.6), by the INSTRUCTIONS difficulty, by restarting the cup from END_OF_ROUND (option 0x37) and by the cheat.

- **Load**: only once: START confirmed with no current profile -> module 0x11. File read, then DRIVER_SELECT with the slot stored in the file selected.
  The later way (LOAD button, module 0x10) is hidden on PC. START again with a profile active goes straight to the main menu.
- **Autosave** (`49c3f0`): if the current profile's autosave is on, module 0xf, then back to the module that asked for it.
  Asked after: DRIVER_SETTINGS done (new profile); OPTIONS left with the changed flag set (from the menu or pause); GAME_FLOW
  done with the flag set; quick race and split-screen results; collection results without a record table; the record table (0x16) in collection and cup;
  cup round results without a record table; end of a reward chain (stage 5); END_OF_ROUND done with the flag set.
- **Manual save** (`49c430`, module 0x12), works with autosave off: SINGLE PLAYER -> SAVE GAME, and END_OF_ROUND -> save.
- A successful save clears the changed flag (`4b3aa0`) and bit 0 (`4b3aa7`), a save asked at END_OF_ROUND. With autosave off the flag stays set and nothing is written.
- Exit does not save.

Live timing of an autosave after ESC in OPTIONS: module 0xf 0.01 s after the key, file written at once, state DONE at 0.23 s (200 ms `Sleep`), next
module at 0.47 s. Manual save: 1.2 s from Enter to SINGLE PLAYER again, including the button's 0.34 s.

The load at the start (module 0x11) first asks whether the file is there (`4b37ea`). Without one the page is DONE at once: no picture LOADING, no 200 ms (`4b37c0`, `gameflow_file_page.py`): module 0x11 stands
two passes, live (`ui_intro_live.py`).
A file that cannot be opened counts as none (`40c430` only tries `fopen`). Without a file it also asks for room for one, but the message about too little space (0x2d6, `4b394d`) can
never come: `40c3e0` always answers 8192 KB, whatever the disk has, and `4f8850` wants 343.

**FILE.UI**: GRADY background, icon PLAYER.PSD in (255,249,135) at (0.434, 0.21), size 0.131 x 0.175. The first line is TITLE "SAVING" (0x2d7) or "LOADING"
(0x2d3) at y 0.4, "PLEASE WAIT" (0x2c0) in BUTTON1; font 2, colour (50,50,50). Live only PLEASE WAIT was visible in a shot 10 ms into the module.
It pauses all sounds first (`4722c0`), lets the interface sounds go on (`51ce90`) and runs one more mixer step (`472a90`); closing it resumes all (`4722e0`) with another step. None of it over a paused race. The three texts are cleared when a message box opens.

**Errors** use the message box: icon `!`, one button OK (0x2b9). Load error: OK -> DRIVER_SELECT with three empty slots (live; the bad file stays until the next save
overwrites it). Save error: never shown on PC, see §2.

## 4. Track records

### 4.1 Table

Per slot 125 tracks (TRACKS.DAT order) x 8 classes (index = class id, 0 unused) x 5 places x 20 bytes; place at
`track*800 + class*100 + place*20`:

+0 u8 used · +1 u8 set by a player · +2 u8 **new in this race** · +3 garbage · +4 i32 time in ms · +8 u32 car (name text id) · +0c u16[4] name, 3 letters + 0.

`5323e0(slot)` binds the tables to the tracks (track node +0x70); done on profile selection and reset.

### 4.2 Defaults (`5324e0`, `532590`, plugin for classes 6, 7)

    for each track in TRACKS.DAT order:
      for class 1..7:
        if location is ALASKA(1) or PACIFIC(6) and class != 3: skip (stays unused)
        T   = the track's HARD target of the class (class 6 uses class 4's, class 7 uses class 3's)
        ms  = trunc(T * 1000);  step = trunc(ms * 0.01f)        // 0.01f = 0.00999999977648258, product not rounded: 91000 -> 909
        for place 0..4:
          seed = seed * 0x41C64E6D + 0x3039; r = (seed >> 16) & 0x7fff
          car  = cars of the class in CARDATA.DAT order [r % count]
          time = ms + 2 * step * place; name "FR3"; used 1, player 0, new 0

`seed` is the game's generator `592620`, 1 at start-up. 3115 draws a slot. Start-up fills slot 0 from seed 1, slot 1 after 3115 draws, slot 2 after 6230. The first new
profile named in a session without a race starts after 9345 draws (seed 0x65565026); after overwriting (YES, then name) 12460 (0x777A3555).
`save-profile_records.py` reproduces all 9345 entries of three saves with no difference. The seed continues into the races (opponent choice), so it
must be shared.

First entries of a first new profile, track BAYAF:

| class | ms | cars (text ids) |
|---|---|---|
| 1 | 91000 92818 94636 96454 98272 | 53 1673 1679 54 26 |
| 2 | 85000 86698 88396 90094 91792 | 18 1707 1694 60 1687 |
| 3 | 90000 91798 93596 95394 97192 | 1761 1757 1755 2183 1759 |
| 4 | 72000 73438 74876 76314 77752 | 2209 57 1902 2203 2205 |
| 5 | 153000 156058 159116 162174 165232 | 7 1895 48 46 48 |
| 6 | 72000 73438 74876 76314 77752 | 2195 41 21 1734 50 |
| 7 | 90000 91798 93596 95394 97192 | 1776 37 1780 1774 1768 |

### 4.3 A new time (`4ec810` -> `5327d0`)

Called by the result callbacks of RACING (not RACING_BOOST), ELIMINATION, DUEL, TIMEATTACK and the network race, in every game type (quick race, collection,
challenge, cup). Not while playing a replay (`5246a0` = 1 or `524680` = 3).
The callback runs at the finish, **and also when the race is left with END RACE (result DNF) and on RESTART**, so a good lap of an unfinished race counts. RETRY after the results does not call it again.
Live (quick race BAYAF, COBRA, class 6, best lap set in memory): 40.0009 s + END RACE -> row 0 = used 1, player 1, new 1, 40000 ms, car 29, "AAA"; the file written by the autosave after the results holds it with new = 1;
back in the menu new = 0. Then 41.5 s + RESTART -> row 1 = 41500 ms, new already 0 (the restart rebuilds the session).
For each human car (two in split screen, both under the current profile's name): `ms = trunc(best_lap * 1000)`, class and car of the driven car, name = high score name.
Only the best lap of the race is offered, so at most one row a player and race.

Insert: ms <= 0 -> no. Place = number of leading used rows with time **<=** ms (a tie goes below); 5 -> no. Rows below move down, the last is lost. The new row gets used = player = new = 1.
The "new" marks of the whole profile are cleared when a race session is created and when it is destroyed (`532460`), so the row can be marked in the results.

| insert ms | result | table after |
|---|---|---|
| 60000 (empty table) | 1 | 60000 |
| 59000 | 1 | 59000 60000 |
| 60000 | 1 | 59000 60000 60000 |
| 61000 | 1 | 59000 60000 60000 61000 |
| 0, -5 | 0 | same |
| 58000 | 1 | 58000 59000 60000 60000 61000 |
| 62000 | 0 | same |
| 59000 | 1 | 58000 59000 59000 60000 60000 |

Name "Tester" is stored as "Tes".

TIMEATTACK in collection uses the **first** place as its target if it has the player mark (`4f6790`; "record mode", `modes-standard.md`). It looks in the table of the car's TIME_CAR_GROUP class, while records are entered under CAR_GROUP: for a
HIGH_PERFORMANCE car it reads PERFORMANCE's table, for a RALLY car OFFROAD's.

## 5. Best drift, wheel spin, air (`52e950`)

Measured by the HUD while the race state is 3, single view, HUD on, and only for a car under player control; not in replays. Three running values per car: drift m (min 50, cap 999), wheel spin
s (min 1, cap 99), air m (min 10, cap 999). On every frame in which the event is not going on, a last value of at least the minimum that beats **this race's** best for the car is stored in the profile
at once. A pause of up to 1 s continues the same event (the value grows on; only after 1 s does it restart from 0). An event still running when the race ends is lost. The value is not compared with
the stored one, so a later race can lower it. It does not set the changed flag; it is saved with the next save. Shown by the leaderboard screen (`4cf6e0`: `%0.0f` m or ft, `%0.1f` s).

## 6. Screens

### 6.1 DRIVER_SELECT (`4b2bb0`, DRSEL.UI, module 0xc), title "YOUR DRIVER PROFILE"

- BUTTON1..3 text `"%d: %s"`: slot + 1 and the name, or "EMPTY". LOAD and SAVE buttons are hidden. Focus on open: the current profile, else slot 0. UP and DOWN move; live only the focused row can be read
  (the others' text has no contrast).
- Enter icon + SELECT_TEXT: used slot `CONTINUE PLAYING WITH PROFILE "(NAME)"`, empty slot `CREATE A NEW DRIVER PROFILE`.
- Used slot also: icon C + `OVERWRITE PROFILE "(NAME)" WITH A NEW PROFILE`. Key **C** (scan code 0x2e) opens the question 0x513: `WARNING - ALL UNLOCKED ITEMS AND GAME
  PROGRESS ASSOCIATED WITH PROFILE "(NAME)" WILL BE LOST. ARE YOU SURE YOU WANT TO OVERWRITE THE DRIVER PROFILE?`, YES / NO, focus NO. NO: back. YES: the slot is reset and entered as an empty one. C on an empty slot does nothing.
- Enter: slot becomes current, its volumes are applied, menu music starts; used -> main menu, empty -> name entry.
- ESC does nothing, on the first visit and also from CHANGE PROFILE (both live): the screen can only be left by choosing a slot. No back icon.

### 6.2 New profile

Name entry (module 9, `INPUT YOUR NAME`, `addons-plugin.md` §8; empty -> `AAA`, live) -> DRIVER_SETTINGS (0xd, GMOPT.UI, title `SELECT YOUR DRIVER PROFILE SETTINGS`: AUTOSAVE ON, GEARS AUTOMATIC) ->
Enter -> main menu + autosave. The other slots stay as they are.

### 6.3 Options that exist in this build

GAME (0x33, `ADJUST GAME OPTIONS`): AUTOSAVE ON/OFF, GEARS AUTOMATIC/MANUAL. AUDIO (0x2b): ENGINE / EFFECTS, SPEECH, RACE MUSIC, MENU MUSIC, default 7 of 10. DISPLAY (0x32):
SPEED UNITS MPH/KM/H, TRACK MAP ON/OFF. CONTROLS (0x30 family). CREDITS. LEFT/RIGHT change; ESC leaves and *keeps* the values (values are read when the page closes); the save happens when OPTIONS itself is left.
Speed units and mirror also reach a running race at once (race state 3 or 6). DIFFICULTY is on RACE_OPTIONS and is remembered (default EASY).
The code for a disabled AUTOSAVE button (grey OFF, `4b4ac0`) is dead: the page enables the button every time it opens (`4b4936`) and nothing disables it.
A stored controller that is not plugged in is replaced by the keyboard when the main menu opens (type 1, GUID 0, mapping 6 if user keys exist, else 1 / 2 for player 1 / 2; `4a18a0`, `4a1920`).

SINGLE PLAYER menu: SHUFFLE COMPETITION, SHUFFLE CHALLENGE, FORD COLLECTION, DRIVER DETAILS, SAVE GAME.

### 6.4 Not remembered

Chosen car, track, mode, laps, opponents, colours, menu cursor positions, language (plugin/ini), graphics settings.

## 7. Live checks

| step | seen |
|---|---|
| no SAVEDATA, START + Enter | module 0xc, profile -1, `1: EMPTY`, no file |
| Enter, "bob", Enter, Enter | modules 9, 0xd, 0x13; file of 336457 bytes; only the two name chunks differ from a save of a profile "AAA" |
| restart, START + Enter | profile 0, `1: bob`, continue and overwrite lines |
| effects volume 2 steps left, ESC, ESC | 0.7 -> 0.5; flag 2 after the first ESC; saved at the second |
| units, map, autosave, gears changed; ESC | units 1, map 0, autosave 0, gears 0; flag stays 2; no save |
| autosave 0, SAVE GAME | file written within 0.1 s of module 0x12 opening |
| one hash bit flipped | module 0x11 with "UNABLE TO LOAD GAME" and OK, then three empty slots, profile -1 |
| hand-made file, START + Enter + Enter | hash and ids accepted, slot 1 "HANDMADE" active, effects volume 0.2, record 12345 ms |
| CHANGE PROFILE, Down, ESC | still module 0xc, profile unchanged |
| save path not writable, SAVE GAME | module 0x12, then the ERROR box and the game stops |
| C, YES, Enter (empty name), Enter | name AAA, options back to defaults, saved |

## 8. Not determined

- Settled: text ids from 1649 on change with the language and with every line added to the language files; the hash does not notice (it changes only with the counts of cars, tracks, cups or modes).
- Settled: exchange both ways. A Rust file with values other than a new game's in 176 of the 223 chunks was loaded by the original (all 223 chunks equal in its memory), saved again and came back identical; so did the files after a lap record and after overwriting a slot.
- Settled live: records of both split-screen drivers (`4ec810` called in a running split-screen race, both rows entered: `career-profile_races.py`), and the record of a race driven to the line (`career-profile_menu.py`).
- UNVERIFIED live: two-player use of the per-player fields, and records of a network race (code only).
