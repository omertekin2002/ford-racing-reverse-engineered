"""Strictly parse the engine, gearbox, tyre, car, brake and body text databases into JSON.

Grammar accepted by parse():
  * Input is ASCII text up to MAX_TEXT_BYTES, with CRLF or LF line endings.
    Control characters other than tab are rejected.
  * `//` starts a comment that runs to the end of the line.
  * `:TYPE <NAME>` starts a record. Names are unique, use only letters, digits
    and underscores (the demo has `46_CONVERTIBLE`), are shorter than 20 bytes
    (the recovered `char name[20]` field) and are kept as strings.
  * `:TAG <values...>` adds a field to the current record. Tags must be in the
    executable's tag registry and appear at most once per record. Values are
    separated by spaces or tabs; integers and finite decimals become numbers,
    enum words stay strings.
  * A tag with no inline values opens a block. The following lines that are not
    tags are its rows. Rows hold numbers only, and every row of one block has
    the same column count. Blank and comment-only lines inside a block are
    skipped.
  * `:INHERIT_TYPE <NAME>` must name a record defined earlier in the file.
    parse() records it as a field and does not resolve it.
  * A line outside a block whose first word is a registered tag written without
    its colon (the demo's ENGDATA.DAT has `INHERIT_TYPE DEFAULT_TRACK` in
    INDIGO) is kept verbatim in the record's `untagged` list. parse() does not
    apply it as a field. Any other line outside a block is rejected.
  * One `:END` closes the file. Only comments and whitespace may follow it.

The tyre database is parsed with sound_info=True, which adds `:SOUND_INFO`
sub-entries. A record may hold any number of them, each in this fixed order:
  * `:SOUND_INFO` with no inline values opens the entry.
  * `:TYPE <WORD>` names its sample type (`TYRE_SAMPLE_TYPE_SQUEAK`, ...). It is
    an enum word, not a record name, so the char[20] limit does not apply. A
    sample type appears at most once per record.
  * `:VALUE <n>`, with n a positive integer, is followed by exactly n rows of
    two numbers (an index and a value).
  * `:START_RPM <number>` closes the entry.
Nesting comes from this order, not from indentation, which varies in the demo.
`VALUE`, `TYPE` and `END` are not in the executable's tag registry, and how the
loader recognises them is not established, so their meaning comes from position:
`:TYPE` starts a sample type inside an entry and a record outside one. `:VALUE` and `:START_RPM` are accepted only inside an entry;
any other tag, a missing or extra row, or the end of the file inside an entry is
rejected. With sound_info=False (engines and gearboxes) none of this applies.

resolve_tyre_tables() resolves tyre inheritance for five tables only: the four
TYRE_TABLES blocks and the sound information. The game's accessors at
0x00523e90, 0x00523eb0, 0x00523e50, 0x00523e70 and 0x00523f10 return the
record's own table address at +0x44, +0x48, +0x4c, +0x50 or +0x54 when it is
non-zero, and otherwise repeat the test on the record at +0x14 (INHERIT_TYPE).
main() adds the result to tyres.json as `resolved_tables`. tyre_table_provenance()
adds, as `table_provenance`, the INHERIT_TYPE path to each source, the source
line and the accessor and offset the game reads through.
effective_scalars() resolves, as `effective_scalars`, the scalar fields of each
inheriting tyre. The loader stores each tag in TYRE_SCALAR_STORES at its payload
offsets as it parses the tag, the record allocator zero-fills the payload, and at
INHERIT_TYPE the loader calls 0x00524090, which copies the parent's eleven dwords
+0x18..+0x40 over the record's. effective_scalars() replays that in file order:
a field holds the record's own declaration when it comes after INHERIT_TYPE,
otherwise the parent's effective value at copy time, and a declaration before
INHERIT_TYPE is overwritten. A field nobody along the chain declares is labelled
zero-filled and given no value; a scalar tag with no byte-checked store is
labelled unmapped and given no value. Values stay the declared text values: no
units, and no grip scaling applied. scalar_evidence_problems() checks
TYRE_SCALAR_STORES and the copy against field-evidence.json, and
scalars_by_recursion() derives the same fields a second way.

ENGINE_FIELD_STORES maps each engine tag the loader at 0x005227f0 stores to its
registry ID, the dispatch's `cmp eax, <id>` site and its payload offsets, each
with the Fr3EngineRecord field, width (dword or byte) and store sites.
TORQUE_ARRAY zero-fills an 18-slot block at +0x3c, stores each row's second
column into it, reads its row count from the MAX_RPM value at +0x30 present when
the tag is parsed, and may write a derived +0x2c (both stores are conditional);
TURBO_MASS writes a derived reciprocal at +0xa4. ENGINE_COPY records INHERIT_TYPE: the parent lookup, the
call to the copy at 0x00522c80 with the parent in EDX and the record in EAX,
the parent store at +0x18, and the copy's byte, dword and 0x48-byte block moves.
engine_evidence_problems() checks both against field-evidence.json and requires
the copied bytes to equal the stored ones, name and +0x18 excluded;
engine_layout_problems() checks every mapped offset against
recovered/fr3_database_layouts.h; unmapped_engine_tags() names any engine tag in
use with no mapped store.
effective_engine_fields() resolves, as engines.json `effective_fields`, each
inheriting engine's mapped fields the way effective_scalars() does for tyres:
it replays the loader in file order, each record zero-filled, each mapped tag
stored as parsed and INHERIT_TYPE copying the parent's effective state, torque
block included, over the record's. A record's own TORQUE_ARRAY replaces the
parent's whole table, and its entry names the MAX_RPM declaration in the record
when it was parsed. The derived +0x2c and +0xa4 get no value: their entries
name the declarations that may have produced them (both of +0x2c's possible
origins, as its stores are conditional). Values stay the declared text, with
no units. engine_fields_by_recursion() derives the same fields parent first.
APPLIED_UNTAGGED_INHERIT is a narrow allow-list of colon-less INHERIT_TYPE lines
read as :INHERIT_TYPE: only INDIGO's line 1410, `INHERIT_TYPE DEFAULT_TRACK`, on
static instruction evidence (the INDIGO_GAPS sites in scripts/indigo_evidence.py,
shown on questions.html#indigo); nothing has been run to confirm it.
with_applied_inherits() adds it to the record's fields, marked `colon: false`
with its basis, for effective_engine_fields() and engine_fields_by_recursion();
the record's `untagged` line stays verbatim. It refuses, and the build fails,
when the record's colon-less INHERIT_TYPE line is not exactly the listed one,
when the record also has a :INHERIT_TYPE, or when a required site is missing
from field-evidence.json. Any other colon-less line stays unapplied.
untagged_inherit_consequences() lists, as `untagged_inherit_consequences`, the
fields that depend on a root's colon-less INHERIT_TYPE line under both readings:
`applied` with its basis for an allow-listed line, otherwise `unresolved`.

GEARBOX_FIELD_STORES maps each of the nine gearbox tags the loader at 0x00523220
stores to its registry ID, the `cmp eax, <id>` that finally selects it (and,
where the selection is a jg after that range compare's jge, the jg), its reader
call (float, enum with its word table, or float converted to an integer whose
low byte is stored) and its payload offset with the Fr3GearboxRecord field,
width and store site. GEARBOX_RECORD holds the 0x34-byte allocation and the name
read; GEARBOX_COPY records INHERIT_TYPE: the name read, parent lookup, the call
to the copy at 0x00523470 with the parent in EDX and the record in EAX, and the
copy's load/store pairs. Unlike engines no parent address is stored.
gearbox_evidence_problems() checks all three against field-evidence.json and
requires the copied bytes to equal the stored ones, name and padding excluded;
gearbox_layout_problems() checks every mapped offset against
recovered/fr3_database_layouts.h, and unmapped_gearbox_tags() compares the map
with GEARBOX_TAGS. No demo gearbox declares INHERIT_TYPE, so nothing resolves
gearbox inheritance: gearboxes.json holds the records as parsed.

parse_cars() reads CARDATA.DAT with parse(): records start with :CAR_TYPE, names fit the car loader's 0x20-byte
read, CAR_PERFORMANCE and VALID_LIVERY repeat (every occurrence kept in `repeated`), and no tag opens a block or is
written without its colon. CAR_REFERENCE_STORES maps the five tags the car loader at 0x00520a60 resolves to another
database's record (engine, gearbox, front and back tyre, brake): its select path through the dispatch's compares and
jumps, the 0x40-byte name read, the lookup call (CAR_LOOKUPS) and the store of its result in the 0x1bc-byte car
payload, plus, for CAR_BRAKE_TYPE, the path taken when the lookup returns 0. car_evidence_problems() checks that map,
CAR_RECORD and the lookups against field-evidence.json and derives from the bytes the one tag ID each path admits.
resolve_car_references() resolves each car's five names the way the lookups compare them (A-Z lower-cased), refusing
a dangling or ambiguous name, and main() writes the result to cars.json as `references`, each labelled byte-checked or
declared by name. No units or meaning are claimed for a reference or the pointer stored. The research pages show
CAR_PAGED_REFERENCES, the engine, gearbox, tyre and brake references. Nothing interprets CAR_PERFORMANCE or the other
car tags.

parse_brakes() reads BRAKDATA.DAT with parse(): :TYPE records, no blocks or untagged lines, and each tag but
:INHERIT_TYPE must be one the brake loader stores, with exactly as many numbers as the loader reads for it.
BRAKE_FIELD_STORES maps the four brake tags the loader at 0x00520820 dispatches to their registry ID, the selecting
compare (and jg), and per payload offset the float reader call and the fstp that stores it; BRAKE_RECORD,
BRAKE_DISPATCH and BRAKE_COPY hold the 0x34-byte record, the default branch and the INHERIT_TYPE path and copy at
0x005209d0, which moves +0x14..+0x33, including the BRAKE_COPIED_ONLY dwords no tag stores.
brake_evidence_problems() checks them against field-evidence.json, brake_dispatch_problems() follows the compare
tree of the committed load_brake_database.asm for every registry ID, brake_layout_problems() checks Fr3BrakeRecord
and unmapped_brake_tags() compares the map with BRAKE_TAGS. effective_brake_fields() resolves inheriting brakes the
way effective_scalars() does for tyres; no demo brake declares INHERIT_TYPE, so brakes.json's `effective_fields` is
empty. No units or meaning are claimed for any brake value.
"""
import argparse
from collections import Counter
from copy import deepcopy
import hashlib
import json
import math
from pathlib import Path
import re

from indigo_evidence import INDIGO_EVIDENCE_SITES, INDIGO_GAPS

MAX_TEXT_BYTES = 1 << 20
NAME_FIELD_BYTES = 20
INTEGER = re.compile(r"[+-]?\d+\Z")
DECIMAL = re.compile(r"[+-]?(?:\d+\.\d*|\.\d+)\Z")
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*\Z")
NAME = re.compile(r"[A-Za-z0-9_]+\Z")
CONTROL = re.compile(r"[\x00-\x08\x0a-\x1f\x7f]")
DATABASES = {"engines": "DATA/ASCII/CARS/ENGDATA.DAT", "gearboxes": "DATA/ASCII/CARS/GEARDATA.DAT",
             "tyres": "DATA/ASCII/CARS/TYREDATA.DAT", "cars": "DATA/ASCII/CARS/CARDATA.DAT",
             "brakes": "DATA/ASCII/CARS/BRAKDATA.DAT", "bodies": "DATA/ASCII/CARS/BODYDATA.DAT"}
SOUND_INFO_DATABASES = frozenset({"tyres"})
TYRE_TABLES = {"LONGITUDINAL_COMBINED_VALUES": {"blocks": 1, "rows": 9, "columns": 11},
               "LATERAL_COMBINED_VALUES": {"blocks": 1, "rows": 10, "columns": 21},
               "VERTICAL_LOAD": {"blocks": 3, "rows": 10, "columns": 2},
               "CAMBER_THRUST": {"blocks": 3, "rows": 10, "columns": 2}}
SOUND_INFO_COUNTS = {"DEFAULT_ROAD": 14, "DEFAULT_OFFROAD": 14, "DEFAULT_TRACK": 12}
# Tables the accessors resolve through INHERIT_TYPE; "sound_info" is the :SOUND_INFO entry list.
RESOLVED_TYRE_TABLES = (*TYRE_TABLES, "sound_info")
# The accessor that reads each table and the tyre record offset it tests (analysis/selected/tyre_table_accessors.asm).
TYRE_TABLE_ACCESSORS = {"LONGITUDINAL_COMBINED_VALUES": {"accessor": "0x00523e90", "record_offset": "0x44"},
                        "LATERAL_COMBINED_VALUES": {"accessor": "0x00523eb0", "record_offset": "0x48"},
                        "VERTICAL_LOAD": {"accessor": "0x00523e50", "record_offset": "0x4c"},
                        "CAMBER_THRUST": {"accessor": "0x00523e70", "record_offset": "0x50"},
                        "sound_info": {"accessor": "0x00523f10", "record_offset": "0x54"}}
# How many demo tyre records resolve each table to each source record.
TYRE_TABLE_SOURCES = {"LONGITUDINAL_COMBINED_VALUES": {"DEFAULT_ROAD": 109},
                      "LATERAL_COMBINED_VALUES": {"DEFAULT_ROAD": 109},
                      **{table: {"DEFAULT_ROAD": 73, "DEFAULT_OFFROAD": 23, "DEFAULT_TRACK": 13}
                         for table in ("VERTICAL_LOAD", "CAMBER_THRUST", "sound_info")}}
# Each tyre scalar tag the loader stores, the payload offsets it writes and the field-evidence.json sites that
# byte-check each store (load_tyre_database.asm). The two grip numbers are stored, multiplied in place by the
# float at `scaled_by` and stored again, so the value a child copies is the scaled one; `scale_sites` are the
# byte-checked load of that float and the multiply.
TYRE_SCALAR_STORES = {
    "ROAD_MAGIC_GRIP_NUMBER": {"offsets": {"0x18": ["0x0052393f", "0x00523945"]}, "scaled_by": "0x00597484",
                               "scale_sites": {"load": "0x00523937", "multiply": "0x00523942"}},
    "OFFROAD_MAGIC_GRIP_NUMBER": {"offsets": {"0x1c": ["0x00523cb0", "0x00523cb6"]}, "scaled_by": "0x00597484",
                                  "scale_sites": {"load": "0x00523ca8", "multiply": "0x00523cb3"}},
    "WET_MAGIC_GRIP_PERCENTAGE": {"offsets": {"0x20": ["0x00523a1b"]}},
    "TYRE_GRIP_DEPTH": {"offsets": {"0x24": ["0x0052395a"]}},
    "RADIUS": {"offsets": {"0x28": ["0x00523900"], "0x3c": ["0x00523907"]}},
    "TYRE_PATCH_LENGTH": {"offsets": {"0x2c": ["0x0052397f"]}},
    "WIDTH": {"offsets": {"0x30": ["0x00523a35"]}},
    "MASS": {"offsets": {"0x34": ["0x00523c83"], "0x38": ["0x00523c8a"]}},
    "ROLLING_RESISTANCE": {"offsets": {"0x40": ["0x00523a4a"]}},
}
# The tyre loader's export span, the INHERIT_TYPE call to the scalar copy and the copy's export span
# (load_tyre_database.asm, copy_tyre_scalar_fields.asm).
TYRE_LOADER_SPAN = (0x00523820, 0x00523DC0)
SCALAR_COPY_CALL = 0x00523B3A
SCALAR_COPY_SPAN = (0x00524090, 0x005240E0)
# The scalar copy writes the eleven dwords +0x18..+0x40 and nothing else.
SCALAR_COPY_OFFSETS = tuple(range(0x18, 0x44, 4))
ZERO_FILLED = "not declared (zero-filled)"
UNMAPPED = "unmapped"
# How many of the 108 inheriting demo tyres end up with each status, per mapped tag. In the demo no field is
# zero-filled, none is overwritten and no tag is unmapped.
TYRE_SCALAR_COUNTS = {
    "ROAD_MAGIC_GRIP_NUMBER": {"declared": 108},
    "OFFROAD_MAGIC_GRIP_NUMBER": {"declared": 26, "inherited": 82},
    "WET_MAGIC_GRIP_PERCENTAGE": {"declared": 2, "inherited": 106},
    "TYRE_GRIP_DEPTH": {"declared": 2, "inherited": 106},
    "RADIUS": {"declared": 108},
    "TYRE_PATCH_LENGTH": {"declared": 6, "inherited": 102},
    "WIDTH": {"declared": 108},
    "MASS": {"declared": 4, "inherited": 104},
    "ROLLING_RESISTANCE": {"declared": 2, "inherited": 106},
}


def _store(field, sites, width="dword", **extra):
    return {"field": field, "width": width, "sites": sites, **extra}


# Each engine tag the loader at 0x005227f0 stores (load_engine_database.asm): its registry ID, the dispatch's
# `cmp eax, <id>` site, and the payload offsets it writes, each with the Fr3EngineRecord field at that offset, the
# width and the field-evidence.json store sites. `derived` offsets hold a value the handler computes rather than the
# declared one. TORQUE_ARRAY zero-fills 18 slots at +0x3c, then stores one slot per row (each row's second column)
# through a row pointer that starts at the record and steps by 4, so the store is `[edx + 0x38]`. Its row count comes
# from the MAX_RPM value at +0x30 when the tag is parsed. LOCATION_TYPE and ASPIRATION_TYPE pass an enum word table.
ENGINE_FIELD_STORES = {
    "LOCATION_TYPE": {"id": 0xa5, "compare": "0x00522b54",
                      "offsets": {"0x14": _store("location_type", ["0x00522b70"], "byte")},
                      "enum_table": {"va": "0x00597408", "site": "0x00522b64"}},
    "FUEL_CUTOFF": {"id": 0x8a, "compare": "0x00522ae2", "offsets": {"0x1c": _store("fuel_cutoff", ["0x00522b15"])}},
    "ENGINE_BRAKING": {"id": 0x7f, "compare": "0x0052285d",
                       "offsets": {"0x20": _store("engine_braking", ["0x00522ada"])}},
    "TORQUE_MODIFIER": {"id": 0x119, "compare": "0x00522a00",
                        "offsets": {"0x24": _store("torque_modifier", ["0x00522a0e"])}},
    "ROUGHNESS": {"id": 0xe4, "compare": "0x005228f6", "offsets": {"0x28": _store("roughness", ["0x0052290e"])}},
    "TORQUE_ARRAY": {"id": 0x118, "compare": "0x005228ef",
                     "offsets": {"0x2c": _store("derived_rpm", ["0x005229c1", "0x005229f8"], derived=True,
                                                conditional=["0x00522980", "0x005229b6", "0x005229e9"]),
                                 "0x3c": _store("torque", ["0x00522969"], slots=18)},
                     "zero_fill": {"size": "0x0052291c", "destination": "0x00522921", "value": "0x00522924",
                                   "call": "0x00522926"},
                     "row_count": {"offset": "0x30", "site": "0x0052292b"},
                     "row_pointer": {"start": "0x00522952", "step": "0x0052295b"}},
    "MAX_RPM": {"id": 0xb0, "compare": "0x005228b1", "offsets": {"0x30": _store("max_rpm", ["0x00522a76"])}},
    "CAPACITY": {"id": 0x37, "compare": "0x00522bd0", "offsets": {"0x34": _store("capacity", ["0x00522be0"])}},
    "TICKOVER_RPM": {"id": 0x112, "compare": "0x00522a53",
                     "offsets": {"0x38": _store("tickover_rpm", ["0x00522a65"])}},
    "MAX_TURBO_PRESSURE": {"id": 0xb1, "compare": "0x00522a7e",
                           "offsets": {"0x84": _store("max_turbo_pressure", ["0x00522a8c"])}},
    "FLYWHEEL_MASS": {"id": 0x87, "compare": "0x00522ae9", "offsets": {"0x88": _store("flywheel_mass", ["0x00522b01"])}},
    "FLYWHEEL_RADIUS": {"id": 0x88, "compare": "0x00522b78",
                        "offsets": {"0x8c": _store("flywheel_radius", ["0x00522b8a"])}},
    "ACCELERATOR_SPEED": {"id": 0x1, "compare": "0x00522866",
                          "offsets": {"0x90": _store("accelerator_speed", ["0x00522b9e"])}},
    "NUMBER_OF_TURBOS": {"id": 0xc8, "compare": "0x005228aa",
                         "offsets": {"0x94": _store("turbo_count", ["0x005228e4"], "byte")}},
    "NUMBER_OF_CYLINDERS": {"id": 0xc6, "compare": "0x00522a97",
                            "offsets": {"0x95": _store("cylinder_count", ["0x00522aa9"], "byte")}},
    "ASPIRATION_TYPE": {"id": 0x10, "compare": "0x00522ba9",
                        "offsets": {"0x98": _store("aspiration_type", ["0x00522bc5"])},
                        "enum_table": {"va": "0x005973f8", "site": "0x00522bb9"}},
    "MAX_AIRFLOW": {"id": 0xab, "compare": "0x00522856", "offsets": {"0x9c": _store("max_airflow", ["0x005228a2"])}},
    "TURBO_MASS": {"id": 0x15b, "compare": "0x00522a16",
                   "offsets": {"0xa0": _store("turbo_mass", ["0x00522a28"]),
                               "0xa4": _store("inverse_turbo_mass", ["0x00522a48", "0x00522c4e"], derived=True)}},
    "MAX_FUELFLOW": {"id": 0xae, "compare": "0x00522ab4", "offsets": {"0xa8": _store("max_fuel_flow", ["0x00522ac6"])}},
    "MAX_DELTA_FUELFLOW": {"id": 0xad, "compare": "0x005228bc",
                           "offsets": {"0xac": _store("max_delta_fuel_flow", ["0x005228d0"])}},
}
# Both +0x2c stores are conditional (the jumps at 0x00522980, 0x005229b6 and 0x005229e9, listed as `conditional`), so
# +0x2c can keep what an earlier INHERIT_TYPE copied, or zero. Every store and jump site's field-evidence.json claim
# starts with its tag's name.
# INHERIT_TYPE in the engine loader and the copy it calls (copy_engine_record.asm). The loader looks the parent up by
# name, passes it in EDX and the record in EAX to the copy, then stores the parent at +0x18. The copy keeps the record
# in EBX and writes `offsets` (each a load of parent + n into AL/EAX followed by a store at record + n) and the
# `block` with a repeated movsd of size >> 2 dwords and a repeated movsb of size & 3 bytes. It leaves the name and
# +0x18 alone.
# How many of the 52 inheriting demo engines (the 51 with :INHERIT_TYPE and INDIGO, through its applied colon-less
# line) end up with each status, per mapped tag. INDIGO adds one `declared` for each of the four tags it declares and
# one `inherited` for each of the other 16. The roots declare every mapped tag, so in the demo no field is
# zero-filled; none is overwritten and no tag is unmapped.
ENGINE_FIELD_COUNTS = {
    "LOCATION_TYPE": {"declared": 6, "inherited": 46},
    "FUEL_CUTOFF": {"declared": 8, "inherited": 44},
    "ENGINE_BRAKING": {"declared": 1, "inherited": 51},
    "TORQUE_MODIFIER": {"declared": 52},
    "ROUGHNESS": {"declared": 16, "inherited": 36},
    "TORQUE_ARRAY": {"declared": 39, "inherited": 13},
    "MAX_RPM": {"declared": 39, "inherited": 13},
    "CAPACITY": {"declared": 14, "inherited": 38},
    "TICKOVER_RPM": {"declared": 6, "inherited": 46},
    "MAX_TURBO_PRESSURE": {"declared": 14, "inherited": 38},
    "FLYWHEEL_MASS": {"declared": 7, "inherited": 45},
    "FLYWHEEL_RADIUS": {"declared": 4, "inherited": 48},
    "ACCELERATOR_SPEED": {"declared": 3, "inherited": 49},
    "NUMBER_OF_TURBOS": {"declared": 14, "inherited": 38},
    "NUMBER_OF_CYLINDERS": {"declared": 8, "inherited": 44},
    "ASPIRATION_TYPE": {"declared": 19, "inherited": 33},
    "MAX_AIRFLOW": {"declared": 3, "inherited": 49},
    "TURBO_MASS": {"declared": 14, "inherited": 38},
    "MAX_FUELFLOW": {"declared": 4, "inherited": 48},
    "MAX_DELTA_FUELFLOW": {"declared": 3, "inherited": 49},
}
# The colon-less INHERIT_TYPE lines applied as :INHERIT_TYPE, by record: only INDIGO's, on the static instruction
# evidence that the engine loader's tag reader gives `INHERIT_TYPE` the same tag ID with or without the colon
# (questions.html#indigo, resting on every INDIGO_GAPS site). Nothing has been run to confirm it. The line and tokens
# must match the parsed file exactly; any other colon-less line is not applied.
APPLIED_UNTAGGED_INHERIT = {
    "INDIGO": {"line": 1410, "tokens": ("INHERIT_TYPE", "DEFAULT_TRACK"),
               "basis": {"label": "static instruction evidence", "question": "questions.html#indigo",
                         "gaps": tuple(gap["id"] for gap in INDIGO_GAPS)},
               "sites": INDIGO_EVIDENCE_SITES},
}
ENGINE_LOADER_SPAN = (0x005227F0, 0x00522C80)
ENGINE_COPY = {
    "tag": "INHERIT_TYPE", "id": 0x9c, "compare": "0x00522b1d",
    "find_parent": {"call": "0x00522b3c", "target": "0x00522d70"},
    "arguments": {"parent_in_ecx": "0x00522b41", "parent_in_edx": "0x00522b43", "record_in_eax": "0x00522b45"},
    "call": "0x00522b47",
    "parent_store": {"offset": "0x18", "field": "inherited_address", "site": "0x00522b4c"},
    "span": (0x00522C80, 0x00522D6C),
    # The copy saves and restores ECX, so the parent address kept there survives to the +0x18 store.
    "keeps_ecx": {"push": "0x00522c81", "pop": "0x00522d69"},
    "record_in_ebx": "0x00522c84",
    "offsets": {"0x14": "byte", **{f"0x{offset:x}": "dword" for offset in range(0x1c, 0x3c, 4)},
                **{f"0x{offset:x}": "dword" for offset in range(0x84, 0x94, 4)}, "0x94": "byte", "0x95": "byte",
                **{f"0x{offset:x}": "dword" for offset in range(0x98, 0xb0, 4)}},
    "block": {"offset": "0x3c", "size": 0x48,
              "sites": {"size": "0x00522c86", "source": "0x00522c8e", "destination": "0x00522c94",
                        "keep_size": "0x00522cc8", "dword_count": "0x00522cca", "movsd": "0x00522ccd",
                        "remainder": "0x00522ccf", "remainder_mask": "0x00522cd1", "movsb": "0x00522cd4"}},
}
FILL_MEMORY = 0x00534690
ENGINE_RECORD_SIZE = 0xb0
# The name the record-creating branch reads into the payload's first 0x14 bytes; the copy must not write it.
ENGINE_NAME_BYTES = 0x14
# ENGDATA.DAT words that are not stored fields: INHERIT_TYPE is the copy above; TYPE and END are not fields.
ENGINE_UNSTORED_TAGS = frozenset({"TYPE", "INHERIT_TYPE", "END"})
GEARBOX_TAGS = frozenset({"CLUTCH_SPEED", "CLUTCH_MAX_POWER", "TRANSMISSION_TYPE", "TORQUE_SHIFT", "DRIVE_TYPE",
                          "DRIVE_SPLIT", "DIFF_TYPE", "ANTI_WHEELSPIN", "ANTI_WHEELSKID"})
FLOAT_READER = 0x0042E680
ENUM_READER = 0x0042E820
STRING_READER = 0x0042E7C0
# Each gearbox tag the loader at 0x00523220 stores (load_gearbox_database.asm): its registry ID, the `cmp eax, <id>`
# that finally selects it, how its value is read and the payload offset it writes, with the Fr3GearboxRecord field,
# width and store sites. The dispatch is a tree of range compares. CLUTCH_SPEED, DRIVE_TYPE, TORQUE_SHIFT and
# ANTI_WHEELSKID are selected by a jg that follows the jge of their own range compare (`after_range`): falling through
# it means the ID equals the compared one. `read` names the reader call: a float from FLOAT_READER stored with fstp, an
# enum from ENUM_READER given the word table in `enum_table`, or (`float_to_byte`) a float passed to `convert`,
# stored as an integer with fistp to a stack temporary whose low byte is then stored.
GEARBOX_FIELD_STORES = {
    "CLUTCH_SPEED": {"id": 0x5f, "compare": "0x00523289", "after_range": "0x005232c1",
                     "read": {"kind": "float", "call": "0x005232c5"},
                     "offsets": {"0x14": _store("clutch_speed", ["0x005232ca"])}},
    "CLUTCH_MAX_POWER": {"id": 0x5e, "compare": "0x005233cb", "read": {"kind": "float", "call": "0x005233d6"},
                         "offsets": {"0x18": _store("clutch_max_power", ["0x005233db"])}},
    "TORQUE_SHIFT": {"id": 0x11a, "compare": "0x00523310", "after_range": "0x00523343",
                     "read": {"kind": "float", "call": "0x00523347"},
                     "offsets": {"0x1c": _store("torque_shift", ["0x0052334c"])}},
    "DRIVE_SPLIT": {"id": 0x76, "compare": "0x00523378", "read": {"kind": "float", "call": "0x00523383"},
                    "offsets": {"0x20": _store("drive_split", ["0x00523388"])}},
    "TRANSMISSION_TYPE": {"id": 0x159, "compare": "0x00523354", "read": {"kind": "enum", "call": "0x0052336b"},
                          "enum_table": {"va": "0x0059743c", "site": "0x00523364"},
                          "offsets": {"0x24": _store("transmission_type", ["0x00523370"])}},
    "DIFF_TYPE": {"id": 0x6d, "compare": "0x005232d4", "read": {"kind": "enum", "call": "0x005232eb"},
                  "enum_table": {"va": "0x00597460", "site": "0x005232e4"},
                  "offsets": {"0x28": _store("differential_type", ["0x005232f0"])}},
    "DRIVE_TYPE": {"id": 0x77, "compare": "0x005232cf", "after_range": "0x005232f5",
                   "read": {"kind": "enum", "call": "0x00523303"},
                   "enum_table": {"va": "0x0059744c", "site": "0x005232fc"},
                   "offsets": {"0x2c": _store("drive_type", ["0x00523308"])}},
    "ANTI_WHEELSPIN": {"id": 0xf, "compare": "0x005233ac",
                       "read": {"kind": "float_to_byte", "call": "0x005233b3", "convert": "0x005233b8",
                                "fistp": "0x005233bd", "low_byte": "0x005233c0"},
                       "offsets": {"0x30": _store("anti_wheelspin", ["0x005233c3"], "byte")}},
    "ANTI_WHEELSKID": {"id": 0xe, "compare": "0x0052328e", "after_range": "0x00523390",
                       "read": {"kind": "float_to_byte", "call": "0x00523394", "convert": "0x00523399",
                                "fistp": "0x0052339e", "low_byte": "0x005233a1"},
                       "offsets": {"0x31": _store("anti_wheelskid", ["0x005233a4"], "byte")}},
}
GEARBOX_FLOAT_TO_BYTE_CALL = 0x005352FA
# How each `read` kind's value reaches the record: the reader it calls and the register the store writes.
GEARBOX_READS = {"float": (FLOAT_READER, "st0"), "enum": (ENUM_READER, "eax"), "float_to_byte": (FLOAT_READER, "al")}
GEARBOX_LOADER_SPAN = (0x00523220, 0x00523470)
GEARBOX_RECORD_SIZE = 0x34
GEARBOX_NAME_BYTES = 0x14
# The 0x34-byte payload allocation and the record-creating branch, which reads the name into the payload's first
# 0x14 bytes.
GEARBOX_RECORD = {"allocation": {"size": "0x00523234", "call": "0x00523242", "target": "0x0042ed50"},
                  "node_in_edi": "0x005233fe", "payload_in_edi": "0x0052340a",
                  "name": {"size": "0x00523405", "destination": "0x0052340f", "call": "0x00523411"}}
