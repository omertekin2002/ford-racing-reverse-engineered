Ford Racing 3 - Rust rebuild (preview)
======================================

One race on Ford Racing 3 Shuffle's ENGAF track in the Ford GT against five AI rivals, played by an independent
Rust rewrite of the game engine (https://github.com/omertekin2002/ford-racing-reverse-engineered, rust/).
No original code runs: the program reads the original game's files, of which race.pak holds the ones this race
needs.

Run
  Linux:   ./fr3-play           (needs Vulkan or OpenGL drivers, X11 or Wayland, and libxkbcommon-x11 on X11)
  macOS:   ./fr3-play           (Metal; the first launch may need right-click > Open, as the binary is unsigned)
  Windows: fr3-play.exe         (DirectX 12, Vulkan or OpenGL)

Keys
  Arrows or WASD drive, Space handbrake, Shift or X boost, E/Q gear up and down (with --manual), R reset,
  C camera, B look back, H hides the key help, F shows the frame rate, Escape quits.

Options
  --laps N  --difficulty 0|1|2  --manual  --autopilot  --anisotropy 1..16  --quit-after SECONDS
  --game DIR   play from a full Ford Racing 3 Shuffle game directory instead of race.pak (then --track and --car
               pick any of its tracks and cars)
  capture --out DIR [--seconds 40] [--shots 1,4,10]   race offscreen and write screenshots and frame times
