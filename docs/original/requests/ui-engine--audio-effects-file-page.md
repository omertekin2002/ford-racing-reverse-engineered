**File page over a race.** 0x4b3520 does three things when the session is not paused: pause all (0x4722c0), interface sounds go on (0x51ce90), one more mixer step (0x472a90);
when the page closes: resume all (0x4722e0) and one more mixer step (0x4b3596). `fr3_api::sound::SoundEvent` now has `ResumeInterface` and `Mix` for that. Please push in `engine/file.rs`:

- `Event::Show`: `PauseAll`, `ResumeInterface`, `Mix` (now only `PauseAll`: the ACCEPT sound of the key that opened the page would be held as well)
- `Event::Hide`: `ResumeAll`, `Mix`

Your tests expect the lists `[PauseAll]` and `[ResumeAll]` there. Until then the interface sounds stay paused while a file page is open.