# INHERIT_TYPE in the gearbox loader and the copy it calls (copy_gearbox_record.asm). The loader reads the parent's
# name into a stack buffer, looks the parent up by it, and calls the copy with the parent in EDX and the record in
# EAX; then it reads the next tag. Unlike the engine loader it stores no parent address: + 0x18 is CLUTCH_MAX_POWER.
# The copy saves EBX and ECX and writes `offsets`, each a load of parent + n into a register followed by a store of
# that register at record (EAX) + n; it leaves the name and padding_32 alone. No demo gearbox declares INHERIT_TYPE.
GEARBOX_COPY = {
    "tag": "INHERIT_TYPE", "id": 0x9c, "compare": "0x00523317",
    "read_name": {"size": "0x0052331e", "buffer": "0x00523323", "call": "0x00523328"},
    "find_parent": {"name": "0x0052332d", "call": "0x00523330", "target": "0x005234b0"},
    "arguments": {"parent_in_edx": "0x00523335", "record_in_eax": "0x00523337"},
    "call": "0x00523339",
    "next_tag": "0x0052333e",
    "span": (0x00523470, 0x005234AB),
    "saves": {"push_ebx": "0x00523470", "push_ecx": "0x00523471", "pop_ecx": "0x005234a8", "pop_ebx": "0x005234a9",
              "ret": "0x005234aa"},
    "offsets": {**{f"0x{offset:x}": "dword" for offset in range(0x14, 0x30, 4)}, "0x30": "byte", "0x31": "byte"},
}
# BRAKDATA.DAT (parse_brakes()): the four tags every demo brake declares.
BRAKE_TAGS = frozenset({"BRAKE_SPEED", "BRAKE_RADIUS", "BRAKE_MAX_FORCE", "ADDITIONAL_BRAKING"})
# Each brake tag the loader at 0x00520820 stores (load_brake_database.asm): its registry ID, the `cmp eax, <id>` that
# finally selects it (and, where a jg after that range compare's jge selects it, the jg) and the payload offsets it
# writes, in the order it reads them. Each offset is one call of FLOAT_READER (`read`) followed by an fstp of ST0 at
# [edi + offset] (`sites`), so a tag reads exactly as many values as it has offsets: BRAKE_RADIUS and BRAKE_MAX_FORCE
# read two, stored first then second. The field names are analyst labels for "the tag's first or second value"; no
# units or meaning are claimed.
BRAKE_FIELD_STORES = {
    "BRAKE_SPEED": {"id": 0x1a, "compare": "0x005208ee", "after_range": "0x00520915",
                    "offsets": {"0x14": _store("brake_speed", ["0x0052091e"], read="0x00520919")}},
    "BRAKE_RADIUS": {"id": 0x19, "compare": "0x005208f3",
                     "offsets": {"0x1c": _store("brake_radius_first", ["0x00520905"], read="0x005208fe"),
                                 "0x20": _store("brake_radius_second", ["0x0052090d"], read="0x00520908")}},
    "BRAKE_MAX_FORCE": {"id": 0x17, "compare": "0x00520889", "after_range": "0x005208d6",
                        "offsets": {"0x28": _store("brake_max_force_first", ["0x005208e1"], read="0x005208da"),
                                    "0x2c": _store("brake_max_force_second", ["0x005208e9"], read="0x005208e4")}},
    "ADDITIONAL_BRAKING": {"id": 0x2, "compare": "0x00520954",
                           "offsets": {"0x30": _store("additional_braking", ["0x00520960"], read="0x0052095b")}},
}
BRAKE_LOADER_SPAN = (0x00520820, 0x005209AE)
BRAKE_RECORD_SIZE = 0x34
BRAKE_NAME_BYTES = 0x14
NEXT_TAG_READER = 0x0042E530
# The brake loader's database: the 0x34-byte payload allocation, the file it opens, where it keeps the database, the
# next-tag read at the head of its tag loop, and the record-creating branch, which allocates a node, links it, moves
# EDI 0x20 past the node header to the payload and reads the name into its first 0x14 bytes.
BRAKE_RECORD = {
    "allocation": {"size": "0x00520834", "call": "0x00520842"},
    "file": {"site": "0x00520862", "va": "0x005817c4", "name": "cars\\brakdata"},
    "database": {"site": "0x00520851", "va": "0x005973c4"},
    "next_tag": {"mode": "0x0052087b", "reader": "0x00520880", "call": "0x00520882"},
    "allocate": "0x005208ac", "node_in_edi": "0x005208b9", "link": "0x005208bb", "payload_in_edi": "0x005208c5",
    "name": {"size": "0x005208c0", "destination": "0x005208ca", "call": "0x005208cc"},
}
# The brake loader's compare tree starts at `head`; every handler jumps back to `next_tag`, the loop head, and any ID
# no compare selects reaches `default`, which keeps nothing: it pushes the tag ID (kept in ECX at `tag_in_ecx`) and
# the message at `message` and reads the next tag.
BRAKE_DISPATCH = {
    "head": "0x00520889", "next_tag": "0x0052087b", "default": "0x0052098a",
    "tag_in_ecx": "0x00520887", "push_tag": "0x0052099b",
    "message": {"site": "0x0052099c", "va": "0x005817fc", "text": "DB_BRAKE: unknown data file tag %d"},
    "default_next_tag": "0x005209a9",
}
# INHERIT_TYPE in the brake loader and the copy it calls (copy_brake_record.asm). As in the gearbox loader it reads the
# parent's name into a stack buffer, looks the parent up with the brake lookup (BRAKE_LOOKUP) and calls the copy with
# the parent in EDX and the record in EAX; it stores no parent address. The copy keeps the record in EBX, moves the
# float at +0x14 (fld/fstp), two 0xc-byte blocks at +0x18 and +0x24 (three dwords each with an F2 movsd, no bytes with
# the F2 movsb) and the dword at +0x30. EAX holds the record until `eax_overwritten`, where block 1 keeps its size in
# EAX, so a move or block whose `record` is EAX must write before it. The copy writes +0x14..+0x33: every stored
# offset, plus BRAKE_COPIED_ONLY, which no tag stores. No demo brake declares INHERIT_TYPE.
_BLOCK_SITES = ("size", "source", "destination", "keep_size", "dword_count", "movsd", "remainder", "remainder_mask",
                "movsb")
BRAKE_COPY = {
    "tag": "INHERIT_TYPE", "id": 0x9c, "compare": "0x00520926",
    "read_name": {"size": "0x0052092d", "buffer": "0x00520932", "call": "0x00520937"},
    "find_parent": {"name": "0x0052093c", "call": "0x0052093f", "target": "0x00520a20"},
    "arguments": {"parent_in_edx": "0x00520944", "record_in_eax": "0x00520946"},
    "call": "0x00520948",
    "next_tag": "0x0052094d",
    "span": (0x005209D0, 0x00520A1D),
    "saves": {"push_ebx": "0x005209d0", "push_ecx": "0x005209d1", "push_esi": "0x005209d2", "push_edi": "0x005209d3",
              "pop_edi": "0x00520a18", "pop_esi": "0x00520a19", "pop_ecx": "0x00520a1a", "pop_ebx": "0x00520a1b",
              "ret": "0x00520a1c"},
    "record_in_ebx": "0x005209d4",
    "eax_overwritten": "0x005209e8",
    "moves": {"0x14": {"register": "st0", "record": "eax", "load": "0x005209d6", "store": "0x005209e4"},
              "0x30": {"register": "eax", "record": "ebx", "load": "0x00520a12", "store": "0x00520a15"}},
    "blocks": {"0x18": {"size": 0xc, "record": "eax",
                        "sites": dict(zip(_BLOCK_SITES, ("0x005209d9", "0x005209de", "0x005209e1", "0x005209e8",
                                                         "0x005209ea", "0x005209ed", "0x005209ef", "0x005209f1",
                                                         "0x005209f4"), strict=True))},
               "0x24": {"size": 0xc, "record": "ebx",
                        "sites": dict(zip(_BLOCK_SITES, ("0x005209f7", "0x005209fc", "0x005209ff", "0x00520a03",
                                                         "0x00520a05", "0x00520a08", "0x00520a0a", "0x00520a0c",
                                                         "0x00520a0f"), strict=True))}},
}
# The dwords the copy moves that no brake tag stores, with their Fr3BrakeRecord field.
BRAKE_COPIED_ONLY = {"0x18": "copied_only_18", "0x24": "copied_only_24"}
# The brake lookup INHERIT_TYPE calls (find_brake_record.asm): LOOKUP_SHAPE over the brake database.
BRAKE_LOOKUP = {"routine": "0x00520a20", "database": "0x005973c4"}
# BODYDATA.DAT (parse_bodies()) and the body loader at 0x0051f8d0 (load_body_database.asm). The loader keeps the
# record it is filling at [ebp - 0x1c] (BODY_RECORD_SLOT) and every handler loads it from there into a register before
# writing, so each store below names that load (`record`) as well as the store. Its compare tree is a range tree like
# the brake loader's; GENERIC_BODY_FLAG, MODEL_CD_FACTOR and OBJECT_3D_SHAPE are selected by the jg at their range
# compare's jge target not jumping (`after_range`).
BODY_LOADER_SPAN = (0x0051F8D0, 0x0052002A)
BODY_RECORD_SIZE = 0x78
# The record-creating branch reads the name into payload + 1 with a 0x14-byte limit; + 0x00 is GENERIC_BODY_FLAG.
BODY_NAME_OFFSET = 1
BODY_NAME_BYTES = 0x14
BODY_RECORD_SLOT = -0x1c
INTEGER_READER = 0x0042E610
STRING_COPY = 0x00401B20
WARNING_CALL = 0x004F9600
# How each store's value reaches the record, by `reader`: a float read with FLOAT_READER and stored from ST0 with fstp,
# or spilled to a stack slot (`spill`), reloaded into EAX (`reload`) and stored from there; the integer reader's low
# byte (AL); the constant `value`; or (`string`) a name of up to 0x14 bytes the string reader reads into a stack buffer,
# which the string copy at 0x00401b20 then copies to the record. Every tag reads exactly one value per store that has a
# reader call (`read`), so the value counts parse_bodies() demands come from these calls: one for GENERIC_BODY_FLAG,
# OPEN_TOP, MODEL_CD_FACTOR, MODEL_DOWNFORCE_FACTOR and OBJECT_3D_SHAPE, two for BUMPER_HEIGHT and three for DIMENSIONS.
# The field names are analyst labels for "the tag's first, second or third value"; no units or meaning are claimed.
BODY_FIELD_STORES = {
    "GENERIC_BODY_FLAG": {"id": 0x90, "compare": "0x0051f99d", "after_range": "0x0051f9d7",
                          "offsets": {"0x00": _store("generic_body_flag", ["0x0051f9e4"], "byte", reader="integer",
                                                     read="0x0051f9df", record="0x0051f9dc")}},
    "OPEN_TOP": {"id": 0xcf, "compare": "0x0051fa9b",
                 "offsets": {"0x1c": _store("open_top", ["0x0051fab1"], "byte", reader="integer", read="0x0051faac",
                                            record="0x0051faa9")}},
    "BUMPER_HEIGHT": {"id": 0x1d, "compare": "0x0051fe2a",
                      "offsets": {"0x30": _store("bumper_height_first", ["0x0051fe3e"], reader="float", read="0x0051fe36",
                                                 record="0x0051fe3b"),
                                  "0x34": _store("bumper_height_second", ["0x0051fe4c"], reader="float",
                                                 read="0x0051fe44", record="0x0051fe49")}},
    "MODEL_CD_FACTOR": {"id": 0xb5, "compare": "0x0051f9e8", "after_range": "0x0051fa31",
                        "offsets": {"0x3c": _store("model_cd_factor", ["0x0051fa3e"], reader="float", read="0x0051fa36",
                                                   record="0x0051fa3b")}},
    "MODEL_DOWNFORCE_FACTOR": {"id": 0xb6, "compare": "0x0051fa4d",
                               "offsets": {"0x40": _store("model_downforce_factor", ["0x0051fa63"], reader="float",
                                                          read="0x0051fa5b", record="0x0051fa60")}},
    "DIMENSIONS": {"id": 0x73, "compare": "0x0051fee2",
                   "offsets": {"0x4c": _store("dimensions_first", ["0x0051ff16"], reader="float", read="0x0051fef1",
                                              record="0x0051feee", spill="0x0051fef9", reload="0x0051ff0c"),
                               "0x50": _store("dimensions_second", ["0x0051ff1f"], reader="float", read="0x0051fefc",
                                              record="0x0051feee", spill="0x0051ff04", reload="0x0051ff19"),
                               "0x54": _store("dimensions_third", ["0x0051ff28"], reader="float", read="0x0051ff07",
                                              record="0x0051feee", spill="0x0051ff1c", reload="0x0051ff22"),
                               "0x58": _store("dimensions_cleared_58", ["0x0051ff0f"], reader="constant", value=0,
                                              record="0x0051feee")},
                   # When all three values are zero but for their sign bits, the handler calls BODY_DIMENSIONS_HELPER
                   # with the record, which rewrites +0x4c..+0x58 from what the record's +0x28 list holds then.
                   "when_zero": {"bits": "0x0051ff25", "tests": ["0x0051ff2b", "0x0051ff37", "0x0051ff44"],
                                 "skips": ["0x0051ff31", "0x0051ff3e", "0x0051ff4b"], "record": "0x0051ff51",
                                 "call": "0x0051ff54"}},
    "OBJECT_3D_SHAPE": {"id": 0xc9, "compare": "0x0051fa46", "after_range": "0x0051fa6b",
                        "offsets": {"0x5c": _store("object_3d_shape", ["0x0051fa91"], "name", reader="string",
                                                   read="0x0051fa7b", record="0x0051fa80", size="0x0051fa6d",
                                                   buffer="0x0051fa72", source="0x0051fa83",
                                                   destination="0x0051fa8e")}},
}
# Store widths in bytes; "name" is the 0x14-byte name OBJECT_3D_SHAPE copies.
BODY_WIDTHS = {"byte": 1, "dword": 4, "name": 0x14}
# The body tags the loader dispatches to a handler that builds a list element rather than storing a field: each with
# its compare, the jump that selects it, the first instruction of its handler, how many times the handler calls each
# reader (FLOAT_READER, ENUM_READER, NEXT_TAG_READER), and the record offsets it writes, each after loading the record
# from BODY_RECORD_SLOT. The element layout is left to the next slice, so only the dispatch, the reader counts and the
# record writes are byte-checked here. AEROFOIL's handler reads the next five tags itself (its nested :TYPE and four
# :POSITION lines) without comparing their IDs, so neither reaches the main dispatch.
BODY_DISPATCH_ONLY = {
    "MASS": {"id": 0xa8, "compare": "0x0051fab9", "select": "0x0051fabe", "handler": "0x0051fac4",
             "reads": {"enum": 1, "float": 4}, "first_read": "0x0051faf8",
             "record_writes": {"0x20": {"field": "mass_list", "record": "0x0051fb4d", "site": "0x0051fb50"},
                               "0x44": {"field": "mass_accumulator_44", "record": "0x0051fb4d", "site": "0x0051fb59"}}},
    "COLLISION_SPHERE": {"id": 0x61, "compare": "0x0051fe25", "after_range": "0x0051fe54", "handler": "0x0051fe5a",
                         "reads": {"float": 4},
                         "record_writes": {"0x28": {"field": "collision_sphere_list", "record": "0x00520018",
                                                    "site": "0x0052001b"}}},
    "AEROFOIL": {"id": 0x3, "compare": "0x0051f9a4", "after_range": "0x0051fb61", "handler": "0x0051fb67",
                 "reads": {"next_tag": 5, "enum": 1, "float": 12}, "first_read": "0x0051fb9a",
                 "second_read": "0x0051fba7",
                 "record_writes": {"0x24": {"field": "aerofoil_list", "record": "0x0051fe1a", "site": "0x0051fe1d"}}},
}
# The block AEROFOIL opens in BODYDATA.DAT, in the order its handler reads it: one :TYPE word (the enum read after the
# first next-tag read) and four :POSITION lines of three numbers each (a next-tag read and three float reads apiece).
AEROFOIL_BLOCK = (("TYPE", "word", 1), ("POSITION", "numbers", 3), ("POSITION", "numbers", 3),
                  ("POSITION", "numbers", 3), ("POSITION", "numbers", 3))
# The BODYDATA.DAT words that are not dispatched fields: :TYPE and :END reach the record-creating and closing branches
# (IDs -0xe and -0xb, below) and INHERIT_TYPE the copy.
BODY_STRUCTURAL_TAGS = frozenset({"TYPE", "INHERIT_TYPE", "END"})
# The body loader's database, its tag loop and its record-creating branch, which allocates and links a node, keeps
# the payload (node + 0x20) in ECX and at BODY_RECORD_SLOT, reads the name into payload + 1 and writes `initial`.
BODY_RECORD = {
    "allocation": {"size": "0x0051f944", "call": "0x0051f94e"},
    "file": {"site": "0x0051f95d", "va": "0x005816bc", "name": "cars\\bodydata"},
    "database": {"site": "0x0051f962", "va": "0x005973b0"},
    "reader": "0x0051f97c",
    "next_tag": {"mode": "0x0051f98e", "reader": "0x0051f993", "call": "0x0051f996"},
    "type": {"id": -0xe, "compare": "0x0051f9ad", "after_range": "0x0051ff5e"},
    "end": {"id": -0xb, "compare": "0x0051ffdd"},
    "allocate": "0x0051ff6c", "node_in_ecx": "0x0051ff79", "link": "0x0051ff7b", "payload_in_ecx": "0x0051ff85",
    "kept": "0x0051ff8b",
    "name": {"size": "0x0051ff80", "destination": "0x0051ff8e", "call": "0x0051ff91"},
    "initial": {"0x44": {"field": "mass_accumulator_44", "width": 4, "sites": ["0x0051ff99"]},
                "0x48": {"field": "initial_48", "width": 4, "sites": ["0x0051ffac"]},
                "0x70": {"field": "flags_70", "width": 4,
                         "sites": ["0x0051ffa3", "0x0051ffb6", "0x0051ffbe", "0x0051ffc6", "0x0051ffd5"]}},
    "record_in_edx": "0x0051ffc4",
}
# The body loader's compare tree starts at `head`; every handler jumps back to `next_tag`, and any ID no compare
# selects reaches `default`, which pushes the tag ID (kept in ESI) with the message and reads the next tag.
BODY_DISPATCH = {
    "head": "0x0051f99d", "next_tag": "0x0051f98e", "default": "0x0051f9b6",
    "tag_in_esi": "0x0051f99b", "push_tag": "0x0051f9c7",
    "message": {"site": "0x0051f9c8", "va": "0x005816f0", "text": "DB_BODY: unknown data file tag %d"},
    "default_next_tag": "0x0051f9d5",
}
# INHERIT_TYPE in the body loader and the copy it calls (copy_body_record.asm). The loader reads the parent's name into
# a stack buffer, looks the parent up (BODY_LOOKUP), keeps it in ECX, calls the copy with the parent in EDX and the
# record in EAX, and then stores the parent at record + 0x18. The copy saves ECX, so the parent survives it. It keeps
# the record at [ebp - 0x18] and the parent at [ebp - 0x14] and reloads them before each move. It writes:
#  * `list`: only when the record's + 0x24 is 0 and the parent's is not, a copy of the parent's + 0x24 list, linked at
#    record + 0x24 (AEROFOIL's list: left to the next slice);
#  * `moves`: a load of parent + n and a store at record + n;
#  * `block`: 0xc bytes from parent + 0x2c with an F2 movsd and movsb, as the brake copy does;
#  * `factors`: MODEL_CD_FACTOR and MODEL_DOWNFORCE_FACTOR, each after a check that calls WARNING_CALL with its message
#    when the record's value is above 0.0 (`fldz`, `fcomp` of the record's value, `jae` past the warning), and then a
#    store of the parent's value whether or not it warned;
#  * `shape`: OBJECT_3D_SHAPE's name, copied from the parent with the string copy only when the record's name at + 0x5c
#    is empty (`repne scasb` length 0).
# It never writes + 0x00 (GENERIC_BODY_FLAG), + 0x20, + 0x28 or + 0x44.
BODY_COPY = {
    "tag": "INHERIT_TYPE", "id": 0x9c, "compare": "0x0051f9ef", "after_range": "0x0051f9f6",
    "read_name": {"size": "0x0051f9fc", "buffer": "0x0051fa01", "call": "0x0051fa0a"},
    "find_parent": {"name": "0x0051fa0f", "call": "0x0051fa15", "target": "0x005202b0"},
    "arguments": {"parent_in_ecx": "0x0051fa1a", "parent_in_edx": "0x0051fa1c", "record_in_eax": "0x0051fa1e"},
    "call": "0x0051fa21",
    "parent_store": {"offset": "0x18", "field": "inherited_address", "record": "0x0051fa26", "site": "0x0051fa29"},
    "next_tag": "0x0051fa2c",
    "span": (0x00520090, 0x005202AD),
    "saves": {"push_ebx": "0x00520093", "push_ecx": "0x00520094", "push_esi": "0x00520095", "push_edi": "0x00520096",
              "pop_ecx": ["0x0052028e", "0x005202a9"]},
    "kept": {"record": "0x0052009a", "parent": "0x0052009d"},
    "list": {"offset": "0x24", "test": "0x005200a0", "skip": "0x005200a4", "parent_list": "0x005200ad",
             "parent_empty": "0x005200b2", "store": "0x0052019c"},
    "moves": {"0x1c": {"width": "byte", "parent": "0x005201aa", "record": "0x005201ad", "load": "0x005201bb",
                       "store": "0x005201c1"},
              "0x70": {"width": "dword", "parent": "0x0052024f", "record": "0x00520252", "load": "0x00520255",
                       "store": "0x0052025b"},
              "0x4c": {"width": "dword", "parent": "0x0052025e", "record": "0x00520252", "load": "0x00520263",
                       "store": "0x00520266"},
              "0x50": {"width": "dword", "parent": "0x0052025e", "record": "0x00520252", "load": "0x00520269",
                       "store": "0x0052026c"},
              "0x54": {"width": "dword", "parent": "0x0052025e", "record": "0x00520252", "load": "0x0052026f",
                       "store": "0x00520272"},
              "0x58": {"width": "dword", "parent": "0x0052025e", "record": "0x00520252", "load": "0x00520275",
                       "store": "0x00520278"}},
    "block": {"offset": "0x2c", "size": 0xc, "parent": "0x005201b0", "record": "0x005201ad",
              "sites": {"size": "0x005201b3", "source": "0x005201b8", "destination": "0x005201be",
                        "save_edi": "0x005201c4", "keep_size": "0x005201c5", "dword_count": "0x005201c7",
                        "movsd": "0x005201ca", "remainder": "0x005201cc", "remainder_mask": "0x005201ce",
                        "movsb": "0x005201d1", "restore_edi": "0x005201d3"}},
    "factors": {
        "MODEL_CD_FACTOR": {
            "offset": "0x3c",
            "check": {"record": "0x005201ad", "zero": "0x005201d4", "compare": "0x005201d6", "status": "0x005201d9",
                      "flags": "0x005201db", "skip": "0x005201dc"},
            "warning": {"parent": "0x005201de", "new": "0x005201e4", "record": "0x005201ad", "current": "0x005201f0",
                        "name": "0x005201ed", "push_name": "0x005201f6", "call": "0x005201fc",
                        "message": {"site": "0x005201f7", "va": "0x00581718",
                                    "text": "Possibly overwriting %s Cd factor when inheriting. Current value %f, "
                                            "new %f"}},
            "copy": {"parent": "0x00520204", "load": "0x00520207", "record": "0x0052020a", "store": "0x00520211"}},
        "MODEL_DOWNFORCE_FACTOR": {
            "offset": "0x40",
            "check": {"record": "0x0052020a", "zero": "0x0052020d", "compare": "0x00520214", "status": "0x00520217",
                      "flags": "0x00520219", "skip": "0x0052021a"},
            "warning": {"parent": "0x0052021c", "new": "0x00520222", "record": "0x00520228", "current": "0x0052022e",
                        "name": "0x00520231", "push_name": "0x00520235", "call": "0x0052023b",
                        "message": {"site": "0x00520236", "va": "0x00581764",
                                    "text": "Possibly overwriting %s Df factor when inheriting. Current value %f, "
                                            "new %f"}},
            "copy": {"parent": "0x00520243", "load": "0x00520246", "record": "0x00520249", "store": "0x0052024c"}}},
    "shape": {"offset": "0x5c", "record": "0x00520252", "destination": "0x00520258", "scan_from": "0x00520261",
              "scan": {"clear": "0x0052027b", "limit": "0x0052027d", "nul": "0x0052027e", "scasb": "0x00520280",
                       "not": "0x00520282", "length": "0x00520284", "test": "0x00520285"},
              "when_empty": "0x00520287", "parent": "0x00520292", "destination_in_eax": "0x0052029a",
              "source": "0x0052029c", "call": "0x0052029f"},
}
# The dword the copy moves that no body tag stores, with its Fr3BodyRecord field (+0x70 is BODY_RECORD's `initial`).
BODY_COPIED_ONLY = {"0x2c": "copied_only_2c"}
# The body lookup INHERIT_TYPE calls (find_body_record.asm): the engine, gearbox and tyre lookup's walk, but it keeps the
# name in EBX and the payload in ESI and compares the name at payload + 1, by relative address.
BODY_LOOKUP = {"routine": "0x005202b0", "database": "0x005973b0", "span": (0x005202B0, 0x005202E8)}
BODY_LOOKUP_SHAPE = {0x04: "89c3", 0x06: "DATABASE", 0x0b: "8b4810", 0x12: "8d7120", 0x15: "89da", 0x17: "8d4121",
                     0x1a: "COMPARE", 0x1f: "85c0", 0x21: "740e", 0x23: "8b4910", 0x28: "75e8", 0x2a: "31c0",
                     0x31: "89f0"}
# The routine DIMENSIONS calls when its three values are zero (derive_body_dimensions.asm): it keeps the record in EBX,
# walks the record's + 0x28 list (COLLISION_SPHERE's) and writes + 0x4c, + 0x50, + 0x54 and + 0x58 (0) and nothing else
# in the record. What it computes is left to the next slice.
BODY_DIMENSIONS_HELPER = {"span": (0x005206F0, 0x00520815), "record_in_ebx": "0x005206f9",
                          "list": {"site": "0x0052070f", "offset": "0x28"},
                          "stores": {"0x58": "0x005207d9", "0x4c": "0x005207fc", "0x50": "0x00520805",
                                     "0x54": "0x0052080b"}}
# The readers whose callers keep the record in EDX across the call save and restore EDX on every return path.
READERS_KEEP_EDX = {"integer reader": {"routine": INTEGER_READER, "push": "0x0042e612",
                                       "pops": ["0x0042e62f", "0x0042e65e", "0x0042e66e"]},
                    "float reader": {"routine": FLOAT_READER, "push": "0x0042e685",
                                     "pops": ["0x0042e6ab", "0x0042e6de", "0x0042e6f3"]}}
# The string copy at 0x00401b20 (copy_string.asm): it copies bytes from EBX to EAX up to and including the first NUL
# and ignores EDX, so OBJECT_3D_SHAPE writes at most the 0x14 bytes the string reader filled. By relative address.
STRING_COPY_SHAPE = {0x02: "89de", 0x04: "89c7", 0x07: "8a06", 0x09: "8807", 0x0b: "3c00", 0x0d: "7410",
                     0x0f: "8a4601", 0x15: "884701", 0x1b: "3c00", 0x1d: "75e8"}
# The demo's BODYDATA.DAT: 72 records, 50 of them inheriting and 12 AEROFOIL blocks; no record declares
# MODEL_CD_FACTOR or MODEL_DOWNFORCE_FACTOR before its INHERIT_TYPE, so the copy never warns, and only POWERSTROKE
# declares a copied field (DIMENSIONS) before it, which the copy overwrites. It uses these tags.
BODY_DEMO_COUNTS = {"records": 72, "inheritances": 50, "aerofoils": 12}
BODY_DEMO_WARNINGS = []
BODY_DEMO_OVERWRITTEN = [("POWERSTROKE", "DIMENSIONS")]
BODY_DEMO_TAGS = frozenset({"GENERIC_BODY_FLAG", "OPEN_TOP", "OBJECT_3D_SHAPE", "MODEL_CD_FACTOR",
                            "MODEL_DOWNFORCE_FACTOR", "BUMPER_HEIGHT", "DIMENSIONS", "MASS", "COLLISION_SPHERE",
                            "AEROFOIL", "INHERIT_TYPE"})
# CARDATA.DAT (parse_cars()): records start with :CAR_TYPE, whose name the loader reads into 0x20 bytes at payload + 3;
# CAR_PERFORMANCE and VALID_LIVERY repeat within a record and every occurrence is kept.
CAR_RECORD_TAG = "CAR_TYPE"
CAR_REPEATABLE_TAGS = frozenset({"CAR_PERFORMANCE", "VALID_LIVERY"})
CAR_RECORD_SIZE = 0x1bc
CAR_NAME_OFFSET = 3
CAR_NAME_BYTES = 0x20
# The car loader reads each reference name into a 0x40-byte stack buffer before looking it up.
CAR_REFERENCE_NAME_BYTES = 0x40
CAR_LOADER_SPAN = (0x00520A60, 0x005211F5)
RECORD_ALLOCATOR = 0x0042EED0
RECORD_LINK = 0x0042EFD0
RECORD_LINK_SPAN = (0x0042EFD0, 0x0042F005)
CREATE_DATABASE = 0x0042ED50
STRING_COMPARE = 0x00534980
STRING_COMPARE_SPAN = (0x00534980, 0x005349BB)
# The case-folding compare at 0x00534980 (compare_names_ignoring_case.asm): tests both characters against 'A'..'Z',
# adds 0x20 to lower-case them, compares them, and returns first minus second.
STRING_COMPARE_SHAPE = {0x07: "3c41", 0x0b: "3c5a", 0x0f: "0420", 0x11: "80fc41", 0x16: "80fc5a",
                        0x1b: "80c420", 0x1e: "38e0", 0x35: "29c2"}
# The car loader's database: the 0x1bc-byte payload allocation, the file it opens, where it keeps the database, and the
# :CAR_TYPE branch, selected by `select` (see CAR_REFERENCE_STORES), that allocates a node, links it with 0x0042efd0
# (which saves and restores ECX, so ECX still holds the node), points ESI at its payload and reads the name into
# payload + 3. `link` holds the link routine's ECX save and restores and its stores of the next-node pointers: the
# database's first record at database + 0x10 and each node's next at node + 0x10, the list each lookup walks.
CAR_RECORD = {
    "allocation": {"size": "0x00520a75", "call": "0x00520a8d"},
    "file": {"site": "0x00520a9c", "va": "0x00581884", "name": "cars\\cardata"},
    "database": {"site": "0x00520aa1", "va": "0x005973c8"},
    "select": [{"compare": "0x00520db1"}, {"jump": "0x00520db4", "taken": False}],
    "handler": "0x00520dba",
    "allocate": "0x00520dc6", "node_in_ecx": "0x00520dd4", "link": "0x00520dd6", "payload_in_esi": "0x00520de1",
    "name": {"size": "0x00520de4", "destination": "0x00520de9", "call": "0x00520df0"},
    "next_tag": {"mode": "0x00520ac4", "reader": "0x00520ac9", "call": "0x00520acb"},
}
RECORD_LINK_SITES = {"push_ecx": "0x0042efd0", "pop_ecx": ["0x0042efeb", "0x0042f003"],
                     "first": {"node_next": "0x0042efe2", "database_first": "0x0042efe5"},
                     "after": {"previous_next": "0x0042eff0", "node_next": "0x0042effd"}}
# Each car tag the loader resolves to another database's record (load_car_database.asm): its registry ID, the dispatch
# path that selects its handler, the name read into the 0x40-byte buffer at EBP - 0x64, the lookup it calls with that
# buffer and the car payload offset (ESI + offset) where it stores the record the lookup returns. `select` is the
# path, in order, from a `cmp eax, <imm>` through the conditional jumps that read its flags, each taken or not, to
# the handler; car_evidence_problems() derives from it the only tag ID that reaches the handler. CAR_FRONT_TYRE_TYPE
# has no compare of its own: it is the ID above 0x42 and below 0x44. CAR_BRAKE_TYPE alone tests what its lookup
# returned: `missing` holds the instructions that follow the store, a jne back to the head of the tag loop
# (CAR_RECORD's next_tag) when the lookup returned a record and, when it returned 0, a call of 0x0040a580 with EDX,
# EAX (a string) and EBX = 0, a call of 0x0040a640 with the name buffer and a second string pushed, and a jump back
# to the head of the tag loop. Only those instructions and the strings' bytes are claimed, not what the two calls do.
CAR_REFERENCE_STORES = {
    "CAR_ENGINE_TYPE": {
        "id": 0x42, "database": "engines",
        "select": [{"compare": "0x00520e95"}, {"jump": "0x00520e98", "taken": True},
                   {"jump": "0x00520eb5", "taken": False}],
        "read": {"size": "0x00520eb7", "buffer": "0x00520ebc", "call": "0x00520ec1"},
        "lookup": {"name": "0x00520ec6", "call": "0x00520ec9", "target": "0x00522d70"},
        "offset": "0x1a8", "store": "0x00520ece"},
    "CAR_FRONT_TYRE_TYPE": {
        "id": 0x43, "database": "tyres",
        "select": [{"compare": "0x00520e95"}, {"jump": "0x00520e98", "taken": True},
                   {"jump": "0x00520eb5", "taken": True}, {"compare": "0x00520f04"},
                   {"jump": "0x00520f07", "taken": False}],
        "read": {"size": "0x00520f09", "buffer": "0x00520f0e", "call": "0x00520f13"},
        "lookup": {"name": "0x00520f18", "call": "0x00520f1b", "target": "0x005240e0"},
        "offset": "0x1b4", "store": "0x00520f20"},
    "CAR_GEARBOX_TYPE": {
        "id": 0x44, "database": "gearboxes",
        "select": [{"compare": "0x00520f04"}, {"jump": "0x00520f07", "taken": True},
                   {"jump": "0x00520f56", "taken": False}],
        "read": {"size": "0x00520f58", "buffer": "0x00520f5d", "call": "0x00520f62"},
        "lookup": {"name": "0x00520f67", "call": "0x00520f6a", "target": "0x005234b0"},
        "offset": "0x1ac", "store": "0x00520f6f"},
    "CAR_BACK_TYRE_TYPE": {
        "id": 0x3b, "database": "tyres",
        "select": [{"compare": "0x0052102e"}, {"jump": "0x00521031", "taken": True},
                   {"jump": "0x00521093", "taken": False}],
        "read": {"size": "0x00521095", "buffer": "0x0052109a", "call": "0x0052109f"},
        "lookup": {"name": "0x005210a4", "call": "0x005210a7", "target": "0x005240e0"},
        "offset": "0x1b8", "store": "0x005210ac"},
    "CAR_BRAKE_TYPE": {
        "id": 0x3e, "database": "brakes",
        "select": [{"compare": "0x00520ad7"}, {"jump": "0x00520ada", "taken": True},
                   {"jump": "0x00520e46", "taken": False}],
        "read": {"size": "0x00520e48", "buffer": "0x00520e4d", "call": "0x00520e52"},
        "lookup": {"name": "0x00520e57", "call": "0x00520e5a", "target": "0x00520a20"},
        "offset": "0x198", "store": "0x00520e5f",
        "missing": {
            "test": "0x00520e65", "found": "0x00520e67",
            "edx": {"site": "0x00520e6d", "value": 0x127},
            "file": {"site": "0x00520e72", "va": "0x00581894", "text": "\\fr3_demo\\source\\database\\db_car.c"},
            "ebx_zero": "0x00520e77", "first_call": {"site": "0x00520e79", "target": "0x0040a580"},
            "name": "0x00520e7e", "push_name": "0x00520e81",
            "message": {"site": "0x00520e82", "va": "0x00581954", "text": "Can't find %s brake data"},
            "push_message": "0x00520e87", "second_call": {"site": "0x00520e88", "target": "0x0040a640"},
            "pop": "0x00520e8d", "next_tag": "0x00520e90"}},
}
# The databases the car references resolve into, which write_databases() parses for cars.json.
CAR_REFERENCE_DATABASES = tuple(dict.fromkeys(entry["database"] for entry in CAR_REFERENCE_STORES.values()))
# The databases the research pages show records of, and the references into them that the pages iterate: the cars
# page and the record pages read CAR_PAGED_REFERENCES. Compare records and the entrance answers compare the engine,
# gearbox and tyre records only (scripts/research_answers.py's SHARED_REFERENCES).
CAR_PAGED_DATABASES = ("engines", "gearboxes", "tyres", "brakes")
CAR_PAGED_REFERENCES = {tag: entry for tag, entry in CAR_REFERENCE_STORES.items()
                        if entry["database"] in CAR_PAGED_DATABASES}
