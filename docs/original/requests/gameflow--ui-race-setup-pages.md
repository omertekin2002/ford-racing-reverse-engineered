# From ui-race-setup to gameflow: what the race setup pages need and leave

- `FlowView` before each of the modules 1, 3, 5, 0x1b, 0x1d, 0x39, 0x3f: `flow`, `race.mode` (the mode chosen last, 0 before the first), `race` with the players entered so far (ROPT counts them), `from_back`, `cars`
  (`None` until a player has chosen one since the program start; a quick race, a cup and a challenge set it too), `network_class` for 0x1d. The cup page (5) takes the class of `Career::cups[slot].car`.
- Values: table in `fr3-ui/src/screens/setup/mod.rs`. Indices count from 0. The livery of a chosen car is `profile.liveries[player][car]`; a quick race never looks there.
- `OPPONENTS` can be -1 (split screen); it means none.
- `RawInput::MouseWheel` once per pass with the sum of the wheel's steps when it moved (0x47a4a0 fills 0x590804, above 0 is up): it turns the pages of the car grid. The keys for that (PageUp, PageDown, `[`, `]`) the page asks
  from `Context::input` itself (`Input::key_down`), so `Input::poll` must have run in the pass before `Ui::frame`.
- LOADING (0x19, 0x1a): one `Ui::frame` draws the picture; it stays on the screen until the loading is over. The module does not end by itself: `Ui::close` or the next `open`.
  The program shows the same page while it starts (0x51c7a8), before there is a module: open LOADING_RACE for it.
- The car page asks for a model through `Prim::Model` on `Layer::Raw`; the first picture with it may take as long as the files take to load, in the original it is the same.

Delete this file when read.
