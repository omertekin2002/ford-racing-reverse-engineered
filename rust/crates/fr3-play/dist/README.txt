Ford Racing 3 - Rust rebuild (preview)
======================================

Races in all five of Ford Racing 3 Shuffle's modes (Racing, Racing Boost, Elimination, Raceline and Overtake) on
the tracks and cars its menu offers, against five AI rivals, with the game's engine, tyre, wind, impact and boost
sounds, played by an independent Rust rewrite of the game engine
(https://github.com/omertekin2002/ford-racing-reverse-engineered, rust/). No original code runs: the program reads
the original game's files, of which base.pak and the track-*.pak and car-*.pak packs hold the ones it needs.

Run
  Linux:   ./fr3-play           (needs Vulkan or OpenGL drivers, X11 or Wayland, libxkbcommon-x11 on X11, and
                                 libasound2 for sound; without a sound device it plays silent)
  macOS:   ./fr3-play           (Metal; the first launch may need right-click > Open, as the binary is unsigned)
  Windows: fr3-play.exe         (DirectX 12, Vulkan or OpenGL)

Menu
  Up and down choose a row, left and right change it (mode, track, car, laps, difficulty, gearbox), Enter races,
  M turns the sound off and on, Escape quits.

Keys in a race
  Arrows or WASD drive, Space handbrake, Shift or X boost (Racing Boost and Raceline), E/Q gear up and down (manual
  gearbox), R reset, C camera, B look back, M sound, H hides the key help, F shows the frame rate, Escape back to the
  menu (Enter too, on the results).

Options
  --race  --track ID  --car ID  --mode RACING|RACING_BOOST|ELIMINATION|RACELINE|OVERTAKE  --laps N
  --difficulty 0|1|2  --manual  --autopilot   any of these skips the menu and races at once
  --anisotropy 1..16  --quit-after SECONDS
  --game DIR   play from a full Ford Racing 3 Shuffle game directory instead of the packs (the menu then offers
               every track and car)
  capture --out DIR [--seconds 40] [--shots 1,4,10]   race offscreen and write screenshots, frame times and the
               race's sound as race.wav