# The lookup each referenced database is searched with, the global where its loader keeps the database (`created`,
# the store of the database creation result) and where that loader reads a record's 0x14-byte name: `payload`
# advances the node register by 0x20 to the payload, which `destination` passes to the string reader, so the name is
# at payload + 0, the address each lookup compares.
CAR_LOOKUPS = {
    "engines": {"routine": "0x00522d70", "database": "0x00597418", "created": "0x00522821", "loader": "engine loader",
                "name": {"size": "0x00522c0a", "payload": "0x00522c0f", "destination": "0x00522c14", "call": "0x00522c16"}},
    "gearboxes": {"routine": "0x005234b0", "database": "0x00597474", "created": "0x00523251", "loader": "gearbox loader",
                  "name": {"size": "0x00523405", "payload": "0x0052340a", "destination": "0x0052340f",
                           "call": "0x00523411"}},
    "tyres": {"routine": "0x005240e0", "database": "0x0059747c", "created": "0x00523851", "loader": "tyre loader",
              "name": {"size": "0x005238dc", "payload": "0x005238e1", "destination": "0x005238e7", "call": "0x005238ec"}},
    # BRAKE_LOOKUP and BRAKE_RECORD's database store and name read.
    "brakes": {"routine": BRAKE_LOOKUP["routine"], "database": BRAKE_LOOKUP["database"],
               "created": BRAKE_RECORD["database"]["site"], "loader": "brake loader",
               "name": {"size": BRAKE_RECORD["name"]["size"], "payload": BRAKE_RECORD["payload_in_edi"],
                        "destination": BRAKE_RECORD["name"]["destination"], "call": BRAKE_RECORD["name"]["call"]}},
}
# The four lookups share one shape (find_tyre_record.asm, find_brake_record.asm, and the same code at 0x00522d70 in
# copy_engine_record.asm and 0x005234b0 in copy_gearbox_record.asm): {offset from the routine: bytes}, with DATABASE
# and COMPARE standing for the `mov eax, [database]` and the call of the string compare. It keeps the name in ESI,
# walks the record list from database + 0x10 through each node's + 0x10, compares the payload (node + 0x20) with the
# name, ignoring case, and returns the first matching payload, or 0.
LOOKUP_SHAPE = {0x04: "89c6", 0x06: "DATABASE", 0x0b: "8b4810", 0x12: "8d5920", 0x15: "89f2", 0x17: "89d8",
                0x19: "COMPARE", 0x1e: "85c0", 0x20: "740e", 0x22: "8b4910", 0x27: "75e9", 0x29: "31c0", 0x30: "89d8"}
LOOKUP_SIZE = 0x37
# How many distinct records the 55 demo cars reference through each tag.
CAR_REFERENCE_TARGETS = {"CAR_ENGINE_TYPE": 52, "CAR_FRONT_TYRE_TYPE": 53, "CAR_GEARBOX_TYPE": 14, "CAR_BACK_TYRE_TYPE": 53,
                         "CAR_BRAKE_TYPE": 12}
CAR_PERFORMANCE_ENTRIES = 6
BYTE_CHECKED = "resolved by the loader's lookup (byte-checked)"
DECLARED = "declared by name"
REPO_ROOT = Path(__file__).resolve().parents[1]


class TextDatabaseError(ValueError):
    def __init__(self, line, message):
        super().__init__(f"line {line}: {message}" if line else message)
        self.line = line


def number(token, line):
    try:
        if INTEGER.match(token):
            return int(token)
        if DECIMAL.match(token):
            parsed = float(token)
            if math.isfinite(parsed):
                return parsed
    except ValueError:  # Integers beyond Python's digit limit.
        pass
    raise TextDatabaseError(line, f"unparsable number {token!r}")


def value(token, line, word=WORD):
    if INTEGER.match(token) or DECIMAL.match(token):
        return number(token, line)
    if word.match(token):
        return token
    raise TextDatabaseError(line, f"unparsable value {token!r}")


def lines_of(text):
    if isinstance(text, (bytes, bytearray)):
        if len(text) > MAX_TEXT_BYTES:
            raise TextDatabaseError(None, f"input exceeds {MAX_TEXT_BYTES} bytes")
        try:
            text = bytes(text).decode("ascii")
        except UnicodeDecodeError as error:
            raise TextDatabaseError(text.count(b"\n", 0, error.start) + 1, "non-ASCII byte") from None
    elif len(text) > MAX_TEXT_BYTES:
        raise TextDatabaseError(None, f"input exceeds {MAX_TEXT_BYTES} bytes")
    for number_, line in enumerate(text.split("\n"), 1):
        if line.endswith("\r"):
            line = line[:-1]
        if not line.isascii():
            raise TextDatabaseError(number_, "non-ASCII character")
        if CONTROL.search(line):
            raise TextDatabaseError(number_, "control character")
        yield number_, line.split("//", 1)[0].split()


def sound_info_tag(entry, expect, tag, values, line):
    """Apply one tag inside an open :SOUND_INFO entry; return the next expectation."""
    if expect == "rows":
        raise TextDatabaseError(line, f":SOUND_INFO entry from line {entry['line']} has {len(entry['rows'])} rows, "
                                      f":VALUE says {entry['value_count']}")
    if tag != expect:
        raise TextDatabaseError(line, f":SOUND_INFO entry from line {entry['line']} expects :{expect} here, not :{tag}")
    if len(values) != 1:
        raise TextDatabaseError(line, f":{tag} in a :SOUND_INFO entry needs exactly one value")
    if tag == "TYPE":
        if not WORD.match(values[0]):
            raise TextDatabaseError(line, f"unparsable sample type {values[0]!r}")
        entry["type"] = values[0]
        return "VALUE"
    if tag == "VALUE":
        if not INTEGER.match(values[0]) or number(values[0], line) < 1:
            raise TextDatabaseError(line, f":VALUE needs a positive integer row count, not {values[0]!r}")
        entry["value_count"] = number(values[0], line)
        return "rows"
    entry["start_rpm"] = number(values[0], line)
    return None


def parse(text, known_tags, sound_info=False, record_tag="TYPE", name_bytes=NAME_FIELD_BYTES, repeatable=frozenset(),
          blocks=True, name_tags=frozenset(), word=WORD):
    """Return the records of one text database in file order.

    sound_info=True accepts the tyre database's nested :SOUND_INFO entries. record_tag is the tag that starts a record
    and name_bytes the name field its name must fit, NUL included. Each tag in `repeatable` may appear any number of
    times in a record: every occurrence is kept, in file order, in the record's `repeated` lists instead of `fields`.
    blocks=False refuses a tag with no inline values and any line that does not start with a tag, so nothing opens a
    block or lands in `untagged`. Each tag in name_tags takes exactly one record name (letters, digits and
    underscores, so `46_CONVERTIBLE` too), kept as written. `word` is the pattern another value that is not a number
    must match to be kept as a string.
    """
    records = []
    names = set()
    record = None
    block = None
    entry = None
    expect = None
    closed_entry = False
    ended = None
    last = 0
    for line, tokens in lines_of(text):
        last = line
        if not tokens:
            continue
        if ended:
            raise TextDatabaseError(line, f"content after :END on line {ended}")
        head = tokens[0]
        if not head.startswith(":"):
            if entry is not None:
                if expect != "rows":
                    raise TextDatabaseError(line, f"row in the :SOUND_INFO entry from line {entry['line']} "
                                                  + ("before :VALUE" if expect != "START_RPM" else
                                                     f"beyond its :VALUE {entry['value_count']}"))
                row = [number(token, line) for token in tokens]
                if len(row) != 2:
                    raise TextDatabaseError(line, f"sound row has {len(row)} columns, needs an index and a value")
                entry["rows"].append(row)
                if len(entry["rows"]) == entry["value_count"]:
                    expect = "START_RPM"
                continue
            if record is None:
                raise TextDatabaseError(line, f"content before the first :{record_tag}")
            if block is None:
                if not blocks:
                    raise TextDatabaseError(line, "line does not start with a :TAG")
                if head in known_tags:
                    record["untagged"].append({"line": line, "tokens": tokens})
                    continue
                raise TextDatabaseError(line, "continuation row with no open tag")
            row = [number(token, line) for token in tokens]
            rows = block["rows"]
            if rows and len(row) != len(rows[0]):
                raise TextDatabaseError(line, f"row has {len(row)} columns, block has {len(rows[0])}")
            rows.append(row)
            continue
        if block is not None and not block["rows"]:
            raise TextDatabaseError(block["line"], "tag has neither values nor rows")
        block = None
        tag, values = head[1:], tokens[1:]
        if entry is not None:
            expect = sound_info_tag(entry, expect, tag, values, line)
            if tag == "TYPE":
                if any(other is not entry and other["type"] == entry["type"] for other in record["sound_info"]):
                    raise TextDatabaseError(line, f"duplicate sample type {entry['type']!r} in record {record['type']!r}")
            if expect is None:
                entry = None
                closed_entry = True
            continue
        after_entry, closed_entry = closed_entry, False
        if tag == record_tag:
            if len(values) != 1:
                raise TextDatabaseError(line, f":{record_tag} needs exactly one name")
            name = values[0]
            if not NAME.match(name):
                raise TextDatabaseError(line, f"record name {name!r} has characters other than A-Z, a-z, 0-9 and _")
            if len(name.encode("ascii")) >= name_bytes:
                raise TextDatabaseError(line, f"record name {name!r} does not fit char[{name_bytes}]")
            if name in names:
                raise TextDatabaseError(line, f"duplicate record name {name!r}")
            record = {"type": name, "line": line, "fields": {}, "untagged": []}
            if repeatable:
                record["repeated"] = {tag: [] for tag in sorted(repeatable)}
            if sound_info:
                record["sound_info"] = []
            records.append(record)
            names.add(name)
            continue
        if tag == "END":
            if values:
                raise TextDatabaseError(line, ":END takes no values")
            ended = line
            continue
        if record is None:
            raise TextDatabaseError(line, f"content before the first :{record_tag}")
        if sound_info and tag == "SOUND_INFO":
            if values:
                raise TextDatabaseError(line, ":SOUND_INFO takes no inline values")
            entry = {"line": line, "type": None, "value_count": None, "rows": [], "start_rpm": None}
            expect = "TYPE"
            record["sound_info"].append(entry)
            continue
        if sound_info and tag == "START_RPM" and after_entry:
            raise TextDatabaseError(line, "duplicate :START_RPM after the :SOUND_INFO entry it closed")
        if sound_info and tag in ("VALUE", "START_RPM"):
            raise TextDatabaseError(line, f":{tag} outside a :SOUND_INFO entry")
        if tag not in known_tags:
            raise TextDatabaseError(line, f"unknown tag {tag!r}")
        if not values and not blocks:
            raise TextDatabaseError(line, f":{tag} has no value")
        if tag in repeatable:
            record["repeated"][tag].append({"line": line, "values": [value(token, line, word) for token in values]})
            continue
        if tag in record["fields"]:
            raise TextDatabaseError(line, f"duplicate tag {tag!r} in record {record['type']!r}")
        if tag == "INHERIT_TYPE":
            if len(values) != 1:
                raise TextDatabaseError(line, ":INHERIT_TYPE needs exactly one name")
            if values[0] not in names or values[0] == record["type"]:
                raise TextDatabaseError(line, f"inherits {values[0]!r}, which is not an earlier record")
            parsed = list(values)
        elif tag in name_tags:
            if len(values) != 1 or not NAME.match(values[0]):
                raise TextDatabaseError(line, f":{tag} needs exactly one name of A-Z, a-z, 0-9 and _")
            parsed = list(values)
        else:
            parsed = [value(token, line, word) for token in values]
        field = {"line": line, "values": parsed, "rows": []}
        record["fields"][tag] = field
        if not parsed:
            block = field
    if block is not None and not block["rows"]:
        raise TextDatabaseError(block["line"], "tag has neither values nor rows")
    if entry is not None:
        raise TextDatabaseError(last, f"file ends inside the :SOUND_INFO entry from line {entry['line']}")
    if not ended:
        raise TextDatabaseError(last, "missing :END")
    return records


def has_local_table(record, table):
    if table == "sound_info":
        return bool(record["sound_info"])
    return table in record["fields"]


def table_line(record, table):
    """Return the line on which a record declares a table: its tag, or its first :SOUND_INFO."""
    if table == "sound_info":
        return record["sound_info"][0]["line"]
    return record["fields"][table]["line"]


def table_path(record, table, by_name, limit):
    """Return the record names the accessor visits for one table, from the record to its source."""
    path = [record["type"]]
    current = record
    # parse() only accepts an INHERIT_TYPE naming an earlier record, so no chain loops.
    for _ in range(limit):
        if has_local_table(current, table):
            return path
        inherit = current["fields"].get("INHERIT_TYPE")
        if inherit is None:
            raise TextDatabaseError(record["line"], f"tyre {record['type']!r} has no {table} table, "
                                                    f"and its INHERIT_TYPE chain ends at {current['type']!r}")
        parent = inherit["values"][0]
        if parent not in by_name:
            raise TextDatabaseError(inherit["line"], f"{current['type']!r} inherits unknown record {parent!r}")
        current = by_name[parent]
        path.append(parent)
    raise TextDatabaseError(record["line"], f"INHERIT_TYPE chain of tyre {record['type']!r} "
                                            f"does not end within {limit} records")


def tyre_table_paths(records):
    by_name = {record["type"]: record for record in records}
    return {record["type"]: {table: table_path(record, table, by_name, len(records)) for table in RESOLVED_TYRE_TABLES}
            for record in records}


def resolve_tyre_tables(records):
    """Return, for each tyre record, the name of the record whose table the game reads.

    Like the accessors, this follows INHERIT_TYPE through any depth until a record
    has its own table. A chain that ends without one is an error: the game would
    follow a null +0x14 there. The records are not modified.
    """
    return {name: {table: path[-1] for table, path in paths.items()} for name, paths in tyre_table_paths(records).items()}


def tyre_table_provenance(records):
    """Return, for each tyre record and table, how resolve_tyre_tables() reached its source.

    `path` lists the records visited, the record itself first and the source last.
    `source_line` is where the source declares the table, and `accessor` and
    `record_offset` name the routine and record field the game reads it through.
    """
    by_name = {record["type"]: record for record in records}
    return {name: {table: {"source": path[-1], "path": path, "source_line": table_line(by_name[path[-1]], table),
                           **TYRE_TABLE_ACCESSORS[table]}
                   for table, path in paths.items()}
            for name, paths in tyre_table_paths(records).items()}


def scalar_tags(record):
    """Return the record's scalar declarations in line order: every field but a table and INHERIT_TYPE."""
    return sorted(((tag, field) for tag, field in record["fields"].items()
                   if tag not in TYRE_TABLES and tag != "INHERIT_TYPE"), key=lambda item: item[1]["line"])


def inherit_chain(record, by_name, order):
    """Return the record names from the record up its INHERIT_TYPE chain, each parent earlier in the file."""
    chain = [record["type"]]
    current = record
    while "INHERIT_TYPE" in current["fields"]:
        inherit = current["fields"]["INHERIT_TYPE"]
        parent = inherit["values"][0]
        if parent not in by_name or order[parent] >= order[current["type"]]:
            raise TextDatabaseError(inherit["line"], f"{current['type']!r} inherits {parent!r}, "
                                                     "which is not an earlier record")
        current = by_name[parent]
        chain.append(parent)
    return chain


def scalar_field(tag, origin, chain, stores=None):
    """Return one effective scalar entry: where the field's value comes from, or that nobody declares it."""
    entry = {"offsets": list((TYRE_SCALAR_STORES if stores is None else stores)[tag]["offsets"])}
    if origin is None:
        return {"status": ZERO_FILLED, "path": chain, **entry}
    status = "declared" if origin["source"] == chain[0] else "inherited"
    return {"status": status, "values": origin["values"], "source": origin["source"],
            "source_line": origin["source_line"], "path": origin["path"], **entry}


def effective_scalars(records, stores=None):
    """Return, for each tyre with :INHERIT_TYPE, the declaration that ends up in each mapped scalar field.

    Replays the loader in file order: each record starts zero-filled, each mapped tag stores its declaration,
    and INHERIT_TYPE copies the parent's effective fields over all of the record's, so a declaration made
    before it is overwritten (listed under `overwritten`). `path` runs from the record to the declaring source.
    Scalar tags without a byte-checked store are listed under `unmapped` with no value. Records are not modified.
    `stores` is the store map (TYRE_SCALAR_STORES by default; BRAKE_FIELD_STORES for brakes, whose copy also writes
    every stored offset).
    """
    stores = TYRE_SCALAR_STORES if stores is None else stores
    by_name = {record["type"]: record for record in records}
    order = {record["type"]: i for i, record in enumerate(records)}
    state = {}
    entries = {}
    for record in records:
        name = record["type"]
        current, overwritten, unmapped = {}, [], []
        events = scalar_tags(record)
        inherit = record["fields"].get("INHERIT_TYPE")
        if inherit is not None:
            events = sorted(events + [("INHERIT_TYPE", inherit)], key=lambda item: item[1]["line"])
        for tag, field in events:
            if tag == "INHERIT_TYPE":
                parent = field["values"][0]
                if parent not in state:
                    raise TextDatabaseError(field["line"], f"{name!r} inherits {parent!r}, which is not an earlier record")
                overwritten += [{"tag": key, "line": origin["source_line"], "values": origin["values"]}
                                for key, origin in current.items()]
                current = {key: {**origin, "path": [name, *origin["path"]]} for key, origin in state[parent].items()}
            elif tag in stores:
                current[tag] = {"source": name, "source_line": field["line"], "values": field["values"], "path": [name]}
            else:
                unmapped.append({"tag": tag, "line": field["line"], "status": UNMAPPED})
        state[name] = current
        if inherit is None:
            continue
        chain = inherit_chain(record, by_name, order)
        entries[name] = {"inherit_type": {"line": inherit["line"], "parent": inherit["values"][0]},
                         "fields": {tag: scalar_field(tag, current.get(tag), chain, stores) for tag in stores},
                         "overwritten": sorted(overwritten, key=lambda item: item["line"]), "unmapped": unmapped}
    return entries


def scalars_by_recursion(records, stores=None):
    """Derive each inheriting tyre's effective scalar fields a second way, independent of effective_scalars().

    For each record and tag, parent first: the record's own declaration counts when it follows its
    INHERIT_TYPE line (or the record has none); otherwise the field is whatever the parent ends up with.
    """
    stores = TYRE_SCALAR_STORES if stores is None else stores
    by_name = {record["type"]: record for record in records}
    order = {record["type"]: i for i, record in enumerate(records)}

    def origin(name, tag):
        record = by_name[name]
        inherit = record["fields"].get("INHERIT_TYPE")
        own = record["fields"].get(tag)
        if own is not None and (inherit is None or own["line"] > inherit["line"]):
            return {"source": name, "source_line": own["line"], "values": own["values"], "path": [name]}
        if inherit is None:
            return None
        parent = inherit["values"][0]
        if parent not in by_name or order[parent] >= order[name]:
            raise TextDatabaseError(inherit["line"], f"{name!r} inherits {parent!r}, which is not an earlier record")
        found = origin(parent, tag)
        return found and {**found, "path": [name, *found["path"]]}

    return {record["type"]: {tag: scalar_field(tag, origin(record["type"], tag),
                                               inherit_chain(record, by_name, order), stores)
                             for tag in stores}
            for record in records if "INHERIT_TYPE" in record["fields"]}


def check_effective_scalars(records, effective, stores=None, label="Tyre effective scalar"):
    """Compare effective_scalars() output with scalars_by_recursion(); refuse any difference, naming `label`."""
    expected = scalars_by_recursion(records, stores)
    require(set(effective) == set(expected), f"{label} record set mismatch")
    for name, fields in expected.items():
        for tag, entry in fields.items():
            require(effective[name]["fields"].get(tag) == entry,
                    f"{label} disagrees with the parent-first derivation: {name} {tag}")
        require(set(effective[name]["fields"]) == set(fields), f"{label} tag set mismatch: " + name)


def scalar_counts(effective):
    """Count, for each mapped tag, how many inheriting records end up with each status."""
    counts = {tag: {} for tag in TYRE_SCALAR_STORES}
    for entry in effective.values():
        for tag, field in entry["fields"].items():
            counts[tag][field["status"]] = counts[tag].get(field["status"], 0) + 1
    return counts


def disp8(text):
    """Return the hex offset string `0x..` a disp8 operand byte encodes, as TYRE_SCALAR_STORES writes it."""
    return f"0x{int(text, 16):02x}"


def scalar_evidence_problems(evidence, stores=None):
    """List every way TYRE_SCALAR_STORES and the scalar copy lack matching byte-checked sites.

    Each cited site must be in field-evidence.json, inside the tyre loader, and be `fst`/`fstp dword [eax + off]`
    at its offset; a scaled tag's scale_sites must be the `fld` of its global and an `fmul dword [eax + off]`.
    The loader must call
    0x00524090 at SCALAR_COPY_CALL, and inside the copy each mapped offset needs `mov ecx, [edx + off]` followed by
    `mov [eax + off], ecx`, with the copy writing exactly SCALAR_COPY_OFFSETS.
    """
    stores = TYRE_SCALAR_STORES if stores is None else stores
    by_va = {site["va"]: site["bytes"] for site in evidence}
    loader = {va: raw for va, raw in by_va.items() if TYRE_LOADER_SPAN[0] <= va < TYRE_LOADER_SPAN[1]}
    problems = []
    mapped = set()
    for tag, entry in stores.items():
        for offset, sites in entry["offsets"].items():
            mapped.add(int(offset, 16))
            for site in sites:
                raw = loader.get(int(site, 16))
                if raw is None:
                    problems.append(f"{tag} + {offset}: no byte-checked tyre loader site at {site}")
                elif not (len(raw) == 6 and raw[:2] == "d9" and raw[2:4] in ("50", "58") and disp8(raw[4:]) == offset):
                    problems.append(f"{tag} + {offset}: site {site} ({raw}) is not a float store at [eax + {offset}]")
        if "scaled_by" in entry:
            load = "d905" + int(entry["scaled_by"], 16).to_bytes(4, "little").hex()
            if loader.get(int(entry["scale_sites"]["load"], 16)) != load:
                problems.append(f"{tag}: no byte-checked load of its scale global {entry['scaled_by']} at "
                                + entry["scale_sites"]["load"])
            multiply = {"d848" + offset[2:].zfill(2) for offset in entry["offsets"]}
            if loader.get(int(entry["scale_sites"]["multiply"], 16)) not in multiply:
                problems.append(f"{tag}: no byte-checked fmul by its scale global at {entry['scale_sites']['multiply']}")
    target = SCALAR_COPY_SPAN[0] - (SCALAR_COPY_CALL + 5)
    call = "e8" + (target & 0xFFFFFFFF).to_bytes(4, "little").hex()
    if by_va.get(SCALAR_COPY_CALL) != call:
        problems.append(f"no byte-checked call from 0x{SCALAR_COPY_CALL:08x} to 0x{SCALAR_COPY_SPAN[0]:08x}")
    copied = set()
    for va, raw in sorted(by_va.items()):
        if SCALAR_COPY_SPAN[0] <= va < SCALAR_COPY_SPAN[1] and len(raw) == 6 and raw[:4] == "8948":
            offset = int(raw[4:], 16)
            if by_va.get(va - 3) == "8b4a" + raw[4:]:
                copied.add(offset)
            else:
                problems.append(f"copy store at 0x{va:08x} has no byte-checked load of parent + 0x{offset:02x} before it")
    if copied != set(SCALAR_COPY_OFFSETS):
        problems.append("byte-checked copy offsets " + ", ".join(f"0x{offset:02x}" for offset in sorted(copied))
                        + " are not exactly +0x18..+0x40")
    if mapped - copied:
        problems.append("mapped offsets the copy does not write: "
                        + ", ".join(f"0x{offset:02x}" for offset in sorted(mapped - copied)))
    return problems


# A Jcc with an 8-bit (7x) or 32-bit (0f 8x) displacement.
CONDITIONAL_JUMP = re.compile(r"7[0-9a-f][0-9a-f]{2}|0f8[0-9a-f][0-9a-f]{8}")
REGISTERS = ("eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi")
BYTE_REGISTERS = ("al", "cl", "dl", "bl", "ah", "ch", "dh", "bh")
# Opcodes with a ModRM memory operand that the engine evidence uses, as (kind, width); 0xd9 depends on ModRM.reg.
MEMORY_OPCODES = {0x89: ("store", "dword"), 0x88: ("store", "byte"), 0xc7: ("store", "dword"),
                  0x8b: ("load", "dword"), 0x8a: ("load", "byte"), 0x8d: ("lea", None)}
X87_D9 = {0: ("load", "dword"), 2: ("store", "dword"), 3: ("store", "dword")}  # fld, fst, fstp m32


def register_family(register):
    """Return the 32-bit register a register name belongs to (al and ah -> eax); other values unchanged."""
    if register in BYTE_REGISTERS:
        return REGISTERS[BYTE_REGISTERS.index(register) % 4]
    return register


def memory_operand(raw):
    """Decode one `[base + disp]` instruction from its hex bytes, or return None for any other form.

    Handles mov/lea with a register (0x88, 0x89, 0x8a, 0x8b, 0x8d), `mov dword [base + disp], imm32` (0xc7 /0) and
    fld/fst/fstp m32 (0xd9 /0, /2, /3), with an 8- or 32-bit displacement and no SIB byte. Returns kind
    (store, load or lea), width (byte, dword or None for lea), base, disp and register (the other operand: a
    register name, `st0` or the immediate).
    """
    data = bytes.fromhex(raw)
    if len(data) < 3:
        return None
    opcode, modrm = data[0], data[1]
    mod, reg, rm = modrm >> 6, (modrm >> 3) & 7, modrm & 7
    if mod not in (1, 2) or rm == 4:
        return None
    size = 1 if mod == 1 else 4
    disp, rest = int.from_bytes(data[2:2 + size], "little", signed=True), data[2 + size:]
    if opcode == 0xd9 and reg in X87_D9 and not rest:
        (kind, width), register = X87_D9[reg], "st0"
    elif opcode == 0xc7 and reg == 0 and len(rest) == 4:
        (kind, width), register = MEMORY_OPCODES[opcode], int.from_bytes(rest, "little")
    elif opcode in MEMORY_OPCODES and opcode != 0xc7 and not rest:
        kind, width = MEMORY_OPCODES[opcode]
        register = (BYTE_REGISTERS if width == "byte" else REGISTERS)[reg]
    else:
        return None
    return {"kind": kind, "width": width, "base": REGISTERS[rm], "disp": disp, "register": register}


def compare_immediate(raw):
    """Return the immediate of `cmp eax, imm32` (3d) or `cmp eax, imm8` (83 f8), sign-extended, else None."""
    data = bytes.fromhex(raw)
    if len(data) == 5 and data[0] == 0x3d:
        return int.from_bytes(data[1:], "little", signed=True)
    if len(data) == 3 and data[:2] == b"\x83\xf8":
        return int.from_bytes(data[2:], "little", signed=True)
    return None


def call_bytes(site, target):
    """Return the hex bytes of `call target` (e8 rel32) placed at site."""
    return "e8" + ((target - (site + 5)) & 0xFFFFFFFF).to_bytes(4, "little").hex()


def byte_ranges(offsets):
    """Format a set of byte offsets as `+0x18..+0x1b, +0x30..+0x33` runs."""
    runs = []
    for offset in sorted(offsets):
        if runs and runs[-1][1] == offset - 1:
            runs[-1][1] = offset
        else:
            runs.append([offset, offset])
    return ", ".join(f"+0x{start:02x}" if start == end else f"+0x{start:02x}..+0x{end:02x}" for start, end in runs)


def engine_stored_bytes(stores):
    """Return {payload byte offset: tag} for every byte a store map (ENGINE_ or GEARBOX_FIELD_STORES) says a tag writes."""
    stored = {}
    for tag, entry in stores.items():
        for offset, store in entry["offsets"].items():
            size = (1 if store["width"] == "byte" else 4) * store.get("slots", 1)
            stored.update({byte: tag for byte in range(int(offset, 16), int(offset, 16) + size)})
    return stored


def engine_copy_bytes(copy):
    """Return the set of payload byte offsets a copy map (ENGINE_COPY, or GEARBOX_COPY with no block) says it writes."""
    copied = {byte for offset, width in copy["offsets"].items()
              for byte in range(int(offset, 16), int(offset, 16) + (1 if width == "byte" else 4))}
    if "block" not in copy:
        return copied
    block = int(copy["block"]["offset"], 16)
    return copied | set(range(block, block + copy["block"]["size"]))


class SiteChecks:
    """The field-evidence.json lookups the engine and gearbox map checks share; each failure appends to problems.

    spans maps a routine's description (`engine loader`) to its [start, end) VAs; a cited site must be
    byte-checked inside the named routine, by default the first one.
    """

    def __init__(self, evidence, tag_ids, problems, spans):
        self.by_va = {site["va"]: site["bytes"] for site in evidence}
        self.claims = {site["va"]: site.get("claim", "") for site in evidence}
        self.tag_ids, self.problems, self.spans = tag_ids, problems, spans
        self.default = next(iter(spans))

    def site(self, label, va, where=None):
        where = where or self.default
        start, end = self.spans[where]
        raw = self.by_va.get(int(va, 16))
        if raw is None or not start <= int(va, 16) < end:
            self.problems.append(f"{label}: no byte-checked {where} site at {va}")
            return None
        return raw

    def exact(self, label, va, expected, where=None):
        raw = self.site(label, va, where)
        if raw is not None and raw != expected:
            self.problems.append(f"{label}: site {va} ({raw}) is not {expected}")

    def operand(self, label, va, expected, where=None):
        raw = self.site(label, va, where)
        decoded = raw and memory_operand(raw)
        if raw is not None and (not decoded or any(decoded[key] != value for key, value in expected.items())):
            shown = ", ".join(f"{key} {value if isinstance(value, str) else hex(value)}" for key, value in expected.items())
            self.problems.append(f"{label}: site {va} ({raw}) is not a {shown} instruction")

    def call(self, label, va, target, where=None):
        self.exact(label, va, call_bytes(int(va, 16), int(target, 16) if isinstance(target, str) else target), where)

    def compare(self, tag, entry):
        if self.tag_ids.get(tag) != entry["id"]:
            registered = "no registry ID" if tag not in self.tag_ids else f"registry ID 0x{self.tag_ids[tag]:x}"
            self.problems.append(f"{tag}: analysis/tags.json gives {registered}, the map says 0x{entry['id']:x}")
        raw = self.site(f"{tag} compare", entry["compare"])
        if raw is not None and compare_immediate(raw) != entry["id"]:
            self.problems.append(f"{tag}: compare site {entry['compare']} ({raw}) is not cmp eax, 0x{entry['id']:x}")

    def about(self, va, tag):
        """Whether the byte-checked site at va has a claim that starts with the tag's name."""
        return self.claims.get(int(va, 16), "").startswith(tag + " ")


