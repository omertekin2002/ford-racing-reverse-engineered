Ford Racing 3 - Rust rebuild (preview)
======================================

The PC game rebuilt in Rust from its machine code (https://github.com/omertekin2002/ford-racing-reverse-engineered, rust/): the menus, the career
with its cups and challenges, quick races, the Ford collection in all 11 modes, the split screen, replays. No original code runs: the program reads
the original game's files, which base.pak and the track-*.pak and car-*.pak packs hold.

Run
  Linux:   ./fr3-play           (needs Vulkan or OpenGL drivers, X11 or Wayland, libxkbcommon-x11 on X11, libudev for pads,
                                 and libasound2 for sound; without a sound device it plays silent)
  macOS:   ./fr3-play           (Metal; not signed by Apple: when macOS blocks the first launch, press Open Anyway in System Settings > Privacy & Security)
  Windows: fr3-play.exe         (DirectX 12, Vulkan or OpenGL)

Keys
  Menus: arrows, Return, Escape. In a race: the keys of the original, which the page OPTIONS > CONTROLS shows and changes. Escape: pause.
  Pads and wheels work as in the original.
  EXIT TO OS of the main menu ends the game. Over the whole monitor Alt+F4 does nothing, as in the original.

Options
  --window 1280x720   a window; without it the game covers the monitor
  --no-intro          without the films at the start
  --language N        0 English, 2 French, 3 German, 4 Italian, 5 Spanish
  --save FILE         another save file; without it SAVEDATA/AUTOSAVE/AUTOSAVE beside the packs, in the format of the original
  --game DIR          the directory of a full game instead of the packs
  --another           starts although a copy of the game runs already
  nomusic, nosound, no_particles    as in the original
  capture --out DIR --steps "wait module=62; sleep 1; shot title"
                      plays key presses without a window and writes pictures and states
