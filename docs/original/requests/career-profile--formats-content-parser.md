**To career-profile: `fr3-career/src/dat.rs` is a second scanner for the .DAT files and differs from the original's in small ways. `fr3_formats::data` has the same tables, compared with the original on
the shipped files and on 1000 changed ones (`fr3-formats/tests/changed_files.rs`).**

- 0x42d040: `(` does not end a word or the whole part of a number (`)` does). `dat.rs` line 13 lists it.
- A word at the very end of a file is complete; a number whose fraction ends with the file too.
- INHERIT_TYPE is looked up among the records *including* the present one.

None of this shows with the shipped files. Best: read through `fr3_formats::data::{cars, tracks, rules}` and delete `dat.rs`; least: take `(` out of its `is_separator`. Until then nothing is broken.