def copy_pair_problems(by_va, span, record_base, offsets, name, problems):
    """Check a record copy's load/store pairs against its map's {offset: width}; append each mismatch to problems.

    Every store at [record_base + n] inside span needs a byte-checked load of parent [edx + n] into the same
    register just before it (only a lea of another register may sit between them), and the pairs must be exactly
    the mapped offsets, with their widths.
    """
    inside = sorted((va, raw) for va, raw in by_va.items() if span[0] <= va < span[1])
    pairs = {}
    for index, (va, raw) in enumerate(inside):
        decoded = memory_operand(raw)
        if not decoded or decoded["kind"] != "store" or decoded["base"] != record_base:
            continue
        want = {"kind": "load", "width": decoded["width"], "base": "edx", "disp": decoded["disp"],
                "register": decoded["register"]}
        found, end = False, va
        # Walk back over contiguous byte-checked sites; only a lea of another register may sit between the pair.
        for before, raw_before in reversed(inside[:index]):
            if before + len(raw_before) // 2 != end:
                break
            previous = memory_operand(raw_before)
            if previous == want:
                found = True
                break
            if (not previous or previous["kind"] != "lea"
                    or register_family(previous["register"]) == register_family(decoded["register"])):
                break
            end = before
        if found:
            pairs[f"0x{decoded['disp']:x}"] = decoded["width"]
        else:
            problems.append(f"copy store at 0x{va:08x} has no byte-checked load of parent + 0x{decoded['disp']:02x} "
                            f"into {decoded['register']} before it")
    for offset in sorted(set(pairs) | set(offsets), key=lambda text: int(text, 16)):
        if offset not in pairs:
            problems.append(f"{name} + {offset}: no byte-checked load/store pair in the copy")
        elif offset not in offsets:
            problems.append(f"copy pair at + {offset} is not in {name}")
        elif pairs[offset] != offsets[offset]:
            problems.append(f"{name} + {offset}: the copy moves a {pairs[offset]}, not a {offsets[offset]}")


def engine_evidence_problems(evidence, tag_ids, stores=None, copy=None):
    """List every way ENGINE_FIELD_STORES and ENGINE_COPY lack matching byte-checked sites.

    tag_ids maps tag names to analysis/tags.json registry IDs. Every cited site must be in field-evidence.json
    inside the engine loader (or, for the copy's own instructions, inside the copy). Each tag's compare must be
    `cmp eax, <its registry ID>`; each store a write of its width at [edi + offset] (a TORQUE_ARRAY row at
    [edx + offset - 4], after `mov edx, edi` and `add edx, 4`); the zero-fill, enum tables, the INHERIT_TYPE
    argument setup, call and +0x18 store must have the exact bytes. In the copy every store at [ebx + n] needs a
    byte-checked load of parent [edx + n] into the same register just before it, the pairs must be exactly
    ENGINE_COPY's offsets, and the block must be the documented movsd/movsb sequence. The bytes the copy writes
    must equal the bytes the mapped tags store and exclude the name and +0x18. Each tag needs at least one store
    site per offset, each store site's claim must start with its tag's name, and every byte-checked write to the
    record ([edi + n], or a TORQUE_ARRAY row's [edx + n]) in the loader must be a mapped site.
    """
    stores = ENGINE_FIELD_STORES if stores is None else stores
    copy = ENGINE_COPY if copy is None else copy
    problems = []
    checks = SiteChecks(evidence, tag_ids, problems, {"engine loader": ENGINE_LOADER_SPAN, "engine copy": copy["span"]})
    by_va, claims, site, exact, operand, compare = (checks.by_va, checks.claims, checks.site, checks.exact,
                                                    checks.operand, checks.compare)

    for tag, entry in stores.items():
        compare(tag, entry)
        for offset, store in entry["offsets"].items():
            value = int(offset, 16)
            base, disp = ("edx", value - 4) if "slots" in store else ("edi", value)
            if not store["sites"]:
                problems.append(f"{tag} + {offset}: no store sites")
            for va in store["sites"]:
                operand(f"{tag} + {offset}", va, {"kind": "store", "width": store["width"], "base": base, "disp": disp})
                if int(va, 16) in by_va and not claims[int(va, 16)].startswith(tag + " "):
                    problems.append(f"{tag} + {offset}: the claim at {va} is not about {tag}: {claims[int(va, 16)]!r}")
            for va in store.get("conditional", []):
                raw = site(f"{tag} + {offset} condition", va)
                if raw is not None and not (CONDITIONAL_JUMP.fullmatch(raw) and claims[int(va, 16)].startswith(tag + " ")):
                    problems.append(f"{tag} + {offset}: condition site {va} ({raw}) is not a conditional jump "
                                    f"whose claim is about {tag}")
            if "slots" in store:
                fill, rows = entry["zero_fill"], entry["row_pointer"]
                exact(f"{tag} zero-fill size", fill["size"],
                      "bb" + (store["slots"] * 4).to_bytes(4, "little").hex())
                operand(f"{tag} zero-fill destination", fill["destination"],
                        {"kind": "lea", "register": "eax", "base": "edi", "disp": value})
                exact(f"{tag} zero-fill value", fill["value"], "31d2")
                exact(f"{tag} zero-fill call", fill["call"], call_bytes(int(fill["call"], 16), FILL_MEMORY))
                exact(f"{tag} row pointer start", rows["start"], "89fa")
                exact(f"{tag} row pointer step", rows["step"], "83c204")
        if "row_count" in entry:
            count = entry["row_count"]
            operand(f"{tag} row count", count["site"],
                    {"kind": "load", "width": "dword", "base": "edi", "disp": int(count["offset"], 16)})
            if not any(count["offset"] in other["offsets"] for name, other in stores.items() if name != tag):
                problems.append(f"{tag}: its row count offset {count['offset']} is not a mapped store")
        if "enum_table" in entry:
            table = entry["enum_table"]
            exact(f"{tag} enum table", table["site"], "ba" + int(table["va"], 16).to_bytes(4, "little").hex())

    compare(copy["tag"], copy)
    find = copy["find_parent"]
    exact("INHERIT_TYPE parent lookup", find["call"], call_bytes(int(find["call"], 16), int(find["target"], 16)))
    for key, expected in (("parent_in_ecx", "89c1"), ("parent_in_edx", "89c2"), ("record_in_eax", "89f8")):
        exact(f"INHERIT_TYPE {key.replace('_', ' ')}", copy["arguments"][key], expected)
    exact("INHERIT_TYPE copy call", copy["call"], call_bytes(int(copy["call"], 16), copy["span"][0]))
    parent = copy["parent_store"]
    operand(f"INHERIT_TYPE + {parent['offset']}", parent["site"],
            {"kind": "store", "width": "dword", "base": "edi", "disp": int(parent["offset"], 16), "register": "ecx"})
    mapped = {int(va, 16) for entry in stores.values() for store in entry["offsets"].values() for va in store["sites"]}
    mapped.add(int(parent["site"], 16))
    for va, raw in sorted(by_va.items()):
        decoded = memory_operand(raw)
        if (ENGINE_LOADER_SPAN[0] <= va < ENGINE_LOADER_SPAN[1] and decoded and decoded["kind"] == "store"
                and decoded["base"] in ("edi", "edx") and va not in mapped):
            problems.append(f"byte-checked record store at 0x{va:08x} ({raw}) is in no mapped tag")

    span = "engine copy"
    exact("Engine copy saves ECX", copy["keeps_ecx"]["push"], "51", span)
    exact("Engine copy restores ECX", copy["keeps_ecx"]["pop"], "59", span)
    exact("Engine copy record register", copy["record_in_ebx"], "89c3", span)
    copy_pair_problems(by_va, copy["span"], "ebx", copy["offsets"], "ENGINE_COPY", problems)
    block = copy["block"]
    offset, sites = int(block["offset"], 16), block["sites"]
    exact("Engine copy block size", sites["size"], "b9" + block["size"].to_bytes(4, "little").hex(), span)
    operand("Engine copy block source", sites["source"], {"kind": "lea", "register": "esi", "base": "edx", "disp": offset}, span)
    operand("Engine copy block destination", sites["destination"],
            {"kind": "lea", "register": "edi", "base": "ebx", "disp": offset}, span)
    for key, expected in (("keep_size", "89c8"), ("dword_count", "c1e902"), ("movsd", "f2a5"), ("remainder", "8ac8"),
                          ("remainder_mask", "80e103"), ("movsb", "f2a4")):
        exact(f"Engine copy block {key.replace('_', ' ')}", sites[key], expected, span)

    stored, copied = set(engine_stored_bytes(stores)), engine_copy_bytes(copy)
    if copied - stored:
        problems.append("the copy writes offsets no mapped tag stores: " + byte_ranges(copied - stored))
    if stored - copied:
        problems.append("mapped stores the copy misses: " + byte_ranges(stored - copied))
    parent_bytes = set(range(int(parent["offset"], 16), int(parent["offset"], 16) + 4))
    untouchable = set(range(ENGINE_NAME_BYTES)) | parent_bytes
    if copied & untouchable:
        problems.append("the copy writes the name or the parent address: " + byte_ranges(copied & untouchable))
    return problems


LAYOUT_MEMBER = re.compile(r"\b(char|uint8_t|uint32_t|float) (\w+)(?:\[(\d+)\])?;")
LAYOUT_SIZES = {"char": 1, "uint8_t": 1, "uint32_t": 4, "float": 4}


def struct_layout(header, name):
    """Return ({member: (offset, size)}, total size) for `typedef struct {...} <name>;` in the C header text."""
    end = header.index(f"}} {name};")
    body = header[:end].rsplit("typedef struct {", 1)[1]
    members, offset = {}, 0
    for kind, member, count in LAYOUT_MEMBER.findall(body):
        size = LAYOUT_SIZES[kind]
        offset = (offset + size - 1) // size * size
        members[member] = (offset, size * int(count or 1))
        offset += size * int(count or 1)
    return members, offset


def engine_layout_problems(header, stores=None, copy=None):
    """List every mapped engine offset that disagrees with Fr3EngineRecord in recovered/fr3_database_layouts.h.

    Each mapped field (and the INHERIT_TYPE parent address) must be at its offset with its width (18 floats for
    the torque slots), and the header must `_Static_assert` that offset.
    """
    stores = ENGINE_FIELD_STORES if stores is None else stores
    copy = ENGINE_COPY if copy is None else copy
    expected = [(f"{tag} + {offset}", offset, store["field"],
                 (1 if store["width"] == "byte" else 4) * store.get("slots", 1))
                for tag, entry in stores.items() for offset, store in entry["offsets"].items()]
    parent = copy["parent_store"]
    expected.append((f"{copy['tag']} + {parent['offset']}", parent["offset"], parent["field"], 4))
    return layout_problems(header, "Fr3EngineRecord", ENGINE_RECORD_SIZE, expected)


def unmapped_engine_tags(records, stores=None):
    """Return {tag: (record, line)} for each engine tag in use, beyond TYPE/INHERIT_TYPE/END, with no mapped store."""
    stores = ENGINE_FIELD_STORES if stores is None else stores
    unmapped = {}
    for record in records:
        for tag, field in record["fields"].items():
            if tag not in stores and tag not in ENGINE_UNSTORED_TAGS:
                unmapped.setdefault(tag, (record["type"], field["line"]))
    return dict(sorted(unmapped.items()))


def inherit_path_problems(checks, copy, name_bytes):
    """Check a loader's INHERIT_TYPE path (GEARBOX_COPY or BRAKE_COPY) in the default span of checks.

    Its compare must be `cmp eax, 0x9c`; it reads up to name_bytes of the parent's name into a stack buffer
    (`lea edx`), passes the same buffer (`lea eax`) to the parent lookup, passes the parent in EDX and the record
    (EDI) in EAX to the copy, calls the copy and jumps back to the next tag.
    """
    checks.compare(copy["tag"], copy)
    name = copy["read_name"]
    checks.exact("INHERIT_TYPE name size", name["size"], "bb" + name_bytes.to_bytes(4, "little").hex())
    buffer = checks.site("INHERIT_TYPE name buffer", name["buffer"])
    checks.call("INHERIT_TYPE name read", name["call"], STRING_READER)
    find = copy["find_parent"]
    passed = checks.site("INHERIT_TYPE parent name", find["name"])
    if buffer is not None and passed is not None:
        into, out = memory_operand(buffer), memory_operand(passed)
        if not (into and out and (into["kind"], into["register"], out["kind"], out["register"])
                == ("lea", "edx", "lea", "eax") and (into["base"], into["disp"]) == (out["base"], out["disp"])):
            checks.problems.append(f"INHERIT_TYPE: the parent lookup at {find['call']} is not passed the buffer the name "
                                   f"was read into ({name['buffer']} {buffer}, {find['name']} {passed})")
    checks.call("INHERIT_TYPE parent lookup", find["call"], find["target"])
    for key, expected in (("parent_in_edx", "89c2"), ("record_in_eax", "89f8")):
        checks.exact(f"INHERIT_TYPE {key.replace('_', ' ')}", copy["arguments"][key], expected)
    checks.call("INHERIT_TYPE copy call", copy["call"], copy["span"][0])
    raw = checks.site("INHERIT_TYPE next tag", copy["next_tag"])
    if raw is not None and raw[:2] not in ("e9", "eb"):
        checks.problems.append(f"INHERIT_TYPE: site {copy['next_tag']} ({raw}) is not the jump back to the next tag")


def lookup_shape_problems(checks, where, routine, database):
    """Check every LOOKUP_SHAPE site of the lookup at routine (a VA) over the database global at database (a VA)."""
    for relative, expected in LOOKUP_SHAPE.items():
        va = f"0x{routine + relative:08x}"
        if expected == "DATABASE":
            expected = "a1" + database.to_bytes(4, "little").hex()
        elif expected == "COMPARE":
            expected = call_bytes(routine + relative, STRING_COMPARE)
        checks.exact(f"{where} + 0x{relative:02x}", va, expected, where)


def gearbox_evidence_problems(evidence, tag_ids, stores=None, copy=None):
    """List every way GEARBOX_FIELD_STORES, GEARBOX_RECORD and GEARBOX_COPY lack matching byte-checked sites.

    tag_ids maps tag names to analysis/tags.json registry IDs. Every cited site must be in field-evidence.json inside
    the gearbox loader (or, for the copy's own instructions, inside the copy). Each tag's compare must be
    `cmp eax, <its registry ID>` and any `after_range` site a jg whose claim names the tag. Its reader call must call
    the reader of its kind (an enum's word table passed in EDX, a byte flag's float passed to 0x005352fa, converted
    with fistp to a stack temporary and its low byte loaded into AL from there), and its store must write the read
    register at [edi + offset] with the mapped width. Each store site's claim must start with its tag's name, and
    every byte-checked write to [edi + n] in the loader must be a mapped site. The allocation, name read,
    INHERIT_TYPE path and copy must have the documented bytes. The copy's load/store pairs must be exactly
    GEARBOX_COPY's offsets, the bytes it writes must equal the bytes the mapped tags store, and it must not write
    the name or padding.
    """
    stores = GEARBOX_FIELD_STORES if stores is None else stores
    copy = GEARBOX_COPY if copy is None else copy
    problems = []
    checks = SiteChecks(evidence, tag_ids, problems, {"gearbox loader": GEARBOX_LOADER_SPAN, "gearbox copy": copy["span"]})

    record = GEARBOX_RECORD
    checks.exact("Gearbox allocation size", record["allocation"]["size"],
                 "ba" + GEARBOX_RECORD_SIZE.to_bytes(4, "little").hex())
    checks.call("Gearbox allocation call", record["allocation"]["call"], record["allocation"]["target"])
    checks.exact("Gearbox record node in EDI", record["node_in_edi"], "89c7")
    checks.exact("Gearbox payload in EDI", record["payload_in_edi"], "83c720")
    checks.exact("Gearbox name size", record["name"]["size"], "bb" + GEARBOX_NAME_BYTES.to_bytes(4, "little").hex())
    checks.exact("Gearbox name destination", record["name"]["destination"], "89fa")
    checks.call("Gearbox name read", record["name"]["call"], STRING_READER)

    for tag, entry in stores.items():
        checks.compare(tag, entry)
        if "after_range" in entry:
            raw = checks.site(f"{tag} selecting jg", entry["after_range"])
            if raw is not None and not (re.fullmatch(r"7f[0-9a-f]{2}|0f8f[0-9a-f]{8}", raw)
                                        and checks.about(entry["after_range"], tag)):
                problems.append(f"{tag}: selecting site {entry['after_range']} ({raw}) is not a jg whose claim is "
                                f"about {tag}")
        read = entry["read"]
        if read["kind"] not in GEARBOX_READS:
            problems.append(f"{tag}: unknown read kind {read['kind']!r}")
            continue
        reader, register = GEARBOX_READS[read["kind"]]
        checks.call(f"{tag} reader call", read["call"], reader)
        if read["kind"] == "enum" or "enum_table" in entry:
            table = entry.get("enum_table")
            if not table:
                problems.append(f"{tag}: an enum read with no enum_table")
            else:
                checks.exact(f"{tag} enum table", table["site"], "ba" + int(table["va"], 16).to_bytes(4, "little").hex())
        if read["kind"] == "float_to_byte":
            checks.call(f"{tag} float-to-integer call", read["convert"], GEARBOX_FLOAT_TO_BYTE_CALL)
            fistp = checks.site(f"{tag} fistp", read["fistp"])
            low = checks.site(f"{tag} low byte", read["low_byte"])
            if fistp is not None and low is not None:
                decoded = memory_operand(low)
                if not (len(fistp) == 6 and fistp[:4] == "db5d" and decoded
                        and (decoded["kind"], decoded["width"], decoded["base"], decoded["register"])
                        == ("load", "byte", "ebp", "al")
                        and int.from_bytes(bytes.fromhex(fistp[4:]), "little", signed=True) == decoded["disp"]):
                    problems.append(f"{tag}: {read['fistp']} ({fistp}) and {read['low_byte']} ({low}) are not a "
                                    "fistp to [ebp + n] and a load of its low byte into AL")
        for offset, store in entry["offsets"].items():
            if not store["sites"]:
                problems.append(f"{tag} + {offset}: no store sites")
            for va in store["sites"]:
                checks.operand(f"{tag} + {offset}", va, {"kind": "store", "width": store["width"], "base": "edi",
                                                         "disp": int(offset, 16), "register": register})
                if int(va, 16) in checks.by_va and not checks.about(va, tag):
                    problems.append(f"{tag} + {offset}: the claim at {va} is not about {tag}: "
                                    f"{checks.claims[int(va, 16)]!r}")

    inherit_path_problems(checks, copy, GEARBOX_NAME_BYTES)
    mapped = {int(va, 16) for entry in stores.values() for store in entry["offsets"].values() for va in store["sites"]}
    for va, raw in sorted(checks.by_va.items()):
        decoded = memory_operand(raw)
        if (GEARBOX_LOADER_SPAN[0] <= va < GEARBOX_LOADER_SPAN[1] and decoded and decoded["kind"] == "store"
                and decoded["base"] == "edi" and va not in mapped):
            problems.append(f"byte-checked record store at 0x{va:08x} ({raw}) is in no mapped tag")

    for key, expected in (("push_ebx", "53"), ("push_ecx", "51"), ("pop_ecx", "59"), ("pop_ebx", "5b"), ("ret", "c3")):
        checks.exact(f"Gearbox copy {key.replace('_', ' ')}", copy["saves"][key], expected, "gearbox copy")
    copy_pair_problems(checks.by_va, copy["span"], "eax", copy["offsets"], "GEARBOX_COPY", problems)

    stored, copied = set(engine_stored_bytes(stores)), engine_copy_bytes(copy)
    if copied - stored:
        problems.append("the copy writes offsets no mapped tag stores: " + byte_ranges(copied - stored))
    if stored - copied:
        problems.append("mapped stores the copy misses: " + byte_ranges(stored - copied))
    # The padding is every byte after the last stored one (padding_32 in the header).
    untouchable = set(range(GEARBOX_NAME_BYTES)) | set(range(max(stored, default=-1) + 1, GEARBOX_RECORD_SIZE))
    if copied & untouchable:
        problems.append("the copy writes the name or the padding: " + byte_ranges(copied & untouchable))
    return problems


def layout_problems(header, struct, size, expected):
    """List every (label, offset, field, width) in expected that disagrees with `struct` in the C header text.

    Each field must be at its offset with its width, the header must `_Static_assert` that offset, and the struct
    must be `size` bytes.
    """
    members, total = struct_layout(header, struct)
    problems = [] if total == size else [f"{struct} is 0x{total:x} bytes, not 0x{size:x}"]
    asserted = {field: int(value, 16) for field, value in
                re.findall(rf"_Static_assert\(offsetof\({struct}, (\w+)\) == (0x[0-9a-fA-F]+)", header)}
    for label, offset, field, width in expected:
        if field not in members:
            problems.append(f"{label}: {struct} has no field {field}")
            continue
        at, length = members[field]
        if at != int(offset, 16):
            problems.append(f"{label}: {struct}.{field} is at +0x{at:02x}")
        elif length != width:
            problems.append(f"{label}: {struct}.{field} is {length} bytes, the map stores {width}")
        if asserted.get(field) != int(offset, 16):
            problems.append(f"{label}: the header does not _Static_assert offsetof({struct}, {field}) == {offset}")
    return problems


def gearbox_layout_problems(header, stores=None):
    """List every mapped gearbox offset that disagrees with Fr3GearboxRecord in recovered/fr3_database_layouts.h."""
    stores = GEARBOX_FIELD_STORES if stores is None else stores
    expected = [(f"{tag} + {offset}", offset, store["field"], 1 if store["width"] == "byte" else 4)
                for tag, entry in stores.items() for offset, store in entry["offsets"].items()]
    return layout_problems(header, "Fr3GearboxRecord", GEARBOX_RECORD_SIZE, expected)


def unmapped_gearbox_tags(stores=None):
    """Return the GEARBOX_TAGS with no mapped store and the mapped tags outside GEARBOX_TAGS, as two sorted lists."""
    stores = GEARBOX_FIELD_STORES if stores is None else stores
    return sorted(GEARBOX_TAGS - set(stores)), sorted(set(stores) - GEARBOX_TAGS)


def parse_cars(text, known_tags):
    """Return CARDATA.DAT's records: parse() with :CAR_TYPE records, no blocks, repeatable CAR_REPEATABLE_TAGS and
    the CAR_REFERENCE_STORES tags taking one record name each. A value that is not a number may start with a digit
    (`:CAR_BODY_TYPE 46_CONVERTIBLE`): any name of A-Z, a-z, 0-9 and _ is kept as a string.

    Names must fit the loader's 0x20-byte name read (NUL included). Each :CAR_PERFORMANCE must be one word and one
    number; nothing here interprets them.
    """
    records = parse(text, known_tags, record_tag=CAR_RECORD_TAG, name_bytes=CAR_NAME_BYTES,
                    repeatable=CAR_REPEATABLE_TAGS, blocks=False, name_tags=frozenset(CAR_REFERENCE_STORES), word=NAME)
    for record in records:
        for field in record["repeated"]["CAR_PERFORMANCE"]:
            values = field["values"]
            if len(values) != 2 or not isinstance(values[0], str) or isinstance(values[1], str):
                raise TextDatabaseError(field["line"], ":CAR_PERFORMANCE needs one word and one number")
    return records


def parse_brakes(text, known_tags, stores=None):
    """Return BRAKDATA.DAT's records: parse() with :TYPE records and no blocks or untagged lines.

    Each tag but :INHERIT_TYPE must be one the brake loader stores (BRAKE_FIELD_STORES): the loader's default branch
    would skip any other tag, so it is refused here rather than dropped. Each must hold exactly as many numbers as the
    loader reads for it (one float per stored offset): BRAKE_RADIUS and BRAKE_MAX_FORCE two, the others one. Values
    stay the declared numbers; nothing here interprets them.
    """
    stores = BRAKE_FIELD_STORES if stores is None else stores
    records = parse(text, known_tags, name_bytes=BRAKE_NAME_BYTES, blocks=False)
    for record in records:
        for tag, field in record["fields"].items():
            if tag == "INHERIT_TYPE":
                continue
            if tag not in stores:
                raise TextDatabaseError(field["line"], f":{tag} is not a tag the brake loader stores")
            count = len(stores[tag]["offsets"])
            values = field["values"]
            if len(values) != count or any(isinstance(item, str) for item in values):
                raise TextDatabaseError(field["line"], f":{tag} needs exactly {count} number"
                                                       f"{'s' if count > 1 else ''}, as the brake loader reads {count}")
    return records


def effective_brake_fields(records, stores=None):
    """Return effective_scalars() over the brake store map: for each brake with :INHERIT_TYPE, where each mapped field's
    value comes from. The brake copy writes every stored offset (brake_evidence_problems() checks it), so INHERIT_TYPE
    replaces all of the record's fields, as the tyre scalar copy does."""
    return effective_scalars(records, BRAKE_FIELD_STORES if stores is None else stores)


# One line of a committed .asm export: VA, bytes and the instruction text.
ASM_LINE = re.compile(r"([0-9a-f]{8}) [0-9a-f]+ +(.*?) *\Z")
# Any instruction whose first operand is memory at [edi +/- n] or [edx +/- n] and that writes it.
RECORD_WRITE = re.compile(r"(?:mov|fstp?|fistp?|fbstp|inc|dec|add|sub|and|or|xor|neg|not) (byte|word|dword|qword) ptr "
                          r"\[(edi|edx) ([+-]) (0x[0-9a-f]+)\](?:, .*)?")
SIGNED_JUMPS = {"jl": lambda c: c < 0, "jle": lambda c: c <= 0, "jg": lambda c: c > 0, "jge": lambda c: c >= 0,
                "je": lambda c: c == 0, "jne": lambda c: c != 0}


def asm_lines(text):
    """Return [(va, instruction text)] for each instruction line of a committed .asm export."""
    return [(int(match[1], 16), match[2]) for match in map(ASM_LINE.match, text.splitlines()) if match]


def follow_dispatch(lines, tag_id, head, next_tag, default):
    """Follow a loader's compare tree for one tag ID through a committed disassembly.

    Starting at head, each `cmp eax, <imm>` compares the ID and each signed conditional jump is taken or not.
    Returns (the compares met as [(va, immediate)], the VAs the handler can reach, or None when the ID reaches the
    default branch). The handler is every instruction reachable, through any branch, before it jumps back to next_tag
    or to default.
    """
    order = [va for va, _ in lines]
    text = dict(lines)
    compares, va = dispatch_entry(lines, tag_id, head)
    if va == default:
        return compares, None
    reached, pending = set(), [va]
    while pending:
        va = pending.pop()
        # None: the fall-through past the last exported instruction.
        if va is None or va in reached or va in (next_tag, default):
            continue
        if va not in text:
            raise ValueError(f"the handler reaches 0x{va:08x}, outside the export")
        reached.add(va)
        mnemonic, _, operands = text[va].partition(" ")
        index = order.index(va) + 1
        following = order[index] if index < len(order) else None
        if mnemonic == "jmp":
            pending.append(int(operands, 16))
        elif mnemonic.startswith("j"):
            pending += [int(operands, 16), following]
        elif mnemonic != "ret":
            pending.append(following)
    return compares, reached


def record_writes(lines, reached):
    """Return {va: (width, base, offset)} for each write to [edi + n] or [edx + n] among the reached VAs."""
    writes = {}
    for va, text in lines:
        match = RECORD_WRITE.fullmatch(text) if va in reached else None
        if match:
            width, base, sign, offset = match.groups()
            writes[va] = (width, base, int(offset, 16) * (-1 if sign == "-" else 1))
    return writes


def load_brake_loader_lines(path=REPO_ROOT / "analysis/selected/load_brake_database.asm"):
    return asm_lines(Path(path).read_text())


def brake_dispatch_problems(lines, tag_ids, stores=None, copy=None, dispatch=None):
    """List every way the brake loader's committed disassembly disagrees with BRAKE_FIELD_STORES and BRAKE_COPY.

    Follows the compare tree from BRAKE_DISPATCH's head for every registry ID in tag_ids. A mapped tag must reach a
    handler whose last compare is its mapped one, whose float reader calls are exactly its mapped reads and whose
    writes to the record are exactly its mapped stores; INHERIT_TYPE's handler must call the copy and write nothing;
    every other registry ID must reach the default branch. Every write to [edi + n] anywhere in the loader must be a
    mapped store.
    """
    stores = BRAKE_FIELD_STORES if stores is None else stores
    copy = BRAKE_COPY if copy is None else copy
    dispatch = BRAKE_DISPATCH if dispatch is None else dispatch
    head, next_tag, default = (int(dispatch[key], 16) for key in ("head", "next_tag", "default"))
    text = dict(lines)
    problems = []
    handled = {**stores, copy["tag"]: copy}
    for tag, tag_id in sorted(tag_ids.items(), key=lambda item: item[1]):
        compares, reached = follow_dispatch(lines, tag_id, head, next_tag, default)
        entry = handled.get(tag)
        if reached is None:
            if entry is not None:
                problems.append(f"{tag} (0x{tag_id:x}) reaches the brake loader's default branch, not a handler")
            continue
        if entry is None:
            problems.append(f"registry tag {tag} (0x{tag_id:x}) reaches a brake loader handler but is not mapped")
            continue
        if not compares or compares[-1] != (int(entry["compare"], 16), entry["id"]):
            problems.append(f"{tag}: the last compare on its path is {compares[-1:]}, not cmp eax, 0x{entry['id']:x} "
                            f"at {entry['compare']}")
        writes = record_writes(lines, reached)
        reads = {va for va in reached if text[va] == f"call 0x{FLOAT_READER:x}"}
        if tag == copy["tag"]:
            if writes:
                problems.append(f"INHERIT_TYPE's handler writes the record at {sorted(hex(va) for va in writes)}")
            if int(copy["call"], 16) not in reached or text[int(copy["call"], 16)] != f"call 0x{copy['span'][0]:x}":
                problems.append(f"INHERIT_TYPE's handler does not call the copy at 0x{copy['span'][0]:08x} from "
                                + copy["call"])
            continue
        expected = {int(va, 16): ("dword", "edi", int(offset, 16))
                    for offset, store in entry["offsets"].items() for va in store["sites"]}
        if writes != expected:
            problems.append(f"{tag}: its handler writes {sorted((hex(va), *write) for va, write in writes.items())}, "
                            f"the map says {sorted((hex(va), *write) for va, write in expected.items())}")
        mapped_reads = {int(store["read"], 16) for store in entry["offsets"].values()}
        if reads != mapped_reads:
            problems.append(f"{tag}: its handler calls the float reader at {sorted(hex(va) for va in reads)}, the map "
                            f"says {sorted(hex(va) for va in mapped_reads)}")
    mapped = {int(va, 16) for entry in stores.values() for store in entry["offsets"].values() for va in store["sites"]}
    for va, (_, base, _) in sorted(record_writes(lines, set(text)).items()):
        if base == "edi" and va not in mapped:
            problems.append(f"the brake loader writes the record at 0x{va:08x} ({text[va]}), which is in no mapped tag")
    return problems


