# Ford Racing 3: verified Windows demo analysis

Analysis performed on 10 October 2026. The attached earlier report was used as
a set of hypotheses and build identifiers. Its accompanying scripts and project
were not supplied; the tooling and exports here were produced in this workspace.
[The supplied report](../analysis/user-supplied-report.md) remains reference
material, and its claims of packaged files do not describe this repository.

## Acquisition and identity

The public demo was downloaded over HTTPS from the
[ModDB demo page](https://www.moddb.com/games/ford-racing/downloads/ford-racing-3-demo)
through its `fmt1.dl.dbolical.com` mirror. The page reproduces the publisher's
demo readme. The published archive size and MD5 match the downloaded bytes;
both SHA-256 values also match the supplied report. These matches establish
build consistency, not independent publisher signature authentication.

| Item | Actual verified value |
|---|---|
| Demo archive | `fordracing3demo.zip`, 37,080,961 bytes |
| Archive MD5 | `4736b176575e2ccd238fdff9f966ea6e` |
| Archive SHA-256 | `4bf96967022195519817d91f143c5e1c62e5879a95dd70f5a1cd00ba89b1f84c` |
| Executable | `fr3.exe`, 1,782,784 bytes |
| Executable SHA-256 | `87cc71d881a2723784097108ce2923fe8d0384ea6a8b03fad3e95c5cda52e8b3` |
| Format | PE32, x86, Windows GUI |
| Preferred image base / entry point | `0x00400000` / `0x00534ac2` |
| COFF timestamp | `2004-12-21T16:15:02Z`; header metadata |

Unshield extracted 813 installer-component files without executing game code.
The game-file component contains 773 files totaling 36,701,680 bytes.
[Its manifest](../analysis/demo-file-manifest.json) records every SHA-256.
Retail and console builds are outside this analysis.

## Code exports and ABI corrections

Ghidra 10.3.3's Windows baseline independently reproduced the earlier report's
4,922 detected functions, 152 thunks and 4,770 successful non-thunk exports,
with no decompiler failures. Complete C-like text, function-based assembly,
function metadata and direct call references are in `artifacts/ghidra/`.
These counts include runtime and library code and do not imply complete
function discovery or correct semantics.

Many internal routines take inputs through EAX, EDX, EBX and ECX. This and the
`AUTO`/`DGROUP` section names are consistent with a Watcom-style build; a
particular compiler/version is not proved. The ordinary Windows model produces
missing arguments, `extraout_` values and spurious EDX:EAX combined returns.

[The selected annotated exports](../analysis/annotated/selected.c) label 25
routines and explicitly correct parameter storage where checked. Integer readers
return through EAX; floating readers use ST0. Internal copy helpers receive
EAX destination and EDX source. `__cdecl` serves as Ghidra's base prototype for
these custom-storage signatures; it is not a claim that those parameters use
the ordinary C stack ABI. Uncorrected callees can still degrade selected output.
Original instruction bytes take precedence over decompiler expressions.

The baseline missed the tyre cleanup callback at `0x00523dc0`. Its pointer is
passed by the tyre loader at `0x0052382f`; its code checks and frees the five
table pointers. The annotated program explicitly creates this function, so it
has one more identified function than the preserved baseline. The exported
GZF was imported into a separate project without reanalysis, confirming that
its labels, EAX/EDX storage and float/ST0 return survived.

There are 189 static imports across 11 DLLs. Selected DirectX initialization
at `0x00409b80` loads graphics/input/sound DLLs dynamically. Embedded module
source paths provide context, but recovered names in this project are analyst
labels rather than original symbols. Addresses throughout are preferred virtual
addresses, not file offsets.

## Tags, records and resource formats

The actual table at `0x00594d94` contains 363 pointers to application tag names,
starting with `FIRST_APPLICATION_TAG` and ending with `WIDTH`.
[All tags and numeric IDs](../analysis/tags.json) were re-extracted from the
hash-pinned executable. The text databases use colon-prefixed tags and `:TYPE`
records.

[`scripts/text_database.py`](../scripts/text_database.py) strictly parses the
three car databases, `ENGDATA.DAT`, `GEARDATA.DAT` and `TYREDATA.DAT`, and writes
them to `artifacts/text-databases/` as raw records with the source SHA-256. The
demo yields 56 engine and 14 gearbox records. There are 43 two-column torque arrays
of 5 to 10 rows and 51 `:INHERIT_TYPE` references, each naming an earlier record.
Every gearbox has the same 9 tags. The module docstring lists the exact grammar
and every rejected construct; tags must exist in the executable's registry.

One `ENGDATA.DAT` line, `INHERIT_TYPE DEFAULT_TRACK` in record `INDIGO`, lacks
the leading colon. The parser keeps such a line in the record's `untagged` list
rather than treating it as inheritance. Static instruction evidence, described in
[The ASCII tag reader and INDIGO's line](#the-ascii-tag-reader-and-indigos-line),
supports reading it as inheritance, and the engine data applies it on that
evidence alone (see [Engine inheritance](#engine-inheritance)); nothing has been
run. Other non-tag lines outside a value block are rejected.

`TYREDATA.DAT` yields 109 tyre records, 108 with `:INHERIT_TYPE`. It has one
9×11 longitudinal and one 10×21 lateral combined table, and three 10×2 blocks
each of vertical load and camber thrust. Its 40 `:SOUND_INFO` entries (14 in
`DEFAULT_ROAD`, 14 in `DEFAULT_OFFROAD`, 12 in `DEFAULT_TRACK`) each nest a
sample `:TYPE`, a `:VALUE` row count of 10 with that many index/value rows, and
a closing `:START_RPM`. `VALUE`, `TYPE` and `END` are not registry tags, so the
grammar, not the indentation, decides that `:TYPE` names a sample inside an
entry and a record outside one. The parser keeps each record's entries in file
order and checks the row count against `:VALUE`.

The parser resolves tyre inheritance for the five tables, as described in
[Tyre table inheritance](#tyre-table-inheritance), and for the scalar fields
with a byte-checked store, as described in
[Tyre scalar inheritance](#tyre-scalar-inheritance). It maps every engine tag the
demo uses to its byte-checked payload offsets and the C layout below, as described
in [New finding: engine stores and copy](#new-finding-engine-stores-and-copy), and
resolves each inheriting engine's effective fields from them, as described in
[Engine inheritance](#engine-inheritance). It maps every gearbox tag to its
byte-checked payload offset the same way, as described in
[New finding: gearbox stores and copy](#new-finding-gearbox-stores-and-copy). It
applies the colon-less `INDIGO` line on static instruction evidence only, and
does not resolve gearbox inheritance (no demo gearbox inherits) or handle the
other text files. The meaning of the
sound table's first fifteen words, described below, is still unknown.

The engine loader at `0x005227f0` allocates a `0xb0`-byte payload, and the gearbox
loader at `0x00523220` allocates `0x34` bytes. Every engine and every gearbox
payload field from `+0x14` on is now byte-checked (see the next two sections), so
neither layout is transcribed any more. The engine record's derived `+0x2c` and `+0xa4` values and the
floating intermediate precision still need gameplay-level interpretation.

[The recovered C header](../recovered/fr3_database_layouts.h) expresses engine,
gearbox and tyre layouts with fixed-width address fields and compile-time size
and offset assertions. These are in-memory structures, not proven save-file
schemas or native pointers on this 64-bit analysis machine.

The compressed resources have a little-endian decoded-length word followed by
a complete zlib stream. Strict decoding independently reproduced 146 resources,
totaling 56,325,649 decoded bytes. The decoder bounds output and checks stream
termination, the exact length, integrity and trailing bytes. The
[decoded manifest](../analysis/unpacked-manifest.json) preserves the hashes.

PCG collections have a 16-byte header and 16-byte directory entries. The payload
base is `(16 + count*16 + 127) & ~127`, consistent with the instructions at
`0x00423b20`. Each graphic has a 128-byte header; width/height occur at `+8`/`+12`
and its declared payload size at `+0x28`. Actual indexing reproduced 62 collections
and 654 entries. `_loadbar` and `_loadbr2` in the loading collection each have
1,024 bytes beyond the declared payload; their meaning remains unresolved.
Inner mesh, texture and pixel encodings are not converted to standard formats.

## New finding: engine stores and copy

[The engine loader](../analysis/selected/load_engine_database.asm) reads one tag
at a time and dispatches on its registry ID through a tree of `cmp eax, <id>`
branches. The record-creating branch keeps the allocated node in `EDI` and moves
it `0x20` bytes past the node header to the payload (`0x00522c03`, `0x00522c0f`),
so every handler stores at `EDI + offset`. Each of the 20 engine tags below has
its own compare, whose immediate is the tag's ID in `analysis/tags.json`, and a
handler that writes only the offsets listed. `ENGINE_FIELD_STORES` in
[the parser](../scripts/text_database.py) records them, and
[`field-evidence.json`](../analysis/selected/field-evidence.json) byte-checks
every compare and store against `fr3.exe`:

| Tag | ID | Compare | Offset | Width | Store | Notes |
|---|---|---|---|---|---|---|
| `LOCATION_TYPE` | `0xa5` | `0x00522b54` | `+0x14` | byte | `0x00522b70` | enum word from the table at `0x00597408` |
| `FUEL_CUTOFF` | `0x8a` | `0x00522ae2` | `+0x1c` | float | `0x00522b15` | |
| `ENGINE_BRAKING` | `0x7f` | `0x0052285d` | `+0x20` | float | `0x00522ada` | |
| `TORQUE_MODIFIER` | `0x119` | `0x00522a00` | `+0x24` | float | `0x00522a0e` | |
| `ROUGHNESS` | `0xe4` | `0x005228f6` | `+0x28` | float | `0x0052290e` | |
| `TORQUE_ARRAY` | `0x118` | `0x005228ef` | `+0x3c`, 18 slots | float | `0x00522969` | may derive `+0x2c` at `0x005229c1` or `0x005229f8` |
| `MAX_RPM` | `0xb0` | `0x005228b1` | `+0x30` | float | `0x00522a76` | |
| `CAPACITY` | `0x37` | `0x00522bd0` | `+0x34` | float | `0x00522be0` | |
| `TICKOVER_RPM` | `0x112` | `0x00522a53` | `+0x38` | float | `0x00522a65` | |
| `MAX_TURBO_PRESSURE` | `0xb1` | `0x00522a7e` | `+0x84` | float | `0x00522a8c` | |
| `FLYWHEEL_MASS` | `0x87` | `0x00522ae9` | `+0x88` | float | `0x00522b01` | |
| `FLYWHEEL_RADIUS` | `0x88` | `0x00522b78` | `+0x8c` | float | `0x00522b8a` | |
| `ACCELERATOR_SPEED` | `0x1` | `0x00522866` | `+0x90` | float | `0x00522b9e` | |
| `NUMBER_OF_TURBOS` | `0xc8` | `0x005228aa` | `+0x94` | byte | `0x005228e4` | |
| `NUMBER_OF_CYLINDERS` | `0xc6` | `0x00522a97` | `+0x95` | byte | `0x00522aa9` | |
| `ASPIRATION_TYPE` | `0x10` | `0x00522ba9` | `+0x98` | dword | `0x00522bc5` | enum word from the table at `0x005973f8` |
| `MAX_AIRFLOW` | `0xab` | `0x00522856` | `+0x9c` | float | `0x005228a2` | |
| `TURBO_MASS` | `0x15b` | `0x00522a16` | `+0xa0` | float | `0x00522a28` | derives `+0xa4` at `0x00522a48` or `0x00522c4e` |
| `MAX_FUELFLOW` | `0xae` | `0x00522ab4` | `+0xa8` | float | `0x00522ac6` | |
| `MAX_DELTA_FUELFLOW` | `0xad` | `0x005228bc` | `+0xac` | float | `0x005228d0` | |

Two handlers do more than store the declared value:

- `TORQUE_ARRAY` first zero-fills the `0x48` bytes at `+0x3c` by calling the
  fill routine at `0x00534690` with size `0x48`, destination `EDI + 0x3c` and
  value 0 (`0x0052291c`–`0x00522926`). It then derives a row count from the
  `MAX_RPM` value at `+0x30` (`0x0052292b`), so the count depends on whatever
  `+0x30` holds when the tag is parsed: the record's own `MAX_RPM` if declared
  earlier, a value an earlier `INHERIT_TYPE` copied, or zero. For each row it
  keeps the first column only in a stack temporary (`0x00522961`) and stores the
  second at `+0x3c + 4 * row`, through a pointer that starts at the record and
  steps by 4 (`0x00522952`, `0x0052295b`, `0x00522969`). The loop compares only
  with that count, not with the 18 slots. Afterwards it may write a derived
  `+0x2c`, but both stores are conditional. `0x005229c1` runs only for a row
  whose value beats the best so far, and not at all when `MAX_RPM` is not above
  zero (`0x00522980`, `0x005229b6`). `0x005229f8` runs only when `+0x2c` and
  `+0x30` differ by less than the float at `0x00581d20` (`0x005229e9`). When
  neither runs, `+0x2c` keeps what an earlier `INHERIT_TYPE` copied, or zero.
  Like the row count, this uses `+0x30` as it is when the tag is parsed: a later
  `MAX_RPM` does not re-derive it.
- `TURBO_MASS` stores `+0xa0`, then writes `1 / (+0xa0)` at `+0xa4`
  (`0x00522a48`), or `1.0` when `+0xa0` is zero (`0x00522c4e`).

Neither derived value is computed here.

`INHERIT_TYPE` (`0x9c`, compare `0x00522b1d`) reads a name and looks the parent
up by it (`call 0x00522d70` at `0x00522b3c`). It keeps the parent in `ECX` and
passes it in `EDX`, with the record in `EAX` (`0x00522b41`–`0x00522b45`), to
[the engine copy](../analysis/selected/copy_engine_record.asm)
(`call 0x00522c80` at `0x00522b47`), then stores the parent at `+0x18`
(`0x00522b4c`). The copy saves and restores `ECX` (`0x00522c81`, `0x00522d69`),
so that store writes the parent. The copy keeps the record in `EBX` and moves,
from the parent:

| Copied | How | Sites |
|---|---|---|
| byte `+0x14` | `mov al, [edx + 0x14]`, `mov [ebx + 0x14], al` | `0x00522c8b`, `0x00522c91` |
| dwords `+0x1c`–`+0x38` | eight load/store pairs through `EAX` | `0x00522c97`–`0x00522cc4` |
| `+0x3c`–`+0x83`, the 18 torque slots | `ECX = 0x48`, `ESI`/`EDI` = parent/record `+ 0x3c`, then `0x48 >> 2` = `0x12` dwords by `movsd` and `0x48 & 3` = 0 bytes by `movsb`, both with an `F2` repeat prefix | `0x00522c86`, `0x00522c8e`, `0x00522c94`, `0x00522cc8`–`0x00522cd4` |
| dwords `+0x84`–`+0x90` | four pairs | `0x00522cd7`–`0x00522d01` |
| bytes `+0x94`, `+0x95` | two pairs through `AL` | `0x00522d07`–`0x00522d19` |
| dwords `+0x98`–`+0xac` | six pairs | `0x00522d1f`–`0x00522d61` |

That is exactly the stored and derived offsets above, `+0x2c` and `+0xa4`
included. The copy leaves alone the name (`+0x00`–`+0x13`), `+0x18`, and the
padding at `+0x15`–`+0x17` and `+0x96`–`+0x97`. `ENGINE_COPY` records the call,
the copied offsets with their widths and the block.

`verify_text_databases()` checks this on the real demo:

- `engine_evidence_problems()` checks that each compare immediate equals the
  tag's ID in `analysis/tags.json`. Every cited site must be in
  `field-evidence.json`, inside its routine, and decode as the listed store,
  zero-fill, enum table or `INHERIT_TYPE` setup. Each offset needs at least one
  store site, each store site's claim must name its tag, and every byte-checked
  write to the record in the loader must be a mapped site. Every copy store must follow a
  load of the same parent offset into the same register. The copy must move
  exactly `ENGINE_COPY`'s offsets, and the bytes it writes must equal the bytes
  the mapped tags store, without the name or `+0x18`.
- `engine_layout_problems()` checks that each mapped offset is the
  `Fr3EngineRecord` field named in the map, with that width, in
  [the C header](../recovered/fr3_database_layouts.h). The header must
  `_Static_assert` each offset. This check corrected the header: `+0xa8` is
  `MAX_FUELFLOW` and `+0xac` is `MAX_DELTA_FUELFLOW`, and the earlier
  transcription had swapped their names.
- Every tag the demo's `ENGDATA.DAT` uses must be mapped, apart from `TYPE`,
  `INHERIT_TYPE` and `END`. Otherwise verification fails and names the tag. All
  21 tags in the demo are covered: the 20 above plus `INHERIT_TYPE`.

A unit test also follows the compare tree in the committed
`load_engine_database.asm`, so it runs without the demo. Each mapped ID reaches its handler through the
listed compare, and each handler writes exactly the mapped sites. Every other
registry ID reaches the default branch.

### Engine inheritance

The stores and copy above give engines the same model as
[tyre scalars](#tyre-scalar-inheritance), over every mapped field. In file order,
each record starts zero-filled; each tag in `ENGINE_FIELD_STORES` stores its
declaration at its offsets; `INHERIT_TYPE` copies the parent's current state over
every offset `ENGINE_COPY` covers, the torque block included. A field ends up
holding the record's own declaration when it follows `INHERIT_TYPE`, and
otherwise the parent's effective value at copy time, recursively. A declaration
made before `INHERIT_TYPE` is overwritten. As for tyres, the model assumes nothing
outside the loader writes a loaded record later; that code is not examined.

Three cases differ from tyres:

- `TORQUE_ARRAY` zero-fills all 18 slots before it stores rows, so a record's own
  table replaces the parent's whole block and never mixes rows with it. A record
  without one keeps the parent's rows. Because the row count is read from `+0x30`
  as the tag is parsed, each torque entry also names the `MAX_RPM` declaration
  (record and line) that was in the record at that moment: its own, an inherited
  one, or the zero fill.
- `+0xa4` is rewritten from `TURBO_MASS` whenever that tag is parsed, so its
  entry names the `TURBO_MASS` declaration that produced it.
- `+0x2c` may or may not be rewritten by `TORQUE_ARRAY` (the conditions above),
  so its entry is labelled conditional and lists every possible origin: the
  `TORQUE_ARRAY` declaration in effect, then whatever the offset held before,
  down the chain to the root's zero fill. It does not pick one.

Neither derived value is computed.

`effective_engine_fields()` replays this and `text_database.py` writes it to
`engines.json` as `effective_fields`. For each of the 52 inheriting engines, the
51 with `:INHERIT_TYPE` and `INDIGO` through its applied colon-less line, it
gives the `INHERIT_TYPE` line and parent, `colon` (`false` for `INDIGO`, with the
`basis` below) and, for each of the
20 mapped tags, the payload `offsets` and a `status` (`declared`, `inherited` or
`not declared (zero-filled)`, as for tyres). Declared and inherited fields give
the declared text `values` (and the `rows` of a torque array), the `source`
record, its `source_line` and the `path` from the engine to the source.
`TORQUE_ARRAY` adds `max_rpm`, and `TORQUE_ARRAY` and `TURBO_MASS` add `derived`
entries for `+0x2c` and `+0xa4`, each with a `conditional` flag and its
`origins`. `overwritten` and `unmapped` list early declarations and tags with no
mapped store. No units, physics or row positions are computed.

`engine_fields_by_recursion()` derives the same entries a second way, parent
first by recursion over earlier records, and `verify_text_databases()` checks on
the real demo that:

- the effective record set is exactly the 52 inheriting engines: the 51 with
  `:INHERIT_TYPE` and `INDIGO`, whose colon-less line is applied from line 1410
  to `DEFAULT_TRACK` without overwriting anything;
- the two derivations agree;
- nothing is overwritten and no tag is unmapped;
- every torque table was parsed with its own record's `MAX_RPM`;
- the per-tag status counts equal `ENGINE_FIELD_COUNTS`.

In the demo no field is zero-filled, because the four roots declare all 20
tags. 39 inheriting engines declare their own `TORQUE_ARRAY`, each after its own
`MAX_RPM`; the other 13 inherit the table. Of the 1,040 fields, 274 are declared
by the engine itself, 526 come from its direct parent, 137 from two levels up and
103 from three. `INDIGO` adds one declared field for each of the four tags it
declares and one inherited field for each of the other 16:

| Tag | Declared | Inherited |
|---|---|---|
| `TORQUE_MODIFIER` | 52 | 0 |
| `TORQUE_ARRAY`, `MAX_RPM` | 39 each | 13 each |
| `ASPIRATION_TYPE` | 19 | 33 |
| `ROUGHNESS` | 16 | 36 |
| `CAPACITY`, `MAX_TURBO_PRESSURE`, `NUMBER_OF_TURBOS`, `TURBO_MASS` | 14 each | 38 each |
| `FUEL_CUTOFF`, `NUMBER_OF_CYLINDERS` | 8 each | 44 each |
| `FLYWHEEL_MASS` | 7 | 45 |
| `LOCATION_TYPE`, `TICKOVER_RPM` | 6 each | 46 each |
| `FLYWHEEL_RADIUS`, `MAX_FUELFLOW` | 4 each | 48 each |
| `ACCELERATOR_SPEED`, `MAX_AIRFLOW`, `MAX_DELTA_FUELFLOW` | 3 each | 49 each |
| `ENGINE_BRAKING` | 1 | 51 |

A shared parent does not make two engines behave identically: each engine's
own declarations replace the parent's.

`INDIGO`'s colon-less line is applied through a narrow, committed allow-list,
`APPLIED_UNTAGGED_INHERIT`: record `INDIGO`, line 1410, tokens `INHERIT_TYPE
DEFAULT_TRACK`, basis *static instruction evidence*, pointing at
`questions.html#indigo` and the `INDIGO_GAPS` sites (now in
`scripts/indigo_evidence.py`, shared with the Open questions page).
`with_applied_inherits()` adds the line as `INDIGO`'s `INHERIT_TYPE` for both
derivations; the parsed record keeps it verbatim in `untagged`. The build fails
rather than apply it when the line is not exactly as listed (line and tokens),
when `INDIGO` also has a `:INHERIT_TYPE`, or when any `INDIGO_GAPS` site is
missing from `field-evidence.json`. No other colon-less line is applied.
`INDIGO`'s `effective_fields` entry has `inherit_type` `{"line": 1410,
"parent": "DEFAULT_TRACK", "colon": false, "basis": {...}}`; the colon-tagged
entries have `"colon": true`. `untagged_inherit_consequences()` still writes, as
`untagged_inherit_consequences`, both readings for each of the 16 mapped tags
`INDIGO` does not declare, `if_ignored` (zero-filled) and `if_applied`, now with
`status: "applied"` and the same `basis`; any other root's colon-less line keeps
`status: "unresolved"`. Nothing has been run, so the question stays on the
[Open questions page](#open-questions).

### The ASCII tag reader and INDIGO's line

This is static instruction evidence: bytes of the pinned `fr3.exe`, checked in
[`field-evidence.json`](../analysis/selected/field-evidence.json) and the bounded
`.asm` files under `analysis/selected/`. Nothing was run. The routine labels are
the analyst's. It follows how the engine loader reads a tag, to show whether a
missing colon changes the result.

- **Which reader.** The engine loader passes reader type `EBX = 0`
  (`0x00522828`), `EAX = 0xd` and the name `cars\engdata` (data site
  `0x00581cb4`) to the wrapper at `0x004f8fb0`, which calls the reader opening
  at `0x0042e920` with `EBX` and `EDX` unchanged (`open_database_file.asm`).
  That routine keeps `EBX` as the reader type (`0x0042e92f`), jumps through the
  table at `0x0042e910` (a data site) and, for type 0, formats
  `data\ascii\%s.dat` (`0x0054bb30`) and stores 0 as the reader's first dword
  (`0x0042e984`; `open_database_reader.asm`). The loader then calls
  `fr3_next_tag` at `0x0042e530` with that reader and `EDX = 2`
  (`0x00522848`–`0x0052284f`). It reads the type dword (`0x0042e535`) and calls
  `0x0042d0a0` for type 0 (`0x0042e547`) and `0x0042da50` for type 1
  (`next_tag.asm`). That is why `0x0042d0a0` is labelled the ASCII tag reader
  (`read_ascii_tag.asm`).
- **`:` before a token.** The reader first calls `0x0042cfc0`
  (`skip_ascii_separators.asm`). It reads again for tab, LF, CR, space, `(`,
  `)`, `,`, `;` and `{`, and gives any other character back, `:` included. The
  reader's loop then reads `:`. Its byte in the character table at
  `0x00597a6d` is `0x0c` (data site `0x00597aa7`), with no `0xc0` bit
  (`0x0042d125`). `:` is not `!` (`0x0042d212`), the byte has no `0xe0` bit
  (`0x0042d21f`), and `:` is not `-` or `+` (`0x0042d25e`, `0x0042d262`) and none
  of `[`, `=`, `}` or `]` (`0x0042d230`–`0x0042d24e`). So the reader keeps it
  only as the previous character (`0x0042d256`) and reads on (`0x0042d259`). `I`
  has the byte `0x48` (`0x00597ab6`), which has the `0x40` bit, so the token
  starts there unless the previous character is `\` (`0x0042d132`).
- **Where the token ends.** Each following character goes to the delimiter test
  at `0x0042d040` (`0x0042d17f`; `is_ascii_delimiter.asm`). It returns 1 for `:`
  (`0x0042d05e`, `0x0042d072`) and space (`0x0042d08e`) and 0 for `_`
  (`0x0042d080`, `0x0042d083`). So `INHERIT_TYPE` is collected whole and ends at
  the space, and a `:` after a token would end it.
- **The name lookup.** The token and mode 2 go to `0x0042d310` (`0x0042d1e7`),
  which calls `0x0042e890`. Only a result of `-0x12`, nothing found, leads to a
  second call with mode 1 (`0x0042d338`). Mode 2's table is registered at
  `0x004fa484` (`register_application_tags.asm`): the tag registry at
  `0x00594d94` with `0x16b`. So `0x0042e890` searches entries 1 to `0x16a`
  (`0x0042e8bb`, `0x0042e8ca`) with the binary search at `0x0042f440`. Its
  compare at `0x00534980` adds `0x20` to `A`–`Z` in both strings first, so case
  is ignored and the token is not changed. The same search run over
  `analysis/tags.json` returns `0x9c` for `INHERIT_TYPE`: the registry entry at
  `0x00595004`, which points to the string at `0x00564390`.
- **`0x0042d2a0`.** It reads up to the next `:`, gives the `:` back and calls the
  ASCII tag reader (`skip_to_colon_and_read_tag.asm`). Its only direct call in
  the committed spans is at `0x0042e5ff`, in `0x0042e5a0` (`seek_tag.asm`). No
  committed span on the tag path calls either routine, so it is not on
  `ENGDATA.DAT`'s tag path. Only direct calls in those spans were searched.
- **The dispatch.** `0x9c` is the ID the engine loader compares at `0x00522b1d`.
  That branch looks up the parent (`0x00522b3c`) and calls the engine copy
  (`0x00522b47`), as described above for `:INHERIT_TYPE`.

So, as static instruction evidence, `INHERIT_TYPE DEFAULT_TRACK` gives the same
token and tag ID as `:INHERIT_TYPE DEFAULT_TRACK` and reaches the same copy:
`INDIGO` would inherit from `DEFAULT_TRACK`, the second reading on the
[Open questions page](#open-questions). The reading is **applied on static
instruction evidence**: `engines.json`, `ENGINE_FIELD_COUNTS`,
`effective_fields`, the engine page, Compare records and the entrance answers
give `INDIGO` `DEFAULT_TRACK`'s effective values for the 16 tags it does not
declare, each labelled with that basis and linked to `questions.html#indigo`
(see [Engine inheritance](#engine-inheritance)). No run confirms it.

## New finding: gearbox stores and copy

[The gearbox loader](../analysis/selected/load_gearbox_database.asm) allocates
its `0x34`-byte payload (`mov edx, 0x34` at `0x00523234`, then
`call 0x0042ed50` at `0x00523242`). Its record-creating branch keeps the node in
`EDI`, moves it `0x20` bytes past the node header and reads the name into the
payload's first `0x14` bytes (`0x005233fe`–`0x00523411`), so every handler
stores at `EDI + offset`. The dispatch is a tree of range compares: where a tag's
compare is followed by a `jge`, the handler is selected by the `jg` at the
`jge`'s target not jumping, which leaves only that ID. Each of the nine gearbox
tags has the compare below, whose immediate is the tag's ID in
`analysis/tags.json`, and a handler that writes only the offset listed.
`GEARBOX_FIELD_STORES` in [the parser](../scripts/text_database.py) records them,
and [`field-evidence.json`](../analysis/selected/field-evidence.json) byte-checks
every compare, selecting `jg`, reader call, enum table and store against
`fr3.exe`:

| Tag | ID | Compare | Offset | Width | Store | Read as |
|---|---|---|---|---|---|---|
| `CLUTCH_SPEED` | `0x5f` | `0x00523289`, then `jg` `0x005232c1` | `+0x14` | float | `0x005232ca` | float (`call 0x0042e680` at `0x005232c5`), `fstp` |
| `CLUTCH_MAX_POWER` | `0x5e` | `0x005233cb` | `+0x18` | float | `0x005233db` | float (`0x005233d6`), `fstp` |
| `TORQUE_SHIFT` | `0x11a` | `0x00523310`, then `jg` `0x00523343` | `+0x1c` | float | `0x0052334c` | float (`0x00523347`), `fstp` |
| `DRIVE_SPLIT` | `0x76` | `0x00523378` | `+0x20` | float | `0x00523388` | float (`0x00523383`), `fstp` |
| `TRANSMISSION_TYPE` | `0x159` | `0x00523354` | `+0x24` | dword | `0x00523370` | enum word (`call 0x0042e820` at `0x0052336b`) from the table at `0x0059743c` (`0x00523364`) |
| `DIFF_TYPE` | `0x6d` | `0x005232d4` | `+0x28` | dword | `0x005232f0` | enum word (`0x005232eb`) from the table at `0x00597460` (`0x005232e4`) |
| `DRIVE_TYPE` | `0x77` | `0x005232cf`, then `jg` `0x005232f5` | `+0x2c` | dword | `0x00523308` | enum word (`0x00523303`) from the table at `0x0059744c` (`0x005232fc`) |
| `ANTI_WHEELSPIN` | `0xf` | `0x005233ac` | `+0x30` | byte | `0x005233c3` | float (`0x005233b3`) passed to `0x005352fa` (`0x005233b8`), `fistp` to `[ebp - 0x18]` (`0x005233bd`), low byte via `AL` (`0x005233c0`) |
| `ANTI_WHEELSKID` | `0xe` | `0x0052328e`, then `jg` `0x00523390` | `+0x31` | byte | `0x005233a4` | the same, at `0x00523394`, `0x00523399`, `0x0052339e`, `0x005233a1` |

`INHERIT_TYPE` (`0x9c`, compare `0x00523317`) reads a name of up to `0x14`
bytes into a stack buffer (`0x0052331e`–`0x00523328`), passes that buffer to
the parent lookup (`call 0x005234b0` at `0x00523330`), and calls
[the gearbox copy](../analysis/selected/copy_gearbox_record.asm) with the parent
in `EDX` and the record in `EAX` (`0x00523335`–`0x00523339`). Then it jumps back
to the next tag (`0x0052333e`). Unlike the engine loader it stores no parent
address: `+0x18` is `CLUTCH_MAX_POWER`. The copy saves `EBX` and `ECX`
(`0x00523470`, `0x00523471`, restored at `0x005234a8`, `0x005234a9`) and moves,
from the parent to the record (`EAX`):

| Copied | How | Sites |
|---|---|---|
| dwords `+0x14`–`+0x2c` | seven load/store pairs through `ECX`, `+0x1c` first | `0x00523472`–`0x00523499` |
| byte `+0x30` | `mov bl, [edx + 0x30]`, `mov [eax + 0x30], bl` | `0x0052349c`, `0x0052349f` |
| byte `+0x31` | `mov dl, [edx + 0x31]`, `mov [eax + 0x31], dl` | `0x005234a2`, `0x005234a5` |

That is exactly the nine stored offsets. The copy leaves alone the name
(`+0x00`–`+0x13`) and `padding_32` (`+0x32`–`+0x33`). `GEARBOX_COPY` records
the `INHERIT_TYPE` path and the copied offsets with their widths. No demo
gearbox declares `:INHERIT_TYPE` (`verify_text_databases()` requires exactly the
nine tags on all 14), so the copy resolves no values; it documents what the
game would do.

`verify_text_databases()` checks this on the real demo:

- `GEARBOX_FIELD_STORES` must cover exactly the nine gearbox tags.
- `gearbox_evidence_problems()` checks that each compare immediate equals the
  tag's ID in `analysis/tags.json`, and each selecting site is a `jg` whose
  claim names the tag. Every cited site must be in `field-evidence.json`, inside
  its routine, and decode as the listed reader call, enum table, conversion or
  store of the read register (`ST0`, `EAX` or `AL`). Each store site's claim must
  name its tag, and every byte-checked write to the record in the loader must be
  a mapped site. The allocation, name read and `INHERIT_TYPE` path must have
  the listed bytes. Every copy store must follow a load of the same parent
  offset into the same register, the copy must move exactly `GEARBOX_COPY`'s
  offsets, and the bytes it writes must equal the bytes the tags store, without
  the name or padding.
- `gearbox_layout_problems()` checks that each mapped offset is the
  `Fr3GearboxRecord` field named in the map, with that width, in
  [the C header](../recovered/fr3_database_layouts.h), which must
  `_Static_assert` all nine offsets.

A unit test follows the compare tree in the committed
`load_gearbox_database.asm` without the demo. Each mapped ID reaches its handler
through the listed compare, and each handler calls its reader and writes exactly
the mapped site. `INHERIT_TYPE` writes nothing to the record, and every other
registry ID reaches the default branch.

## New finding: car references

The demo's `DATA/ASCII/CARS/CARDATA.DAT` holds 55 `:CAR_TYPE` records. Each
names an engine, a gearbox, a front and back tyre, a brake, a body and a car
setup.
`parse_cars()` in
[the parser](../scripts/text_database.py) reads it with the same rules as the
other databases, with these differences:

- A record starts with `:CAR_TYPE`, not `:TYPE`.
- A name must fit the loader's `0x20`-byte name read (31 characters and the NUL).
- `:CAR_PERFORMANCE` (one word and one number) and `:VALID_LIVERY` may repeat.
  Every occurrence is kept, in file order with its line, under the record's
  `repeated` lists. Any other tag that repeats is refused.
- A tag with no value and a line that does not start with a tag are refused.
- A value that is not a number may start with a digit (`46_CONVERTIBLE`).

`text_database.py` writes `cars.json` beside the other three outputs, with
the source SHA-256. Its `references` give, for each car and reference tag, the
name as written and its line, the record it resolves to and the line that
declares it, the lookup and record offset below, and the basis. The engine,
gearbox, tyre, brake, body and setup outputs are unchanged.

[The car loader](../analysis/selected/load_car_database.asm) at `0x00520a60`
opens `"cars\cardata"` (`0x00520a9c`, data at `0x00581884`). It creates its
database with a `0x1bc`-byte payload (`0x00520a75`, `call 0x0042ed50` at
`0x00520a8d`) and keeps it at `0x005973c8` (`0x00520aa1`). `:CAR_TYPE` (`0x4d`,
`cmp` at `0x00520db1`, `jne` not taken at `0x00520db4`) allocates a node
(`0x00520dc6`), keeps it in `ECX` (`0x00520dd4`) and links it with
[`0x0042efd0`](../analysis/selected/link_database_record.asm) (`0x00520dd6`),
which saves and restores `ECX`. The branch points `ESI` `0x20` past the node
header, at the payload (`0x00520de1`), and reads the name into `0x20` bytes at
payload `+0x03` (`0x00520de4`–`0x00520df0`). The link stores the database's
first record at database `+0x10` and each node's next at node `+0x10`
(`0x0042efe2`–`0x0042effd`).

Each reference handler reads a name of up to `0x40` bytes into the stack buffer
at `EBP - 0x64` and passes that buffer to a lookup. It stores the record the
lookup returns at car payload (`ESI`) `+ offset`. The dispatch is a tree of
signed range compares. `CAR_REFERENCE_STORES` records, for each tag, the path
from a `cmp eax, <imm>` through the jumps that read its flags to the handler.
The tag ID each path admits is derived from those bytes, not taken from a lead:

| Tag | ID | Path to the handler | Name read | Lookup | Offset | Store |
|---|---|---|---|---|---|---|
| `CAR_ENGINE_TYPE` | `0x42` | `cmp 0x42` (`0x00520e95`), `jge` taken (`0x00520e98`), `jg` not taken (`0x00520eb5`) | `0x00520eb7`–`0x00520ec1` | `0x00522d70` (`0x00520ec9`) | `+0x1a8` | `0x00520ece` |
| `CAR_FRONT_TYRE_TYPE` | `0x43` | the same `cmp 0x42`, `jge` and `jg` taken, then `cmp 0x44` (`0x00520f04`) and its `jge` not taken (`0x00520f07`): above `0x42` and below `0x44` | `0x00520f09`–`0x00520f13` | `0x005240e0` (`0x00520f1b`) | `+0x1b4` | `0x00520f20` |
| `CAR_GEARBOX_TYPE` | `0x44` | `cmp 0x44` (`0x00520f04`), `jge` taken (`0x00520f07`), `jg` not taken (`0x00520f56`) | `0x00520f58`–`0x00520f62` | `0x005234b0` (`0x00520f6a`) | `+0x1ac` | `0x00520f6f` |
| `CAR_BACK_TYRE_TYPE` | `0x3b` | `cmp 0x3b` (`0x0052102e`), `jge` taken (`0x00521031`), `jg` not taken (`0x00521093`) | `0x00521095`–`0x0052109f` | `0x005240e0` (`0x005210a7`) | `+0x1b8` | `0x005210ac` |
| `CAR_BRAKE_TYPE` | `0x3e` | `cmp 0x3e` (`0x00520ad7`), `jge` taken (`0x00520ada`), `jg` not taken (`0x00520e46`) | `0x00520e48`–`0x00520e52` | `0x00520a20` (`0x00520e5a`) | `+0x198` | `0x00520e5f` |
| `CAR_BODY_TYPE` | `0x3d` | the same `cmp 0x3b` and `jge` as `CAR_BACK_TYRE_TYPE`, its `jg` taken (`0x00521093`: above `0x3b`), then `cmp 0x3d` (`0x005210e2`) and its `jne` not taken (`0x005210e5`) | `0x005210eb`–`0x005210f5` | `0x005202b0` (`0x005210fd`) | `+0x194` | `0x00521102` |
| `CAR_SETUP_TYPE` | `0x4b` | `cmp 0x48` (`0x00520ad2`), `jge` taken (`0x00520ad5`), `jg` taken (`0x00520b13`: above `0x48`), `cmp 0x9a` (`0x00520b25`) and its `jge` not taken (`0x00520b2a`), `cmp 0x4c` (`0x00520b2c`) and its `jge` not taken (`0x00520b2f`), `cmp 0x4a` (`0x00520b35`), its `jl` not taken (`0x00520b38`) and its `jg` taken (`0x00520b3a`): above `0x4a` and below `0x4c` | `0x005211a8`–`0x005211b2` | `0x00524ae0` (`0x005211ba`) | `+0x19c` | `0x005211bf` |

`CAR_FRONT_TYRE_TYPE` has no compare of its own: its handler is the
fall-through of the `jge` after `cmp eax, 0x44`, reached only from above
`0x42`. `CAR_SETUP_TYPE` has none either: its handler is the target of the
`jg` after `cmp eax, 0x4a`, reached only from below `0x4c`. The second call of
`0x005240e0` belongs to `CAR_BACK_TYRE_TYPE` and stores `+0x1b8`, the record's
last dword.

For `CAR_BRAKE_TYPE`, `CAR_BODY_TYPE` and `CAR_SETUP_TYPE` the map also records
what the handler does with what its lookup returned (`missing` in
`CAR_REFERENCE_STORES`). After the store each runs `test eax, eax` and a `jne`
back to the head of the tag loop at `0x00520ac4` (brake `0x00520e65` and
`0x00520e67`, body `0x00521108` and `0x0052110a`, setup `0x005211c5` and
`0x005211c7`). When the lookup returned 0 it falls through to:

- `mov edx, <n>`, `mov eax, 0x00581894` and `xor ebx, ebx`, then
  `call 0x0040a580` (brake `0x00520e6d`–`0x00520e79` with `0x127`, body
  `0x00521110`–`0x0052111c` with `0x136`, setup `0x005211cd`–`0x005211d9` with
  `0x118`). The data at `0x00581894` is the string
  `"\fr3_demo\source\database\db_car.c"`.
- `lea eax, [ebp - 0x64]` (the buffer the name was read into) and `push eax`,
  then `mov edx, <string>` and `push edx`, then `call 0x0040a640` (brake
  `0x00520e7e`–`0x00520e88`, body `0x00521121`–`0x0052112b`, setup
  `0x005211de`–`0x005211e8`). The brake's string at `0x00581954` is
  `"Can't find %s brake data"`, the body's at `0x00581970` is
  `"Can't find %s body data"` and the setup's at `0x00581934` is
  `"Can't find %s car_setup data"`.
- `add esp, 8` and a `jmp` back to `0x00520ac4` (brake `0x00520e8d` and
  `0x00520e90`, body `0x00521130` and `0x00521133`, setup `0x005211ed` and
  `0x005211f0`).

`missing_record_problems()` checks that each of these sites is byte-checked,
follows the one before it and has a claim naming the tag, and that both strings
are byte-checked data read from `fr3.exe`. Nothing more is claimed for this
path: what `0x0040a580` and `0x0040a640` do, or what `0x127`, `0x136` and
`0x118` mean, is not established. The record pointer stays stored either way, as 0 when no
record matched. The other handlers' instructions after their stores are not
mapped here.

The four lookups have the same shape:
[`find_tyre_record.asm`](../analysis/selected/find_tyre_record.asm),
[`find_brake_record.asm`](../analysis/selected/find_brake_record.asm), and the
same code at `0x00522d70` and `0x005234b0` inside the engine and gearbox copy
exports. Each one:

1. loads the database its family's loader created (`0x00597418`, `0x00597474`,
   `0x0059747c` and `0x005973c4`, stored at `0x00522821`, `0x00523251`,
   `0x00523851` and `0x00520851`);
2. walks the record list from database `+0x10` through each node's `+0x10`;
3. compares each payload's start with the name, using the string compare at
   `0x00534980`, which lower-cases `A`–`Z` on both sides;
4. returns the first payload that matches, or 0.

Each family's loader reads the record name into the payload's first `0x14`
bytes (engine `0x00522c0a`–`0x00522c16`, gearbox `0x00523405`–`0x00523411`,
tyre `0x005238dc`–`0x005238ec`, brake `0x005208c0`–`0x005208cc`). So the lookup
finds a record by its name.

The setup lookup at `0x00524ae0`
([`find_setup_record.asm`](../analysis/selected/find_setup_record.asm)), which
the setup loader's `INHERIT_TYPE` also calls, has the same shape
(`LOOKUP_SHAPE`) over the database at `0x0059784c`, which the setup loader
stores at `0x00524161`. The setup loader reads the name into the payload's
first `0x14` bytes the same way: `add edi, 0x20` (`0x005244ac`) and
`mov edx, edi` (`0x005244b1`), with the size at `0x005244a7` and the call at
`0x005244b3`. So it compares the name at payload `+0`, where it was read.

The body lookup at `0x005202b0`
([`find_body_record.asm`](../analysis/selected/find_body_record.asm)) walks the
same list over the database at `0x005973b0`, which the body loader stores at
`0x0051f962`, but it has its own shape (`BODY_LOOKUP_SHAPE`): it keeps the name
in `EBX` and the payload in `ESI`, and it compares the name at payload `+1`
(`lea eax, [ecx + 0x21]` at `0x005202c7`, node `+0x21`). The body loader reads
the name into `0x14` bytes there: it advances `ECX` by `0x20` to the payload
(`0x0051ff85`) and passes `lea edx, [ecx + 1]` to the string reader
(`0x0051ff80`–`0x0051ff91`).

Each `CAR_LOOKUPS` entry therefore carries its own shape and the payload offset
of the name (`name_offset`): `LOOKUP_SHAPE` and 0 for the other five, and
`BODY_LOOKUP_SHAPE` and 1 for bodies. `lookup_compared_offset()` decodes, from
a shape's bytes, the offset the lookup compares (the `lea` of node `+ d` that
reaches `EAX` before the compare call, so payload `+ d - 0x20`), and it must
equal `name_offset`. The loader's name read must then pass payload
`+ name_offset` to the string reader: `mov edx, r32` for `+0`, `lea edx,
[r32 + n]` otherwise. A body entry checked against `LOOKUP_SHAPE`, or with any
other name offset, is refused; so is an engine, gearbox, tyre, brake or setup
entry given the body's shape or offset, and a setup entry over another
database.

Each loader's name read must also pass the loader's own reader in `EAX`
(`reader_problems()`): the same `mov eax, esi` (engine `0x00522c12`, gearbox
`0x0052340d`, brake `0x005208c8`, setup `0x005244af`) or `mov eax, [ebp + n]`
(tyre `0x005238e4` from `EBP - 0x1c`, body `0x0051ff88` from `EBP - 0x18`) that
the head of its tag loop passes to the next-tag dispatcher at `0x0042e530`
(engine `0x0052284d`, gearbox `0x00523280`, tyre `0x00523887`, brake
`0x00520880`, body `0x0051f993`, setup `0x00524193`, each just before its
call). The whole name read, from the name size to the string reader call,
must be one run of byte-checked instructions (`name_read_run_problems()`): the
size, the payload step, the reader and the destination, with the payload step
before the destination and not through `EAX` or `EBX`, and otherwise only
stores to memory that do not overwrite the reader's slot before it is loaded
(the tyre loader's `mov [ebp - 0x18], ecx` at `0x005238e9`, the body loader's
`mov [ebp - 0x1c], ecx` at `0x0051ff8b`). So a map pointed at another string
read of the same loader, such as `INHERIT_TYPE`'s parent name read, is refused.
A name read that passes anything else, or a reader that is not
`mov eax, r32` or `mov eax, [ebp + n]`, removes the byte-checked basis of every
link.

Each car reference handler is likewise one run (`handler_run_problems()`):
the name size, buffer, reader, string reader call, lookup name, lookup call
and store follow one another with no gap, so a map that borrows a site from
another handler removes that reference's byte-checked basis.

All seven links are therefore resolved by the loader on byte-checked evidence.
None is only declared by name. `resolve_car_references()` matches names the way
the lookups do, equal once `A`–`Z` are lower-cased. On the demo every reference
matches exactly. Which record comes first in a list is not established here,
so a name that matches more than one record is refused, as is one that matches
none. A reference that is missing, has more than one value or does not fit the
`0x40`-byte read is also refused. `car_reference_bases()` labels a reference
*declared by name* if any of its sites, or the shared record and lookup sites,
fail the check.

`verify_text_databases()` checks this on the real demo:

- `car_evidence_problems()` checks the allocation, file name, database store,
  `:CAR_TYPE` branch and link sites. For each tag it checks:
  - the registry ID in `analysis/tags.json`;
  - that the select path follows on, site by site, and admits exactly that ID;
  - that the path ends at the handler and its last jump's claim names the tag;
  - the name read (size, buffer, and the reader passed in `EAX` just before the
    call), and that the lookup is passed the same buffer;
  - that the call targets the lookup of the tag's database;
  - a dword store of `EAX` at `[esi + offset]`, inside the record and past the
    name;
  - for `CAR_BRAKE_TYPE`, `CAR_BODY_TYPE` and `CAR_SETUP_TYPE`, the null-result
    path above.

  Offsets must be distinct, and every byte-checked `[esi + n]` store in the
  loader must be a mapped one. Each lookup's sites must match its own shape,
  the offset that shape compares must be its `name_offset`, its database must
  be the one its loader stores, and that loader must read the name at payload
  `+ name_offset`.
- There are 55 cars, each with six `CAR_PERFORMANCE` entries. All seven
  references resolve exactly, with no dangling or ambiguous name, to 52
  engines, 14 gearboxes, 53 front tyres, 53 back tyres, all 12 brakes, 55
  of the 72 bodies and all 55 setups (`CAR_REFERENCE_TARGETS`). Each car names
  a different body; the other 17 bodies are only `INHERIT_TYPE` parents. Each
  car names a different setup, so every setup is named by exactly one car.
  These are checked after the body and setup databases' own checks, since both
  are targets.

A unit test follows the compare tree in the committed `load_car_database.asm`
without the demo. It checks that each reference ID reaches the handler its path
names, through the path's compares, and that the handler calls only the string
reader, its lookup and the error report. The handler must write the record only
at its mapped offset, and no other registry ID may reach a reference handler.

The C header has no car layout, and transcribing the rest of the `0x1bc` record
is out of scope, so the seven offsets are not added there. `CAR_PERFORMANCE`,
`CAR_APPROXIMATE_TOP_SPEED` and the other car tags are parsed but not
interpreted. No unit, physics or menu meaning is claimed for them, and their
stores are not mapped. The [Cars page](#cars-page) shows each car's engine, gearbox, tyre, brake and body
references (`+0x194` for the body, no unit or meaning claimed for the pointer), the body linked to its section on
the [Bodies page](#body-dossier). When the body references were first resolved the pages were byte-identical with
and without them: only `routines.html` gained the 22 new byte-checked sites (1,612 in all, 1,570 instructions and
42 data). The setup references (`CAR_SETUP_TYPE`, `+0x19c`, no unit or meaning claimed for the pointer) were at
first in `cars.json` only; the Cars page now links each car's setup to its section on the
[Setups page](#setup-dossier). When they were resolved every page but `routines.html` stayed byte-identical; it gained 48 sites (2,669 in all, 2,611
instructions and 58 data): the setup path's 30 and its string, and, for every reference handler, the
`mov eax, edi` just before its string reader call, which passes the reader (`EDI`) in `EAX` as the head of the tag
loop does; and, for the six lookups' loaders, the reader each name read passes, the gearbox and tyre loaders'
next-tag reader and call, and the tyre loader's store between its name reader and call. `car_evidence_problems()`
now requires these sites for each of the seven references. The loader also tests
the stored setup pointer (`cmp dword ptr [esi + 0x19c], 0` at `0x00521189`, `je 0x0052104e` at `0x00521190`), but
not after the tag loop: it is inside the handler that falls through the `jge` at `0x00521031`, which stores a float
at `+0x164` and, when `+0x1b8` is not 0 (`0x00521048`), tests `+0x1a8`, `+0x19c` and `+0x1ac` in turn
(`0x0052117c`–`0x0052119d`) before going on at `0x0052106c` and back to the tag loop at `0x0052108e`. Like the
`+0x1a8` and `+0x1ac` tests beside it, that check is not mapped yet.

## New finding: brake stores

The demo's `DATA/ASCII/CARS/BRAKDATA.DAT` holds 12 `:TYPE` records, each
declaring `BRAKE_SPEED`, `BRAKE_RADIUS`, `BRAKE_MAX_FORCE` and
`ADDITIONAL_BRAKING`. `parse_brakes()` in [the parser](../scripts/text_database.py)
reads it with the shared rules, with these differences:

- A tag with no value and a line that does not start with a tag are refused.
- Each tag but `:INHERIT_TYPE` must be one the brake loader stores. A registered
  tag it does not store, such as `BRAKE_PAD_FRICTION`, is refused: the loader's
  default branch would skip it.
- Each tag must hold exactly as many numbers as the loader reads for it: two
  for `BRAKE_RADIUS` and `BRAKE_MAX_FORCE`, one for the others. That count comes
  from the loader's reader calls and stores below, not from the native engine's
  `engine/src/formats/databases.ts`.

`text_database.py` writes `brakes.json` beside the other four outputs, with the
declarations as written, their lines and the source SHA-256, and an
`effective_fields` map (below). The engine, gearbox, tyre and car outputs are
byte-identical to before.

[The brake loader](../analysis/selected/load_brake_database.asm) at `0x00520820`
opens `"cars\brakdata"` (`0x00520862`, data at `0x005817c4`), creates its
database with a `0x34`-byte payload (`mov edx, 0x34` at `0x00520834`,
`call 0x0042ed50` at `0x00520842`) and keeps it at `0x005973c4` (`0x00520851`).
Its tag loop reads the next tag with `0x0042e530` (`0x0052087b`–`0x00520882`)
and keeps the ID in `ECX` (`0x00520887`). The record-creating branch allocates a
node with the record allocator (`0x005208ac`), keeps it in `EDI` (`0x005208b9`),
links it (`0x005208bb`), moves `EDI` `0x20` bytes past the node header
(`0x005208c5`) and reads the name into the payload's first `0x14` bytes
(`0x005208c0`–`0x005208cc`). Every handler stores at `EDI + offset`. As in the
gearbox loader, the dispatch is a tree of range compares; `BRAKE_SPEED` and
`BRAKE_MAX_FORCE` are selected by the `jg` at their range compare's `jge` target
not jumping. Each tag's handler calls the float reader (`call 0x0042e680`) once
per value and stores each value with `fstp` before the next read:

| Tag | ID | Compare | Value | Read | Store | Offset |
|---|---|---|---|---|---|---|
| `BRAKE_SPEED` | `0x1a` | `0x005208ee`, then `jg` `0x00520915` | only | `0x00520919` | `0x0052091e` | `+0x14` |
| `BRAKE_RADIUS` | `0x19` | `0x005208f3` | first | `0x005208fe` | `0x00520905` | `+0x1c` |
| | | | second | `0x00520908` | `0x0052090d` | `+0x20` |
| `BRAKE_MAX_FORCE` | `0x17` | `0x00520889`, then `jg` `0x005208d6` | first | `0x005208da` | `0x005208e1` | `+0x28` |
| | | | second | `0x005208e4` | `0x005208e9` | `+0x2c` |
| `ADDITIONAL_BRAKING` | `0x2` | `0x00520954` | only | `0x0052095b` | `0x00520960` | `+0x30` |

Every other registry ID reaches the default branch at `0x0052098a`, which
pushes the tag ID (`0x0052099b`) and the message
`"DB_BRAKE: unknown data file tag %d"` (`0x0052099c`, data at `0x005817fc`),
stores nothing and reads the next tag (`0x005209a9`).

`INHERIT_TYPE` (`0x9c`, compare `0x00520926`) reads a name of up to `0x14`
bytes into a stack buffer (`0x0052092d`–`0x00520937`), passes that buffer to
[the brake lookup](../analysis/selected/find_brake_record.asm) (`call 0x00520a20`
at `0x0052093f`), which has the shape of the engine, gearbox and tyre lookups
over the brake database, and calls
[the brake copy](../analysis/selected/copy_brake_record.asm) with the parent in
`EDX` and the record in `EAX` (`0x00520944`–`0x00520948`). Then it jumps back to
the next tag (`0x0052094d`); it stores no parent address. The copy saves `EBX`,
`ECX`, `ESI` and `EDI`, keeps the record in `EBX` (`0x005209d4`) and moves, from
the parent to the record:

| Copied | How | Sites |
|---|---|---|
| float `+0x14` | `fld [edx + 0x14]`, `fstp [eax + 0x14]` | `0x005209d6`, `0x005209e4` |
| `+0x18`–`+0x23` | `0xc` bytes from `EDX + 0x18` to `EAX + 0x18`: three dwords with the F2 `movsd`, no bytes with the F2 `movsb` | `0x005209d9`–`0x005209f4` |
| `+0x24`–`+0x2f` | the same, from `EDX + 0x24` to `EBX + 0x24` | `0x005209f7`–`0x00520a0f` |
| dword `+0x30` | `mov eax, [edx + 0x30]`, `mov [ebx + 0x30], eax` | `0x00520a12`, `0x00520a15` |

`EAX` holds the record until block 1 keeps its size there (`0x005209e8`), and
both writes through `EAX` come before it. The copy writes `+0x14`–`+0x33`: every
stored offset, plus the dwords at `+0x18` and `+0x24`, which no tag stores
(`BRAKE_COPIED_ONLY`, `copied_only_18` and `copied_only_24` in the header). It
leaves the name alone. No demo brake declares `:INHERIT_TYPE`
(`verify_text_databases()` requires none), so `brakes.json`'s
`effective_fields` is empty. For a file that has one, `effective_brake_fields()`
replays the loader the way `effective_scalars()` does for tyres, since the copy
overwrites every mapped field: each field is declared, inherited along a named
path, or not declared (zero-filled), with its source line; a declaration before
`:INHERIT_TYPE` is listed as overwritten.

`BRAKE_FIELD_STORES`, `BRAKE_RECORD`, `BRAKE_DISPATCH` and `BRAKE_COPY` record
all of this, and
[`field-evidence.json`](../analysis/selected/field-evidence.json) byte-checks
every cited site (95 instruction sites and the two strings) against `fr3.exe`.
`verify_text_databases()` checks on the real demo:

- 12 records, each declaring exactly the four tags, none inheriting, and
  `BRAKE_FIELD_STORES` covering exactly those four tags.
- `brake_evidence_problems()`: each compare immediate equals the tag's ID in
  `analysis/tags.json` and each selecting `jg`'s claim names its tag. Each
  value's read calls the float reader and its store is an `fstp` of `ST0` at
  `[edi + offset]` after that read and before the tag's next one, with a claim
  naming the tag. Every byte-checked `[edi + n]` store in the loader must be a
  mapped one. The allocation, file name, database store, next-tag read,
  record-creating branch, default branch, `INHERIT_TYPE` path and lookup must
  have the listed bytes. In the copy, each move and block must have the listed
  load, store, size, source and destination, no other store may be
  byte-checked, and the bytes it writes must be the stored bytes plus
  `BRAKE_COPIED_ONLY`, inside the record and past the name.
- `brake_dispatch_problems()` follows the compare tree of the committed
  `load_brake_database.asm` for every registry ID: each mapped ID reaches its
  handler through its compare, calls the float reader exactly at its mapped
  reads and writes the record exactly at its mapped stores; `INHERIT_TYPE`
  calls the copy and writes nothing; every other ID reaches the default branch;
  and every write to `[edi + n]` anywhere in the loader is a mapped store. Any
  tag the loader stores that the map lacks, or any store the map does not
  name, fails the build instead of being dropped.
- `brake_layout_problems()` checks each mapped offset and both
  `BRAKE_COPIED_ONLY` dwords against `Fr3BrakeRecord` in
  [the C header](../recovered/fr3_database_layouts.h), which must
  `_Static_assert` every one of them and be `0x34` bytes.

The field names are analyst labels for "the tag's first or second value". No
unit, physics or menu meaning is claimed for any brake value. `cars.json` links
each car's `CAR_BRAKE_TYPE` to one of these records
([car references](#new-finding-car-references)); no page shows those links yet.

## New finding: body stores

The demo's `DATA/ASCII/CARS/BODYDATA.DAT` holds 72 `:TYPE` records, 50 of them
with `:INHERIT_TYPE`. `parse_bodies()` in [the parser](../scripts/text_database.py)
reads it with its own loop, because an `:AEROFOIL` block holds a nested `:TYPE`:

- Every tag but `:TYPE`, `:INHERIT_TYPE` and `:END` must be one the body loader
  dispatches (below). A registered tag that reaches its default branch, such as
  `:POSITION` outside a block or `:BRAKE_SPEED`, is refused rather than
  dropped.
- `GENERIC_BODY_FLAG`, `OPEN_TOP`, `OBJECT_3D_SHAPE`, `MODEL_CD_FACTOR`,
  `MODEL_DOWNFORCE_FACTOR`, `BUMPER_HEIGHT` and `DIMENSIONS` appear at most once
  per record, kept in `fields`. Each needs exactly as many values as its handler
  has reader calls: one, two for `BUMPER_HEIGHT`, three for `DIMENSIONS`.
  `OBJECT_3D_SHAPE` takes one name that fits the loader's `0x14`-byte read.
  `BUMPER_HEIGHT` is written `0.42, 0.42` in the demo: its first value may end in
  a comma, and its tokens are kept as `written`. How the float reader treats
  that comma is not byte-checked here.
- `MASS` (1,330 lines) and `COLLISION_SPHERE` (336) repeat. Each line is kept in
  file order in `repeated`: `MASS` as one word and four numbers, and
  `COLLISION_SPHERE` as four numbers, the counts their handlers read, with the
  tokens as `written`. The `MASS` word (`BODYWORK`, `DRIVER`, ...) is kept as
  written; `lists` resolves it through the table at `0x00593138`
  ([below](#new-finding-body-masses-and-collision-spheres)).
- `:AEROFOIL` takes no values and opens a block that must hold exactly a
  `:TYPE <word>` and four `:POSITION` lines of three numbers. The handler reads
  these five tags itself (below), so the nested `:TYPE` does not start a record.
  The 12 blocks are kept in `aerofoils`, each `:POSITION` line with its tokens as
  `written`. A block cut short by another tag, `:END` or the end of the file is
  refused, and so is a `:POSITION` line without exactly three numbers.

`bodies.json` holds the records with each declaration's line and the source
SHA-256, plus `effective_fields` (below) and `lists`
([next section](#new-finding-body-masses-and-collision-spheres) and
[body aerofoils](#new-finding-body-aerofoils)). The engine,
gearbox, tyre, car and brake outputs are byte-identical to before. The
[Bodies page](#body-dossier) shows `bodies.json`.

[The body loader](../analysis/selected/load_body_database.asm) at `0x0051f8d0`
opens `"cars\bodydata"` (`0x0051f95d`, data at `0x005816bc`). It creates its
database with a `0x78`-byte payload (`0x0051f944`, `call 0x0042ed50` at
`0x0051f94e`) and keeps it at `0x005973b0` (`0x0051f962`). Its tag loop reads
the next tag (`0x0051f98e`–`0x0051f996`) and keeps the ID in `ESI`
(`0x0051f99b`). The record-creating branch (ID `-0xe`, compare `0x0051f9ad`)
allocates and links a node, keeps the payload in `ECX` and at `EBP - 0x1c`
(`0x0051ff8b`), and reads the name into payload `+ 0x01` with a `0x14`-byte limit
(`0x0051ff8e`, `0x0051ff91`). `+ 0x00` is `GENERIC_BODY_FLAG`. The branch also
stores 0 at `+ 0x44`, `0x3f800000` at `+ 0x48` and sets every bit of
`+ 0x70`–`+ 0x73`. Every handler loads the record from `EBP - 0x1c` before it
writes. The dispatch is a tree of range compares:

| Tag | ID | Compare | Value | Read | Store | Offset |
|---|---|---|---|---|---|---|
| `GENERIC_BODY_FLAG` | `0x90` | `0x0051f99d`, then `jg` `0x0051f9d7` | byte | integer `0x0051f9df` | `mov [edx], al` `0x0051f9e4` | `+0x00` |
| `OPEN_TOP` | `0xcf` | `0x0051fa9b` | byte | integer `0x0051faac` | `0x0051fab1` | `+0x1c` |
| `BUMPER_HEIGHT` | `0x1d` | `0x0051fe2a` | first, second | float `0x0051fe36`, `0x0051fe44` | `0x0051fe3e`, `0x0051fe4c` | `+0x30`, `+0x34` |
| `MODEL_CD_FACTOR` | `0xb5` | `0x0051f9e8`, then `jg` `0x0051fa31` | only | float `0x0051fa36` | `0x0051fa3e` | `+0x3c` |
| `MODEL_DOWNFORCE_FACTOR` | `0xb6` | `0x0051fa4d` | only | float `0x0051fa5b` | `0x0051fa63` | `+0x40` |
| `DIMENSIONS` | `0x73` | `0x0051fee2` | first, second, third | float `0x0051fef1`, `0x0051fefc`, `0x0051ff07` | via the stack, `0x0051ff16`, `0x0051ff1f`, `0x0051ff28`; 0 at `+0x58` (`0x0051ff0f`) | `+0x4c`, `+0x50`, `+0x54` |
| `OBJECT_3D_SHAPE` | `0xc9` | `0x0051fa46`, then `jg` `0x0051fa6b` | name | string `0x0051fa7b` into a stack buffer | string copy `call 0x00401b20` at `0x0051fa91` | `+0x5c`–`+0x6f` |

`GENERIC_BODY_FLAG`, `OPEN_TOP` and `DIMENSIONS` load the record into `EDX`
before the reader call. Both readers save and restore `EDX` on every return path
([`read_integer_value.asm`](../analysis/selected/read_integer_value.asm),
[`read_float_value.asm`](../analysis/selected/read_float_value.asm)).
`OBJECT_3D_SHAPE` keeps the name, not a resolved address.
[The string copy](../analysis/selected/copy_string.asm) copies from `EBX` to
`EAX` up to and including the NUL and ignores the `0x14` passed in `EDX`. When
the three `DIMENSIONS` values are all zero apart from their sign bits
(`0x0051ff2b`–`0x0051ff4b`), the handler calls
[`0x005206f0`](../analysis/selected/derive_body_dimensions.asm) with the record
(`0x0051ff54`). That routine walks the record's `+ 0x28` list (the one
`COLLISION_SPHERE` builds) and rewrites `+ 0x4c`, `+ 0x50`, `+ 0x54` and `+ 0x58`.
It writes nothing else in the record. What it computes, and the values it gives
the 15 demo bodies declared as `0, 0, 0`, are in
[body derived dimensions](#new-finding-body-derived-dimensions).

Three tags are dispatched to handlers that build list elements. The `MASS` and
`COLLISION_SPHERE` elements are mapped in
[the next section](#new-finding-body-masses-and-collision-spheres)
(`BODY_LIST_ELEMENTS`) and the `AEROFOIL` element in
[body aerofoils](#new-finding-body-aerofoils) (`BODY_AEROFOIL_ELEMENT`).
`BODY_DISPATCH_ONLY` is now empty:

| Tag | ID | Compare | Handler | Reader calls | Record writes |
|---|---|---|---|---|---|
| `MASS` | `0xa8` | `0x0051fab9`, `jne` `0x0051fabe` | `0x0051fac4` | 1 enum, 4 float | links its element at `+0x20` (`0x0051fb50`), adds to `+0x44` (`0x0051fb59`) |
| `COLLISION_SPHERE` | `0x61` | `0x0051fe25`, `jg` `0x0051fe54` | `0x0051fe5a` | 4 float | `+0x28` when its list is empty (`0x0052001b`); otherwise appends to the list's tail |
| `AEROFOIL` | `3` | `0x0051f9a4`, `jg` `0x0051fb61` | `0x0051fb67` | 5 next-tag, 1 enum, 12 float | links its element at `+0x24` (`0x0051fe1d`) |

The `AEROFOIL` handler calls the next-tag reader five times and never compares
the IDs it returns. That is why the block's `:TYPE` and four `:POSITION` lines
never reach the main dispatch. Every other registry ID, `POSITION` included,
reaches the default branch at `0x0051f9b6`. That branch pushes the ID
(`0x0051f9c7`) with `"DB_BODY: unknown data file tag %d"` (`0x0051f9c8`, data at
`0x005816f0`), stores nothing and reads the next tag (`0x0051f9d5`). `:END`
(`-0xb`, `0x0051ffdd`) closes the reader and returns.

`INHERIT_TYPE` (`0x9c`, compare `0x0051f9ef`, `jg` `0x0051f9f6`) reads the
parent's name into a stack buffer and passes it to
[the body lookup](../analysis/selected/find_body_record.asm) (`0x005202b0`). The
lookup walks the database like the other lookups but compares, ignoring case,
the name at payload `+ 0x01`. The loader keeps the parent in `ECX`, calls
[the body copy](../analysis/selected/copy_body_record.asm) with the parent in
`EDX` and the record in `EAX` (`0x0051fa21`), and then stores the parent at
`+ 0x18` (`0x0051fa29`). The copy saves `ECX`. It keeps the record at
`EBP - 0x18` and the parent at `EBP - 0x14`, and writes:

| Copied | How | Sites |
|---|---|---|
| `+0x24` list | only when the record's `+0x24` is 0 and the parent's is not: a copy of each parent element, linked at `+0x24` (`AEROFOIL`'s list, [mapped below](#new-finding-body-aerofoils)) | `0x005200a0`–`0x0052019c` |
| byte `+0x1c` (`OPEN_TOP`) | `mov al, [eax + 0x1c]`, `mov [edx + 0x1c], al` | `0x005201bb`, `0x005201c1` |
| `+0x2c`–`+0x37` | `0xc` bytes with the F2 `movsd`/`movsb`: `copied_only_2c` and `BUMPER_HEIGHT` | `0x005201b3`–`0x005201d3` |
| `+0x3c` (`MODEL_CD_FACTOR`) | warns when the record's value is above 0.0, then stores the parent's | `0x005201d4`–`0x00520211` |
| `+0x40` (`MODEL_DOWNFORCE_FACTOR`) | the same | `0x0052020d`–`0x0052024c` |
| dword `+0x70` | load and store | `0x00520255`, `0x0052025b` |
| `+0x4c`–`+0x5b` (`DIMENSIONS`) | four dword loads and stores | `0x00520263`–`0x00520278` |
| `+0x5c` (`OBJECT_3D_SHAPE`) | only when the record's name there is empty (`repne scasb` length 0), with the string copy | `0x00520258`–`0x0052029f` |

The warning is `fldz`, `fcomp` of the record's value and a `jae` past a call of
`0x004f9600` with `"Possibly overwriting %s Cd factor when inheriting. Current
value %f, new %f"` (data at `0x00581718`, or the `Df` one at `0x00581764`), the
record's name, its value and the parent's. The parent's value is stored whether
or not the copy warned. The copy never writes `+0x00` (`GENERIC_BODY_FLAG`),
`+0x20`, `+0x28` or `+0x44`.

`effective_body_fields()` replays this in file order for each inheriting body.
It starts from the record allocator's zero fill. At `:INHERIT_TYPE` it copies
the parent's effective `OPEN_TOP`, `BUMPER_HEIGHT`, `MODEL_CD_FACTOR`,
`MODEL_DOWNFORCE_FACTOR` and `DIMENSIONS` over the record's, and lists any
earlier declaration under `overwritten`. It keeps an `OBJECT_3D_SHAPE` the record
already declared (`kept`) and copies the parent's otherwise. It leaves
`GENERIC_BODY_FLAG` alone. Each field is declared, inherited along a named path,
or not declared (zero-filled), with its source line. A `DIMENSIONS` whose source
is all zeros carries `recomputed_by: 0x005206f0` and the values that routine
stored ([body derived dimensions](#new-finding-body-derived-dimensions)). A `MODEL_CD_FACTOR` or
`MODEL_DOWNFORCE_FACTOR` declared above 0.0 before `:INHERIT_TYPE` is listed
under `warnings`. `body_fields_by_recursion()` derives the same fields parent
first, and the two must agree. `unresolved` is empty. The `AEROFOIL` list, which
the copy copies only into a record with none, is resolved in `lists`
([body aerofoils](#new-finding-body-aerofoils)), as are the `MASS` and
`COLLISION_SPHERE` lists, which the copy does not touch
([next section](#new-finding-body-masses-and-collision-spheres)). In the
demo:

- 42 inheriting bodies declare `OBJECT_3D_SHAPE` before `:INHERIT_TYPE`, so the
  copy keeps their own.
- `POWERSTROKE` declares `DIMENSIONS 2.0 1.6 4.6` before `:INHERIT_TYPE FORD_GT`.
  The copy overwrites it with the parent's.
- No body declares `MODEL_CD_FACTOR` or `MODEL_DOWNFORCE_FACTOR` before its
  `:INHERIT_TYPE`, so the copy never warns.
- No inheriting body's `DIMENSIONS` comes from an all-zero declaration, and none
  declares `GENERIC_BODY_FLAG`.

`BODY_FIELD_STORES`, `BODY_RECORD`, `BODY_DISPATCH`,
`BODY_COPY`, `BODY_LOOKUP` and `BODY_DIMENSIONS_HELPER` record all of this.
[`field-evidence.json`](../analysis/selected/field-evidence.json) byte-checks
every cited site against `fr3.exe`: 245 instruction sites and four strings for
the body stores. `verify_text_databases()` checks on the real demo:

- 72 records, 50 inheriting and 12 `AEROFOIL` blocks. The tags used are exactly
  the seven stored, `MASS`, `COLLISION_SPHERE`, `AEROFOIL` and `INHERIT_TYPE`. Any other tag
  fails the build. There are no copy warnings, and the only overwritten field
  is `POWERSTROKE`'s `DIMENSIONS`.
- `body_evidence_problems()` checks the following. Each compare immediate equals
  the tag's ID in `analysis/tags.json`, and each selecting jump's claim names
  its tag. Each store follows its record load and reader call and writes that
  reader's value at `[record + offset]`. A record loaded before a reader call
  must be in `EDX`. The record, default branch, `INHERIT_TYPE` path, lookup,
  copy, `DIMENSIONS` helper, string copy and reader `EDX` saves have the listed
  bytes. No other byte-checked store through a register lies in the loader or
  the copy. The bytes the copy writes are the copied tags' bytes plus
  `copied_only_2c` and `+0x70`, past the name.
- `body_dispatch_problems()` follows the compare tree of the committed
  `load_body_database.asm` for every registry ID and for `-0xe` and `-0xb`. Each
  stored tag reaches its handler and calls its readers exactly at the mapped
  reads. It writes only its mapped offsets, through a register last loaded from
  `EBP - 0x1c`. `AEROFOIL`, `MASS` and `COLLISION_SPHERE` reach their recorded
  handlers with their reader counts and record writes. Every other ID reaches
  the default branch. Every write through a register anywhere in the loader is
  a mapped site or lies in one of those three handlers, whose writes the next
  two sections check. The `DIMENSIONS` helper writes only its four stores.
- `body_layout_problems()` checks every mapped offset against `Fr3BodyRecord` in
  [the C header](../recovered/fr3_database_layouts.h). That includes the name at
  `+0x01`, the parent at `+0x18`, the three list heads and the creation stores.
  The header must `_Static_assert` each one and be `0x78` bytes.

The field names are analyst labels. No unit, physics or menu meaning is claimed
for any body value.
`CAR_BODY_TYPE` is still shown on the Cars page as a declared name.

## New finding: body masses and collision spheres

Each `:MASS` and `:COLLISION_SPHERE` line makes one list element. Both handlers
take the element from a pool: they load the pool's count, multiply it by the
element size, add the pool's base, store the count plus one back, and fill the
element with zeros (`call 0x00534690`). `BODY_LIST_ELEMENTS` in
[the parser](../scripts/text_database.py) maps every write, and
`Fr3BodyMassElement` and `Fr3BodyCollisionSphere` in
[the C header](../recovered/fr3_database_layouts.h) `_Static_assert` each offset
and the size. The field names are analyst labels: `first` is the line's first
number, and so on.

| | `MASS` (`0xa8`, handler `0x0051fac4`) | `COLLISION_SPHERE` (`0x61`, handler `0x0051fe5a`) |
|---|---|---|
| Element | `0x1c` bytes, kept in `ECX`; pool count `0x005973b4`, base `0x005973b8` | `0x18` bytes, kept in `ESI`; pool count `0x005973bc`, base `0x005973c0` |
| Reads | enum `0x0051faf8`, float `0x0051fb02`, `0x0051fb0d`, `0x0051fb18`, `0x0051fb23` | float `0x0051fe84`, `0x0051fe8f`, `0x0051fe9a`, `0x0051febd` |
| `+0x00` | the word's table index, `mov [ecx], eax` (`0x0051fafd`) | first number, via the stack (`0x0051fea2`) |
| `+0x04` | second number, via the stack (`0x0051fb2b`) | second number, via the stack (`0x0051feaa`) |
| `+0x08` | third number, via the stack (`0x0051fb34`) | third number, via the stack (`0x0051feb0`) |
| `+0x0c` | fourth number, via the stack (`0x0051fb3a`) | 0 (`0x0051feb6`) |
| `+0x10` | 0 (`0x0051fb40`) | fourth number, `fstp` (`0x0051fec5`) |
| `+0x14` | first number, `fstp` (`0x0051fb0a`) | next element: 0 (`0x0052000c`, `0x0052001e`) |
| `+0x18` | next element: the old head (`0x0051fb4a`) | |
| Record | head `+0x20` (`0x0051fb50`); adds `+0x14` to `+0x44` (`0x0051fb53`–`0x0051fb59`) | head `+0x28` when empty (`0x0052001b`), else the last element's `+0x14` (`0x00520009`) |

"Via the stack" means the reader's value is stored from `ST0` to an `EBP` slot
and reloaded into `EAX` for the store; nothing else writes that slot in between.
`MASS` links each element at the head of the record's `+0x20` list, so the
loader's list holds the lines in reverse file order. `COLLISION_SPHERE` walks
`+0x28` to the element whose `+0x14` is 0 and appends there, so its list holds
the lines in file order. The `+0x28` list is the one the `DIMENSIONS` helper at
`0x005206f0` walks.

The handlers keep the element in a register across their calls. `MASS` keeps it
in `ECX`: the fill routine, [the enum reader](../analysis/selected/read_enum_value.asm)
and [the float reader](../analysis/selected/read_float_value.asm) each push
`ECX` and pop it before every return. `COLLISION_SPHERE` keeps it in `ESI`: the
fill routine and its body and the float reader write no `ESI`, and for the body
loader's reader (type 0, `0x0051f967`) the float reader calls only
[the ASCII float reader](../analysis/selected/read_ascii_float.asm), which
pushes `ESI` and pops it before its only return. That call's result is stored
as a float32 and reloaded (`fstp dword` `0x0042e6a2`, `fld dword`
`0x0042e6a5`). How the ASCII float reader turns the text into a number is
replayed only for the setup handlers
([below](#the-ascii-float-reader-at-each-precision-control)); the body lists here
take the float32 nearest each written decimal.

[The enum reader](../analysis/selected/read_enum_value.asm) at `0x0042e820`
gets the word table in `EDX` and its entry count in `EBX`. `MASS` passes
`0x00593138` and 8 (`0x0051faf0`, `0x0051faeb`). For reader type 0 the enum
reader calls [the ASCII enum reader](../analysis/selected/read_ascii_enum.asm)
at `0x0042d950`, which reads the word up to the first character the delimiter
test at `0x0042d040` accepts. The test, followed for every byte value, accepts
tab, LF, CR, space, `)`, `,`, `.`, `:`, `;`, `[` and `]`. It then compares the
word with each entry from index 0, through the jump at `0x005360c0` to the
string compare at `0x00534980`, which ignores the case of A–Z, and returns the
index of the first match. The table's 8 entries, byte-checked with their
strings:

| Index | Word | Address |
|---|---|---|
| 0 | `INVALID` | `0x00551928` |
| 1 | `BALLAST` | `0x005519d0` |
| 2 | `BODYWORK` | `0x005519d8` |
| 3 | `DRIVER` | `0x005519e4` |
| 4 | `ENGINE` | `0x005519ec` |
| 5 | `FUEL` | `0x005519f4` |
| 6 | `TRANSMISSION` | `0x005519fc` |
| 7 | `WHEEL` | `0x00551a0c` |

For a word no entry matches, or an empty word, the reader pushes the word with
`"FILE_ASC: Unrecognised Tag %s"` (`0x0042da39`, data at `0x0054b920`), calls
`0x0040a640` (`0x0042da3e`) and returns the entry count, 8. Whether
`0x0040a640` returns is not established, so for such a word `lists` gives
`returned: 8` and `listed: false`, not a stored value. Every `MASS` word in the
demo is listed: `BODYWORK` 750, `WHEEL` 208, `DRIVER` 104, `ENGINE` 104,
`TRANSMISSION` 60, `BALLAST` 52 and `FUEL` 52, 1,330 lines in all.

`bodies.json` gains `lists`, one entry per body:

- `MASS` and `COLLISION_SPHERE`: each line's element with every offset the
  handler writes and what it gets (the word and its index, each number's
  value index, its token as written and its value, each constant), and the
  lines in `file_order` and `loader_order`.
- `mass_sum`: the record's `+0x44` as the loader leaves it. The record-creating
  branch stores 0 there, and each `MASS` line adds its first number in float32,
  in file order. `body_mass_sum()` rounds each number to float32 and each
  partial sum to float32. `body_mass_sum_exact()` derives it again from each
  token in exact rational arithmetic, rounding with its own integer
  round-to-nearest-even; the two must agree for every body. Both assume the
  ASCII float reader returns the float32 nearest the written decimal.
- `inherit_type`, for an inheriting body: its line, its parent, the record bytes
  the copy leaves (`+0x20`, `+0x28`, `+0x44`), and which list lines came before
  and after `:INHERIT_TYPE`. The copy writes none of those bytes
  (`body_list_sources()` refuses a copy map that would), so an inheriting body's
  lists and total come from its own lines alone. In the demo all 1,063 `MASS`
  and 237 `COLLISION_SPHERE` lines of inheriting bodies come before their
  `:INHERIT_TYPE`. `FOCUS_WRC`, `MACH1_SIXTY`, `MUSTANG_68B` and
  `THUNDERBIRD_MOVIE` inherit and declare no `MASS` line, so their `MASS` list
  is empty and their total 0; the last three also have no `COLLISION_SPHERE`.

`verify_text_databases()` also checks on the real demo: 1,330 `MASS` and 336
`COLLISION_SPHERE` lines, every `MASS` word listed, and the two `mass_sum`
derivations agreeing. `body_list_evidence_problems()` checks
[`field-evidence.json`](../analysis/selected/field-evidence.json): each pool,
fill, read, spill, reload, store, link and sum site, the enum arguments, the
table and its strings, the unlisted-word message, the enum reader's and ASCII
enum reader's bytes, the jump to the string compare and each `ECX` and `ESI`
save. `body_list_dispatch_problems()` follows the committed
`load_body_database.asm` to each handler and checks every instruction it can
reach. Its writes through registers are exactly the mapped stores, links and
record writes. It sets its element register only at its pool multiply and add,
writes the stack only at its spills and an absolute address only at its pool
count store, and calls only the fill routine and its mapped reads. Each store
writes the value its own read returned, with no other call, x87 instruction or
`EAX` change in between. The same check reads the committed exports of the
routines the handlers call for the `ECX` and `ESI` saves, the body copy for
writes that meet `+0x20`, `+0x28` or `+0x44`, and the delimiter test.
`body_list_layout_problems()` checks each offset against the header. The new
exports add 175 byte-checked sites (1,086 in all).

No unit, physics or gameplay meaning is claimed for any number, for the word
index or for `mass_sum`.

## New finding: body aerofoils

Each `:AEROFOIL` block makes one `0x7c`-byte element. `BODY_AEROFOIL_ELEMENT` in
[the parser](../scripts/text_database.py) maps every write the handler makes, and
`Fr3BodyAerofoil` in [the C header](../recovered/fr3_database_layouts.h)
`_Static_asserts` each offset and the size. The record's `+0x24` and the
element's `+0x78` are typed `Fr3BodyAerofoilAddress`, a 32-bit address. The
field names are analyst labels: `position2_third` is the second `:POSITION`
line's third number, and `derived_08` is the dword at `+0x08`.

The handler (`0x0051fb67`) gets its element from
[the allocator](../analysis/selected/allocate_memory.asm) at `0x0040b6e0`: `EAX`
is the value `0x004f8f80` loads from `[8 * 4 + 0x008e3830]`, `EDX` is `0x7c` and
`EBX` is 0 (`0x0051fb67`–`0x0051fb78`). The allocator saves `ECX`, `ESI` and
`EDI` and pops them before both returns, fills the block with `0xdd` and returns
it in `EAX`. The handler keeps the element in `ESI` (`0x0051fb82`) and `ECX`
(`0x0051fb86`) and fills it with zeros (`call 0x00534690`, `0x0051fb88`). It then
reads the block itself:

| Step | Reads | Writes |
|---|---|---|
| `:TYPE` | next tag `0x0051fb9a` (ID not compared); enum `0x0051fba7` with the table `0x00593158` in `EDX` and 14 in `EBX` | `+0x00` the word's index, `mov [esi], eax` (`0x0051fbb1`) |
| first `:POSITION` | next tag `0x0051fbb6`; float `0x0051fbbe`, `0x0051fbc9`, `0x0051fbd4` | `+0x38`, `+0x3c`, `+0x40` via the stack (`0x0051fbe3`, `0x0051fbec`, `0x0051fbf2`); 0 at `+0x44` (`0x0051fbdc`); `movsd` × 4 copies `+0x38`–`+0x44` to `+0x18`–`+0x24` (`0x0051fc03`–`0x0051fc06`) |
| second `:POSITION` | next tag `0x0051fc07`; float `0x0051fc0f`, `0x0051fc1a`, `0x0051fc25` | `+0x48`, `+0x4c`, `+0x50` via the stack (`0x0051fc34`, `0x0051fc3d`, `0x0051fc43`); 0 at `+0x54` (`0x0051fc2d`); `movsd` × 4 copies `+0x48`–`+0x54` to `+0x28`–`+0x34` (`0x0051fc54`–`0x0051fc57`) |
| third `:POSITION` | next tag `0x0051fc58`; float `0x0051fc60`, `0x0051fc6b`, `0x0051fc76` | `+0x58`, `+0x5c`, `+0x60` via the stack (`0x0051fc7e`, `0x0051fc87`, `0x0051fc92`); 0 at `+0x64` (`0x0051fc98`) |
| fourth `:POSITION` | next tag `0x0051fc9f`; float `0x0051fca7`, `0x0051fcb2`, `0x0051fcbd` | `+0x68`, `+0x6c`, `+0x70` via the stack (`0x0051fccf`, `0x0051fcd8`, `0x0051fce1`); 0 at `+0x74` (`0x0051fcc8`) |
| derived | | `+0x08`, `+0x0c`, `+0x10`, `+0x14` by `0x0042b950`; `+0x04` (`0x0051fe08`, `0x0051fe11`) |
| link | | `+0x78` the record's old `+0x24` (`0x0051fe17`); record `+0x24` the element (`0x0051fe1d`) |

The first `movsd` run's `lea edi, [esi + 0x18]` and `lea esi, [esi + 0x38]`
(`0x0051fbf5`, `0x0051fbf8`) end the element's use of `ESI`. From the second
`:POSITION` on, the handler writes through `ECX`; the second run's `lea`
instructions are based on `ECX` (`0x0051fc46`, `0x0051fc49`). "Via the stack"
means what it means for `MASS`: the reader's value is stored from `ST0` to an
`EBP` slot that nothing else writes before it is reloaded into `EAX` for the
store.

The derived offsets are described only by the instructions that write them; no
value, unit or meaning is claimed for them:

- `0x0042b950` ([`cross_product3.asm`](../analysis/selected/cross_product3.asm);
  the name is a label) is called at `0x0051fd45` with `EAX` = element `+ 8`
  (`lea eax, [ecx + 8]`, `0x0051fd42`). It
  stores three `fstp` results at `[EAX]`, `[EAX + 4]` and `[EAX + 8]` (element
  `+0x08`, `+0x0c`, `+0x10`) and 0 at `[EAX + 0x0c]` (`+0x14`), and returns.
- `+0x04` is stored twice in the handler: once with `fstp` (`0x0051fe08`), and
  again (`0x0051fe11`) after an `fmul` by the value just stored. The handler
  computes it on the x87 stack from the four positions, two results of
  `0x0042b830` and the float32 at `0x00581714` (`0x3f000000`, 0.5; used at
  `0x0051fdc1` and `0x0051fe00`). That arithmetic is mapped instruction by
  instruction [below](#what-the-derived-offsets-hold).
- The handler also calls `0x0042b690`
  ([`normalize_vector3.asm`](../analysis/selected/normalize_vector3.asm)) twice
  and `0x0042b830`
  ([`vector3_length.asm`](../analysis/selected/vector3_length.asm)) twice. The
  first saves `ECX`, writes only through `ECX` = the `EAX` it was passed (a stack
  vector here) and restores `ECX` before its only return. The second writes no
  memory. So neither writes the element, and `ECX` still holds it.

The element survives the calls in a register. The next-tag dispatcher
([`next_tag.asm`](../analysis/selected/next_tag.asm)) saves `EBX`, `ECX` and
`ESI` and pops them before each of its three returns, so the enum reader gets the
14 in `EBX`. The enum reader saves `ESI` as well as `ECX`, and the float reader
keeps both, as the `MASS` and `COLLISION_SPHERE` handlers rely on.

The table at `0x00593158` holds 14 addresses, each byte-checked with its string
(`BODY_AEROFOIL_KINDS`):

| Index | Word | Address |
|---|---|---|
| 0 | `INVALID` | `0x00551928` |
| 1 | `FRONT_SPOILER` | `0x00551a14` |
| 2 | `FRONT_GRILL` | `0x00551a24` |
| 3 | `BONNET` | `0x00551a30` |
| 4 | `FRONT_SCREEN` | `0x00551a38` |
| 5 | `ROOF` | `0x00551a48` |
| 6 | `REAR_SCREEN` | `0x00551a50` |
| 7 | `BOOT_SPOILER` | `0x00551a5c` |
| 8 | `REAR_SPOILER` | `0x00551a6c` |
| 9 | `BACK` | `0x00551a7c` |
| 10 | `FLOOR_PAN` | `0x00551a84` |
| 11 | `GROUND_EFFECT_SPOILER` | `0x00551a90` |
| 12 | `LEFT_SIDE` | `0x00551aa8` |
| 13 | `RIGHT_SIDE` | `0x00551ab4` |

The enum reader matches as it does for `MASS`. For a word no entry matches it
returns the entry count, 14, after the "Unrecognised Tag" message, so `lists`
gives `returned: 14` and `listed: false` for such a word. The demo uses only
`FRONT_SPOILER` and `REAR_SPOILER`, six blocks each.

`:INHERIT_TYPE`'s copy has a list branch (`BODY_AEROFOIL_COPY`,
`0x005200a0`–`0x005201a4` in
[the body copy](../analysis/selected/copy_body_record.asm)). It compares the
record's `+0x24` with 0 (`0x005200a0`) and skips the branch if it is not
(`0x005200a4`). It loads the parent's `+0x24` into `ESI` (`0x005200ad`) and skips
if that is 0 (`0x005200b2`). Otherwise, for each parent element from the head,
it allocates and zero-fills a `0x7c`-byte element the same way, with `EBX` and
`EDX` from `EDI` = 0 (`0x005200b8`–`0x005200d9`), and keeps it in `ECX`. It
copies 30 dwords from the parent element: every offset from `+0x00` to `+0x74`.
`+0x38` goes through `fld`/`fstp` (`0x005200e2`, `0x005200e8`), and the rest
through `EAX` or `EDX`. `+0x18`–`+0x24` come from the parent element's
`+0x38`–`+0x44`, and `+0x28`–`+0x34` from its `+0x48`–`+0x54`; the handler's
`movsd` runs made those equal. It then links the copy at the head: the record's
old `+0x24` into the copy's `+0x78` (`0x00520196`) and the copy into the
record's `+0x24` (`0x0052019c`). It loads the parent element's `+0x78`
(`0x0052019f`) and repeats while that is not 0 (`0x005201a4`). Because each copy
goes to the head, a copied list runs in the reverse of the parent's.

`bodies.json`'s `lists` gains `AEROFOIL` for every body:

- `elements`: each of the record's own blocks, with every offset the handler
  writes, in offset order. That covers the word with `stored` (or `returned` and
  `listed: false`) and each number with its line, its position (1–4), its index
  in the line, its token as written and its value. Each 0 is listed, and each
  `movsd` copy with the offset it copies (`copy_of`) and that value. Each derived
  offset is listed with its write sites, its routine and the float32 the
  handler's arithmetic stores there
  ([below](#what-the-derived-offsets-hold)), except `+0x14`, which is
  `stored: 0`.
- `file_order` and `loader_order`: the blocks' lines, and the whole list from
  the head, each entry with its source record and block line, the `path` of
  records it was copied along and its source block's `derived` offsets (the
  copy takes all 30 dwords, so a copied element holds what its source holds).
- `provenance`: `own`, `copied`, `both` or `none`.
- `inherit_type`, for an inheriting body: its line, its parent, which of its own
  blocks come before and after it, and what the copy did (`copied`, and
  `skipped` with the reason when the record's list is not empty or the
  parent's is).

`resolve_body_aerofoils()` replays the handler and the copy in file order.
`body_aerofoils_by_recursion()` derives each list again parent first, and
`check_body_aerofoils()` requires the two to agree. In the demo:

- `DEFAULT`, `LIGHTNING_SVT`, `LIGHTNING_SVT_2004`, `EX`, `FORD_GT` and `GT70`
  each declare a `FRONT_SPOILER` block and then a `REAR_SPOILER` block, so
  their lists run `REAR_SPOILER`, `FRONT_SPOILER` from the head. None of them
  inherits.
- No inheriting body declares a block, and each of the 50 inherits a non-empty
  list, so each copies two elements. 35 copy from one of those six directly
  (`FRONT_SPOILER` first), 12 through one other body (`REAR_SPOILER` first) and
  3 through two (`FRONT_SPOILER` first).
- The other 16 bodies, `CONE` among them, neither inherit nor declare a block,
  and their lists are empty.

`verify_text_databases()` checks on the real demo: every `:TYPE` word listed,
six of each word, the two derivations agreeing, and provenance copied 50, none
16 and own 6. `body_aerofoil_evidence_problems()` checks
[`field-evidence.json`](../analysis/selected/field-evidence.json): the
allocation and fill, each next-tag read, the enum arguments and store, each
read, spill, reload and store in line order, each 0, both `movsd` runs after the
stores they copy, the derived stores and the helper call's arguments, the float
constant, the link, the table and its strings, the helpers' and keepers' bytes
and every site of the copy's list branch. Every store's claim must name
`AEROFOIL`. `body_aerofoil_dispatch_problems()` follows the committed
`load_body_database.asm` to the handler and checks every instruction it can
reach. Its writes through registers must be exactly the mapped stores, `movsd`
runs, derived stores, next field and head. `ECX` must be set only to the
allocator's result, and `ESI` must hold it at every store through `ESI`. The
handler must write no absolute address and make no call but the allocation, the
fill, the mapped reads and the helper calls. Each store must write the value its
own read returned. The same check walks the copy's list branch in
`copy_body_record.asm`, which must write only the mapped stores, the next field
and the head, and the helpers' exports. `body_aerofoil_layout_problems()`
checks each offset against `Fr3BodyAerofoil` and requires every dword of the
element to be mapped. The new exports (`allocate_memory.asm`,
`normalize_vector3.asm`, `vector3_length.asm`, `cross_product3.asm`) and sites
add 251 byte-checked sites (1,337 in all).

### What the derived offsets hold

`BODY_AEROFOIL_ARITHMETIC` in [the parser](../scripts/text_database.py) maps
every instruction from `0x0051fcd5` to `0x0051fe11` in
[the body loader](../analysis/selected/load_body_database.asm) and every
instruction of the three helpers it calls there: 103 handler steps besides the
four `:POSITION` and link sites `BODY_AEROFOIL_ELEMENT` already maps
(`0x0051fcd8`, `0x0051fcdb`, `0x0051fce1`, `0x0051fe0e`), 30 in
[`normalize_vector3.asm`](../analysis/selected/normalize_vector3.asm), 17 in
[`vector3_length.asm`](../analysis/selected/vector3_length.asm) and 20 in
[`cross_product3.asm`](../analysis/selected/cross_product3.asm). Each step
names its operands: an element field, a stack slot at `EBP - 0x30` to
`EBP - 0x7c`, the float32 0.5, a register or an x87 register. `pN` below is the
N-th `:POSITION` line, at `+0x38`, `+0x48`, `+0x58` and `+0x68`. Every
subtraction, product and sum stored by an `fstp` to a float32 slot is rounded to
float32 there; the rest stay on the x87 stack.

- `u = p2 - p1` and `v = p4 - p1`, each component stored as a float32
  (`0x0051fcd5`–`0x0051fd25`). `normalize` (`0x0042b690`, called at
  `0x0051fd08` and `0x0051fd3a`) multiplies each of the first three components
  by `1 / sqrt(x*x + y*y + z*z)` (`fsqrt`, `fld1`, `fdivrp`) and stores it back
  as a float32.
- `cross product` (`0x0042b950`, called at `0x0051fd45` with `EAX` = element
  `+0x08`, `EDX` = normalized `u`, `EBX` = normalized `v`) stores
  `u.y*v.z - v.y*u.z` at `+0x08`, `u.z*v.x - v.z*u.x` at `+0x0c`,
  `u.x*v.y - v.x*u.y` at `+0x10` and 0 at `+0x14`.
- `p4 - p1` is formed again with its first component replaced by 0 (`ESI` = 0);
  `length` (`0x0042b830`, called at `0x0051fd76`) returns
  `sqrt(x*x + y*y + z*z)` in `ST0`, kept as a float32 at `EBP - 0x40`. The same
  for `p3 - p2` (`0x0051fdaa`) is kept at `EBP - 0x50`.
- `(|p2.x - p1.x| + |p3.x - p4.x|) * 0.5` and
  `0.5 * (|p2.y - p1.y| + |p3.y - p4.y|)` are kept as float32 at `EBP - 0x38` and
  `EBP - 0x30`.
- `sqrt` of the sum of their squares is stored at `+0x04` (`0x0051fe08`). Then
  the sum of the two lengths, times 0.5, is multiplied by that stored float32
  and the product is stored at `+0x04` again (`0x0051fe11`).

`body_aerofoil_arithmetic_problems()` requires the committed handler range and
helper exports to be exactly the program the map renders, every step and no
other instruction, each step byte-checked with its full length in
[`field-evidence.json`](../analysis/selected/field-evidence.json). Separately
from that rendering, it runs the committed instructions on names
(`run_body_aerofoil_arithmetic()`). The run follows the x87 stack, the
registers and every memory access. It refuses element writes outside the
mapped sites, a stack slot the map does not name, a slot read before it is
written, a read of any other memory and an unbalanced x87 stack. Each derived
offset must get the expression `body_aerofoil_formulas()` writes for it from the
planning read. The tests refuse a changed element offset, a swapped `fsub`
operand order (in the handler and in a helper), a dropped `fabs`, a changed
stack slot and an extra store. The new sites are 144 (89 in the handler, 24 in
`normalize`, 16 in `length` and 15 in `cross product`), which makes 1,590
byte-checked sites in all.

The same committed instructions run on numbers in exact rational arithmetic
(`X87Arithmetic`, `run_body_aerofoil()`): the written decimals of each
`:POSITION` line are rounded to float32 as the float reader stores them; every
`fadd`, `fsub`, `fmul`, `fdivrp` and `fsqrt` result is rounded to nearest-even
at an x87 precision control, 24, 53 or 64 bits, with the x87's exponent range;
and every `fstp` to a float32 rounds again. `derive_body_aerofoil()` computes
the same offsets from the formulas above without the instructions, and the two
agree bit for bit on every demo block and on 1,000 seeded random blocks in the
tests (with subnormal-adjacent, large-exponent and near-tie numbers), at all
three precisions. `check_body_aerofoil_derived()` requires `bodies.json`'s
values to be what the run gives for all 12 own blocks and the 100 copied
elements.

Which precision control the game sets is not established, so `bodies.json`
gives one `value` and `bits` with `same_at_precisions` when the float32 stored is
the same at all three, and `by_precision` otherwise. On the demo, 7 of the 12
blocks get a different last bit at 24 bits than at 53 and 64 in at least one
offset; 53 and 64 bits agree on every demo block, and in 6,000 seeded random
blocks, which is not a proof that they always agree. When the arithmetic would
raise an x87 exception other than precision before a store (denormal operand,
zero divide, invalid operation, overflow or underflow), whether it traps depends
on the exception masks the game sets, which are not established either. That
store and every later one get `status: "not established"` with the exceptions
raised at each precision. No demo block raises one.

The demo's own blocks (each word index is from the table above; `24`, `53/64`
where the precisions differ):

| Body | Line | Word | `+0x04` | `+0x08` | `+0x0c` | `+0x10` |
|---|---|---|---|---|---|---|
| `DEFAULT` | 512 | 1 | `0x400053c7` | `0x80000000` | `0x3f7b42f9`, `0x3f7b42f8` | `0x3e441b4c`, `0x3e441b4b` |
| `DEFAULT` | 519 | 8 | `0x3fdd3e76`, `0x3fdd3e77` | `0x80000000` | `0x3f7d43c0` | `0x3e154af7`, `0x3e154af6` |
| `LIGHTNING_SVT` | 1883 | 1 | `0x3fd89842` | `0x80000000` | `0x3f79523a` | `0x3e686086` |
| `LIGHTNING_SVT` | 1890 | 8 | `0x3fe8a5a0`, `0x3fe8a59e` | `0x80000000` | `0x3f7d8708`, `0x3f7d8709` | `0x3e0df9b2` |
| `LIGHTNING_SVT_2004` | 1958 | 1 | `0x3fd89842` | `0x80000000` | `0x3f79523a` | `0x3e686086` |
| `LIGHTNING_SVT_2004` | 1965 | 8 | `0x3fe8a5a0`, `0x3fe8a59e` | `0x80000000` | `0x3f7d8708`, `0x3f7d8709` | `0x3e0df9b2` |
| `EX` | 2223 | 1 | `0x3fd89842` | `0x80000000` | `0x3f79523a` | `0x3e686086` |
| `EX` | 2230 | 8 | `0x3fd1da92` | `0x80000000` | `0x3f7cf533` | `0x3e1d655e` |
| `FORD_GT` | 3062 | 1 | `0x4026e43f` | `0x80000000` | `0x3f7f3ef7`, `0x3f7f3ef6` | `0x3d9d130d` |
| `FORD_GT` | 3069 | 8 | `0x402ff3c8` | `0x80000000` | `0x3f7d46a3`, `0x3f7d46a4` | `0x3e14fc60`, `0x3e14fc61` |
| `GT70` | 3133 | 1 | `0x40266667` | `0x80000000` | `0x3f800000` | `0x00000000` |
| `GT70` | 3140 | 8 | `0x402ff3c8` | `0x80000000` | `0x3f7d46a3`, `0x3f7d46a4` | `0x3e14fc60`, `0x3e14fc61` |

`+0x14` is 0 in every element. `+0x08` is -0.0 in every demo element.

No unit, physics or gameplay meaning is claimed for any number, for the word
index or for the derived offsets.

## New finding: body derived dimensions

When a body's `DIMENSIONS` values are all zero, the handler calls
[`0x005206f0`](../analysis/selected/derive_body_dimensions.asm) with the record
([body stores](#new-finding-body-stores)). Every one of its 115 instructions,
`0x005206f0`–`0x00520814`, is now mapped (`BODY_DIMENSIONS_HELPER`) and
byte-checked. It makes no call and reads nothing but the record's `+ 0x28` list
head and, for each element, the `Fr3BodyCollisionSphere` fields `first`
(`+0x00`), `second` (`+0x04`), `third` (`+0x08`), `fourth` (`+0x10`) and
`next_address` (`+0x14`). It writes only its own stack slots and the record's
`+0x4c`, `+0x50`, `+0x54` and `+0x58`. What it computes:

- **Start.** Six float32 stack slots, a lower and an upper bound for each of
  the first, second and third numbers, are set to 0 (`xor edx, edx` at
  `0x005206fb`, stores `0x005206fd`–`0x0052070c`). A flag in `ECX` is set to 1
  (`0x00520712`). An empty list skips the walk (`je` at `0x00520719`).
- **Flag.** For each element, the first number is loaded into `EAX`, kept at
  `EBP - 0x10` (`0x0052071f`, `0x00520721`) and compared with 0.0 (`fldz`,
  `fcomp`, `fnstsw ax`, `sahf`, `0x00520724`–`0x0052072b`). `jbe` at
  `0x0052072c` keeps the flag when 0.0 is below or equal to the number;
  otherwise `xor ecx, ecx` at `0x0052072e` clears it. So a first number below
  0 clears it, and 0 or `-0.0` does not.
- **Bounds.** For each of the first, second and third numbers, the routine
  loads the number (the first from `EBP - 0x10`) and subtracts the element's
  fourth number for the lower bound (`fsub`) or adds it for the upper bound
  (`fadd`). It stores the result as float32 in a scratch slot (`fst`, which
  leaves the unrounded value in `ST0`), compares `ST0` with the bound slot and
  pops it (`fcomp`). `jae` skips the copy unless the value is below the lower
  bound and `jbe` skips it unless the value is above the upper bound. The copy
  moves the scratch slot's float32 to the bound slot through `EAX`. The six
  blocks run `0x00520730`–`0x005207b6`. Then the walk follows `+0x14`
  (`0x005207b9`) and repeats from `0x0052071f` while it is not 0 (`jne` at
  `0x005207be`).
- **Mirror.** If the flag is still set (`test ecx, ecx` and `je` at
  `0x005207c4`, `0x005207c6`), the first lower bound becomes the negated first
  upper bound (`fld`, `fchs`, `fstp`, `0x005207c8`–`0x005207cd`).
- **Results.** It loads the three upper bounds (`0x005207d0`–`0x005207d6`) and
  stores 0 at `+0x58` (`0x005207d9`). Through `fxch st(2)`, `fsub`,
  `fxch st(1)`, `fsub`, `fxch st(2)`, `fsub`, `fxch st(1)`
  (`0x005207e0`–`0x005207ef`), each upper bound has its own lower bound
  subtracted. Each difference is stored as float32 with `fstp` to a stack slot,
  reloaded into `EAX` and stored. The first value goes to `+0x4c`
  (`0x005207fc`), the second to `+0x50` (`0x00520805`) and the third to `+0x54`
  (`0x0052080b`).

`body_dimensions_program()` renders each mapped site as the instruction text
capstone gives it, from the map's slots, branch targets and the element offsets
in `BODY_LIST_ELEMENTS`. `body_dimensions_helper_problems()` walks every
instruction reachable from the entry, following both sides of each branch. Each
must be a mapped site with exactly the rendered text. Every mapped site must be
reached and byte-checked with as many bytes as its instruction. No other site in
the span may be byte-checked. Independently of the rendering, the check refuses
any call, any write through a register other than the four mapped stores through
`EBX`, any element offset the map does not read, any `[eax]` access but the
list head, and any stack slot the map does not name. It also evaluates the
`fxch`/`fsub`/`fstp` sequence by name and requires `+0x4c`, `+0x50` and `+0x54`
to receive the first, second and third numbers' upper minus lower bound. A
mutated copy of the export (a changed offset, a swapped `jae`/`jbe`, an extra
store, a call) is refused in the tests.

`parse_bodies()` computes the values when it reads an all-zero `DIMENSIONS`
line. It runs `derive_body_dimensions()` on the record's `COLLISION_SPHERE`
lines above that line, in loader order, which is file order. Each number is the
float32 the loader stored. The declaration keeps its zeros and gains
`recomputed_by: 0x005206f0`, `derived` (the three float32 values),
`derived_bits`, `derived_58` (0), `derived_flag` and `derived_from` (the lines
walked). `effective_fields` carries the same keys for an inheriting body whose
`DIMENSIONS` comes from such a declaration, since the copy moves the dwords
the routine stored. A body that derives and then inherits gets the parent's
values, and `overwritten` lists its declaration. A zero `DIMENSIONS` after
`INHERIT_TYPE` walks the body's own list, which the copy does not write. In the
demo the 15 bodies with a zero declaration are exactly the ones in the table. None
of them inherits, each declares all its `COLLISION_SPHERE` lines above
`DIMENSIONS`, and no inheriting body's `DIMENSIONS` comes from one of them
(`verify_text_databases()` checks all three). Every other body's `DIMENSIONS`
entry is unchanged.

| Body | `DIMENSIONS` line | `COLLISION_SPHERE` lines walked | Flag | `+0x4c` | `+0x50` | `+0x54` |
| --- | --- | --- | --- | --- | --- | --- |
| `CONE` | 42 | 3 (38–40) | 1 | 0.6 (`0x3f19999a`) | 1.5 (`0x3fc00000`) | 0.6 (`0x3f19999a`) |
| `CUBE` | 71 | 4 (66–69) | 1 | 0.992 (`0x3f7df3b6`) | 0.992 (`0x3f7df3b6`) | 0.992 (`0x3f7df3b6`) |
| `RECTANGLE_X` | 101 | 5 (95–99) | 1 | 0.992 (`0x3f7df3b6`) | 0.992 (`0x3f7df3b6`) | 1.992 (`0x3ffef9db`) |
| `RECTANGLE_Y` | 133 | 6 (125–131) | 1 | 1.0600001 (`0x3f87ae15`) | 2.06 (`0x4003d70a`) | 0.46 (`0x3eeb851f`) |
| `CYLINDER` | 162 | 4 (157–160) | 1 | 2 (`0x40000000`) | 2.5 (`0x40200000`) | 2 (`0x40000000`) |
| `SPHERE` | 190 | 1 (188) | 1 | 2 (`0x40000000`) | 2 (`0x40000000`) | 2 (`0x40000000`) |
| `TEST_TOWER_TOP` | 222 | 4 (214–220) | 1 | 5 (`0x40a00000`) | 6.75 (`0x40d80000`) | 5 (`0x40a00000`) |
| `TEST_TOWER_LEG` | 257 | 10 (246–255) | 1 | 1 (`0x3f800000`) | 12.4 (`0x41466666`) | 1 (`0x3f800000`) |
| `TYRE_SINGLE` | 285 | 3 (281–283) | 1 | 0.69 (`0x3f30a3d7`) | 0.34 (`0x3eae147b`) | 0.69 (`0x3f30a3d7`) |
| `TYRE_STACK` | 312 | 2 (309–310) | 1 | 0.7 (`0x3f333333`) | 1.4 (`0x3fb33333`) | 0.7 (`0x3f333333`) |
| `VERTICAL_FENCE` | 341 | 3 (336–338) | 1 | 0.2 (`0x3e4ccccd`) | 1.1 (`0x3f8ccccd`) | 0.2 (`0x3e4ccccd`) |
| `HORIZONTAL_FENCE` | 369 | 3 (365–367) | 1 | 0.15 (`0x3e19999a`) | 0.15 (`0x3e19999a`) | 1.81 (`0x3fe7ae14`) |
| `FENCE_PANEL` | 403 | 7 (393–401) | 1 | 0.97999996 (`0x3f7ae147`) | 0.97999996 (`0x3f7ae147`) | 0.08 (`0x3da3d70a`) |
| `SMALL_BOAT` | 461 | 4 (456–459) | 1 | 1.5 (`0x3fc00000`) | 1.5 (`0x3fc00000`) | 5.5 (`0x40b00000`) |
| `BIG_BOAT` | 494 | 6 (485–492) | 0 | 6 (`0x40c00000`) | 3 (`0x40400000`) | 8 (`0x41000000`) |

The flag stays set for 14 of the 15, whose first numbers are all 0 or above, so
their first value is twice the largest first number plus fourth. `BIG_BOAT` has
negative first numbers. Values are shown as the shortest decimal that reads back
to the same float32.

**Precision control.** The routine runs on the x87 stack, and the
precision-control setting at load time is not established. Every `fadd`, `fsub`
here combines two float32 values, and each result is either stored with `fst` or
`fstp` (rounded to float32) or compared with a float32 slot. Rounded to 24, 53
or 64 bits first, the comparison can come out differently only when the
rounded value equals the slot, and then the float32 the copy would store is that
slot's value. So the stored bounds and results are the same bit for bit under
all three settings. A float32 sum that falls in the float32 subnormal range is
exact. `run_body_dimensions_helper()` executes the committed export's own
instructions in exact rational arithmetic, rounding every `fadd` and `fsub`
result to 24, 53 or 64 bits. `check_body_dimensions()` runs it on every derived
body's written decimals at all three settings and requires `derived_bits`. The
tests do the same on synthetic lists and on random lists with wide exponents,
subnormals and near-ties. They include a case where the compare differs by
precision (`1.0 + 2**-30` equals the slot `1.0` only at 24 bits) and the stored
value does not.

The new sites take the helper from 6 to 115 byte-checked sites (1,446 in all).
The bound and flag names are analyst labels for what the instructions compute.
No unit, physics or gameplay meaning is claimed for the derived numbers or the
flag. `BODYDATA.DAT`'s header comment says "Leaving DIMENSIONS as 0,0,0 means
the system will automatically calculate the dimensions based on the collision
spheres"; it is quoted here as data, not as evidence.

## New finding: setup stores

The demo's `DATA/ASCII/CARS/CARSETUP.DAT` holds 55 `:CAR_TYPE` records. Three
inherit: `MACH1_SIXTY` from `MACH1_AGENT`, `MUSTANG_68B` from `MUSTANG_68` and
`THUNDERBIRD_MOVIE` from `THUNDERBIRD_2002`. `parse_setups()` in
[the parser](../scripts/text_database.py) reads it with the shared rules, with
these differences:

- `:CAR_TYPE` starts a record. Every other tag but `:INHERIT_TYPE` and `:END`
  must be one the setup loader dispatches (below), at most once per record. A
  registered tag that would reach the loader's default branch is refused, not
  dropped.
- Values are separated by commas (`0.5, 0.5`), and a line must hold exactly the
  values its handler reads: one number per float read, and for `MASS` one word
  and then four numbers. An empty value or two values with no comma between
  them is refused. Each line keeps its tokens as written beside the parsed
  values.
- `:GEARING_ARRAY`'s one integer is the number of rows that follow it, each an
  integer and a number, as the handler's loop reads them. It must fit the byte
  the handler stores. A tag, `:END` or the end of the file before the last row
  is refused, and so is a row past the count. The rows are kept as written,
  with their lines; what the handler writes for them is in
  [the next section](#new-finding-setup-gearing-and-natural-length-writes).
- Any other line that starts with no tag is refused, unless it starts with `/`
  and none of its words is a registry tag name. Such a line is kept in the
  record's `untagged`, not interpreted. The demo has one: line 1592,
  `/ F150 1998`, in `F100_1965`.

`text_database.py` writes `setups.json` beside the other six outputs, with the
declarations in file order, their lines and the source SHA-256, a
`handler_values` map
([next section](#new-finding-setup-gearing-and-natural-length-writes)) and an
`effective_fields` map (below). The other outputs are byte-identical to before.

[The setup loader](../analysis/selected/load_setup_database.asm) at `0x00524130`
creates its database with a `0x130`-byte payload (`0x00524144`, `call` at
`0x00524152`), keeps it at `0x0059784c` (`0x00524161`) and opens
`"cars\carsetup"` (`0x00524175`, data at `0x00582054`). Its tag loop reads the
next tag (`0x0052418e`–`0x00524195`) and keeps the ID in `ECX` (`0x0052419a`).
`CAR_TYPE` (`0x4d`, compare `0x0052447e`) allocates a node (`0x00524493`),
keeps it in `EDI` (`0x005244a0`), links it (`0x005244a2`), moves `EDI` to the
payload (`0x005244ac`) and reads the name into its first `0x14` bytes
(`0x005244a7`–`0x005244b3`). It then passes the name to the body lookup
(`call 0x005202b0` at `0x005244bd`) and keeps the result at `EBP - 0x18`
(`0x005244c3`); that body match is not mapped here. `EDI` is set nowhere else in
the loader except its zeroing at `0x0052417a` and its restore at `0x00524671`.
The closing ID `-0xb` (compare `0x005241b5`) reaches the branch that returns at
`0x00524677` and writes nothing.

The dispatch is a tree of range compares, as in the brake loader. Three tags
have no compare of their own: `SUSPENSION_INNER_TIE_SPACING` (`0x106`),
`SUSPENSION_MIN_EXTENSION` (`0x109`) and `SUSPENSION_OUTER_TIE_SPACING`
(`0x10c`) are the one ID a `jg` selects after a compare with the ID below them
and a compare with the ID above them. Each mapped handler calls the float reader
(`call 0x0042e680`) once per value and stores each value with `fstp` at
`EDI + offset` before the next read:

| Tag | ID | Compare | Value | Read | Store | Offset |
|---|---|---|---|---|---|---|
| `RELAXATION_LENGTH` | `0xd6` | `0x0052419c`, then `jg` `0x005241df` | only | `0x005241e3` | `0x005241e8` | `+0x18` |
| `BRAKE_PAD_FRICTION` | `0x18` | `0x005241a3`, then `jg` `0x0052435d` | first | `0x00524361` | `0x00524368` | `+0x48` |
| | | | second | `0x0052436b` | `0x00524370` | `+0x4c` |
| `BRAKE_DISTRIBUTION` | `0x16` | `0x00524532` | only | `0x0052453d` | `0x00524542` | `+0x50` |
| `CAR_GROUND_CLEARANCE` | `0x45` | `0x0052437f` | first | `0x00524390` | `0x00524397` | `+0x64` |
| | | | second | `0x0052439a` | `0x0052439f` | `+0x68` |
| `ANTI_ROLLBAR_STIFFNESS` | `0xd` | `0x00524514` | first | `0x0052451b` | `0x00524522` | `+0x70` |
| | | | second | `0x00524525` | `0x0052452a` | `+0x74` |
| `ANTI_DIVE_STIFFNESS` | `0xc` | `0x005241ac`, then `jg` `0x005244f6` | first | `0x005244fa` | `0x00524501` | `+0x7c` |
| | | | second | `0x00524504` | `0x00524509` | `+0x80` |
| `SUSPENSION_MOE` | `0x10a` | `0x005241ed`, then `jg` `0x0052422b` | first | `0x0052422f` | `0x00524236` | `+0x88` |
| | | | second | `0x0052423c` | `0x00524241` | `+0x8c` |
| `SUSPENSION_DAMPING` | `0x105` | `0x005241ff` | first | `0x0052420e` | `0x00524215` | `+0x94` |
| | | | second | `0x0052421b` | `0x00524220` | `+0x98` |
| `SUSPENSION_MIN_EXTENSION` | `0x109` | none: after `0x005241ed` and `0x00524333`, `jg` `0x00524338` | first | `0x0052467a` | `0x00524681` | `+0xb8` |
| | | | second | `0x00524687` | `0x0052468c` | `+0xbc` |
| `SUSPENSION_MAX_EXTENSION` | `0x108` | `0x00524333` | first | `0x00524340` | `0x00524347` | `+0xc4` |
| | | | second | `0x0052434d` | `0x00524352` | `+0xc8` |
| `SUSPENSION_UPPER_TIE_LENGTH` | `0x10d` | `0x0052424c`, then `jg` `0x0052429b` | first | `0x0052429f` | `0x005242a6` | `+0xd0` |
| | | | second | `0x005242ac` | `0x005242b1` | `+0xd4` |
| `SUSPENSION_LOWER_TIE_LENGTH` | `0x107` | `0x005241f4`, then `jg` `0x00524312` | first | `0x00524316` | `0x0052431d` | `+0xdc` |
| | | | second | `0x00524323` | `0x00524328` | `+0xe0` |
| `SUSPENSION_INNER_TIE_SPACING` | `0x106` | none: after `0x005241f4` and `0x005241ff`, `jg` `0x00524206` | first | `0x00524699` | `0x005246a0` | `+0xe8` |
| | | | second | `0x005246a6` | `0x005246ab` | `+0xec` |
| `SUSPENSION_OUTER_TIE_SPACING` | `0x10c` | none: after `0x0052424c` and `0x00524253`, `jg` `0x00524258` | first | `0x005246b8` | `0x005246bf` | `+0xf4` |
| | | | second | `0x005246c5` | `0x005246ca` | `+0xf8` |
| `WHEEL_SPACING` | `0x168` | `0x005242bc` | first | `0x005242cb` | `0x005242d2` | `+0x100` |
| | | | second | `0x005242d8` | `0x005242dd` | `+0x104` |
| `WHEEL_TOE_IN` | `0x169` | `0x005242e8` | first | `0x005242f5` | `0x005242fc` | `+0x10c` |
| | | | second | `0x00524302` | `0x00524307` | `+0x110` |

Four more tags reach handlers that do more than one read and one `fstp` per
value: `GEARING_ARRAY` (`0x8e`, compare `0x00524378`),
`SUSPENSION_NATURAL_LENGTH` (`0x10b`, compare `0x00524253`), `MASS`
(`0xa8`, compare `0x00524407`) and `AEROFOIL_ANGLES` (`0x4`, compare
`0x00524550`). All four are mapped instruction by instruction in
`SETUP_MAPPED_HANDLERS`
([next section](#new-finding-setup-gearing-and-natural-length-writes),
[the `MASS` section](#new-finding-setup-mass-writes) and
[the `AEROFOIL_ANGLES` section](#new-finding-setup-aerofoil-angles)).
`SETUP_DISPATCH_ONLY`, which listed a tag's compare, reader calls and record
writes until its handler was mapped, is now empty; the checks still accept an
entry.

Every other registry ID reaches the default branch at `0x005241be`, which
pushes the tag ID (`0x005241cf`) and the message
`"DB_SETUP: unknown data file tag %d"` (`0x005241d0`, data at `0x00582170`),
stores nothing and reads the next tag (`0x005241dd`).

`INHERIT_TYPE` (`0x9c`, compare `0x005243d5`) reads a name of up to `0x14`
bytes into a stack buffer (`0x005243e2`–`0x005243ec`), passes it to
[the setup lookup](../analysis/selected/find_setup_record.asm) (`call 0x00524ae0`
at `0x005243f4`), which walks the database at `0x0059784c`, and calls
[the setup copy](../analysis/selected/copy_setup_record.asm) with the result in
`EDX` and the record in `EAX` (`0x005243f9`–`0x005243fd`). It does not test the
lookup's result. The copy keeps the record at `EBP - 0x14` (`0x0052470a`) and
moves, from the parent to the record, the float at `+0x18`, the byte at
`+0x14`, the float at `+0x50` and 19 blocks with the F2 `movsd`/`movsb` pair:
`0x28` bytes from `+0x1c`, seventeen `0xc`-byte blocks from `+0x44` to
`+0x113` (around the float at `+0x50`), and `0x1c` bytes from `+0x114`. Together that is `+0x14`
and `+0x18`–`+0x12f`: every stored offset and every handler write, plus
18 dwords no tag writes (`SETUP_COPIED_ONLY`, the `copied_only_*` fields in the
header), and never the name. After its last block the copy reloads the record
and calls the body lookup `0x005202b0` (`0x005249a7`, `0x005249aa`); what
follows that call repeats the `AEROFOIL_ANGLES` handler's work for the
record's own body ([below](#new-finding-setup-aerofoil-angles)). It restores
the registers on each of its three exits.

Since the copy writes every stored offset, `effective_setup_fields()` replays
the loader the way `effective_brake_fields()` does: for each of the three
inheriting setups, each `SETUP_FIELD_STORES` field is declared, inherited along
a named path, or zero-filled, with its source line. `MACH1_SIXTY` and
`THUNDERBIRD_MOVIE` inherit all 16, and `MUSTANG_68B` declares
`SUSPENSION_MIN_EXTENSION` and `WHEEL_SPACING` after its `:INHERIT_TYPE`. The
bytes the three mapped handlers write are resolved too (`handler_fields`, next
sections). A dispatch-only declaration in an inheriting setup would be listed
under `unresolved` with no value; there are no dispatch-only tags now, and none
of the demo's three inheriting setups declares `AEROFOIL_ANGLES`.

`SETUP_FIELD_STORES`, `SETUP_MAPPED_HANDLERS`, `SETUP_DISPATCH_ONLY`,
`SETUP_RECORD`, `SETUP_DISPATCH` and `SETUP_COPY` record all of this, and
[`field-evidence.json`](../analysis/selected/field-evidence.json) byte-checks
every cited site against `fr3.exe` (462 instruction sites and the two strings
when this slice was written; 2,671 sites in all now). `verify_text_databases()` checks on the real demo:

- 55 records, the three inheritances above, 52 `GEARING_ARRAY` blocks, 52
  `SUSPENSION_NATURAL_LENGTH` lines, 54 `MASS` lines (all `BALLAST`), the one
  untagged line, a tag set of exactly the 16 mapped tags, the four
  mapped-handler tags and `INHERIT_TYPE`, and no
  mapped field or handler declared before `:INHERIT_TYPE`.
- `setup_evidence_problems()`: each compare immediate equals the tag's ID in
  `analysis/tags.json`, each selecting `jg` names its tag and jumps to its
  handler, and the three compare-less tags sit between their two compares. Each
  value's read and `fstp` store are in value order, and every byte-checked
  `[edi + n]` store in the loader is a mapped one. The
  allocation, file name, database, next-tag read, `CAR_TYPE` branch (with its
  no-body message), closing ID, default branch, every mapped handler step, the
  `MASS` table, the `INHERIT_TYPE` path, every copy move and block, and the
  lookup must have the listed bytes.
- `setup_dispatch_problems()` follows the compare tree of the committed
  `load_setup_database.asm` for every registry ID: each mapped ID reaches its
  handler, calls the float reader exactly at its mapped reads and writes the
  record exactly at its mapped stores; each mapped-handler ID reaches its
  handler and makes exactly its reader calls and writes; `INHERIT_TYPE`
  and `CAR_TYPE` write nothing; every other ID reaches the default branch; and
  every write through `EDI` anywhere in the loader belongs to a mapped
  handler.
- `setup_copy_problems()` checks each move and block of the committed
  `copy_setup_record.asm`, that `EDX` is never written and the record slot is
  kept once, and that the bytes it writes are exactly the written bytes plus
  `SETUP_COPIED_ONLY`, inside the record and past the name.
- `setup_layout_problems()` checks every mapped offset, handler write and
  copied-only dword against `Fr3SetupRecord` in
  [the C header](../recovered/fr3_database_layouts.h), which must
  `_Static_assert` each one and be `0x130` bytes.

The field names are analyst labels for "the tag's first or second value". The
first dword of each `0xc`-byte block is copied but written by no tag. No unit,
physics or front and rear meaning is claimed for any setup value, and no
`GEARING_ARRAY` row is interpreted. The car loader's resolution of
`CAR_SETUP_TYPE` came later ([car references](#new-finding-car-references)),
and the [Setups page](#setup-dossier) shows these stores and every setup's
declarations.

## New finding: setup gearing and natural-length writes

`SETUP_MAPPED_HANDLERS` maps what the `GEARING_ARRAY` and
`SUSPENSION_NATURAL_LENGTH` handlers of
[the setup loader](../analysis/selected/load_setup_database.asm) leave in the
record. Each handler is mapped as `steps`, its whole instruction chain from its
first instruction to its jump back to the tag loop. `setup_handler_problems()`
requires each step to be the instruction after the one before in the
committed disassembly, so nothing else runs between them, and
`setup_evidence_problems()` requires each step's bytes in
[`field-evidence.json`](../analysis/selected/field-evidence.json), with each
step starting where the one before ends. Both readers save and restore `ECX`
and `EDX` (the integer reader `EDX` at `0x0042e612`, the float reader `ECX` and
`EDX` at `0x0042e684`/`0x0042e685`, each restored before all three returns),
so the values the handlers keep in those registers survive the calls.

`GEARING_ARRAY` (handler `0x005243a9`):

| Step | Site | Instruction |
|---|---|---|
| count read | `0x005243a9`, `0x005243ab` | `mov eax, esi`; `call 0x42e610` (integer reader) |
| count kept | `0x005243b0` | `mov edx, eax` |
| count byte | `0x005243b2` | `mov byte ptr [edi + 0x14], dl` |
| zero test | `0x005243b5`, `0x005243b7` | `test eax, eax`; `je 0x52418e` (next tag) |
| row index | `0x005243bd`, `0x005243bf` | `mov eax, esi`; `call 0x42e610` |
| slot | `0x005243c4` | `lea ecx, [eax + 1]` (`8d 48 01`) |
| row number | `0x005243c7`, `0x005243c9` | `mov eax, esi`; `call 0x42e680` (float reader) |
| store | `0x005243ce` | `fstp dword ptr [edi + ecx*4 + 0x1c]` (`d9 5c 8f 1c`) |
| loop | `0x005243d2`, `0x005243d3` | `dec edx`; `jmp 0x5243b7` |

So `+0x14` holds the count's low byte, and a row whose first value is `i`
stores the float32 of its number at `+0x1c + 4 * (i + 1)` (which float32
depends on the precision control:
[the ASCII float reader](#the-ascii-float-reader-at-each-precision-control)).
The `je` at
`0x005243b7` tests the flags `test eax, eax` set on the first pass and
`dec edx` sets after each row, so the loop runs exactly count times. The header
names the byte `gearing_array_count_low_byte` and the ten dwords the copy's
first `0x28`-byte block moves `gearing_array_slot_index_m1` (`+0x1c`, index
-1), `gearing_array_slot_index_0` (`+0x20`) and so on to
`gearing_array_slot_index_8` (`+0x40`): positions named for the row index that
selects them, nothing more. On the demo, the 52 blocks have 6 (5 blocks), 7
(42) or 8 (5) rows, so no count is over 255. Every block's indices run from -1
up: -1 to 4, 5 or 6, so each row lands in `+0x1c`..`+0x38` and none outside
the ten copied slots, and no block repeats an index. `+0x3c` and `+0x40` are
never written by any demo setup.

`SUSPENSION_NATURAL_LENGTH` (handler `0x0052425e`) reads two floats, here
`first` and `second`. The float reader returns each as a float32: it stores
the ASCII reader's value with `fstp dword` and reloads it (`0x0042e6a2`,
`0x0042e6a5`). Which float32 that is depends on the precision control
([the ASCII float reader](#the-ascii-float-reader-at-each-precision-control)).
The x87 sequence, with the stack after each step:

| Site | Bytes | Instruction | ST0, ST1, ST2 after it |
|---|---|---|---|
| `0x00524260` | `e8…` | `call 0x42e680` | first |
| `0x00524267` | `d9 9f a0 00 00 00` | `fstp dword ptr [edi + 0xa0]` | (empty); `+0xa0` = first |
| `0x0052426d` | `e8…` | `call 0x42e680` | second |
| `0x00524272` | `d9 87 a0 00 00 00` | `fld dword ptr [edi + 0xa0]` | first, second |
| `0x00524278` | `d9 e8` | `fld1` | 1, first, second |
| `0x0052427a` | `de f1` | `fdivrp st(1)` | 1 / first, second |
| `0x0052427c` | `d9 c9` | `fxch st(1)` | second, 1 / first |
| `0x0052427e` | `d9 97 a4 00 00 00` | `fst dword ptr [edi + 0xa4]` | unchanged; `+0xa4` = second |
| `0x00524284` | `d9 e8` | `fld1` | 1, second, 1 / first |
| `0x00524286` | `de f1` | `fdivrp st(1)` | 1 / second, 1 / first |
| `0x00524288` | `d9 c9` | `fxch st(1)` | 1 / first, 1 / second |
| `0x0052428a` | `d9 9f ac 00 00 00` | `fstp dword ptr [edi + 0xac]` | 1 / second; `+0xac` = f32(1 / first) |
| `0x00524290` | `d9 9f b0 00 00 00` | `fstp dword ptr [edi + 0xb0]` | (empty); `+0xb0` = f32(1 / second) |

The divide's operand order comes from its bytes, not from a disassembler's
rendering. In the Intel SDM's opcode table for FDIVR/FDIVRP, `DE F0+i` is
`FDIVRP ST(i), ST(0)`: divide ST(0) by ST(i), store the result in ST(i) and
pop. `DE F8+i` is `FDIVP ST(i), ST(0)`, which divides ST(i) by ST(0). So
`de f1` leaves ST(1) = ST(0) / ST(1) = 1 / first. (GNU `objdump` in AT&T syntax
famously names these two encodings the other way round.)
`run_setup_x87()` decodes each step from its bytes with that table
(`decode_setup_x87()`), requires its text to be what capstone writes for the
decoded instruction, and executes it. Run on names, it must store exactly
`first`, `second`, `f32(1 / first)` and `f32(1 / second)`
(`setup_handler_problems()` checks this against the committed disassembly).
Run in exact rational arithmetic (`X87Arithmetic`) at each x87 precision
control (24, 53 and 64 bits), on the two float32 the float reader returns at
that precision, it gives the stored bits at each. The precision control at
load time is not established, so a store counts as established only when all
three give the same bits and no exception besides precision is raised; a
store whose bits differ by precision gives each precision's instead. A zero
value, for example, raises zero divide and leaves every store of its
declaration unestablished. 25 of the 52 demo declarations are established. In
the other 27, 58 of the 108 stores differ by precision, every one because a
value reads differently at 24 bits; none raises an exception. A test checks a
worked example by hand: `0.8, 3` stores `0x3f4ccccd`, `0x40400000`, `0x3fa00000` (1.25) and
`0x3eaaaaab`. The header names the four dwords `suspension_natural_length_first`,
`_second`, `_reciprocal_first` and `_reciprocal_second`.

`setups.json` gains `handler_values`, one entry for each setup that declares
either tag. Each entry gives what that declaration's handler writes:

- `GEARING_ARRAY`: the count, `count_low_byte` (offset, value, and whether the
  count `fits` the byte), `established` (every row the same float32 at every
  precision), each row with its line, index, slot, offset, `in_slots`, float32
  value and bits, or null and `by_precision` when the precisions read it
  differently (and `overwritten_by` for a row a later row with the same index
  replaces), `outside_slots`, `written_slots` and `zero_slots`, the slots the
  record ends up with zero-filled.
- `SUSPENSION_NATURAL_LENGTH`: both reads as written with their float32 bits
  (or `by_precision`), `established`, and the four stores with their field,
  the expression each computes, and its float32 value and bits, or null and
  the store's own `by_precision`. An unestablished declaration also has
  `by_precision` (each precision's four stores) and `raised`.

`effective_setup_fields()` gives each inheriting setup `handler_fields`: for
each of the two tags, every byte or dword its handler writes (`+0x14`, the ten
slots, the four dwords), each declared, inherited along a named path, or
zero-filled, with its source line, value and bits (and `by_precision` for one
whose bits differ by precision). `setup_handler_state()`
replays the records in file order. The copy writes all of these bytes, so a
handler declaration before `:INHERIT_TYPE` is overwritten (listed under
`overwritten`), while one after it writes only its own slots and keeps the
parent's others. `setup_handler_fields_by_recursion()` derives the same fields
parent first, and the two must agree. In the demo, `MACH1_SIXTY`,
`MUSTANG_68B` and `THUNDERBIRD_MOVIE` declare neither tag, so all of their
handler bytes are inherited from their parents or zero-filled.

`verify_text_databases()` also checks on the real demo: the row counts and
indices above, no row outside the slots, no count over 255, no
`SUSPENSION_NATURAL_LENGTH` replay that raises an exception, the two
derivations of `handler_fields` agreeing, and the counts of values read
differently by precision below (`SETUP_DEMO_PRECISION`).

No `GEARING_ARRAY` row is read as a gear or a ratio, and no unit, physics or
front and rear meaning is claimed for either the gearing slots or the
natural-length values and reciprocals. `MASS` is mapped in the next section
and `AEROFOIL_ANGLES`, with the setup-to-body match, in
[the one after](#new-finding-setup-aerofoil-angles).

### The ASCII float reader at each precision control

Every number the four mapped handlers read comes from the float reader
`0x0042e680`, which for the setup loader's reader (type 0) calls
[the ASCII float reader](../analysis/selected/read_ascii_float.asm) at
`0x0042d430` and stores what it returns as a float32 (`fstp dword` at
`0x0042e6a2`, `fld dword` at `0x0042e6a5`). The ASCII reader does not convert
the decimal with one rounding. It builds the value on the x87, digit by digit:

| Sites | Instructions | What they do |
|---|---|---|
| `0x0042d442`, `0x0042d478`, `0x0042d47c`, `0x0042d4d1` | `mov edi, 1`; `cmp byte ptr [ebp - 0x20], 0x2d`; `je 0x42d4c6`; `mov edi, 0xffffffff` | the sign in `EDI`: 1, or −1 after a `-` |
| `0x0042d47e`..`0x0042d488` | `xor edx, edx`; `mov dword ptr [ebp - 0x28], edx`; `mov dword ptr [ebp - 0x24], edx` | the value, a qword at `EBP - 0x28`, starts at 0.0 |
| `0x0042d490`..`0x0042d497` | `call 0x42d040`; `test eax, eax`; `jne 0x42d4dd` | a character the delimiter test rejects is a digit |
| `0x0042d499`, `0x0042d49c`, `0x0042d4b0` | `fld qword ptr [ebp - 0x28]`; `fmul qword ptr [0x54b864]`; `fstp qword ptr [ebp - 0x28]` | value = f64(value × 10.0) |
| `0x0042d4a7`, `0x0042d4ad`, `0x0042d4b3`..`0x0042d4bc` | `sub eax, 0x30`; `mov dword ptr [ebp - 0x18], eax`; `fild dword ptr [ebp - 0x18]`; `fadd qword ptr [ebp - 0x28]`; `fstp qword ptr [ebp - 0x28]` | value = f64(digit + value) |
| `0x0042d4dd`, `0x0042d4e1`, `0x0042d4f2` | `cmp byte ptr [ebp - 0x20], 0x2e`; `jne 0x42d5a1`; `mov esi, 1` | a `.` starts the fraction with `ESI` = 1; any other delimiter ends the number |
| `0x0042d512` | `imul esi, esi, 0xa` | `ESI` × 10 for each fraction digit, in 32 bits |
| `0x0042d51e`..`0x0042d53a` | `fldz`; `fild`; `fstp qword ptr [ebp - 0x30]`; `fcomp qword ptr [ebp - 0x30]`; …; `fcomp qword ptr [0x54b86c]`; `ja 0x42d588` | the digit as a qword, compared with 0 and with 9.0: neither `ja` is taken for `0` to `9` |
| `0x0042d53c`..`0x0042d55b` | `fild dword ptr [ebp - 0x18]` (`ESI`); `fdivr qword ptr [ebp - 0x30]`; `fld`; `fxch st(1)`; `fstp qword ptr [ebp - 0x30]`; `fadd qword ptr [ebp - 0x30]`; `fstp qword ptr [ebp - 0x28]` | value = f64(value + f64(digit / `ESI`)) |
| `0x0042d58b`..`0x0042d594` | `fild dword ptr [ebp - 0x18]` (the sign); `fmul qword ptr [ebp - 0x28]`; `fstp dword ptr [ebp - 0x1c]`; `fld dword ptr [ebp - 0x1c]` | the result: f32(sign × value) |

Each `fmul`, `fadd` and `fdivr` result is rounded to the precision control
before the `fstp qword` rounds it to float64, and the precision control at
load time is not established. At 24 bits every step is rounded to 24 bits,
so the result need not be the float32 nearest the decimal: `0.65`, built as
6 / 10 then + 5 / 100, reads as `0x3f266667` at 24 bits and as `0x3f266666`,
the nearest, at 53 and 64. `ESI` is multiplied in 32 bits and loaded as a
signed dword, so from the tenth fraction digit on it is not a power of ten: at
the twelfth it is 10^12 mod 2^32, which `fild` reads as −727,379,968, so
`0.000000000001` reads as about −1.37 × 10^−9 (a test checks it).

`setup_float32()` replays this in exact rationals with `X87Arithmetic` at one
precision control. `SETUP_ASCII_FLOAT_STEPS` lists every instruction it relies
on with its bytes, and `setup_float32_problems()` requires the committed export
to hold each at its VA with exactly those bytes and that text (the export
itself is compared byte for byte with a fresh one from `fr3.exe`). The two
qwords, 10.0 at `0x0054b864` and 9.0 at `0x0054b86c`, are byte-checked data in
`field-evidence.json`. The delimiter test at `0x0042d040`, followed for every
character as for the `MASS` words, must reject every digit and accept `.`, the
comma, space, tab, CR and LF.

What the replay assumes rather than establishes:

- The loop before the number (`0x0042d457`..`0x0042d476`) skips characters
  until a `-` or one whose entry in the character table at `0x00597a6d` has bit
  `0x20`. That a digit's entry has it is not byte-checked, so the replay starts
  at the value's `-` or first digit, and it refuses a value written with a
  leading `+` or `.`, which that loop would skip.
- The character after a value is taken to be a comma, space, tab or line end,
  as `setup_values()` splits the line. A number written right before `//` is
  not modelled, and neither is the put-back routine `0x00401940` the reader
  calls at `0x0042d5b1` before it stores the result.
- The character reader `0x004019b0`, called for each character, is not
  mapped either: the replay takes it to return the line's next character.
  After a `.` the reader tests its result (`test eax, eax` at `0x0042d4fc`)
  and for 0 calls `0x0040a580` and `0x0040a640` (`0x0042d565`..`0x0042d583`);
  the replay assumes that path is not taken.
- A fraction of more than 31 digits, where `ESI` wraps to 0 and the division
  raises an exception, and a value beyond float64 or float32 are refused.

Every handler number is read at all three precision controls. A read, a
gearing row or a store keeps one float32 (`bits` and `value`) only when all
three agree; otherwise its `bits` and `value` are null and `by_precision` gives
each precision's, with no claim about which one the game uses. A declaration's
`established` says whether all of its stores agree. This slice first took the
float32 nearest each decimal at every precision, so every demo number had one
float32 and all 52 `SUSPENSION_NATURAL_LENGTH` declarations were established.
Replaying the reader changed that. On the demo, 121
of the 788 numbers the four handlers read are read as one float32 at 24 bits
and another at 53 and 64: 74 `GEARING_ARRAY` rows, 34
`SUSPENSION_NATURAL_LENGTH` values (`0.65`, `0.69`, `0.72` and `0.84` among
them), one `MASS` number and 12 `AEROFOIL_ANGLES` values. So 9 of the 52
`GEARING_ARRAY` declarations are established (290 of 364 rows), 25 of the 52
`SUSPENSION_NATURAL_LENGTH` declarations (150 of 208 stores), 53 of the 54
`MASS` declarations (323 of 324 stores) and 40 of the 52 `AEROFOIL_ANGLES`
declarations (92 of 104 values). `verify_text_databases()` requires these
counts (`SETUP_DEMO_PRECISION`) when `CARSETUP.DAT` is the demo's.

## New finding: setup MASS writes

`SETUP_MAPPED_HANDLERS` also maps the `MASS` handler of
[the setup loader](../analysis/selected/load_setup_database.asm), the same way:
its `steps` run from `0x00524412` to the jump back to the tag loop at
`0x00524479`, each the instruction after the one before, and every step is
byte-checked in [`field-evidence.json`](../analysis/selected/field-evidence.json).
The handler has no branches:

| Site | Bytes | Instruction | What it does |
|---|---|---|---|
| `0x00524412`, `0x00524417` | `bb 08 00 00 00`, `ba 38 31 59 00` | `mov ebx, 8`; `mov edx, 0x593138` | passes the 8-entry word table the body loader's `MASS` uses (`BODY_MASS_KINDS`) |
| `0x0052441c`, `0x0052441e` | `89 f0`, `e8…` | `mov eax, esi`; `call 0x42e820` (enum reader) | reads the word |
| `0x00524423` | `89 87 14 01 00 00` | `mov dword ptr [edi + 0x114], eax` | stores the word's table index at `+0x114` |
| `0x00524429`, `0x0052442b` | `89 f0`, `e8…` | `mov eax, esi`; `call 0x42e680` (float reader) | reads the first number |
| `0x00524432` | `d9 9f 28 01 00 00` | `fstp dword ptr [edi + 0x128]` | stores the **first** number at `+0x128` |
| `0x00524438`, `0x0052443f` | `e8…`, `d9 5d dc` | `call 0x42e680`; `fstp dword ptr [ebp - 0x24]` | spills the second number |
| `0x00524442`, `0x00524449` | `e8…`, `d9 5d e0` | `call 0x42e680`; `fstp dword ptr [ebp - 0x20]` | spills the third number |
| `0x0052444c` | `e8…` | `call 0x42e680` | the fourth number stays in ST0 |
| `0x00524451` | `8b 45 dc` | `mov eax, dword ptr [ebp - 0x24]` | reloads the second number's bits |
| `0x00524454` | `c7 87 24 01 00 00 00 00 00 00` | `mov dword ptr [edi + 0x124], 0` | stores a constant zero at `+0x124` |
| `0x0052445e` | `89 87 18 01 00 00` | `mov dword ptr [edi + 0x118], eax` | stores the second number's bits at `+0x118` |
| `0x00524464` | `8b 45 e0` | `mov eax, dword ptr [ebp - 0x20]` | reloads the third number's bits |
| `0x00524467` | `d9 5d d4` | `fstp dword ptr [ebp - 0x2c]` | spills the fourth number, emptying the x87 stack |
| `0x0052446a` | `89 87 1c 01 00 00` | `mov dword ptr [edi + 0x11c], eax` | stores the third number's bits at `+0x11c` |
| `0x00524470`, `0x00524473` | `8b 45 d4`, `89 87 20 01 00 00` | `mov eax, dword ptr [ebp - 0x2c]`; `mov dword ptr [edi + 0x120], eax` | stores the fourth number's bits at `+0x120` |
| `0x00524479` | `e9 10 fd ff ff` | `jmp 0x52418e` | back to the tag loop |

(The `mov eax, esi` before each later float read, at `0x00524430`,
`0x0052443d` and `0x00524447`, passes the reader again; the table lists only
the first.) So a `:MASS W, a, b, c, d` line leaves `index(W)`, `b`, `c`, `d`,
`0` and `a` at `+0x114`..`+0x128`: the first number goes to `+0x128`, not
`+0x118`. `run_setup_moves()` decodes each step from its bytes
(`decode_setup_move()`), requires its text to be what capstone writes for it,
and replays the handler on names: it must store `word_index`, `second`,
`third`, `fourth`, `zero` and `first` at `+0x114`..`+0x128`, each record
write's `source` in the map, and pass the second to fourth numbers through
exactly the mapped stack slots (`spills`: each `fstp` to `EBP - 0x24`,
`- 0x20` or `- 0x2c`, its reload and its store). The enum reader call needs
the reader in `EAX`, `EBX` = 8 and `EDX` = `0x00593138`, which must be
`BODY_MASS_KINDS`'s table and entry count. The numbers move as float32 bits,
by `fstp` and `mov`, with no x87 arithmetic: each is the float32 the float
reader returns for it at each precision control, as for the other setup tags
([the ASCII float reader](#the-ascii-float-reader-at-each-precision-control)).

The word is resolved with the rule `ENUM_READER_PATH` maps for a reader of
type 0: the index of the first `BODY_MASS_KINDS` entry equal to the word,
ignoring the case of A-Z (`body_mass_kind()`). The setup loader opens its
reader with type 0: it clears `EBX` at `0x00524168` (`31 db`) and calls the
reader opening `0x004f8fb0` at `0x0052417c` without writing `EBX` in between
(`reader_type`, checked in the committed disassembly and byte-checked). For a
word no entry matches, the ASCII enum reader calls `0x0040a640` before it
returns, and that routine is not mapped, so whether the handler goes on to
store anything is not established: the declaration has `established: false`
and no value for any of its six dwords, rather than the entry count 8 the
reader would return.

`setups.json`'s `handler_values` gives each setup that declares `MASS` its
word as written, whether it is `listed`, its index and the table entry it
matched (with the entry's address), the four numbers as written with their
float32 bits (or `by_precision`), `established`, and the six stores in offset
order, each with its field, `source`, value and bits (the index and the zero
as integers). A store whose number the precisions read differently has null
`value` and `bits` and that number's `by_precision`, and leaves the
declaration not `established`.
`effective_setup_fields()` resolves `MASS` for each inheriting setup in
`handler_fields`, as declared, inherited along its `INHERIT_TYPE` path, or
zero-filled, instead of listing it under `unresolved`. The copy's last block
moves all six dwords (`0x1c` bytes from `+0x114`), so a `MASS` line before
`:INHERIT_TYPE` would be overwritten. The header names the six dwords
`mass_word_index`, `mass_value_2`, `mass_value_3`, `mass_value_4`, `mass_zero`
and `mass_value_1`: positions on the line, nothing more.

On the demo, 54 of the 55 setups declare `MASS`, every word is `BALLAST`
(index 1), none is unlisted, and all three inheriting setups resolve all six
dwords: `MACH1_SIXTY` and `MUSTANG_68B` declare their own `MASS` after
`:INHERIT_TYPE`, and `THUNDERBIRD_MOVIE` inherits `THUNDERBIRD_2002`'s.
`verify_text_databases()` checks those counts. 53 of the 54 declarations are
established: `MODEL_A`'s, at line 74, writes its first number as `0.45`,
which reads as `0x3ee66667` at 24 bits and `0x3ee66666` at 53 and 64, so its
`+0x128` has `by_precision`. No `MASS` value is read as a
mass, weight, position or offset, and no unit or physics is claimed for any of
them.

## New finding: setup aerofoil angles

`SETUP_MAPPED_HANDLERS` maps the `AEROFOIL_ANGLES` handler of
[the setup loader](../analysis/selected/load_setup_database.asm) from
`0x00524559` to the jump back to the tag loop at `0x00524651`, each step the
instruction after the one before and byte-checked in
[`field-evidence.json`](../analysis/selected/field-evidence.json). It also maps
the two body helpers the handler calls, now exported as
[`get_body_aerofoil_value`](../analysis/selected/get_body_aerofoil_value.asm)
(`0x005142d0`) and
[`set_body_aerofoil_value`](../analysis/selected/set_body_aerofoil_value.asm)
(`0x00514140`), and the path their values take through the routines they call
(`SETUP_AEROFOIL_HELPERS`). Those callees are exported too, one `.asm` file
each: `clamped_vector_asin`, `runtime_asin`, `runtime_checked_sqrt`,
`runtime_atan2`, `direction_from_angles`, `sine_and_cosine`, `lerp4`,
`distance3` and `normalize3_to`, so the routines page places every instruction
site in a disassembly file. The labels are analyst names.

The handler reads two floats and stores the first at `+0x58` and the second at
`+0x5c` (`0x0052456a`, `0x00524575`), the float32 the reader returns at each
precision control, as for the other setup tags
([the ASCII float reader](#the-ascii-float-reader-at-each-precision-control)).
The body is the one the `:CAR_TYPE` branch looked up by
the setup's own name and kept at `EBP - 0x18` (`0x005244c3`). The body loader
links each record at the head of its list (`EBX` cleared at `0x0051ff77`, then
`0x0042efe2` and `0x0042efe5`), and the lookup walks from the head, so it meets
the bodies in reverse file order: of two body names that differ only in case,
the later one is found. Then, for kind 1
(`FRONT_SPOILER`) with the first value and kind 8 (`REAR_SPOILER`) with the
second, it:

1. calls `0x005142d0` with the body in `EAX`, the kind in `EDX` and `EBX`
   pointing at a stack slot, `EBP - 0x28` (`0x00524578`, `0x005245e9`);
2. multiplies what the slot holds by the float32 at `0x00582194`
   (`0x42652ee1`, 57.29578), stores the float32 product back in the slot
   (`fst`), subtracts the value and takes the absolute difference;
3. compares 1.0 with it (`fld1`, `fcompp`, `fnstsw ax`, `sahf`, `jae` at
   `0x00524595` and `0x00524606`). By the Intel SDM, `fcompp` sets C0 when
   ST(0) < ST(1) and C3 when they are equal, and `sahf` copies them to CF and
   ZF, so the `jae` skips the message exactly when 1 ≥ the difference. A
   difference of exactly 1 prints nothing; anything above 1, or an unordered
   compare, calls `0x004f9600` with the body's name (`body + 1`) and
   `"%s. Altering the Front spoiler by more than 1 deg. Perhaps a problem?"`
   (`0x005820bc`), or the `Back` message at `0x00582128` for kind 8;
4. multiplies the value by the float32 at `0x00582198` (`0x3c8efa35`,
   0.017453292), stores the float32 on the stack and calls `0x00514140` with
   the body in `EAX` and the kind in `EDX` (`0x005245c1`, `0x00524631`);
5. when that returns 0, calls `0x004f9600` with
   `"DB_SETUP: doesnt have %s aerofoil"` (`0x00582104`) and the kind's word
   table entry (`0x0059315c` or `0x00593178`).

Both helpers walk the body's `AEROFOIL` list from `+0x24` through each
element's `+0x78` and stop at the first element whose `+0x00` (the `:TYPE`
word's index) equals `EDX`. With none, `0x005142d0` returns 0 and does not
touch the slot, and `0x00514140` returns 0 (popping its argument).

The issue that asked for this slice expected `0x005142d0` to read a stored
value back. The bytes say otherwise. With an element, it passes element + 8 to
`0x0042af70`, which loads the dword at element `+0x0c` and clamps it (below
−1.0, the qword at `0x0054b714`, or unordered: −1.0; as a signed integer above
`0x3f800000`: 1.0). It then calls `0x00536040`, which computes 1 − x²
(`fld st(0)`, `fmul st(0)`, `fld1`, `fsubrp`), runs `fsqrt` in `0x0053b3ba`
when `ftst` finds it not negative, and runs `fpatan` in `0x00535fb3`: the
arcsine of x, as atan2(x, √(1 − x²)). That `fpatan` path needs bit 0 of the
byte at `0x00598018` clear, as it is in the image (byte-checked); `0x0053e6e0`
sets it after a check that is not mapped, and the other path (`0x0053b354`) is
not mapped. Back in `0x005142d0`: `fld` of the float32 at `0x0057fe88`
(`0x3fc90fdb`), `fxch`, `fstp [ebx]`, `fsub [ebx]`, `fchs`, `fstp [ebx]`. So
the slot gets f32(f32(asin(y)) − 1.5707964), and the helper returns 1.

With an element, `0x00514140` adds the float32 at `0x0057fe7c` (`0x3fc90fdb`)
to its argument, stores the float32 sum and calls `0x0042afe0` with element + 8,
which calls `0x0042cf90` (`fsin`, `fcos`) on 0 and on that sum and writes
element `+0x08`..`+0x14`; `+0x0c` gets f32(sin(sum)). `0x00514140` then writes
`+0x38`..`+0x54` with its own `fstp` through `ECX`, from other element dwords
and what `0x0042b990`, `0x0042ba30` and `0x0042b6d0` compute. Those three
write only through the stack addresses it passes them, or return in ST0. It
returns 1.
`setup_aerofoil_helper_problems()` checks that the two helpers' steps are
exactly their committed exports, that both walk the list as described, and that
the element offsets `0x00514140` writes are exactly those twelve dwords. Only
`+0x0c` is replayed, because it is the only one the next read takes.

`0x00514140` writes the body record, not the setup. Element `+0x0c` starts as
the body loader left it
([body aerofoils](#new-finding-body-aerofoils): `body_aerofoil_derived()`), so
the read depends on the body's `:POSITION` data and on any earlier setup that
wrote the same element. The loader calls the body loader (`0x0051f8d0`) before
the setup loader (`0x00524130`) from `0x0051f830`.

The `:INHERIT_TYPE` copy repeats all of this. After its last block it looks
the record's own name up in the body database (`0x005249aa`), keeps the result
in `ESI` and `ECX` and, when there is one, runs the same two kinds on the
values it has just copied to `+0x58` and `+0x5c`. It uses its own slot
(`EBP - 0x18` in its frame) and the constants at `0x005821c8` and
`0x005821cc`, equal to the handler's (`SETUP_AEROFOIL_TAIL`). So an inheriting
setup does write its own body, with its parent's values. The issue expected
the opposite. With no body, the copy pushes the record with
`"Can't match Car setup to Car data. Name %s"` (`0x0058219c`), calls
`0x0040a640` and returns.

What is not established:

- A setup no body matches. The `:CAR_TYPE` branch tests the lookup's result
  (`0x005244c9`) and, for 0, calls `0x0040a580` and then `0x0040a640` with the
  record and `"Can't match Car setup to Car body data. Name %s"` (`0x0058208c`).
  Neither is mapped. If `0x0040a640` returns, the loader goes on to the next
  tag with 0 as the body, and `0x005142d0` would read the dword at address
  `0x24`. `setups.json` gives such a declaration only its stores and this
  status.
- Every message path assumes `0x004f9600` returns and keeps `EBX`, `ECX`,
  `ESI` and `EDI`. It saves `EBX` and `EDX` itself, but its callees
  `0x005347d4` and `0x0040a860` are not mapped (`assumes`).
- The x87 results of `fpatan` and `fsin`. The Intel SDM (Vol. 1, 8.3.10) bounds
  their error at under one unit in the 64-bit significand; the replay allows a
  relative 2^-61 around the exact value (90-digit decimal series). A float32
  store counts only when that whole interval rounds to one float32; otherwise
  the value is null. The margin is taken to cover `fsin`'s argument reduction
  only for arguments up to 3π/4 in magnitude, where at most one multiple of π/2
  is removed and the sine is then at least sin(π/4); a larger argument leaves
  the stored sine null.
- The precision control, as before. Each run is replayed at 24, 53 and 64
  bits, each on the two values as the reader returns them at that precision,
  and a value that differs is given `by_precision`.

The loader's slot `EBP - 0x28` is written only by the handler (checked on the
committed disassembly), so a `0x005142d0` that finds no element compares
whatever the previous declaration left there, which is unknown for the first.
Each run is replayed with `run_setup_aerofoil()`. It decodes every step from
its bytes, requires the text capstone writes for it, and executes the
registers, stack, x87 and flags. `setup_handler_problems()` and
`setup_aerofoil_tail_problems()` run it on two scenarios: one whose read gives
each value back (no message), and one whose read is far from it and whose set
finds nothing (all four messages). The calls, arguments and stores must be
exactly those listed above.

`setups.json` gains `aerofoil_angles`: for each of the 55 setups, the matched
body (name and line), its `AEROFOIL` list (position, kind, word, source block),
and in file order each declaration (its reads and stores) and each copy tail
(its parent and the values copied). For each kind it gives the element found
(position, source block, path) or null, `y` before the read, the clamped
input, the float32 arcsine, the slot value read, the `product`, `over_one`
(whether the message branch runs), the `warning` message and its argument,
the `argument` passed to `0x00514140`, whether it finds the element, the
stored sum (`angle`), `+0x0c` after (`y_after`), the offsets it writes, and
the `missing` message.

On the demo, `verify_text_databases()` pins these counts (`SETUP_DEMO_AEROFOIL`).
It requires them only when `CARSETUP.DAT` and `BODYDATA.DAT` both have the
SHA-256 the committed demo file manifest records (`demo_database()`), because
they depend on the two files together:

- 52 declarations (line 2388's `//:AEROFOIL_ANGLES` is commented out) and the
  three inheriting setups' copy tails;
- every setup matches a body, and every get and set finds its element;
- 12 kinds whose difference is over 1 at every precision, so their message
  runs: `RANCH_1972` (1), `COBRA` (8), `RS200` (1 and 8), `ESCORT_RS` (8),
  `FORD_GT` (1 and 8), `GT70` (8), `GT90` (1), `INDIGO` (1), `MUSTANG_GTR` (8)
  and `TAURUS_STOCK_A` (1);
- no compare whose result depends on the precision or is unknown;
- 40 of the 52 declarations established. In the other 12 the second value
  reads as one float32 at 24 bits and another at 53 and 64: `-7.97` in
  `RANCH_1972`, `LIGHTNING_SVT`, `LIGHTNING_SVT_2004`, `POWERSTROKE`,
  `EXPLORER`, `F1_1948`, `F100_1956`, `F100_1965`, `F150`, `F150_2004` and
  `F350`, and `-8.36` in `INDIGO`. Their read and store at `+0x5c` in
  `handler_values` have `by_precision` (and the declaration
  `established: false`), and so does `INDIGO`'s kind 8 `argument`; the other
  `-7.97` arguments round to one float32 at every precision. No compare
  changes.

Synthetic tests cover a body with no `FRONT_SPOILER` or `REAR_SPOILER`
element, a setup with no body, differences of exactly 1 and just above it, and
an inheriting setup whose copy tail writes its own body. Only the messages'
own words mention spoilers and degrees. No unit, angle, physics or in-game
behaviour is claimed for any of these values.

## New finding: tyre payload and tables

The loader at `0x00523820` supplies size `0x58` when creating the tyre database.
Its branches compare actual registry IDs and write the following payload fields.
The record lies after a separate `0x20`-byte database node header.

| Payload offset | Field | Evidence |
|---|---|---|
| `0x00` | Name, 20 bytes | `:TYPE` string-read destination and limit |
| `0x14` | Inherited record address | `INHERIT_TYPE`; store at `0x00523b42` |
| `0x18`, `0x1c` | Road/offroad grip values | Stores at `0x0052393f`, `0x00523cb0`, then multiplied by global `0x00597484` |
| `0x20` | Wet grip percentage | Store at `0x00523a1b` |
| `0x24` | Grip depth | Store at `0x0052395a` |
| `0x28`, `0x3c` | Radius and reciprocal radius | Stores at `0x00523900`, `0x00523907` |
| `0x2c`, `0x30` | Patch length and width | Stores at `0x0052397f`, `0x00523a35` |
| `0x34`, `0x38` | Mass and reciprocal mass | Stores at `0x00523c83`, `0x00523c8a` |
| `0x40` | Rolling resistance | Store at `0x00523a4a` |
| `0x44` | Longitudinal combined table address | `0x18c` bytes: 9 rows × 11 floats |
| `0x48` | Lateral combined table address | `0x348` bytes: 10 rows × 21 floats |
| `0x4c` | Vertical load table address | `0x28` bytes: 10 indexed floats |
| `0x50` | Camber thrust table address | `0x28` bytes: 10 indexed floats |
| `0x54` | Sound information address | `0x2d0` bytes; 15 sound types |

The first longitudinal and lateral blocks in `TYREDATA.DAT` have exactly the
dimensions implied by the loops and allocations. Vertical load and camber
branches read ten index/value pairs. The sound table has values starting at
`+0x78`, with 15 rows of ten floats, and `START_RPM` values at `+0x3c`.
The meaning of its first fifteen words remains unknown.

The scalar-copy helper at `0x00524090` copies the eleven dwords `+0x18` to
`+0x40`, every scalar field above, from the parent record to the inheriting
one, and leaves the name, `+0x14` and the table addresses alone; see
[Tyre scalar inheritance](#tyre-scalar-inheritance). The grip scaling global's
runtime value and physical units remain unverified; the table dimensions do not
prove the force equations.

### Tyre table inheritance

[The table accessors](../analysis/selected/tyre_table_accessors.asm) resolve
inheritance for the five table addresses:

| Accessor | Offset | Table |
|---|---|---|
| `0x00523e90` | `0x44` | `LONGITUDINAL_COMBINED_VALUES` |
| `0x00523eb0` | `0x48` | `LATERAL_COMBINED_VALUES` |
| `0x00523e50` | `0x4c` | `VERTICAL_LOAD` |
| `0x00523e70` | `0x50` | `CAMBER_THRUST` |
| `0x00523f10` | `0x54` | `:SOUND_INFO` entries (`0x00523ed0` returns one sound row) |

Each accessor returns the record's own address at that offset when it is
non-zero. Otherwise it loads the inherited record from `+0x14` and jumps back to
the same test, so it follows any number of levels and never checks for a null
parent. For each of the five accessors,
[`field-evidence.json`](../analysis/selected/field-evidence.json) byte-checks
against `fr3.exe` the instruction that reads its offset and the fallback load
from `+0x14`, along with the loader's store of each table address at that offset.
A synthetic test checks that the table above and the parser's
`TYRE_TABLE_ACCESSORS` agree with those sites. The loader writes each table
address only when it parses the matching tag; the first `:SOUND_INFO` of a record allocates its `0x2d0`-byte table, and
later ones reuse it (test at `0x00523a5c`). `INHERIT_TYPE` sets `+0x14` and runs
the scalar copy above, which leaves `+0x44` to `+0x54` untouched.

A record without one of these tags holds zero at that offset. The tyre loader
creates its database at `0x00523842` with no preallocated record slots (the
argument pushed at `0x00523839` is 0). Each `:TYPE` therefore reaches
[the record allocator](../analysis/selected/allocate_database_record.asm),
called at `0x005238c4`, on its heap path at `0x0042ef36`. It allocates the `0x58`-byte payload plus the
`0x20`-byte node header and clears all of it with
[`0x00534690`](../analysis/selected/fill_memory.asm), a fill routine called here
with value 0 and the node size. The [database
constructor](../analysis/selected/create_database.asm) stores that `0x58` size
at `0x0042ed93`.

`resolve_tyre_tables()` in the parser applies the same rule and `tyres.json`
records, as `resolved_tables`, which record's table each tyre ends up reading. A
chain that reaches a record with no table and no `:INHERIT_TYPE` is rejected,
because the game would follow a null `+0x14` there. In the demo all 109 tyre
records resolve all five tables:

| Table | Source records |
|---|---|
| Longitudinal and lateral combined | `DEFAULT_ROAD` 109 |
| Vertical load, camber thrust and sound information | `DEFAULT_ROAD` 73, `DEFAULT_OFFROAD` 23, `DEFAULT_TRACK` 13 |

`tyres.json` also records, as `table_provenance`, how each tyre reaches each of
the five tables. For every record and table it gives the `source` (the same
record as `resolved_tables`), the `path` of records the accessor visits from the
record itself to the source, the `source_line` in `TYREDATA.DAT` where the
source declares the table (the tag's line, or its first `:SOUND_INFO` entry's
line) and the `accessor` and `record_offset` from the table above. For example,
`OFFROAD_R366x297` reads its longitudinal table along
`OFFROAD_R366x297` → `DEFAULT_OFFROAD` → `DEFAULT_ROAD` from line 24, through
`0x00523e90` at `+0x44`. `verify_text_databases()` checks that every path starts
at its record, follows each hop's `:INHERIT_TYPE` past records without the
table, and ends at a record that declares the table on `source_line`. It also
compares every source with one derived separately, in file order, from each
record's own tables and its parent's sources.

### Tyre scalar inheritance

Scalar fields are not read through accessors. The loader stores each scalar
tag in the payload as it parses it, and `INHERIT_TYPE` copies them, so the
result depends on tag order. The model `effective_scalars()` in the parser
applies rests on these byte-checked facts:

- The loader stores each tag at the offsets in the payload table above.
  `TYRE_SCALAR_STORES` in the parser lists, for each tag, its offsets and the
  `field-evidence.json` store sites; `RADIUS` and `MASS` also write their
  reciprocals at `+0x3c` and `+0x38`.
- The two grip numbers are stored, loaded again, multiplied by the float at
  `0x00597484` and stored back (`0x00523937`–`0x00523945` and
  `0x00523ca8`–`0x00523cb6`), so the value a child copies is the scaled one.
- The `INHERIT_TYPE` branch passes the parent in `EDX` and the current record in
  `EAX` (`0x00523b35`, `0x00523b37`) to `call 0x00524090` at `0x00523b3a`, and
  then stores the parent at `+0x14` (`0x00523b42`).
- [The scalar copy](../analysis/selected/copy_tyre_scalar_fields.asm) is eleven
  load/store pairs, `mov ecx, [edx + n]` then `mov [eax + n], ecx`, for each
  dword from `+0x18` to `+0x40`, followed by `pop ecx` and `ret`
  (`0x00524091`–`0x005240d4`).
- The record allocator zero-fills each payload (see above), and `INHERIT_TYPE`
  can only name an earlier record, which is fully parsed by then.

So, in file order, each record starts at zero; each scalar tag stores its
declaration; `INHERIT_TYPE` overwrites all eleven dwords with the parent's
current values. A field ends up holding the record's own declaration when it
follows `INHERIT_TYPE`, and otherwise the parent's effective value at copy
time, recursively. A declaration made before `INHERIT_TYPE` is overwritten.
The model assumes nothing else writes these offsets after the copy. In the
loader's export span the only other stores at these displacements are indexed
writes into the sound table loaded from `+0x54` (`0x00523b10`, `0x00523d81`,
`0x00523da5`); code outside the loader that might write a loaded record later
is not examined.

`tyres.json` records this under `effective_scalars`. For each of the 108
records with `:INHERIT_TYPE` it gives the `INHERIT_TYPE` line and parent and,
for each tag in `TYRE_SCALAR_STORES`, the payload `offsets` and a `status`:

- `declared`: the record's own declaration, after `INHERIT_TYPE`, wins;
- `inherited`: the value comes from an ancestor;
- `not declared (zero-filled)`: no record along the chain declares it, so the
  field stays zero. No value is given.

For `declared` and `inherited` fields it gives the declared text `values`, the
`source` record, its `source_line` in `TYREDATA.DAT` and the `path` of records
from the tyre to the source. `overwritten` lists declarations made before
`INHERIT_TYPE`, and `unmapped` lists scalar tags with no byte-checked store
(for example `LOCATION_TYPE`, whose registry ID `0xa5` reaches the loader's
default branch); neither gets a value. Values are the declarations as written:
no units, physical meaning or grip scale value is applied.

`verify_text_databases()` checks, on the real demo, that every store, the
scale loads and multiplies, the call and every copy pair in
`TYRE_SCALAR_STORES` match a site in `field-evidence.json` (and that the
copied offsets are exactly `+0x18` to `+0x40`). It then derives each
effective field a second way, parent first by recursion over earlier records,
and compares it with the file-order replay; any `INHERIT_TYPE` naming a later or
missing record, or any difference, fails. In the demo every inheriting record
declares its scalars after `INHERIT_TYPE`, none declares an unmapped tag and no
field is zero-filled, because `DEFAULT_ROAD`, `DEFAULT_OFFROAD` and
`DEFAULT_TRACK` declare all nine tags. Of the 972 fields, 366 are declared by
the record itself and 606 come from its direct parent; none in the demo comes
from two levels up:

| Tag | Declared | Inherited |
|---|---|---|
| `ROAD_MAGIC_GRIP_NUMBER`, `RADIUS`, `WIDTH` | 108 each | 0 |
| `OFFROAD_MAGIC_GRIP_NUMBER` | 26 | 82 |
| `TYRE_PATCH_LENGTH` | 6 | 102 |
| `MASS` | 4 | 104 |
| `WET_MAGIC_GRIP_PERCENTAGE`, `TYRE_GRIP_DEPTH`, `ROLLING_RESISTANCE` | 2 each | 106 each |

Engine inheritance is resolved the same way in
[Engine inheritance](#engine-inheritance); the colon-less
`INHERIT_TYPE DEFAULT_TRACK` line in `INDIGO` is applied there on static
instruction evidence only (see
[The ASCII tag reader and INDIGO's line](#the-ascii-tag-reader-and-indigos-line)).

The tyre sites among the [1,446 byte-checked sites](../analysis/selected/field-evidence.json)
and [the loader's disassembly](../analysis/selected/load_tyre_database.asm)
preserve the concrete evidence for these new findings.

### Tyre dossier

`python3 scripts/tyre_dossier.py`, run after `text_database.py`, writes
`artifacts/dossier/tyres.html`. For each tyre it shows the declarations as
written, the source, path, source line, accessor and offset of each of the five
tables above, and a "Why?" trail of the field-evidence sites behind each table:
the sites inside that table's accessor and the loader's byte-checked store
sites, plus allocation-size sites where available. Sites are matched by address,
not claim text. Inheriting records
show, for each mapped scalar tag, its effective declaration, status, source
record and line (linked to that line's row in the source's declarations),
`INHERIT_TYPE` path, payload offsets, and links to its store and copy sites.
Zero-filled fields show the label and no value, and unmapped tags stay labelled
`unmapped` with no value. The page links into the [routine index](#routine-index),
`routines.html`, beside it: a "Loaded by" line links `fr3_load_tyre_database`,
each "Why?" trail links its accessor's section and every site's
`#site-<va>` row, and each scalar section links `0x00524090` to
`fr3_copy_tyre_scalar_fields` and its `INHERIT_TYPE` call at `0x00523b3a`. A "Where each field is stored" table
has one row per tag in `TYRE_SCALAR_STORES`, in payload offset order, each with the id `tyre-store-<TAG>`: its
offsets, its byte-checked store sites, for the two grip numbers the load of the scale global at `0x00597484` and the
multiply, and, per offset, the scalar copy's load and store, each linked to its `#site-<va>` row; the Compare records
page links these rows from its tyre columns. Each label is read from
`analysis/annotated/status.json` by entry VA (`--status` changes the file). The
script exits non-zero instead of writing a page when a
record lacks a table, `resolved_tables` and `table_provenance` disagree, a path
does not follow `INHERIT_TYPE`, a cited accessor or offset has no matching
byte-checked site, `effective_scalars` disagrees with the declarations or a
scalar store, the call or a copy pair has no matching site, or a linked routine is missing from `status.json` (or, for
the loader and scalar copy, labelled differently there). A shared table source does not make two tyres handle the
same: their scalar fields can differ. The page is not committed because it holds
game data; [`build_research.py`](#research-directory) builds it with the other
research pages, for publishing per decision #46.

### Cars page

`python3 scripts/car_page.py`, run after `text_database.py`, writes
`artifacts/dossier/cars.html` beside the engine, gearbox, tyre, brake, body and setup pages; the
research directory includes it. It reads `cars.json` and the engine, gearbox,
tyre, brake, body and setup databases, `CARDATA.DAT` itself, `field-evidence.json`, `tags.json`, the bounded
`.asm` files and `pe-metadata.json`, and shows:

- a summary, one row per car in file order, naming its engine, gearbox, front
  tyre, back tyre, brake, body and setup, each linked to that record's section on
  `engines.html` (`#engine-<name>`), `gearboxes.html` (`#gearbox-<name>`),
  `tyres.html` (`#tyre-<name>`), `brakes.html` (`#brake-<name>`),
  `bodies.html` (`#body-<name>`) or `setups.html` (`#setup-<name>`);
- "How the car loader resolves each reference": per reference tag, a row
  `#car-store-<TAG>` with its registry ID, the compares and jumps that select
  its handler, the name read, the lookup and the car payload offset it stores
  at (`+0x1a8`, `+0x1ac`, `+0x1b4`, `+0x1b8`, `+0x198`, `+0x194`, `+0x19c`), and a row `#car-lookup-<database>`
  per lookup with its database and the bounded disassembly that holds it. The
  `:CAR_TYPE` record sites are listed above them. Every site in
  `field-evidence.json` links to its row on `routines.html`; a site that is not
  there would be shown unlinked and labelled not byte-checked. Under the table,
  the instructions `CAR_BRAKE_TYPE`'s, `CAR_BODY_TYPE`'s and `CAR_SETUP_TYPE`'s handlers run to test their lookup's
  result are linked the same way, without claiming what the calls it makes when
  the lookup returns 0 do. None of the car
  loader or lookups is an annotated routine, so `load_car_database.asm` is linked
  under `evidence/` and to its section on the routines page;
- one section per car, `#car-<name>`, so a car never shares an id with an
  engine or body record of the same name (`MODEL_T` is both a car and an
  engine). It lists the seven references, each with its declaration line, the
  record it resolves to and the basis `cars.json` gives it: *resolved by the
  loader's lookup (byte-checked)* or *declared by name*. Then come all the
  car's declarations as written in `CARDATA.DAT`, each row with the id
  `#car-<name>-line-<n>`, the repeated `CAR_PERFORMANCE` and `VALID_LIVERY`
  lines in file order.

Values are shown exactly as written (`0.20` stays `0.20`); each written token
must parse to the value in `cars.json`. No units, menu meaning or physics are
claimed for `CAR_PERFORMANCE`, `CAR_APPROXIMATE_TOP_SPEED`, `CAR_MODEL_YEAR` or
any other value. Tags that name records no page shows, such as
`CAR_CONTROL_TYPE`, are shown as declared names, unlinked. The page shows
`CAR_PAGED_REFERENCES`, the engine, gearbox, tyre, brake, body and setup references; the entrance page's "Which cars share an engine,
gearbox or tyre record?" answer still compares only the first three.

The script refuses to write the page when `CARDATA.DAT` does not match
`cars.json`'s SHA-256 or a written token, when `references` differ from what
`resolve_car_references()` gives against the six target databases
(`setups.json` too, checked as the [Setups page](#setup-dossier) checks it) with the bases `car_reference_bases()` derives from the given evidence (so a dangling or
ambiguous name is refused, and so is a reference called byte-checked whose sites
are not), and when two ids on the page coincide. For the demo's `CARDATA.DAT`,
by the demo file manifest, it also requires 55 cars with six `CAR_PERFORMANCE`
lines each and the distinct referenced records in `CAR_REFERENCE_TARGETS`: 52
engines, 14 gearboxes, 53 front and 53 back tyres, 12 brakes, 55 bodies and 55 setups. In the research
directory, `build_research.py` parses `CARDATA.DAT` with the bases derived from the
analysis directory it is given. It writes its working `setups.json` bare
(`write_databases(..., bare=("setups",))`): this page and the Setups page read
only the setup records, so the setup replays (`setup_aerofoil_angles()` and the rest), which
`text_database.py` still writes, cannot stop a research build. `verify_research()` checks that every
record, site and `asm-load_car_database` fragment the page links exists.

### Engine and gearbox dossier

`python3 scripts/record_dossier.py`, run after `text_database.py`, writes
`artifacts/dossier/engines.html` and `artifacts/dossier/gearboxes.html` beside
the tyre page, with a link bar between the dossier pages. Each page lists the records in
file order, with each engine's `:INHERIT_TYPE` parent and torque array shape,
and then shows every record's declarations exactly as written, in line order.
Multi-row fields such as `TORQUE_ARRAY` appear as row tables with their
dimensions. `:INHERIT_TYPE` links to the parent.

Each of the 52 inheriting engines also gets an effective-fields table from
`engines.json`'s `effective_fields` (see [Engine inheritance](#engine-inheritance)):
for each mapped tag, its status, declared values (a torque array's shape), source
record and line linked to that line's declaration row, path, and byte-checked
store sites on `routines.html`. The section links the copy routine and its
`INHERIT_TYPE` call site, and the torque zero fill. A torque row names the
`MAX_RPM` declaration its row count was read from, with the `+0x30` read site.
`+0x2c` and `+0xa4` get rows of their own, labelled derived (`+0x2c` also
conditional, linking its three condition jumps), listing their possible origins
and no value. A shared parent does not make two engines behave identically, and
units and physics are not claimed.

The colon-less `INHERIT_TYPE DEFAULT_TRACK` line in `INDIGO` is shown verbatim
as an untagged line, with a note that it is applied as `:INHERIT_TYPE
DEFAULT_TRACK` on *static instruction evidence*, linked to
`questions.html#indigo`; the same label appears in the scope, in the summary's
parent column and at the top of `INDIGO`'s effective-fields table, which lists
all 20 fields with provenance. `INDIGO`'s section also names the 16 tags that
would be zero-filled had the line been ignored. Any other root's colon-less
line is shown verbatim, labelled unresolved, with both readings for the tags
that depend on it. The engine page has a "Where each field is stored" table with
one row per tag in `ENGINE_FIELD_STORES`, in payload offset order, each with
the id `engine-store-<TAG>`: the offsets the tag's handler writes, their width
and `Fr3EngineRecord` field, the `cmp eax, <id>` dispatch site and the store
sites, linked to `routines.html`. `TORQUE_ARRAY`'s row gives the 18-slot block
at `+0x3c`, its zero fill and the row count read from `+0x30` when the tag is
parsed; the derived `+0x2c` (conditional, linking its jumps) and `+0xa4` are
listed as derived with no value, and `LOCATION_TYPE` and `ASPIRATION_TYPE` name
their enum word tables. The table also links the `INHERIT_TYPE` copy call and
the parent store at `+0x18`. The gearbox page has a "Where each field is stored" table with
one row per gearbox tag: its payload offset, width and `Fr3GearboxRecord` field,
how it is read (float, enum word table, or float stored as an integer's low
byte), and its compare (with the selecting `jg`) and store sites linked to
`routines.html` (see
[New finding: gearbox stores and copy](#new-finding-gearbox-stores-and-copy)).
It names the copy call too. Gearbox `:INHERIT_TYPE` (none in the demo) stays labelled
unresolved. A "Loaded by" line near the top links the database's load and copy
routines (`fr3_load_engine_database` `0x005227f0` and `fr3_copy_engine_record`
`0x00522c80`, or `fr3_load_gearbox_database` `0x00523220` and
`fr3_copy_gearbox_record` `0x00523470`) to their sections on `routines.html`.
The script exits non-zero without writing either page when an input is missing
or malformed: records that are not a list or lack `type`, `line` or `fields`,
duplicate record names, an `:INHERIT_TYPE` that does not name an earlier record
of the same file, `effective_fields` or `untagged_inherit_consequences` that
differ from what `text_database.py` derives from the records, a linked site
missing from `field-evidence.json` (`--evidence`), PE metadata without `sha256`,
or a load or copy routine that is missing from
`status.json` or labelled differently there. The pages are not committed because they hold game
data; [`build_research.py`](#research-directory) builds them with the other
research pages, for publishing per decision #46.

### Brake dossier

`python3 scripts/brake_dossier.py`, run after `text_database.py`, writes
`artifacts/dossier/brakes.html` from `brakes.json`. It lists the brakes in file
order and shows each one's declarations exactly as written, in line order, each
row with the id `#brake-<name>-line-<n>`.

A "Where each field is stored" table has one row per tag in
`BRAKE_FIELD_STORES`, in payload offset order, with the id
`#brake-store-<TAG>`: `BRAKE_SPEED` at `+0x14`, `BRAKE_RADIUS` at `+0x1c` and
`+0x20`, `BRAKE_MAX_FORCE` at `+0x28` and `+0x2c`, `ADDITIONAL_BRAKING` at
`+0x30`. Each row gives the width and `Fr3BrakeRecord` field (analyst labels
for a tag's first or second value), the `cmp eax, <id>` that selects the
handler (with the `jg` after a range compare), and for each offset the float
reader call and the `fstp` that stores it, each linked to
`routines.html#site-<va>`. The paragraph above it links the `INHERIT_TYPE`
path in `BRAKE_COPY` (compare, parent name read, brake lookup call, copy call),
which is byte-checked, and says from the data how many brakes declare
`:INHERIT_TYPE`: none in the demo. A brake that did would be labelled
unresolved, as a gearbox is, with only its own declarations shown.

A "Loaded by" line links the brake loader (`0x00520820`), record copy
(`0x005209d0`) and lookup (`0x00520a20`). They are exported `.asm` files but not
annotated routines in `status.json`, so the page links their file sections on
the routines page (`#asm-load_brake_database`, `#asm-copy_brake_record`,
`#asm-find_brake_record`), and refuses to write the page when one of those
files is missing from `analysis/selected/` (`--selected`) or does not start at
that entry VA. In the research directory each brake section also gets a "Used
by cars" block, `#brake-<name>-used-by`, from `text_database.car_usage()`: the
cars whose `CAR_BRAKE_TYPE` names it, linked to `cars.html#car-<name>` and
`cars.html#car-store-CAR_BRAKE_TYPE` with the reference's basis. On the demo the
12 brakes' blocks list 55 cars between them.

The script also refuses duplicate brake names, an `:INHERIT_TYPE` that does not
name an earlier brake, malformed records, a linked site missing from
`field-evidence.json` and PE metadata without `sha256`. No units, physics or
menu meaning are claimed for any brake value. The page is not committed because
it holds game data; [`build_research.py`](#research-directory) builds it with
the other research pages.

### Body dossier

`python3 scripts/body_dossier.py`, run after `text_database.py`, writes
`artifacts/dossier/bodies.html` from `bodies.json`. It publishes evidence that
already exists and makes no new claim: it recomputes `effective_fields`
(`effective_body_fields()`) and `lists` (`resolve_body_lists()`) from the
records and refuses any difference, and with `--game` (the default, and as
`build_research.py` runs it) it checks `BODYDATA.DAT` against the SHA-256 and
parses it again, so the page shows each declaration's tokens exactly as written
(`20.00`, `0.42,`).

- A "Loaded by" line links the body loader (`0x0051f8d0`), record copy
  (`0x00520090`), lookup (`0x005202b0`) and `derive_body_dimensions`
  (`0x005206f0`). None is an annotated routine, so, as on the brake page, the
  page links their file sections on the routines page (`#asm-load_body_database`
  and the like) and refuses to write the page when one of those files is
  missing or does not start at that entry VA.
- "Where each field is stored" has one row per `BODY_FIELD_STORES` tag in
  payload offset order, `#body-store-<TAG>`: offsets, width, `Fr3BodyRecord`
  field (analyst labels), the dispatch compare (and the `jg` after a range
  compare), the record load, each read (with `DIMENSIONS`'s spill and reload and
  `OBJECT_3D_SHAPE`'s string read and copy) and each store. `DIMENSIONS`'s row
  also gives its all-zero test and its call of `derive_body_dimensions`
  (`0x0051ff54`).
- "Where each list is stored" has one row each, `#body-list-<TAG>`, for
  `MASS`, `COLLISION_SPHERE` and `AEROFOIL`: the compare and selecting jump, the
  handler's first instruction, the element's size and struct, the record offset
  of the list head, every record offset the handler writes, and whether it links
  at the head (`MASS`, `AEROFOIL`) or appends at the tail (`COLLISION_SPHERE`).
  Element-by-element tables are left to a later page.
- An "Inheritance" paragraph links the `BODY_COPY` path (compare, parent name
  read, lookup call, copy call, parent store at `+0x18`) and states, from
  `body_copy_kinds()`, which fields the copy always overwrites, that it copies
  `OBJECT_3D_SHAPE` only when the body's own name is empty, and that it never
  writes `GENERIC_BODY_FLAG`, and from the data that 50 of the 72 demo bodies
  declare `:INHERIT_TYPE`.
- A summary and one section per body, `#body-<name>`, with its declarations in
  line order, each row `#body-<name>-line-<n>`; each run of `MASS` or
  `COLLISION_SPHERE` lines sits in a closed `<details>` block (the demo has 1,330
  and 336 of them). A `DIMENSIONS` declared as `0 0 0` (15 demo bodies, none of
  them inheriting) also shows the values `derive_body_dimensions` stores, labelled
  "recomputed by `derive_body_dimensions`", with the `COLLISION_SPHERE` lines
  they come from. A "Lists" table gives the body's own `MASS`,
  `COLLISION_SPHERE` and `AEROFOIL` counts and the blocks its `AEROFOIL` list is
  copied from, and each inheriting body gets an "Effective fields" table,
  `#body-<name>-effective`: each field's value as written on the line it comes
  from, the body's own line or `#body-<source>-line-<n>` along its
  `INHERIT_TYPE` path, or the zero fill, with the declarations the copy
  overwrote (`POWERSTROKE`'s `DIMENSIONS`) or kept.

In the research directory each body section also gets a "Used by cars" block,
`#body-<name>-used-by`, linked to `cars.html#car-<name>` and
`cars.html#car-store-CAR_BODY_TYPE` with the reference's basis; on the demo the
55 cars name 55 different bodies. No units, physics or menu meaning are claimed
for any body value. The page is not committed because it holds game data;
[`build_research.py`](#research-directory) builds it with the other research
pages.

### Setup dossier

`python3 scripts/setup_dossier.py`, run after `text_database.py`, writes
`artifacts/dossier/setups.html` from `setups.json`. It lists the 55 demo setups
in file order and shows each one's declarations exactly as written, commas
included, in line order: every tag line, each `GEARING_ARRAY` row on its own
line and `F100_1965`'s untagged `/ F150 1998` line, kept verbatim and labelled
not applied. Each row has the id `#setup-<name>-line-<n>` (1,412 rows on the
demo). The tokens shown are the `written` tokens `setups.json` keeps; each must
parse to the value `setups.json` holds, and with `--game` (the default, and as
`build_research.py` runs it) `CARSETUP.DAT` must match the SHA-256 and every
declared line's tokens.

A "Where each field is stored" section has two tables, each row with the id
`#setup-store-<TAG>`. The first has one row per tag in `SETUP_FIELD_STORES`, in
payload offset order (`RELAXATION_LENGTH` at `+0x18` to `WHEEL_TOE_IN` at
`+0x10c` and `+0x110`): its offsets, width and `Fr3SetupRecord` field (analyst
labels), its dispatch (the `cmp eax, <id>`, the `jg` after a range compare, or,
for the three tags no compare names, the two neighbouring compares and jumps it
is selected between), and per offset the float reader call and the `fstp`,
each linked to `routines.html#site-<va>`. The second has one row per
`SETUP_MAPPED_HANDLERS` tag (`GEARING_ARRAY`, `AEROFOIL_ANGLES`,
`SUSPENSION_NATURAL_LENGTH`, `MASS`, by lowest record offset): its dispatch,
the first and last instruction of its handler, its reader calls and every
record offset it writes, with width, field and store site. What those handlers
compute is not shown here. The paragraph above them links the `INHERIT_TYPE`
path in `SETUP_COPY` (compare, parent name read, setup lookup call, copy call,
and the copy's body lookup call), which is byte-checked, and says from the data
how many setups declare `:INHERIT_TYPE`: three in the demo (`MACH1_SIXTY`,
`MUSTANG_68B`, `THUNDERBIRD_MOVIE`). Each is labelled unresolved, as a brake
would be, with only its own declarations shown.

A "Loaded by" line links the setup loader (`0x00524130`), record copy
(`0x00524700`) and lookup (`0x00524ae0`) to their file sections on the routines
page (`#asm-load_setup_database`, `#asm-copy_setup_record`,
`#asm-find_setup_record`), and the page is refused when one of those files is
missing from `analysis/selected/` or does not start at that entry VA. In the
research directory each setup section also gets a "Used by cars" block,
`#setup-<name>-used-by`, linked to `cars.html#car-<name>` and
`cars.html#car-store-CAR_SETUP_TYPE` with the reference's basis; on the demo
the 55 cars name 55 different setups, and each car's `CAR_SETUP_TYPE` on
`cars.html` links back to `#setup-<name>`.

The script also refuses duplicate setup names, an `:INHERIT_TYPE` that does not
name an earlier setup, malformed records, a linked site missing from
`field-evidence.json`, usage naming a setup the database lacks, two ids on the
page that coincide and PE metadata without `sha256`. No units, physics, gear,
angle or menu meaning are claimed for any setup value. The page is not
committed because it holds game data; [`build_research.py`](#research-directory)
builds it with the other research pages.

### Compare records

`python3 scripts/record_compare.py`, run after `text_database.py`, writes
`artifacts/dossier/compare.html` beside the engine and gearbox pages, the
"Compare records" research page. Its first section compares the 14 demo
gearboxes, its second the 56 demo engines, its third the 109 demo tyres, its
fourth the 12 demo brakes, its fifth the 72 demo bodies and its sixth the 55
demo setups. A
jump link at the top leads to each section. The gearbox matrix has one row per
gearbox, in `GEARDATA.DAT` order, and one column per tag in
`GEARBOX_FIELD_STORES`, in payload offset order (`+0x14` to `+0x31`), so any
two rows compare two records field by field without client-side code. Each
cell shows the declared value exactly as written, read from `GEARDATA.DAT`
itself (`--game`), whose SHA-256 must match `gearboxes.json` and whose tokens
must parse to the values `gearboxes.json` holds: the parsed JSON keeps `0.20`
only as the number `0.2`, and the demo writes `CLUTCH_SPEED` both ways. Each
cell links to its declaration row on `gearboxes.html`
(`gearbox-<name>-line-<n>`), and each column header, which gives the tag's
offset, width and how it is read (float, enum word, or float stored as an
integer's low byte), links to the tag's row in that page's "Where each field
is stored" table (`gearbox-store-<TAG>`), which links the byte-checked compare
and store sites on `routines.html`.

The "What differs" table has one row per tag: how many distinct values the
gearboxes declare and which gearboxes declare each. Tags read as a float,
`ANTI_WHEELSPIN` and `ANTI_WHEELSKID` included, are grouped by the parsed
number, showing each written form (`0.2` and `0.20`, or `1` and `1.0`, are one
value); enum tags are grouped by the exact word. A tag with one value is
labelled "same in all 14"; in the demo that is `TRANSMISSION_TYPE` (`MANUAL`).
The page claims no units, enum meanings or physics, and does not compute the
integer whose low byte the loader stores for `ANTI_WHEELSPIN` and
`ANTI_WHEELSKID`. Declared values equal stored values only because no demo
gearbox inherits, so the script exits non-zero without writing the page when a
gearbox lacks one of the nine mapped tags, declares a tag that is not mapped,
declares `:INHERIT_TYPE` (gearbox inheritance is not resolved), has an
untagged line, or declares a mapped tag with rows or more than one value, when
a float tag's value is not a number, and when `GEARDATA.DAT` does not match
`gearboxes.json`.

The engine section shows each engine's effective values: what the loader ends
up storing once each `:INHERIT_TYPE` has copied the parent's fields, as
`engines.json` `effective_fields` resolve them (see
[Engine inheritance](#engine-inheritance)); a root's values are its own
declarations. Its matrix has one row per engine, in `ENGDATA.DAT` order, and
one column per tag in `ENGINE_FIELD_STORES`, in payload offset order, 56 × 20
in the demo. Each column header links to the tag's `engine-store-<TAG>` row on
`engines.html`. Each cell shows the effective value as written on the line that
declares it, read from `ENGDATA.DAT` (whose SHA-256 must match `engines.json`),
linked to that declaration's row (`engine-<source>-line-<n>`) and marked
declared or inherited from its source record, with the `INHERIT_TYPE` path when
it is longer than one step. `TORQUE_ARRAY` cells list no values: they give the
source record and line, the row count and the `MAX_RPM` declaration the table
was parsed with, and link the engine's effective `engine-<name>-torque-array`
row (a root has none, so its cell links only the declaration).

`INDIGO`'s colon-less `INHERIT_TYPE DEFAULT_TRACK` line is applied, as
`engines.json` applies it, on static instruction evidence: `INDIGO`'s row is
marked as inheriting `DEFAULT_TRACK` through that line, and each cell whose
`INHERIT_TYPE` path crosses it says so, with the basis label linked to
`questions.html#indigo`; no `INDIGO` cell is unresolved. Any other root's
colon-less line is not applied: each tag that root does not declare, and any tag
another engine gets through such a field, is shown as `unresolved` with no
value, never `0`; a field a root declares before such a line would be
unresolved too, because applying the line would overwrite it. The engine "What
differs" table has one row per tag: the distinct effective values and the
engines that hold each (numbers grouped by the parsed number, enum words by the
exact word, torque tables by source record and line), the unresolved cells
counted apart, and how the 52 inheriting engines get the field. When `ENGDATA.DAT` is the demo's, by the SHA-256 in
`analysis/demo-file-manifest.json`, those declared and inherited counts must
equal `ENGINE_FIELD_COUNTS`. The engine section claims no units, enum meanings
or physics, computes no derived `+0x2c` or `+0xa4` value and does not apply
`TORQUE_MODIFIER` to the table. The script also exits non-zero without writing
the page when an engine declares a tag with no byte-checked store, declares
`:INHERIT_TYPE` but has no `effective_fields` entry or has a declaration before
it that the copy overwrites, has an untagged line other than a root's
colon-less `INHERIT_TYPE` line, or declares a mapped tag that is not one inline
value (a `TORQUE_ARRAY` that is not a block of rows) or whose written token
does not parse to the value `engines.json` holds, when `effective_fields` or
`untagged_inherit_consequences` differ from what `text_database.py` derives,
and when `ENGDATA.DAT` does not match `engines.json`.

The tyre section shows each tyre's effective scalar values, what the loader
ends up storing once each `:INHERIT_TYPE` has copied the parent's scalar fields
(`+0x18` to `+0x40`), as `tyres.json` `effective_scalars` resolve them (see
[Tyre scalar inheritance](#tyre-scalar-inheritance)); the root's values are its own
declarations. Its matrix has one row per tyre, in `TYREDATA.DAT` order, one
column per tag in `TYRE_SCALAR_STORES`, in payload offset order, and then one
per resolved table (the four `TYRE_TABLES` and `sound_info`), 109 × 14 in the
demo. Each scalar cell shows the effective value as written on the line that
declares it, read from `TYREDATA.DAT` (whose SHA-256 must match `tyres.json`),
linked to that declaration's row on `tyres.html` (`tyre-<source>-line-<n>`) and
marked declared or inherited from its source record, with the `INHERIT_TYPE`
path when it is longer than one step; a zero-filled cell shows
`not declared (zero-filled)` and no value. Each table cell names the record the
table is read from, as `table_provenance` gives it, and links the tyre's row for
that table on `tyres.html`, which holds its "Why?" trail; no table values are
shown. Each scalar column header shows the tag's offsets and links its
`tyre-store-<TAG>` row; each table column header shows the record offset its
accessor tests and links the accessor's section on `routines.html`. Unmapped
declarations, and declarations the scalar copy overwrites (none in the demo),
get no column and are listed under the matrix. The tyre "What differs" table
gives, per scalar tag, the distinct effective values grouped by the parsed
number (`1` and `1.0` are one value, both forms shown) and the tyres that hold
each, zero-filled cells apart, and how the 108 inheriting tyres get the field;
per table, the source records and the tyres that read each. When
`TYREDATA.DAT` is the demo's by `analysis/demo-file-manifest.json`, the
inheriting tyres' counts must equal `TYRE_SCALAR_COUNTS` and the table source
counts `TYRE_TABLE_SOURCES` (109 `DEFAULT_ROAD` for both combined tables;
73/23/13 `DEFAULT_ROAD`/`DEFAULT_OFFROAD`/`DEFAULT_TRACK` for vertical load,
camber thrust and sound); for any other file the counts are shown but not
checked, and the page says so. Values are declarations as written, not physical
quantities: no units, compound meanings or physics, and the two grip numbers'
scale by the global float at `0x00597484` is not applied. The script also exits
non-zero without writing the page when `TYREDATA.DAT` does not match
`tyres.json`; when an inheriting tyre declares a tag with no byte-checked store
that its `effective_scalars` entry does not list as `unmapped` (`tyres.json`
lists none for the root, whose unmapped declarations are listed all the same);
when `resolved_tables`, `table_provenance` or `effective_scalars` differ from
what `text_database.py` derives; when a mapped declaration is not one inline
number or its written token does not parse to the value `tyres.json` holds; and
when the demo counts differ.

The brake section is built like the gearbox section, because no demo brake
inherits. Its matrix has one row per brake, in `BRAKDATA.DAT` order, and one
column per payload offset in `BRAKE_FIELD_STORES`, in offset order: `+0x14`
`BRAKE_SPEED`, `+0x1c` and `+0x20` `BRAKE_RADIUS`, `+0x28` and `+0x2c`
`BRAKE_MAX_FORCE`, and `+0x30` `ADDITIONAL_BRAKING`, 12 × 6 in the demo.
`BRAKE_RADIUS` and `BRAKE_MAX_FORCE` each read two floats and store them at two
offsets (see [the brake stores](#new-finding-brake-stores)), so each gets a
column per value, labelled 1st or 2nd of 2; one column per tag would hide which
value is which. Each column
header gives the tag, the value's position, its offset and width, and links the
tag's `brake-store-<TAG>` row on `brakes.html`, which links the byte-checked
compare, float reader call and store sites. Each cell shows the value exactly
as written, read from `BRAKDATA.DAT` (whose SHA-256 must match `brakes.json`),
so `0000.0` stays `0000.0`, and links its declaration row
(`brake-<name>-line-<n>`). The brake "What differs" table gives, per stored
value, the distinct values grouped by the parsed number, each written form
shown, and the brakes that declare each. In the demo `BRAKE_SPEED` is the same
in all 12 (`5.0`); each `BRAKE_RADIUS` value has 4 (`0.22` ×3, `0.24` ×7,
`0.25` ×1, `0.3000` ×1); `BRAKE_MAX_FORCE` has 5 distinct 1st values and 7
distinct 2nd values; and `ADDITIONAL_BRAKING` has 7, one of them `0000.0`. No
units, physics, brake balance or front/rear reading of a tag's two values is
claimed. The script exits non-zero without writing the page when
`BRAKDATA.DAT` does not match `brakes.json`, and when a brake declares
`:INHERIT_TYPE` (brake inheritance is not resolved on this page, so declared
values need not be the stored ones), has an untagged line, lacks a mapped tag
or declares an unmapped one, declares a mapped tag with rows or with a value
count other than its number of stored offsets, declares a value that is not a
number, or has a written token that does not parse to the value `brakes.json`
holds.

The body section is built like the engine and tyre sections, because 50 of the
72 demo bodies declare `:INHERIT_TYPE`: it shows each body's effective values,
what the loader ends up storing once each `:INHERIT_TYPE` has copied the
parent's fields, as `bodies.json` `effective_fields` resolve them (a root's are
its own declarations); like the body page, it recomputes `effective_fields` and
`lists` with `text_database.py` and refuses any difference. Its matrix has one
row per body, in `BODYDATA.DAT` order (`compare-body-<name>`), each inheriting
row naming its parent and linking its `body-<name>-effective` table on
`bodies.html`, and one column per payload offset in `BODY_FIELD_STORES` that a
tag reads a value into, in offset order: `+0x00` `GENERIC_BODY_FLAG`, `+0x1c`
`OPEN_TOP`, `+0x30` and `+0x34` `BUMPER_HEIGHT`, `+0x3c` `MODEL_CD_FACTOR`,
`+0x40` `MODEL_DOWNFORCE_FACTOR`, `+0x4c`, `+0x50` and `+0x54` `DIMENSIONS`,
and `+0x5c` `OBJECT_3D_SHAPE`, ten in all; the constant `+0x58` store gets
none. Each header gives the tag, the value's position, its offset and width,
and links its `body-store-<TAG>` row. Each cell shows the effective value as
written on its source line, read from `BODYDATA.DAT` (whose SHA-256 must match
`bodies.json`), linked to that declaration's row (`body-<source>-line-<n>`) and
marked declared or inherited from its source record, with the `INHERIT_TYPE`
path when it is longer than one step; `BUMPER_HEIGHT`'s comma after its first
value is a separator and is not shown. A zero-filled cell shows
`not declared (zero-filled)` and no value; `GENERIC_BODY_FLAG` is zero-filled in
all 50 inheriting bodies, because the copy never writes it. A `DIMENSIONS`
declared as `0 0 0` (15 demo roots) shows the value `derive_body_dimensions`
stores in its place, with its float32 bits, labelled "recomputed by
`derive_body_dimensions`", beside the declaration as written. Three columns then
count the `MASS`, `COLLISION_SPHERE` and `AEROFOIL` elements as the loader
leaves each list (`lists`), each linked to the body's
`body-<name>-list-<TAG>` element table; the element values, the `+0x44` `MASS`
total and the derived aerofoil words stay on the body page. Under the matrix
are the declarations the copy overwrote (in the demo, `POWERSTROKE`'s
`DIMENSIONS` on line 2120) and any "Possibly overwriting" warnings (none in the
demo). The body "What differs" table gives, per stored value, the distinct
effective values grouped by the parsed number (`OBJECT_3D_SHAPE` by the exact
name), each written form shown, and the bodies that hold each; recomputed
`DIMENSIONS` values are grouped by their float32 bits and listed apart, as are
zero-filled cells, and lists of more than ten bodies are collapsed. In the demo
`GENERIC_BODY_FLAG` is zero-filled in 56 bodies, `OPEN_TOP`, both
`BUMPER_HEIGHT` values, `MODEL_CD_FACTOR` and `MODEL_DOWNFORCE_FACTOR` in 16,
`OBJECT_3D_SHAPE` in 17 and `DIMENSIONS` in none, 15 of whose cells per value
are recomputed. The table also counts how the 50 inheriting bodies get each
field; when `BODYDATA.DAT` is the demo's by `analysis/demo-file-manifest.json`,
those counts must equal `BODY_FIELD_COUNTS`. No units, physics, aerodynamic or
mass meaning is claimed. The script exits non-zero without writing the page
when `BODYDATA.DAT` does not match `bodies.json`; when `effective_fields` or
`lists` differ from what `text_database.py` derives; when an inheriting body has
no `effective_fields` entry or its entry lists `unresolved` tags; when a body
declares a tag that is neither in `BODY_FIELD_STORES`, a list tag nor
`INHERIT_TYPE`, or has an untagged line; when a mapped tag is declared with rows
or with a value count other than the number of values `BODY_FIELD_STORES` reads
for it, or a number tag with a value that is not a number, or a written token
does not parse to the value `bodies.json` holds; and when the demo counts
differ.

The setup section is built like the body section, because three of the 55 demo
setups (`MACH1_SIXTY`, `MUSTANG_68B` and `THUNDERBIRD_MOVIE`) declare
`:INHERIT_TYPE`, and the copy it calls at `0x00524700` is byte-checked
(`SETUP_COPY`, `setup_copy_problems()`). It reads only `setups.json`'s records,
so it accepts the bare `setups.json` that `build_research.py` writes, and
resolves each setup's effective values for the 16 tags the loader stores
directly (`SETUP_FIELD_STORES`) as `text_database.effective_setup_fields()`
does, checked against the parent-first derivation (a root's are its own
declarations); it calls `effective_scalars()`, where that starts, without
replaying the mapped handlers' writes, which the page does not show. The
records must be what `parse_setups()` makes of `CARSETUP.DAT`, so none can be
missing from `setups.json`. The matrix has one row per setup in `CARSETUP.DAT` order
(`compare-setup-<name>`, linked to `setups.html#setup-<name>`) and one column per
payload offset in `SETUP_FIELD_STORES` (`+0x18` to `+0x110`, 30 in all: a tag
that reads two values gets a column for each), each header linked to
`setups.html#setup-store-<TAG>`. Each cell shows the effective value as written
on its source line, the comma between a tag's values dropped, linked to that
line's row (`setup-<source>-line-<n>`) and marked declared or inherited from its
source, with the `INHERIT_TYPE` path when it is longer than one step; a value no
declaration reaches is zero-filled and has no value. The four mapped-handler tags
(`GEARING_ARRAY`, `AEROFOIL_ANGLES`, `SUSPENSION_NATURAL_LENGTH` and `MASS`) get
no column; one sentence links their rows on `setups.html`. "What differs" groups
each stored value's effective values by the parsed number, each written form
shown, and counts how the setups get it (declared, inherited or zero-filled). In
the demo every setup declares or inherits every stored value, 26 of the 30 hold
more than one value, and both `CAR_GROUND_CLEARANCE` and both `WHEEL_TOE_IN`
values are the same in all 55 (written `0.0` and `0.00`). No units, physics,
gear, angle or front/rear meaning is claimed. The script exits non-zero without
writing the page when `CARSETUP.DAT` does not match `setups.json` (its SHA-256,
a declared line's tokens or the records it parses to), when a written token does not parse to its value,
when an `:INHERIT_TYPE` names a setup that is not earlier, when a declaration
is `unresolved` as `effective_setup_fields()` lists it, and when two ids
on the page coincide.

The page is not committed because it holds game data;
[`build_research.py`](#research-directory) builds it with the other research
pages.

### PCG catalogue

`python3 scripts/pcg_catalogue.py` writes `artifacts/dossier/pcg.html` beside
the other dossier pages, which link to it. It needs no demo, network or Ghidra:
it reads only the committed [PCG index](../analysis/pcg-index.json),
[decoded manifest](../analysis/unpacked-manifest.json), PE metadata and
[verification results](../analysis/verification.json). The page covers the PCG
directory structure only; no pixel data is decoded or shown. It lists the 62
collections with their payload base, raw header words and compressed and decoded
SHA-256, then each of the 654 graphics with its name and name bytes, file offset,
width and height, declared payload, span and extra bytes. Every graphic carries
one decoding status from a fixed set in the script; today all are
`not decoded: pixel encoding not established`. Of the 32 graphic header words,
only `+8` (width), `+12` (height) and `+0x28` (declared payload) are labelled;
the rest are shown raw as "meaning not established". The 1,024 extra bytes of
`_loadbar` and `_loadbr2` are labelled unresolved. The script exits non-zero
without writing the page when an input is missing or malformed, collection paths
repeat, a count disagrees with its entries, entry indexes are not `0..count-1`
in order, a width, height or declared payload disagrees with its header word,
the extra bytes disagree with the span, the payload base disagrees with the
formula above, a collection has no manifest entry, the totals disagree with
`verification.json`, or the PE metadata has no `sha256`.

### Routine index

`python3 scripts/routine_index.py` writes `artifacts/dossier/routines.html`
beside the other dossier pages. Like the PCG catalogue it needs no demo, network
or Ghidra: it reads only the committed
[annotated status](../analysis/annotated/status.json),
[pseudocode](../analysis/annotated/selected.c), the bounded `.asm` files and
[field evidence](../analysis/selected/field-evidence.json) under
`analysis/selected/`, and the PE metadata. A summary table lists the 25 routines
in `status.json` order with entry VA, analyst label, signature, return and
parameter storage and whether they decompiled, with the error text where one
did not. Each routine then gets a section anchored by its label (for example
`#fr3_load_tyre_database`) with its `selected.c` block, escaped, in a collapsed
`<pre>`; links to the disassembly files whose export span (start included, end
excluded) holds its entry VA; and the byte-checked sites placed under it. The
six tyre accessors share `tyre_table_accessors.asm`, so a site in a file that
holds several routine entries is listed under the routine with the nearest entry
VA at or below it. That is a placement rule of the page, not an established
routine boundary. Of the nine reader routines, `fr3_read_integer`,
`fr3_read_float`, `fr3_read_enum`, `fr3_ascii_read_float` and `fr3_next_tag` lie
in `read_integer_value.asm`, `read_float_value.asm`, `read_enum_value.asm`,
`read_ascii_float.asm` and `next_tag.asm`; the other four lie in no committed
span. The files that hold no routine entry (such as
`allocate_database_record`, `create_database`, `fill_memory` and the ASCII tag
reader's `read_ascii_tag`, the car loader, tyre lookup and record link, the brake loader, copy and lookup, the body loader, copy, lookup, `DIMENSIONS` helper and the string copy, the ASCII enum reader and the jump to the name compare, the allocator and three vector helpers `AEROFOIL` calls, and the setup loader, copy and lookup) get their own sections. The
engine and gearbox lookups at `0x00522d70` and `0x005234b0` lie inside the copy exports, so their sites are
listed under `fr3_copy_engine_record` and `fr3_copy_gearbox_record`. Any site in no span, or
before every routine entry in its file, is listed apart: today the 44 data
sites (`"kind": "data"`: the character table bytes, strings, the registry entry,
a jump table, the `MASS` and `AEROFOIL` word tables and the `AEROFOIL` float
constant). Each of the 2,076 sites is shown exactly once. The page says that every label is
analyst-assigned, not an original symbol, and that the pseudocode is Ghidra
output with unresolved callees and inferred types. The script exits non-zero
without writing the page when an input is missing or malformed, the routines or
labels in `selected.c` disagree with the decompiled routines in `status.json`,
an `.asm` file lacks its `; Analyst label: <name>; export span
0x<start>..0x<end>` header or the span is empty or reversed, a site's VA repeats,
a site would be shown zero times or more than once, or the PE metadata has no
`sha256`.

### Open questions

`python3 scripts/open_questions.py`, run after `text_database.py`, writes
`artifacts/dossier/questions.html` beside the other dossier pages. It gives
three findings no run has settled their own anchored section,
each in four parts. **Observed** shows values read at build time from the parsed
`engines.json` and `tyres.json` and the committed `analysis/` files, never typed
into the script. **Why it matters** links the places on the other pages that
stay unresolved because of it. **Possible readings** lists only the
alternatives the observations leave open, each labelled *untested*, unranked.
**What would decide it** names the committed routine or the run that
would settle it. `#indigo` adds a fifth part, **Instruction evidence**, between
the readings and what would decide it. The page assigns no meaning to the
unknown words or bytes.

- `#indigo`: `INDIGO`'s record and untagged line with its line number and
  tokens, the `ENGDATA.DAT` SHA-256, `INDIGO`'s own declarations, the
  `DEFAULT_TRACK` record the line names and the records whose `:INHERIT_TYPE`
  names it, and the tags `DEFAULT_TRACK` declares that `INDIGO` does not. It
  points at the engine loader at `0x005227f0` and the call of
  `copy_engine_record` it reads from `load_engine_database.asm`. Its
  instruction evidence lists the six gaps of
  [The ASCII tag reader and INDIGO's line](#the-ascii-tag-reader-and-indigos-line)
  (`INDIGO_GAPS`), each with its sites linked to `routines.html#site-<va>`, their
  bytes and claims, and says whether it is evidenced: every site is in
  `field-evidence.json` and `check_indigo_evidence()` passes. That function
  checks, on the committed `.asm` files, that the loader calls `fr3_next_tag`,
  which calls the ASCII tag reader, that `seek_tag.asm` calls `0x0042d2a0` and
  no span on the tag path calls it or `0x0042e5a0`; it runs the lookup over
  `analysis/tags.json` and checks that the ID found matches the registry entry
  and string sites and the dispatch compare at `0x00522b1d`. The page states
  reading 2, labelled *static instruction evidence*, adding that the engine
  data and the other pages apply it on that basis and that nothing has been run.
  Because `engines.json` applies the line, the page and the data must agree:
  the script refuses to write the page when any gap is not evidenced (naming
  the open gaps and their missing sites or failed checks), when `engines.json`
  does not apply the line, or when its `effective_fields` or
  `untagged_inherit_consequences` differ from what `text_database.py` derives
  with the page's `field-evidence.json`.
- `#sound-words`: the byte-checked `0x2d0` allocation and `+0x54` store from
  `field-evidence.json`, and the tyre loader's indexed stores into the table,
  read from `load_tyre_database.asm` (at `+0x3c` and `+0x78`, each within three
  instructions of loading the table address). Those two offsets and the
  allocation size give the layout above: fifteen unknown words, fifteen
  `START_RPM` values and fifteen rows of ten. It also lists each tyre's
  `:SOUND_INFO` entry count and how many tyres read their table from each
  source.
- `#pcg-extra-bytes`: from `pcg-index.json`, the collection holding `_loadbar`
  and `_loadbr2`, each graphic's offset, size, declared payload, span and extra
  bytes, and all 32 header words side by side, marking each word whose value
  differs from that word in every graphic of the collection without extra bytes.

The engine page's note on `INDIGO`'s line, the tyre page's note on the sound
table's leading words (`#sound-table-words`) and the PCG catalogue's
extra-bytes label on the two graphics link to their section. The script exits
non-zero without writing the page when an input is missing or malformed or no
longer shows the question: `INDIGO` is missing, has no untagged line, more than
one, or one whose tokens are not `INHERIT_TYPE DEFAULT_TRACK`; `DEFAULT_TRACK`
is not a record; `field-evidence.json` lacks the allocation size or the `+0x54`
store; the loader's indexed table stores are not at exactly two offsets that
split the allocation into an unknown block, a `START_RPM` block of the same size
and whole value rows; no tyre declares `:SOUND_INFO`; the graphics with extra
bytes are not exactly `_loadbar` and `_loadbr2`, 1,024 bytes each, in one
collection; the engine loader no longer calls the copy routine; an `.asm` file
lacks its span header; the PE metadata has no `sha256`; or, as above, the
`#indigo` instruction evidence no longer supports the line `engines.json`
applies, or `engines.json` does not apply it.

### Research directory

`python3 scripts/build_research.py`, run after `acquire_demo.py`, builds all of
the pages above into one self-contained directory, `artifacts/research/` by
default (`--game` and `--output` change the paths). It parses the five text
databases with `text_database.py` into a temporary working directory, so no
parsed JSON is published, and runs the car, tyre, engine and gearbox, brake, body, setup, compare records, PCG and
routine and open questions generators with their usual checks. The `analysis/` files the pages link
to, all 64 bounded `.asm` files, `field-evidence.json`, `tags.json`, `pcg-index.json`,
`unpacked-manifest.json` and the annotated `status.json` and `selected.c`, are copied unchanged
to `evidence/` under their `analysis/` paths, and the pages link there instead
of into the repository. It also writes `index.html`, the "Explore findings"
entrance: it links the eleven pages with a one-line description and the car count, the engine,
gearbox, tyre, brake, body and setup record counts, the number of gearboxes compared, the PCG collection and graphic counts, the
annotated routine count and the open question count, all computed from the inputs, and shows the `fr3.exe` SHA-256 and the producer
revision. Its `#tyre-tables` section, generated by `scripts/research_answers.py`
from the parsed `tyres.json`, answers "Do road, offroad and track tyres use
different tables?": how many tyres resolve each of the five tables to each
source record (in the demo the longitudinal and lateral tables come from
`DEFAULT_ROAD` for all 109 tyres, and the vertical load, camber thrust and sound
tables from `DEFAULT_ROAD` for 73, `DEFAULT_OFFROAD` for 23 and `DEFAULT_TRACK`
for 13), that those are record names in `TYREDATA.DAT` rather than an
established classification, one tyre's `INHERIT_TYPE` path, accessor and
byte-checked sites, and a pair of tyres with the same five table sources but
different effective scalar fields. The example and the pair are chosen from the
data, and the build fails when the data has neither. Its `#engine-torque-tables`
section, generated by the same script from the parsed `engines.json`, answers
"Which engines share a torque table, and what do they declare differently?"
from `effective_fields`: how many inheriting engines declare their own
`TORQUE_ARRAY` and how many inherit one (39 and 13 of the 52 in the demo,
`INDIGO` among them through its colon-less line, applied on static instruction
evidence and labelled so), the tables
read by more than one engine (8 in the demo, read by 21 engines), each listed by
its declaring record and line with the engines that read it and the other
mapped declarations each holds in effect, one engine's traced `INHERIT_TYPE`
path, the `MAX_RPM` its table's row count was read from, the record copy and
the torque zero fill, and where the comparison ends: each sharing engine's own
`TORQUE_MODIFIER` at `+ 0x24`, which is not combined with the table, and the
derived `+ 0x2c`, which gets no value. The example is chosen from the data, the
build fails when no table is shared, and `INDIGO` links its open question.
Its `#car-shared-records` section, generated by the same script from the cars'
reverse index (`car_usage()`, below) and `cars.json`, answers "Which cars share
an engine, gearbox or tyre record?": per reference tag, how many distinct
records the cars name (52 engines, 14 gearboxes, 53 front and 53 back tyres in
the demo, refused when they disagree with `check_car_usage()`), how many of
those more than one car names and how many cars name them; one table per tag
listing each shared record once with its cars in `CARDATA.DAT` order, their
declaration lines and each reference's basis, the front and back tyre kept
apart; how many cars name the same tyre record front and back; one traced
example, chosen from the data (the first shared record in `CAR_REFERENCE_STORES`
order and then in file order), linking its first two cars' declaration lines,
the loader's `car-store-<TAG>` row, the handler's byte-checked sites and the
record; and where the comparison ends: that pair's other references and
`CAR_PERFORMANCE` lines as written, with the statement that naming the same
record does not establish the same performance or handling. A record reached
only through `INHERIT_TYPE` is not counted, the build fails when no record is
shared or a linked site is not in `field-evidence.json`, and the brake, body,
setup and control records are not compared, since their databases are not
parsed.
Its `#car-tyre-roots` section, generated by the same script from `cars.json`
and `tyres.json`, answers "Which cars run road, offroad or track tyres?": for
each car's front and back tyre (counted apart), the root its named record's
`INHERIT_TYPE` chain ends at, followed with `inherit_chain()` (in the demo all
55 front and 55 back tyres end at `DEFAULT_ROAD`, since `DEFAULT_OFFROAD` and
`DEFAULT_TRACK` inherit from it); the record each car tyre's `resolved_tables`
gives for the vertical load, camber thrust and sound info tables (38 cars from
`DEFAULT_ROAD`, 11 from `DEFAULT_OFFROAD` and 6 from `DEFAULT_TRACK`, the same
front and back), with the cars whose source differs from the root listed with
their chains (17 per tag in the demo); the cars whose front and back tyres end
at different roots or read those tables from different records (none in the
demo); one traced example, chosen from the data (the first car in `CARDATA.DAT`
order whose front or back tyre, front first, inherits), linking its declaration
line, the loader's `car-store-<TAG>` row, each `INHERIT_TYPE` line, the tyre
scalar copy and its byte-checked call, and the declaring line and table-source
row of each table; and where the answer ends: the `DEFAULT_*` names are record
names in `TYREDATA.DAT`, not an established classification, sharing a root or
a table source does not establish that two cars handle alike, and the brake,
body, setup and control records are not parsed. Per-root counts that do not add
up to the cars, a car tyre reference missing from `tyres.json`, a chain
`inherit_chain()` refuses, data where no car's tyre inherits and a linked site
missing from `field-evidence.json` fail the build.
Values are shown as declared, and unresolved items stay labelled unresolved.

The build also turns the cars' references round. `car_usage()` in
`text_database.py` indexes `cars.json`'s `references` by the record each one
resolves to: `{database: {record: [(car, tag, basis)]}}`, cars in `CARDATA.DAT`
order, the front and back tyre kept apart, and a car whose front and back tyre
are one record listed once per tag. Only a record a car names directly counts:
a parent such as `DEFAULT_ROAD`, which the named records inherit from, is not
used by those cars. `check_car_usage()` refuses an index that drops, duplicates
or moves any car's reference or changes its basis, so the distinct records per
tag are the car page's: 52 engines, 14 gearboxes, 53 front and 53 back tyres and
12 brakes in the demo, which the car page already checks against
`CAR_REFERENCE_TARGETS`, with 55 links per tag. The engine, gearbox, tyre and
brake pages then give every record section a "Used by cars" block,
`#<engine|gearbox|tyre|brake>-<name>-used-by`: per tag
(front and back apart on the tyre page), each car that names the record, linked
to its section on `cars.html` (`#car-<name>`), the tag linked to the car
loader's row for it (`#car-store-<TAG>`) and the reference's basis, *resolved by
the loader's lookup (byte-checked)* or, when that path's sites are not all in
`field-evidence.json`, *declared by name*. A record no car names says "Not
named by any car in `CARDATA.DAT`"; in the demo that is the four `DEFAULT_*`
engines and the three `DEFAULT_*` tyres, while every gearbox and brake is named. The
Compare records page adds a "Used by cars" column to its gearbox, engine,
tyre, brake and body matrices: the number of cars that name each record (front and back apart
for tyres), `0` for none, linked to the record's block. No units, physics or
menu meaning are claimed, and `CAR_PERFORMANCE` is not shown there. The
generators take the index as an optional `car_usage` argument; run on their
own, they write the same pages as before, without the blocks or the column.

Every research page, the entrance included, carries the browser preview's
rights-holder notice (the credit, the official demo link and the removal-request
link) before its main content, and a link bar to the other ten pages. The pages
are built in a staging directory next to the output; `verify_research()` then
checks that all eleven exist, that each has the notice before its `<h1>` and
names the same producer revision as `index.html`, that
none has a `<script>`, CSS `url()` or `@import`, or any external link or
resource other than the notice's two links, that every local link, fragment
included, resolves to a file and id inside the directory (so each record page's
`routines.html#<label>` and `routines.html#site-<va>` link must name a section
or site row on the routines page, built from the same `status.json`, and each
`gearboxes.html#<id>`, `engines.html#<id>` and `tyres.html#<id>` link on the compare page a declaration,
store, effective `TORQUE_ARRAY` or tyre table row, and each `routines.html#<label>` link there an accessor's
section, and each `engines.html#engine-<name>`, `gearboxes.html#gearbox-<name>`,
`tyres.html#tyre-<name>`, `routines.html#site-<va>` and
`routines.html#asm-load_car_database` link on the car page a record section, site
row or disassembly section, each `cars.html#car-<name>` and
`cars.html#car-store-<TAG>` link on the engine, gearbox and tyre pages a car
section or car loader row, and each `<page>#<prefix>-<name>-used-by` link on the
compare page a "Used by cars" block), and that the directory
holds no file other than the ones the script writes. Only then does the
staging directory replace the output; an existing output that holds anything
else is left alone. The directory is not committed because it holds game data.
Per decision #46 the Pages workflow builds it from the verified public demo and
publishes it under `research/` beside the browser preview, at
<https://omertekin2002.github.io/ford-racing-reverse-engineered/research/>; the
preview's landing page links it as "Explore findings". See
[the browser guide](browser.md#research-findings) for the build and takedown.

### Research packet

`python3 scripts/package_research.py`, run after `build_research.py` at the
same commit, packages the research directory as one citable ZIP,
`artifacts/fr3-research-<short revision>.zip` by default (`--research` and
`--output` change the paths; `--game` selects the extracted game directory used
for comparison). Before writing anything it re-runs
`check_output()` and `verify_research()` on the directory, checks every
`evidence/` file byte for byte against the `analysis/` file it was copied from
as committed at the current producer revision (read with `git show`, so evidence
copied from an uncommitted edit is refused), and checks that `index.html` names
that revision and the `fr3.exe` SHA-256 in its `analysis/pe-metadata.json`. It then
rebuilds all the pages with the current generators and extracted game databases,
reading every analysis input (including tags and verification metadata) from
that Git revision into a temporary directory. Every page must match that fresh
build byte for byte, so changing a finding or count while keeping the revision,
notice and links intact is refused. It needs a Git checkout and the extracted
game databases. Any failure leaves the destination unchanged. The ZIP holds one folder,
`fr3-research-<short revision>/`, with every research file unchanged plus:

- `MANIFEST.json`: the edition name, the full producer revision, the `fr3.exe`
  SHA-256 and PE timestamp from the committed `analysis/pe-metadata.json`, the pinned demo
  archive SHA-256 and size from `scripts/fr3_common.py`, the Python and zlib
  versions, the list of checks the script ran, and each research file's size and
  SHA-256;
- `SHA256SUMS`, covering every other file in the folder, so
  `sha256sum -c SHA256SUMS` run inside the extracted folder checks it.

The ZIP is deterministic: sorted entries, mode 0644, compression level 9 and one
timestamp for every entry, `SOURCE_DATE_EPOCH` if set, otherwise 1980-01-01. The
same research directory, revision, Python and zlib give a byte-identical ZIP. It
is written to a temporary file beside the destination, reopened, checked with
`testzip()` and re-hashed against both manifests, and only then renamed into
place. An existing destination is replaced only if it is a regular file named
`fr3-research-*.zip`; a directory, a symlink or any other file is refused.

The manifest records which files the packet holds, the committed analysis
revision and pinned executable metadata, and the checks the pages passed. Page
comparison uses the current generators and local extracted databases; it does
not authenticate the generator source or those databases against that revision
or the pinned executable. The `fr3.exe` and demo archive hashes are copied
from the repository, not recomputed from the files; the instruction evidence is
not re-derived and Ghidra is not re-run. Like the research directory, the
packet holds game data and stays out of Git.

The Pages workflow runs it on every deploy, on the published `research/`
directory, with `SOURCE_DATE_EPOCH` set to the commit time, and publishes the
packet at the stable URL
<https://omertekin2002.github.io/ford-racing-reverse-engineered/downloads/fr3-research-latest.zip>,
linked from the preview's landing page. The URL always serves the latest
deploy's packet; its folder name and `MANIFEST.json` say which revision it is.
`verify_web.py` checks that the published packet holds exactly the published
`research/` files at the revision `research/index.html` names; see
[the browser guide](browser.md#research-findings).

### Analysis bundle

`python3 scripts/package_analysis.py` packages a layered reproduction bundle,
`artifacts/fr3-analysis-<short revision>.zip` by default (`--research` and
`--output` change the paths). It needs a clean Git checkout, the acquired demo
and the research directory from `build_research.py` built at the same commit;
it does not need Ghidra. The ZIP holds one folder,
`fr3-analysis-<short revision>/`, with these layers:

- **Source:** `README.md`, `ruff.toml` and the tracked files under `scripts/`,
  `tests/`, `recovered/`, `docs/` and `analysis/`, read from Git at the producer
  revision (`git ls-tree` and `git cat-file`). Any modified, staged, deleted or
  untracked file under those paths refuses the build, so the bundle never holds
  an edit its revision does not.
- **Text databases:** `text-databases/engines.json`, `gearboxes.json`,
  `tyres.json`, `cars.json`, `brakes.json`, `bodies.json` and `setups.json`, regenerated from the extracted demo with
  `text_database.write_databases()`.
- **Research:** the research directory unchanged under `research/`, after
  `package_research.read_research()` has checked it as the research packet
  does, including a byte-for-byte comparison with a fresh build at the revision.
- **Ghidra (optional):** `artifacts/ghidra/` (the five files `ExportFord.java`
  writes) and `artifacts/fr3-demo-annotated.gzf`, only when all are present and
  `decompiled.c` and the `.gzf` match `baseline_c_sha256` and
  `annotated_snapshot_sha256` in the committed `analysis/verification.json`, and
  `status.json` matches the committed `analysis/baseline-status.json`. The other
  three export files are packaged as found; the record does not cover them.

`MANIFEST.json` names the edition, the producer revision, the `fr3.exe` SHA-256
and PE timestamp from the committed `analysis/pe-metadata.json`, the pinned demo
archive SHA-256 and size, the Python, zlib, pefile and capstone versions, the
layers, each packaged file's path, size and SHA-256, and four verification
levels, each `performed` or `unavailable` with the checks and their counts:

| Level | What the bundle did |
| --- | --- |
| `read` | Checked the research pages with `read_research()` |
| `data` | Ran `verify_findings.py`'s `data` checks in-process on the acquired demo |
| `instructions` | Ran `verify_findings.py`'s `instructions` checks in-process on `inputs/fr3.exe` |
| `full` | Compared the Ghidra outputs' hashes with the committed verification record of `verified_utc`; Ghidra and the `full` checks are **not** re-run |

When any Ghidra output is missing, `full` is `unavailable`: the manifest names
the missing paths and the recovery commands (`scripts/setup_tools.py`, then
`scripts/run_analysis.py`, then `scripts/verify_findings.py`, then committing
the regenerated `analysis/` before rebuilding the research pages and the
bundle, since the full verification rewrites `analysis/verification.json`), and
no Ghidra output is packaged. A present output whose hash differs from the record refuses
the build instead of being left out. `SHA256SUMS` covers every other file, so
`sha256sum -c SHA256SUMS` passes inside the extracted folder.

The bundle never holds `inputs/` (the demo archive, its extraction or
`fr3.exe`), decoded resources, `artifacts/pe/`, `artifacts/logs/` or a Ghidra
project, and a final guard refuses any `.exe`, `.dll` or PE file. It is
deterministic in the same way as the research packet: sorted entries, mode
0644, compression level 9 and the `SOURCE_DATE_EPOCH` or 1980-01-01 timestamp,
so two runs at the same revision with the same inputs, Python and zlib give a
byte-identical ZIP. It is written to a temporary file, reopened and re-hashed
against both manifests, and renamed into place; only a previous
`fr3-analysis-*.zip` is overwritten. A missing demo or research directory exits
3 with the command that provides it; a failing check exits 1 naming the level
and check, and any refusal leaves the previous bundle in place. The bundle
holds game data and stays out of Git.

## Validation and limits

[Verification results](../analysis/verification.json) cover the exact executable,
all game files, all tags, all identified compressed resources, every PCG index,
the selected instruction sites, table dimensions, export counts and C layout
assertions. All 2,076 sites (2,032 instructions, 44 data) were byte-checked against the pinned
`fr3.exe` at `field_instruction_sites_verified_utc`, with the comparison
`verify_findings.py` makes; the other results date from `verified_utc`. Nine parser tests additionally reject malformed synthetic
resources, and eight helper tests cover virtual-address bounds and file identity checks.
`verify_findings.py` runs these checks at three levels (see
[the README](../README.md#validate-without-rebuilding)). `--level data` needs
only the demo from `acquire_demo.py` and checks the archive, executable, game
files, tags, compressed resources, PCG indexes, text databases and tyre table
dimensions. `--level instructions` needs only `inputs/fr3.exe`: it checks the
PE build metadata and imports, byte-checks every `field-evidence.json` site,
and regenerates the bounded disassembly with `extract_selected.py` into a
temporary directory, failing on any line or file that differs from the
committed `analysis/selected/`. `--level full`, the default and the only level
that rewrites `verification.json`, adds the Ghidra baseline, annotated-export,
snapshot-import and C layout checks, and needs `scripts/run_analysis.py`'s
outputs and `gcc`. A level whose inputs are missing reports itself unavailable
(exit code 3) instead of failing part-way, and `--report` records which checks
a run performed and which levels it did not.
The pinned installer was tested from a fresh temporary tool directory; its
Ghidra probe decompiled the expected arithmetic expression.
The default acquisition script also downloaded and extracted the demo into a
fresh temporary directory, independently checking both pinned game hashes.

The static analysis does not execute the installer or game. Separate
[Wine release validation](release-validation.md) records subsequent runtime
checks of the original demo. Those checks do not establish the accuracy of
the recovered physics, collision, AI, or bit-exact floating arithmetic.
Complete source reconstruction requires further function-boundary,
calling-convention, type and behavior analysis.

