# From ui-front and input to gameflow: what the front-end pages need

The pages of `ui-front.md` are in `fr3-ui/src/screens/front`. They call `fr3-input` themselves (capture, conflicts, calibration, bindings of title, menus, mapping page and cheat; `Ui::open` installs
the menu bindings). The gameflow does:

- **Values.** When one of these modules is `Done(values)`: `fr3_ui::screens::front::store::store(module, &values, &mut career, &mut input, &mut controls_player)` **before** the next `Ui::open` (0x49cbb0 comes
  before the old page is hidden; closing AUDIO then sends `SoundEvent::ProfileVolumes` with the new volumes). It does the modules 9, 0xd, 0x33, 0x2b, 0x2e, 0x2f, 0x30, 0x32 and leaves all others alone. Next pages: `race-flow.md` 4;
  0x30 goes to 0x2c with a value 0xf, to 0x2f with 0x12, else to 0x2e; 0x2f goes to 0x2d with a value 8, else to 0x30; 0x2c always ends with DONE and goes to 0x2e.
- **When the next page opens.** One pass after `Ui::outcome` said that the old one ended: the old page is drawn once more (`ui-front.md` 12, live). A FILE page is ended as soon as its work is done and is drawn twice.
- DRIVER SELECT (value 0x19, a slot): `career.current`, `Sound::set_volumes` and `apply_volumes`, menu music (0x49dbc0). Leaving AUDIO or DISPLAY over a race: the HUD takes units and map of the profile (0x52d8c0).
- `FlowView::controls_player`: gameflow +0xb9c, written by `store`.
- `Outcome::Quit`: EXIT TO OS was confirmed. The program ends, nothing is saved.
- `Career::changed` is set by the pages and by `store`, and cleared by `Ui::file_done(Done)` of a saving page (0x4b3aa0); it asks for the autosave when OPTIONS or the main menu is left (`save-profile.md` 3).
  Bit 0 of +0xc98 (0x49d249, a save asked for at END_OF_ROUND), which the same save clears, is the gameflow's own.
- Call `Ui::input` right behind `Input::poll` in **every** pass, also while the page waits for a control and without events: it fetches the caught control itself. Characters may be given together with the keys, they are handled first.
- **Typed names**: `RawInput::Char` for every character that the system reports for a key (WM_CHAR), Backspace as U+0008, in the `raw` argument of `Ui::input`. Key repeat of the system counts.
- `Input` contexts: `Race { humans }` at the countdown and after a pause, `Intro`, `Replay`, `Movie`, `Demo`, `Splash` (the picture at the start; `SkipMovie` may come more than once). `Devices::clicks` are the mouse buttons
  that went down: a click ends the demo and the splash picture. No profile is current in the demo: `poll` gets `None`. `reset_idle` after a movie (0x4300d2), when the demo ends, and in each pass on any page but the title.
  RESTART and RETRY: `race_destroyed`; `RaceFeedback` says how it is filled from the world. The free camera reads `Devices::keys` itself.

For ui-race-setup and ui-career, too: bindings that a page changes: `CarPage` while the car page is up (`Menu(0)` on the class page), `TrackPage`, `Menu(1)` on the pause menu of player 2. `CarPage` and `TrackPage` go back to
`Menu(0)` by themselves on BACK. The car pages of a cup (module 5) and of a network game (0x1d) stay on `Menu(0)`: there BACK is the menu's; they take C from `Cheat` *pressed* and ignore its *released*, like driver select and
competition details. The poll already ends a pass at SELECT and BACK, so the menu gets no event behind them.

Delete this file when it is done.