def brake_evidence_problems(evidence, tag_ids, stores=None, copy=None, record=None, dispatch=None):
    """List every way BRAKE_FIELD_STORES, BRAKE_RECORD, BRAKE_DISPATCH and BRAKE_COPY lack matching byte-checked sites.

    tag_ids maps tag names to analysis/tags.json registry IDs. Every cited site must be in field-evidence.json inside
    the brake loader (or the copy, or the lookup). The record: the 0x34 allocation passed to 0x0042ed50, the file name
    and its data bytes, the database store, the next-tag read, and the record-creating branch's allocation, link and
    0x14-byte name read into the payload. The default branch: the tag ID kept in ECX and pushed with the message, whose
    data bytes must match, and the jump back to the next tag. Each tag's compare must be `cmp eax, <its registry ID>`
    and any `after_range` site a jg whose claim names the tag; each offset needs a call of the float reader followed,
    before the tag's next read, by an fstp of ST0 at [edi + offset] whose claim names the tag. Every byte-checked
    [edi + n] store in the loader must be mapped. The INHERIT_TYPE path is checked as for gearboxes, and the lookup it
    calls must be LOOKUP_SHAPE over the brake database. In the copy: its register saves, the record kept in EBX, each
    move's load of parent [edx + n] and store at [record + n], each block's size, source, destination and movsd/movsb
    sequence, EAX used as the record only before it is overwritten, and no other store. The bytes the copy writes
    must be the bytes the tags store plus BRAKE_COPIED_ONLY, inside the record and past the name.
    """
    stores = BRAKE_FIELD_STORES if stores is None else stores
    copy = BRAKE_COPY if copy is None else copy
    record = BRAKE_RECORD if record is None else record
    dispatch = BRAKE_DISPATCH if dispatch is None else dispatch
    lookup = int(copy["find_parent"]["target"], 16)
    problems = []
    checks = SiteChecks(evidence, tag_ids, problems, {"brake loader": BRAKE_LOADER_SPAN, "brake copy": copy["span"],
                                                      "brake lookup": (lookup, lookup + LOOKUP_SIZE)})

    checks.exact("Brake allocation size", record["allocation"]["size"], "ba" + BRAKE_RECORD_SIZE.to_bytes(4, "little").hex())
    checks.call("Brake allocation call", record["allocation"]["call"], CREATE_DATABASE)
    file = record["file"]
    checks.exact("Brake file name", file["site"], "ba" + int(file["va"], 16).to_bytes(4, "little").hex())
    if checks.by_va.get(int(file["va"], 16)) != (file["name"].encode("ascii") + b"\0").hex():
        problems.append(f"Brake file name: no byte-checked data {file['name']!r} at {file['va']}")
    database = int(record["database"]["va"], 16)
    checks.exact("Brake database store", record["database"]["site"], "a3" + database.to_bytes(4, "little").hex())
    checks.exact("Brake next-tag mode", record["next_tag"]["mode"], "ba02000000")
    checks.exact("Brake next-tag reader", record["next_tag"]["reader"], "89f0")
    checks.call("Brake next-tag call", record["next_tag"]["call"], NEXT_TAG_READER)
    if record["next_tag"]["mode"] != dispatch["next_tag"]:
        problems.append(f"Brake dispatch: the loop head {dispatch['next_tag']} is not the next-tag read "
                        + record["next_tag"]["mode"])
    checks.call("Brake record allocation", record["allocate"], RECORD_ALLOCATOR)
    checks.exact("Brake record node in EDI", record["node_in_edi"], "89c7")
    checks.call("Brake record link", record["link"], RECORD_LINK)
    checks.exact("Brake payload in EDI", record["payload_in_edi"], "83c720")
    checks.exact("Brake name size", record["name"]["size"], "bb" + BRAKE_NAME_BYTES.to_bytes(4, "little").hex())
    checks.exact("Brake name destination", record["name"]["destination"], "89fa")
    checks.call("Brake name read", record["name"]["call"], STRING_READER)

    checks.exact("Brake dispatch keeps the tag ID in ECX", dispatch["tag_in_ecx"], "89c1")
    checks.exact("Brake default branch tag ID", dispatch["push_tag"], "51")
    message = dispatch["message"]
    checks.exact("Brake default branch message", message["site"], "68" + int(message["va"], 16).to_bytes(4, "little").hex())
    if checks.by_va.get(int(message["va"], 16)) != (message["text"].encode("ascii") + b"\0").hex():
        problems.append(f"Brake default branch message: no byte-checked data {message['text']!r} at {message['va']}")
    if not int(dispatch["default"], 16) <= int(dispatch["push_tag"], 16) < int(message["site"], 16):
        problems.append(f"Brake default branch: {dispatch['push_tag']} and {message['site']} do not follow "
                        + dispatch["default"])
    raw = checks.site("Brake default branch next tag", dispatch["default_next_tag"])
    if raw is not None:
        target = jump_target(raw, int(dispatch["default_next_tag"], 16))
        if target != int(dispatch["next_tag"], 16):
            problems.append(f"Brake default branch: site {dispatch['default_next_tag']} ({raw}) is not a jump back to "
                            + dispatch["next_tag"])

    for tag, entry in stores.items():
        checks.compare(tag, entry)
        if "after_range" in entry:
            raw = checks.site(f"{tag} selecting jg", entry["after_range"])
            if raw is not None and not (re.fullmatch(r"7f[0-9a-f]{2}|0f8f[0-9a-f]{8}", raw)
                                        and checks.about(entry["after_range"], tag)):
                problems.append(f"{tag}: selecting site {entry['after_range']} ({raw}) is not a jg whose claim is "
                                f"about {tag}")
        reads = [int(store["read"], 16) for store in entry["offsets"].values()]
        if reads != sorted(reads):
            problems.append(f"{tag}: its reads are not in value order")
        for index, (offset, store) in enumerate(entry["offsets"].items()):
            checks.call(f"{tag} + {offset} float read", store["read"], FLOAT_READER)
            if store["width"] != "dword" or len(store["sites"]) != 1:
                problems.append(f"{tag} + {offset}: a float read is stored once as a dword")
            following = reads[index + 1] if index + 1 < len(reads) else BRAKE_LOADER_SPAN[1]
            for va in store["sites"]:
                checks.operand(f"{tag} + {offset}", va, {"kind": "store", "width": "dword", "base": "edi",
                                                         "disp": int(offset, 16), "register": "st0"})
                if int(va, 16) in checks.by_va and not checks.about(va, tag):
                    problems.append(f"{tag} + {offset}: the claim at {va} is not about {tag}: "
                                    f"{checks.claims[int(va, 16)]!r}")
                if not reads[index] < int(va, 16) < following:
                    problems.append(f"{tag} + {offset}: store {va} does not follow its read {store['read']} before the "
                                    "tag's next read")

    inherit_path_problems(checks, copy, BRAKE_NAME_BYTES)
    lookup_shape_problems(checks, "brake lookup", lookup, database)
    mapped = {int(va, 16) for entry in stores.values() for store in entry["offsets"].values() for va in store["sites"]}
    for va, raw in sorted(checks.by_va.items()):
        decoded = memory_operand(raw)
        if (BRAKE_LOADER_SPAN[0] <= va < BRAKE_LOADER_SPAN[1] and decoded and decoded["kind"] == "store"
                and decoded["base"] == "edi" and va not in mapped):
            problems.append(f"byte-checked record store at 0x{va:08x} ({raw}) is in no mapped tag")

    span = "brake copy"
    for key, expected in (("push_ebx", "53"), ("push_ecx", "51"), ("push_esi", "56"), ("push_edi", "57"),
                          ("pop_edi", "5f"), ("pop_esi", "5e"), ("pop_ecx", "59"), ("pop_ebx", "5b"), ("ret", "c3")):
        checks.exact(f"Brake copy {key.replace('_', ' ')}", copy["saves"][key], expected, span)
    checks.exact("Brake copy record in EBX", copy["record_in_ebx"], "89c3", span)
    checks.exact("Brake copy EAX overwritten", copy["eax_overwritten"], "89c8", span)
    overwritten = int(copy["eax_overwritten"], 16)
    copied, writes = set(), set()
    for offset, move in copy["moves"].items():
        disp = int(offset, 16)
        checks.operand(f"Brake copy + {offset} load", move["load"],
                       {"kind": "load", "width": "dword", "base": "edx", "disp": disp, "register": move["register"]},
                       span)
        checks.operand(f"Brake copy + {offset} store", move["store"],
                       {"kind": "store", "width": "dword", "base": move["record"], "disp": disp,
                        "register": move["register"]}, span)
        if not int(move["load"], 16) < int(move["store"], 16):
            problems.append(f"Brake copy + {offset}: the store {move['store']} does not follow the load {move['load']}")
        if move["record"] == "eax" and int(move["store"], 16) >= overwritten:
            problems.append(f"Brake copy + {offset}: the store {move['store']} uses EAX after {copy['eax_overwritten']}")
        copied |= set(range(disp, disp + 4))
        writes.add(int(move["store"], 16))
    for offset, block in copy["blocks"].items():
        disp, sites, label = int(offset, 16), block["sites"], f"Brake copy block + {offset}"
        checks.exact(f"{label} size", sites["size"], "b9" + block["size"].to_bytes(4, "little").hex(), span)
        checks.operand(f"{label} source", sites["source"], {"kind": "lea", "register": "esi", "base": "edx",
                                                            "disp": disp}, span)
        checks.operand(f"{label} destination", sites["destination"],
                       {"kind": "lea", "register": "edi", "base": block["record"], "disp": disp}, span)
        for key, expected in (("keep_size", "89c8"), ("dword_count", "c1e902"), ("movsd", "f2a5"),
                              ("remainder", "8ac8"), ("remainder_mask", "80e103"), ("movsb", "f2a4")):
            checks.exact(f"{label} {key.replace('_', ' ')}", sites[key], expected, span)
        if block["record"] == "eax" and int(sites["destination"], 16) >= overwritten:
            problems.append(f"{label}: the destination {sites['destination']} uses EAX after {copy['eax_overwritten']}")
        copied |= set(range(disp, disp + block["size"]))
    for va, raw in sorted(checks.by_va.items()):
        decoded = memory_operand(raw)
        if copy["span"][0] <= va < copy["span"][1] and decoded and decoded["kind"] == "store" and va not in writes:
            problems.append(f"byte-checked copy store at 0x{va:08x} ({raw}) is in no mapped move")

    stored = set(engine_stored_bytes(stores))
    only = {byte for offset in BRAKE_COPIED_ONLY for byte in range(int(offset, 16), int(offset, 16) + 4)}
    if stored - copied:
        problems.append("mapped stores the copy misses: " + byte_ranges(stored - copied))
    if copied - stored != only:
        problems.append(f"the copy writes {byte_ranges(copied - stored) or 'nothing'} that no mapped tag stores; "
                        f"BRAKE_COPIED_ONLY lists {byte_ranges(only) or 'nothing'}")
    outside = {byte for byte in copied if byte < BRAKE_NAME_BYTES or byte >= BRAKE_RECORD_SIZE}
    if outside:
        problems.append("the copy writes the name or past the record: " + byte_ranges(outside))
    return problems


def jump_target(raw, va):
    """Return the target of `jmp rel8` (eb) or `jmp rel32` (e9) at va, else None."""
    data = bytes.fromhex(raw)
    if len(data) == 2 and data[0] == 0xeb:
        return va + 2 + int.from_bytes(data[1:], "little", signed=True)
    if len(data) == 5 and data[0] == 0xe9:
        return (va + 5 + int.from_bytes(data[1:], "little", signed=True)) & 0xFFFFFFFF
    return None


def brake_layout_problems(header, stores=None):
    """List every mapped brake offset, and each BRAKE_COPIED_ONLY dword, that disagrees with Fr3BrakeRecord in
    recovered/fr3_database_layouts.h."""
    stores = BRAKE_FIELD_STORES if stores is None else stores
    expected = [(f"{tag} + {offset}", offset, store["field"], 4)
                for tag, entry in stores.items() for offset, store in entry["offsets"].items()]
    expected += [(f"copied only + {offset}", offset, field, 4) for offset, field in BRAKE_COPIED_ONLY.items()]
    return layout_problems(header, "Fr3BrakeRecord", BRAKE_RECORD_SIZE, expected)


def unmapped_brake_tags(stores=None):
    """Return the BRAKE_TAGS with no mapped store and the mapped tags outside BRAKE_TAGS, as two sorted lists."""
    stores = BRAKE_FIELD_STORES if stores is None else stores
    return sorted(BRAKE_TAGS - set(stores)), sorted(set(stores) - BRAKE_TAGS)


def body_value_count(entry):
    """How many values a BODY_FIELD_STORES tag's handler reads: one per store with a reader call."""
    return sum(1 for store in entry["offsets"].values() if "read" in store)


def body_dispatch_counts(entry):
    """Return (words, numbers) a BODY_DISPATCH_ONLY tag's handler reads inline: its enum reads, then its float reads."""
    return entry["reads"].get("enum", 0), entry["reads"].get("float", 0)


def bumper_values(tokens, line):
    """Return BUMPER_HEIGHT's numbers from its tokens, the first of which may end in the comma the demo writes."""
    numbers = [token[:-1] if index == 0 and token.endswith(",") else token for index, token in enumerate(tokens)]
    if any("," in token for token in numbers):
        raise TextDatabaseError(line, ":BUMPER_HEIGHT allows one comma, after its first value")
    return numbers


