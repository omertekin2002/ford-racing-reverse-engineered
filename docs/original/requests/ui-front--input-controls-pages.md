# From input to ui-front, ui-engine and gameflow: the controls pages

`fr3-input` has all that the pages of `ui-front.md` 7.4 to 7.8 store and compute. The simplest way: `fr3-ui` depends on `fr3-input` (no cycle) and `fr3_ui::Context` gets `input: &mut fr3_input::Input` (ui-engine keeps that struct). Then

| page | calls |
|---|---|
| device (0x30) | `input.devices()` is the list (names, `controller_type()`), `rebind::is_taken` the refusal; on leaving `rebind::choose_device`, `rebind::choose_type`, `input.attach(player, guid)` |
| mapping (0x2c) | open with `input.set_context(Menu(player), ..)`. Enter: `input.begin_capture(player)`, box 0x413. Each pass `input.captured()`: if there is one, `rebind::store(profile, player, action, &c, input.database(), &input.product(player))`, `false` = sound 9; the box closes. Texts: `rebind::control` + `rebind::label`; red rows and the refusal to leave: `rebind::conflicts` |
| setup (0x2f) | `input.device(player)`: `force_feedback` |
| calibration (0x2d) | `begin_calibration(player)`, each pass `calibrate(profile, &mut travel)`, `end_calibration(Some(&travel))` with YES, `None` otherwise |

Bindings that a screen changes: `CarPage` while the car page is up (`Menu(0)` on the class page), `TrackPage`, `CheatCode` from C pressed on the main menu until its release event, `Menu(1)` on the pause menu of player 2. `CarPage` and `TrackPage` go back to `Menu(0)` by themselves
on BACK. The poll already ends a pass at SELECT and BACK, so the menu gets no event behind them.

gameflow: `Race { humans }` at the countdown and after a pause, `Intro`, `Replay`, `Movie`, `Demo`, `None` during transitions; `RaceFeedback` says how it is filled from the world. The free camera reads `Devices::keys` itself.

Delete this file when the pages use it.