def parse_bodies(text, known_tags, stores=None, dispatch_only=None):
    """Return BODYDATA.DAT's records in file order.

    The grammar is parse()'s for :TYPE records, comments, :INHERIT_TYPE and :END, with these differences:
      * Every tag but :TYPE, :INHERIT_TYPE and :END must be one the body loader dispatches: a BODY_FIELD_STORES tag,
        kept once per record in `fields`, or a BODY_DISPATCH_ONLY tag. A registered tag that reaches the loader's
        default branch (`:POSITION` outside a block, say) is refused rather than dropped.
      * A BODY_FIELD_STORES tag needs exactly as many values as its handler reads (body_value_count()): numbers, or
        one name of letters, digits and underscores that fits the 0x14-byte read for OBJECT_3D_SHAPE. BUMPER_HEIGHT's
        first value may end in a comma (`0.42, 0.42`); its tokens are also kept as `written`. A second declaration
        of one in the same record is refused.
      * MASS and COLLISION_SPHERE may repeat. Each line is kept, in file order, in the record's `repeated` lists: MASS
        as one word and four numbers, COLLISION_SPHERE as four numbers, as many as their handlers read. The MASS word
        is kept as written; nothing here resolves it.
      * :AEROFOIL takes no values and opens a block that must hold exactly AEROFOIL_BLOCK: an indented `:TYPE <WORD>`
        and four `:POSITION` lines of three numbers. That :TYPE does not start a record. Each block is kept in
        `aerofoils` as its line and its declarations. A block cut short by another tag, :END or the end of the file
        is refused.
      * A line that does not start with a tag is refused.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    dispatch_only = BODY_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    records, names = [], set()
    record = block = ended = None
    last = 0
    for line, tokens in lines_of(text):
        last = line
        if not tokens:
            continue
        if ended:
            raise TextDatabaseError(line, f"content after :END on line {ended}")
        head = tokens[0]
        if not head.startswith(":"):
            raise TextDatabaseError(line, "line does not start with a :TAG")
        tag, values = head[1:], tokens[1:]
        if block is not None:
            expected, kind, count = AEROFOIL_BLOCK[len(block["declarations"])]
            if tag != expected:
                raise TextDatabaseError(line, f":AEROFOIL block from line {block['line']} expects :{expected} here, "
                                              f"not :{tag}")
            if kind == "word":
                if len(values) != count or not WORD.match(values[0]):
                    raise TextDatabaseError(line, f":{tag} in an :AEROFOIL block needs exactly one word")
                parsed = list(values)
            else:
                parsed = [number(token, line) for token in values]
                if len(parsed) != count:
                    raise TextDatabaseError(line, f":{tag} in an :AEROFOIL block needs exactly {count} numbers")
            block["declarations"].append({"tag": tag, "line": line, "values": parsed})
            if len(block["declarations"]) == len(AEROFOIL_BLOCK):
                block = None
            continue
        if tag == "TYPE":
            if len(values) != 1:
                raise TextDatabaseError(line, ":TYPE needs exactly one name")
            name = values[0]
            if not NAME.match(name):
                raise TextDatabaseError(line, f"record name {name!r} has characters other than A-Z, a-z, 0-9 and _")
            if len(name.encode("ascii")) >= BODY_NAME_BYTES:
                raise TextDatabaseError(line, f"record name {name!r} does not fit char[{BODY_NAME_BYTES}]")
            if name in names:
                raise TextDatabaseError(line, f"duplicate record name {name!r}")
            record = {"type": name, "line": line, "fields": {},
                      "repeated": {tag: [] for tag in sorted(dispatch_only) if tag != "AEROFOIL"}, "aerofoils": []}
            records.append(record)
            names.add(name)
            continue
        if tag == "END":
            if values:
                raise TextDatabaseError(line, ":END takes no values")
            ended = line
            continue
        if record is None:
            raise TextDatabaseError(line, "content before the first :TYPE")
        if tag not in known_tags:
            raise TextDatabaseError(line, f"unknown tag {tag!r}")
        if tag == "AEROFOIL" and "AEROFOIL" in dispatch_only:
            if values:
                raise TextDatabaseError(line, ":AEROFOIL takes no inline values")
            block = {"line": line, "declarations": []}
            record["aerofoils"].append(block)
            continue
        if tag in dispatch_only:
            words, numbers = body_dispatch_counts(dispatch_only[tag])
            if (len(values) != words + numbers or not all(WORD.match(token) for token in values[:words])):
                raise TextDatabaseError(line, f":{tag} needs {words} word{'s' if words != 1 else ''} and {numbers} "
                                              f"numbers, as the body loader reads them")
            parsed = values[:words] + [number(token, line) for token in values[words:]]
            record["repeated"][tag].append({"line": line, "values": parsed})
            continue
        if tag != "INHERIT_TYPE" and tag not in stores:
            raise TextDatabaseError(line, f":{tag} is not a tag the body loader dispatches")
        if tag in record["fields"]:
            raise TextDatabaseError(line, f"duplicate tag {tag!r} in record {record['type']!r}")
        field = {"line": line}
        if tag == "INHERIT_TYPE":
            if len(values) != 1:
                raise TextDatabaseError(line, ":INHERIT_TYPE needs exactly one name")
            if values[0] not in names or values[0] == record["type"]:
                raise TextDatabaseError(line, f"inherits {values[0]!r}, which is not an earlier record")
            field["values"] = list(values)
        elif any(store.get("reader") == "string" for store in stores[tag]["offsets"].values()):
            if len(values) != 1 or not NAME.match(values[0]):
                raise TextDatabaseError(line, f":{tag} needs exactly one name of A-Z, a-z, 0-9 and _")
            if len(values[0].encode("ascii")) >= BODY_NAME_BYTES:
                raise TextDatabaseError(line, f":{tag} name {values[0]!r} does not fit the {BODY_NAME_BYTES}-byte "
                                              "read")
            field["values"] = list(values)
        else:
            count = body_value_count(stores[tag])
            tokens_ = bumper_values(values, line) if tag == "BUMPER_HEIGHT" else values
            if len(tokens_) != count:
                raise TextDatabaseError(line, f":{tag} needs exactly {count} number{'s' if count > 1 else ''}, as "
                                              f"the body loader reads {count}")
            field["values"] = [number(token, line) for token in tokens_]
            if tokens_ != values:
                field["written"] = list(values)
        record["fields"][tag] = field
    if block is not None:
        raise TextDatabaseError(last, f"file ends inside the :AEROFOIL block from line {block['line']}")
    if not ended:
        raise TextDatabaseError(last, "missing :END")
    return records


def body_copy_kinds(stores=None, copy=None):
    """Return {tag: how INHERIT_TYPE's copy treats it} for each BODY_FIELD_STORES tag, from the copy map.

    "copied" when the copy's moves, block or factors write every byte the tag stores, "copied when empty" for the
    `shape` name, "not copied" when the copy writes none of them. Anything else raises: a tag half copied would need
    its own rule.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    copy = BODY_COPY if copy is None else copy
    copied = set(body_copy_bytes(copy))
    shape = int(copy["shape"]["offset"], 16)
    kinds = {}
    for tag, entry in stores.items():
        written = set(body_stored_bytes({tag: entry}))
        if shape in written:
            if written != set(range(shape, shape + BODY_WIDTHS["name"])):
                raise ValueError(f"{tag}: the copy's conditional name copy does not cover exactly what it stores")
            kinds[tag] = "copied when empty"
        elif written <= copied:
            kinds[tag] = "copied"
        elif not written & copied:
            kinds[tag] = "not copied"
        else:
            raise ValueError(f"{tag}: the copy writes {byte_ranges(written & copied)} of what it stores, not all")
    return kinds


def body_stored_bytes(stores=None):
    """Return {payload byte offset: tag} for every byte BODY_FIELD_STORES says a tag writes."""
    stores = BODY_FIELD_STORES if stores is None else stores
    return {byte: tag for tag, entry in stores.items() for offset, store in entry["offsets"].items()
            for byte in range(int(offset, 16), int(offset, 16) + BODY_WIDTHS[store["width"]])}


def body_copy_bytes(copy=None):
    """Return the payload bytes BODY_COPY writes unconditionally: its moves, block and factors (not `list`/`shape`)."""
    copy = BODY_COPY if copy is None else copy
    written = {byte for offset, move in copy["moves"].items()
               for byte in range(int(offset, 16), int(offset, 16) + BODY_WIDTHS[move["width"]])}
    block = int(copy["block"]["offset"], 16)
    written |= set(range(block, block + copy["block"]["size"]))
    return written | {byte for factor in copy["factors"].values()
                      for byte in range(int(factor["offset"], 16), int(factor["offset"], 16) + 4)}


def body_zero_dimensions(values):
    """Whether DIMENSIONS's three values are all zero, which makes its handler call BODY_DIMENSIONS_HELPER."""
    return all(value == 0 for value in values)


def body_field(tag, origin, chain, stores=None):
    """One effective body field: where its value comes from, or that nobody declares it (zero-filled)."""
    stores = BODY_FIELD_STORES if stores is None else stores
    entry = scalar_field(tag, origin, chain, stores)
    if tag == "DIMENSIONS" and origin is not None and body_zero_dimensions(origin["values"]):
        entry["recomputed_by"] = BODY_DIMENSIONS_ROUTINE
    return entry


BODY_DIMENSIONS_ROUTINE = "0x005206f0"
BODY_LIST_TAGS = ("AEROFOIL", "COLLISION_SPHERE", "MASS")


def effective_body_fields(records, stores=None, copy=None):
    """Return, for each body with :INHERIT_TYPE, where each BODY_FIELD_STORES field's value comes from.

    Replays the loader in file order. Each record starts zero-filled; each mapped tag stores its declaration; at
    INHERIT_TYPE the copy (body_copy_kinds()) overwrites every "copied" field with the parent's effective one, listing
    a declaration it replaces under `overwritten`; leaves OBJECT_3D_SHAPE alone when the record already declared one
    (listed under `kept`) and copies the parent's otherwise; and never touches GENERIC_BODY_FLAG. A MODEL_CD_FACTOR or
    MODEL_DOWNFORCE_FACTOR the record declared above 0.0 before the INHERIT_TYPE line makes the copy call its
    "Possibly overwriting" warning: each is listed under `warnings`. A DIMENSIONS value whose declaration is all
    zeros carries `recomputed_by`, the routine that rewrites it from the record's COLLISION_SPHERE list. The list tags
    (BODY_LIST_TAGS) are listed under `unresolved`: how they combine with a parent's is left to the next slice.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    copy = BODY_COPY if copy is None else copy
    kinds = body_copy_kinds(stores, copy)
    by_name = {record["type"]: record for record in records}
    order = {record["type"]: i for i, record in enumerate(records)}
    state, entries = {}, {}
    for record in records:
        name = record["type"]
        current, overwritten, kept, warnings = {}, [], [], []
        for tag, field in sorted(record["fields"].items(), key=lambda item: item[1]["line"]):
            if tag != "INHERIT_TYPE":
                current[tag] = {"source": name, "source_line": field["line"], "values": field["values"],
                                "path": [name]}
                continue
            parent = field["values"][0]
            if parent not in state:
                raise TextDatabaseError(field["line"], f"{name!r} inherits {parent!r}, which is not an earlier record")
            for key in stores:
                if kinds[key] == "not copied":
                    continue
                if kinds[key] == "copied when empty" and key in current:
                    kept.append({"tag": key, "line": current[key]["source_line"], "values": current[key]["values"]})
                    continue
                inherited = state[parent].get(key)
                if key in copy["factors"] and key in current and current[key]["values"][0] > 0:
                    warnings.append({"tag": key, "line": field["line"], "current": current[key]["values"][0],
                                     "current_line": current[key]["source_line"],
                                     "new": inherited["values"][0] if inherited else 0.0})
                if key in current:
                    overwritten.append({"tag": key, "line": current[key]["source_line"],
                                        "values": current[key]["values"]})
                if inherited is None:
                    current.pop(key, None)
                else:
                    current[key] = {**inherited, "path": [name, *inherited["path"]]}
        state[name] = current
        inherit = record["fields"].get("INHERIT_TYPE")
        if inherit is None:
            continue
        chain = inherit_chain(record, by_name, order)
        entries[name] = {"inherit_type": {"line": inherit["line"], "parent": inherit["values"][0]},
                         "fields": {tag: body_field(tag, current.get(tag), chain, stores) for tag in stores},
                         "overwritten": sorted(overwritten, key=lambda item: item["line"]),
                         "kept": kept, "warnings": warnings, "unresolved": list(BODY_LIST_TAGS)}
    return entries


def body_fields_by_recursion(records, stores=None, copy=None):
    """Derive each inheriting body's effective fields a second way, parent first, independent of the replay.

    A field the copy never writes is the record's own declaration or nothing. OBJECT_3D_SHAPE is the record's own
    whenever it declares one (before INHERIT_TYPE the copy keeps it, after it the declaration replaces the copy) and
    the parent's otherwise. Any other field is the record's own when declared after INHERIT_TYPE (or when the record
    has none), and otherwise the parent's.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    kinds = body_copy_kinds(stores, copy)
    by_name = {record["type"]: record for record in records}
    order = {record["type"]: i for i, record in enumerate(records)}

    def origin(name, tag):
        record = by_name[name]
        inherit, own = record["fields"].get("INHERIT_TYPE"), record["fields"].get(tag)
        mine = own and {"source": name, "source_line": own["line"], "values": own["values"], "path": [name]}
        if kinds[tag] == "not copied" or inherit is None:
            return mine
        if own is not None and (kinds[tag] == "copied when empty" or own["line"] > inherit["line"]):
            return mine
        found = origin(inherit["values"][0], tag)
        return found and {**found, "path": [name, *found["path"]]}

    return {record["type"]: {tag: body_field(tag, origin(record["type"], tag), inherit_chain(record, by_name, order),
                                             stores)
                             for tag in stores}
            for record in records if "INHERIT_TYPE" in record["fields"]}


def check_effective_body_fields(records, effective, stores=None):
    """Compare effective_body_fields() with body_fields_by_recursion(); refuse any difference."""
    expected = body_fields_by_recursion(records, stores)
    require(set(effective) == set(expected), "Body effective field record set mismatch")
    for name, fields in expected.items():
        require(effective[name]["fields"] == fields, "Body effective fields disagree with the parent-first "
                                                     "derivation: " + name)


def body_inherit_warnings(effective):
    """Return [(record, tag, INHERIT_TYPE line)] for every "Possibly overwriting" warning the copy would give."""
    return [(name, warning["tag"], warning["line"]) for name, entry in effective.items()
            for warning in entry["warnings"]]


def body_operand(raw):
    """memory_operand(), plus the two forms only the body loader uses: `mov byte [base], reg8` with no displacement
    (GENERIC_BODY_FLAG's `88 02`) and `mov word [base + disp], imm16` (66 c7 /0)."""
    data = bytes.fromhex(raw)
    if len(data) >= 4 and data[:2] == b"\x66\xc7":
        mod, reg, rm = data[2] >> 6, (data[2] >> 3) & 7, data[2] & 7
        size = 1 if mod == 1 else 4
        if reg == 0 and mod in (1, 2) and rm != 4 and len(data) == 3 + size + 2:
            return {"kind": "store", "width": "word", "base": REGISTERS[rm],
                    "disp": int.from_bytes(data[3:3 + size], "little", signed=True),
                    "register": int.from_bytes(data[3 + size:], "little")}
        return None
    if len(data) == 2 and data[0] in (0x88, 0x89, 0x8a, 0x8b):
        mod, reg, rm = data[1] >> 6, (data[1] >> 3) & 7, data[1] & 7
        if mod == 0 and rm not in (4, 5):
            kind, width = MEMORY_OPCODES[data[0]]
            return {"kind": kind, "width": width, "base": REGISTERS[rm], "disp": 0,
                    "register": (BYTE_REGISTERS if width == "byte" else REGISTERS)[reg]}
        return None
    return memory_operand(raw)


class BodyChecks(SiteChecks):
    """SiteChecks decoding with body_operand(), with helpers for the body loader's record and stack-slot loads."""

    def operand(self, label, va, expected, where=None):
        raw = self.site(label, va, where)
        decoded = raw and body_operand(raw)
        if raw is not None and (not decoded or any(decoded[key] != value for key, value in expected.items())):
            shown = ", ".join(f"{key} {value if isinstance(value, str) else hex(value)}" for key, value in expected.items())
            self.problems.append(f"{label}: site {va} ({raw}) is not a {shown} instruction")
            return None
        return decoded

    def slot_load(self, label, va, disp, where=None, register=None):
        """A `mov <register>, dword [ebp + disp]`; returns the register it loads, or None."""
        expected = {"kind": "load", "width": "dword", "base": "ebp", "disp": disp}
        if register is not None:
            expected["register"] = register
        decoded = self.operand(label, va, expected, where)
        return decoded and decoded["register"]

    def jump_to(self, label, va, condition, target, where=None):
        """A conditional jump (`condition` as in JUMP_CONDITIONS, or "ae" for 73 rel8) from va to target."""
        raw = self.site(label, va, where)
        if raw is None:
            return
        data = bytes.fromhex(raw)
        if condition == "ae":
            decoded = (("ae", va_int(va) + 2 + int.from_bytes(data[1:], "little", signed=True))
                       if len(data) == 2 and data[0] == 0x73 else None)
        else:
            decoded = conditional_jump(raw, va_int(va))
            decoded = decoded and decoded[:2]
        if decoded != (condition, va_int(target)):
            self.problems.append(f"{label}: site {va} ({raw}) is not a j{condition} to {target}")

    def ordered(self, label, *sites):
        """Each site comes before the next."""
        values = [va_int(site) for site in sites]
        if values != sorted(values) or len(set(values)) != len(values):
            self.problems.append(f"{label}: sites {', '.join(sites)} are not in that order")


def va_int(va):
    return int(va, 16) if isinstance(va, str) else va


def modrm_disp8(opcode, field, base, disp):
    """The hex bytes of `<opcode> /field [base + disp8]`."""
    return f"{opcode}{0x40 | field << 3 | REGISTERS.index(base):02x}{disp & 0xff:02x}"


BODY_SLOTS = {"record": BODY_RECORD_SLOT, "copy record": -0x18, "copy parent": -0x14}
READERS = {"float": FLOAT_READER, "integer": INTEGER_READER, "string": STRING_READER}


def body_store_problems(checks, tag, entry, next_tag):
    """Check one BODY_FIELD_STORES tag's compare, selecting jump and stores in checks's default (loader) span."""
    problems = checks.problems
    checks.compare(tag, entry)
    if "after_range" in entry:
        raw = checks.site(f"{tag} selecting jg", entry["after_range"])
        if raw is not None and not (re.fullmatch(r"7f[0-9a-f]{2}|0f8f[0-9a-f]{8}", raw)
                                    and checks.about(entry["after_range"], tag)):
            problems.append(f"{tag}: selecting site {entry['after_range']} ({raw}) is not a jg whose claim is about "
                            f"{tag}")
    reads = [store["read"] for store in entry["offsets"].values() if "read" in store]
    if [va_int(va) for va in reads] != sorted(va_int(va) for va in reads):
        problems.append(f"{tag}: its reads are not in value order")
    for offset, store in entry["offsets"].items():
        label, disp, reader = f"{tag} + {offset}", int(offset, 16), store["reader"]
        if store["width"] != {"integer": "byte", "string": "name"}.get(reader, "dword") or len(store["sites"]) != 1:
            problems.append(f"{label}: a {reader} value is stored once, as a "
                            + {"integer": "byte", "string": "name"}.get(reader, "dword"))
            continue
        site = store["sites"][0]
        if va_int(site) in checks.by_va and not checks.about(site, tag):
            problems.append(f"{label}: the claim at {site} is not about {tag}: {checks.claims.get(va_int(site))!r}")
        register = checks.slot_load(f"{label} record", store["record"], BODY_RECORD_SLOT)
        if reader in READERS:
            checks.call(f"{label} {reader} read", store["read"], READERS[reader])
        if reader in ("float", "integer") and register is not None:
            if va_int(store["record"]) < va_int(store["read"]) and register != "edx":
                problems.append(f"{label}: the record is loaded into {register} at {store['record']}, before the "
                                f"{reader} read at {store['read']}, which keeps EDX only")
        if reader == "integer":
            checks.operand(label, site, {"kind": "store", "width": "byte", "base": register or "?", "disp": disp,
                                         "register": "al"})
            checks.ordered(f"{label} read and store", store["read"], site)
        elif reader == "constant":
            checks.operand(label, site, {"kind": "store", "width": "dword", "base": register or "?", "disp": disp,
                                         "register": store["value"]})
        elif reader == "float" and "spill" in store:
            spilled = checks.operand(f"{label} spill", store["spill"], {"kind": "store", "width": "dword",
                                                                        "base": "ebp", "register": "st0"})
            if spilled:
                checks.slot_load(f"{label} reload", store["reload"], spilled["disp"], register="eax")
            checks.operand(label, site, {"kind": "store", "width": "dword", "base": register or "?", "disp": disp,
                                         "register": "eax"})
            checks.ordered(f"{label} read, spill, reload and store", store["read"], store["spill"], store["reload"],
                           site)
        elif reader == "float":
            checks.operand(label, site, {"kind": "store", "width": "dword", "base": register or "?", "disp": disp,
                                         "register": "st0"})
            checks.ordered(f"{label} read, record and store", store["read"], store["record"], site)
        elif reader == "string":
            checks.exact(f"{label} name size", store["size"], "bb" + BODY_NAME_BYTES.to_bytes(4, "little").hex())
            buffer = checks.operand(f"{label} buffer", store["buffer"], {"kind": "lea", "register": "edx",
                                                                        "base": "ebp"})
            if buffer:
                checks.operand(f"{label} copy source", store["source"], {"kind": "lea", "register": "ebx",
                                                                         "base": "ebp", "disp": buffer["disp"]})
            if register != "eax":
                problems.append(f"{label}: the string copy's destination is not the record loaded into EAX")
            checks.exact(f"{label} copy destination", store["destination"], f"83c0{disp:02x}")
            checks.call(f"{label} string copy", site, STRING_COPY)
            checks.ordered(f"{label} read, record, destination and copy", store["read"], store["record"],
                           store["destination"], site)
            checks.ordered(f"{label} source and copy", store["source"], site)
        else:
            problems.append(f"{label}: unknown reader {reader!r}")
    if "when_zero" in entry:
        zero, spills = entry["when_zero"], [entry["offsets"][offset].get("spill") for offset in ("0x4c", "0x50", "0x54")]
        disps = []
        for spill in spills:
            decoded = spill and body_operand(checks.by_va.get(va_int(spill), ""))
            disps.append(decoded["disp"] if decoded else None)
        if None in disps:
            problems.append(f"{tag}: its zero test needs the three spilled values")
            return
        checks.slot_load(f"{tag} zero test bits", zero["bits"], disps[0], register="esi")
        checks.exact(f"{tag} zero test of the first value", zero["tests"][0], "f7c6ffffff7f")
        for index, disp in enumerate(disps[1:], 1):
            checks.exact(f"{tag} zero test of value {index + 1}", zero["tests"][index], f"f745{disp & 0xff:02x}ffffff7f")
        for index, skip in enumerate(zero["skips"]):
            checks.jump_to(f"{tag} zero test {index + 1} skip", skip, "ne", next_tag)
        checks.ordered(f"{tag} zero tests", zero["bits"], *(site for pair in zip(zero["tests"], zero["skips"],
                                                                                 strict=True) for site in pair),
                       zero["record"], zero["call"])
        checks.slot_load(f"{tag} zero test record", zero["record"], BODY_RECORD_SLOT, register="eax")
        checks.call(f"{tag} zero test call", zero["call"], BODY_DIMENSIONS_ROUTINE)


def body_evidence_problems(evidence, tag_ids, stores=None, dispatch_only=None, record=None, dispatch=None, copy=None):
    """List every way the body maps lack matching byte-checked sites in field-evidence.json.

    tag_ids maps tag names to analysis/tags.json registry IDs. Every cited site must be byte-checked inside the routine
    it belongs to: the loader, the copy, the lookup, the DIMENSIONS helper, the string copy or a reader. Checked:
      * the record: the 0x78 allocation passed to 0x0042ed50, the file name and its data bytes, the database store,
        the reader kept at [ebp - 0x18] and the next-tag read; the record-creating branch's compare (-0xe) and jg,
        allocation, link, payload in ECX kept at BODY_RECORD_SLOT, 0x14-byte name read into payload + 1, and each
        `initial` store; the closing compare (-0xb);
      * the default branch: the tag ID kept in ESI and pushed with the message, whose bytes must match, and the jump
        back;
      * each BODY_FIELD_STORES tag (body_store_problems()): its compare against its registry ID, its selecting jg,
        and for each offset its record load from BODY_RECORD_SLOT, its reader call and a store of that reader's value
        at [record register + offset], in order; a record loaded before the read must be in EDX, which both readers
        keep (READERS_KEEP_EDX); DIMENSIONS's zero test and helper call;
      * each BODY_DISPATCH_ONLY tag: its compare, its selecting jump (a jg or jne whose claim names it), its listed
        reader calls and each record write after a record load;
      * INHERIT_TYPE: its compare and jg, the parent name read and lookup, the parent kept in ECX and passed in EDX,
        the record passed in EAX, the copy call, the parent stored at record + 0x18 and the jump back; the lookup's
        BODY_LOOKUP_SHAPE;
      * the copy (body_copy_problems());
      * the DIMENSIONS helper's record in EBX, its + 0x28 read and its four stores, and nothing else stored through
        EBX; the string copy's STRING_COPY_SHAPE; each reader's EDX save and restores.
    Every byte-checked store through a register other than EBP or ESP in the loader must be mapped.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    dispatch_only = BODY_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    record = BODY_RECORD if record is None else record
    dispatch = BODY_DISPATCH if dispatch is None else dispatch
    copy = BODY_COPY if copy is None else copy
    problems = []
    helper = BODY_DIMENSIONS_HELPER
    checks = BodyChecks(evidence, tag_ids, problems, {
        "body loader": BODY_LOADER_SPAN, "body copy": copy["span"], "body lookup": BODY_LOOKUP["span"],
        "dimensions helper": helper["span"], "string copy": (STRING_COPY, STRING_COPY + 0x25),
        "integer reader": (INTEGER_READER, 0x0042E672), "float reader": (FLOAT_READER, 0x0042E6F8)})
    next_tag = dispatch["next_tag"]

    checks.exact("Body allocation size", record["allocation"]["size"], "ba" + BODY_RECORD_SIZE.to_bytes(4, "little").hex())
    checks.call("Body allocation call", record["allocation"]["call"], CREATE_DATABASE)
    file = record["file"]
    checks.exact("Body file name", file["site"], "ba" + int(file["va"], 16).to_bytes(4, "little").hex())
    problem = data_string_problem(checks, "Body file name", {"va": file["va"], "text": file["name"]})
    if problem:
        problems.append(problem)
    database = int(record["database"]["va"], 16)
    checks.exact("Body database store", record["database"]["site"], "a3" + database.to_bytes(4, "little").hex())
    checks.operand("Body reader kept", record["reader"], {"kind": "store", "width": "dword", "base": "ebp",
                                                          "disp": -0x18, "register": "eax"})
    checks.exact("Body next-tag mode", record["next_tag"]["mode"], "ba02000000")
    checks.slot_load("Body next-tag reader", record["next_tag"]["reader"], -0x18, register="eax")
    checks.call("Body next-tag call", record["next_tag"]["call"], NEXT_TAG_READER)
    if record["next_tag"]["mode"] != next_tag:
        problems.append(f"Body dispatch: the loop head {next_tag} is not the next-tag read {record['next_tag']['mode']}")
    for key in ("type", "end"):
        raw = checks.site(f"Body {key} compare", record[key]["compare"])
        if raw is not None and compare_immediate(raw) != record[key]["id"]:
            problems.append(f"Body {key} compare: site {record[key]['compare']} ({raw}) is not cmp eax, "
                            f"{record[key]['id']}")
    raw = checks.site("Body record-creating jg", record["type"]["after_range"])
    if raw is not None and not re.fullmatch(r"7f[0-9a-f]{2}|0f8f[0-9a-f]{8}", raw):
        problems.append(f"Body record-creating jg: site {record['type']['after_range']} ({raw}) is not a jg")
    checks.call("Body record allocation", record["allocate"], RECORD_ALLOCATOR)
    checks.exact("Body record node in ECX", record["node_in_ecx"], "89c1")
    checks.call("Body record link", record["link"], RECORD_LINK)
    checks.exact("Body payload in ECX", record["payload_in_ecx"], "83c120")
    checks.operand("Body record kept", record["kept"], {"kind": "store", "width": "dword", "base": "ebp",
                                                        "disp": BODY_RECORD_SLOT, "register": "ecx"})
    checks.exact("Body name size", record["name"]["size"], "bb" + BODY_NAME_BYTES.to_bytes(4, "little").hex())
    checks.operand("Body name destination", record["name"]["destination"],
                   {"kind": "lea", "register": "edx", "base": "ecx", "disp": BODY_NAME_OFFSET})
    checks.call("Body name read", record["name"]["call"], STRING_READER)
    checks.ordered("Body record-creating branch", record["allocate"], record["node_in_ecx"], record["link"],
                   record["payload_in_ecx"], record["kept"], record["name"]["destination"], record["name"]["call"])
    checks.exact("Body record copied into EDX", record["record_in_edx"], "89ca")
    for offset, initial in record["initial"].items():
        start = int(offset, 16)
        for va in initial["sites"]:
            decoded = checks.operand(f"Body initial + {offset}", va, {"kind": "store"})
            if decoded and not (decoded["base"] in ("ecx", "edx") and start <= decoded["disp"] < start + initial["width"]
                                and (decoded["base"] == "ecx" or va_int(va) > va_int(record["record_in_edx"]))):
                problems.append(f"Body initial + {offset}: site {va} does not store into record + {offset}..+ "
                                f"0x{start + initial['width'] - 1:x}")

    checks.exact("Body dispatch keeps the tag ID in ESI", dispatch["tag_in_esi"], "89c6")
    checks.exact("Body default branch tag ID", dispatch["push_tag"], "56")
    message = dispatch["message"]
    checks.exact("Body default branch message", message["site"], "68" + int(message["va"], 16).to_bytes(4, "little").hex())
    problem = data_string_problem(checks, "Body default branch message", message)
    if problem:
        problems.append(problem)
    checks.ordered("Body default branch", dispatch["default"], dispatch["push_tag"], message["site"],
                   dispatch["default_next_tag"])
    raw = checks.site("Body default branch next tag", dispatch["default_next_tag"])
    if raw is not None and jump_target(raw, va_int(dispatch["default_next_tag"])) != va_int(next_tag):
        problems.append(f"Body default branch: site {dispatch['default_next_tag']} ({raw}) is not a jump back to "
                        + next_tag)

    for tag, entry in stores.items():
        body_store_problems(checks, tag, entry, next_tag)
    reader_calls = {"float": FLOAT_READER, "enum": ENUM_READER, "next_tag": NEXT_TAG_READER}
    for tag, entry in dispatch_only.items():
        checks.compare(tag, entry)
        jump = entry.get("after_range") or entry.get("select")
        pattern = r"7f[0-9a-f]{2}|0f8f[0-9a-f]{8}" if "after_range" in entry else r"75[0-9a-f]{2}|0f85[0-9a-f]{8}"
        raw = checks.site(f"{tag} selecting jump", jump)
        if raw is not None and not (re.fullmatch(pattern, raw) and checks.about(jump, tag)):
            problems.append(f"{tag}: selecting site {jump} ({raw}) is not a "
                            f"{'jg' if 'after_range' in entry else 'jne'} whose claim is about {tag}")
        elif raw is not None and len(raw) // 2 + va_int(jump) != va_int(entry["handler"]):
            problems.append(f"{tag}: its handler {entry['handler']} does not follow its selecting jump {jump}")
        for key in ("first_read", "second_read"):
            if key in entry:
                kind = "next_tag" if key == "first_read" and "next_tag" in entry["reads"] else "enum"
                checks.call(f"{tag} {key.replace('_', ' ')}", entry[key], reader_calls[kind])
        for offset, write in entry["record_writes"].items():
            register = checks.slot_load(f"{tag} + {offset} record", write["record"], BODY_RECORD_SLOT)
            checks.operand(f"{tag} + {offset}", write["site"], {"kind": "store", "width": "dword",
                                                                "base": register or "?", "disp": int(offset, 16)})
            checks.ordered(f"{tag} + {offset} record and write", write["record"], write["site"])
            if va_int(write["site"]) in checks.by_va and not checks.about(write["site"], tag):
                problems.append(f"{tag} + {offset}: the claim at {write['site']} is not about {tag}")

    checks.compare(copy["tag"], copy)
    raw = checks.site("INHERIT_TYPE selecting jg", copy["after_range"])
    if raw is not None and not (re.fullmatch(r"7f[0-9a-f]{2}|0f8f[0-9a-f]{8}", raw)
                                and checks.about(copy["after_range"], "INHERIT_TYPE")):
        problems.append(f"INHERIT_TYPE: selecting site {copy['after_range']} ({raw}) is not a jg whose claim is about "
                        "INHERIT_TYPE")
    name = copy["read_name"]
    checks.exact("INHERIT_TYPE name size", name["size"], "bb" + BODY_NAME_BYTES.to_bytes(4, "little").hex())
    buffer = checks.operand("INHERIT_TYPE name buffer", name["buffer"], {"kind": "lea", "register": "edx",
                                                                        "base": "ebp"})
    checks.call("INHERIT_TYPE name read", name["call"], STRING_READER)
    find = copy["find_parent"]
    if buffer:
        checks.operand("INHERIT_TYPE parent name", find["name"], {"kind": "lea", "register": "eax", "base": "ebp",
                                                                  "disp": buffer["disp"]})
    checks.call("INHERIT_TYPE parent lookup", find["call"], find["target"])
    if find["target"] != BODY_LOOKUP["routine"]:
        problems.append(f"INHERIT_TYPE: the parent lookup {find['target']} is not BODY_LOOKUP")
    checks.exact("INHERIT_TYPE parent in ECX", copy["arguments"]["parent_in_ecx"], "89c1")
    checks.exact("INHERIT_TYPE parent in EDX", copy["arguments"]["parent_in_edx"], "89c2")
    checks.slot_load("INHERIT_TYPE record in EAX", copy["arguments"]["record_in_eax"], BODY_RECORD_SLOT, register="eax")
    checks.call("INHERIT_TYPE copy call", copy["call"], copy["span"][0])
    parent = copy["parent_store"]
    checks.slot_load("INHERIT_TYPE parent store record", parent["record"], BODY_RECORD_SLOT, register="eax")
    checks.operand("INHERIT_TYPE parent store", parent["site"], {"kind": "store", "width": "dword", "base": "eax",
                                                                 "disp": int(parent["offset"], 16), "register": "ecx"})
    checks.ordered("INHERIT_TYPE path", name["size"], name["call"], find["call"], copy["arguments"]["parent_in_ecx"],
                   copy["arguments"]["parent_in_edx"], copy["arguments"]["record_in_eax"], copy["call"],
                   parent["record"], parent["site"], copy["next_tag"])
    raw = checks.site("INHERIT_TYPE next tag", copy["next_tag"])
    if raw is not None and jump_target(raw, va_int(copy["next_tag"])) != va_int(next_tag):
        problems.append(f"INHERIT_TYPE: site {copy['next_tag']} ({raw}) is not the jump back to {next_tag}")
    lookup = va_int(BODY_LOOKUP["routine"])
    for relative, expected in BODY_LOOKUP_SHAPE.items():
        if expected == "DATABASE":
            expected = "a1" + database.to_bytes(4, "little").hex()
        elif expected == "COMPARE":
            expected = call_bytes(lookup + relative, STRING_COMPARE)
        checks.exact(f"body lookup + 0x{relative:02x}", f"0x{lookup + relative:08x}", expected, "body lookup")
    if va_int(BODY_LOOKUP["database"]) != database:
        problems.append("BODY_LOOKUP's database is not the one the body loader keeps")

    body_copy_problems(checks, copy, stores)

    where = "dimensions helper"
    checks.exact("Dimensions helper record in EBX", helper["record_in_ebx"], "89c3", where)
    checks.operand("Dimensions helper list read", helper["list"]["site"],
                   {"kind": "load", "width": "dword", "base": "eax", "disp": int(helper["list"]["offset"], 16),
                    "register": "edx"}, where)
    if va_int(BODY_DIMENSIONS_ROUTINE) != helper["span"][0]:
        problems.append("BODY_DIMENSIONS_ROUTINE is not BODY_DIMENSIONS_HELPER's start")
    for offset, va in helper["stores"].items():
        checks.operand(f"Dimensions helper + {offset}", va, {"kind": "store", "width": "dword", "base": "ebx",
                                                             "disp": int(offset, 16),
                                                             "register": 0 if offset == "0x58" else "eax"}, where)
    if set(helper["stores"]) != {offset for offset in stores["DIMENSIONS"]["offsets"]}:
        problems.append("the DIMENSIONS helper's stores are not DIMENSIONS's offsets")
    for relative, expected in STRING_COPY_SHAPE.items():
        checks.exact(f"string copy + 0x{relative:02x}", f"0x{STRING_COPY + relative:08x}", expected, "string copy")
    for where, keeper in READERS_KEEP_EDX.items():
        checks.exact(f"{where} saves EDX", keeper["push"], "52", where)
        for va in keeper["pops"]:
            checks.exact(f"{where} restores EDX", va, "5a", where)

    mapped = {va_int(site) for entry in stores.values() for store in entry["offsets"].values()
              for site in store["sites"] if store["reader"] != "string"}
    mapped |= {va_int(va) for initial in record["initial"].values() for va in initial["sites"]}
    mapped |= {va_int(parent["site"]), va_int(record["kept"]), va_int(record["reader"])}
    mapped |= {va_int(write["site"]) for entry in dispatch_only.values() for write in entry["record_writes"].values()}
    for va, raw in sorted(checks.by_va.items()):
        decoded = body_operand(raw)
        if (BODY_LOADER_SPAN[0] <= va < BODY_LOADER_SPAN[1] and decoded and decoded["kind"] == "store"
                and decoded["base"] not in ("ebp", "esp") and va not in mapped):
            problems.append(f"byte-checked body loader store at 0x{va:08x} ({raw}) is in no mapped tag")
    return problems


def body_copy_problems(checks, copy, stores):
    """Check BODY_COPY's sites in the copy span: saves, kept arguments, `list`, `moves`, `block`, `factors` and `shape`,
    each parent or record load from its stack slot; that the copy stores nothing else; and that the bytes it writes
    are the bytes the copied tags store plus BODY_COPIED_ONLY and BODY_RECORD's + 0x70, past the name and inside the
    record."""
    problems, where = checks.problems, "body copy"
    for key, expected in (("push_ebx", "53"), ("push_ecx", "51"), ("push_esi", "56"), ("push_edi", "57")):
        checks.exact(f"Body copy {key.replace('_', ' ')}", copy["saves"][key], expected, where)
    for va in copy["saves"]["pop_ecx"]:
        checks.exact("Body copy pop ecx", va, "59", where)
    for key, register, disp in (("record", "eax", -0x18), ("parent", "edx", -0x14)):
        checks.operand(f"Body copy keeps the {key}", copy["kept"][key],
                       {"kind": "store", "width": "dword", "base": "ebp", "disp": disp, "register": register}, where)

    def load(label, va, slot, register=None):
        return checks.slot_load(label, va, BODY_SLOTS[slot], where, register)

    writes = set()
    listed = copy["list"]
    disp = int(listed["offset"], 16)
    checks.exact("Body copy list test", listed["test"], modrm_disp8("83", 7, "eax", disp) + "00", where)
    checks.jump_to("Body copy list skip", listed["skip"], "ne", copy["moves"]["0x1c"]["parent"], where)
    checks.operand("Body copy parent list", listed["parent_list"], {"kind": "load", "width": "dword", "base": "eax",
                                                                    "disp": disp, "register": "esi"}, where)
    checks.jump_to("Body copy parent list empty", listed["parent_empty"], "e", copy["moves"]["0x1c"]["parent"], where)
    checks.operand("Body copy list store", listed["store"], {"kind": "store", "width": "dword", "base": "eax",
                                                             "disp": disp, "register": "ecx"}, where)
    writes.add(va_int(listed["store"]))
    for offset, move in copy["moves"].items():
        label, disp = f"Body copy + {offset}", int(offset, 16)
        parent, record = load(f"{label} parent", move["parent"], "copy parent"), load(f"{label} record", move["record"],
                                                                                    "copy record")
        loaded = checks.operand(f"{label} load", move["load"], {"kind": "load", "width": move["width"],
                                                                "base": parent or "?", "disp": disp}, where)
        checks.operand(f"{label} store", move["store"], {"kind": "store", "width": move["width"], "base": record or "?",
                                                         "disp": disp, "register": loaded and loaded["register"]}, where)
        checks.ordered(f"{label} parent, load and store", move["parent"], move["load"], move["store"])
        checks.ordered(f"{label} record and store", move["record"], move["store"])
        writes.add(va_int(move["store"]))
    block, sites = copy["block"], copy["block"]["sites"]
    disp, label = int(block["offset"], 16), f"Body copy block + {block['offset']}"
    load(f"{label} parent", block["parent"], "copy parent", "esi")
    record = load(f"{label} record", block["record"], "copy record")
    checks.exact(f"{label} size", sites["size"], "b9" + block["size"].to_bytes(4, "little").hex(), where)
    checks.exact(f"{label} source", sites["source"], f"83c6{disp:02x}", where)
    checks.operand(f"{label} destination", sites["destination"], {"kind": "lea", "register": "edi",
                                                                  "base": record or "?", "disp": disp}, where)
    for key, expected in (("save_edi", "57"), ("keep_size", "89c8"), ("dword_count", "c1e902"), ("movsd", "f2a5"),
                          ("remainder", "8ac8"), ("remainder_mask", "80e103"), ("movsb", "f2a4"),
                          ("restore_edi", "5f")):
        checks.exact(f"{label} {key.replace('_', ' ')}", sites[key], expected, where)
    checks.ordered(label, block["parent"], sites["size"], sites["source"], sites["destination"], sites["save_edi"],
                   sites["keep_size"], sites["dword_count"], sites["movsd"], sites["remainder"],
                   sites["remainder_mask"], sites["movsb"], sites["restore_edi"])
    for tag, factor in copy["factors"].items():
        label, disp = f"{tag} inheritance", int(factor["offset"], 16)
        if tag not in stores or factor["offset"] not in stores[tag]["offsets"]:
            problems.append(f"{label}: {tag} + {factor['offset']} is not a mapped store")
        check, warning, moved = factor["check"], factor["warning"], factor["copy"]
        record = load(f"{label} check record", check["record"], "copy record")
        checks.exact(f"{label} zero", check["zero"], "d9ee", where)
        checks.exact(f"{label} compare", check["compare"], modrm_disp8("d8", 3, record or "eax", disp), where)
        checks.exact(f"{label} status", check["status"], "dfe0", where)
        checks.exact(f"{label} flags", check["flags"], "9e", where)
        checks.jump_to(f"{label} skip", check["skip"], "ae", moved["parent"], where)
        checks.ordered(f"{label} check", check["record"], check["zero"], check["compare"], check["status"],
                       check["flags"], check["skip"], warning["parent"])
        parent = load(f"{label} warning parent", warning["parent"], "copy parent")
        checks.operand(f"{label} warning new value", warning["new"], {"kind": "load", "width": "dword",
                                                                      "base": parent or "?", "disp": disp,
                                                                      "register": "st0"}, where)
        current = load(f"{label} warning record", warning["record"], "copy record")
        checks.operand(f"{label} warning current value", warning["current"],
                       {"kind": "load", "width": "dword", "base": current or "?", "disp": disp, "register": "st0"},
                       where)
        checks.exact(f"{label} warning name", warning["name"],
                     "40" if current == "eax" else f"8d{0x40 | REGISTERS.index(current or 'eax'):02x}01", where)
        checks.exact(f"{label} warning pushes the name", warning["push_name"], "50", where)
        message = warning["message"]
        checks.exact(f"{label} warning message", message["site"],
                     "68" + int(message["va"], 16).to_bytes(4, "little").hex(), where)
        problem = data_string_problem(checks, f"{label} warning message", message)
        if problem:
            problems.append(problem)
        checks.call(f"{label} warning call", warning["call"], WARNING_CALL, where)
        checks.ordered(f"{label} warning", warning["parent"], warning["new"], warning["current"], warning["push_name"],
                       message["site"], warning["call"], moved["parent"])
        parent = load(f"{label} parent", moved["parent"], "copy parent")
        checks.operand(f"{label} load", moved["load"], {"kind": "load", "width": "dword", "base": parent or "?",
                                                        "disp": disp, "register": "st0"}, where)
        record = load(f"{label} record", moved["record"], "copy record")
        checks.operand(f"{label} store", moved["store"], {"kind": "store", "width": "dword", "base": record or "?",
                                                          "disp": disp, "register": "st0"}, where)
        checks.ordered(f"{label} copy", moved["parent"], moved["load"], moved["record"], moved["store"])
        if not all(checks.about(va, tag) for va in (check["compare"], warning["call"], moved["store"])
                   if va_int(va) in checks.by_va):
            problems.append(f"{label}: the claims at its compare, warning call and store are not all about {tag}")
        writes.add(va_int(moved["store"]))
    shape = copy["shape"]
    disp, label = int(shape["offset"], 16), "OBJECT_3D_SHAPE inheritance"
    record = load(f"{label} record", shape["record"], "copy record")
    checks.operand(f"{label} destination", shape["destination"], {"kind": "lea", "register": "esi",
                                                                  "base": record or "?", "disp": disp}, where)
    checks.exact(f"{label} scan start", shape["scan_from"], "89f7", where)
    for key, expected in (("clear", "29c9"), ("limit", "49"), ("nul", "31c0"), ("scasb", "f2ae"), ("not", "f7d1"),
                          ("length", "49"), ("test", "85c9")):
        checks.exact(f"{label} scan {key}", shape["scan"][key], expected, where)
    checks.jump_to(f"{label} when empty", shape["when_empty"], "e", shape["parent"], where)
    load(f"{label} parent", shape["parent"], "copy parent", "ebx")
    checks.exact(f"{label} destination in EAX", shape["destination_in_eax"], "89f0", where)
    checks.exact(f"{label} source", shape["source"], f"83c3{disp:02x}", where)
    checks.call(f"{label} string copy", shape["call"], STRING_COPY, where)
    checks.ordered(label, shape["record"], shape["destination"], shape["scan_from"], *shape["scan"].values(),
                   shape["when_empty"], shape["parent"], shape["destination_in_eax"], shape["source"], shape["call"])
    for va, raw in sorted(checks.by_va.items()):
        decoded = body_operand(raw)
        if (copy["span"][0] <= va < copy["span"][1] and decoded and decoded["kind"] == "store"
                and decoded["base"] not in ("ebp", "esp") and va not in writes):
            problems.append(f"byte-checked body copy store at 0x{va:08x} ({raw}) is in no mapped move")

    stored = set(body_stored_bytes(stores))
    shape_bytes = set(range(disp, disp + BODY_WIDTHS["name"]))
    copied = body_copy_bytes(copy)
    kinds = body_copy_kinds(stores, copy)
    not_copied = {byte for byte, tag in body_stored_bytes(stores).items() if kinds[tag] == "not copied"}
    only = {byte for offset in BODY_COPIED_ONLY for byte in range(int(offset, 16), int(offset, 16) + 4)}
    initial = {byte for offset, entry in BODY_RECORD["initial"].items() if offset == "0x70"
               for byte in range(int(offset, 16), int(offset, 16) + entry["width"])}
    if stored - copied - shape_bytes != not_copied:
        problems.append("mapped stores the copy misses: " + byte_ranges(stored - copied - shape_bytes - not_copied))
    if copied - stored != only | initial:
        problems.append(f"the copy writes {byte_ranges(copied - stored) or 'nothing'} that no mapped tag stores; "
                        f"BODY_COPIED_ONLY and + 0x70 are {byte_ranges(only | initial)}")
    name = set(range(BODY_NAME_OFFSET, BODY_NAME_OFFSET + BODY_NAME_BYTES))
    outside = {byte for byte in copied | shape_bytes if byte in name or byte >= BODY_RECORD_SIZE}
    if outside:
        problems.append("the copy writes the name or past the record: " + byte_ranges(outside))


# Any write to memory through a register: [reg] or [reg +/- n], including string moves through es:[edi].
BODY_WRITE = re.compile(r"(?:rep\w* )?(?:mov|movs[bwd]|stos[bwd]|fstp?|fistp?|fbstp|inc|dec|add|sub|and|or|xor|neg|not|"
                        r"shl|shr) (byte|word|dword|qword) ptr (?:es:)?\[(eax|ebx|ecx|edx|esi|edi|ebp|esp)"
                        r"(?: ([+-]) (0x[0-9a-f]+))?\](?:, .*)?")
REGISTER_WRITE = re.compile(r"(?:mov|lea|add|sub|xor|or|and|imul|inc|dec|pop|shr|shl|not|neg|movzx|movsx|xchg) "
                            r"(e[a-d]x|e[sd]i|e[bs]p|[a-d][lh])(?:,|\Z)")


def body_writes(lines, reached):
    """Return {va: (width, base, offset)} for each write through a register other than EBP and ESP among reached."""
    writes = {}
    for va, text in lines:
        match = BODY_WRITE.fullmatch(text) if va in reached else None
        if match and match[2] not in ("ebp", "esp"):
            writes[va] = (match[1], match[2], int(match[4], 16) * (-1 if match[3] == "-" else 1) if match[4] else 0)
    return writes


def holds_record(lines, reached, va, register):
    """Whether, walking back from va through the reached instructions in address order, the last one to write
    `register` is the load of the record from BODY_RECORD_SLOT. A call writes EAX only: the readers keep the others
    (READERS_KEEP_EDX for EDX)."""
    family = register_family(register)
    for _, text in sorted(((at, text) for at, text in lines if at in reached and at < va), reverse=True):
        match = REGISTER_WRITE.match(text)
        if (match and register_family(match[1]) == family) or (text.startswith("call ") and family == "eax"):
            return text == f"mov {family}, dword ptr [ebp - 0x{-BODY_RECORD_SLOT:x}]"
    return False


def dispatch_entry(lines, tag_id, head):
    """Walk a loader's compare tree from head for one tag ID; return (the compares met, the VA the walk ends at)."""
    order = [va for va, _ in lines]
    text = dict(lines)
    va, compared, compares = head, None, []
    while True:
        mnemonic, _, operands = text[va].partition(" ")
        if mnemonic == "cmp" and operands.startswith("eax, "):
            value = int(operands[5:], 0) if not operands[5:].startswith("-") else -int(operands[6:], 0)
            compared = (tag_id > value) - (tag_id < value)
            compares.append((va, value))
        elif mnemonic in SIGNED_JUMPS:
            if compared is None:
                raise ValueError(f"conditional jump at 0x{va:08x} before any compare")
            if SIGNED_JUMPS[mnemonic](compared):
                va = int(operands, 16)
                continue
        else:
            return compares, va
        va = order[order.index(va) + 1]


def load_body_loader_lines(path=REPO_ROOT / "analysis/selected/load_body_database.asm"):
    return asm_lines(Path(path).read_text())


def load_body_helper_lines(path=REPO_ROOT / "analysis/selected/derive_body_dimensions.asm"):
    return asm_lines(Path(path).read_text())


def body_dispatch_problems(lines, tag_ids, stores=None, dispatch_only=None, record=None, dispatch=None, copy=None,
                           helper_lines=None):
    """List every way the body loader's committed disassembly disagrees with the body maps.

    Follows the compare tree from BODY_DISPATCH's head for every registry ID in tag_ids and for the record-creating and
    closing IDs. A BODY_FIELD_STORES tag must reach a handler whose last compare is its own, whose reader calls are
    exactly its mapped reads, and whose writes are exactly its mapped stores, each through a register that holds the
    record (holds_record()); OBJECT_3D_SHAPE writes only through the string copy call. A BODY_DISPATCH_ONLY tag must
    reach its handler, call each reader as often as mapped and write the record exactly at its record_writes.
    INHERIT_TYPE must call the copy and write only the parent store; the record-creating branch only `initial`;
    every other registry ID must reach the default branch. Every write through a register in the loader must be a
    mapped site or lie in a BODY_DISPATCH_ONLY handler. In the DIMENSIONS helper (helper_lines, by default the
    committed export), EBX is set only to the record, and every write through a register is one of its stores.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    dispatch_only = BODY_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    record = BODY_RECORD if record is None else record
    dispatch = BODY_DISPATCH if dispatch is None else dispatch
    copy = BODY_COPY if copy is None else copy
    head, next_tag, default = (int(dispatch[key], 16) for key in ("head", "next_tag", "default"))
    text = dict(lines)
    problems = []
    calls = {"float": f"call 0x{FLOAT_READER:x}", "integer": f"call 0x{INTEGER_READER:x}",
             "string": f"call 0x{STRING_READER:x}", "enum": f"call 0x{ENUM_READER:x}",
             "next_tag": f"call 0x{NEXT_TAG_READER:x}"}
    handled = {**stores, **dispatch_only, copy["tag"]: copy}
    allowed = set()
    for tag, tag_id in sorted(tag_ids.items(), key=lambda item: item[1]):
        compares, reached = follow_dispatch(lines, tag_id, head, next_tag, default)
        entry = handled.get(tag)
        if reached is None:
            if entry is not None:
                problems.append(f"{tag} (0x{tag_id:x}) reaches the body loader's default branch, not a handler")
            continue
        if entry is None:
            problems.append(f"registry tag {tag} (0x{tag_id:x}) reaches a body loader handler but is not mapped")
            continue
        if not compares or compares[-1] != (int(entry["compare"], 16), entry["id"]):
            problems.append(f"{tag}: the last compare on its path is {compares[-1:]}, not cmp eax, 0x{entry['id']:x} "
                            f"at {entry['compare']}")
        writes = body_writes(lines, reached)
        if tag in dispatch_only:
            allowed |= reached
            start = dispatch_entry(lines, tag_id, head)[1]
            if start != int(entry["handler"], 16):
                problems.append(f"{tag}: its handler starts at 0x{start:08x}, the map says {entry['handler']}")
            counts = {kind: sum(1 for va in reached if text[va] == call) for kind, call in calls.items()}
            counts = {kind: count for kind, count in counts.items() if count}
            if counts != entry["reads"]:
                problems.append(f"{tag}: its handler calls the readers {counts}, the map says {entry['reads']}")
            found = {va: (offset, width) for va, (width, base, offset) in writes.items()
                     if holds_record(lines, reached, va, base)}
            expected = {int(write["site"], 16): (int(offset, 16), "dword")
                        for offset, write in entry["record_writes"].items()}
            if found != expected:
                problems.append(f"{tag}: its handler writes the record at {sorted(hex(va) for va in found)}, the map "
                                f"says {sorted(hex(va) for va in expected)}")
            continue
        if tag == copy["tag"]:
            parent = copy["parent_store"]
            expected = {int(parent["site"], 16): ("dword", "eax", int(parent["offset"], 16))}
            if writes != expected or not holds_record(lines, reached, int(parent["site"], 16), "eax"):
                problems.append(f"INHERIT_TYPE's handler writes {sorted(hex(va) for va in writes)}, not only the "
                                f"parent store at {parent['site']}")
            if text.get(int(copy["call"], 16)) != f"call 0x{copy['span'][0]:x}" or int(copy["call"], 16) not in reached:
                problems.append(f"INHERIT_TYPE's handler does not call the copy at 0x{copy['span'][0]:08x} from "
                                + copy["call"])
            continue
        expected = {int(store["sites"][0], 16): (store["width"], int(offset, 16))
                    for offset, store in entry["offsets"].items() if store["reader"] != "string"}
        found = {va: (width, offset) for va, (width, base, offset) in writes.items()}
        if found != expected:
            problems.append(f"{tag}: its handler writes {sorted((hex(va), *write) for va, write in found.items())}, "
                            f"the map says {sorted((hex(va), *write) for va, write in expected.items())}")
        for va, (_, base, _) in writes.items():
            if not holds_record(lines, reached, va, base):
                problems.append(f"{tag}: its write at 0x{va:08x} ({text[va]}) is not through the record loaded from "
                                f"[ebp - 0x{-BODY_RECORD_SLOT:x}]")
        reads = {va for va in reached if text[va] in (calls["float"], calls["integer"], calls["string"])}
        mapped_reads = {int(store["read"], 16) for store in entry["offsets"].values() if "read" in store}
        if reads != mapped_reads:
            problems.append(f"{tag}: its handler calls the readers at {sorted(hex(va) for va in reads)}, the map says "
                            f"{sorted(hex(va) for va in mapped_reads)}")
        for offset, store in entry["offsets"].items():
            if store["reader"] == "string" and text.get(int(store["sites"][0], 16)) != f"call 0x{STRING_COPY:x}":
                problems.append(f"{tag} + {offset}: {store['sites'][0]} is not its handler's string copy call")
        if ("when_zero" in entry and text.get(int(entry["when_zero"]["call"], 16))
                != f"call 0x{int(BODY_DIMENSIONS_ROUTINE, 16):x}"):
            problems.append(f"{tag}: its handler does not call {BODY_DIMENSIONS_ROUTINE} at {entry['when_zero']['call']}")
    compares, reached = follow_dispatch(lines, record["type"]["id"], head, next_tag, default)
    initial = {int(va, 16) for entry in record["initial"].values() for va in entry["sites"]}
    if reached is None or set(body_writes(lines, reached)) != initial:
        problems.append("the record-creating branch does not write exactly BODY_RECORD's initial stores")
    if not compares or compares[-1] != (int(record["type"]["compare"], 16), record["type"]["id"]):
        problems.append("the record-creating branch is not selected by its compare")
    compares, reached = follow_dispatch(lines, record["end"]["id"], head, next_tag, default)
    if reached is None or body_writes(lines, reached) or "ret" not in {text[va] for va in reached}:
        problems.append("the closing branch does not return without writing")
    mapped = {int(store["sites"][0], 16) for entry in stores.values() for store in entry["offsets"].values()}
    mapped |= initial | {int(copy["parent_store"]["site"], 16)}
    for va in sorted(body_writes(lines, set(text))):
        if va not in mapped and va not in allowed:
            problems.append(f"the body loader writes 0x{va:08x} ({text[va]}), which is in no mapped tag or "
                            "dispatch-only handler")
    helper_lines = load_body_helper_lines() if helper_lines is None else helper_lines
    helper = BODY_DIMENSIONS_HELPER
    stored = {int(va, 16): (int(offset, 16)) for offset, va in helper["stores"].items()}
    helper_text = dict(helper_lines)
    for va, (_, base, offset) in sorted(body_writes(helper_lines, set(helper_text)).items()):
        if stored.get(va) != offset or base != "ebx":
            problems.append(f"the DIMENSIONS helper writes 0x{va:08x} ({helper_text[va]}), which is not one of its "
                            "mapped stores")
    setters = sorted(va for va, line in helper_lines if (match := REGISTER_WRITE.match(line)) and match[1] in ("ebx", "bl", "bh"))
    if [va for va in setters if helper_text[va] != "pop ebx"] != [int(helper["record_in_ebx"], 16)]:
        problems.append("the DIMENSIONS helper sets EBX other than to the record at " + helper["record_in_ebx"])
    return problems


def body_layout_problems(header, stores=None, dispatch_only=None, record=None, copy=None):
    """List every mapped body offset that disagrees with Fr3BodyRecord in recovered/fr3_database_layouts.h: each
    stored field, the name at + 0x01, the INHERIT_TYPE parent at + 0x18, BODY_COPIED_ONLY, the dispatch-only record
    writes and the record-creating branch's `initial` fields."""
    stores = BODY_FIELD_STORES if stores is None else stores
    dispatch_only = BODY_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    record = BODY_RECORD if record is None else record
    copy = BODY_COPY if copy is None else copy
    expected = [(f"{tag} + {offset}", offset, store["field"], BODY_WIDTHS[store["width"]])
                for tag, entry in stores.items() for offset, store in entry["offsets"].items()]
    expected.append(("TYPE name", f"0x{BODY_NAME_OFFSET:02x}", "name", BODY_NAME_BYTES))
    parent = copy["parent_store"]
    expected.append((f"INHERIT_TYPE + {parent['offset']}", parent["offset"], parent["field"], 4))
    expected += [(f"copied only + {offset}", offset, field, 4) for offset, field in BODY_COPIED_ONLY.items()]
    expected += [(f"{tag} record write + {offset}", offset, write["field"], 4)
                 for tag, entry in dispatch_only.items() for offset, write in entry["record_writes"].items()]
    expected += [(f"initial + {offset}", offset, entry["field"], entry["width"])
                 for offset, entry in record["initial"].items()]
    return layout_problems(header, "Fr3BodyRecord", BODY_RECORD_SIZE, list(dict.fromkeys(expected)))


def unmapped_body_tags(records, stores=None, dispatch_only=None):
    """Return {tag: (record, line)} for each tag the records use that is neither mapped nor structural."""
    stores = BODY_FIELD_STORES if stores is None else stores
    dispatch_only = BODY_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    known = set(stores) | set(dispatch_only) | BODY_STRUCTURAL_TAGS
    unmapped = {}
    for record in records:
        used = [(tag, field["line"]) for tag, field in record["fields"].items()]
        used += [(tag, items[0]["line"]) for tag, items in record["repeated"].items() if items]
        used += [("AEROFOIL", block["line"]) for block in record["aerofoils"][:1]]
        for tag, line in used:
            if tag not in known:
                unmapped.setdefault(tag, (record["type"], line))
    return dict(sorted(unmapped.items()))


def body_tags_used(records):
    """Return the set of tags the records use: fields (INHERIT_TYPE included), non-empty repeated lists and AEROFOIL."""
    used = set()
    for record in records:
        used |= set(record["fields"]) | {tag for tag, items in record["repeated"].items() if items}
        if record["aerofoils"]:
            used.add("AEROFOIL")
    return used


# Conditional jumps by their condition nibble (7x rel8, 0f 8x rel32): the signed compares the dispatch trees use.
JUMP_CONDITIONS = {0x4: "e", 0x5: "ne", 0xc: "l", 0xd: "ge", 0xe: "le", 0xf: "g"}
INT32 = (-(1 << 31), (1 << 31) - 1)


def conditional_jump(raw, va):
    """Decode `j<cc> rel8/rel32` at va into (condition, target, fall-through), or None for anything else."""
    data = bytes.fromhex(raw)
    if len(data) == 2 and data[0] >> 4 == 0x7:
        condition, displacement = data[0] & 0xf, int.from_bytes(data[1:], "little", signed=True)
    elif len(data) == 6 and data[0] == 0x0f and data[1] >> 4 == 0x8:
        condition, displacement = data[1] & 0xf, int.from_bytes(data[2:], "little", signed=True)
    else:
        return None
    if condition not in JUMP_CONDITIONS:
        return None
    return JUMP_CONDITIONS[condition], va + len(data) + displacement, va + len(data)


def narrow(bounds, excluded, condition, immediate, taken):
    """Apply one signed jump on `cmp eax, immediate` to the ID interval bounds [low, high] and the excluded set."""
    low, high = bounds
    if condition == "ne":
        condition, taken = "e", not taken
    if condition == "e":
        if taken:
            low, high = max(low, immediate), min(high, immediate)
        else:
            excluded.add(immediate)
    else:
        # Each condition taken keeps IDs at or above (lower bound) or at or below (upper bound) a limit.
        above = {"ge": immediate, "g": immediate + 1}
        below = {"l": immediate - 1, "le": immediate}
        if not taken:
            above, below = {"l": immediate, "le": immediate + 1}, {"ge": immediate - 1, "g": immediate}
        if condition in above:
            low = max(low, above[condition])
        else:
            high = min(high, below[condition])
    return low, high


def selected_ids(by_va, path, problems, label):
    """Follow a `select` path through its byte-checked compares and jumps; return (the IDs it admits, its end).

    Each step must start where the previous one leads: a compare at the next address, a jump at its target when taken
    or its fall-through when not. Every jump narrows the IDs by the last compare. Returns (None, None) after
    appending a problem when a site is missing, is not a compare or conditional jump, or does not follow on.
    """
    bounds, excluded, immediate, at = INT32, set(), None, None
    for step in path:
        va = int(step["compare"] if "compare" in step else step["jump"], 16)
        raw = by_va.get(va)
        if raw is None:
            problems.append(f"{label}: no byte-checked select site at 0x{va:08x}")
            return None, None
        if at is not None and va != at:
            problems.append(f"{label}: select site 0x{va:08x} does not follow the previous step, which leads to 0x{at:08x}")
            return None, None
        if "compare" in step:
            immediate = compare_immediate(raw)
            if immediate is None:
                problems.append(f"{label}: select site 0x{va:08x} ({raw}) is not cmp eax, imm")
                return None, None
            at = va + len(raw) // 2
            continue
        decoded = conditional_jump(raw, va)
        if decoded is None or immediate is None:
            problems.append(f"{label}: select site 0x{va:08x} ({raw}) is not a signed conditional jump after a compare")
            return None, None
        condition, target, fall_through = decoded
        bounds = narrow(bounds, excluded, condition, immediate, step["taken"])
        at = target if step["taken"] else fall_through
    low, high = bounds
    if high - low > 0x1000:
        return None, at
    return [value for value in range(low, high + 1) if value not in excluded], at


def select_problems(checks, path, tag, tag_id, handler):
    """List how a select path fails to admit exactly tag_id and end at handler, its last jump's claim about tag."""
    problems = []
    ids, end = selected_ids(checks.by_va, path, problems, tag)
    if end is None:
        return problems
    if ids != [tag_id]:
        shown = "more than 4096 IDs" if ids is None else ", ".join(f"0x{value:x}" for value in ids) or "no ID"
        problems.append(f"{tag}: its select path admits {shown}, not its registry ID "
                        + ("(none)" if tag_id is None else f"0x{tag_id:x}"))
    if end != int(handler, 16):
        problems.append(f"{tag}: its select path ends at 0x{end:08x}, not at its handler {handler}")
    last = next((step["jump"] for step in reversed(path) if "jump" in step), None)
    if last is None or not checks.about(last, tag):
        problems.append(f"{tag}: the claim at its selecting jump {last} is not about {tag}")
    return problems


def data_string_problem(checks, label, entry):
    """A problem when no byte-checked data site at entry["va"] holds entry["text"] and its terminating NUL, else None."""
    if checks.by_va.get(int(entry["va"], 16)) != (entry["text"].encode("ascii") + b"\0").hex():
        return f"{label}: no byte-checked data {entry['text']!r} at {entry['va']}"
    return None


def missing_record_problems(checks, tag, entry, loop_head):
    """List how the instructions after tag's store (entry["missing"]) differ from the null-result path.

    From the store on, every site must be byte-checked, follow the previous one directly and have a claim that starts
    with the tag: `test eax, eax`; a jne to loop_head, the head of the tag loop, whose fall-through is the next site;
    `mov edx, imm32` of the mapped value; `mov eax, <file string>`; `xor ebx, ebx`; the first call; `lea eax` of the
    buffer the name was read into; `push eax`; `mov edx, <message string>`; `push edx`; the second call;
    `add esp, 8`; and a jmp to loop_head. Both strings must be byte-checked data with the mapped text.
    """
    missing = entry["missing"]
    problems = []
    file, message = missing["file"], missing["message"]
    steps = [("test of the lookup result", missing["test"], "85c0"),
             ("jump when the lookup found a record", missing["found"], None),
             ("EDX", missing["edx"]["site"], "ba" + missing["edx"]["value"].to_bytes(4, "little").hex()),
             ("file string", file["site"], "b8" + int(file["va"], 16).to_bytes(4, "little").hex()),
             ("EBX = 0", missing["ebx_zero"], "31db"),
             ("first call", missing["first_call"]["site"],
              call_bytes(int(missing["first_call"]["site"], 16), int(missing["first_call"]["target"], 16))),
             ("name buffer", missing["name"], None),
             ("push of the name buffer", missing["push_name"], "50"),
             ("message string", message["site"], "ba" + int(message["va"], 16).to_bytes(4, "little").hex()),
             ("push of the message string", missing["push_message"], "52"),
             ("second call", missing["second_call"]["site"],
              call_bytes(int(missing["second_call"]["site"], 16), int(missing["second_call"]["target"], 16))),
             ("argument pop", missing["pop"], "83c408"),
             ("jump back to the tag loop", missing["next_tag"], None)]
    at = int(entry["store"], 16) + 6
    for label, va, expected in steps:
        label = f"{tag} {label}"
        if int(va, 16) != at:
            problems.append(f"{label}: site {va} does not follow the previous one, which ends at 0x{at:08x}")
        raw = checks.site(label, va)
        if raw is None:
            return problems
        at = int(va, 16) + len(raw) // 2
        if expected is not None and raw != expected:
            problems.append(f"{label}: site {va} ({raw}) is not {expected}")
        if not checks.about(va, tag):
            problems.append(f"{label}: the claim at {va} is not about {tag}")
    jump = conditional_jump(checks.by_va.get(int(missing["found"], 16), ""), int(missing["found"], 16))
    if jump is None or jump[0] != "ne" or jump[1] != loop_head:
        problems.append(f"{tag}: site {missing['found']} is not a jne to the head of the tag loop at 0x{loop_head:08x}")
    lea, read = (memory_operand(checks.by_va.get(int(va, 16), "")) for va in (missing["name"], entry["read"]["buffer"]))
    if not (lea and read and (lea["kind"], lea["register"]) == ("lea", "eax")
            and (lea["base"], lea["disp"]) == (read["base"], read["disp"])):
        problems.append(f"{tag}: site {missing['name']} does not load the buffer the name was read into "
                        f"({entry['read']['buffer']}) into EAX")
    # jmp rel32 (e9) or rel8 (eb).
    back = bytes.fromhex(checks.by_va.get(int(missing["next_tag"], 16), ""))
    end = int(missing["next_tag"], 16) + len(back)
    if not (back and len(back) == {0xe9: 5, 0xeb: 2}.get(back[0])
            and end + int.from_bytes(back[1:], "little", signed=True) == loop_head):
        problems.append(f"{tag}: site {missing['next_tag']} is not a jmp to the head of the tag loop at 0x{loop_head:08x}")
    problems += [problem for problem in (data_string_problem(checks, f"{tag} file string", file),
                                         data_string_problem(checks, f"{tag} message string", message)) if problem]
    return problems


def car_evidence_problems(evidence, tag_ids, stores=None, record=None, lookups=None):
    """List, per car reference tag (key None for the record and the shared sites), how its map lacks byte-checked sites.

    Returns {None or tag: [problems]}. tag_ids maps tag names to analysis/tags.json registry IDs. The record: the
    0x1bc allocation passed to 0x0042ed50, the file name and its data bytes, the database store, the :CAR_TYPE
    select path (which must admit exactly the CAR_TYPE ID) and branch, which allocates, links, points ESI 0x20
    past the node and reads 0x20 name bytes into ESI + 3; the head of the tag loop, `mov edx, 2`, `mov eax, edi`
    and the call of the next-tag reader; the link routine's ECX save, restores and list stores.
    Each tag: its registry ID, a select path admitting exactly that ID and ending at the handler (its name size
    site), whose last jump's claim starts with the tag; `mov ebx, 0x40`, `lea edx, [ebp + n]`, the string reader
    call, `lea eax` of the same buffer and the call of its database's lookup; a dword store of EAX at
    [esi + offset] whose claim starts with the tag, inside the record and past the name. Offsets must be distinct,
    and every byte-checked [esi + n] store in the car loader must be a mapped one. A tag with `missing` must have
    the null-result path missing_record_problems() checks. Each lookup used: every
    LOOKUP_SHAPE site, its database the one its loader stores from 0x0042ed50, and that loader's name read into the
    payload's first 0x14 bytes.
    """
    stores = CAR_REFERENCE_STORES if stores is None else stores
    record = CAR_RECORD if record is None else record
    lookups = CAR_LOOKUPS if lookups is None else lookups
    spans = {"car loader": CAR_LOADER_SPAN, "record link": RECORD_LINK_SPAN, "engine loader": ENGINE_LOADER_SPAN,
             "gearbox loader": GEARBOX_LOADER_SPAN, "tyre loader": TYRE_LOADER_SPAN,
             "brake loader": BRAKE_LOADER_SPAN, "string compare": STRING_COMPARE_SPAN,
             **{f"{name} lookup": (int(entry["routine"], 16), int(entry["routine"], 16) + LOOKUP_SIZE)
                for name, entry in lookups.items()}}
    found = {None: []}
    checks = SiteChecks(evidence, tag_ids, found[None], spans)

    checks.exact("Car allocation size", record["allocation"]["size"], "ba" + CAR_RECORD_SIZE.to_bytes(4, "little").hex())
    checks.call("Car allocation call", record["allocation"]["call"], CREATE_DATABASE)
    file = record["file"]
    checks.exact("Car file name", file["site"], "ba" + int(file["va"], 16).to_bytes(4, "little").hex())
    problem = data_string_problem(checks, "Car file name", {"va": file["va"], "text": file["name"]})
    if problem:
        found[None].append(problem)
    checks.exact("Car database store", record["database"]["site"],
                 "a3" + int(record["database"]["va"], 16).to_bytes(4, "little").hex())
    found[None] += select_problems(checks, record["select"], CAR_RECORD_TAG, tag_ids.get(CAR_RECORD_TAG),
                                   record["handler"])
    checks.call(f"{CAR_RECORD_TAG} record allocation", record["allocate"], RECORD_ALLOCATOR)
    checks.exact(f"{CAR_RECORD_TAG} node in ECX", record["node_in_ecx"], "89c1")
    checks.call(f"{CAR_RECORD_TAG} record link", record["link"], RECORD_LINK)
    checks.operand(f"{CAR_RECORD_TAG} payload", record["payload_in_esi"],
                   {"kind": "lea", "register": "esi", "base": "ecx", "disp": 0x20})
    checks.exact(f"{CAR_RECORD_TAG} name size", record["name"]["size"], "bb" + CAR_NAME_BYTES.to_bytes(4, "little").hex())
    checks.operand(f"{CAR_RECORD_TAG} name destination", record["name"]["destination"],
                   {"kind": "lea", "register": "edx", "base": "esi", "disp": CAR_NAME_OFFSET})
    checks.call(f"{CAR_RECORD_TAG} name read", record["name"]["call"], STRING_READER)
    next_tag = record["next_tag"]
    checks.exact("Car tag loop head", next_tag["mode"], "ba02000000")
    checks.exact("Car tag loop reader", next_tag["reader"], "89f8")
    checks.call("Car tag loop next-tag read", next_tag["call"], NEXT_TAG_READER)
    link = RECORD_LINK_SITES
    checks.exact("Record link saves ECX", link["push_ecx"], "51", "record link")
    for va in link["pop_ecx"]:
        checks.exact("Record link restores ECX", va, "59", "record link")
    for label, va, expected in (("first record's next", link["first"]["node_next"], ("store", "eax", "ebx")),
                                ("database's first record", link["first"]["database_first"], ("store", "edx", "eax")),
                                ("previous node's next", link["after"]["previous_next"], ("store", "ebx", "eax")),
                                ("linked node's next", link["after"]["node_next"], ("store", "eax", "ecx"))):
        kind, base, register = expected
        checks.operand(f"Record link {label}", va, {"kind": kind, "width": "dword", "base": base, "disp": 0x10,
                                                    "register": register}, "record link")

    used = set()
    offsets = {}
    for tag, entry in stores.items():
        problems = found.setdefault(tag, [])
        checks.problems = problems
        if tag_ids.get(tag) != entry["id"]:
            registered = "no registry ID" if tag not in tag_ids else f"registry ID 0x{tag_ids[tag]:x}"
            problems.append(f"{tag}: analysis/tags.json gives {registered}, the map says 0x{entry['id']:x}")
        read, lookup = entry["read"], entry["lookup"]
        problems += select_problems(checks, entry["select"], tag, entry["id"], read["size"])
        checks.exact(f"{tag} name size", read["size"], "bb" + CAR_REFERENCE_NAME_BYTES.to_bytes(4, "little").hex())
        buffer, passed = checks.site(f"{tag} name buffer", read["buffer"]), checks.site(f"{tag} lookup name", lookup["name"])
        checks.call(f"{tag} name read", read["call"], STRING_READER)
        if buffer is not None and passed is not None:
            into, out = memory_operand(buffer), memory_operand(passed)
            if not (into and out and (into["kind"], into["register"], out["kind"], out["register"])
                    == ("lea", "edx", "lea", "eax") and (into["base"], into["disp"]) == (out["base"], out["disp"])):
                problems.append(f"{tag}: the lookup at {lookup['call']} is not passed the buffer the name was read into "
                                f"({read['buffer']} {buffer}, {lookup['name']} {passed})")
        target = lookups.get(entry["database"], {}).get("routine")
        if target != lookup["target"]:
            problems.append(f"{tag}: it calls {lookup['target']}, but the {entry['database']} lookup is {target}")
        checks.call(f"{tag} lookup call", lookup["call"], lookup["target"])
        offset = int(entry["offset"], 16)
        checks.operand(f"{tag} + {entry['offset']}", entry["store"],
                       {"kind": "store", "width": "dword", "base": "esi", "disp": offset, "register": "eax"})
        if int(entry["store"], 16) in checks.by_va and not checks.about(entry["store"], tag):
            problems.append(f"{tag} + {entry['offset']}: the claim at {entry['store']} is not about {tag}")
        if not CAR_NAME_OFFSET + CAR_NAME_BYTES <= offset <= CAR_RECORD_SIZE - 4:
            problems.append(f"{tag} + {entry['offset']}: not a dword inside the 0x{CAR_RECORD_SIZE:x}-byte record past "
                            "its name")
        if offset in offsets:
            problems.append(f"{tag} + {entry['offset']}: {offsets[offset]} stores there too")
        offsets.setdefault(offset, tag)
        if "missing" in entry:
            problems += missing_record_problems(checks, tag, entry, int(next_tag["mode"], 16))
        used.add(entry["database"])
    checks.problems = found[None]
    mapped = {int(entry["store"], 16) for entry in stores.values()}
    for va, raw in sorted(checks.by_va.items()):
        decoded = memory_operand(raw)
        if (CAR_LOADER_SPAN[0] <= va < CAR_LOADER_SPAN[1] and decoded and decoded["kind"] == "store"
                and decoded["base"] == "esi" and va not in mapped):
            found[None].append(f"byte-checked car record store at 0x{va:08x} ({raw}) is in no mapped reference")

    for name in sorted(used):
        entry = lookups.get(name)
        if entry is None:
            found[None].append(f"no lookup for the {name} database")
            continue
        where, routine = f"{name} lookup", int(entry["routine"], 16)
        database = int(entry["database"], 16)
        lookup_shape_problems(checks, where, routine, database)
        checks.exact(f"{name} database created", entry["created"], "a3" + database.to_bytes(4, "little").hex(),
                     entry["loader"])
        reads = entry["name"]
        checks.exact(f"{name} name size", reads["size"], "bb" + ENGINE_NAME_BYTES.to_bytes(4, "little").hex(),
                     entry["loader"])
        advance = checks.site(f"{name} payload", reads["payload"], entry["loader"])
        destination = checks.site(f"{name} name destination", reads["destination"], entry["loader"])
        if advance is not None and destination is not None:
            # add r32, 0x20 (83 /0 ib) then mov edx, r32 (89 /r): the name is read at the payload's start.
            add, move = bytes.fromhex(advance), bytes.fromhex(destination)
            if not (len(add) == 3 and add[0] == 0x83 and add[1] >> 3 == 0x18 and add[2] == 0x20 and len(move) == 2
                    and move[0] == 0x89 and move[1] >> 6 == 3 and move[1] & 7 == 2 and (move[1] >> 3) & 7 == add[1] & 7):
                found[None].append(f"{name}: {reads['payload']} ({advance}) and {reads['destination']} ({destination}) "
                                   "are not `add r32, 0x20` and `mov edx, r32` of the same register")
        checks.call(f"{name} name read", reads["call"], STRING_READER, entry["loader"])
    if used:
        for relative, expected in STRING_COMPARE_SHAPE.items():
            va = f"0x{STRING_COMPARE + relative:08x}"
            checks.exact(f"string compare + 0x{relative:02x}", va, expected, "string compare")
    return found


def car_reference_bases(evidence=None, tag_ids=None):
    """Return {tag: BYTE_CHECKED or DECLARED}: byte-checked only when the record, shared and tag's sites all check."""
    evidence = load_field_evidence() if evidence is None else evidence
    found = car_evidence_problems(evidence, load_tag_ids() if tag_ids is None else tag_ids)
    return {tag: BYTE_CHECKED if not found[None] and not found.get(tag) else DECLARED for tag in CAR_REFERENCE_STORES}


def fold_name(name):
    """Lower-case A-Z only, as the string compare at 0x00534980 does to both names."""
    return name.translate(str.maketrans("ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklmnopqrstuvwxyz"))


def resolve_car_references(cars, targets, bases=None):
    """Return {car: {tag: reference}} resolving each car's CAR_REFERENCE_STORES tags against `targets`.

    targets maps each database name (engines, gearboxes, tyres, brakes) to its parsed records; bases is
    car_reference_bases() (read from the committed evidence when None). Names match as the lookups compare them:
    equal once A-Z are lower-cased. A reference that is missing, has other than one value, does not fit the
    0x40-byte name read, matches no record or matches more than one is refused (the lookups return the first match
    in their list, whose order this does not establish). Each reference names its source line, the target record
    and the line that declares it, whether the match was exact, the lookup and offset, and its basis.
    """
    bases = car_reference_bases() if bases is None else bases
    index = {name: {} for name in targets}
    for name, records in targets.items():
        for record in records:
            index[name].setdefault(fold_name(record["type"]), []).append(record)
    references = {}
    for car in cars:
        resolved = {}
        for tag, entry in CAR_REFERENCE_STORES.items():
            field = car["fields"].get(tag)
            if field is None:
                raise TextDatabaseError(car["line"], f"car {car['type']!r} has no :{tag}")
            if len(field["values"]) != 1 or not isinstance(field["values"][0], str):
                raise TextDatabaseError(field["line"], f":{tag} needs exactly one name")
            name = field["values"][0]
            if len(name) >= CAR_REFERENCE_NAME_BYTES:
                raise TextDatabaseError(field["line"], f":{tag} name {name!r} does not fit the loader's "
                                                       f"0x{CAR_REFERENCE_NAME_BYTES:x}-byte read")
            matches = index[entry["database"]].get(fold_name(name), [])
            if not matches:
                raise TextDatabaseError(field["line"], f"car {car['type']!r} :{tag} {name!r} matches no "
                                                       f"{entry['database']} record")
            if len(matches) > 1:
                raise TextDatabaseError(field["line"], f"car {car['type']!r} :{tag} {name!r} matches "
                                                       f"{len(matches)} {entry['database']} records ignoring case: "
                                                       + ", ".join(f"{match['type']} (line {match['line']})"
                                                                   for match in matches))
            target, = matches
            resolved[tag] = {"name": name, "line": field["line"], "database": entry["database"],
                             "target": target["type"], "target_line": target["line"],
                             "match": "exact" if target["type"] == name else "ignoring case",
                             "lookup": entry["lookup"]["target"], "record_offset": entry["offset"],
                             "basis": bases[tag]}
        references[car["type"]] = resolved
    return references


def car_reference_targets(references):
    """Count, per reference tag, the distinct records the cars reference."""
    return {tag: len({entries[tag]["target"] for entries in references.values()}) for tag in CAR_REFERENCE_STORES}


def car_usage(references):
    """Return {database: {record: [(car, tag, basis), ...]}}, the cars that name each record, from `references`.

    references is resolve_car_references()'s result (cars.json's `references`), whose cars are in CARDATA.DAT order;
    each record's list keeps that order, and within one car the CAR_REFERENCE_STORES order, so a car whose front and
    back tyre name the same record is listed twice, once per tag. Only a record a car names directly is counted: a
    record that the named one inherits from is not, so a parent such as DEFAULT_ROAD is used by no car through its
    children. Every database a reference resolves into has an entry, even when it is empty.
    """
    usage = {entry["database"]: {} for entry in CAR_REFERENCE_STORES.values()}
    for car, entries in references.items():
        for tag in CAR_REFERENCE_STORES:
            reference = entries[tag]
            usage[reference["database"]].setdefault(reference["target"], []).append((car, tag, reference["basis"]))
    return usage


def check_car_usage(usage, references):
    """Refuse a reverse index that drops, duplicates or moves a car reference; return the distinct records per tag.

    Each (car, tag) of `references` must appear exactly once in `usage`, under the record and database it resolves to
    and with its basis, and nothing else may, so the distinct records per tag are car_reference_targets()'s.
    """
    expected = Counter((reference["database"], reference["target"], car, tag, reference["basis"])
                       for car, entries in references.items() for tag, reference in entries.items())
    found = Counter((database, record, car, tag, basis) for database, records in usage.items()
                    for record, users in records.items() for car, tag, basis in users)
    missing, extra = sorted(expected - found), sorted(found - expected)
    require(not missing and not extra, "The cars' reverse index disagrees with their references: "
                                       + "; ".join([*(f"missing {car} {tag} -> {database} {record}"
                                                      for database, record, car, tag, _ in missing),
                                                    *(f"unexpected {car} {tag} -> {database} {record}"
                                                      for database, record, car, tag, _ in extra)]))
    return {tag: len({record for records in usage.values() for record, users in records.items()
                      if any(user_tag == tag for _, user_tag, _ in users)}) for tag in CAR_REFERENCE_STORES}


def engine_derived_offsets(tag):
    """Return {offset: conditional} for each derived offset the tag's handler writes."""
    return {offset: bool(store.get("conditional")) for offset, store in ENGINE_FIELD_STORES[tag]["offsets"].items()
            if store.get("derived")}


def own_origin(name, tag, field):
    """The origin of a record's own declaration of one mapped tag, as the replay and the recursion carry it."""
    origin = {"source": name, "source_line": field["line"], "values": field["values"], "path": [name]}
    if field["rows"]:
        origin["rows"] = field["rows"]
    return origin


def zero_origin(name):
    """The origin of a field nobody declares: the record allocator's zero fill, seen from record `name`."""
    return {"status": ZERO_FILLED, "path": [name]}


def via(origin, name):
    """The same origin seen from `name`, which copied it from the record its path starts at."""
    return {**origin, "path": [name, *origin["path"]]}


def described(origin, keys=("source", "source_line")):
    """Return an origin's status (declared, inherited or zero-filled), its path and, unless zero-filled, `keys`."""
    if origin.get("status") == ZERO_FILLED:
        return {"status": ZERO_FILLED, "path": origin["path"]}
    status = "declared" if len(origin["path"]) == 1 else "inherited"
    return {"status": status, **{key: origin[key] for key in keys}, "path": origin["path"]}


def engine_field(tag, origin, derived):
    """Return one effective engine entry from the tag's origin and its derived offsets' possible origins."""
    entry = {**described(origin, ("values", "source", "source_line")), "offsets": list(ENGINE_FIELD_STORES[tag]["offsets"])}
    for key in ("rows", "max_rpm"):
        if key in origin:
            entry[key] = origin[key]
    conditional = engine_derived_offsets(tag)
    if conditional:
        entry["derived"] = {offset: {"label": "derived", "conditional": conditional[offset],
                                     "origins": [described(item) for item in derived[offset]]}
                            for offset in conditional}
    # Entries share origins along a chain; copy so that no entry aliases another's or the records' lists.
    return deepcopy(entry)


def engine_events(record):
    """Return the record's declarations and its INHERIT_TYPE, in line order, as the loader meets them."""
    return sorted(record["fields"].items(), key=lambda item: item[1]["line"])


def untagged_inherit_lines(record):
    """Return the record's colon-less `INHERIT_TYPE <name>` lines, as parsed into its `untagged` list."""
    return [item for item in record["untagged"] if len(item["tokens"]) == 2 and item["tokens"][0] == "INHERIT_TYPE"]


def with_applied_inherits(records, evidence=None, allowed=None):
    """Return the records with each allow-listed colon-less INHERIT_TYPE line added as its INHERIT_TYPE field.

    `allowed` defaults to APPLIED_UNTAGGED_INHERIT and `evidence` to the committed field-evidence.json (read only when
    an allow-listed record is present). The added field is `{"line", "values": [parent], "rows": [], "basis"}`; the
    record's `untagged` list is unchanged and no other record is touched. Refuses, with ValueError, an allow-listed
    record whose colon-less INHERIT_TYPE lines are not exactly the listed one (line and tokens), one that also has a
    :INHERIT_TYPE, and any required instruction site missing from the evidence.
    """
    allowed = APPLIED_UNTAGGED_INHERIT if allowed is None else allowed
    merged = []
    for record in records:
        name = record["type"]
        entry = allowed.get(name)
        if entry is None:
            merged.append(record)
            continue
        listed = {"line": entry["line"], "tokens": list(entry["tokens"])}
        lines = untagged_inherit_lines(record)
        found = "; ".join(f"line {item['line']}: {' '.join(item['tokens'])}" for item in lines) or "none"
        require(lines == [listed], f"Refusing to apply {name}'s colon-less INHERIT_TYPE line: the allow-list names "
                f"line {entry['line']}: {' '.join(entry['tokens'])}, the file has {found}")
        require("INHERIT_TYPE" not in record["fields"], f"Refusing to apply {name}'s colon-less INHERIT_TYPE line: "
                f"the record also has :INHERIT_TYPE on line {record['fields'].get('INHERIT_TYPE', {}).get('line')}")
        if evidence is None:
            evidence = load_field_evidence()
        present = {site["va"] for site in evidence}
        missing = [va for va in entry["sites"] if va not in present]
        require(not missing, f"Refusing to apply {name}'s colon-less INHERIT_TYPE line: its {entry['basis']['label']} "
                "lacks field-evidence.json sites " + ", ".join(f"0x{va:08x}" for va in missing))
        inherit = {"line": entry["line"], "values": [entry["tokens"][1]], "rows": [],
                   "basis": {key: list(value) if isinstance(value, tuple) else value
                             for key, value in entry["basis"].items()}}
        merged.append({**record, "fields": {**record["fields"], "INHERIT_TYPE": inherit}})
    return merged


def inherit_entry(inherit):
    """The `inherit_type` of an effective entry: line, parent, whether it is written with a colon and any basis."""
    entry = {"line": inherit["line"], "parent": inherit["values"][0], "colon": "basis" not in inherit}
    if "basis" in inherit:
        entry["basis"] = inherit["basis"]
    return entry


def effective_engine_fields(records, evidence=None):
    """Return, for each engine with :INHERIT_TYPE, the declaration that ends up in each mapped tag's fields.

    An allow-listed colon-less INHERIT_TYPE line counts as :INHERIT_TYPE (with_applied_inherits(), which `evidence`
    is passed to); its entry's `inherit_type` has `colon: false` and the basis.

    Replays the loader at 0x005227f0 in file order: each record starts zero-filled, each tag in ENGINE_FIELD_STORES
    stores its declaration, and INHERIT_TYPE copies the parent's effective state over every offset ENGINE_COPY
    covers (all of them, the 18 torque slots included), so a declaration made before it is overwritten (listed under
    `overwritten`). TORQUE_ARRAY zero-fills its whole block before storing rows, so a record's own table replaces
    the parent's and never mixes rows with it; each TORQUE_ARRAY origin carries `max_rpm`, the MAX_RPM origin in its
    record when it was parsed, whose path runs from that record. Derived offsets carry their possible origins: the
    producing declaration and, for a conditional store, whatever the offset held before. Tags without a
    byte-checked store are listed under `unmapped`. Values stay the declared text; nothing is computed.
    """
    return replay_engine_fields(with_applied_inherits(records, evidence))


def replay_engine_fields(records):
    """effective_engine_fields() on records whose INHERIT_TYPE fields are already final (allow-list applied)."""
    state = {}
    entries = {}
    for record in records:
        name = record["type"]
        fields = {tag: zero_origin(name) for tag in ENGINE_FIELD_STORES}
        derived = {(tag, offset): [zero_origin(name)] for tag in ENGINE_FIELD_STORES for offset in engine_derived_offsets(tag)}
        own, overwritten, unmapped = [], [], []
        for tag, field in engine_events(record):
            if tag == "INHERIT_TYPE":
                parent = field["values"][0]
                if parent not in state:
                    raise TextDatabaseError(field["line"], f"{name!r} inherits {parent!r}, which is not an earlier record")
                overwritten += own
                own = []
                fields = {key: via(origin, name) for key, origin in state[parent]["fields"].items()}
                derived = {key: [via(origin, name) for origin in origins] for key, origins in state[parent]["derived"].items()}
            elif tag in ENGINE_FIELD_STORES:
                origin = own_origin(name, tag, field)
                if tag == "TORQUE_ARRAY":
                    # The handler reads its row count from +0x30 as it is now (0x0052292b).
                    origin["max_rpm"] = described(fields["MAX_RPM"])
                fields[tag] = origin
                own.append({"tag": tag, "line": field["line"], "values": field["values"]})
                produced = {"source": name, "source_line": field["line"], "path": [name]}
                for offset, conditional in engine_derived_offsets(tag).items():
                    derived[tag, offset] = [produced, *derived[tag, offset]] if conditional else [produced]
            else:
                unmapped.append({"tag": tag, "line": field["line"], "status": UNMAPPED})
        state[name] = {"fields": fields, "derived": derived}
        inherit = record["fields"].get("INHERIT_TYPE")
        if inherit is None:
            continue
        entries[name] = {"inherit_type": inherit_entry(inherit),
                         "fields": {tag: engine_field(tag, fields[tag], {offset: derived[tag, offset]
                                                                          for offset in engine_derived_offsets(tag)})
                                    for tag in ENGINE_FIELD_STORES},
                         "overwritten": overwritten, "unmapped": unmapped}
    return entries


def engine_fields_by_recursion(records, evidence=None):
    """Derive each inheriting engine's effective fields a second way, independent of effective_engine_fields().

    An allow-listed colon-less INHERIT_TYPE line counts as :INHERIT_TYPE, as there (with_applied_inherits()).

    Parent first, per record and tag: the record's own declaration counts when it follows its INHERIT_TYPE line (or
    the record has none), otherwise the field is whatever the parent ends up with, and a root that does not declare
    it is zero-filled. The MAX_RPM a TORQUE_ARRAY was parsed with is the record's own when declared before the
    table and in effect, else the parent's final one when INHERIT_TYPE precedes the table, else zero. A derived
    offset holds its tag's own declaration in effect, followed, for a conditional store, by what it held before.
    """
    records = with_applied_inherits(records, evidence)
    by_name = {record["type"]: record for record in records}
    order = {record["type"]: i for i, record in enumerate(records)}

    def parent_of(name):
        inherit = by_name[name]["fields"].get("INHERIT_TYPE")
        if inherit is None:
            return None, None
        parent = inherit["values"][0]
        if parent not in by_name or order[parent] >= order[name]:
            raise TextDatabaseError(inherit["line"], f"{name!r} inherits {parent!r}, which is not an earlier record")
        return parent, inherit["line"]

    def in_effect(name, tag):
        own = by_name[name]["fields"].get(tag)
        _, line = parent_of(name)
        return own if own is not None and (line is None or own["line"] > line) else None

    def max_rpm_at(name, line):
        own = in_effect(name, "MAX_RPM")
        parent, inherit_line = parent_of(name)
        if own is not None and own["line"] < line:
            return own_origin(name, "MAX_RPM", own)
        if parent is not None and inherit_line < line:
            return via(origin(parent, "MAX_RPM"), name)
        return zero_origin(name)

    def origin(name, tag):
        own = in_effect(name, tag)
        if own is not None:
            found = own_origin(name, tag, own)
            if tag == "TORQUE_ARRAY":
                found["max_rpm"] = described(max_rpm_at(name, own["line"]))
            return found
        parent, _ = parent_of(name)
        return via(origin(parent, tag), name) if parent is not None else zero_origin(name)

    def derived(name, tag, conditional):
        own = in_effect(name, tag)
        parent, _ = parent_of(name)
        before = ([via(item, name) for item in derived(parent, tag, conditional)] if parent is not None
                  else [zero_origin(name)])
        if own is None:
            return before
        produced = {"source": name, "source_line": own["line"], "path": [name]}
        return [produced, *before] if conditional else [produced]

    return {record["type"]: {tag: engine_field(tag, origin(record["type"], tag),
                                               {offset: derived(record["type"], tag, conditional)
                                                for offset, conditional in engine_derived_offsets(tag).items()})
                             for tag in ENGINE_FIELD_STORES}
            for record in records if "INHERIT_TYPE" in record["fields"]}


def check_effective_engine_fields(records, effective, evidence=None):
    """Compare effective_engine_fields() output with engine_fields_by_recursion(); refuse any difference."""
    expected = engine_fields_by_recursion(records, evidence)
    require(set(effective) == set(expected), "Engine effective field record set mismatch")
    for name, fields in expected.items():
        for tag, entry in fields.items():
            require(effective[name]["fields"].get(tag) == entry,
                    f"Engine effective field disagrees with the parent-first derivation: {name} {tag}")
        require(set(effective[name]["fields"]) == set(fields), "Engine effective field tag set mismatch: " + name)


def engine_field_counts(effective):
    """Count, for each mapped engine tag, how many inheriting records end up with each status."""
    counts = {tag: {} for tag in ENGINE_FIELD_STORES}
    for entry in effective.values():
        for tag, field in entry["fields"].items():
            counts[tag][field["status"]] = counts[tag].get(field["status"], 0) + 1
    return counts


def torque_without_own_max_rpm(effective):
    """Return (record, TORQUE_ARRAY source) for each torque table not parsed with its own record's MAX_RPM."""
    return [(name, field["source"]) for name, entry in effective.items()
            for field in [entry["fields"]["TORQUE_ARRAY"]] if "max_rpm" in field and field["max_rpm"]["status"] != "declared"]


def untagged_inherit_consequences(records, evidence=None):
    """Return, per root record with one untagged `INHERIT_TYPE <earlier record>` line, what depends on that line.

    For each mapped tag the record does not declare, `fields` gives both readings: `if_ignored`, the zero fill the
    record keeps as parsed, and `if_applied`, the effective entry effective_engine_fields() gives when the line is read
    as :INHERIT_TYPE. `overwritten_if_applied` lists the record's own declarations that reading would overwrite.
    `status` is `applied`, with the allow-list's `basis`, for a line with_applied_inherits() applies, and otherwise
    `unresolved`: nothing here decides whether the game honours a line that is not allow-listed.
    """
    merged = with_applied_inherits(records, evidence)
    consequences = {}
    for index, record in enumerate(records):
        names = {earlier["type"] for earlier in records[:index]}
        lines = [item for item in untagged_inherit_lines(record) if item["tokens"][1] in names]
        if len(lines) != 1 or "INHERIT_TYPE" in record["fields"]:
            continue
        line, parent, name = lines[0]["line"], lines[0]["tokens"][1], record["type"]
        inherit = merged[index]["fields"].get("INHERIT_TYPE", {"line": line, "values": [parent], "rows": []})
        applied = {**record, "fields": {**record["fields"], "INHERIT_TYPE": inherit}}
        entry = replay_engine_fields(merged[:index] + [applied])[name]
        consequences[name] = {"line": line, "tokens": lines[0]["tokens"], "parent": parent,
                              "status": "applied" if "basis" in inherit else "unresolved",
                              **({"basis": inherit["basis"]} if "basis" in inherit else {}),
                              "fields": {tag: {"if_ignored": described(zero_origin(name)),
                                               "if_applied": entry["fields"][tag]}
                                         for tag in ENGINE_FIELD_STORES if tag not in record["fields"]},
                              "overwritten_if_applied": entry["overwritten"]}
    return consequences


def load_field_evidence(path=REPO_ROOT / "analysis/selected/field-evidence.json"):
    return json.loads(Path(path).read_text())


def sources_in_file_order(records):
    """Return each tyre's table sources from its own tables, else its parent's sources.

    An independent check on resolve_tyre_tables(): it does not walk chains through
    table_path(). parse() only accepts an INHERIT_TYPE naming an earlier record, so
    every parent's sources are known before its children. A missing table is None.
    """
    sources = {}
    for record in records:
        inherit = record["fields"].get("INHERIT_TYPE")
        parent = sources.get(inherit["values"][0], {}) if inherit else {}
        sources[record["type"]] = {table: record["type"] if has_local_table(record, table) else parent.get(table)
                                   for table in RESOLVED_TYRE_TABLES}
    return sources


def check_table_provenance(records, provenance):
    """Check that every provenance path follows INHERIT_TYPE to a record declaring the table on source_line."""
    by_name = {record["type"]: record for record in records}
    require(set(provenance) == set(by_name), "Tyre table provenance record set mismatch")
    for name, tables in provenance.items():
        require(set(tables) == set(RESOLVED_TYRE_TABLES), "Tyre table provenance table set mismatch: " + name)
        for table, entry in tables.items():
            label = f"{name} {table}"
            path = entry["path"]
            require(path and path[0] == name, "Tyre table provenance path does not start at its record: " + label)
            require(entry["source"] == path[-1], "Tyre table provenance source is not the path end: " + label)
            for here, there in zip(path, path[1:], strict=False):
                record = by_name.get(here)
                inherit = record and record["fields"].get("INHERIT_TYPE")
                require(inherit and inherit["values"] == [there] and not has_local_table(record, table),
                        f"Tyre table provenance hop {here} -> {there} does not follow INHERIT_TYPE: " + label)
            source = by_name.get(path[-1])
            require(source and has_local_table(source, table) and table_line(source, table) == entry["source_line"],
                    "Tyre table provenance source does not declare the table on source_line: " + label)
            require({key: entry[key] for key in ("accessor", "record_offset")} == TYRE_TABLE_ACCESSORS[table],
                    "Tyre table provenance accessor mismatch: " + label)


def table_sources(resolved):
    """Count, for each table, how many records resolve it to each source record."""
    counts = {table: {} for table in RESOLVED_TYRE_TABLES}
    for sources in resolved.values():
        for table, source in sources.items():
            counts[table][source] = counts[table].get(source, 0) + 1
    return counts


def load_known_tags(path=REPO_ROOT / "analysis/tags.json"):
    return {tag["name"] for tag in json.loads(Path(path).read_text())}


def load_tag_ids(path=REPO_ROOT / "analysis/tags.json"):
    return {tag["name"]: tag["id"] for tag in json.loads(Path(path).read_text())}


def load_layout_header(path=REPO_ROOT / "recovered/fr3_database_layouts.h"):
    return Path(path).read_text()


def read_database(game_dir, relative, known_tags, sound_info=False):
    """Read and parse one database; CARDATA.DAT with parse_cars(), BRAKDATA.DAT with parse_brakes() and BODYDATA.DAT
    with parse_bodies()."""
    data = (Path(game_dir) / relative).read_bytes()
    if relative == DATABASES["cars"]:
        records = parse_cars(data, known_tags)
    elif relative == DATABASES["brakes"]:
        records = parse_brakes(data, known_tags)
    elif relative == DATABASES["bodies"]:
        records = parse_bodies(data, known_tags)
    else:
        records = parse(data, known_tags, sound_info)
    return {"source": relative, "sha256": hashlib.sha256(data).hexdigest(), "records": records}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def table_dimensions(records, tag):
    """Return block count and the shape shared by every block of one tag."""
    blocks = [record["fields"][tag] for record in records if tag in record["fields"]]
    require(blocks and all(not field["values"] for field in blocks), "Tyre table is not a block: " + tag)
    # The parser already gives every row of one block the same column count.
    shapes = {(len(field["rows"]), len(field["rows"][0])) for field in blocks}
    require(len(shapes) == 1, "Tyre table shapes differ: " + tag)
    (rows, columns), = shapes
    return {"blocks": len(blocks), "rows": rows, "columns": columns}


def verify_text_databases(game_dir, known_tags, evidence=None, tag_ids=None, header=None, brake_loader=None,
                          body_loader=None, body_helper=None):
    """Check the parsed demo databases against the counts observed in the data.

    evidence is the field-evidence.json site list, tag_ids the analysis/tags.json name-to-ID map, header the
    text of recovered/fr3_database_layouts.h and brake_loader, body_loader and body_helper the asm_lines() of
    load_brake_database.asm, load_body_database.asm and derive_body_dimensions.asm; by default the committed ones are
    read.
    """
    engines = read_database(game_dir, DATABASES["engines"], known_tags)["records"]
    gearboxes = read_database(game_dir, DATABASES["gearboxes"], known_tags)["records"]
    tyres = read_database(game_dir, DATABASES["tyres"], known_tags, sound_info=True)["records"]
    require(len(engines) == 56, f"Engine record count mismatch: {len(engines)}")
    require(len(gearboxes) == 14, f"Gearbox record count mismatch: {len(gearboxes)}")
    torque = [record["fields"]["TORQUE_ARRAY"] for record in engines if "TORQUE_ARRAY" in record["fields"]]
    require(len(torque) == 43, f"Torque array count mismatch: {len(torque)}")
    require(all(not field["values"] and 5 <= len(field["rows"]) <= 10 and all(len(row) == 2 for row in field["rows"])
                for field in torque), "Torque array shape mismatch")
    inherits = [record for record in engines if "INHERIT_TYPE" in record["fields"]]
    require(len(inherits) == 51, f"Engine inheritance count mismatch: {len(inherits)}")
    evidence = load_field_evidence() if evidence is None else evidence
    problems = engine_evidence_problems(evidence, load_tag_ids() if tag_ids is None else tag_ids)
    require(not problems, "Engine stores lack byte-checked evidence: " + "; ".join(problems))
    problems = engine_layout_problems(load_layout_header() if header is None else header)
    require(not problems, "Engine stores disagree with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    unmapped = unmapped_engine_tags(engines)
    require(not unmapped, "Engine tags without a byte-checked store: "
            + ", ".join(f"{tag} (first in {name}, line {line})" for tag, (name, line) in unmapped.items()))
    fields = effective_engine_fields(engines, evidence)
    require(set(fields) == {record["type"] for record in inherits} | set(APPLIED_UNTAGGED_INHERIT),
            "Engine effective field record set mismatch")
    require(len(fields) == 52, f"Engine effective field record count mismatch: {len(fields)}")
    check_effective_engine_fields(engines, fields, evidence)
    early = sorted(name for name, entry in fields.items() if entry["overwritten"])
    require(not early, "Engine fields declared before INHERIT_TYPE: " + ", ".join(early))
    unmapped = sorted(name for name, entry in fields.items() if entry["unmapped"])
    require(not unmapped, "Engine effective fields with an unmapped tag: " + ", ".join(unmapped))
    stray = torque_without_own_max_rpm(fields)
    require(not stray, "TORQUE_ARRAY parsed without its record's own MAX_RPM: "
            + ", ".join(f"{name} (from {source})" for name, source in stray))
    engine_counts = engine_field_counts(fields)
    require(engine_counts == ENGINE_FIELD_COUNTS, f"Engine effective field counts mismatch: {engine_counts}")
    consequences = untagged_inherit_consequences(engines, evidence)
    require(set(consequences) == {"INDIGO"}, "Engines with a colon-less INHERIT_TYPE line to an earlier record: "
            + (", ".join(consequences) or "none") + "; expected INDIGO only")
    indigo = fields["INDIGO"]["inherit_type"]
    require(consequences["INDIGO"]["status"] == "applied" and not consequences["INDIGO"]["overwritten_if_applied"]
            and (indigo["line"], indigo["parent"], indigo["colon"]) == (1410, "DEFAULT_TRACK", False),
            "INDIGO's colon-less INHERIT_TYPE line is not applied from line 1410 to DEFAULT_TRACK without overwriting")
    for record in gearboxes:
        require(set(record["fields"]) == GEARBOX_TAGS, "Gearbox tag set mismatch: " + record["type"])
    missing, extra = unmapped_gearbox_tags()
    require(not missing and not extra, "GEARBOX_FIELD_STORES does not cover exactly GEARBOX_TAGS: "
            + "; ".join(part for part in (missing and "unmapped " + ", ".join(missing),
                                          extra and "not a gearbox tag " + ", ".join(extra)) if part))
    problems = gearbox_evidence_problems(evidence, load_tag_ids() if tag_ids is None else tag_ids)
    require(not problems, "Gearbox stores lack byte-checked evidence: " + "; ".join(problems))
    problems = gearbox_layout_problems(load_layout_header() if header is None else header)
    require(not problems, "Gearbox stores disagree with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    require(len(tyres) == 109, f"Tyre record count mismatch: {len(tyres)}")
    tyre_inherits = [record for record in tyres if "INHERIT_TYPE" in record["fields"]]
    require(len(tyre_inherits) == 108, f"Tyre inheritance count mismatch: {len(tyre_inherits)}")
    tables = {tag: table_dimensions(tyres, tag) for tag in TYRE_TABLES}
    require(tables == TYRE_TABLES, f"Tyre table dimensions mismatch: {tables}")
    sounds = {record["type"]: len(record["sound_info"]) for record in tyres if record["sound_info"]}
    require(sounds == SOUND_INFO_COUNTS, f"Sound entry count mismatch: {sounds}")
    entries = [entry for record in tyres for entry in record["sound_info"]]
    require(all(entry["value_count"] == 10 for entry in entries), "Sound entry row count mismatch")
    resolved = resolve_tyre_tables(tyres)
    sources = table_sources(resolved)
    require(sources == TYRE_TABLE_SOURCES, f"Tyre table source mismatch: {sources}")
    expected = sources_in_file_order(tyres)
    require(resolved == expected, "resolved_tables disagrees with INHERIT_TYPE resolved in file order")
    provenance = tyre_table_provenance(tyres)
    check_table_provenance(tyres, provenance)
    require({name: {table: entry["source"] for table, entry in tables.items()} for name, tables in provenance.items()}
            == expected, "Tyre table provenance disagrees with INHERIT_TYPE resolved in file order")
    problems = scalar_evidence_problems(evidence)
    require(not problems, "Tyre scalar stores lack byte-checked evidence: " + "; ".join(problems))
    scalars = effective_scalars(tyres)
    require(set(scalars) == {record["type"] for record in tyre_inherits}, "Tyre effective scalar record set mismatch")
    check_effective_scalars(tyres, scalars)
    # docs/analysis.md states that every demo record declares its scalars after INHERIT_TYPE, so none is overwritten.
    early = sorted(name for name, entry in scalars.items() if entry["overwritten"])
    require(not early, "Tyre scalars declared before INHERIT_TYPE: " + ", ".join(early))
    unmapped = sorted(name for name, entry in scalars.items() if entry["unmapped"])
    require(not unmapped, "Tyre scalar tags without a byte-checked store: " + ", ".join(unmapped))
    counts = scalar_counts(scalars)
    require(counts == TYRE_SCALAR_COUNTS, f"Tyre effective scalar counts mismatch: {counts}")
    untagged = [{"record": record["type"], **item}
                for record in engines + gearboxes + tyres for item in record["untagged"]]
    require(untagged == [{"record": "INDIGO", "line": 1410, "tokens": ["INHERIT_TYPE", "DEFAULT_TRACK"]}],
            "Untagged line set mismatch")
    cars = read_database(game_dir, DATABASES["cars"], known_tags)["records"]
    require(len(cars) == 55, f"Car record count mismatch: {len(cars)}")
    performance = {len(record["repeated"]["CAR_PERFORMANCE"]) for record in cars}
    require(performance == {CAR_PERFORMANCE_ENTRIES}, f"CAR_PERFORMANCE entries per car mismatch: {sorted(performance)}")
    found = car_evidence_problems(evidence, load_tag_ids() if tag_ids is None else tag_ids)
    problems = [problem for items in found.values() for problem in items]
    require(not problems, "Car references lack byte-checked evidence: " + "; ".join(problems))
    brakes = read_database(game_dir, DATABASES["brakes"], known_tags)["records"]
    require(len(brakes) == 12, f"Brake record count mismatch: {len(brakes)}")
    bases = {tag: BYTE_CHECKED for tag in CAR_REFERENCE_STORES}
    references = resolve_car_references(cars, {"engines": engines, "gearboxes": gearboxes, "tyres": tyres,
                                               "brakes": brakes}, bases)
    targets = car_reference_targets(references)
    require(targets == CAR_REFERENCE_TARGETS, f"Car reference target counts mismatch: {targets}")
    inexact = sorted(f"{car} {tag}" for car, entries in references.items() for tag, entry in entries.items()
                     if entry["match"] != "exact")
    require(not inexact, "Car references that match only ignoring case: " + ", ".join(inexact))
    # No demo brake declares INHERIT_TYPE, so brakes.json's effective_fields is empty; the copy is still byte-checked.
    brake_inherits = [record["type"] for record in brakes if "INHERIT_TYPE" in record["fields"]]
    require(not brake_inherits, "Brakes that declare INHERIT_TYPE: " + ", ".join(brake_inherits))
    for record in brakes:
        require(set(record["fields"]) == BRAKE_TAGS, "Brake tag set mismatch: " + record["type"])
    brake_fields = effective_brake_fields(brakes)
    check_effective_scalars(brakes, brake_fields, BRAKE_FIELD_STORES, "Brake effective field")
    missing, extra = unmapped_brake_tags()
    require(not missing and not extra, "BRAKE_FIELD_STORES does not cover exactly BRAKE_TAGS: "
            + "; ".join(part for part in (missing and "unmapped " + ", ".join(missing),
                                          extra and "not a brake tag " + ", ".join(extra)) if part))
    tag_ids = load_tag_ids() if tag_ids is None else tag_ids
    problems = brake_evidence_problems(evidence, tag_ids)
    require(not problems, "Brake stores lack byte-checked evidence: " + "; ".join(problems))
    problems = brake_dispatch_problems(load_brake_loader_lines() if brake_loader is None else brake_loader, tag_ids)
    require(not problems, "Brake loader dispatch disagrees with BRAKE_FIELD_STORES: " + "; ".join(problems))
    problems = brake_layout_problems(load_layout_header() if header is None else header)
    require(not problems, "Brake stores disagree with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    bodies = read_database(game_dir, DATABASES["bodies"], known_tags)["records"]
    require(len(bodies) == BODY_DEMO_COUNTS["records"], f"Body record count mismatch: {len(bodies)}")
    body_inherits = [record["type"] for record in bodies if "INHERIT_TYPE" in record["fields"]]
    require(len(body_inherits) == BODY_DEMO_COUNTS["inheritances"], f"Body inheritance count mismatch: "
            f"{len(body_inherits)}")
    aerofoils = sum(len(record["aerofoils"]) for record in bodies)
    require(aerofoils == BODY_DEMO_COUNTS["aerofoils"], f"Body AEROFOIL block count mismatch: {aerofoils}")
    unmapped = unmapped_body_tags(bodies)
    require(not unmapped, "Body tags neither mapped nor structural: "
            + ", ".join(f"{tag} (first in {name}, line {line})" for tag, (name, line) in unmapped.items()))
    used = body_tags_used(bodies)
    require(used == BODY_DEMO_TAGS, f"Body tag set mismatch: {sorted(used ^ BODY_DEMO_TAGS)}")
    covered = set(BODY_FIELD_STORES) | set(BODY_DISPATCH_ONLY)
    require(used - BODY_STRUCTURAL_TAGS <= covered, "Body tags with no mapped dispatch: "
            + ", ".join(sorted(used - BODY_STRUCTURAL_TAGS - covered)))
    body_fields = effective_body_fields(bodies)
    check_effective_body_fields(bodies, body_fields)
    warnings = body_inherit_warnings(body_fields)
    require(warnings == BODY_DEMO_WARNINGS, f"Body inheritance warnings mismatch: {warnings}")
    early = sorted((name, item["tag"]) for name, entry in body_fields.items() for item in entry["overwritten"])
    require(early == BODY_DEMO_OVERWRITTEN, f"Body fields declared before INHERIT_TYPE and overwritten: {early}")
    problems = body_evidence_problems(evidence, tag_ids)
    require(not problems, "Body stores lack byte-checked evidence: " + "; ".join(problems))
    problems = body_dispatch_problems(load_body_loader_lines() if body_loader is None else body_loader, tag_ids,
                                      helper_lines=body_helper)
    require(not problems, "Body loader dispatch disagrees with the body maps: " + "; ".join(problems))
    problems = body_layout_problems(load_layout_header() if header is None else header)
    require(not problems, "Body stores disagree with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    return {"engine_records": len(engines), "gearbox_records": len(gearboxes), "torque_arrays": len(torque),
            "engine_mapped_tags": len(ENGINE_FIELD_STORES), "gearbox_mapped_tags": len(GEARBOX_FIELD_STORES),
            "torque_rows": [min(len(f["rows"]) for f in torque), max(len(f["rows"]) for f in torque)],
            "engine_inheritances": len(inherits), "engine_effective_field_records": len(fields),
            "engine_applied_untagged_inherits": sorted(name for name, entry in fields.items()
                                                       if not entry["inherit_type"]["colon"]),
            "engine_effective_field_counts": engine_counts,
            "indigo_dependent_tags": sorted(consequences["INDIGO"]["fields"]), "gearbox_tags": sorted(GEARBOX_TAGS), "untagged_lines": untagged,
            "tyre_records": len(tyres), "tyre_inheritances": len(tyre_inherits), "tyre_tables": tables,
            "tyre_table_sources": sources, "tyre_effective_scalar_records": len(scalars),
            "tyre_effective_scalar_counts": counts,
            "sound_info_entries": len(entries), "sound_info_per_record": sounds,
            "car_records": len(cars), "car_mapped_references": len(CAR_REFERENCE_STORES),
            "car_reference_targets": targets,
            "brake_records": len(brakes), "brake_mapped_tags": len(BRAKE_FIELD_STORES), "brake_tags": sorted(BRAKE_TAGS),
            "brake_inheritances": len(brake_inherits),
            "body_records": len(bodies), "body_inheritances": len(body_inherits), "body_aerofoils": aerofoils,
            "body_mapped_tags": len(BODY_FIELD_STORES), "body_dispatch_only_tags": sorted(BODY_DISPATCH_ONLY),
            "body_inherit_warnings": warnings, "body_overwritten": early}


def write_databases(game_dir, output, known_tags, stems=tuple(DATABASES), bases=None):
    """Parse the text databases under game_dir named by stems (by default all six) into <output>/<stem>.json;
    return the record count per stem.

    cars.json adds `references`, each car's resolve_car_references() against the engine, gearbox, tyre and brake
    databases, with `bases`, by
    default the basis car_reference_bases() gives on the committed field-evidence.json and tag registry.
    brakes.json adds `effective_fields`, effective_brake_fields() of its records, and bodies.json
    effective_body_fields() of its.
    """
    require(Path(game_dir).is_dir(), f"Game directory does not exist: {game_dir}")
    require(set(stems) <= set(DATABASES), f"Unknown text databases: {sorted(set(stems) - set(DATABASES))}")
    Path(output).mkdir(parents=True, exist_ok=True)
    counts = {}
    parsed = {}
    for stem, relative in DATABASES.items():
        if stem not in stems:
            continue
        database = read_database(game_dir, relative, known_tags, stem in SOUND_INFO_DATABASES)
        parsed[stem] = database["records"]
        if stem == "cars":
            targets = {name: parsed.get(name) or read_database(game_dir, DATABASES[name], known_tags,
                                                               name in SOUND_INFO_DATABASES)["records"]
                       for name in CAR_REFERENCE_DATABASES}
            database["references"] = resolve_car_references(database["records"], targets, bases)
        if stem == "tyres":
            database["resolved_tables"] = resolve_tyre_tables(database["records"])
            database["table_provenance"] = tyre_table_provenance(database["records"])
            database["effective_scalars"] = effective_scalars(database["records"])
        if stem == "brakes":
            database["effective_fields"] = effective_brake_fields(database["records"])
        if stem == "bodies":
            database["effective_fields"] = effective_body_fields(database["records"])
        if stem == "engines":
            database["effective_fields"] = effective_engine_fields(database["records"])
            database["untagged_inherit_consequences"] = untagged_inherit_consequences(database["records"])
        (Path(output) / f"{stem}.json").write_text(json.dumps(database, indent=2, allow_nan=False) + "\n")
        counts[stem] = len(database["records"])
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("game_dir", type=Path, help="Extracted Program_Executable_Files directory")
    parser.add_argument("--output", type=Path, default=Path("artifacts/text-databases"),
                        help="Directory for engines.json, gearboxes.json, tyres.json, cars.json, brakes.json and "
                             "bodies.json")
    parser.add_argument("--tags", type=Path, default=REPO_ROOT / "analysis/tags.json", help="Tag registry JSON")
    args = parser.parse_args()
    for stem, count in write_databases(args.game_dir, args.output, load_known_tags(args.tags)).items():
        print(f"Parsed {count} {stem} from {DATABASES[stem]}")


if __name__ == "__main__":
    main()
