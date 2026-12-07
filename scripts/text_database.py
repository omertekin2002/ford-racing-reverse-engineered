"""Strictly parse the engine, gearbox, tyre, car, brake, body and setup text databases into JSON.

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
written without its colon. CAR_REFERENCE_STORES maps the seven tags the car loader at 0x00520a60 resolves to another
database's record (engine, gearbox, front and back tyre, brake, body, setup): its select path through the dispatch's
compares and jumps, the 0x40-byte name read, the lookup call (CAR_LOOKUPS) and the store of its result in the
0x1bc-byte car payload, plus, for CAR_BRAKE_TYPE, CAR_BODY_TYPE and CAR_SETUP_TYPE, the path taken when the lookup
returns 0. Each CAR_LOOKUPS entry carries its lookup's shape (LOOKUP_SHAPE, or BODY_LOOKUP_SHAPE for bodies) and the
payload offset of the name it compares. car_evidence_problems() checks that map, CAR_RECORD and the lookups against
field-evidence.json and derives from the bytes the one tag ID each path admits. resolve_car_references() resolves each
car's seven names the way the lookups compare them (A-Z lower-cased), refusing a dangling or ambiguous name, and
main() writes the result to cars.json as `references`, each labelled byte-checked or declared by name. No units or
meaning are claimed for a reference or the pointer stored. The research pages show CAR_PAGED_REFERENCES, the engine,
gearbox, tyre, brake and body references; CAR_SETUP_TYPE is in cars.json only. Nothing interprets CAR_PERFORMANCE or
the other car tags.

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

parse_setups() reads CARSETUP.DAT: :CAR_TYPE records, comma-separated values kept as written, each tag one the setup
loader at 0x00524130 dispatches with exactly as many values as its handler reads, and :GEARING_ARRAY's count followed
by exactly that many rows. SETUP_FIELD_STORES maps the 16 tags the loader stores directly to their selection (a
compare, or for three tags the two compares around their ID) and per offset the float reader call and the fstp.
SETUP_MAPPED_HANDLERS maps GEARING_ARRAY (its count's low byte at +0x14 and each row's number at +0x1c + 4 * (index
+ 1)), SUSPENSION_NATURAL_LENGTH (its two values and the float32 of 1 / each, from the x87 sequence that
run_setup_x87() replays from the instruction bytes) and MASS (its word's BODY_MASS_KINDS index at +0x114, its first
number at +0x128, the second to fourth, moved through stack slots, at +0x118/+0x11c/+0x120 and 0 at +0x124, which
run_setup_moves() replays from the instruction bytes) and AEROFOIL_ANGLES (its two values at +0x58/+0x5c, then for
the body the :CAR_TYPE branch matched, per kind, a read through get_body_aerofoil_value (0x005142d0), a compare and a
write through set_body_aerofoil_value (0x00514140), which run_setup_aerofoil() replays from the instruction bytes);
setup_handler_values() gives every declaration's writes as float32 or integer bits, and setup_aerofoil_angles() what
each AEROFOIL_ANGLES declaration and each INHERIT_TYPE copy's tail does with the body database. SETUP_DISPATCH_ONLY is
empty. SETUP_RECORD, SETUP_DISPATCH and SETUP_COPY hold the 0x130-byte record, the
default and closing branches and the INHERIT_TYPE path and copy at 0x00524700, which moves +0x14 and +0x18..+0x12f.
setup_evidence_problems(), setup_dispatch_problems(), setup_copy_problems() and setup_layout_problems() check them
against field-evidence.json, the committed load_setup_database.asm and copy_setup_record.asm, and Fr3SetupRecord.
effective_setup_fields() resolves the inheriting setups' stored fields as effective_brake_fields() does, and every
byte the four mapped handlers write per offset (setup_handler_state()). No units, physics, gear, angle or
front/rear meaning is claimed for any setup value, no GEARING_ARRAY row is read as a gear and no MASS value as a mass,
weight or position.
"""
import argparse
from collections import Counter
from copy import deepcopy
from decimal import Decimal, localcontext
from fractions import Fraction
import hashlib
import json
import math
from pathlib import Path
import re
import struct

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
             "brakes": "DATA/ASCII/CARS/BRAKDATA.DAT", "bodies": "DATA/ASCII/CARS/BODYDATA.DAT",
             "setups": "DATA/ASCII/CARS/CARSETUP.DAT"}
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
# The body tags the loader dispatches to a handler that builds a list element whose layout is not mapped yet: its
# compare, the jump that selects it, the first instruction of its handler, how many times the handler calls each
# reader (FLOAT_READER, ENUM_READER, NEXT_TAG_READER), and the record offsets it writes, each after loading the record
# from BODY_RECORD_SLOT. Only the dispatch, the reader counts and the record writes are byte-checked. None is left:
# AEROFOIL, the last one, is mapped in BODY_AEROFOIL_ELEMENT.
BODY_DISPATCH_ONLY = {}
# The body tags whose handlers fill a list element: MASS and COLLISION_SPHERE. Each has BODY_DISPATCH_ONLY's dispatch
# keys (compare, selecting jump, handler, reader counts, record writes) and its element:
#  * `element`: the register the handler keeps the element in, its size and its struct in the C header, and its pool.
#    The handler loads the pool count from `count` (`count_load`), multiplies it by the size (`scale`), adds the base it
#    loads from `base` (`base_load`, `add`), so the register holds base + count * size, and stores the count plus one
#    (`increment`, `count_store`). `fill` then zeroes the element's `size` bytes with FILL_MEMORY before any store.
#  * `enum`: for MASS, the entry count and word table it passes to ENUM_READER, and the reader (BODY_MASS_KINDS).
#  * `stores`: every element offset the handler writes, with its struct field. `index` is the position, in the line's
#    values as parse_bodies() keeps them, of the value the store writes: the `read` call reads it and `site` stores it,
#    from ST0 (fstp) or EAX, or after a spill to a stack slot (`spill`, fstp) and a reload into EAX (`reload`). The
#    handler reads the values in line order, so the n-th reader call reads the value at index n - 1. A `constant`
#    store writes `value`.
#  * `link`: how the element joins the record's list, whose head is at record + `record_offset`, through the element's
#    `next` field. MASS links it at the `head`: it loads the old head and stores it in the element's next field
#    (`old_head`, `next_store`), then stores the element at the head (`head_store`), so the list runs in reverse file
#    order. COLLISION_SPHERE appends it at the `tail`: when the head is 0 (`empty_jump`) it stores the element at the
#    head (`head_store`); otherwise it walks the next fields to the last element (`walk`) and stores it there
#    (`tail_store`). Either way it stores 0 in the element's next field afterwards (`clears`), so the list runs in file
#    order.
#  * `next_tag`: the jumps back to the tag loop.
# The value names (first, second, ...) are analyst labels for "the line's n-th number"; no units or meaning are claimed.
BODY_LIST_ELEMENTS = {
    "MASS": {
        "id": 0xa8, "compare": "0x0051fab9", "select": "0x0051fabe", "handler": "0x0051fac4",
        "reads": {"enum": 1, "float": 4}, "first_read": "0x0051faf8",
        "record_writes": {"0x20": {"field": "mass_list", "record": "0x0051fb4d", "site": "0x0051fb50"},
                          "0x44": {"field": "mass_sum", "record": "0x0051fb4d", "site": "0x0051fb59"}},
        "element": {"register": "ecx", "size": 0x1c, "struct": "Fr3BodyMassElement",
                    "pool": {"count": "0x005973b4", "base": "0x005973b8", "count_load": "0x0051fac4",
                             "scale": "0x0051faca", "base_load": "0x0051facd", "increment": "0x0051fad2",
                             "add": "0x0051fad5", "count_store": "0x0051fad7"},
                    "fill": {"element": "0x0051fadd", "value": "0x0051fadf", "size": "0x0051fae1",
                             "call": "0x0051fae6"}},
        "enum": {"count": "0x0051faeb", "table": "0x0051faf0", "reader": "0x0051faf5"},
        "stores": {
            "0x00": {"field": "kind_index", "index": 0, "reader": "enum", "read": "0x0051faf8", "site": "0x0051fafd"},
            "0x04": {"field": "second", "index": 2, "reader": "float", "read": "0x0051fb0d", "spill": "0x0051fb15",
                     "reload": "0x0051fb28", "site": "0x0051fb2b"},
            "0x08": {"field": "third", "index": 3, "reader": "float", "read": "0x0051fb18", "spill": "0x0051fb20",
                     "reload": "0x0051fb2e", "site": "0x0051fb34"},
            "0x0c": {"field": "fourth", "index": 4, "reader": "float", "read": "0x0051fb23", "spill": "0x0051fb31",
                     "reload": "0x0051fb37", "site": "0x0051fb3a"},
            "0x10": {"field": "cleared_10", "reader": "constant", "value": 0, "site": "0x0051fb40"},
            "0x14": {"field": "first", "index": 1, "reader": "float", "read": "0x0051fb02", "site": "0x0051fb0a"}},
        "link": {"at": "head", "record_offset": "0x20", "next": {"offset": "0x18", "field": "next_address"},
                 "record": "0x0051fb3d", "old_head": "0x0051fb47", "next_store": "0x0051fb4a",
                 "head_store": "0x0051fb50", "clears": []},
        "next_tag": ["0x0051fb5c"]},
    "COLLISION_SPHERE": {
        "id": 0x61, "compare": "0x0051fe25", "after_range": "0x0051fe54", "handler": "0x0051fe5a",
        "reads": {"float": 4},
        "record_writes": {"0x28": {"field": "collision_sphere_list", "record": "0x00520018", "site": "0x0052001b"}},
        "element": {"register": "esi", "size": 0x18, "struct": "Fr3BodyCollisionSphere",
                    "pool": {"count": "0x005973bc", "base": "0x005973c0", "count_load": "0x0051fe5a",
                             "scale": "0x0051fe60", "base_load": "0x0051fe63", "increment": "0x0051fe6a",
                             "add": "0x0051fe6d", "count_store": "0x0051fe6f"},
                    "fill": {"element": "0x0051fe75", "value": "0x0051fe68", "size": "0x0051fe77",
                             "call": "0x0051fe7c"}},
        "stores": {
            "0x00": {"field": "first", "index": 0, "reader": "float", "read": "0x0051fe84", "spill": "0x0051fe8c",
                     "reload": "0x0051fe9f", "site": "0x0051fea2"},
            "0x04": {"field": "second", "index": 1, "reader": "float", "read": "0x0051fe8f", "spill": "0x0051fe97",
                     "reload": "0x0051fea4", "site": "0x0051feaa"},
            "0x08": {"field": "third", "index": 2, "reader": "float", "read": "0x0051fe9a", "spill": "0x0051fea7",
                     "reload": "0x0051fead", "site": "0x0051feb0"},
            "0x0c": {"field": "cleared_0c", "reader": "constant", "value": 0, "site": "0x0051feb6"},
            "0x10": {"field": "fourth", "index": 3, "reader": "float", "read": "0x0051febd", "site": "0x0051fec5"}},
        "link": {"at": "tail", "record_offset": "0x28", "next": {"offset": "0x14", "field": "next_address"},
                 "record": "0x0051fec2", "head_load": "0x0051fec8", "empty_test": "0x0051fecb",
                 "empty_jump": "0x0051fecd",
                 "walk": {"next_load": "0x0051fed3", "test": "0x0051fed6", "last_jump": "0x0051fed8",
                          "advance": "0x0051fede", "repeat": "0x0051fee0"},
                 "tail_store": "0x00520009", "head_record": "0x00520018", "head_store": "0x0052001b",
                 "clears": ["0x0052000c", "0x0052001e"]},
        "next_tag": ["0x00520013", "0x00520025"]},
}
# The word table MASS passes to the enum reader (0x00593138, 8 entries), as read from fr3.exe: each entry's string and
# the address the table holds for it. The enum reader returns the index of the first entry equal to the word,
# ignoring the case of A-Z (ENUM_READER_PATH), and MASS stores that index at element + 0x00. For a word no entry
# matches it pushes the word with `unlisted`'s message, calls 0x0040a640 and then returns the index it stopped at,
# which equals the entry count (8); what 0x0040a640 does, and so whether MASS then stores 8, is not established.
BODY_MASS_KINDS = {
    "table": "0x00593138",
    "words": [("INVALID", "0x00551928"), ("BALLAST", "0x005519d0"), ("BODYWORK", "0x005519d8"),
              ("DRIVER", "0x005519e4"), ("ENGINE", "0x005519ec"), ("FUEL", "0x005519f4"),
              ("TRANSMISSION", "0x005519fc"), ("WHEEL", "0x00551a0c")],
    "unlisted": {"message": {"site": "0x0042da39", "va": "0x0054b920", "text": "FILE_ASC: Unrecognised Tag %s"},
                 "push_word": "0x0042da38", "call": "0x0042da3e", "returns": "0x0042da46"},
}
# MASS's running total at record + 0x44: the record-creating branch stores 0 there (BODY_RECORD's `initial`), and each
# MASS line loads the element's `term` (its first number, at + 0x14), adds record + 0x44 to it and stores the float32
# sum back. INHERIT_TYPE's copy never writes + 0x44, so the total is the record's own MASS lines' first numbers,
# accumulated in file order. The field name is an analyst label; no unit or meaning is claimed.
BODY_MASS_SUM = {"tag": "MASS", "offset": "0x44", "term": "0x14", "record": "0x0051fb4d", "load": "0x0051fb53",
                 "add": "0x0051fb56", "store": "0x0051fb59"}
# The enum reader at 0x0042e820 (read_enum_value.asm) and the ASCII enum reader it calls (read_ascii_enum.asm), by
# address relative to each routine. The enum reader saves ECX, keeps the reader in ECX, reads its type dword, and for
# type 0 (the body loader's reader, opened with EBX = 0 at `reader_type`) passes it in EAX to the ASCII enum reader
# with EDX (the table) and EBX (the entry count) untouched, and returns that routine's result. The ASCII enum reader
# keeps the table and count, skips separators, zeroes a 0x100-byte word buffer and reads characters into it until the
# delimiter test at 0x0042d040 says one ends the word. It then compares the word with each table entry in turn, from
# index 0, through 0x005360c0, which jumps to the string compare at 0x00534980 (case-insensitive for A-Z), and
# returns the index of the first entry that compares equal. An empty word, or one no entry matches, leaves the index
# at the entry count; for both it pushes the word with BODY_MASS_KINDS's `unlisted` message and returns the count.
ENUM_READER_PATH = {
    "reader_type": {"type": "0x0051f967", "call": "0x0051f974", "target": "0x004f8fb0"},
    "span": (ENUM_READER, 0x0042E87A),
    "shape": {0x00: "51", 0x02: "89c1", 0x04: "8b00", 0x08: "83f801", 0x0b: "7312", 0x0d: "85c0", 0x0f: "7515",
              0x11: "89c8", 0x13: "CALL", 0x18: "89c6", 0x1a: "89f0", 0x1d: "59", 0x4a: "59", 0x58: "59"},
    "ascii": 0x0042D950,
    "ascii_span": (0x0042D950, 0x0042DA50),
    "ascii_shape": {0x03: "51", 0x0e: "8955ec", 0x11: "895df0", 0x14: "e857f6ffff", 0x19: "bb00010000",
                    0x1e: "8d85e8feffff", 0x24: "31d2", 0x26: "e8156d1000", 0x2b: "31f6", 0x38: "31c9",
                    0x3a: "e82140fdff", 0x3f: "31c0", 0x41: "8a45e8", 0x44: "e8a7f6ffff", 0x49: "85c0", 0x4b: "7432",
                    0x4d: "85c9", 0x4f: "0f8e6a000000", 0x55: "8b55ec", 0x58: "8d0cb500000000", 0x5f: "8b5df0",
                    0x62: "01d1", 0x64: "39de", 0x66: "7d5a", 0x68: "8d85e8feffff", 0x6e: "8b11", 0x70: "e8fb861000",
                    0x75: "85c0", 0x77: "7449", 0x79: "46", 0x7a: "83c104", 0x7d: "ebe5", 0x7f: "41", 0x80: "8a45e8",
                    0x83: "888429e7feffff", 0x8a: "81f900010000", 0x90: "770d", 0x9d: "eb9b", 0xbf: "8b75f0",
                    0xc2: "3b75f0", 0xc5: "7d0a", 0xc7: "89f0", 0xce: "59", 0xe2: "8d85e8feffff", 0xe8: "50",
                    0xe9: "6820b95400", 0xee: "e8fdcbfdff", 0xf6: "89f0", 0xfd: "59"},
    "compare_jump": {"site": "0x005360c0", "span": (0x005360C0, 0x005360C5), "target": 0x00534980},
}
# How the MASS and COLLISION_SPHERE handlers keep their element across the calls they make between filling it and
# their last store into it. MASS keeps it in ECX: the fill routine, the enum reader and the float reader each save ECX
# and restore it before every return (`saves`: the push and the pops). COLLISION_SPHERE keeps it in ESI: the fill
# routine and its body (fill_memory.asm, fill_memory_body.asm) and the float reader (read_float_value.asm) write no
# ESI in their exports, and for reader type 0 the float reader calls only the ASCII float reader (`type_0`), which
# saves ESI and restores it before its only return. ELEMENT_KEEPER_EXPORTS names each export.
ELEMENT_KEEPERS = {
    "ecx": {"saves": {"fill routine": {"push": "0x00534690", "pops": ["0x005346a6"]},
                      "enum reader": {"push": "0x0042e820", "pops": ["0x0042e83d", "0x0042e86a", "0x0042e878"]},
                      "float reader": {"push": "0x0042e684", "pops": ["0x0042e6ac", "0x0042e6df", "0x0042e6f4"]}}},
    "esi": {"saves": {"ASCII float reader": {"push": "0x0042d436", "pops": ["0x0042d59b"]}},
            "never_written": ["fill routine", "fill routine body", "float reader"],
            "type_0": {"routine": "float reader", "type": "0x0042e68d", "compare": "0x0042e692", "above": "0x0042e695",
                       "test": "0x0042e697", "nonzero": "0x0042e699", "call": "0x0042e69d",
                       "target": "ASCII float reader", "round": "0x0042e6a2", "returns": "0x0042e6a5"}},
}
ELEMENT_KEEPER_EXPORTS = {"fill routine": ("fill_memory.asm", (0x00534690, 0x005346A8)),
                          "fill routine body": ("fill_memory_body.asm", (0x00537240, 0x005372E3)),
                          "enum reader": ("read_enum_value.asm", (ENUM_READER, 0x0042E87A)),
                          "float reader": ("read_float_value.asm", (FLOAT_READER, 0x0042E6F8)),
                          "ASCII float reader": ("read_ascii_float.asm", (0x0042D430, 0x0042D5B8))}


def _aerofoil_position(number, base, next_tag, values, cleared):
    """One :POSITION line of BODY_AEROFOIL_ELEMENT: its next-tag read and its three values, each (offset, read, spill,
    reload, store), and the constant 0 stored after them."""
    stores = {offset: {"field": f"position{number}_{ORDINALS[index]}", "position": number - 1, "index": index,
                       "reader": "float", "read": read, "spill": spill, "reload": reload, "site": site, "base": base}
              for index, (offset, read, spill, reload, site) in enumerate(values)}
    offset, site = cleared
    stores[offset] = {"field": f"position{number}_cleared", "position": number - 1, "reader": "constant", "value": 0,
                      "site": site, "base": base}
    return {"next_tag": next_tag, "stores": stores}


ORDINALS = ("first", "second", "third", "fourth")
# AEROFOIL's handler (0x0051fb67, load_body_database.asm) and the 0x7c-byte element it builds for each block. It keeps
# BODY_DISPATCH_ONLY's dispatch keys (compare, selecting jump, handler, reader counts, record writes) and:
#  * `element`: the allocation, which takes no pool: the handler passes EAX = 8 to 0x004f8f80 (`service`, `lookup`),
#    which only loads the dword at 0x008e3830 + 4 * EAX, and calls the allocator at 0x0040b6e0 with that in EAX, the
#    size 0x7c in EDX and EBX = 0 (`size`, `third`, `call`). The allocator (allocate_memory.asm) returns the block in
#    EAX. The handler keeps it in ESI and ECX (`kept`) and zeroes its 0x7c bytes with FILL_MEMORY (EAX = the block,
#    EDX = 0, EBX = 0x7c) before any store.
#  * `next_tags`: the five next-tag reads (EDX = 2, the reader in EAX), whose IDs it never compares: the block's
#    :TYPE and four :POSITION lines.
#  * `enum`: the :TYPE word's read. EBX = 0xe is loaded before the first next-tag read, which saves and restores EBX
#    (next_tag.asm), so the enum reader gets 14 entries of the table at 0x00593158 (BODY_AEROFOIL_KINDS) in EDX.
#  * `stores`: every element offset the handler stores a read value or constant at, with its struct field and the
#    register it writes through (`base`). ESI holds the element until 0x0051fbf8 and ECX throughout. Each :POSITION
#    number is read with FLOAT_READER, spilled from ST0 to a stack slot, reloaded into EAX and stored; `position` and
#    `index` say which line and which number. After each line's numbers it stores 0 (`cleared`).
#  * `copies`: two runs of four `movsd` (no rep) that copy the first and second :POSITION's four dwords (with the 0)
#    from `source` to the element offset they are keyed by: `edi` and `esi` are the lea that set the destination and
#    the source from the element register, and `movsd` the four instructions. The direction flag is not set anywhere
#    in the handler, so each movsd moves the next dword up.
#  * `derived`: the offsets written with computed values, by site: + 0x04 twice in the handler (fstp from ST0), and
#    + 0x08 to + 0x14 inside the helper at 0x0042b950 (cross_product3.asm), which the handler calls with EAX = element
#    + 8 (`helper_call`). BODY_AEROFOIL_ARITHMETIC maps every instruction that computes them from the four :POSITION
#    lines, and body_aerofoil_derived() gives their values; BODY_AEROFOIL_HELPERS gives every helper the handler calls
#    and what each writes.
#  * `link`: the element joins the record's + 0x24 list at the head: the record's old head goes in the element's next
#    field at + 0x78, then the element goes at + 0x24, so the loader's list holds the blocks in reverse file order.
# The field names are analyst labels for "the line's n-th number"; no units or meaning are claimed.
BODY_AEROFOIL_ELEMENT = {
    "tag": "AEROFOIL", "id": 0x3, "compare": "0x0051f9a4", "after_range": "0x0051fb61", "handler": "0x0051fb67",
    "reads": {"next_tag": 5, "enum": 1, "float": 12}, "first_read": "0x0051fb9a", "second_read": "0x0051fba7",
    "record_writes": {"0x24": {"field": "aerofoil_list", "record": "0x0051fe1a", "site": "0x0051fe1d"}},
    "element": {"size": 0x7c, "struct": "Fr3BodyAerofoil",
                "allocation": {"service": "0x0051fb67", "size": "0x0051fb6c", "third": "0x0051fb71",
                               "lookup": "0x0051fb73", "call": "0x0051fb78"},
                "kept": {"esi": "0x0051fb82", "ecx": "0x0051fb86"},
                "fill": {"size": "0x0051fb7d", "value": "0x0051fb84", "call": "0x0051fb88"}},
    "next_tags": [{"mode": "0x0051fb8d", "reader": "0x0051fb92", "call": "0x0051fb9a"},
                  {"mode": "0x0051fbac", "reader": "0x0051fbb3", "call": "0x0051fbb6"},
                  {"mode": "0x0051fbfb", "reader": "0x0051fc00", "call": "0x0051fc07"},
                  {"mode": "0x0051fc4c", "reader": "0x0051fc51", "call": "0x0051fc58"},
                  {"mode": "0x0051fc8d", "reader": "0x0051fc95", "call": "0x0051fc9f"}],
    "enum": {"count": "0x0051fb95", "table": "0x0051fb9f", "reader": "0x0051fba4", "call": "0x0051fba7"},
    "positions": [
        _aerofoil_position(1, "esi", 1, [("0x38", "0x0051fbbe", "0x0051fbc6", "0x0051fbd9", "0x0051fbe3"),
                                         ("0x3c", "0x0051fbc9", "0x0051fbd1", "0x0051fbe6", "0x0051fbec"),
                                         ("0x40", "0x0051fbd4", "0x0051fbe9", "0x0051fbef", "0x0051fbf2")],
                           ("0x44", "0x0051fbdc")),
        _aerofoil_position(2, "ecx", 2, [("0x48", "0x0051fc0f", "0x0051fc17", "0x0051fc2a", "0x0051fc34"),
                                         ("0x4c", "0x0051fc1a", "0x0051fc22", "0x0051fc37", "0x0051fc3d"),
                                         ("0x50", "0x0051fc25", "0x0051fc3a", "0x0051fc40", "0x0051fc43")],
                           ("0x54", "0x0051fc2d")),
        _aerofoil_position(3, "ecx", 3, [("0x58", "0x0051fc60", "0x0051fc68", "0x0051fc7b", "0x0051fc7e"),
                                         ("0x5c", "0x0051fc6b", "0x0051fc73", "0x0051fc81", "0x0051fc87"),
                                         ("0x60", "0x0051fc76", "0x0051fc84", "0x0051fc8a", "0x0051fc92")],
                           ("0x64", "0x0051fc98")),
        _aerofoil_position(4, "ecx", 4, [("0x68", "0x0051fca7", "0x0051fcaf", "0x0051fcc5", "0x0051fccf"),
                                         ("0x6c", "0x0051fcb2", "0x0051fcba", "0x0051fcd2", "0x0051fcd8"),
                                         ("0x70", "0x0051fcbd", "0x0051fcc2", "0x0051fcdb", "0x0051fce1")],
                           ("0x74", "0x0051fcc8")),
    ],
    "type_store": {"offset": "0x00", "field": "kind_index", "site": "0x0051fbb1", "base": "esi"},
    "copies": {
        "0x18": {"source": "0x38", "base": "esi", "edi": "0x0051fbf5", "esi": "0x0051fbf8",
                 "movsd": ["0x0051fc03", "0x0051fc04", "0x0051fc05", "0x0051fc06"],
                 "fields": ["position1_copy_first", "position1_copy_second", "position1_copy_third",
                            "position1_copy_cleared"]},
        "0x28": {"source": "0x48", "base": "ecx", "edi": "0x0051fc46", "esi": "0x0051fc49",
                 "movsd": ["0x0051fc54", "0x0051fc55", "0x0051fc56", "0x0051fc57"],
                 "fields": ["position2_copy_first", "position2_copy_second", "position2_copy_third",
                            "position2_copy_cleared"]}},
    "derived": {
        "0x04": {"field": "derived_04", "where": "body loader", "base": "ecx", "sites": ["0x0051fe08", "0x0051fe11"]},
        "0x08": {"field": "derived_08", "where": "cross product", "base": "eax", "sites": ["0x0042b95e"]},
        "0x0c": {"field": "derived_0c", "where": "cross product", "base": "eax", "sites": ["0x0042b96c"]},
        "0x10": {"field": "derived_10", "where": "cross product", "base": "eax", "sites": ["0x0042b982"]},
        "0x14": {"field": "derived_14", "where": "cross product", "base": "eax", "sites": ["0x0042b97b"],
                 "value": 0}},
    "helper_call": {"element": "0x0051fd42", "call": "0x0051fd45", "disp": 0x08},
    "link": {"at": "head", "record_offset": "0x24", "next": {"offset": "0x78", "field": "next_address"},
             "record": "0x0051fe0e", "old_head": "0x0051fe14", "next_store": "0x0051fe17", "head_store": "0x0051fe1d"},
    "next_tag": ["0x0051fe20"],
}
# The routines the AEROFOIL handler calls besides the readers and the fill, by analyst label: the export (span) each
# lies in, each call site, and what each writes in memory. `allocator lookup` (0x004f8f80, the first instruction of
# open_database_file.asm) only loads EAX. The allocator saves ECX, ESI and EDI, fills the block it gets from 0x00401190
# with 0xdd (`fill`: EDX = 0xdd, EBX = the size it got in EDX, kept in ESI) and returns it in EAX; its other writes are
# to its own stack and to absolute counters, none through the block. `normalize` (normalize_vector3.asm) saves ECX,
# sets ECX = EAX and writes [ECX], [ECX + 4] and [ECX + 8] only; the handler calls it with EAX and EDX at a stack
# vector. `length` (vector3_length.asm) writes no memory but its frame and returns in ST0. `cross product`
# (cross_product3.asm) writes [EAX] to [EAX + 0xc] only (`writes`, by offset) and changes no register but through
# the x87 stack. None of them writes ECX, where the handler keeps the element. What the last three compute, instruction
# by instruction, is in BODY_AEROFOIL_ARITHMETIC.
BODY_AEROFOIL_HELPERS = {
    "allocator lookup": {"file": "open_database_file.asm", "span": (0x004F8F80, 0x004F8F88),
                         "calls": ["0x0051fb73"], "shape": {0x00: "8b048530388e00", 0x07: "c3"}},
    "allocator": {"file": "allocate_memory.asm", "span": (0x0040B6E0, 0x0040B794), "calls": ["0x0051fb78"],
                  "saves": {"push_ecx": "0x0040b6e3", "push_esi": "0x0040b6e4", "push_edi": "0x0040b6e5",
                            "pops": {"edi": ["0x0040b77f", "0x0040b78f"], "esi": ["0x0040b780", "0x0040b790"],
                                     "ecx": ["0x0040b781", "0x0040b791"]}},
                  "size_in_esi": "0x0040b6e9", "block": {"call": "0x0040b6f4", "kept": "0x0040b6f9"},
                  "fill": {"value": "0x0040b747", "size": "0x0040b74d", "block": "0x0040b754", "call": "0x0040b756"},
                  "returns": ["0x0040b77a", "0x0040b78a"]},
    "normalize": {"file": "normalize_vector3.asm", "span": (0x0042B690, 0x0042B6CF),
                  "calls": ["0x0051fd08", "0x0051fd3a"],
                  "arguments": {"0x0051fd08": {"eax": "0x0051fd02", "edx": "0x0051fcf6"},
                                "0x0051fd3a": {"eax": "0x0051fd34", "edx": "0x0051fd28"}},
                  "saves": {"push_ecx": "0x0042b690", "pops": {"ecx": ["0x0042b6cd"]}},
                  "destination": "0x0042b697", "writes": {"0x00": "0x0042b6ba", "0x04": "0x0042b6c1",
                                                          "0x08": "0x0042b6c7"}},
    "length": {"file": "vector3_length.asm", "span": (0x0042B830, 0x0042B853), "calls": ["0x0051fd76", "0x0051fdaa"],
               "writes": {}, "returns": "0x0042b852"},
    "cross product": {"file": "cross_product3.asm", "span": (0x0042B950, 0x0042B986), "calls": ["0x0051fd45"],
                      "writes": {"0x00": "0x0042b95e", "0x04": "0x0042b96c", "0x08": "0x0042b982",
                                 "0x0c": "0x0042b97b"}, "returns": "0x0042b985"},
}
# How the AEROFOIL handler's registers survive its calls, beyond ELEMENT_KEEPERS (the fill, enum and float readers
# keep ECX; the fill, its body and the float reader keep ESI): the next-tag dispatcher saves EBX (so the enum reader
# still gets the 0xe the handler loads before it), ECX and ESI, and the enum reader saves ESI, each with a push and a
# pop before every return. The allocator's saves are in BODY_AEROFOIL_HELPERS.
BODY_AEROFOIL_KEEPERS = {
    "next-tag dispatcher": {"file": "next_tag.asm", "span": (NEXT_TAG_READER, 0x0042E5A0),
                            "saves": {"ebx": {"push": "0x0042e530", "pops": ["0x0042e552", "0x0042e580", "0x0042e58f"]},
                                      "ecx": {"push": "0x0042e531", "pops": ["0x0042e551", "0x0042e57f", "0x0042e58e"]},
                                      "esi": {"push": "0x0042e532", "pops": ["0x0042e550", "0x0042e57e", "0x0042e58d"]}}},
    "enum reader": {"file": "read_enum_value.asm", "span": (ENUM_READER, 0x0042E87A),
                    "saves": {"esi": {"push": "0x0042e821", "pops": ["0x0042e83c", "0x0042e869", "0x0042e877"]}}},
}
# The float32 the handler multiplies by twice while computing + 0x04 (`fld` at 0x0051fdc1, `fmul` at 0x0051fe00),
# as read from fr3.exe. No meaning is claimed for it.
BODY_AEROFOIL_FLOAT_CONSTANT = {"va": "0x00581714", "bytes": "0000003f", "value": 0.5,
                                "sites": {"0x0051fdc1": "d90514175800", "0x0051fe00": "d80d14175800"}}


def _arithmetic_steps(table):
    """Parse a BODY_AEROFOIL_ARITHMETIC step table: one `<va> <mnemonic> [<operand>[, <operand>]]` per line."""
    steps = []
    for row in table.strip().splitlines():
        va, mnemonic, *rest = row.split(None, 2)
        steps.append((va, mnemonic, tuple(part.strip() for part in rest[0].split(",")) if rest else ()))
    return steps


# Every instruction of the AEROFOIL handler from 0x0051fcd5 to 0x0051fe11 (load_body_database.asm) and of the three
# helpers it calls there, by analyst label. The handler range computes the five derived dwords from the element's
# four :POSITION lines (`pN` below is the N-th line's dwords at + 0x38, + 0x48, + 0x58 and + 0x68, the fourth of each
# the stored 0):
#  * u = p2 - p1 and v = p4 - p1, four components each (fld, fsub, fstp: each rounded to float32 by its fstp), at the
#    stack vectors `vector1` (EBP - 0x6c) and `vector2` (EBP - 0x7c). `normalize` (normalize_vector3.asm) normalizes
#    the first three components of each in place: it multiplies each by 1 / sqrt(x*x + y*y + z*z) (fsqrt, fld1,
#    fdivrp) and stores it as float32. `cross product` (cross_product3.asm), with EAX = element + 0x08, EDX = the
#    normalized u and EBX = the normalized v, stores u.y*v.z - v.y*u.z, u.z*v.x - v.z*u.x and u.x*v.y - v.x*u.y at
#    + 0x08, + 0x0c and + 0x10 and 0 at + 0x14.
#  * `vector2` is formed again as p4 - p1 and its first component overwritten by 0 (ESI = 0); `length`
#    (vector3_length.asm) returns sqrt(x*x + y*y + z*z) in ST0, kept as the float32 `length1`. The same for p3 - p2
#    gives `length2`. `spread_first` = (|p2.x - p1.x| + |p3.x - p4.x|) * 0.5 and `spread_second` = 0.5 * (|p2.y -
#    p1.y| + |p3.y - p4.y|), each stored as float32 (0.5 is BODY_AEROFOIL_FLOAT_CONSTANT, `half`).
#  * S = sqrt(spread_first^2 + spread_second^2) is stored at + 0x04, then (length1 + length2) * 0.5 is multiplied by
#    that stored float32 and the product stored at + 0x04 again.
# `steps` maps each handler instruction outside BODY_AEROFOIL_ELEMENT's :POSITION stores and link, with its operands
# by name: an element field (BODY_AEROFOIL_ELEMENT's store and derived fields, through ECX), a stack slot (`slots`,
# through EBP), `half`, a register, an x87 register or a helper (`call`). Each helper's `steps` name memory through
# its `pointers` (`in + 4` is [EDX + 4] in normalize). body_aerofoil_arithmetic_program() renders them as capstone
# writes them, and body_aerofoil_arithmetic_problems() requires the committed exports to be exactly that program and
# runs them (run_body_aerofoil_arithmetic()) on names to check what each derived dword is. The names cross product,
# normalize and length describe the arithmetic only; no unit, physics or aerodynamic meaning is claimed.
BODY_AEROFOIL_ARITHMETIC = {
    "span": (0x0051FCD5, 0x0051FE14),
    "slots": {"vector1_first": -0x6c, "vector1_second": -0x68, "vector1_third": -0x64, "vector1_fourth": -0x60,
              "vector2_first": -0x7c, "vector2_second": -0x78, "vector2_third": -0x74, "vector2_fourth": -0x70,
              "length1": -0x40, "length2": -0x50, "spread_first": -0x38, "spread_second": -0x30},
    "steps": _arithmetic_steps("""
        0x0051fcd5 fld position2_first
        0x0051fcde fsub position1_first
        0x0051fce4 fstp vector1_first
        0x0051fce7 fld position2_second
        0x0051fcea fsub position1_second
        0x0051fced fstp vector1_second
        0x0051fcf0 fld position2_third
        0x0051fcf3 fsub position1_third
        0x0051fcf6 lea edx, vector1_first
        0x0051fcf9 fstp vector1_third
        0x0051fcfc fld position2_cleared
        0x0051fcff fsub position1_cleared
        0x0051fd02 lea eax, vector1_first
        0x0051fd05 fstp vector1_fourth
        0x0051fd08 call normalize
        0x0051fd0d fld position4_first
        0x0051fd10 fsub position1_first
        0x0051fd13 fstp vector2_first
        0x0051fd16 fld position4_second
        0x0051fd19 fsub position1_second
        0x0051fd1c lea ebx, vector2_first
        0x0051fd1f fstp vector2_second
        0x0051fd22 fld position4_third
        0x0051fd25 fsub position1_third
        0x0051fd28 lea edx, vector2_first
        0x0051fd2b fstp vector2_third
        0x0051fd2e fld position4_cleared
        0x0051fd31 fsub position1_cleared
        0x0051fd34 lea eax, vector2_first
        0x0051fd37 fstp vector2_fourth
        0x0051fd3a call normalize
        0x0051fd3f lea edx, vector1_first
        0x0051fd42 lea eax, derived_08
        0x0051fd45 call cross product
        0x0051fd4a fld position4_first
        0x0051fd4d fsub position1_first
        0x0051fd50 fstp vector2_first
        0x0051fd53 fld position4_second
        0x0051fd56 fsub position1_second
        0x0051fd59 fstp vector2_second
        0x0051fd5c fld position4_third
        0x0051fd5f fsub position1_third
        0x0051fd62 xor esi, esi
        0x0051fd64 fstp vector2_third
        0x0051fd67 fld position4_cleared
        0x0051fd6a fsub position1_cleared
        0x0051fd6d lea eax, vector2_first
        0x0051fd70 fstp vector2_fourth
        0x0051fd73 mov vector2_first, esi
        0x0051fd76 call length
        0x0051fd7b fld position3_first
        0x0051fd7e fsub position2_first
        0x0051fd81 fstp vector2_first
        0x0051fd84 fld position3_second
        0x0051fd87 fsub position2_second
        0x0051fd8a fstp vector2_second
        0x0051fd8d fld position3_third
        0x0051fd90 fsub position2_third
        0x0051fd93 fxch st(1)
        0x0051fd95 fstp length1
        0x0051fd98 fstp vector2_third
        0x0051fd9b fld position3_cleared
        0x0051fd9e fsub position2_cleared
        0x0051fda1 lea eax, vector2_first
        0x0051fda4 fstp vector2_fourth
        0x0051fda7 mov vector2_first, esi
        0x0051fdaa call length
        0x0051fdaf fld position2_first
        0x0051fdb2 fsub position1_first
        0x0051fdb5 fabs
        0x0051fdb7 fld position3_first
        0x0051fdba fsub position4_first
        0x0051fdbd fabs
        0x0051fdbf faddp st(1)
        0x0051fdc1 fld half
        0x0051fdc7 fxch st(1)
        0x0051fdc9 fmul st(1)
        0x0051fdcb fld position2_second
        0x0051fdce fsub position1_second
        0x0051fdd1 fxch st(1)
        0x0051fdd3 fstp spread_first
        0x0051fdd6 fabs
        0x0051fdd8 fld position3_second
        0x0051fddb fsub position4_second
        0x0051fdde fabs
        0x0051fde0 faddp st(1)
        0x0051fde2 fmulp st(1)
        0x0051fde4 fxch st(1)
        0x0051fde6 fstp length2
        0x0051fde9 fstp spread_second
        0x0051fdec fld spread_first
        0x0051fdef fmul st(0), st(0)
        0x0051fdf1 fld spread_second
        0x0051fdf4 fmul st(0), st(0)
        0x0051fdf6 faddp st(1)
        0x0051fdf8 fsqrt
        0x0051fdfa fld length1
        0x0051fdfd fadd length2
        0x0051fe00 fmul half
        0x0051fe06 fxch st(1)
        0x0051fe08 fstp derived_04
        0x0051fe0b fmul derived_04
        0x0051fe11 fstp derived_04
    """),
    "helpers": {
        "normalize": {"pointers": {"in": "edx", "out": "ecx"}, "steps": _arithmetic_steps("""
            0x0042b690 push ecx
            0x0042b691 push ebp
            0x0042b692 mov ebp, esp
            0x0042b694 sub esp, 0x10
            0x0042b697 mov ecx, eax
            0x0042b699 fld in + 0
            0x0042b69b fmul st(0)
            0x0042b69d fld in + 4
            0x0042b6a0 fmul st(0)
            0x0042b6a2 fld in + 8
            0x0042b6a5 fxch st(2)
            0x0042b6a7 faddp st(1)
            0x0042b6a9 fxch st(1)
            0x0042b6ab fmul in + 8
            0x0042b6ae faddp st(1)
            0x0042b6b0 fsqrt
            0x0042b6b2 fld in + 0
            0x0042b6b4 fld1
            0x0042b6b6 fdivrp st(2)
            0x0042b6b8 fmul st(1)
            0x0042b6ba fstp out + 0
            0x0042b6bc fld in + 4
            0x0042b6bf fmul st(1)
            0x0042b6c1 fstp out + 4
            0x0042b6c4 fmul in + 8
            0x0042b6c7 fstp out + 8
            0x0042b6ca mov esp, ebp
            0x0042b6cc pop ebp
            0x0042b6cd pop ecx
            0x0042b6ce ret
        """)},
        "length": {"pointers": {"in": "eax"}, "steps": _arithmetic_steps("""
            0x0042b830 push ebp
            0x0042b831 mov ebp, esp
            0x0042b833 sub esp, 0xc
            0x0042b836 fld in + 0
            0x0042b838 fmul st(0)
            0x0042b83a fld in + 4
            0x0042b83d fmul st(0)
            0x0042b83f fld in + 8
            0x0042b842 fxch st(2)
            0x0042b844 faddp st(1)
            0x0042b846 fxch st(1)
            0x0042b848 fmul in + 8
            0x0042b84b faddp st(1)
            0x0042b84d fsqrt
            0x0042b84f mov esp, ebp
            0x0042b851 pop ebp
            0x0042b852 ret
        """)},
        "cross product": {"pointers": {"u": "edx", "v": "ebx", "out": "eax"}, "steps": _arithmetic_steps("""
            0x0042b950 fld u + 4
            0x0042b953 fmul v + 8
            0x0042b956 fld v + 4
            0x0042b959 fmul u + 8
            0x0042b95c fsubp st(1)
            0x0042b95e fstp out + 0
            0x0042b960 fld u + 8
            0x0042b963 fmul v + 0
            0x0042b965 fld v + 8
            0x0042b968 fmul u + 0
            0x0042b96a fsubp st(1)
            0x0042b96c fstp out + 4
            0x0042b96f fld u + 0
            0x0042b971 fmul v + 4
            0x0042b974 fld v + 0
            0x0042b976 fmul u + 4
            0x0042b979 fsubp st(1)
            0x0042b97b mov out + 12, 0
            0x0042b982 fstp out + 8
            0x0042b985 ret
        """)},
    },
}
# The word table AEROFOIL's :TYPE passes to the enum reader (0x00593158, 14 entries, the count in EBX), as read from
# fr3.exe: each entry's string and the address the table holds for it. Entry 0 shares BODY_MASS_KINDS's "INVALID".
# The enum reader returns the index of the first entry equal to the word, ignoring the case of A-Z, and the handler
# stores it at element + 0x00. For a word no entry matches the ASCII enum reader pushes it with BODY_MASS_KINDS's
# `unlisted` message, calls 0x0040a640 and then returns the entry count, 14; whether 0x0040a640 returns, and so
# whether 14 is stored, is not established. The words are names in the executable; no meaning is claimed for them.
BODY_AEROFOIL_KINDS = {
    "table": "0x00593158", "count": 0xe,
    "words": [("INVALID", "0x00551928"), ("FRONT_SPOILER", "0x00551a14"), ("FRONT_GRILL", "0x00551a24"),
              ("BONNET", "0x00551a30"), ("FRONT_SCREEN", "0x00551a38"), ("ROOF", "0x00551a48"),
              ("REAR_SCREEN", "0x00551a50"), ("BOOT_SPOILER", "0x00551a5c"), ("REAR_SPOILER", "0x00551a6c"),
              ("BACK", "0x00551a7c"), ("FLOOR_PAN", "0x00551a84"), ("GROUND_EFFECT_SPOILER", "0x00551a90"),
              ("LEFT_SIDE", "0x00551aa8"), ("RIGHT_SIDE", "0x00551ab4")],
}
# INHERIT_TYPE's copy of the parent's + 0x24 list (copy_body_record.asm), extending BODY_COPY["list"]. Only when the
# record's + 0x24 is 0 (`test`, `skip`) and the parent's is not (`parent`, `parent_list` into ESI, `parent_empty`), it
# walks the parent's list from its head. For each element it allocates a 0x7c-byte element as the handler does
# (`allocation`; EBX = EDI, which is 0 from `zero` and which the allocator and the fill keep) and fills it with EDX =
# EDI = 0 (`fill`), keeps it in ECX, and copies (`moves`, keyed by the new element's offset): a dword load from the
# parent element's `source` and a store, through EDX (EAX for + 0x00), or for + 0x38 an fld and fstp of the float32.
# + 0x18 to + 0x24 and + 0x28 to + 0x34 are copied from the parent element's + 0x38 to + 0x44 and + 0x48 to + 0x54,
# the dwords the handler's movsd runs copy there. It then links the copy at the head (`link`: the record kept at
# [ebp - 0x18] is in EAX from `record`, its old head goes in the copy's + 0x78, the copy at + 0x24) and moves to the
# parent element's next (`walk`). So the copied list runs in the reverse of the parent's list order.
BODY_AEROFOIL_COPY = {
    "test": "0x005200a0", "skip": "0x005200a4", "parent": "0x005200aa", "parent_list": "0x005200ad",
    "parent_test": "0x005200b0", "parent_empty": "0x005200b2", "zero": "0x005200b8",
    "allocation": {"service": "0x005200ba", "size": "0x005200bf", "third": "0x005200c4", "lookup": "0x005200c6",
                   "call": "0x005200cb"},
    "fill": {"size": "0x005200d0", "value": "0x005200d5", "element": "0x005200d7", "call": "0x005200d9"},
    "record": "0x005200e5",
    "moves": {"0x00": {"source": "0x00", "load": "0x005200de", "store": "0x005200e0", "register": "eax"},
              "0x38": {"source": "0x38", "load": "0x005200e2", "store": "0x005200e8", "register": "st0"},
              **{f"0x{offset:02x}": {"source": f"0x{source:02x}", "load": f"0x{load:08x}", "store": f"0x{load + 3:08x}",
                                     "register": "edx"}
                 for offset, source, load in (
                     (0x3c, 0x3c, 0x005200eb), (0x40, 0x40, 0x005200f1), (0x44, 0x44, 0x005200f7),
                     (0x18, 0x38, 0x005200fd), (0x1c, 0x3c, 0x00520103), (0x20, 0x40, 0x00520109),
                     (0x24, 0x44, 0x0052010f), (0x48, 0x48, 0x00520115), (0x4c, 0x4c, 0x0052011b),
                     (0x50, 0x50, 0x00520121), (0x54, 0x54, 0x00520127), (0x28, 0x48, 0x0052012d),
                     (0x2c, 0x4c, 0x00520133), (0x30, 0x50, 0x00520139), (0x34, 0x54, 0x0052013f),
                     (0x68, 0x68, 0x00520145), (0x6c, 0x6c, 0x0052014b), (0x70, 0x70, 0x00520151),
                     (0x74, 0x74, 0x00520157), (0x58, 0x58, 0x0052015d), (0x5c, 0x5c, 0x00520163),
                     (0x60, 0x60, 0x00520169), (0x64, 0x64, 0x0052016f), (0x08, 0x08, 0x00520175),
                     (0x0c, 0x0c, 0x0052017b), (0x10, 0x10, 0x00520181), (0x14, 0x14, 0x00520187),
                     (0x04, 0x04, 0x0052018d))}},
    "link": {"old_head": "0x00520193", "next_store": "0x00520196", "record": "0x00520199", "head_store": "0x0052019c"},
    "walk": {"next": "0x0052019f", "test": "0x005201a2", "repeat": "0x005201a4"},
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
    "initial": {"0x44": {"field": "mass_sum", "width": 4, "sites": ["0x0051ff99"]},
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
# The routine DIMENSIONS calls when its three values are zero (derive_body_dimensions.asm), mapped instruction by
# instruction. It keeps the record in EBX and six float32 stack slots, a lower and an upper bound for each of the
# element's first, second and third numbers (`slots`), all 0 at the start (`zero`), and a flag in ECX, 1 at the start
# (`flag`). It walks the record's + 0x28 list (COLLISION_SPHERE's, in file order) through each element's + 0x14:
#  * `flag`: the element's first number (+ 0x00, loaded into EAX and spilled to EBP - 0x10) is compared with 0
#    (fldz, fcomp); the flag is cleared when the number is below 0, and kept when it is 0 (-0.0 too) or above.
#  * `bounds`: for each of the first, second and third numbers, the routine loads it (the first from the spill),
#    subtracts (`lower`) or adds (`upper`) the element's fourth number (+ 0x10), stores the float32 result in a scratch
#    slot (fst, which keeps the unrounded value in ST0), compares ST0 with the bound slot and pops it (fcomp), and
#    copies the scratch slot to the bound slot when ST0 is below the lower bound (jae skips the copy) or above the
#    upper bound (jbe skips it).
#  * `mirror`: after the walk, if the flag is still set (no first number below 0, or an empty list), the first lower
#    bound becomes the negation of the first upper bound (fld, fchs, fstp).
#  * `result`: it stores 0 at + 0x58 and, through an fxch sequence and EBP slots, each upper bound minus its lower
#    bound (float32 operands, rounded to float32 by the fstp) at + 0x4c (first), + 0x50 (second) and + 0x54 (third).
# `spread` names the element field each bound subtracts or adds (COLLISION_SPHERE's fourth number, + 0x10); the
# value names are COLLISION_SPHERE's store fields in BODY_LIST_ELEMENTS, which give each read's element offset.
# body_dimensions_program() renders every mapped site as the instruction text capstone gives it, and
# body_dimensions_helper_problems() requires the committed export to be exactly that program, every instruction
# reached from the entry mapped and byte-checked. derive_body_dimensions() computes the same in Python;
# run_body_dimensions_helper() executes the committed instructions themselves. The bound and flag names are analyst
# labels for what the instructions compute; no unit, physics or gameplay meaning is claimed for them or the results.
BODY_DIMENSIONS_HELPER = {
    "span": (0x005206F0, 0x00520815), "record_in_ebx": "0x005206f9",
    "frame": {"saves": [("0x005206f0", "ebx"), ("0x005206f1", "ecx"), ("0x005206f2", "edx"), ("0x005206f3", "ebp")],
              "base": "0x005206f4", "reserve": {"site": "0x005206f6", "bytes": 0x3c}, "release": "0x0052080e",
              "restores": [("0x00520810", "ebp"), ("0x00520811", "edx"), ("0x00520812", "ecx"), ("0x00520813", "ebx")],
              "ret": "0x00520814"},
    "slots": {"first_lower": -0x28, "first_upper": -0x2c, "second_lower": -0x08, "second_upper": -0x30,
              "third_lower": -0x04, "third_upper": -0x38},
    "zero": {"site": "0x005206fb", "register": "edx",
             "stores": [("0x005206fd", "first_upper"), ("0x00520700", "second_lower"), ("0x00520703", "second_upper"),
                        ("0x00520706", "third_lower"), ("0x00520709", "third_upper"), ("0x0052070c", "first_lower")]},
    "list": {"site": "0x0052070f", "offset": "0x28", "test": "0x00520717", "empty_jump": "0x00520719"},
    "flag": {"register": "ecx", "set": "0x00520712", "load": "0x0052071f", "spill": "0x00520721", "slot": -0x10,
             "zero": "0x00520724", "compare": "0x00520726", "status": "0x00520729", "flags": "0x0052072b",
             "keep": "0x0052072c", "clear": "0x0052072e"},
    "spread": "fourth",
    "bounds": [
        {"value": "first", "side": "lower", "load": "0x00520730", "from_spill": True, "op": "0x00520733",
         "keep": "0x00520736", "scratch": -0x10, "compare": "0x00520739", "status": "0x0052073c",
         "flags": "0x0052073e", "skip": "0x0052073f", "copy_load": "0x00520741", "copy_store": "0x00520744"},
        {"value": "first", "side": "upper", "load": "0x00520747", "op": "0x00520749", "keep": "0x0052074c",
         "scratch": -0x20, "compare": "0x0052074f", "status": "0x00520752", "flags": "0x00520754", "skip": "0x00520755",
         "copy_load": "0x00520757", "copy_store": "0x0052075a"},
        {"value": "second", "side": "lower", "load": "0x0052075d", "op": "0x00520760", "keep": "0x00520763",
         "scratch": -0x1c, "compare": "0x00520766", "status": "0x00520769", "flags": "0x0052076b", "skip": "0x0052076c",
         "copy_load": "0x0052076e", "copy_store": "0x00520771"},
        {"value": "second", "side": "upper", "load": "0x00520774", "op": "0x00520777", "keep": "0x0052077a",
         "scratch": -0x18, "compare": "0x0052077d", "status": "0x00520780", "flags": "0x00520782", "skip": "0x00520783",
         "copy_load": "0x00520785", "copy_store": "0x00520788"},
        {"value": "third", "side": "lower", "load": "0x0052078b", "op": "0x0052078e", "keep": "0x00520791",
         "scratch": -0x14, "compare": "0x00520794", "status": "0x00520797", "flags": "0x00520799", "skip": "0x0052079a",
         "copy_load": "0x0052079c", "copy_store": "0x0052079f"},
        {"value": "third", "side": "upper", "load": "0x005207a2", "op": "0x005207a5", "keep": "0x005207a8",
         "scratch": -0x24, "compare": "0x005207ab", "status": "0x005207ae", "flags": "0x005207b0", "skip": "0x005207b1",
         "copy_load": "0x005207b3", "copy_store": "0x005207b6"}],
    "next": {"load": "0x005207b9", "test": "0x005207bc", "repeat": "0x005207be"},
    "mirror": {"test": "0x005207c4", "skip": "0x005207c6", "load": "0x005207c8", "negate": "0x005207cb",
               "store": "0x005207cd"},
    "result": {"loads": [("0x005207d0", "first_upper"), ("0x005207d3", "second_upper"), ("0x005207d6", "third_upper")],
               "steps": [("0x005207e0", "fxch", 2), ("0x005207e2", "fsub", "first_lower"), ("0x005207e5", "fxch", 1),
                         ("0x005207e7", "fsub", "second_lower"), ("0x005207ea", "fxch", 2),
                         ("0x005207ec", "fsub", "third_lower"), ("0x005207ef", "fxch", 1),
                         ("0x005207f1", "fstp", -0x3c), ("0x005207f4", "reload", -0x3c), ("0x005207f7", "fxch", 1),
                         ("0x005207f9", "fstp", -0x0c), ("0x005207ff", "reload", -0x0c),
                         ("0x00520802", "fstp", -0x34), ("0x00520808", "reload", -0x34)],
               "values": {"0x4c": "first", "0x50": "second", "0x54": "third"}},
    "stores": {"0x58": "0x005207d9", "0x4c": "0x005207fc", "0x50": "0x00520805", "0x54": "0x0052080b"},
}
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
# The demo's MASS and COLLISION_SPHERE lines over all records; every MASS word is in BODY_MASS_KINDS.
BODY_DEMO_LIST_COUNTS = {"MASS": 1330, "COLLISION_SPHERE": 336}
# The demo's AEROFOIL :TYPE words, every one in BODY_AEROFOIL_KINDS, and how many bodies end up with each provenance.
BODY_DEMO_AEROFOIL_WORDS = {"FRONT_SPOILER": 6, "REAR_SPOILER": 6}
BODY_DEMO_AEROFOIL_PROVENANCE = {"copied": 50, "none": 16, "own": 6}
# The demo's own AEROFOIL elements (12 blocks) and the elements INHERIT_TYPE copies from them into 50 bodies (two
# each); every one's derived values are established (no x87 exception besides precision at any precision control).
BODY_DEMO_AEROFOIL_DERIVED = (12, 100)
BODY_DEMO_WARNINGS = []
BODY_DEMO_OVERWRITTEN = [("POWERSTROKE", "DIMENSIONS")]
# How many of the 50 inheriting demo bodies end up with each status, per BODY_FIELD_STORES tag, as
# effective_body_fields() resolves them (scripts/record_compare.py checks these on the demo's BODYDATA.DAT). The copy
# never writes GENERIC_BODY_FLAG and no inheriting body declares it, so it is zero-filled in all 50; every inheriting
# body declares its own OBJECT_3D_SHAPE, which the copy keeps.
BODY_FIELD_COUNTS = {
    "GENERIC_BODY_FLAG": {ZERO_FILLED: 50},
    "OPEN_TOP": {"declared": 15, "inherited": 35},
    "BUMPER_HEIGHT": {"declared": 14, "inherited": 36},
    "MODEL_CD_FACTOR": {"declared": 48, "inherited": 2},
    "MODEL_DOWNFORCE_FACTOR": {"declared": 3, "inherited": 47},
    "DIMENSIONS": {"declared": 4, "inherited": 46},
    "OBJECT_3D_SHAPE": {"declared": 50},
}
# The demo bodies whose DIMENSIONS is declared 0, 0, 0, in file order: none inherits, each declares all its
# COLLISION_SPHERE lines above it, and no inheriting body's DIMENSIONS comes from one of them, so these are the only
# records whose stored DIMENSIONS BODY_DIMENSIONS_HELPER derives.
BODY_DEMO_DERIVED_DIMENSIONS = ["CONE", "CUBE", "RECTANGLE_X", "RECTANGLE_Y", "CYLINDER", "SPHERE", "TEST_TOWER_TOP",
                                "TEST_TOWER_LEG", "TYRE_SINGLE", "TYRE_STACK", "VERTICAL_FENCE", "HORIZONTAL_FENCE",
                                "FENCE_PANEL", "SMALL_BOAT", "BIG_BOAT"]
BODY_DEMO_TAGS = frozenset({"GENERIC_BODY_FLAG", "OPEN_TOP", "OBJECT_3D_SHAPE", "MODEL_CD_FACTOR",
                            "MODEL_DOWNFORCE_FACTOR", "BUMPER_HEIGHT", "DIMENSIONS", "MASS", "COLLISION_SPHERE",
                            "AEROFOIL", "INHERIT_TYPE"})
# CARSETUP.DAT (parse_setups()) and the setup loader at 0x00524130 (load_setup_database.asm). The loader keeps the
# record it is filling in EDI, as the brake loader does: its record-creating branch (`:CAR_TYPE`, registry ID 0x4d)
# allocates and links a node, moves EDI 0x20 past the node header to the 0x130-byte payload and reads the name into its
# first 0x14 bytes.
SETUP_LOADER_SPAN = (0x00524130, 0x005246D5)
SETUP_RECORD_SIZE = 0x130
SETUP_NAME_BYTES = 0x14
SETUP_RECORD_TAG = "CAR_TYPE"
# The CARSETUP.DAT words that are not dispatched fields: :CAR_TYPE reaches the record-creating branch, INHERIT_TYPE the
# copy and :END the closing branch.
SETUP_STRUCTURAL_TAGS = frozenset({"CAR_TYPE", "INHERIT_TYPE", "END"})


def _setup_stores(tag, reads, sites, offsets):
    """{offset: store} for a setup tag with one FLOAT_READER call and one fstp at [edi + offset] per value."""
    field = tag.lower()
    names = ("first", "second") if len(offsets) == 2 else (None,)
    return {offset: _store(f"{field}_{name}" if name else field, [site], read=read)
            for offset, name, read, site in zip(offsets, names, reads, sites, strict=True)}


# Each setup tag the loader stores directly (load_setup_database.asm): its registry ID, how the compare tree selects
# it, and the payload offsets it writes, in the order it reads them. Each offset is one call of FLOAT_READER (`read`)
# followed by an fstp of ST0 at [edi + offset] (`sites`), so a tag reads exactly as many values as it has offsets: one
# for RELAXATION_LENGTH and BRAKE_DISTRIBUTION, two for the others. Most are selected as the brake tags are: `compare`
# is the `cmp eax, <id>` that finally selects the tag and `after_range`, where present, the jg after that compare's
# jge that selects it by not jumping. No compare in the tree has the ID of SUSPENSION_INNER_TIE_SPACING (0x106),
# SUSPENSION_MIN_EXTENSION (0x109) or SUSPENSION_OUTER_TIE_SPACING (0x10c): each is selected `between` two compares,
# the jg after `cmp eax, <id - 1>` jumping to its handler (`above`) and, earlier on its path, the jge after
# `cmp eax, <id + 1>` not jumping (`below`). The field names are analyst labels for "the tag's first or second value";
# no units, physics or front/rear meaning are claimed.
SETUP_FIELD_STORES = {
    "RELAXATION_LENGTH": {"id": 0xd6, "compare": "0x0052419c", "after_range": "0x005241df",
                          "offsets": _setup_stores("RELAXATION_LENGTH", ["0x005241e3"], ["0x005241e8"], ["0x18"])},
    "BRAKE_PAD_FRICTION": {"id": 0x18, "compare": "0x005241a3", "after_range": "0x0052435d",
                           "offsets": _setup_stores("BRAKE_PAD_FRICTION", ["0x00524361", "0x0052436b"],
                                                    ["0x00524368", "0x00524370"], ["0x48", "0x4c"])},
    "BRAKE_DISTRIBUTION": {"id": 0x16, "compare": "0x00524532",
                           "offsets": _setup_stores("BRAKE_DISTRIBUTION", ["0x0052453d"], ["0x00524542"], ["0x50"])},
    "CAR_GROUND_CLEARANCE": {"id": 0x45, "compare": "0x0052437f",
                             "offsets": _setup_stores("CAR_GROUND_CLEARANCE", ["0x00524390", "0x0052439a"],
                                                      ["0x00524397", "0x0052439f"], ["0x64", "0x68"])},
    "ANTI_ROLLBAR_STIFFNESS": {"id": 0xd, "compare": "0x00524514",
                               "offsets": _setup_stores("ANTI_ROLLBAR_STIFFNESS", ["0x0052451b", "0x00524525"],
                                                        ["0x00524522", "0x0052452a"], ["0x70", "0x74"])},
    "ANTI_DIVE_STIFFNESS": {"id": 0xc, "compare": "0x005241ac", "after_range": "0x005244f6",
                            "offsets": _setup_stores("ANTI_DIVE_STIFFNESS", ["0x005244fa", "0x00524504"],
                                                     ["0x00524501", "0x00524509"], ["0x7c", "0x80"])},
    "SUSPENSION_MOE": {"id": 0x10a, "compare": "0x005241ed", "after_range": "0x0052422b",
                       "offsets": _setup_stores("SUSPENSION_MOE", ["0x0052422f", "0x0052423c"],
                                                ["0x00524236", "0x00524241"], ["0x88", "0x8c"])},
    "SUSPENSION_DAMPING": {"id": 0x105, "compare": "0x005241ff",
                           "offsets": _setup_stores("SUSPENSION_DAMPING", ["0x0052420e", "0x0052421b"],
                                                    ["0x00524215", "0x00524220"], ["0x94", "0x98"])},
    "SUSPENSION_MIN_EXTENSION": {"id": 0x109,
                                 "between": {"above": {"compare": "0x00524333", "jump": "0x00524338"},
                                             "below": {"compare": "0x005241ed", "jump": "0x005241f2"}},
                                 "offsets": _setup_stores("SUSPENSION_MIN_EXTENSION", ["0x0052467a", "0x00524687"],
                                                          ["0x00524681", "0x0052468c"], ["0xb8", "0xbc"])},
    "SUSPENSION_MAX_EXTENSION": {"id": 0x108, "compare": "0x00524333",
                                 "offsets": _setup_stores("SUSPENSION_MAX_EXTENSION", ["0x00524340", "0x0052434d"],
                                                          ["0x00524347", "0x00524352"], ["0xc4", "0xc8"])},
    "SUSPENSION_UPPER_TIE_LENGTH": {"id": 0x10d, "compare": "0x0052424c", "after_range": "0x0052429b",
                                    "offsets": _setup_stores("SUSPENSION_UPPER_TIE_LENGTH",
                                                             ["0x0052429f", "0x005242ac"],
                                                             ["0x005242a6", "0x005242b1"], ["0xd0", "0xd4"])},
    "SUSPENSION_LOWER_TIE_LENGTH": {"id": 0x107, "compare": "0x005241f4", "after_range": "0x00524312",
                                    "offsets": _setup_stores("SUSPENSION_LOWER_TIE_LENGTH",
                                                             ["0x00524316", "0x00524323"],
                                                             ["0x0052431d", "0x00524328"], ["0xdc", "0xe0"])},
    "SUSPENSION_INNER_TIE_SPACING": {"id": 0x106,
                                     "between": {"above": {"compare": "0x005241ff", "jump": "0x00524206"},
                                                 "below": {"compare": "0x005241f4", "jump": "0x005241f9"}},
                                     "offsets": _setup_stores("SUSPENSION_INNER_TIE_SPACING",
                                                              ["0x00524699", "0x005246a6"],
                                                              ["0x005246a0", "0x005246ab"], ["0xe8", "0xec"])},
    "SUSPENSION_OUTER_TIE_SPACING": {"id": 0x10c,
                                     "between": {"above": {"compare": "0x00524253", "jump": "0x00524258"},
                                                 "below": {"compare": "0x0052424c", "jump": "0x00524251"}},
                                     "offsets": _setup_stores("SUSPENSION_OUTER_TIE_SPACING",
                                                              ["0x005246b8", "0x005246c5"],
                                                              ["0x005246bf", "0x005246ca"], ["0xf4", "0xf8"])},
    "WHEEL_SPACING": {"id": 0x168, "compare": "0x005242bc",
                      "offsets": _setup_stores("WHEEL_SPACING", ["0x005242cb", "0x005242d8"],
                                               ["0x005242d2", "0x005242dd"], ["0x100", "0x104"])},
    "WHEEL_TOE_IN": {"id": 0x169, "compare": "0x005242e8",
                     "offsets": _setup_stores("WHEEL_TOE_IN", ["0x005242f5", "0x00524302"],
                                              ["0x005242fc", "0x00524307"], ["0x10c", "0x110"])},
}
# The setup tags whose handler did more than store each value it read, kept here until their handler was mapped: each
# had its compare (and selecting jg), the first instruction of its handler, how many times the handler calls each
# reader, and every record write (`site`, the payload `offset` and the `width`) with its Fr3SetupRecord field. Every
# one is now in SETUP_MAPPED_HANDLERS (AEROFOIL_ANGLES was the last), so the map is empty; the checks still take an
# entry. `values` is how parse_setups() counts the tag line's values from the reads: `words` ENUM_READER words, then
# numbers.
SETUP_DISPATCH_ONLY = {}
# AEROFOIL_ANGLES's code beyond its handler, as instruction lists (VA, bytes, the text capstone writes), every
# instruction byte-checked in field-evidence.json (setup_aerofoil_evidence_problems()) and, for the two exported
# helpers, equal to their committed disassembly (setup_aerofoil_helper_problems()):
#  * `get` (0x005142d0, get_body_aerofoil_value.asm) walks the body's AEROFOIL list from + 0x24 through each
#    element's + 0x78 and stops at the first element whose + 0x00 (its kind index, BODY_AEROFOIL_ELEMENT's
#    kind_index) equals EDX. With none it returns 0 and writes nothing. With one it calls 0x0042af70 with the element
#    + 8 and leaves f32(f32(the result) - the float32 at 0x0057fe88) at [EBX] (setup_aerofoil_read()), returning 1.
#  * `set` (0x00514140, set_body_aerofoil_value.asm) walks the list the same way. With no element it returns 0. With
#    one it writes the element offsets in `writes`: + 0x08..+ 0x14 through 0x0042afe0 (`direction`, called with EAX =
#    element + 8, which it keeps in EDX) and + 0x38..+ 0x54 with its own fstp through ECX, and returns 1. Its other
#    calls, `lerp` (0x0042b990) twice, `distance` (0x0042ba30) twice, `direction` once more and `normalize`
#    (0x0042b6d0) once, write only through the stack addresses it hands them or return in ST0. What it stores at
#    + 0x0c is setup_aerofoil_written_y(); no other written value is replayed.
#  * `clamped asin` (0x0042af70), `asin` (0x00536040), `checked sqrt` (0x0053b3ba) and `atan2` (0x00535fb3) are the
#    path 0x005142d0's value takes (setup_aerofoil_read()); `direction` and `sincos` (0x0042cf90) the path the set's
#    + 0x0c takes (setup_aerofoil_written_y()). Only the instructions on those paths are listed for the runtime
#    routines; the error and emulation branches they skip (0x0053e7d3, 0x0053b354) are not mapped.
# No meaning is claimed for any of these values beyond the messages' own words.
SETUP_AEROFOIL_HANDLER_STEPS = [
    ("0x00524559", "8d5dd8", "lea ebx, [ebp - 0x28]"),
    ("0x0052455c", "89f0", "mov eax, esi"),
    ("0x0052455e", "ba01000000", "mov edx, 1"),
    ("0x00524563", "e818a1f0ff", "call float"),
    ("0x00524568", "89f0", "mov eax, esi"),
    ("0x0052456a", "d95f58", "fstp dword ptr [edi + 0x58]"),
    ("0x0052456d", "e80ea1f0ff", "call float"),
    ("0x00524572", "8b45e8", "mov eax, dword ptr [ebp - 0x18]"),
    ("0x00524575", "d95f5c", "fstp dword ptr [edi + 0x5c]"),
    ("0x00524578", "e853fdfeff", "call get"),
    ("0x0052457d", "d945d8", "fld dword ptr [ebp - 0x28]"),
    ("0x00524580", "d80d94215800", "fmul dword ptr [0x582194]"),
    ("0x00524586", "d955d8", "fst dword ptr [ebp - 0x28]"),
    ("0x00524589", "d86758", "fsub dword ptr [edi + 0x58]"),
    ("0x0052458c", "d9e1", "fabs"),
    ("0x0052458e", "d9e8", "fld1"),
    ("0x00524590", "ded9", "fcompp"),
    ("0x00524592", "dfe0", "fnstsw ax"),
    ("0x00524594", "9e", "sahf"),
    ("0x00524595", "7313", "jae 0x5245aa"),
    ("0x00524597", "8b45e8", "mov eax, dword ptr [ebp - 0x18]"),
    ("0x0052459a", "40", "inc eax"),
    ("0x0052459b", "50", "push eax"),
    ("0x0052459c", "babc205800", "mov edx, 0x5820bc"),
    ("0x005245a1", "52", "push edx"),
    ("0x005245a2", "e85950fdff", "call warn"),
    ("0x005245a7", "83c408", "add esp, 8"),
    ("0x005245aa", "d94758", "fld dword ptr [edi + 0x58]"),
    ("0x005245ad", "d80d98215800", "fmul dword ptr [0x582198]"),
    ("0x005245b3", "83ec04", "sub esp, 4"),
    ("0x005245b6", "ba01000000", "mov edx, 1"),
    ("0x005245bb", "8b45e8", "mov eax, dword ptr [ebp - 0x18]"),
    ("0x005245be", "d91c24", "fstp dword ptr [esp]"),
    ("0x005245c1", "e87afbfeff", "call set"),
    ("0x005245c6", "85c0", "test eax, eax"),
    ("0x005245c8", "7514", "jne 0x5245de"),
    ("0x005245ca", "8b1d5c315900", "mov ebx, dword ptr [0x59315c]"),
    ("0x005245d0", "53", "push ebx"),
    ("0x005245d1", "6804215800", "push 0x582104"),
    ("0x005245d6", "e82550fdff", "call warn"),
    ("0x005245db", "83c408", "add esp, 8"),
    ("0x005245de", "8d5dd8", "lea ebx, [ebp - 0x28]"),
    ("0x005245e1", "ba08000000", "mov edx, 8"),
    ("0x005245e6", "8b45e8", "mov eax, dword ptr [ebp - 0x18]"),
    ("0x005245e9", "e8e2fcfeff", "call get"),
    ("0x005245ee", "d945d8", "fld dword ptr [ebp - 0x28]"),
    ("0x005245f1", "d80d94215800", "fmul dword ptr [0x582194]"),
    ("0x005245f7", "d955d8", "fst dword ptr [ebp - 0x28]"),
    ("0x005245fa", "d8675c", "fsub dword ptr [edi + 0x5c]"),
    ("0x005245fd", "d9e1", "fabs"),
    ("0x005245ff", "d9e8", "fld1"),
    ("0x00524601", "ded9", "fcompp"),
    ("0x00524603", "dfe0", "fnstsw ax"),
    ("0x00524605", "9e", "sahf"),
    ("0x00524606", "7312", "jae 0x52461a"),
    ("0x00524608", "8b45e8", "mov eax, dword ptr [ebp - 0x18]"),
    ("0x0052460b", "40", "inc eax"),
    ("0x0052460c", "50", "push eax"),
    ("0x0052460d", "6828215800", "push 0x582128"),
    ("0x00524612", "e8e94ffdff", "call warn"),
    ("0x00524617", "83c408", "add esp, 8"),
    ("0x0052461a", "d9475c", "fld dword ptr [edi + 0x5c]"),
    ("0x0052461d", "d80d98215800", "fmul dword ptr [0x582198]"),
    ("0x00524623", "83ec04", "sub esp, 4"),
    ("0x00524626", "ba08000000", "mov edx, 8"),
    ("0x0052462b", "8b45e8", "mov eax, dword ptr [ebp - 0x18]"),
    ("0x0052462e", "d91c24", "fstp dword ptr [esp]"),
    ("0x00524631", "e80afbfeff", "call set"),
    ("0x00524636", "85c0", "test eax, eax"),
    ("0x00524638", "0f8550fbffff", "jne next_tag"),
    ("0x0052463e", "a178315900", "mov eax, dword ptr [0x593178]"),
    ("0x00524643", "50", "push eax"),
    ("0x00524644", "6804215800", "push 0x582104"),
    ("0x00524649", "e8b24ffdff", "call warn"),
    ("0x0052464e", "83c408", "add esp, 8"),
    ("0x00524651", "e938fbffff", "jmp next_tag"),
]
SETUP_AEROFOIL_TAIL_STEPS = [
    ("0x005249a7", "8b45ec", "mov eax, dword ptr [ebp - 0x14]"),
    ("0x005249aa", "e801b9ffff", "call lookup"),
    ("0x005249af", "89c6", "mov esi, eax"),
    ("0x005249b1", "89c1", "mov ecx, eax"),
    ("0x005249b3", "85c0", "test eax, eax"),
    ("0x005249b5", "0f84f6000000", "je no_body"),
    ("0x005249bb", "8d5de8", "lea ebx, [ebp - 0x18]"),
    ("0x005249be", "ba01000000", "mov edx, 1"),
    ("0x005249c3", "e808f9feff", "call get"),
    ("0x005249c8", "d945e8", "fld dword ptr [ebp - 0x18]"),
    ("0x005249cb", "d80dc8215800", "fmul dword ptr [0x5821c8]"),
    ("0x005249d1", "8b45ec", "mov eax, dword ptr [ebp - 0x14]"),
    ("0x005249d4", "d955e8", "fst dword ptr [ebp - 0x18]"),
    ("0x005249d7", "d86058", "fsub dword ptr [eax + 0x58]"),
    ("0x005249da", "d9e1", "fabs"),
    ("0x005249dc", "d9e8", "fld1"),
    ("0x005249de", "ded9", "fcompp"),
    ("0x005249e0", "dfe0", "fnstsw ax"),
    ("0x005249e2", "9e", "sahf"),
    ("0x005249e3", "7311", "jae 0x5249f6"),
    ("0x005249e5", "8d4601", "lea eax, [esi + 1]"),
    ("0x005249e8", "50", "push eax"),
    ("0x005249e9", "68bc205800", "push 0x5820bc"),
    ("0x005249ee", "e80d4cfdff", "call warn"),
    ("0x005249f3", "83c408", "add esp, 8"),
    ("0x005249f6", "8b45ec", "mov eax, dword ptr [ebp - 0x14]"),
    ("0x005249f9", "d94058", "fld dword ptr [eax + 0x58]"),
    ("0x005249fc", "d80dcc215800", "fmul dword ptr [0x5821cc]"),
    ("0x00524a02", "83ec04", "sub esp, 4"),
    ("0x00524a05", "ba01000000", "mov edx, 1"),
    ("0x00524a0a", "89c8", "mov eax, ecx"),
    ("0x00524a0c", "d91c24", "fstp dword ptr [esp]"),
    ("0x00524a0f", "e82cf7feff", "call set"),
    ("0x00524a14", "85c0", "test eax, eax"),
    ("0x00524a16", "7514", "jne 0x524a2c"),
    ("0x00524a18", "8b1d5c315900", "mov ebx, dword ptr [0x59315c]"),
    ("0x00524a1e", "53", "push ebx"),
    ("0x00524a1f", "6804215800", "push 0x582104"),
    ("0x00524a24", "e8d74bfdff", "call warn"),
    ("0x00524a29", "83c408", "add esp, 8"),
    ("0x00524a2c", "8d5de8", "lea ebx, [ebp - 0x18]"),
    ("0x00524a2f", "ba08000000", "mov edx, 8"),
    ("0x00524a34", "89c8", "mov eax, ecx"),
    ("0x00524a36", "e895f8feff", "call get"),
    ("0x00524a3b", "d945e8", "fld dword ptr [ebp - 0x18]"),
    ("0x00524a3e", "d80dc8215800", "fmul dword ptr [0x5821c8]"),
    ("0x00524a44", "8b45ec", "mov eax, dword ptr [ebp - 0x14]"),
    ("0x00524a47", "d955e8", "fst dword ptr [ebp - 0x18]"),
    ("0x00524a4a", "d8605c", "fsub dword ptr [eax + 0x5c]"),
    ("0x00524a4d", "d9e1", "fabs"),
    ("0x00524a4f", "d9e8", "fld1"),
    ("0x00524a51", "ded9", "fcompp"),
    ("0x00524a53", "dfe0", "fnstsw ax"),
    ("0x00524a55", "9e", "sahf"),
    ("0x00524a56", "7311", "jae 0x524a69"),
    ("0x00524a58", "8d4101", "lea eax, [ecx + 1]"),
    ("0x00524a5b", "50", "push eax"),
    ("0x00524a5c", "6828215800", "push 0x582128"),
    ("0x00524a61", "e89a4bfdff", "call warn"),
    ("0x00524a66", "83c408", "add esp, 8"),
    ("0x00524a69", "8b45ec", "mov eax, dword ptr [ebp - 0x14]"),
    ("0x00524a6c", "d9405c", "fld dword ptr [eax + 0x5c]"),
    ("0x00524a6f", "d80dcc215800", "fmul dword ptr [0x5821cc]"),
    ("0x00524a75", "83ec04", "sub esp, 4"),
    ("0x00524a78", "ba08000000", "mov edx, 8"),
    ("0x00524a7d", "89c8", "mov eax, ecx"),
    ("0x00524a7f", "d91c24", "fstp dword ptr [esp]"),
    ("0x00524a82", "e8b9f6feff", "call set"),
    ("0x00524a87", "85c0", "test eax, eax"),
    ("0x00524a89", "7409", "je 0x524a94"),
    ("0x00524a8b", "8d65f0", "exit"),
    ("0x00524a94", "8b3578315900", "mov esi, dword ptr [0x593178]"),
    ("0x00524a9a", "56", "push esi"),
    ("0x00524a9b", "6804215800", "push 0x582104"),
    ("0x00524aa0", "e85b4bfdff", "call warn"),
    ("0x00524aa5", "83c408", "add esp, 8"),
    ("0x00524aa8", "8d65f0", "exit"),
]
_AEROFOIL_GET_STEPS = [
    ("0x005142d0", "8b4024", "mov eax, dword ptr [eax + 0x24]"),
    ("0x005142d3", "85c0", "test eax, eax"),
    ("0x005142d5", "740b", "je 0x5142e2"),
    ("0x005142d7", "3b10", "cmp edx, dword ptr [eax]"),
    ("0x005142d9", "740a", "je 0x5142e5"),
    ("0x005142db", "8b4078", "mov eax, dword ptr [eax + 0x78]"),
    ("0x005142de", "85c0", "test eax, eax"),
    ("0x005142e0", "75f5", "jne 0x5142d7"),
    ("0x005142e2", "31c0", "xor eax, eax"),
    ("0x005142e4", "c3", "ret"),
    ("0x005142e5", "83c008", "add eax, 8"),
    ("0x005142e8", "e8836cf1ff", "call 0x42af70"),
    ("0x005142ed", "d90588fe5700", "fld dword ptr [0x57fe88]"),
    ("0x005142f3", "d9c9", "fxch st(1)"),
    ("0x005142f5", "d91b", "fstp dword ptr [ebx]"),
    ("0x005142f7", "d823", "fsub dword ptr [ebx]"),
    ("0x005142f9", "b801000000", "mov eax, 1"),
    ("0x005142fe", "d9e0", "fchs"),
    ("0x00514300", "d91b", "fstp dword ptr [ebx]"),
    ("0x00514302", "c3", "ret"),
]
_AEROFOIL_ASINY_STEPS = [
    ("0x0042af70", "52", "push edx"),
    ("0x0042af71", "55", "push ebp"),
    ("0x0042af72", "89e5", "mov ebp, esp"),
    ("0x0042af74", "83ec0c", "sub esp, 0xc"),
    ("0x0042af77", "83e4f8", "and esp, 0xfffffff8"),
    ("0x0042af7a", "8b4004", "mov eax, dword ptr [eax + 4]"),
    ("0x0042af7d", "89442404", "mov dword ptr [esp + 4], eax"),
    ("0x0042af81", "d9442404", "fld dword ptr [esp + 4]"),
    ("0x0042af85", "dc1d14b75400", "fcomp qword ptr [0x54b714]"),
    ("0x0042af8b", "dfe0", "fnstsw ax"),
    ("0x0042af8d", "9e", "sahf"),
    ("0x0042af8e", "7228", "jb 0x42afb8"),
    ("0x0042af90", "8b542404", "mov edx, dword ptr [esp + 4]"),
    ("0x0042af94", "81fa0000803f", "cmp edx, 0x3f800000"),
    ("0x0042af9a", "7e25", "jle 0x42afc1"),
    ("0x0042af9c", "c74424080000803f", "mov dword ptr [esp + 8], 0x3f800000"),
    ("0x0042afa4", "8b442408", "mov eax, dword ptr [esp + 8]"),
    ("0x0042afa8", "890424", "mov dword ptr [esp], eax"),
    ("0x0042afab", "d90424", "fld dword ptr [esp]"),
    ("0x0042afae", "e88db01000", "call 0x536040"),
    ("0x0042afb3", "89ec", "mov esp, ebp"),
    ("0x0042afb5", "5d", "pop ebp"),
    ("0x0042afb6", "5a", "pop edx"),
    ("0x0042afb7", "c3", "ret"),
    ("0x0042afb8", "c70424000080bf", "mov dword ptr [esp], 0xbf800000"),
    ("0x0042afbf", "ebea", "jmp 0x42afab"),
    ("0x0042afc1", "89542408", "mov dword ptr [esp + 8], edx"),
    ("0x0042afc5", "8b442408", "mov eax, dword ptr [esp + 8]"),
    ("0x0042afc9", "890424", "mov dword ptr [esp], eax"),
    ("0x0042afcc", "d90424", "fld dword ptr [esp]"),
    ("0x0042afcf", "e86cb01000", "call 0x536040"),
    ("0x0042afd4", "89ec", "mov esp, ebp"),
    ("0x0042afd6", "5d", "pop ebp"),
    ("0x0042afd7", "5a", "pop edx"),
    ("0x0042afd8", "c3", "ret"),
]
_AEROFOIL_ASIN_STEPS = [
    ("0x00536040", "d9c0", "fld st(0)"),
    ("0x00536042", "d8c8", "fmul st(0)"),
    ("0x00536044", "d9e8", "fld1"),
    ("0x00536046", "dee1", "fsubrp st(1)"),
    ("0x00536048", "b002", "mov al, 2"),
    ("0x0053604a", "e86b530000", "call 0x53b3ba"),
    ("0x0053604f", "3c00", "cmp al, 0"),
    ("0x00536051", "7507", "jne 0x53605a"),
    ("0x00536053", "d9c9", "fxch st(1)"),
    ("0x00536055", "e859ffffff", "call 0x535fb3"),
    ("0x0053605a", "c3", "ret"),
]
_AEROFOIL_SQRT_STEPS = [
    ("0x0053b3ba", "55", "push ebp"),
    ("0x0053b3bb", "89e5", "mov ebp, esp"),
    ("0x0053b3bd", "d9e4", "ftst"),
    ("0x0053b3bf", "83ec10", "sub esp, 0x10"),
    ("0x0053b3c2", "9b", "wait"),
    ("0x0053b3c3", "dd7df8", "fnstsw word ptr [ebp - 8]"),
    ("0x0053b3c6", "9b", "wait"),
    ("0x0053b3c7", "668745f8", "xchg word ptr [ebp - 8], ax"),
    ("0x0053b3cb", "9e", "sahf"),
    ("0x0053b3cc", "7319", "jae 0x53b3e7"),
    ("0x0053b3ce", "dd5df0", "fstp qword ptr [ebp - 0x10]"),
    ("0x0053b3d1", "8b45f8", "mov eax, dword ptr [ebp - 8]"),
    ("0x0053b3d4", "3c03", "cmp al, 3"),
    ("0x0053b3d6", "7403", "je 0x53b3db"),
    ("0x0053b3d8", "dd5df0", "fstp qword ptr [ebp - 0x10]"),
    ("0x0053b3db", "8955fc", "mov dword ptr [ebp - 4], edx"),
    ("0x0053b3de", "e8f0330000", "call 0x53e7d3"),
    ("0x0053b3e3", "b001", "mov al, 1"),
    ("0x0053b3e5", "eb04", "jmp 0x53b3eb"),
    ("0x0053b3e7", "d9fa", "fsqrt"),
    ("0x0053b3e9", "b000", "mov al, 0"),
    ("0x0053b3eb", "89ec", "mov esp, ebp"),
    ("0x0053b3ed", "5d", "pop ebp"),
    ("0x0053b3ee", "c3", "ret"),
]
_AEROFOIL_ATAN_STEPS = [
    ("0x00535fb3", "d9c9", "fxch st(1)"),
    ("0x00535fb5", "f6051880590001", "test byte ptr [0x598018], 1"),
    ("0x00535fbc", "7504", "jne 0x535fc2"),
    ("0x00535fbe", "d9f3", "fpatan"),
    ("0x00535fc0", "eb05", "jmp 0x535fc7"),
    ("0x00535fc2", "e88d530000", "call 0x53b354"),
    ("0x00535fc7", "c3", "ret"),
]
_AEROFOIL_DIR_STEPS = [
    ("0x0042afe0", "55", "push ebp"),
    ("0x0042afe1", "89e5", "mov ebp, esp"),
    ("0x0042afe3", "52", "push edx"),
    ("0x0042afe4", "83ec10", "sub esp, 0x10"),
    ("0x0042afe7", "89c2", "mov edx, eax"),
    ("0x0042afe9", "8d45f0", "lea eax, [ebp - 0x10]"),
    ("0x0042afec", "50", "push eax"),
    ("0x0042afed", "8d45ec", "lea eax, [ebp - 0x14]"),
    ("0x0042aff0", "50", "push eax"),
    ("0x0042aff1", "ff7508", "push dword ptr [ebp + 8]"),
    ("0x0042aff4", "e8971f0000", "call 0x42cf90"),
    ("0x0042aff9", "8d45f8", "lea eax, [ebp - 8]"),
    ("0x0042affc", "50", "push eax"),
    ("0x0042affd", "8d45f4", "lea eax, [ebp - 0xc]"),
    ("0x0042b000", "50", "push eax"),
    ("0x0042b001", "ff750c", "push dword ptr [ebp + 0xc]"),
    ("0x0042b004", "e8871f0000", "call 0x42cf90"),
    ("0x0042b009", "d945f8", "fld dword ptr [ebp - 8]"),
    ("0x0042b00c", "d84dec", "fmul dword ptr [ebp - 0x14]"),
    ("0x0042b00f", "d91a", "fstp dword ptr [edx]"),
    ("0x0042b011", "8b45f4", "mov eax, dword ptr [ebp - 0xc]"),
    ("0x0042b014", "894204", "mov dword ptr [edx + 4], eax"),
    ("0x0042b017", "d945f8", "fld dword ptr [ebp - 8]"),
    ("0x0042b01a", "d84df0", "fmul dword ptr [ebp - 0x10]"),
    ("0x0042b01d", "d95a08", "fstp dword ptr [edx + 8]"),
    ("0x0042b020", "c7420c00000000", "mov dword ptr [edx + 0xc], 0"),
    ("0x0042b027", "8d65fc", "lea esp, [ebp - 4]"),
    ("0x0042b02a", "5a", "pop edx"),
    ("0x0042b02b", "5d", "pop ebp"),
    ("0x0042b02c", "c20800", "ret 8"),
]
_AEROFOIL_SINCOS_STEPS = [
    ("0x0042cf90", "55", "push ebp"),
    ("0x0042cf91", "89e5", "mov ebp, esp"),
    ("0x0042cf93", "83ec08", "sub esp, 8"),
    ("0x0042cf96", "d94508", "fld dword ptr [ebp + 8]"),
    ("0x0042cf99", "d9c0", "fld st(0)"),
    ("0x0042cf9b", "d9fe", "fsin"),
    ("0x0042cf9d", "d9c9", "fxch st(1)"),
    ("0x0042cf9f", "d9ff", "fcos"),
    ("0x0042cfa1", "8b450c", "mov eax, dword ptr [ebp + 0xc]"),
    ("0x0042cfa4", "d9c9", "fxch st(1)"),
    ("0x0042cfa6", "d918", "fstp dword ptr [eax]"),
    ("0x0042cfa8", "8b4510", "mov eax, dword ptr [ebp + 0x10]"),
    ("0x0042cfab", "d918", "fstp dword ptr [eax]"),
    ("0x0042cfad", "89ec", "mov esp, ebp"),
    ("0x0042cfaf", "5d", "pop ebp"),
    ("0x0042cfb0", "c20c00", "ret 0xc"),
]
_AEROFOIL_NORM_STEPS = [
    ("0x0042b6d0", "51", "push ecx"),
    ("0x0042b6d1", "55", "push ebp"),
    ("0x0042b6d2", "89e5", "mov ebp, esp"),
    ("0x0042b6d4", "83ec14", "sub esp, 0x14"),
    ("0x0042b6d7", "89c1", "mov ecx, eax"),
    ("0x0042b6d9", "d902", "fld dword ptr [edx]"),
    ("0x0042b6db", "d8c8", "fmul st(0)"),
    ("0x0042b6dd", "d94204", "fld dword ptr [edx + 4]"),
    ("0x0042b6e0", "d8c8", "fmul st(0)"),
    ("0x0042b6e2", "d94208", "fld dword ptr [edx + 8]"),
    ("0x0042b6e5", "d9ca", "fxch st(2)"),
    ("0x0042b6e7", "dec1", "faddp st(1)"),
    ("0x0042b6e9", "d9c9", "fxch st(1)"),
    ("0x0042b6eb", "d84a08", "fmul dword ptr [edx + 8]"),
    ("0x0042b6ee", "dec1", "faddp st(1)"),
    ("0x0042b6f0", "d9fa", "fsqrt"),
    ("0x0042b6f2", "d9ee", "fldz"),
    ("0x0042b6f4", "d9c9", "fxch st(1)"),
    ("0x0042b6f6", "d95df4", "fstp dword ptr [ebp - 0xc]"),
    ("0x0042b6f9", "d85df4", "fcomp dword ptr [ebp - 0xc]"),
    ("0x0042b6fc", "dfe0", "fnstsw ax"),
    ("0x0042b6fe", "9e", "sahf"),
    ("0x0042b6ff", "7322", "jae 0x42b723"),
    ("0x0042b701", "d9e8", "fld1"),
    ("0x0042b703", "d902", "fld dword ptr [edx]"),
    ("0x0042b705", "d9c9", "fxch st(1)"),
    ("0x0042b707", "d875f4", "fdiv dword ptr [ebp - 0xc]"),
    ("0x0042b70a", "d9c9", "fxch st(1)"),
    ("0x0042b70c", "d8c9", "fmul st(1)"),
    ("0x0042b70e", "d919", "fstp dword ptr [ecx]"),
    ("0x0042b710", "d94204", "fld dword ptr [edx + 4]"),
    ("0x0042b713", "d8c9", "fmul st(1)"),
    ("0x0042b715", "d95904", "fstp dword ptr [ecx + 4]"),
    ("0x0042b718", "d84a08", "fmul dword ptr [edx + 8]"),
    ("0x0042b71b", "d95908", "fstp dword ptr [ecx + 8]"),
    ("0x0042b71e", "89ec", "mov esp, ebp"),
    ("0x0042b720", "5d", "pop ebp"),
    ("0x0042b721", "59", "pop ecx"),
    ("0x0042b722", "c3", "ret"),
    ("0x0042b723", "c7410400000000", "mov dword ptr [ecx + 4], 0"),
    ("0x0042b72a", "c7410800000000", "mov dword ptr [ecx + 8], 0"),
    ("0x0042b731", "c70100000000", "mov dword ptr [ecx], 0"),
    ("0x0042b737", "89ec", "mov esp, ebp"),
    ("0x0042b739", "5d", "pop ebp"),
    ("0x0042b73a", "59", "pop ecx"),
    ("0x0042b73b", "c3", "ret"),
]
_AEROFOIL_LERP_STEPS = [
    ("0x0042b990", "55", "push ebp"),
    ("0x0042b991", "89e5", "mov ebp, esp"),
    ("0x0042b993", "d903", "fld dword ptr [ebx]"),
    ("0x0042b995", "d822", "fsub dword ptr [edx]"),
    ("0x0042b997", "d94508", "fld dword ptr [ebp + 8]"),
    ("0x0042b99a", "d9c9", "fxch st(1)"),
    ("0x0042b99c", "d8c9", "fmul st(1)"),
    ("0x0042b99e", "d802", "fadd dword ptr [edx]"),
    ("0x0042b9a0", "d918", "fstp dword ptr [eax]"),
    ("0x0042b9a2", "d94304", "fld dword ptr [ebx + 4]"),
    ("0x0042b9a5", "d86204", "fsub dword ptr [edx + 4]"),
    ("0x0042b9a8", "d8c9", "fmul st(1)"),
    ("0x0042b9aa", "d84204", "fadd dword ptr [edx + 4]"),
    ("0x0042b9ad", "d95804", "fstp dword ptr [eax + 4]"),
    ("0x0042b9b0", "d94308", "fld dword ptr [ebx + 8]"),
    ("0x0042b9b3", "d86208", "fsub dword ptr [edx + 8]"),
    ("0x0042b9b6", "d8c9", "fmul st(1)"),
    ("0x0042b9b8", "d84208", "fadd dword ptr [edx + 8]"),
    ("0x0042b9bb", "d95808", "fstp dword ptr [eax + 8]"),
    ("0x0042b9be", "d9430c", "fld dword ptr [ebx + 0xc]"),
    ("0x0042b9c1", "d8620c", "fsub dword ptr [edx + 0xc]"),
    ("0x0042b9c4", "dec9", "fmulp st(1)"),
    ("0x0042b9c6", "d8420c", "fadd dword ptr [edx + 0xc]"),
    ("0x0042b9c9", "d9580c", "fstp dword ptr [eax + 0xc]"),
    ("0x0042b9cc", "5d", "pop ebp"),
    ("0x0042b9cd", "c20400", "ret 4"),
]
_AEROFOIL_DIST_STEPS = [
    ("0x0042ba30", "55", "push ebp"),
    ("0x0042ba31", "89e5", "mov ebp, esp"),
    ("0x0042ba33", "83ec0c", "sub esp, 0xc"),
    ("0x0042ba36", "d900", "fld dword ptr [eax]"),
    ("0x0042ba38", "d822", "fsub dword ptr [edx]"),
    ("0x0042ba3a", "dcc8", "fmul st(0), st(0)"),
    ("0x0042ba3c", "d94004", "fld dword ptr [eax + 4]"),
    ("0x0042ba3f", "d86204", "fsub dword ptr [edx + 4]"),
    ("0x0042ba42", "dcc8", "fmul st(0), st(0)"),
    ("0x0042ba44", "d94008", "fld dword ptr [eax + 8]"),
    ("0x0042ba47", "d9c9", "fxch st(1)"),
    ("0x0042ba49", "dec2", "faddp st(2)"),
    ("0x0042ba4b", "d86208", "fsub dword ptr [edx + 8]"),
    ("0x0042ba4e", "dcc8", "fmul st(0), st(0)"),
    ("0x0042ba50", "dec1", "faddp st(1)"),
    ("0x0042ba52", "d9fa", "fsqrt"),
    ("0x0042ba54", "89ec", "mov esp, ebp"),
    ("0x0042ba56", "5d", "pop ebp"),
    ("0x0042ba57", "c3", "ret"),
]
_AEROFOIL_SET_STEPS = [
    ("0x00514140", "55", "push ebp"),
    ("0x00514141", "89e5", "mov ebp, esp"),
    ("0x00514143", "53", "push ebx"),
    ("0x00514144", "51", "push ecx"),
    ("0x00514145", "56", "push esi"),
    ("0x00514146", "57", "push edi"),
    ("0x00514147", "83ec4c", "sub esp, 0x4c"),
    ("0x0051414a", "8b4824", "mov ecx, dword ptr [eax + 0x24]"),
    ("0x0051414d", "85c9", "test ecx, ecx"),
    ("0x0051414f", "740b", "je 0x51415c"),
    ("0x00514151", "3b11", "cmp edx, dword ptr [ecx]"),
    ("0x00514153", "7416", "je 0x51416b"),
    ("0x00514155", "8b4978", "mov ecx, dword ptr [ecx + 0x78]"),
    ("0x00514158", "85c9", "test ecx, ecx"),
    ("0x0051415a", "75f5", "jne 0x514151"),
    ("0x0051415c", "31d2", "xor edx, edx"),
    ("0x0051415e", "89d0", "mov eax, edx"),
    ("0x00514160", "8d65f0", "lea esp, [ebp - 0x10]"),
    ("0x00514163", "5f", "pop edi"),
    ("0x00514164", "5e", "pop esi"),
    ("0x00514165", "59", "pop ecx"),
    ("0x00514166", "5b", "pop ebx"),
    ("0x00514167", "5d", "pop ebp"),
    ("0x00514168", "c20400", "ret 4"),
    ("0x0051416b", "8d7128", "lea esi, [ecx + 0x28]"),
    ("0x0051416e", "8d45b4", "lea eax, [ebp - 0x4c]"),
    ("0x00514171", "8d7918", "lea edi, [ecx + 0x18]"),
    ("0x00514174", "89f3", "mov ebx, esi"),
    ("0x00514176", "89fa", "mov edx, edi"),
    ("0x00514178", "680000003f", "push 0x3f000000"),
    ("0x0051417d", "e80e78f1ff", "call 0x42b990"),
    ("0x00514182", "8d5958", "lea ebx, [ecx + 0x58]"),
    ("0x00514185", "8d45c4", "lea eax, [ebp - 0x3c]"),
    ("0x00514188", "8d5168", "lea edx, [ecx + 0x68]"),
    ("0x0051418b", "680000003f", "push 0x3f000000"),
    ("0x00514190", "e8fb77f1ff", "call 0x42b990"),
    ("0x00514195", "89f2", "mov edx, esi"),
    ("0x00514197", "89f8", "mov eax, edi"),
    ("0x00514199", "e89278f1ff", "call 0x42ba30"),
    ("0x0051419e", "8d55c4", "lea edx, [ebp - 0x3c]"),
    ("0x005141a1", "8d45b4", "lea eax, [ebp - 0x4c]"),
    ("0x005141a4", "d95ddc", "fstp dword ptr [ebp - 0x24]"),
    ("0x005141a7", "e88478f1ff", "call 0x42ba30"),
    ("0x005141ac", "d94508", "fld dword ptr [ebp + 8]"),
    ("0x005141af", "d8057cfe5700", "fadd dword ptr [0x57fe7c]"),
    ("0x005141b5", "83ec04", "sub esp, 4"),
    ("0x005141b8", "d91c24", "fstp dword ptr [esp]"),
    ("0x005141bb", "8d4108", "lea eax, [ecx + 8]"),
    ("0x005141be", "6a00", "push 0"),
    ("0x005141c0", "d95dd4", "fstp dword ptr [ebp - 0x2c]"),
    ("0x005141c3", "e8186ef1ff", "call 0x42afe0"),
    ("0x005141c8", "ff7508", "push dword ptr [ebp + 8]"),
    ("0x005141cb", "8d45a4", "lea eax, [ebp - 0x5c]"),
    ("0x005141ce", "6a00", "push 0"),
    ("0x005141d0", "e80b6ef1ff", "call 0x42afe0"),
    ("0x005141d5", "d945a4", "fld dword ptr [ebp - 0x5c]"),
    ("0x005141d8", "d84dd4", "fmul dword ptr [ebp - 0x2c]"),
    ("0x005141db", "d945a8", "fld dword ptr [ebp - 0x58]"),
    ("0x005141de", "d84dd4", "fmul dword ptr [ebp - 0x2c]"),
    ("0x005141e1", "d945ac", "fld dword ptr [ebp - 0x54]"),
    ("0x005141e4", "d84dd4", "fmul dword ptr [ebp - 0x2c]"),
    ("0x005141e7", "d945b0", "fld dword ptr [ebp - 0x50]"),
    ("0x005141ea", "d84dd4", "fmul dword ptr [ebp - 0x2c]"),
    ("0x005141ed", "8d55a4", "lea edx, [ebp - 0x5c]"),
    ("0x005141f0", "d94118", "fld dword ptr [ecx + 0x18]"),
    ("0x005141f3", "d86128", "fsub dword ptr [ecx + 0x28]"),
    ("0x005141f6", "8d45a4", "lea eax, [ebp - 0x5c]"),
    ("0x005141f9", "d95da4", "fstp dword ptr [ebp - 0x5c]"),
    ("0x005141fc", "d9411c", "fld dword ptr [ecx + 0x1c]"),
    ("0x005141ff", "d9cc", "fxch st(4)"),
    ("0x00514201", "d845c4", "fadd dword ptr [ebp - 0x3c]"),
    ("0x00514204", "d9cb", "fxch st(3)"),
    ("0x00514206", "d845c8", "fadd dword ptr [ebp - 0x38]"),
    ("0x00514209", "d9ca", "fxch st(2)"),
    ("0x0051420b", "d845cc", "fadd dword ptr [ebp - 0x34]"),
    ("0x0051420e", "d9c9", "fxch st(1)"),
    ("0x00514210", "d845d0", "fadd dword ptr [ebp - 0x30]"),
    ("0x00514213", "d9cb", "fxch st(3)"),
    ("0x00514215", "d95de0", "fstp dword ptr [ebp - 0x20]"),
    ("0x00514218", "d9cb", "fxch st(3)"),
    ("0x0051421a", "d8612c", "fsub dword ptr [ecx + 0x2c]"),
    ("0x0051421d", "d9c9", "fxch st(1)"),
    ("0x0051421f", "d95de8", "fstp dword ptr [ebp - 0x18]"),
    ("0x00514222", "d95da8", "fstp dword ptr [ebp - 0x58]"),
    ("0x00514225", "d94120", "fld dword ptr [ecx + 0x20]"),
    ("0x00514228", "d86130", "fsub dword ptr [ecx + 0x30]"),
    ("0x0051422b", "d9ca", "fxch st(2)"),
    ("0x0051422d", "d95dec", "fstp dword ptr [ebp - 0x14]"),
    ("0x00514230", "d9c9", "fxch st(1)"),
    ("0x00514232", "d95dac", "fstp dword ptr [ebp - 0x54]"),
    ("0x00514235", "d94124", "fld dword ptr [ecx + 0x24]"),
    ("0x00514238", "d86134", "fsub dword ptr [ecx + 0x34]"),
    ("0x0051423b", "d9c9", "fxch st(1)"),
    ("0x0051423d", "d95de4", "fstp dword ptr [ebp - 0x1c]"),
    ("0x00514240", "d95db0", "fstp dword ptr [ebp - 0x50]"),
    ("0x00514243", "e88874f1ff", "call 0x42b6d0"),
    ("0x00514248", "d945dc", "fld dword ptr [ebp - 0x24]"),
    ("0x0051424b", "d80d80fe5700", "fmul dword ptr [0x57fe80]"),
    ("0x00514251", "d945a4", "fld dword ptr [ebp - 0x5c]"),
    ("0x00514254", "d8c9", "fmul st(1)"),
    ("0x00514256", "d845e0", "fadd dword ptr [ebp - 0x20]"),
    ("0x00514259", "d95938", "fstp dword ptr [ecx + 0x38]"),
    ("0x0051425c", "d945a8", "fld dword ptr [ebp - 0x58]"),
    ("0x0051425f", "d8c9", "fmul st(1)"),
    ("0x00514261", "d845e8", "fadd dword ptr [ebp - 0x18]"),
    ("0x00514264", "d9593c", "fstp dword ptr [ecx + 0x3c]"),
    ("0x00514267", "d945ac", "fld dword ptr [ebp - 0x54]"),
    ("0x0051426a", "d8c9", "fmul st(1)"),
    ("0x0051426c", "d845ec", "fadd dword ptr [ebp - 0x14]"),
    ("0x0051426f", "d95940", "fstp dword ptr [ecx + 0x40]"),
    ("0x00514272", "d84db0", "fmul dword ptr [ebp - 0x50]"),
    ("0x00514275", "d945dc", "fld dword ptr [ebp - 0x24]"),
    ("0x00514278", "d9c9", "fxch st(1)"),
    ("0x0051427a", "d845e4", "fadd dword ptr [ebp - 0x1c]"),
    ("0x0051427d", "d9c9", "fxch st(1)"),
    ("0x0051427f", "d80d84fe5700", "fmul dword ptr [0x57fe84]"),
    ("0x00514285", "d9c9", "fxch st(1)"),
    ("0x00514287", "d95944", "fstp dword ptr [ecx + 0x44]"),
    ("0x0051428a", "d945a4", "fld dword ptr [ebp - 0x5c]"),
    ("0x0051428d", "d8c9", "fmul st(1)"),
    ("0x0051428f", "d845e0", "fadd dword ptr [ebp - 0x20]"),
    ("0x00514292", "d95948", "fstp dword ptr [ecx + 0x48]"),
    ("0x00514295", "d945a8", "fld dword ptr [ebp - 0x58]"),
    ("0x00514298", "d8c9", "fmul st(1)"),
    ("0x0051429a", "d845e8", "fadd dword ptr [ebp - 0x18]"),
    ("0x0051429d", "d9594c", "fstp dword ptr [ecx + 0x4c]"),
    ("0x005142a0", "d945ac", "fld dword ptr [ebp - 0x54]"),
    ("0x005142a3", "d8c9", "fmul st(1)"),
    ("0x005142a5", "d845ec", "fadd dword ptr [ebp - 0x14]"),
    ("0x005142a8", "d95950", "fstp dword ptr [ecx + 0x50]"),
    ("0x005142ab", "d84db0", "fmul dword ptr [ebp - 0x50]"),
    ("0x005142ae", "d845e4", "fadd dword ptr [ebp - 0x1c]"),
    ("0x005142b1", "ba01000000", "mov edx, 1"),
    ("0x005142b6", "d95954", "fstp dword ptr [ecx + 0x54]"),
    ("0x005142b9", "89d0", "mov eax, edx"),
    ("0x005142bb", "8d65f0", "lea esp, [ebp - 0x10]"),
    ("0x005142be", "5f", "pop edi"),
    ("0x005142bf", "5e", "pop esi"),
    ("0x005142c0", "59", "pop ecx"),
    ("0x005142c1", "5b", "pop ebx"),
    ("0x005142c2", "5d", "pop ebp"),
    ("0x005142c3", "c20400", "ret 4"),
]

# The setup tags whose handlers store more than one fstp per value read, with what each write holds. Like a
# SETUP_DISPATCH_ONLY entry, each has its compare (and selecting jg), its handler's first instruction, its reader calls
# and every record write with its Fr3SetupRecord field; `steps` is the handler's whole instruction chain, from its first
# instruction to its jump back to the tag loop, each step at the VA after the one before (setup_handler_problems()).
#  * GEARING_ARRAY reads the count on its tag line with INTEGER_READER, keeps it in EDX and stores its low byte (DL) at
#    + 0x14 (`count`). Its loop then reads each row's integer, sets ECX to it plus 1 (`slot`), reads the row's float and
#    stores it at [edi + ecx*4 + 0x1c], so a row with index i writes + 0x1c + 4 * (i + 1), and runs EDX down to 0: the
#    je at `exit` tests the flags `test eax, eax` set on the first pass and `dec edx` sets on every other. Both readers
#    save and restore ECX and EDX (`preserved`, sites in the readers), so the count and the slot survive the calls.
#    SETUP_GEARING_SLOTS names the ten dwords from + 0x1c that the copy's first block moves, one per index -1..8.
#  * SUSPENSION_NATURAL_LENGTH reads two floats and runs the x87 sequence in `arithmetic` (run_setup_x87()): the first
#    float is stored at + 0xa0 and reloaded; each `fld1` then `fdivrp st(1)` (DE F1: ST(1) = ST(0) / ST(1), then pop,
#    per the Intel SDM) leaves 1 / x; and the four stores leave `values`, by name: `first` and `second` are what the
#    float reader returns for the tag's two values, each already a float32 (its fstp and fld at 0x0042e6a2/0x0042e6a5).
#  * MASS passes the 8-entry word table the body loader's MASS passes (`enum_table`, BODY_MASS_KINDS) to the enum
#    reader and stores the index it returns at + 0x114. The setup loader opens its reader with EBX = 0 (`reader_type`),
#    so the enum reader takes the type 0 path ENUM_READER_PATH maps: the first entry equal to the word, ignoring the
#    case of A-Z. It then reads four floats: the first is stored at + 0x128 with an fstp; the second and third are
#    spilled to stack slots with fstp and the fourth stays in ST0 until it is spilled too (`spills`: the fstp to the
#    slot, the mov that reloads it into EAX and the mov that stores EAX in the record), and + 0x124 gets a constant 0.
#    Each record write's `source` names what it holds (run_setup_moves() replays the steps from their bytes on names):
#    `word_index`, `first` .. `fourth` for the line's numbers in order, and `zero`. The moves copy the float32 bits the
#    float reader returned, so no x87 arithmetic is involved.
SETUP_MAPPED_HANDLERS = {
    "GEARING_ARRAY": {"id": 0x8e, "compare": "0x00524378", "after_range": "0x005243a7", "handler": "0x005243a9",
                      "reads": {"integer": 2, "float": 1},
                      "block": {"line": "0x005243ab", "count_in_edx": "0x005243b0", "test": "0x005243b5",
                                "exit": "0x005243b7", "row": ["0x005243bf", "0x005243c9"], "decrement": "0x005243d2",
                                "loop": "0x005243d3"},
                      "count": {"store": "0x005243b2", "offset": "0x14", "register": "dl"},
                      "slot": {"site": "0x005243c4", "bias": 1, "store": "0x005243ce", "base": "0x1c", "scale": 4},
                      "preserved": {"integer": {"edx": {"save": "0x0042e612",
                                                        "restore": ["0x0042e62f", "0x0042e65e", "0x0042e66e"]}},
                                    "float": {"ecx": {"save": "0x0042e684",
                                                      "restore": ["0x0042e6ac", "0x0042e6df", "0x0042e6f4"]},
                                              "edx": {"save": "0x0042e685",
                                                      "restore": ["0x0042e6ab", "0x0042e6de", "0x0042e6f3"]}}},
                      "steps": [("0x005243a9", "89f0", "mov eax, esi"), ("0x005243ab", None, "call integer"),
                                ("0x005243b0", "89c2", "mov edx, eax"),
                                ("0x005243b2", "885714", "mov byte ptr [edi + 0x14], dl"),
                                ("0x005243b5", "85c0", "test eax, eax"), ("0x005243b7", None, "je next_tag"),
                                ("0x005243bd", "89f0", "mov eax, esi"), ("0x005243bf", None, "call integer"),
                                ("0x005243c4", "8d4801", "lea ecx, [eax + 1]"), ("0x005243c7", "89f0", "mov eax, esi"),
                                ("0x005243c9", None, "call float"),
                                ("0x005243ce", "d95c8f1c", "fstp dword ptr [edi + ecx*4 + 0x1c]"),
                                ("0x005243d2", "4a", "dec edx"), ("0x005243d3", None, "jmp exit")],
                      "record_writes": {"0x005243b2": {"offset": "0x14", "width": "byte",
                                                       "field": "gearing_array_count_low_byte"},
                                        "0x005243ce": {"offset": "0x1c", "width": "dword", "index": "ecx*4",
                                                       "field": "gearing_array_slot_index_m1"}}},
    "SUSPENSION_NATURAL_LENGTH": {"id": 0x10b, "compare": "0x00524253", "handler": "0x0052425e",
                                  "reads": {"float": 2},
                                  "arithmetic": {"span": ("0x0052425e", "0x00524296"), "names": ["first", "second"]},
                                  "steps": [("0x0052425e", "89f0", "mov eax, esi"), ("0x00524260", None, "call float"),
                                            ("0x00524265", "89f0", "mov eax, esi"),
                                            ("0x00524267", "d99fa0000000", "fstp dword ptr [edi + 0xa0]"),
                                            ("0x0052426d", None, "call float"),
                                            ("0x00524272", "d987a0000000", "fld dword ptr [edi + 0xa0]"),
                                            ("0x00524278", "d9e8", "fld1"), ("0x0052427a", "def1", "fdivrp st(1)"),
                                            ("0x0052427c", "d9c9", "fxch st(1)"),
                                            ("0x0052427e", "d997a4000000", "fst dword ptr [edi + 0xa4]"),
                                            ("0x00524284", "d9e8", "fld1"), ("0x00524286", "def1", "fdivrp st(1)"),
                                            ("0x00524288", "d9c9", "fxch st(1)"),
                                            ("0x0052428a", "d99fac000000", "fstp dword ptr [edi + 0xac]"),
                                            ("0x00524290", "d99fb0000000", "fstp dword ptr [edi + 0xb0]"),
                                            ("0x00524296", None, "jmp next_tag")],
                                  "values": {"0xa0": "first", "0xa4": "second", "0xac": "f32(1 / first)",
                                             "0xb0": "f32(1 / second)"},
                                  "record_writes": {"0x00524267": {"offset": "0xa0", "width": "dword",
                                                                   "field": "suspension_natural_length_first"},
                                                    "0x0052427e": {"offset": "0xa4", "width": "dword",
                                                                   "field": "suspension_natural_length_second"},
                                                    "0x0052428a": {"offset": "0xac", "width": "dword",
                                                                   "field": "suspension_natural_length_reciprocal_first"},
                                                    "0x00524290": {"offset": "0xb0", "width": "dword",
                                                                   "field": "suspension_natural_length_reciprocal_second"}}},
    "MASS": {"id": 0xa8, "compare": "0x00524407", "handler": "0x00524412", "reads": {"enum": 1, "float": 4},
             "enum_table": {"count": "0x00524412", "va": "0x00593138", "site": "0x00524417", "entries": 8},
             "reader_type": {"type": "0x00524168", "call": "0x0052417c", "target": "0x004f8fb0"},
             "names": ["word_index", "first", "second", "third", "fourth"],
             "spills": {"second": {"spill": "0x0052443f", "slot": "-0x24", "reload": "0x00524451", "store": "0x0052445e"},
                        "third": {"spill": "0x00524449", "slot": "-0x20", "reload": "0x00524464", "store": "0x0052446a"},
                        "fourth": {"spill": "0x00524467", "slot": "-0x2c", "reload": "0x00524470", "store": "0x00524473"}},
             "steps": [("0x00524412", "bb08000000", "mov ebx, 8"), ("0x00524417", "ba38315900", "mov edx, 0x593138"),
                       ("0x0052441c", "89f0", "mov eax, esi"), ("0x0052441e", None, "call enum"),
                       ("0x00524423", "898714010000", "mov dword ptr [edi + 0x114], eax"),
                       ("0x00524429", "89f0", "mov eax, esi"), ("0x0052442b", None, "call float"),
                       ("0x00524430", "89f0", "mov eax, esi"),
                       ("0x00524432", "d99f28010000", "fstp dword ptr [edi + 0x128]"),
                       ("0x00524438", None, "call float"), ("0x0052443d", "89f0", "mov eax, esi"),
                       ("0x0052443f", "d95ddc", "fstp dword ptr [ebp - 0x24]"), ("0x00524442", None, "call float"),
                       ("0x00524447", "89f0", "mov eax, esi"), ("0x00524449", "d95de0", "fstp dword ptr [ebp - 0x20]"),
                       ("0x0052444c", None, "call float"), ("0x00524451", "8b45dc", "mov eax, dword ptr [ebp - 0x24]"),
                       ("0x00524454", "c7872401000000000000", "mov dword ptr [edi + 0x124], 0"),
                       ("0x0052445e", "898718010000", "mov dword ptr [edi + 0x118], eax"),
                       ("0x00524464", "8b45e0", "mov eax, dword ptr [ebp - 0x20]"),
                       ("0x00524467", "d95dd4", "fstp dword ptr [ebp - 0x2c]"),
                       ("0x0052446a", "89871c010000", "mov dword ptr [edi + 0x11c], eax"),
                       ("0x00524470", "8b45d4", "mov eax, dword ptr [ebp - 0x2c]"),
                       ("0x00524473", "898720010000", "mov dword ptr [edi + 0x120], eax"),
                       ("0x00524479", None, "jmp next_tag")],
             "record_writes": {"0x00524423": {"offset": "0x114", "width": "dword", "field": "mass_word_index",
                                              "source": "word_index"},
                               "0x0052445e": {"offset": "0x118", "width": "dword", "field": "mass_value_2",
                                              "source": "second"},
                               "0x0052446a": {"offset": "0x11c", "width": "dword", "field": "mass_value_3",
                                              "source": "third"},
                               "0x00524473": {"offset": "0x120", "width": "dword", "field": "mass_value_4",
                                              "source": "fourth"},
                               "0x00524454": {"offset": "0x124", "width": "dword", "field": "mass_zero",
                                              "source": "zero"},
                               "0x00524432": {"offset": "0x128", "width": "dword", "field": "mass_value_1",
                                              "source": "first"}}},
    "AEROFOIL_ANGLES": {"id": 0x4, "compare": "0x00524550", "handler": "0x00524559", "reads": {"float": 2},
                        "names": ["first", "second"], "body_slot": -0x18, "out_slot": -0x28,
                        "kinds": [{"kind": 1, "value": "first", "warning": "0x005820bc", "entry": "0x0059315c"},
                                  {"kind": 8, "value": "second", "warning": "0x00582128", "entry": "0x00593178"}],
                        "constants": {"degrees": "0x00582194", "radians": "0x00582198"},
                        "preserved": {"float": {"ebx": {"save": "0x0042e683",
                                                        "restore": ["0x0042e6ad", "0x0042e6e0", "0x0042e6f5"]},
                                                "edx": {"save": "0x0042e685",
                                                        "restore": ["0x0042e6ab", "0x0042e6de", "0x0042e6f3"]}}},
                        "steps": SETUP_AEROFOIL_HANDLER_STEPS,
                        "record_writes": {"0x0052456a": {"offset": "0x58", "width": "dword",
                                                         "field": "aerofoil_angles_58", "source": "first"},
                                          "0x00524575": {"offset": "0x5c", "width": "dword",
                                                         "field": "aerofoil_angles_5c", "source": "second"}}},
}

# The setup loader's database, its tag loop, its record-creating branch (`:CAR_TYPE`, 0x4d), which also looks the
# setup's own name up in the body database (0x005202b0) and keeps the result in a stack slot (`body`), and its closing
# branch (ID -0xb), selected when the jge after `cmp eax, -0xb` jumps and the jle at `end` jumps again. EDI holds the
# record: the loader writes EDI only at `edi_writes`: it zeroes it before the loop, sets the node and steps to the
# payload in the record-creating branch, and restores the caller's EDI before the closing branch returns.
SETUP_RECORD = {
    "allocation": {"size": "0x00524144", "call": "0x00524152"},
    "file": {"site": "0x00524175", "va": "0x00582054", "name": "cars\\carsetup"},
    "database": {"site": "0x00524161", "va": "0x0059784c"},
    "next_tag": {"mode": "0x0052418e", "reader": "0x00524193", "call": "0x00524195"},
    "type": {"id": 0x4d, "compare": "0x0052447e"},
    "allocate": "0x00524493", "node_in_edi": "0x005244a0", "link": "0x005244a2", "payload_in_edi": "0x005244ac",
    "name": {"size": "0x005244a7", "destination": "0x005244b1", "call": "0x005244b3"},
    "body": {"name": "0x005244b8", "call": "0x005244bd", "target": "0x005202b0", "slot": "0x005244c3",
             "test": "0x005244c9", "found": "0x005244cb", "name_push": "0x005244e2",
             "message": {"site": "0x005244e3", "push": "0x005244e8", "va": "0x0058208c"},
             "report": {"call": "0x005244e9", "target": "0x0040a640"}, "next": "0x005244f1"},
    "end": {"id": -0xb, "compare": "0x005241b5", "range": "0x005241b8", "jump": "0x0052454a", "ret": "0x00524677"},
    "edi_writes": {"zero": "0x0052417a", "node": "0x005244a0", "payload": "0x005244ac", "restore": "0x00524671"},
}
# The setup loader's compare tree starts at `head`; every handler jumps back to `next_tag`, and any ID no compare
# selects reaches `default`, which pushes the tag ID (kept in ECX) with the message and reads the next tag.
SETUP_DISPATCH = {
    "head": "0x0052419c", "next_tag": "0x0052418e", "default": "0x005241be",
    "tag_in_ecx": "0x0052419a", "push_tag": "0x005241cf",
    "message": {"site": "0x005241d0", "va": "0x00582170", "text": "DB_SETUP: unknown data file tag %d"},
    "default_next_tag": "0x005241dd",
}

SETUP_AEROFOIL_HELPERS = {
    "get": {"label": "get_body_aerofoil_value", "span": (0x005142D0, 0x00514303), "export": True,
            "steps": _AEROFOIL_GET_STEPS, "walk": {"list": 0x24, "kind": 0x00, "next": 0x78}},
    "set": {"label": "set_body_aerofoil_value", "span": (0x00514140, 0x005142C6), "export": True,
            "steps": _AEROFOIL_SET_STEPS, "walk": {"list": 0x24, "kind": 0x00, "next": 0x78},
            "writes": ["0x08", "0x0c", "0x10", "0x14", "0x38", "0x3c", "0x40", "0x44", "0x48", "0x4c", "0x50", "0x54"]},
    "clamped asin": {"label": "clamped_vector_asin", "span": (0x0042AF70, 0x0042AFD9), "steps": _AEROFOIL_ASINY_STEPS},
    "asin": {"label": "runtime_asin", "span": (0x00536040, 0x0053605B), "steps": _AEROFOIL_ASIN_STEPS},
    "checked sqrt": {"label": "runtime_checked_sqrt", "span": (0x0053B3BA, 0x0053B3EF),
                     "steps": _AEROFOIL_SQRT_STEPS},
    "atan2": {"label": "runtime_atan2", "span": (0x00535FB3, 0x00535FC8), "steps": _AEROFOIL_ATAN_STEPS},
    "direction": {"label": "direction_from_angles", "span": (0x0042AFE0, 0x0042B02F),
                  "steps": _AEROFOIL_DIR_STEPS},
    "sincos": {"label": "sine_and_cosine", "span": (0x0042CF90, 0x0042CFB3), "steps": _AEROFOIL_SINCOS_STEPS},
    "lerp": {"label": "lerp4", "span": (0x0042B990, 0x0042B9D0), "steps": _AEROFOIL_LERP_STEPS},
    "distance": {"label": "distance3", "span": (0x0042BA30, 0x0042BA58), "steps": _AEROFOIL_DIST_STEPS},
    "normalize": {"label": "normalize3_to", "span": (0x0042B6D0, 0x0042B73C), "steps": _AEROFOIL_NORM_STEPS},
}
# The float32 constants the handler, the copy's tail and the two helpers use (field-evidence.json data sites, read
# from fr3.exe), by VA: the handler's and the tail's multipliers (0x00582194/0x005821c8 = 0x42652ee1, 57.29578; and
# 0x00582198/0x005821cc = 0x3c8efa35, 0.017453292), and what 0x005142d0 subtracts from (0x0057fe88) and 0x00514140
# adds (0x0057fe7c), both 0x3fc90fdb (1.5707964). `clamp` is the qword 0x0042af70 compares with (-1.0).
SETUP_AEROFOIL_CONSTANTS = {"0x00582194": "e12e6542", "0x00582198": "35fa8e3c", "0x005821c8": "e12e6542",
                            "0x005821cc": "35fa8e3c", "0x0057fe7c": "db0fc93f", "0x0057fe88": "db0fc93f"}
SETUP_AEROFOIL_CLAMP = {"va": "0x0054b714", "bytes": "000000000000f0bf"}
# The messages the handler and the copy's tail print through 0x004f9600, and the two the record-creating branch and
# the copy pass to 0x0040a640 when the body lookup returns 0, as read from fr3.exe.
SETUP_AEROFOIL_STRINGS = {
    "0x005820bc": "%s. Altering the Front spoiler by more than 1 deg. Perhaps a problem?",
    "0x00582128": "%s. Altering the Back spoiler by more than 1 deg. Perhaps a problem?",
    "0x00582104": "DB_SETUP: doesnt have %s aerofoil",
    "0x0058208c": "Can't match Car setup to Car body data. Name %s",
    "0x0058219c": "Can't match Car setup to Car data. Name %s",
}
# The setup copy's tail (copy_setup_record.asm, from its reload of the record after the last block): it looks the
# record's own name up in the body database, keeps the result in ESI and ECX and, when there is one, runs what the
# handler runs on the values the copy has just moved to + 0x58 and + 0x5c, with its own out slot [ebp - 0x18] and the
# constants at 0x005821c8 and 0x005821cc (equal to the handler's). With none it jumps to `no_body`, which passes the
# record and the message at 0x0058219c to 0x0040a640 and returns. So an inheriting setup does write its own body.
SETUP_AEROFOIL_TAIL = {"steps": SETUP_AEROFOIL_TAIL_STEPS, "record_slot": -0x14, "out_slot": -0x18,
                       "constants": {"degrees": "0x005821c8", "radians": "0x005821cc"},
                       "targets": {"no_body": "0x00524ab1"},
                       "no_body": {"message": "0x00524ac6", "va": "0x0058219c", "call": "0x00524acb",
                                   "target": "0x0040a640"}}
# Where setup_aerofoil_angles() stops for a setup the body lookup finds no body for, and what it assumes on every
# message path.
SETUP_AEROFOIL_NO_BODY = ("not established: the record-creating branch passes the name and the message at 0x0058208c "
                          "to 0x0040a640, which is not mapped; if it returns, 0x005142d0 reads the dword at 0x24")
SETUP_AEROFOIL_ASSUMES = ("0x004f9600 returns with EBX, ECX, ESI and EDI kept: it saves EBX and EDX itself; its "
                          "callees 0x005347d4 and 0x0040a860 are not mapped")


def _setup_block(start, offset, size):
    """A SETUP_COPY block that reloads the record into EDI at `start` and adds the offset; its sites follow from the
    lengths of its instructions (a 32-bit displacement from 0x80 on), as in extract_selected.SETUP_COPY_BLOCKS."""
    near = offset < 0x80
    sites, va = {}, start
    for key, length in (("reload", 3), ("size", 5), ("source", 3 if near else 6), ("destination", 3 if near else 6),
                        ("push", 1), ("keep_size", 2), ("dword_count", 3), ("movsd", 2), ("remainder", 2),
                        ("remainder_mask", 3), ("movsb", 2), ("pop", 1)):
        sites[key] = f"0x{va:08x}"
        va += length
    return {"size": size, "record": "edi", "sites": sites}


# INHERIT_TYPE in the setup loader and the copy it calls (copy_setup_record.asm). As in the brake loader it reads the
# parent's name into a stack buffer, looks the parent up with the setup lookup (SETUP_LOOKUP) and calls the copy with
# the parent in EDX and the record in EAX; it stores no parent address and does not test the lookup's result. The copy
# saves EBX, ECX, ESI and EDI and keeps the record at [ebp - 0x14] (`record_slot`). It writes, in this order:
#  * `moves`: a load of parent [edx + n] (fld, or mov into AL) and a store at [record + n] through EAX (the record it
#    was passed, or reloaded at `record_load`) or ECX (loaded at `record_load`);
#  * `blocks`: `size` bytes from parent + n with an F2 movsd and movsb, as the brake copy does. The first two take EDI
#    from `lea edi, [<record> + n]` (`destination`); the others reload the record into EDI (`reload`) and add n.
# Together they write + 0x14 and + 0x18..+ 0x12f: every byte any setup tag writes, plus SETUP_COPIED_ONLY, which no tag
# writes; never the name or + 0x15..+ 0x17. After the last block it reloads the record (`tail`) and calls the body
# lookup with it: that body match, which writes no record field, is the next slice's.
SETUP_COPY = {
    "tag": "INHERIT_TYPE", "id": 0x9c, "compare": "0x005243d5",
    "read_name": {"size": "0x005243e2", "buffer": "0x005243e7", "call": "0x005243ec"},
    "find_parent": {"name": "0x005243f1", "call": "0x005243f4", "target": "0x00524ae0"},
    "arguments": {"parent_in_edx": "0x005243f9", "record_in_eax": "0x005243fb"},
    "call": "0x005243fd",
    "next_tag": "0x00524402",
    "span": (0x00524700, 0x00524ADC),
    "saves": {"push_ebp": "0x00524700", "frame": "0x00524701", "push_ebx": "0x00524703", "push_ecx": "0x00524704",
              "push_esi": "0x00524705", "push_edi": "0x00524706"},
    "exits": ["0x00524a8b", "0x00524aa8", "0x00524ad3"],
    "record_slot": "0x0052470a",
    "moves": {"0x18": {"width": "dword", "register": "st0", "load": "0x0052470d", "store": "0x00524716",
                       "record": "eax", "record_load": None},
              "0x14": {"width": "byte", "register": "al", "load": "0x00524719", "store": "0x0052471f",
                       "record": "ecx", "record_load": "0x00524710"},
              "0x50": {"width": "dword", "register": "st0", "load": "0x00524755", "store": "0x00524766",
                       "record": "eax", "record_load": "0x00524758"}},
    "blocks": {"0x1c": {"size": 0x28, "record": "ecx", "record_load": "0x00524710",
                        "sites": dict(zip(_BLOCK_SITES, ("0x00524722", "0x00524713", "0x0052471c", "0x00524728",
                                                         "0x0052472a", "0x0052472d", "0x0052472f", "0x00524731",
                                                         "0x00524734"), strict=True))},
               "0x44": _setup_block(0x00524737, 0x44, 0xc),
               "0x54": {"size": 0xc, "record": "eax", "record_load": "0x00524758",
                        "sites": dict(zip(_BLOCK_SITES, ("0x0052475b", "0x00524760", "0x00524763", "0x0052476a",
                                                         "0x0052476c", "0x0052476f", "0x00524771", "0x00524773",
                                                         "0x00524776"), strict=True))},
               **{f"0x{offset:x}": _setup_block(start, offset, size) for start, offset, size in (
                   (0x00524779, 0x60, 0xc), (0x00524797, 0x6c, 0xc), (0x005247b5, 0x78, 0xc),
                   (0x005247d3, 0x84, 0xc), (0x005247f7, 0x90, 0xc), (0x0052481b, 0x9c, 0xc),
                   (0x0052483f, 0xa8, 0xc), (0x00524863, 0xb4, 0xc), (0x00524887, 0xc0, 0xc),
                   (0x005248ab, 0xcc, 0xc), (0x005248cf, 0xd8, 0xc), (0x005248f3, 0xe4, 0xc),
                   (0x00524917, 0xf0, 0xc), (0x0052493b, 0x108, 0xc), (0x0052495f, 0xfc, 0xc),
                   (0x00524983, 0x114, 0x1c))}},
    "tail": {"reload": "0x005249a7", "call": "0x005249aa", "target": "0x005202b0"},
}
# The dwords the copy writes that no setup tag writes, with their Fr3SetupRecord field. GEARING_ARRAY's indexed
# store writes the slots of + 0x1c..+ 0x43 (SETUP_GEARING_SLOTS) its rows select, so those bytes are not listed here.
SETUP_COPIED_ONLY = {f"0x{offset:x}": f"copied_only_{offset:x}"
                     for offset in (0x44, 0x54, 0x60, 0x6c, 0x78, 0x84, 0x90, 0x9c, 0xa8, 0xb4, 0xc0, 0xcc, 0xd8,
                                    0xe4, 0xf0, 0xfc, 0x108, 0x12c)}
# GEARING_ARRAY's indexed store's slots in Fr3SetupRecord: the ten dwords from + 0x1c that the copy's first block
# moves, each named for the row index that selects it (slot n holds the row with index n - 1; `m1` is index -1).
SETUP_GEARING_SLOTS = {"offset": "0x1c", "count": 10,
                       "fields": [f"gearing_array_slot_index_{'m1' if index < 0 else index}" for index in range(-1, 9)]}
# The readers' export spans (read_integer_value.asm, read_float_value.asm), where GEARING_ARRAY's `preserved` sites lie,
# and the one-byte push and pop of each register those sites save and restore.
SETUP_READER_SPANS = {"integer": (0x0042E610, 0x0042E672), "float": (0x0042E680, 0x0042E6F8)}
# The instructions of the ASCII float reader (read_ascii_float.asm, 0x0042d430..0x0042d5b8) that setup_float32()
# replays, as (VA, bytes, the text capstone writes); setup_float32_problems() requires the committed export to hold
# each at its VA. EDI, the sign, starts at 1 and a '-' sets it to -1. The value, a qword at EBP - 0x28, starts at 0.0.
# Each character the delimiter test (0x0042d040) rejects is a digit, c - '0': the value becomes f64(value * 10.0),
# then f64(digit + value). A '.' (the test accepts it) starts the fraction with ESI = 1; each fraction digit multiplies
# ESI by 10 (imul, 32 bits), stores the digit as a qword at EBP - 0x30, compares it with 0 and with 9.0 (neither ja is
# taken for '0'..'9') and adds f64(digit / ESI), with ESI loaded by fild as a signed dword: value = f64(value +
# f64(digit / ESI)). Any other delimiter ends the number and is put back (0x0042d5a1..0x0042d5b6); then EDI * value is
# stored as a float32 and reloaded. Not mapped, and assumed: the character reader 0x004019b0 returns the line's next
# character (and, after a '.', not 0, which would run 0x0042d565's unmapped calls), and the skip loop before the number
# (0x0042d457..0x0042d476, the character table at 0x00597a6d) stops at the value's '-' or first digit.
SETUP_ASCII_FLOAT_STEPS = (
    ("0x0042d442", "bf01000000", "mov edi, 1"),
    ("0x0042d478", "807de02d", "cmp byte ptr [ebp - 0x20], 0x2d"),
    ("0x0042d47c", "7448", "je 0x42d4c6"),
    ("0x0042d47e", "31d2", "xor edx, edx"),
    ("0x0042d485", "8955d8", "mov dword ptr [ebp - 0x28], edx"),
    ("0x0042d488", "8955dc", "mov dword ptr [ebp - 0x24], edx"),
    ("0x0042d48b", "31c0", "xor eax, eax"),
    ("0x0042d48d", "8a45e0", "mov al, byte ptr [ebp - 0x20]"),
    ("0x0042d490", "e8abfbffff", "call 0x42d040"),
    ("0x0042d495", "85c0", "test eax, eax"),
    ("0x0042d497", "7544", "jne 0x42d4dd"),
    ("0x0042d499", "dd45d8", "fld qword ptr [ebp - 0x28]"),
    ("0x0042d49c", "dc0d64b85400", "fmul qword ptr [0x54b864]"),
    ("0x0042d4a2", "8a45e0", "mov al, byte ptr [ebp - 0x20]"),
    ("0x0042d4a7", "83e830", "sub eax, 0x30"),
    ("0x0042d4ad", "8945e8", "mov dword ptr [ebp - 0x18], eax"),
    ("0x0042d4b0", "dd5dd8", "fstp qword ptr [ebp - 0x28]"),
    ("0x0042d4b3", "db45e8", "fild dword ptr [ebp - 0x18]"),
    ("0x0042d4b6", "dc45d8", "fadd qword ptr [ebp - 0x28]"),
    ("0x0042d4bc", "dd5dd8", "fstp qword ptr [ebp - 0x28]"),
    ("0x0042d4c4", "ebc5", "jmp 0x42d48b"),
    ("0x0042d4d1", "bfffffffff", "mov edi, 0xffffffff"),
    ("0x0042d4db", "eba1", "jmp 0x42d47e"),
    ("0x0042d4dd", "807de02e", "cmp byte ptr [ebp - 0x20], 0x2e"),
    ("0x0042d4e1", "0f85ba000000", "jne 0x42d5a1"),
    ("0x0042d4f2", "be01000000", "mov esi, 1"),
    ("0x0042d500", "31c0", "xor eax, eax"),
    ("0x0042d502", "8a45e0", "mov al, byte ptr [ebp - 0x20]"),
    ("0x0042d505", "e836fbffff", "call 0x42d040"),
    ("0x0042d50a", "85c0", "test eax, eax"),
    ("0x0042d50c", "0f858f000000", "jne 0x42d5a1"),
    ("0x0042d512", "6bf60a", "imul esi, esi, 0xa"),
    ("0x0042d515", "8a45e0", "mov al, byte ptr [ebp - 0x20]"),
    ("0x0042d518", "83e830", "sub eax, 0x30"),
    ("0x0042d51b", "8945e8", "mov dword ptr [ebp - 0x18], eax"),
    ("0x0042d51e", "d9ee", "fldz"),
    ("0x0042d520", "db45e8", "fild dword ptr [ebp - 0x18]"),
    ("0x0042d523", "dd5dd0", "fstp qword ptr [ebp - 0x30]"),
    ("0x0042d526", "dc5dd0", "fcomp qword ptr [ebp - 0x30]"),
    ("0x0042d529", "dfe0", "fnstsw ax"),
    ("0x0042d52b", "9e", "sahf"),
    ("0x0042d52c", "775a", "ja 0x42d588"),
    ("0x0042d52e", "dd45d0", "fld qword ptr [ebp - 0x30]"),
    ("0x0042d531", "dc1d6cb85400", "fcomp qword ptr [0x54b86c]"),
    ("0x0042d537", "dfe0", "fnstsw ax"),
    ("0x0042d539", "9e", "sahf"),
    ("0x0042d53a", "774c", "ja 0x42d588"),
    ("0x0042d53c", "8975e8", "mov dword ptr [ebp - 0x18], esi"),
    ("0x0042d53f", "db45e8", "fild dword ptr [ebp - 0x18]"),
    ("0x0042d542", "dc7dd0", "fdivr qword ptr [ebp - 0x30]"),
    ("0x0042d545", "dd45d8", "fld qword ptr [ebp - 0x28]"),
    ("0x0042d550", "d9c9", "fxch st(1)"),
    ("0x0042d552", "dd5dd0", "fstp qword ptr [ebp - 0x30]"),
    ("0x0042d555", "dc45d0", "fadd qword ptr [ebp - 0x30]"),
    ("0x0042d55b", "dd5dd8", "fstp qword ptr [ebp - 0x28]"),
    ("0x0042d563", "eb9b", "jmp 0x42d500"),
    ("0x0042d58b", "db45e8", "fild dword ptr [ebp - 0x18]"),
    ("0x0042d58e", "dc4dd8", "fmul qword ptr [ebp - 0x28]"),
    ("0x0042d591", "d95de4", "fstp dword ptr [ebp - 0x1c]"),
    ("0x0042d594", "d945e4", "fld dword ptr [ebp - 0x1c]"),
    ("0x0042d5ae", "897de8", "mov dword ptr [ebp - 0x18], edi"),
    ("0x0042d5b6", "ebd3", "jmp 0x42d58b"),
)
# The two qwords the ASCII float reader reads (field-evidence.json data sites, read from fr3.exe): the multiplier at
# 0x0054b864 (10.0, the fmul at 0x0042d49c) and the bound at 0x0054b86c (9.0, the fcomp at 0x0042d531).
SETUP_ASCII_FLOAT_CONSTANTS = {"0x0054b864": "0000000000002440", "0x0054b86c": "0000000000002240"}
# The characters a setup line can hold right after a number: a comma, a space or tab, or the line's end (CR, LF).
SETUP_NUMBER_ENDS = frozenset({0x2c, 0x20, 0x09, 0x0d, 0x0a})
PUSH_BYTES = {"ebx": "53", "ecx": "51", "edx": "52"}
POP_BYTES = {"ebx": "5b", "ecx": "59", "edx": "5a"}
# The setup lookup INHERIT_TYPE calls (find_setup_record.asm): LOOKUP_SHAPE over the setup database.
SETUP_LOOKUP = {"routine": "0x00524ae0", "database": "0x0059784c"}
# The demo's CARSETUP.DAT: its record count, the records that inherit (and from which parent), its tag set, the
# lines that start with no tag (kept in `untagged`, not interpreted) and its MASS declarations and words.
SETUP_DEMO_COUNTS = {"records": 55, "gearing_arrays": 52, "suspension_natural_lengths": 52, "masses": 54}
# The demo's GEARING_ARRAY rows: how many blocks have each count (none over the 255 the + 0x14 byte holds), how many
# rows have each index (all inside the ten copied slots: + 0x1c for -1 to + 0x38 for 6) and the rows that select a
# slot outside them (none).
SETUP_DEMO_GEARING = {"counts": {6: 5, 7: 42, 8: 5}, "indices": {-1: 52, 0: 52, 1: 52, 2: 52, 3: 52, 4: 52, 5: 47, 6: 5},
                      "outside_slots": [], "counts_over_byte": []}
SETUP_DEMO_INHERITS = {"MACH1_SIXTY": "MACH1_AGENT", "MUSTANG_68B": "MUSTANG_68", "THUNDERBIRD_MOVIE": "THUNDERBIRD_2002"}
SETUP_DEMO_TAGS = frozenset({*SETUP_FIELD_STORES, *SETUP_MAPPED_HANDLERS, *SETUP_DISPATCH_ONLY, "INHERIT_TYPE"})
SETUP_DEMO_UNTAGGED = [{"record": "F100_1965", "line": 1592, "tokens": ["/", "F150", "1998"]}]
SETUP_DEMO_MASS_WORDS = {"BALLAST": 54}
# The demo's MASS words by the BODY_MASS_KINDS index the enum reader returns (every one is BALLAST, entry 1), the words
# no entry matches (none), and how many of the three inheriting setups resolve all six MASS dwords (each has a value
# from a declaration on its INHERIT_TYPE path, or is zero-filled).
SETUP_DEMO_MASS = {"indices": {1: 54}, "unlisted": [], "resolved_inheriting": 3}
# What setup_aerofoil_angles() gives on the demo (setup_aerofoil_summary(), required when both CARSETUP.DAT and
# BODYDATA.DAT are the demo's: demo_database()): 52 AEROFOIL_ANGLES declarations (line 2388's is commented out) and
# the three inheriting setups' copy tails, every setup matched to a body, every get and set finding its element, the
# kinds whose |product - value| is more than 1 at every x87 precision (each prints its more-than-1 message), and no
# compare whose operands are not known.
SETUP_DEMO_AEROFOIL = {
    "declarations": 52, "copy_tails": 3, "no_body": [], "missing": [], "unknown_branches": 0,
    "over_one": [("RANCH_1972", 603, 1), ("COBRA", 788, 8), ("RS200", 1301, 1), ("RS200", 1301, 8),
                 ("ESCORT_RS", 1846, 8), ("FORD_GT", 2026, 1), ("FORD_GT", 2026, 8), ("GT70", 2072, 8),
                 ("GT90", 2118, 1), ("INDIGO", 2164, 1), ("MUSTANG_GTR", 2299, 8), ("TAURUS_STOCK_A", 2439, 1)],
}
# What setup_precision_summary() gives on the demo's CARSETUP.DAT (required when it is the demo's: demo_database()):
# per SETUP_MAPPED_HANDLERS tag, (established, not established) for the numbers the float reader reads (GEARING_ARRAY:
# its rows), the record stores they lead to, and the declarations. A number is not established when the float reader
# returns different float32 at different x87 precision controls (setup_float32()): every such demo number reads one
# float32 at 24 bits and another at 53 and 64 bits (`splits`).
SETUP_DEMO_PRECISION = {
    "GEARING_ARRAY": {"reads": (290, 74), "stores": (290, 74), "declarations": (9, 43), "splits": {"24 / 53, 64": 74}},
    "SUSPENSION_NATURAL_LENGTH": {"reads": (70, 34), "stores": (150, 58), "declarations": (25, 27),
                                  "splits": {"24 / 53, 64": 34}},
    "MASS": {"reads": (215, 1), "stores": (323, 1), "declarations": (53, 1), "splits": {"24 / 53, 64": 1}},
    "AEROFOIL_ANGLES": {"reads": (92, 12), "stores": (92, 12), "declarations": (40, 12), "splits": {"24 / 53, 64": 12}},
}
# The status effective_setup_fields() gives an inheriting record's SETUP_DISPATCH_ONLY declarations.
SETUP_UNRESOLVED = "unresolved: a dispatch-only tag, whose element layout and inheritance are not mapped yet"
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
# path that selects its handler, the name read into the 0x40-byte buffer at EBP - 0x64 (`read`: the size in EBX, the
# buffer in EDX and the reader in EAX, `mov eax, edi` as at the head of the tag loop, just before the call), the
# lookup it calls with that buffer and the car payload offset (ESI + offset) where it stores the record the lookup returns. `select` is the
# path, in order, from a `cmp eax, <imm>` through the conditional jumps that read its flags, each taken or not, to
# the handler; car_evidence_problems() derives from it the only tag ID that reaches the handler. CAR_FRONT_TYRE_TYPE
# has no compare of its own: it is the ID above 0x42 and below 0x44. CAR_SETUP_TYPE has none either: it is the ID
# above 0x4a and below 0x4c. For CAR_BRAKE_TYPE, CAR_BODY_TYPE and CAR_SETUP_TYPE the map also records what the
# handler does with what its lookup returned: `missing` holds the instructions that follow the
# store, a jne back to the head of the tag loop (CAR_RECORD's next_tag) when the lookup returned a record and, when it
# returned 0, a call of 0x0040a580 with EDX, EAX (a string) and EBX = 0, a call of 0x0040a640 with the name buffer and
# a second string pushed, and a jump back to the head of the tag loop. Only those instructions and the strings' bytes
# are claimed, not what the two calls do.
CAR_REFERENCE_STORES = {
    "CAR_ENGINE_TYPE": {
        "id": 0x42, "database": "engines",
        "select": [{"compare": "0x00520e95"}, {"jump": "0x00520e98", "taken": True},
                   {"jump": "0x00520eb5", "taken": False}],
        "read": {"size": "0x00520eb7", "buffer": "0x00520ebc", "reader": "0x00520ebf", "call": "0x00520ec1"},
        "lookup": {"name": "0x00520ec6", "call": "0x00520ec9", "target": "0x00522d70"},
        "offset": "0x1a8", "store": "0x00520ece"},
    "CAR_FRONT_TYRE_TYPE": {
        "id": 0x43, "database": "tyres",
        "select": [{"compare": "0x00520e95"}, {"jump": "0x00520e98", "taken": True},
                   {"jump": "0x00520eb5", "taken": True}, {"compare": "0x00520f04"},
                   {"jump": "0x00520f07", "taken": False}],
        "read": {"size": "0x00520f09", "buffer": "0x00520f0e", "reader": "0x00520f11", "call": "0x00520f13"},
        "lookup": {"name": "0x00520f18", "call": "0x00520f1b", "target": "0x005240e0"},
        "offset": "0x1b4", "store": "0x00520f20"},
    "CAR_GEARBOX_TYPE": {
        "id": 0x44, "database": "gearboxes",
        "select": [{"compare": "0x00520f04"}, {"jump": "0x00520f07", "taken": True},
                   {"jump": "0x00520f56", "taken": False}],
        "read": {"size": "0x00520f58", "buffer": "0x00520f5d", "reader": "0x00520f60", "call": "0x00520f62"},
        "lookup": {"name": "0x00520f67", "call": "0x00520f6a", "target": "0x005234b0"},
        "offset": "0x1ac", "store": "0x00520f6f"},
    "CAR_BACK_TYRE_TYPE": {
        "id": 0x3b, "database": "tyres",
        "select": [{"compare": "0x0052102e"}, {"jump": "0x00521031", "taken": True},
                   {"jump": "0x00521093", "taken": False}],
        "read": {"size": "0x00521095", "buffer": "0x0052109a", "reader": "0x0052109d", "call": "0x0052109f"},
        "lookup": {"name": "0x005210a4", "call": "0x005210a7", "target": "0x005240e0"},
        "offset": "0x1b8", "store": "0x005210ac"},
    "CAR_BRAKE_TYPE": {
        "id": 0x3e, "database": "brakes",
        "select": [{"compare": "0x00520ad7"}, {"jump": "0x00520ada", "taken": True},
                   {"jump": "0x00520e46", "taken": False}],
        "read": {"size": "0x00520e48", "buffer": "0x00520e4d", "reader": "0x00520e50", "call": "0x00520e52"},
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
    "CAR_BODY_TYPE": {
        "id": 0x3d, "database": "bodies",
        "select": [{"compare": "0x0052102e"}, {"jump": "0x00521031", "taken": True},
                   {"jump": "0x00521093", "taken": True}, {"compare": "0x005210e2"},
                   {"jump": "0x005210e5", "taken": False}],
        "read": {"size": "0x005210eb", "buffer": "0x005210f0", "reader": "0x005210f3", "call": "0x005210f5"},
        "lookup": {"name": "0x005210fa", "call": "0x005210fd", "target": "0x005202b0"},
        "offset": "0x194", "store": "0x00521102",
        "missing": {
            "test": "0x00521108", "found": "0x0052110a",
            "edx": {"site": "0x00521110", "value": 0x136},
            "file": {"site": "0x00521115", "va": "0x00581894", "text": "\\fr3_demo\\source\\database\\db_car.c"},
            "ebx_zero": "0x0052111a", "first_call": {"site": "0x0052111c", "target": "0x0040a580"},
            "name": "0x00521121", "push_name": "0x00521124",
            "message": {"site": "0x00521125", "va": "0x00581970", "text": "Can't find %s body data"},
            "push_message": "0x0052112a", "second_call": {"site": "0x0052112b", "target": "0x0040a640"},
            "pop": "0x00521130", "next_tag": "0x00521133"}},
    "CAR_SETUP_TYPE": {
        "id": 0x4b, "database": "setups",
        "select": [{"compare": "0x00520ad2"}, {"jump": "0x00520ad5", "taken": True},
                   {"jump": "0x00520b13", "taken": True}, {"compare": "0x00520b25"},
                   {"jump": "0x00520b2a", "taken": False}, {"compare": "0x00520b2c"},
                   {"jump": "0x00520b2f", "taken": False}, {"compare": "0x00520b35"},
                   {"jump": "0x00520b38", "taken": False}, {"jump": "0x00520b3a", "taken": True}],
        "read": {"size": "0x005211a8", "buffer": "0x005211ad", "reader": "0x005211b0", "call": "0x005211b2"},
        "lookup": {"name": "0x005211b7", "call": "0x005211ba", "target": "0x00524ae0"},
        "offset": "0x19c", "store": "0x005211bf",
        "missing": {
            "test": "0x005211c5", "found": "0x005211c7",
            "edx": {"site": "0x005211cd", "value": 0x118},
            "file": {"site": "0x005211d2", "va": "0x00581894", "text": "\\fr3_demo\\source\\database\\db_car.c"},
            "ebx_zero": "0x005211d7", "first_call": {"site": "0x005211d9", "target": "0x0040a580"},
            "name": "0x005211de", "push_name": "0x005211e1",
            "message": {"site": "0x005211e2", "va": "0x00581934", "text": "Can't find %s car_setup data"},
            "push_message": "0x005211e7", "second_call": {"site": "0x005211e8", "target": "0x0040a640"},
            "pop": "0x005211ed", "next_tag": "0x005211f0"}},
}
# The databases the car references resolve into, which write_databases() parses for cars.json.
CAR_REFERENCE_DATABASES = tuple(dict.fromkeys(entry["database"] for entry in CAR_REFERENCE_STORES.values()))
# The databases the research pages show records of, and the references into them that the pages iterate: the cars
# page and the record pages read CAR_PAGED_REFERENCES. Compare records and the entrance answers compare the engine,
# gearbox and tyre records only (scripts/research_answers.py's SHARED_REFERENCES). No page shows setups yet: the
# CAR_SETUP_TYPE references are in cars.json only.
CAR_PAGED_DATABASES = ("engines", "gearboxes", "tyres", "brakes", "bodies")
CAR_PAGED_REFERENCES = {tag: entry for tag, entry in CAR_REFERENCE_STORES.items()
                        if entry["database"] in CAR_PAGED_DATABASES}
# The engine, gearbox, tyre and brake lookups share one shape (find_tyre_record.asm, find_brake_record.asm, and the
# same code at 0x00522d70 in copy_engine_record.asm and 0x005234b0 in copy_gearbox_record.asm): {offset from the
# routine: bytes}, with DATABASE and COMPARE standing for the `mov eax, [database]` and the call of the string
# compare. It keeps the name in ESI, walks the record list from database + 0x10 through each node's + 0x10, compares
# the payload (node + 0x20, so the name at payload + 0) with the name, ignoring case, and returns the first matching
# payload, or 0. The body lookup has BODY_LOOKUP_SHAPE instead (the name at payload + 1).
LOOKUP_SHAPE = {0x04: "89c6", 0x06: "DATABASE", 0x0b: "8b4810", 0x12: "8d5920", 0x15: "89f2", 0x17: "89d8",
                0x19: "COMPARE", 0x1e: "85c0", 0x20: "740e", 0x22: "8b4910", 0x27: "75e9", 0x29: "31c0", 0x30: "89d8"}
LOOKUP_SIZE = 0x37
# The lookup each referenced database is searched with: its routine, `shape` and `size` (the bytes its export span
# covers), the global where its loader keeps the database (`created`, the store of the database creation result) and
# where that loader reads a record's 0x14-byte name: `payload` advances the node register by 0x20 to the payload, and
# `destination` passes payload + `name_offset` to the string reader (`mov edx, r32` for + 0, `lea edx, [r32 + n]`
# otherwise), which must be the payload offset the shape compares (lookup_compared_offset()). `reader` passes the
# loader's reader handle in EAX: the same `mov eax, esi` or `mov eax, [ebp + n]` as `next_tag`, the reader the
# loader's tag loop head passes to NEXT_TAG_READER, and only the destination or stores to memory may sit between it
# and the call.
CAR_LOOKUPS = {
    "engines": {"routine": "0x00522d70", "database": "0x00597418", "created": "0x00522821", "loader": "engine loader",
                "shape": LOOKUP_SHAPE, "size": LOOKUP_SIZE, "name_offset": 0,
                "next_tag": {"reader": "0x0052284d", "call": "0x0052284f"},
                "name": {"size": "0x00522c0a", "payload": "0x00522c0f", "reader": "0x00522c12",
                         "destination": "0x00522c14", "call": "0x00522c16"}},
    "gearboxes": {"routine": "0x005234b0", "database": "0x00597474", "created": "0x00523251", "loader": "gearbox loader",
                  "shape": LOOKUP_SHAPE, "size": LOOKUP_SIZE, "name_offset": 0,
                  "next_tag": {"reader": "0x00523280", "call": "0x00523282"},
                  "name": {"size": "0x00523405", "payload": "0x0052340a", "reader": "0x0052340d",
                           "destination": "0x0052340f", "call": "0x00523411"}},
    "tyres": {"routine": "0x005240e0", "database": "0x0059747c", "created": "0x00523851", "loader": "tyre loader",
              "shape": LOOKUP_SHAPE, "size": LOOKUP_SIZE, "name_offset": 0,
              "next_tag": {"reader": "0x00523887", "call": "0x0052388a"},
              "name": {"size": "0x005238dc", "payload": "0x005238e1", "reader": "0x005238e4",
                       "destination": "0x005238e7", "call": "0x005238ec"}},
    # BRAKE_LOOKUP and BRAKE_RECORD's database store and name read.
    "brakes": {"routine": BRAKE_LOOKUP["routine"], "database": BRAKE_LOOKUP["database"],
               "created": BRAKE_RECORD["database"]["site"], "loader": "brake loader",
               "shape": LOOKUP_SHAPE, "size": LOOKUP_SIZE, "name_offset": 0,
               "next_tag": {"reader": BRAKE_RECORD["next_tag"]["reader"], "call": BRAKE_RECORD["next_tag"]["call"]},
               "name": {"size": BRAKE_RECORD["name"]["size"], "payload": BRAKE_RECORD["payload_in_edi"],
                        "reader": "0x005208c8", "destination": BRAKE_RECORD["name"]["destination"],
                        "call": BRAKE_RECORD["name"]["call"]}},
    # BODY_LOOKUP and BODY_RECORD's database store and name read: the body loader keeps the payload in ECX and reads
    # the name into payload + 1, where BODY_LOOKUP_SHAPE compares it.
    "bodies": {"routine": BODY_LOOKUP["routine"], "database": BODY_LOOKUP["database"],
               "created": BODY_RECORD["database"]["site"], "loader": "body loader",
               "shape": BODY_LOOKUP_SHAPE, "size": BODY_LOOKUP["span"][1] - BODY_LOOKUP["span"][0],
               "name_offset": BODY_NAME_OFFSET,
               "next_tag": {"reader": BODY_RECORD["next_tag"]["reader"], "call": BODY_RECORD["next_tag"]["call"]},
               "name": {"size": BODY_RECORD["name"]["size"], "payload": BODY_RECORD["payload_in_ecx"],
                        "reader": "0x0051ff88", "destination": BODY_RECORD["name"]["destination"],
                        "call": BODY_RECORD["name"]["call"]}},
    # SETUP_LOOKUP and SETUP_RECORD's database store and name read: the setup loader keeps the payload in EDI and
    # reads the name into payload + 0, where LOOKUP_SHAPE compares it.
    "setups": {"routine": SETUP_LOOKUP["routine"], "database": SETUP_LOOKUP["database"],
               "created": SETUP_RECORD["database"]["site"], "loader": "setup loader",
               "shape": LOOKUP_SHAPE, "size": LOOKUP_SIZE, "name_offset": 0,
               "next_tag": {"reader": SETUP_RECORD["next_tag"]["reader"], "call": SETUP_RECORD["next_tag"]["call"]},
               "name": {"size": SETUP_RECORD["name"]["size"], "payload": SETUP_RECORD["payload_in_edi"],
                        "reader": "0x005244af", "destination": SETUP_RECORD["name"]["destination"],
                        "call": SETUP_RECORD["name"]["call"]}},
}
# How many distinct records the 55 demo cars reference through each tag.
CAR_REFERENCE_TARGETS = {"CAR_ENGINE_TYPE": 52, "CAR_FRONT_TYRE_TYPE": 53, "CAR_GEARBOX_TYPE": 14, "CAR_BACK_TYRE_TYPE": 53,
                         "CAR_BRAKE_TYPE": 12, "CAR_BODY_TYPE": 55, "CAR_SETUP_TYPE": 55}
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


# Fr3BodyAerofoilAddress is the header's uint32_t for the address of an Fr3BodyAerofoil in the demo's 32-bit memory.
LAYOUT_MEMBER = re.compile(r"\b(char|uint8_t|uint32_t|float|Fr3BodyAerofoilAddress) (\w+)(?:\[(\d+)\])?;")
LAYOUT_SIZES = {"char": 1, "uint8_t": 1, "uint32_t": 4, "float": 4, "Fr3BodyAerofoilAddress": 4}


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


def lookup_shape_problems(checks, where, routine, database, shape=LOOKUP_SHAPE):
    """Check every `shape` site (LOOKUP_SHAPE by default) of the lookup at routine (a VA) over the database global at
    database (a VA)."""
    for relative, expected in shape.items():
        va = f"0x{routine + relative:08x}"
        if expected == "DATABASE":
            expected = "a1" + database.to_bytes(4, "little").hex()
        elif expected == "COMPARE":
            expected = call_bytes(routine + relative, STRING_COMPARE)
        checks.exact(f"{where} + 0x{relative:02x}", va, expected, where)


def lookup_compared_offset(shape):
    """Return the payload offset of the name a lookup shape compares, decoded from its bytes, or None.

    The walk keeps the node in ECX and passes the record's name to the string compare (COMPARE) in EAX. Before the
    compare EAX is set either by `lea eax, [ecx + d]` or by `mov eax, r32` from a register an `lea r32, [ecx + d]` set;
    the payload is node + 0x20, so the name compared is at payload + d - 0x20. Any other write to EAX leaves it unknown.
    """
    known = {}
    for relative in sorted(shape):
        raw = shape[relative]
        if raw == "COMPARE":
            return known["eax"] - 0x20 if "eax" in known else None
        if raw == "DATABASE":
            known.pop("eax", None)
            continue
        decoded = memory_operand(raw)
        data = bytes.fromhex(raw)
        if decoded and decoded["kind"] == "lea" and decoded["base"] == "ecx":
            known[decoded["register"]] = decoded["disp"]
        elif len(data) == 2 and data[0] == 0x89 and data[1] >> 6 == 3:
            # mov r32, r32 (89 /r): ModRM.rm is the destination, ModRM.reg the source.
            source, destination = REGISTERS[(data[1] >> 3) & 7], REGISTERS[data[1] & 7]
            if source in known:
                known[destination] = known[source]
            else:
                known.pop(destination, None)
        elif decoded and decoded["kind"] in ("load", "lea"):
            known.pop(decoded["register"], None)
    return None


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


def body_dispatched(dispatch_only=None, lists=None, aerofoil=None):
    """{tag: dispatch map} for every body tag whose handler builds a list element: BODY_DISPATCH_ONLY's,
    BODY_LIST_ELEMENTS's and BODY_AEROFOIL_ELEMENT's, each with the dispatch keys (compare, selecting jump, handler,
    reader counts, record writes) the dispatch checks read."""
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    dispatched = {**(BODY_DISPATCH_ONLY if dispatch_only is None else dispatch_only), **lists}
    if aerofoil:
        dispatched[aerofoil["tag"]] = aerofoil
    return dispatched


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


def parse_bodies(text, known_tags, stores=None, dispatch_only=None, lists=None, aerofoil=None):
    """Return BODYDATA.DAT's records in file order.

    The grammar is parse()'s for :TYPE records, comments, :INHERIT_TYPE and :END, with these differences:
      * Every tag but :TYPE, :INHERIT_TYPE and :END must be one the body loader dispatches: a BODY_FIELD_STORES tag,
        kept once per record in `fields`, a BODY_LIST_ELEMENTS tag or a BODY_DISPATCH_ONLY tag. A registered tag that
        reaches the loader's
        default branch (`:POSITION` outside a block, say) is refused rather than dropped.
      * A BODY_FIELD_STORES tag needs exactly as many values as its handler reads (body_value_count()): numbers, or
        one name of letters, digits and underscores that fits the 0x14-byte read for OBJECT_3D_SHAPE. BUMPER_HEIGHT's
        first value may end in a comma (`0.42, 0.42`); its tokens are also kept as `written`. A second declaration
        of one in the same record is refused.
      * The BODY_LIST_ELEMENTS tags, MASS and COLLISION_SPHERE, may repeat. Each line is kept, in file order, in the
        record's `repeated` lists: MASS as one word and four numbers, COLLISION_SPHERE as four numbers, as many as
        their handlers read, with the tokens as `written`. The MASS word is kept as written;
        resolve_body_lists() resolves it.
      * :AEROFOIL (BODY_AEROFOIL_ELEMENT's tag) takes no values and opens a block that must hold exactly
        AEROFOIL_BLOCK: an indented `:TYPE <WORD>` and four `:POSITION` lines of three numbers, whose tokens are also
        kept as `written`. That :TYPE does not start a record. Each block is kept in `aerofoils` as its line and its
        declarations. A block cut short by another tag, :END or the end of the file is refused.
      * A line that does not start with a tag is refused.
    A DIMENSIONS declaration whose three values are all zero makes the loader call BODY_DIMENSIONS_HELPER on the
    record's COLLISION_SPHERE list as it stands then: the lines above it in the record, in loader (file) order. The
    field gets body_derived_dimensions() of those lines beside its declared zeros: `recomputed_by`, the `derived`
    values (and `derived_bits`) the helper stores at + 0x4c, + 0x50 and + 0x54, `derived_58` (0), its `derived_flag`
    and the lines it walked (`derived_from`).
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    dispatch_only = BODY_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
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
            declaration = {"tag": tag, "line": line, "values": parsed}
            if kind == "numbers":
                declaration["written"] = list(values)
            block["declarations"].append(declaration)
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
                      "repeated": {tag: [] for tag in sorted(lists)}, "aerofoils": []}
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
        if tag == aerofoil.get("tag"):
            if values:
                raise TextDatabaseError(line, ":AEROFOIL takes no inline values")
            block = {"line": line, "declarations": []}
            record["aerofoils"].append(block)
            continue
        if tag in lists or tag in dispatch_only:
            words, numbers = body_dispatch_counts((lists if tag in lists else dispatch_only)[tag])
            if (len(values) != words + numbers or not all(WORD.match(token) for token in values[:words])):
                raise TextDatabaseError(line, f":{tag} needs {words} word{'s' if words != 1 else ''} and {numbers} "
                                              f"numbers, as the body loader reads them")
            parsed = values[:words] + [number(token, line) for token in values[words:]]
            if tag not in lists:
                raise TextDatabaseError(line, f":{tag} has no list in BODY_LIST_ELEMENTS to keep it in")
            record["repeated"][tag].append({"line": line, "values": parsed, "written": list(values)})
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
            if tag == "DIMENSIONS" and body_zero_dimensions(field["values"]):
                field.update(body_derived_dimensions(record["repeated"].get("COLLISION_SPHERE", [])))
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
    """One effective body field: where its value comes from, or that nobody declares it (zero-filled). A DIMENSIONS
    field whose source declared all zeros keeps that declaration's BODY_DERIVED_KEYS: the copy moves the values the
    helper stored in the source record."""
    stores = BODY_FIELD_STORES if stores is None else stores
    entry = scalar_field(tag, origin, chain, stores)
    if tag == "DIMENSIONS" and origin is not None and body_zero_dimensions(origin["values"]):
        entry["recomputed_by"] = BODY_DIMENSIONS_ROUTINE
        entry.update({key: origin[key] for key in BODY_DERIVED_KEYS if key in origin})
    return entry


def body_origin(name, field):
    """Where a body declaration comes from, as effective_body_fields() and body_fields_by_recursion() carry it."""
    origin = {"source": name, "source_line": field["line"], "values": field["values"], "path": [name]}
    origin.update({key: field[key] for key in BODY_DERIVED_KEYS if key in field})
    return origin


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
    zeros carries `recomputed_by`, the routine that rewrites it from the record's COLLISION_SPHERE list, and the
    values it stored there (body_derived_dimensions(), from the declaring record's lines above it). The list tags
    (BODY_LIST_TAGS) whose elements are not mapped (neither BODY_LIST_ELEMENTS nor BODY_AEROFOIL_ELEMENT) are listed
    under `unresolved`: none is left. resolve_body_lists() gives the mapped ones.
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
                current[tag] = body_origin(name, field)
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
                         "kept": kept, "warnings": warnings,
                         "unresolved": [tag for tag in BODY_LIST_TAGS
                                        if tag not in BODY_LIST_ELEMENTS and tag != BODY_AEROFOIL_ELEMENT["tag"]]}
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
        mine = own and body_origin(name, own)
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


def body_evidence_problems(evidence, tag_ids, stores=None, dispatch_only=None, record=None, dispatch=None, copy=None,
                           lists=None, aerofoil=None):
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
      * each BODY_DISPATCH_ONLY and BODY_LIST_ELEMENTS tag: its compare, its selecting jump (a jg or jne whose claim
        names it), its listed reader calls and each record write after a record load (body_list_evidence_problems()
        checks the list elements themselves);
      * INHERIT_TYPE: its compare and jg, the parent name read and lookup, the parent kept in ECX and passed in EDX,
        the record passed in EAX, the copy call, the parent stored at record + 0x18 and the jump back; the lookup's
        BODY_LOOKUP_SHAPE;
      * the copy (body_copy_problems());
      * the DIMENSIONS helper's record in EBX, its + 0x28 read and its four stores, and nothing else stored through
        EBX; the string copy's STRING_COPY_SHAPE; each reader's EDX save and restores.
    Every byte-checked store through a register other than EBP or ESP in the loader must be mapped.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    dispatch_only = body_dispatched(dispatch_only, lists, aerofoil)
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

    body_copy_problems(checks, copy, stores, BODY_AEROFOIL_COPY if aerofoil != {} else None)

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
    mapped |= {va_int(va) for va in body_list_element_writes(lists)}
    mapped |= set(body_aerofoil_loader_writes(aerofoil)) if aerofoil != {} else set()
    for va, raw in sorted(checks.by_va.items()):
        decoded = body_operand(raw)
        if (BODY_LOADER_SPAN[0] <= va < BODY_LOADER_SPAN[1] and decoded and decoded["kind"] == "store"
                and decoded["base"] not in ("ebp", "esp") and va not in mapped):
            problems.append(f"byte-checked body loader store at 0x{va:08x} ({raw}) is in no mapped tag")
    return problems


def body_copy_problems(checks, copy, stores, aerofoil_copy=None):
    """Check BODY_COPY's sites in the copy span: saves, kept arguments, `list`, `moves`, `block`, `factors` and `shape`,
    each parent or record load from its stack slot; that the copy stores nothing else but aerofoil_copy's stores into
    the elements it copies (BODY_AEROFOIL_COPY, which body_aerofoil_evidence_problems() checks); and that the bytes it
    writes are the bytes the copied tags store plus BODY_COPIED_ONLY and BODY_RECORD's + 0x70, past the name and inside
    the record."""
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
    if aerofoil_copy:
        writes |= {va_int(move["store"]) for move in aerofoil_copy["moves"].values()}
        writes.add(va_int(aerofoil_copy["link"]["next_store"]))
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


# Any write to memory through a register: [reg] or [reg +/- n], including string moves through es:[edi]. Capstone
# writes a displacement below 10 in decimal.
BODY_WRITE = re.compile(r"(?:rep\w* )?(?:mov|movs[bwd]|stos[bwd]|fstp?|fistp?|fbstp|inc|dec|add|sub|and|or|xor|neg|not|"
                        r"shl|shr) (byte|word|dword|qword) ptr (?:es:)?\[(eax|ebx|ecx|edx|esi|edi|ebp|esp)"
                        r"(?: ([+-]) (0x[0-9a-f]+|[0-9]))?\](?:, .*)?")
REGISTER_WRITE = re.compile(r"(?:mov|lea|add|sub|xor|or|and|imul|inc|dec|pop|shr|shl|not|neg|movzx|movsx|xchg) "
                            r"(e[a-d]x|e[sd]i|e[bs]p|[a-d][lh])(?:,|\Z)")


def body_writes(lines, reached):
    """Return {va: (width, base, offset)} for each write through a register other than EBP and ESP among reached."""
    writes = {}
    for va, text in lines:
        match = BODY_WRITE.fullmatch(text) if va in reached else None
        if match and match[2] not in ("ebp", "esp"):
            writes[va] = (match[1], match[2], int(match[4], 0) * (-1 if match[3] == "-" else 1) if match[4] else 0)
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


def capstone_memory(base, disp):
    """A dword memory operand as capstone writes it: `dword ptr [ebp - 0x2c]`, `[edx + 4]`, `[edx]`."""
    if not disp:
        return f"dword ptr [{base}]"
    shown = f"0x{abs(disp):x}" if abs(disp) > 9 else str(abs(disp))
    return f"dword ptr [{base} {'-' if disp < 0 else '+'} {shown}]"


def body_dimensions_offsets(lists=None):
    """{COLLISION_SPHERE element field: offset} for the fields the DIMENSIONS helper reads, with `next`."""
    entry = (BODY_LIST_ELEMENTS if lists is None else lists)["COLLISION_SPHERE"]
    offsets = {store["field"]: int(offset, 16) for offset, store in entry["stores"].items()
               if store["reader"] != "constant"}
    offsets["next"] = int(entry["link"]["next"]["offset"], 16)
    return offsets


def body_dimensions_program(helper=None, lists=None):
    """Return {va: instruction text} for every BODY_DIMENSIONS_HELPER site, rendered from the map as capstone writes it
    (operands from `slots`, the element offsets from BODY_LIST_ELEMENTS's COLLISION_SPHERE stores, and each branch
    target the mapped site the map says it reaches)."""
    helper = BODY_DIMENSIONS_HELPER if helper is None else helper
    offsets = body_dimensions_offsets(lists)
    slot = {name: capstone_memory("ebp", disp) for name, disp in helper["slots"].items()}
    element = {name: capstone_memory("edx", disp) for name, disp in offsets.items()}
    program = {}

    def put(va, text):
        if va_int(va) in program:
            raise ValueError(f"BODY_DIMENSIONS_HELPER maps {va} twice")
        program[va_int(va)] = text

    frame = helper["frame"]
    for va, register in frame["saves"]:
        put(va, f"push {register}")
    put(frame["base"], "mov ebp, esp")
    put(frame["reserve"]["site"], f"sub esp, 0x{frame['reserve']['bytes']:x}")
    put(helper["record_in_ebx"], "mov ebx, eax")
    zero = helper["zero"]
    put(zero["site"], f"xor {zero['register']}, {zero['register']}")
    for va, name in zero["stores"]:
        put(va, f"mov {slot[name]}, {zero['register']}")
    put(helper["list"]["site"], f"mov edx, {capstone_memory('eax', int(helper['list']['offset'], 16))}")
    flag = helper["flag"]
    put(flag["set"], f"mov {flag['register']}, 1")
    put(helper["list"]["test"], "test edx, edx")
    put(helper["list"]["empty_jump"], f"je 0x{va_int(helper['mirror']['test']):x}")
    spill = capstone_memory("ebp", flag["slot"])
    put(flag["load"], f"mov eax, {element['first']}")
    put(flag["spill"], f"mov {spill}, eax")
    put(flag["zero"], "fldz")
    put(flag["compare"], f"fcomp {spill}")
    put(flag["status"], "fnstsw ax")
    put(flag["flags"], "sahf")
    put(flag["keep"], f"jbe 0x{va_int(helper['bounds'][0]['load']):x}")
    put(flag["clear"], f"xor {flag['register']}, {flag['register']}")
    bounds = helper["bounds"]
    for index, bound in enumerate(bounds):
        after = bounds[index + 1]["load"] if index + 1 < len(bounds) else helper["next"]["load"]
        scratch = capstone_memory("ebp", bound["scratch"])
        bound_slot = slot[f"{bound['value']}_{bound['side']}"]
        put(bound["load"], f"fld {spill if bound.get('from_spill') else element[bound['value']]}")
        put(bound["op"], f"{'fsub' if bound['side'] == 'lower' else 'fadd'} {element[helper['spread']]}")
        put(bound["keep"], f"fst {scratch}")
        put(bound["compare"], f"fcomp {bound_slot}")
        put(bound["status"], "fnstsw ax")
        put(bound["flags"], "sahf")
        put(bound["skip"], f"{'jae' if bound['side'] == 'lower' else 'jbe'} 0x{va_int(after):x}")
        put(bound["copy_load"], f"mov eax, {scratch}")
        put(bound["copy_store"], f"mov {bound_slot}, eax")
    step = helper["next"]
    put(step["load"], f"mov edx, {element['next']}")
    put(step["test"], "test edx, edx")
    put(step["repeat"], f"jne 0x{va_int(flag['load']):x}")
    mirror = helper["mirror"]
    put(mirror["test"], f"test {flag['register']}, {flag['register']}")
    put(mirror["skip"], f"je 0x{va_int(helper['result']['loads'][0][0]):x}")
    put(mirror["load"], f"fld {slot['first_upper']}")
    put(mirror["negate"], "fchs")
    put(mirror["store"], f"fstp {slot['first_lower']}")
    result = helper["result"]
    for va, name in result["loads"]:
        put(va, f"fld {slot[name]}")
    for va, kind, operand in result["steps"]:
        if kind == "fxch":
            put(va, f"fxch st({operand})")
        elif kind == "fsub":
            put(va, f"fsub {slot[operand]}")
        elif kind == "fstp":
            put(va, f"fstp {capstone_memory('ebp', operand)}")
        elif kind == "reload":
            put(va, f"mov eax, {capstone_memory('ebp', operand)}")
        else:
            raise ValueError(f"BODY_DIMENSIONS_HELPER's result step at {va} has an unknown kind {kind!r}")
    for offset, va in helper["stores"].items():
        put(va, f"mov {capstone_memory('ebx', int(offset, 16))}, {0 if offset == '0x58' else 'eax'}")
    put(frame["release"], "mov esp, ebp")
    for va, register in frame["restores"]:
        put(va, f"pop {register}")
    put(frame["ret"], "ret")
    return program


def body_dimensions_result_problems(helper=None):
    """Evaluate the map's `result` sequence on the x87 stack by name and check that each of + 0x4c, + 0x50 and + 0x54
    gets its value's upper bound minus its lower bound, as `values` says, and + 0x58 the 0."""
    helper = BODY_DIMENSIONS_HELPER if helper is None else helper
    result = helper["result"]
    events = [(va_int(va), "load", name) for va, name in result["loads"]]
    events += [(va_int(va), kind, operand) for va, kind, operand in result["steps"]]
    events += [(va_int(va), "store", offset) for offset, va in helper["stores"].items()]
    stack, frame, eax, stored = [], {}, None, {}
    try:
        for _, kind, operand in sorted(events):
            if kind == "load":
                stack.insert(0, (operand,))
            elif kind == "fxch":
                stack[0], stack[operand] = stack[operand], stack[0]
            elif kind == "fsub":
                stack[0] = stack[0] + ("-", operand)
            elif kind == "fstp":
                frame[operand] = stack.pop(0)
            elif kind == "reload":
                eax = frame[operand]
            else:
                stored[operand] = 0 if operand == "0x58" else eax
    except (IndexError, KeyError) as error:
        return [f"the DIMENSIONS helper's result sequence does not evaluate: {error!r}"]
    expected = {offset: (f"{value}_upper", "-", f"{value}_lower") for offset, value in result["values"].items()}
    expected["0x58"] = 0
    problems = []
    if stored != expected:
        problems.append(f"the DIMENSIONS helper's result sequence stores {stored}, the map says {expected}")
    if stack:
        problems.append(f"the DIMENSIONS helper's result sequence leaves {len(stack)} values on the x87 stack")
    return problems


DIMENSIONS_MEMORY = re.compile(r"dword ptr \[(\w+)(?: ([+-]) (0x[0-9a-f]+|\d+))?\]")
DIMENSIONS_BRANCH = re.compile(r"(j\w+) 0x([0-9a-f]+)")


def body_dimensions_reached(lines, start):
    """The VAs reached from start through the committed lines: fall through, take every branch, stop at ret."""
    order = [va for va, _ in lines]
    text = dict(lines)
    reached, pending = set(), [start]
    while pending:
        va = pending.pop()
        if va in reached or va not in text:
            continue
        reached.add(va)
        branch = DIMENSIONS_BRANCH.fullmatch(text[va])
        if branch:
            pending.append(int(branch[2], 16))
        if text[va] != "ret" and not (branch and branch[1] == "jmp") and order.index(va) + 1 < len(order):
            pending.append(order[order.index(va) + 1])
    return reached


def body_dimensions_helper_problems(lines, evidence=None, helper=None, lists=None):
    """List every way the committed derive_body_dimensions.asm (lines, asm_lines()) and field-evidence.json disagree
    with BODY_DIMENSIONS_HELPER.

    Walks every instruction reachable from the entry, following both sides of each branch: each must be a mapped site
    whose text is what body_dimensions_program() renders, so a changed offset, a swapped jae/jbe or an extra
    instruction is refused. Independently of the rendering, it refuses any call, any write through a register that is
    not one of the four mapped stores through EBX, any read through EDX of an element offset the map does not read, any
    access through EAX but the + 0x28 list head, and any EBP slot outside the map. Every mapped site must be reached
    and byte-checked in field-evidence.json, with as many bytes as the instruction runs to the next one, and every
    byte-checked site in the span must be mapped. The `result` sequence must leave each value's upper minus lower
    bound at its offset (body_dimensions_result_problems()), and `bounds` must cover each value's lower and upper bound
    once.
    """
    helper = BODY_DIMENSIONS_HELPER if helper is None else helper
    evidence = load_field_evidence() if evidence is None else evidence
    problems = []
    try:
        program = body_dimensions_program(helper, lists)
    except (KeyError, ValueError) as error:
        return [f"BODY_DIMENSIONS_HELPER does not render: {error}"]
    offsets = body_dimensions_offsets(lists)
    pairs = sorted((bound["value"], bound["side"]) for bound in helper["bounds"])
    if pairs != sorted((value, side) for value in ("first", "second", "third") for side in ("lower", "upper")):
        problems.append(f"the DIMENSIONS helper's bounds are {pairs}, not each value's lower and upper bound once")
    if int(helper["list"]["offset"], 16) != int(BODY_LIST_ELEMENTS["COLLISION_SPHERE"]["link"]["record_offset"], 16):
        problems.append("the DIMENSIONS helper's list is not the record's COLLISION_SPHERE list")
    problems += body_dimensions_result_problems(helper)
    text = dict(lines)
    start, end = helper["span"]
    reached = body_dimensions_reached(lines, start)
    for va in sorted(reached):
        if va not in program:
            problems.append(f"the DIMENSIONS helper reaches 0x{va:08x} ({text[va]}), which is not a mapped site")
        elif text[va] != program[va]:
            problems.append(f"the DIMENSIONS helper has {text[va]!r} at 0x{va:08x}, the map says {program[va]!r}")
    for va in sorted(set(program) - reached):
        problems.append(f"the DIMENSIONS helper's mapped site 0x{va:08x} ({program[va]}) is not reached from its entry")
    read = {offsets[name] for name in ("first", "second", "third", helper["spread"], "next")}
    stores = {(int(offset, 16), va_int(va)) for offset, va in helper["stores"].items()}
    frame = set(helper["slots"].values()) | {helper["flag"]["slot"]} | {bound["scratch"] for bound in helper["bounds"]}
    frame |= {operand for _, kind, operand in helper["result"]["steps"] if kind in ("fstp", "reload")}
    for va in sorted(reached):
        line = text[va]
        if is_call_text(line):
            problems.append(f"the DIMENSIONS helper calls at 0x{va:08x} ({line})")
        match = DIMENSIONS_MEMORY.search(line)
        if not match:
            continue
        base, disp = match[1], (int(match[3], 0) * (-1 if match[2] == "-" else 1) if match[3] else 0)
        written = BODY_WRITE.fullmatch(line) is not None
        if base == "ebx" and (not written or (disp, va) not in stores):
            problems.append(f"the DIMENSIONS helper accesses the record at 0x{va:08x} ({line}), which is not one of "
                            "its mapped stores")
        elif base == "edx" and (written or disp not in read):
            problems.append(f"the DIMENSIONS helper {'writes' if written else 'reads'} element + 0x{disp:02x} at "
                            f"0x{va:08x} ({line}), which the map does not read")
        elif base == "eax" and (written or va != va_int(helper["list"]["site"])):
            problems.append(f"the DIMENSIONS helper accesses [eax] at 0x{va:08x} ({line}), not the list head")
        elif base == "ebp" and disp not in frame:
            problems.append(f"the DIMENSIONS helper uses the stack slot at 0x{va:08x} ({line}), which the map does "
                            "not name")
        elif base not in ("ebx", "edx", "eax", "ebp"):
            problems.append(f"the DIMENSIONS helper accesses memory through {base} at 0x{va:08x} ({line})")
    by_va = {site["va"]: site["bytes"] for site in evidence}
    order = sorted(program)
    for index, va in enumerate(order):
        size = (order[index + 1] if index + 1 < len(order) else end) - va
        if va not in by_va:
            problems.append(f"the DIMENSIONS helper's site 0x{va:08x} ({program[va]}) is not byte-checked")
        elif len(by_va[va]) // 2 != size:
            problems.append(f"the DIMENSIONS helper's byte-checked site 0x{va:08x} has {len(by_va[va]) // 2} bytes, "
                            f"its instruction {size}")
    for va in sorted(set(by_va) - set(program)):
        if start <= va < end:
            problems.append(f"byte-checked DIMENSIONS helper site 0x{va:08x} is not in BODY_DIMENSIONS_HELPER")
    return problems


def x87_round(value, bits):
    """Round an exact rational to `bits` significant bits, ties to even, with the x87's wide exponent range."""
    if value == 0:
        return Fraction(0)
    magnitude = abs(value)
    exponent = magnitude.numerator.bit_length() - magnitude.denominator.bit_length()
    if Fraction(2) ** exponent > magnitude:
        exponent -= 1
    scaled = magnitude * Fraction(2) ** (bits - 1 - exponent)
    mantissa, remainder = divmod(scaled.numerator, scaled.denominator)
    if 2 * remainder > scaled.denominator or (2 * remainder == scaled.denominator and mantissa % 2):
        mantissa += 1
    rounded = mantissa / Fraction(2) ** (bits - 1 - exponent)
    return -rounded if value < 0 else rounded


# x87 precision control: the significand bits each arithmetic result is rounded to (PC = 00, 10 and 11).
X87_PRECISIONS = (24, 53, 64)
DIMENSIONS_RECORD, DIMENSIONS_ELEMENTS, DIMENSIONS_STACK = 0x1000, 0x2000, 0x8000


def run_body_dimensions_helper(lines, spheres, precision=64, start=None, limit=100_000):
    """Execute the committed derive_body_dimensions.asm (lines, asm_lines()) on a record whose + 0x28 list holds
    spheres, each a COLLISION_SPHERE line's four numbers as float32 bits in loader order, and return {record offset:
    dword} for every dword it writes in the record.

    A small interpreter for exactly the instructions the routine uses: x87 values are kept as exact rationals with
    their sign of zero, every fadd and fsub result is rounded to `precision` bits (X87_PRECISIONS) with the x87's
    exponent range, fld of a float32 is exact, and fst and fstp round to float32 with float32_nearest(). Comparisons
    see the unrounded register value. Any other instruction, a non-finite value or a run past `limit` raises
    ValueError. It shares no code with derive_body_dimensions(): it is the routine's own instructions, run.
    """
    text = dict(lines)
    order = sorted(text)
    regs = {"eax": DIMENSIONS_RECORD, "ebx": 0, "ecx": 0, "edx": 0, "ebp": 0, "esp": DIMENSIONS_STACK}
    memory = {DIMENSIONS_RECORD + 0x28: DIMENSIONS_ELEMENTS if spheres else 0}
    for index, values in enumerate(spheres):
        address = DIMENSIONS_ELEMENTS + 0x18 * index
        for offset, bits in zip((0x00, 0x04, 0x08, 0x10), values, strict=True):
            memory[address + offset] = bits
        memory[address + 0x14] = address + 0x18 if index + 1 < len(spheres) else 0
    fpu, flags, written, status = [], {"zf": False, "cf": False}, {}, 0

    def address(operand):
        match = DIMENSIONS_MEMORY.fullmatch(operand)
        if not match:
            raise ValueError(f"unsupported operand {operand!r}")
        disp = int(match[3], 0) * (-1 if match[2] == "-" else 1) if match[3] else 0
        return (regs[match[1]] + disp) & 0xffffffff

    def load(bits):
        return (float32_exact(bits), bits == 0x80000000)

    def store(value):
        exact, negative_zero = value
        return (0x80000000 if negative_zero else 0) if exact == 0 else float32_nearest(exact)

    def add(a, b):
        exact = a[0] + b[0]
        if exact == 0:
            return (Fraction(0), a[0] == 0 and b[0] == 0 and a[1] and b[1])
        return (x87_round(exact, precision), False)

    def negate(a):
        return (-a[0], not a[1] if a[0] == 0 else False)

    def value(operand):
        return regs[operand] if operand in regs else int(operand, 0)

    va = order[0] if start is None else start
    for _ in range(limit):
        mnemonic, _, rest = text[va].partition(" ")
        operands = rest.split(", ") if rest else []
        following = order[order.index(va) + 1] if order.index(va) + 1 < len(order) else None
        jump = None
        if mnemonic == "push":
            regs["esp"] -= 4
            memory[regs["esp"]] = regs[operands[0]]
        elif mnemonic == "pop":
            regs[operands[0]] = memory.get(regs["esp"], 0)
            regs["esp"] += 4
        elif mnemonic == "ret":
            if regs["esp"] != DIMENSIONS_STACK:
                raise ValueError("the routine returns with an unbalanced stack")
            return written
        elif mnemonic in ("mov", "sub", "xor", "test"):
            target, source = operands
            if mnemonic == "mov" and target.startswith("dword ptr"):
                at = address(target)
                memory[at] = value(source)
                if DIMENSIONS_RECORD <= at < DIMENSIONS_RECORD + BODY_RECORD_SIZE:
                    written[at - DIMENSIONS_RECORD] = memory[at]
            elif mnemonic == "mov":
                regs[target] = memory.get(address(source), 0) if source.startswith("dword ptr") else value(source)
            elif mnemonic == "sub":
                regs[target] = (regs[target] - value(source)) & 0xffffffff
            elif mnemonic == "xor":
                regs[target] ^= value(source)
            else:
                flags.update(zf=(regs[target] & value(source)) == 0, cf=False)
        elif mnemonic == "fldz":
            fpu.insert(0, (Fraction(0), False))
        elif mnemonic == "fld":
            fpu.insert(0, load(memory.get(address(operands[0]), 0)))
        elif mnemonic in ("fadd", "fsub"):
            operand = load(memory.get(address(operands[0]), 0))
            fpu[0] = add(fpu[0], operand if mnemonic == "fadd" else negate(operand))
        elif mnemonic in ("fst", "fstp"):
            memory[address(operands[0])] = store(fpu[0])
            if mnemonic == "fstp":
                fpu.pop(0)
        elif mnemonic == "fcomp":
            right = load(memory.get(address(operands[0]), 0))[0]
            left = fpu.pop(0)[0]
            status = (left < right) << 8 | (left == right) << 14  # C0 and C3; C2 stays 0 for ordered values
        elif mnemonic == "fnstsw" and operands == ["ax"]:
            regs["eax"] = (regs["eax"] & 0xffff0000) | status
        elif mnemonic == "sahf":
            flags.update(cf=bool(regs["eax"] >> 8 & 1), zf=bool(regs["eax"] >> 14 & 1))
        elif mnemonic == "fchs":
            fpu[0] = negate(fpu[0])
        elif mnemonic == "fxch":
            index = int(operands[0][3:-1])
            fpu[0], fpu[index] = fpu[index], fpu[0]
        elif mnemonic in ("je", "jne", "jae", "jbe", "jmp"):
            taken = {"je": flags["zf"], "jne": not flags["zf"], "jae": not flags["cf"],
                     "jbe": flags["cf"] or flags["zf"], "jmp": True}[mnemonic]
            jump = int(operands[0], 16) if taken else None
        else:
            raise ValueError(f"unsupported instruction at 0x{va:08x}: {text[va]}")
        if jump is None and following is None:
            raise ValueError("the routine runs past its export")
        va = jump if jump is not None else following
    raise ValueError(f"the routine did not return within {limit} instructions")


def body_dimensions_spheres(items, exact=False):
    """A COLLISION_SPHERE list's lines (parse_bodies()'s `repeated` items, in loader order) as the float32 bits the
    loader stores for their four numbers: from each value through struct, or with exact=True from the written
    decimal with float32_nearest()."""
    if exact:
        return [tuple(float32_nearest(Fraction(token)) for token in item["written"]) for item in items]
    return [tuple(float32_bits(number) for number in item["values"]) for item in items]


def derive_body_dimensions(items):
    """What 0x005206f0 stores at + 0x4c, + 0x50 and + 0x54 for a record whose COLLISION_SPHERE list holds items (in
    loader order, which is file order), and its flag: return ([three float32 bits], flag).

    Each number is the float32 the loader stored. Every bound starts at 0 and the flag at 1. For each line, the flag is
    cleared when its first number is below 0; then for its first, second and third numbers, the number minus the
    fourth number replaces the lower bound when it is below it, and the number plus the fourth replaces the upper bound
    when it is above it (each compare sees the unrounded result, each stored bound is its float32). If the flag is
    still set, the first lower bound becomes the negated first upper bound. Each result is the float32 of upper minus
    lower. A sum or difference of two float32 values is computed exactly enough in a double that comparing it and
    rounding it to float32 give what the x87 gives at any precision control (run_body_dimensions_helper() checks this
    against the routine's instructions). A result beyond float32 raises ValueError.
    """
    def f32(value):
        try:
            return float32_value(float32_bits(value))
        except OverflowError as error:
            raise ValueError(f"a DIMENSIONS bound {value!r} is beyond float32") from error

    lower, upper, flag = [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 1
    for bits in body_dimensions_spheres(items):
        numbers = [float32_value(value) for value in bits]
        if numbers[0] < 0:
            flag = 0
        for axis in range(3):
            low, high = numbers[axis] - numbers[3], numbers[axis] + numbers[3]
            if not low >= lower[axis]:
                lower[axis] = f32(low)
            if high > upper[axis]:
                upper[axis] = f32(high)
    if flag:
        lower[0] = -upper[0]
    return [float32_bits(f32(upper[axis] - lower[axis])) for axis in range(3)], flag


def body_derived_dimensions(items):
    """The `derived` keys a zero DIMENSIONS declaration gets: the helper, the three float32 values and bits it stores,
    the 0 it stores at + 0x58, its flag and the COLLISION_SPHERE lines it walked, in loader order."""
    bits, flag = derive_body_dimensions(items)
    return {"recomputed_by": BODY_DIMENSIONS_ROUTINE, "derived": [float32_value(value) for value in bits],
            "derived_bits": [f"0x{value:08x}" for value in bits], "derived_58": 0, "derived_flag": flag,
            "derived_from": [item["line"] for item in items]}


BODY_DERIVED_KEYS = ("recomputed_by", "derived", "derived_bits", "derived_58", "derived_flag", "derived_from")


def check_body_dimensions(records, lines=None, precisions=X87_PRECISIONS):
    """Run the committed routine (run_body_dimensions_helper()) on the written decimals of every record's
    COLLISION_SPHERE lines before its zero DIMENSIONS, at each x87 precision, and require the bits parse_bodies()
    gave; return the names of the records checked."""
    lines = load_body_helper_lines() if lines is None else lines
    checked = []
    for record in records:
        field = record["fields"].get("DIMENSIONS")
        if field is None or "derived" not in field:
            continue
        items = [item for item in record["repeated"]["COLLISION_SPHERE"] if item["line"] in field["derived_from"]]
        expected = {0x4c + 4 * axis: int(bits, 16) for axis, bits in enumerate(field["derived_bits"])}
        expected[0x58] = field["derived_58"]
        for precision in precisions:
            found = run_body_dimensions_helper(lines, body_dimensions_spheres(items, exact=True), precision)
            require(found == expected, f"Body DIMENSIONS derived for {record['type']} disagree with 0x005206f0 run at "
                                       f"{precision} bits: {({hex(k): hex(v) for k, v in found.items()})}")
        checked.append(record["type"])
    return checked


def body_dispatch_problems(lines, tag_ids, stores=None, dispatch_only=None, record=None, dispatch=None, copy=None,
                           helper_lines=None, lists=None, aerofoil=None):
    """List every way the body loader's committed disassembly disagrees with the body maps.

    Follows the compare tree from BODY_DISPATCH's head for every registry ID in tag_ids and for the record-creating and
    closing IDs. A BODY_FIELD_STORES tag must reach a handler whose last compare is its own, whose reader calls are
    exactly its mapped reads, and whose writes are exactly its mapped stores, each through a register that holds the
    record (holds_record()); OBJECT_3D_SHAPE writes only through the string copy call. A BODY_DISPATCH_ONLY tag must
    reach its handler, call each reader as often as mapped and write the record exactly at its record_writes; so must a
    BODY_LIST_ELEMENTS tag, whose element writes body_list_dispatch_problems() checks.
    INHERIT_TYPE must call the copy and write only the parent store; the record-creating branch only `initial`;
    every other registry ID must reach the default branch. Every write through a register in the loader must be a
    mapped site or lie in a BODY_DISPATCH_ONLY handler. In the DIMENSIONS helper (helper_lines, by default the
    committed export), EBX is set only to the record, and every write through a register is one of its stores.
    """
    stores = BODY_FIELD_STORES if stores is None else stores
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    dispatch_only = body_dispatched(dispatch_only, lists, aerofoil)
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


def body_layout_problems(header, stores=None, dispatch_only=None, record=None, copy=None, lists=None, aerofoil=None):
    """List every mapped body offset that disagrees with Fr3BodyRecord in recovered/fr3_database_layouts.h: each
    stored field, the name at + 0x01, the INHERIT_TYPE parent at + 0x18, BODY_COPIED_ONLY, the dispatch-only record
    writes and the record-creating branch's `initial` fields."""
    stores = BODY_FIELD_STORES if stores is None else stores
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    dispatch_only = body_dispatched(dispatch_only, lists, aerofoil)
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


def unmapped_body_tags(records, stores=None, dispatch_only=None, lists=None, aerofoil=None):
    """Return {tag: (record, line)} for each tag the records use that is neither mapped nor structural."""
    stores = BODY_FIELD_STORES if stores is None else stores
    known = set(stores) | set(body_dispatched(dispatch_only, lists, aerofoil)) | BODY_STRUCTURAL_TAGS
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


def body_list_element_writes(lists=None):
    """Return the VAs of every write BODY_LIST_ELEMENTS maps into an element: each store, the head link's next-field
    store, the tail append's store into the last element and the stores that clear a next field."""
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    writes = []
    for entry in lists.values():
        writes += [store["site"] for store in entry["stores"].values()]
        link = entry["link"]
        writes += [link[key] for key in ("next_store", "tail_store") if key in link] + link["clears"]
    return writes


def ascii_casefold(text):
    """Lower-case A-Z only, as the string compare at 0x00534980 does to both strings."""
    return "".join(chr(ord(character) + 0x20) if "A" <= character <= "Z" else character for character in text)


def body_mass_kind(word, kinds=None):
    """Return (the value the enum reader returns for a MASS word, whether a table entry matched).

    It is the index of the first BODY_MASS_KINDS entry equal to the word ignoring the case of A-Z, or the entry count
    when none is (after the "Unrecognised Tag" message).
    """
    kinds = BODY_MASS_KINDS if kinds is None else kinds
    for index, (entry, _) in enumerate(kinds["words"]):
        if ascii_casefold(entry) == ascii_casefold(word):
            return index, True
    return len(kinds["words"]), False


FLOAT32_MANTISSA = 23
FLOAT32_MIN_EXPONENT = -126
FLOAT32_MAX_EXPONENT = 127


def float32_bits(value):
    """The bits of a Python number rounded to float32 by struct (round to nearest, ties to even)."""
    return struct.unpack("<I", struct.pack("<f", value))[0]


def float32_value(bits):
    return struct.unpack("<f", struct.pack("<I", bits))[0]


def float32_nearest(exact):
    """Round an exact rational to the nearest float32, ties to even, with integer arithmetic only; return its bits.

    Independent of struct and of Python's float: used to check body_mass_sum() a second way. Zero rounds to +0.0.
    """
    exact = Fraction(exact)
    sign = 1 if exact < 0 else 0
    magnitude = abs(exact)
    if magnitude == 0:
        return 0
    exponent = magnitude.numerator.bit_length() - magnitude.denominator.bit_length()
    if Fraction(2) ** exponent > magnitude:
        exponent -= 1
    exponent = max(exponent, FLOAT32_MIN_EXPONENT)
    scaled = magnitude * Fraction(2) ** (FLOAT32_MANTISSA - exponent)
    mantissa, remainder = divmod(scaled.numerator, scaled.denominator)
    twice = 2 * remainder
    if twice > scaled.denominator or (twice == scaled.denominator and mantissa % 2):
        mantissa += 1
    if mantissa == 1 << (FLOAT32_MANTISSA + 1):
        mantissa, exponent = mantissa >> 1, exponent + 1
    if exponent > FLOAT32_MAX_EXPONENT:
        raise ValueError(f"{exact} is beyond float32")
    if mantissa < 1 << FLOAT32_MANTISSA:
        return sign << 31 | mantissa
    return sign << 31 | (exponent + FLOAT32_MAX_EXPONENT) << FLOAT32_MANTISSA | (mantissa - (1 << FLOAT32_MANTISSA))


def float32_exact(bits):
    """The exact rational value of finite float32 bits."""
    sign, exponent, mantissa = bits >> 31, (bits >> FLOAT32_MANTISSA) & 0xff, bits & ((1 << FLOAT32_MANTISSA) - 1)
    if exponent == 0xff:
        raise ValueError(f"0x{bits:08x} is not finite")
    if exponent:
        mantissa |= 1 << FLOAT32_MANTISSA
    value = Fraction(mantissa) * Fraction(2) ** (max(exponent, 1) - FLOAT32_MAX_EXPONENT - FLOAT32_MANTISSA)
    return -value if sign else value


def body_mass_term_index(lists=None, sums=None):
    """The position, in a MASS line's values, of the number BODY_MASS_SUM adds: the one stored at its `term` offset."""
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    sums = BODY_MASS_SUM if sums is None else sums
    return lists[sums["tag"]]["stores"][sums["term"]]["index"]


def body_mass_sum(items, lists=None, sums=None):
    """The record's + 0x44 as the loader leaves it: 0 from the record-creating branch, then, for each MASS line in file
    order, the float32 sum of the total and the line's term (its first number, rounded to float32 as the float reader
    returns it). Each step is a double addition of two float32 values rounded to float32, which equals the correctly
    rounded float32 sum. Returns the float32 bits."""
    index = body_mass_term_index(lists, sums)
    total = 0.0
    for item in items:
        total = float32_value(float32_bits(total + float32_value(float32_bits(item["values"][index]))))
    return float32_bits(total)


def body_mass_sum_exact(items, lists=None, sums=None):
    """body_mass_sum() a second way: from each term's written decimal, in exact rational arithmetic, rounding each term
    and each partial sum to float32 with float32_nearest()."""
    index = body_mass_term_index(lists, sums)
    total = 0
    for item in items:
        term = float32_exact(float32_nearest(Fraction(item["written"][index])))
        total = float32_nearest(float32_exact(total) + term)
    return total


def body_list_copy_bytes(copy=None):
    """Every record byte INHERIT_TYPE's copy may write: its moves, block and factors, its `list` head and `shape`."""
    copy = BODY_COPY if copy is None else copy
    written = set(body_copy_bytes(copy))
    written |= set(range(int(copy["list"]["offset"], 16), int(copy["list"]["offset"], 16) + 4))
    shape = int(copy["shape"]["offset"], 16)
    return written | set(range(shape, shape + BODY_WIDTHS["name"]))


def body_list_sources(lists=None, sums=None, copy=None):
    """Return {tag or "mass_sum": record bytes} for each list head and the + 0x44 total, after checking INHERIT_TYPE's
    copy writes none of them; a copy that did would need its own rule, so that raises."""
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    sums = BODY_MASS_SUM if sums is None else sums
    written = body_list_copy_bytes(copy)
    heads = {tag: int(entry["link"]["record_offset"], 16) for tag, entry in lists.items()}
    heads["mass_sum"] = int(sums["offset"], 16)
    sources = {}
    for key, offset in heads.items():
        own = set(range(offset, offset + 4))
        if own & written:
            raise ValueError(f"INHERIT_TYPE's copy writes {byte_ranges(own & written)}, part of {key}")
        sources[key] = byte_ranges(own)
    return sources


def body_list_element(tag, entry, item, kinds=None):
    """One list line as the handler stores it: each element offset with the value it gets."""
    stores = []
    for offset, store in sorted(entry["stores"].items(), key=lambda pair: int(pair[0], 16)):
        stored = {"offset": offset, "field": store["field"]}
        if store["reader"] == "constant":
            stored["stored"] = store["value"]
        elif store["reader"] == "enum":
            index, listed = body_mass_kind(item["values"][store["index"]], kinds)
            # For an unlisted word the reader returns the entry count after calling 0x0040a640, which may not return.
            stored.update({"word": item["values"][store["index"]], "stored" if listed else "returned": index,
                           "listed": listed})
        else:
            stored.update({"value_index": store["index"], "written": item["written"][store["index"]],
                           "value": item["values"][store["index"]]})
        stores.append(stored)
    return {"line": item["line"], "stores": stores}


def resolve_body_lists(records, lists=None, kinds=None, sums=None, copy=None, aerofoil=None):
    """Return, for every body, its MASS and COLLISION_SPHERE lines as the loader stores them.

    Each list gives its elements in file order, each with every element offset the handler writes and the value it
    gets (the MASS word with the BODY_MASS_KINDS index the enum reader returns, each number as written, each constant),
    and the order of the lines in file order and in the order the loader's list holds them (`loader_order`: reverse
    file order for MASS, linked at the head; file order for COLLISION_SPHERE, appended at the tail). `mass_sum` is the
    record's + 0x44 total, body_mass_sum(). INHERIT_TYPE's copy writes neither list head nor + 0x44
    (body_list_sources()), so for an inheriting body both lists and the total come from its own lines alone, before
    and after its INHERIT_TYPE line; `inherit_type` says which lines came before and after it. AEROFOIL's list, which
    the copy does write, is resolve_body_aerofoils().
    """
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    sums = BODY_MASS_SUM if sums is None else sums
    sources = body_list_sources(lists, sums, copy)
    aerofoils = resolve_body_aerofoils(records, aerofoil)
    resolved = {}
    for record in records:
        entry = {}
        for tag, spec in lists.items():
            items = record["repeated"][tag]
            order = [item["line"] for item in items]
            entry[tag] = {"elements": [body_list_element(tag, spec, item, kinds) for item in items],
                          "file_order": order,
                          "loader_order": order[::-1] if spec["link"]["at"] == "head" else order}
        terms = record["repeated"][sums["tag"]]
        bits = body_mass_sum(terms, lists, sums)
        entry["mass_sum"] = {"offset": sums["offset"], "value": float32_value(bits), "bits": f"0x{bits:08x}",
                             "terms": len(terms)}
        inherit = record["fields"].get("INHERIT_TYPE")
        if inherit is not None:
            entry["inherit_type"] = {"line": inherit["line"], "parent": inherit["values"][0],
                                     "copy_leaves": sources,
                                     **{tag: {"before": [line for line in entry[tag]["file_order"] if line < inherit["line"]],
                                              "after": [line for line in entry[tag]["file_order"]
                                                        if line > inherit["line"]]}
                                        for tag in lists}}
        entry["AEROFOIL"] = aerofoils[record["type"]]
        resolved[record["type"]] = entry
    return resolved


def check_body_mass_sums(records, resolved, lists=None, sums=None):
    """Compare each record's `mass_sum` with body_mass_sum_exact(); refuse any difference."""
    sums = BODY_MASS_SUM if sums is None else sums
    for record in records:
        expected = body_mass_sum_exact(record["repeated"][sums["tag"]], lists, sums)
        found = int(resolved[record["type"]]["mass_sum"]["bits"], 16)
        require(found == expected, f"Body mass_sum disagrees with the exact derivation: {record['type']} "
                                   f"0x{found:08x} != 0x{expected:08x}")


def body_list_counts(records, lists=None):
    """Return {tag: lines} over every record for each BODY_LIST_ELEMENTS tag."""
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    return {tag: sum(len(record["repeated"][tag]) for record in records) for tag in lists}


def unlisted_mass_words(records, kinds=None):
    """Return [(record, line, word)] for each MASS word no BODY_MASS_KINDS entry matches."""
    return [(record["type"], item["line"], item["values"][0]) for record in records for item in record["repeated"]["MASS"]
            if not body_mass_kind(item["values"][0], kinds)[1]]


def modrm_byte(mod, reg, rm):
    """A ModRM byte from its fields; reg and rm are register names or numbers."""
    reg = REGISTERS.index(reg) if isinstance(reg, str) else reg
    rm = REGISTERS.index(rm) if isinstance(rm, str) else rm
    return f"{mod << 6 | reg << 3 | rm:02x}"


def le32(va):
    return va_int(va).to_bytes(4, "little").hex()


def body_list_evidence_problems(evidence, lists=None, kinds=None, sums=None, enum_path=None, keepers=None,
                                record=None):
    """List every way BODY_LIST_ELEMENTS, BODY_MASS_SUM, BODY_MASS_KINDS, ENUM_READER_PATH and ELEMENT_KEEPERS lack
    matching byte-checked sites in field-evidence.json. Each site must be byte-checked inside its routine. Checked:
      * the pool: the count load from `count` into a register, the multiply of that register by the element size into
        the element register, the base load from `base` into EAX and its add to the element register, and the store
        of the count plus one back at `count`; the fill: the element passed in EAX, the value 0 in EDX, the size in
        EBX and the call of FILL_MEMORY, after the add and before every store;
      * each store: a store at [element register + offset] of the reader's value from ST0 or EAX, or of a stack slot
        spilled from ST0 and reloaded into EAX, after its reader call and with no other mapped read between the call and
        the spill or store, and no other spill to the slot between the spill and the reload; a constant store of its
        value; the reads are the line's values in order; every store's claim names the tag;
      * MASS's enum arguments: the entry count of BODY_MASS_KINDS in EBX, the table address in EDX and the reader in EAX;
      * the link: for `head`, the record load, the old head loaded from record + offset, stored at the element's next
        field, the record reloaded and the element stored at the head; for `tail`, the record load, the head load,
        test and jump to the empty branch, the walk along the next fields to the last element, the store there, the
        empty branch's store at the head (a record write), and each store of 0 in the element's next field; and the
        jumps back to the tag loop;
      * BODY_MASS_SUM: the fld of the element's term, the fadd of record + offset and the fstp back, after the record
        load; the term is the line's first number; the record-creating branch's 0 at the offset;
      * BODY_MASS_KINDS: the table's data bytes are the entries' addresses and each address holds its word; the
        unlisted word's push, message and call;
      * ENUM_READER_PATH: the body loader's reader type 0, the enum reader's and ASCII enum reader's shapes and the jump
        to the string compare;
      * ELEMENT_KEEPERS: each push and pop of the register the element is kept in, and the float reader's type 0 path.
    """
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    kinds = BODY_MASS_KINDS if kinds is None else kinds
    sums = BODY_MASS_SUM if sums is None else sums
    enum_path = ENUM_READER_PATH if enum_path is None else enum_path
    keepers = ELEMENT_KEEPERS if keepers is None else keepers
    record = BODY_RECORD if record is None else record
    problems = []
    spans = {"body loader": BODY_LOADER_SPAN, "enum reader": enum_path["span"],
             "ASCII enum reader": enum_path["ascii_span"], "compare jump": enum_path["compare_jump"]["span"]}
    spans.update({name: span for name, (_, span) in ELEMENT_KEEPER_EXPORTS.items()})
    checks = BodyChecks(evidence, {}, problems, spans)
    readers = {"float": FLOAT_READER, "enum": ENUM_READER}
    for tag, entry in lists.items():
        element, register = entry["element"], entry["element"]["register"]
        pool, fill = element["pool"], element["fill"]
        raw = checks.site(f"{tag} pool count load", pool["count_load"])
        counted = None
        if raw is not None:
            data = bytes.fromhex(raw)
            if len(data) == 6 and data[0] == 0x8b and data[1] & 0xc7 == 0x05 and raw[4:] == le32(pool["count"]):
                counted = REGISTERS[(data[1] >> 3) & 7]
            else:
                problems.append(f"{tag} pool count load: site {pool['count_load']} ({raw}) is not a load from "
                                f"{pool['count']}")
        if counted:
            checks.exact(f"{tag} pool scale", pool["scale"], "6b" + modrm_byte(3, register, counted)
                         + f"{element['size']:02x}")
            checks.exact(f"{tag} pool count plus one", pool["increment"], "8d" + modrm_byte(1, "ebx", counted) + "01")
        checks.exact(f"{tag} pool base load", pool["base_load"], "a1" + le32(pool["base"]))
        checks.exact(f"{tag} pool add", pool["add"], "01" + modrm_byte(3, "eax", register))
        checks.exact(f"{tag} pool count store", pool["count_store"], "891d" + le32(pool["count"]))
        checks.ordered(f"{tag} pool", pool["count_load"], pool["scale"], pool["add"])
        checks.ordered(f"{tag} pool base", pool["base_load"], pool["add"])
        checks.exact(f"{tag} fill element", fill["element"], "89" + modrm_byte(3, register, "eax"))
        checks.exact(f"{tag} fill value", fill["value"], "31d2")
        checks.exact(f"{tag} fill size", fill["size"], "bb" + le32(element["size"]))
        checks.call(f"{tag} fill call", fill["call"], FILL_MEMORY)
        checks.ordered(f"{tag} fill", pool["add"], fill["element"], fill["call"])
        checks.ordered(f"{tag} fill", fill["size"], fill["call"])
        stores = entry["stores"]
        reads = sorted((va_int(store["read"]), store["index"]) for store in stores.values() if "read" in store)
        if [index for _, index in reads] != list(range(len(reads))):
            problems.append(f"{tag}: its reads do not read the line's values in order")
        if {kind: sum(1 for store in stores.values() if store["reader"] == kind) for kind in entry["reads"]} \
                != entry["reads"]:
            problems.append(f"{tag}: its stores do not account for its reads {entry['reads']}")
        spills = {va_int(store["spill"]): store for store in stores.values() if "spill" in store}
        for offset, store in stores.items():
            label, disp = f"{tag} + {offset}", int(offset, 16)
            site = store["site"]
            if va_int(site) in checks.by_va and not checks.about(site, tag):
                problems.append(f"{label}: the claim at {site} is not about {tag}")
            checks.ordered(f"{label} fill and store", fill["call"], site)
            if store["reader"] == "constant":
                checks.operand(label, site, {"kind": "store", "width": "dword", "base": register, "disp": disp,
                                             "register": store["value"]})
                continue
            checks.call(f"{label} {store['reader']} read", store["read"], readers[store["reader"]])
            between = [va for va, _ in reads if va_int(store["read"]) < va < va_int(store.get("spill", site))]
            if between:
                problems.append(f"{label}: another read at 0x{between[0]:08x} lies between its read and its "
                                f"{'spill' if 'spill' in store else 'store'}")
            if store["reader"] == "enum":
                checks.operand(label, site, {"kind": "store", "width": "dword", "base": register, "disp": disp,
                                             "register": "eax"})
                checks.ordered(f"{label} read and store", store["read"], site)
            elif "spill" in store:
                spilled = checks.operand(f"{label} spill", store["spill"], {"kind": "store", "width": "dword",
                                                                             "base": "ebp", "register": "st0"})
                if spilled:
                    checks.slot_load(f"{label} reload", store["reload"], spilled["disp"], register="eax")
                    for va, other in spills.items():
                        decoded = body_operand(checks.by_va.get(va, ""))
                        if (other is not store and decoded and decoded["disp"] == spilled["disp"]
                                and va_int(store["spill"]) < va < va_int(store["reload"])):
                            problems.append(f"{label}: the spill at 0x{va:08x} overwrites its slot before the reload")
                checks.operand(label, site, {"kind": "store", "width": "dword", "base": register, "disp": disp,
                                             "register": "eax"})
                checks.ordered(f"{label} read, spill, reload and store", store["read"], store["spill"],
                               store["reload"], site)
            else:
                checks.operand(label, site, {"kind": "store", "width": "dword", "base": register, "disp": disp,
                                             "register": "st0"})
                checks.ordered(f"{label} read and store", store["read"], site)
        if "enum" in entry:
            arguments = entry["enum"]
            checks.exact(f"{tag} enum entry count", arguments["count"], "bb" + le32(len(kinds["words"])))
            checks.exact(f"{tag} enum table", arguments["table"], "ba" + le32(kinds["table"]))
            checks.slot_load(f"{tag} enum reader", arguments["reader"], -0x18, register="eax")
            enum_read = next(store["read"] for store in stores.values() if store["reader"] == "enum")
            for key in ("count", "table", "reader"):
                checks.ordered(f"{tag} enum {key} and read", arguments[key], enum_read)
            if enum_read != entry.get("first_read"):
                problems.append(f"{tag}: its enum read is not its dispatch map's first_read")
        link = entry["link"]
        head, after = int(link["record_offset"], 16), int(link["next"]["offset"], 16)
        if link["record_offset"] not in entry["record_writes"] or \
                entry["record_writes"][link["record_offset"]]["site"] != link["head_store"]:
            problems.append(f"{tag}: its head store is not its record write at + {link['record_offset']}")
        if after in {int(offset, 16) for offset in stores} or not after + 4 <= element["size"]:
            problems.append(f"{tag}: its next field + {link['next']['offset']} overlaps a store or the element's end")
        checks.slot_load(f"{tag} link record", link["record"], BODY_RECORD_SLOT, register="eax")
        if link["at"] == "head":
            checks.operand(f"{tag} old head", link["old_head"], {"kind": "load", "width": "dword", "base": "eax",
                                                                 "disp": head, "register": "eax"})
            checks.operand(f"{tag} next field", link["next_store"], {"kind": "store", "width": "dword",
                                                                     "base": register, "disp": after,
                                                                     "register": "eax"})
            relink = entry["record_writes"][link["record_offset"]]["record"]
            checks.ordered(f"{tag} head link", link["record"], link["old_head"], link["next_store"], relink,
                           link["head_store"])
        elif link["at"] == "tail":
            walk = link["walk"]
            checks.operand(f"{tag} head load", link["head_load"], {"kind": "load", "width": "dword", "base": "eax",
                                                                   "disp": head, "register": "eax"})
            checks.exact(f"{tag} empty test", link["empty_test"], "85c0")
            checks.jump_to(f"{tag} empty jump", link["empty_jump"], "e", link["head_record"])
            checks.operand(f"{tag} walk next", walk["next_load"], {"kind": "load", "width": "dword", "base": "eax",
                                                                   "disp": after, "register": "edi"})
            checks.exact(f"{tag} walk test", walk["test"], "85ff")
            checks.jump_to(f"{tag} walk last", walk["last_jump"], "e", link["tail_store"])
            checks.exact(f"{tag} walk advance", walk["advance"], "89f8")
            raw = checks.site(f"{tag} walk repeat", walk["repeat"])
            if raw is not None and jump_target(raw, va_int(walk["repeat"])) != va_int(walk["next_load"]):
                problems.append(f"{tag} walk repeat: site {walk['repeat']} ({raw}) is not a jump to {walk['next_load']}")
            checks.ordered(f"{tag} tail link", link["record"], link["head_load"], link["empty_test"],
                           link["empty_jump"], walk["next_load"], walk["test"], walk["last_jump"], walk["advance"],
                           walk["repeat"])
            checks.operand(f"{tag} tail store", link["tail_store"], {"kind": "store", "width": "dword", "base": "eax",
                                                                      "disp": after, "register": register})
            if entry["record_writes"][link["record_offset"]]["record"] != link["head_record"]:
                problems.append(f"{tag}: its empty branch's record load is not its record write's")
        else:
            problems.append(f"{tag}: unknown link {link['at']!r}")
        for va in link["clears"]:
            checks.operand(f"{tag} next field cleared", va, {"kind": "store", "width": "dword", "base": register,
                                                             "disp": after, "register": 0})
        for va in entry["next_tag"]:
            raw = checks.site(f"{tag} next tag", va)
            if raw is not None and jump_target(raw, va_int(va)) != va_int(BODY_DISPATCH["next_tag"]):
                problems.append(f"{tag} next tag: site {va} ({raw}) is not a jump back to {BODY_DISPATCH['next_tag']}")

    entry = lists[sums["tag"]]
    register, term = entry["element"]["register"], int(sums["term"], 16)
    write = entry["record_writes"].get(sums["offset"])
    if write is None or write["site"] != sums["store"] or write["record"] != sums["record"]:
        problems.append(f"BODY_MASS_SUM's store is not {sums['tag']}'s record write at + {sums['offset']}")
    numbers = [store["index"] for store in entry["stores"].values() if store["reader"] == "float"]
    if entry["stores"].get(sums["term"], {}).get("reader") != "float" or \
            entry["stores"][sums["term"]]["index"] != min(numbers):
        problems.append("BODY_MASS_SUM's term is not the line's first number")
    checks.exact("Mass sum load", sums["load"], "d9" + modrm_byte(1, 0, register) + f"{term:02x}")
    checks.exact("Mass sum add", sums["add"], "d8" + modrm_byte(1, 0, "eax") + f"{int(sums['offset'], 16):02x}")
    checks.operand("Mass sum store", sums["store"], {"kind": "store", "width": "dword", "base": "eax",
                                                     "disp": int(sums["offset"], 16), "register": "st0"})
    checks.slot_load("Mass sum record", sums["record"], BODY_RECORD_SLOT, register="eax")
    checks.ordered("Mass sum", sums["record"], sums["load"], sums["add"], sums["store"])
    if sums["offset"] not in record["initial"]:
        problems.append(f"the record-creating branch does not initialise + {sums['offset']}")
    else:
        for va in record["initial"][sums["offset"]]["sites"]:
            checks.operand("Mass sum initial", va, {"kind": "store", "width": "dword", "base": "ecx",
                                                    "disp": int(sums["offset"], 16), "register": 0})

    table = int(kinds["table"], 16)
    if checks.by_va.get(table) != "".join(le32(va) for _, va in kinds["words"]):
        problems.append(f"MASS word table: no byte-checked data at {kinds['table']} holding the entries' addresses")
    for index, (word, va) in enumerate(kinds["words"]):
        problem = data_string_problem(checks, f"MASS word table entry {index}", {"va": va, "text": word})
        if problem:
            problems.append(problem)
    unlisted = kinds["unlisted"]
    message = unlisted["message"]
    checks.exact("Unlisted MASS word message", message["site"], "68" + le32(message["va"]), "ASCII enum reader")
    problem = data_string_problem(checks, "Unlisted MASS word message", message)
    if problem:
        problems.append(problem)
    checks.exact("Unlisted MASS word pushed", unlisted["push_word"], "50", "ASCII enum reader")
    checks.call("Unlisted MASS word message call", unlisted["call"], 0x0040A640, "ASCII enum reader")
    checks.exact("Unlisted MASS word result", unlisted["returns"], "89f0", "ASCII enum reader")

    reader_type = enum_path["reader_type"]
    checks.exact("Body reader type", reader_type["type"], "31db")
    checks.call("Body reader opening", reader_type["call"], reader_type["target"])
    checks.ordered("Body reader type and opening", reader_type["type"], reader_type["call"])
    for where, base, shape in (("enum reader", enum_path["span"][0], enum_path["shape"]),
                               ("ASCII enum reader", enum_path["ascii"], enum_path["ascii_shape"])):
        for relative, expected in shape.items():
            va = base + relative
            if expected == "CALL":
                expected = call_bytes(va, enum_path["ascii"])
            checks.exact(f"{where} + 0x{relative:02x}", f"0x{va:08x}", expected, where)
    jump = enum_path["compare_jump"]
    raw = checks.site("Enum word compare jump", jump["site"], "compare jump")
    if raw is not None and jump_target(raw, va_int(jump["site"])) != jump["target"]:
        problems.append(f"Enum word compare jump: site {jump['site']} ({raw}) is not a jump to 0x{jump['target']:08x}")

    for register, keeper in keepers.items():
        for where, saved in keeper.get("saves", {}).items():
            checks.exact(f"{where} saves {register.upper()}", saved["push"], f"{0x50 + REGISTERS.index(register):02x}",
                         where)
            for va in saved["pops"]:
                checks.exact(f"{where} restores {register.upper()}", va, f"{0x58 + REGISTERS.index(register):02x}",
                             where)
        if "type_0" in keeper:
            path, where = keeper["type_0"], keeper["type_0"]["routine"]
            for key, expected in (("type", "8b00"), ("compare", "83f801"), ("test", "85c0")):
                checks.exact(f"{where} type 0 {key}", path[key], expected, where)
            raw = checks.site(f"{where} type 0 above", path["above"], where)
            if raw is not None and not re.fullmatch(r"73[0-9a-f]{2}", raw):
                problems.append(f"{where} type 0: site {path['above']} ({raw}) is not a jae")
            raw = checks.site(f"{where} type 0 nonzero", path["nonzero"], where)
            if raw is not None and not re.fullmatch(r"75[0-9a-f]{2}", raw):
                problems.append(f"{where} type 0: site {path['nonzero']} ({raw}) is not a jne")
            target = ELEMENT_KEEPER_EXPORTS[path["target"]][1][0]
            checks.call(f"{where} type 0 call", path["call"], target, where)
            checks.exact(f"{where} type 0 rounds to float32", path["round"], "d95df0", where)
            checks.exact(f"{where} type 0 returns the float32", path["returns"], "d945f0", where)
            checks.ordered(f"{where} type 0 path", path["type"], path["compare"], path["above"], path["test"],
                           path["nonzero"], path["call"], path["round"], path["returns"])
    return problems


# Any write to an absolute address: [0x...].
ABSOLUTE_WRITE = re.compile(r"(?:mov|add|sub|inc|dec|or|and|xor|fstp?|fistp?) (?:byte|word|dword|qword) ptr "
                            r"\[0x[0-9a-f]+\](?:, .*)?")
# Instructions that write registers they do not name: string moves and scans (ESI, EDI and, repeated, ECX), loop (ECX),
# cdq (EDX), mul, div and their signed forms (EAX, EDX).
IMPLICIT_WRITES = ((re.compile(r"(?:rep\w* )?(?:movs|lods|cmps)"), ("esi", "edi")),
                   (re.compile(r"(?:rep\w* )?(?:stos|scas)"), ("edi",)), (re.compile(r"rep\w* "), ("ecx",)),
                   (re.compile(r"loop"), ("ecx",)), (re.compile(r"cdq"), ("edx",)),
                   (re.compile(r"i?(?:mul|div) [^,]*\Z"), ("eax", "edx")))


# Register writes REGISTER_WRITE does not list: shifts, rotates, carries, setcc, cmovcc and bswap of a register.
OTHER_REGISTER_WRITE = re.compile(r"(?:sar|sal|rol|ror|rcl|rcr|adc|sbb|set\w+|cmov\w+|bswap|bsf|bsr) "
                                  r"(e[a-d]x|e[sd]i|e[bs]p|[a-d][lh])(?:,|\Z)")


def writes_register(text, register):
    """Whether one instruction writes the 32-bit register `register` or a part of it, named or implied."""
    family = register_family(register)
    for pattern in (REGISTER_WRITE, OTHER_REGISTER_WRITE):
        match = pattern.match(text)
        if match and register_family(match[1]) == family:
            return True
    if text.startswith("xchg ") and family in {register_family(name.strip()) for name in text[5:].split(",")}:
        return True
    return any(pattern.match(text) and family in registers for pattern, registers in IMPLICIT_WRITES)


def instruction_order(lines, reached):
    return [va for va, _ in lines if va in reached]


def last_before(order, text, va, predicate):
    """The last VA before va in order whose instruction satisfies predicate, or None."""
    found = None
    for at in order:
        if at >= va:
            break
        if predicate(text[at]):
            found = at
    return found


def between(order, start, end):
    """The VAs strictly between start and end in order."""
    return [va for va in order if start < va < end]


def memory_text(register, disp):
    """[register + disp] as capstone writes it: no displacement for 0, and decimal below 10."""
    if disp == 0:
        return f"[{register}]"
    return f"[{register} + {disp}]" if disp < 10 else f"[{register} + 0x{disp:x}]"


def is_call_text(line):
    return line.startswith("call ")


def is_x87_text(line):
    return line.startswith("f")


def stack_write_disp(line):
    """The displacement of a write to [ebp - n] or [ebp + n], or None."""
    match = BODY_WRITE.fullmatch(line)
    if not match or match[2] != "ebp":
        return None
    return int(match[4], 0) * (-1 if match[3] == "-" else 1) if match[4] else 0


def body_list_handler_problems(lines, tag, entry, sums, next_tag, reached):
    """Check one BODY_LIST_ELEMENTS handler's reached instructions in the committed loader disassembly."""
    problems = []
    text = dict(lines)
    order = instruction_order(lines, reached)
    element, register = entry["element"], entry["element"]["register"]
    pool, fill, stores, link = element["pool"], element["fill"], entry["stores"], entry["link"]
    after = int(link["next"]["offset"], 16)
    expected = {int(store["site"], 16): ("dword", register, int(offset, 16)) for offset, store in stores.items()}
    if link["at"] == "head":
        expected[int(link["next_store"], 16)] = ("dword", register, after)
    else:
        expected[int(link["tail_store"], 16)] = ("dword", "eax", after)
    expected.update({int(va, 16): ("dword", register, after) for va in link["clears"]})
    expected.update({int(write["site"], 16): ("dword", "eax", int(offset, 16))
                     for offset, write in entry["record_writes"].items()})
    writes = body_writes(lines, reached)
    if writes != expected:
        shown = sorted(f"0x{va:08x} [{write[1]} + 0x{write[2]:x}]" for va, write in writes.items()
                       if expected.get(va) != write)
        missing = sorted(f"0x{va:08x}" for va in expected if va not in writes)
        problems.append(f"{tag}: its handler writes {', '.join(shown) or 'nothing'} the map does not, and not "
                        f"{', '.join(missing) or 'nothing'} the map does")
    for write in entry["record_writes"].values():
        if not holds_record(lines, reached, int(write["site"], 16), "eax"):
            problems.append(f"{tag}: its record write at {write['site']} is not through the record")
    setters = {va for va in reached if writes_register(text[va], register)}
    if setters != {int(pool["scale"], 16), int(pool["add"], 16)}:
        problems.append(f"{tag}: its handler sets {register.upper()} at {sorted(hex(va) for va in setters)}, not only "
                        f"at its pool scale {pool['scale']} and add {pool['add']}")
    spills = {int(store["spill"], 16) for store in stores.values() if "spill" in store}
    stack = {va for va in reached if (match := BODY_WRITE.fullmatch(text[va])) and match[2] == "ebp"}
    if stack != spills:
        problems.append(f"{tag}: its handler writes the stack at {sorted(hex(va) for va in stack)}, the map spills at "
                        f"{sorted(hex(va) for va in spills)}")
    absolute = {va for va in reached if ABSOLUTE_WRITE.fullmatch(text[va])}
    count_store = int(pool["count_store"], 16)
    if absolute != {count_store} or text.get(count_store) != f"mov dword ptr [0x{int(pool['count'], 16):x}], ebx":
        problems.append(f"{tag}: its handler writes absolute addresses at {sorted(hex(va) for va in absolute)}, not "
                        f"only its pool count store at {pool['count_store']}")
    readers = {"float": FLOAT_READER, "enum": ENUM_READER}
    calls = {va: text[va] for va in reached if text[va].startswith("call ")}
    wanted = {int(fill["call"], 16): f"call 0x{FILL_MEMORY:x}"}
    wanted.update({int(store["read"], 16): f"call 0x{readers[store['reader']]:x}"
                   for store in stores.values() if "read" in store})
    if calls != wanted:
        problems.append(f"{tag}: its handler calls {sorted((hex(va), call) for va, call in calls.items())}, the map "
                        f"says {sorted((hex(va), call) for va, call in wanted.items())}")
    for offset, store in stores.items():
        label, site = f"{tag} + {offset}", int(store["site"], 16)
        target = memory_text(register, int(offset, 16))
        if site < int(fill["call"], 16):
            problems.append(f"{label}: its store at {store['site']} comes before the fill")
        if store["reader"] == "constant":
            if text.get(site) != f"mov dword ptr {target}, {store['value']}":
                problems.append(f"{label}: {store['site']} ({text.get(site)}) is not mov dword ptr {target}, "
                                f"{store['value']}")
            continue
        read = int(store["read"], 16)
        stored_from = int(store.get("spill", store["site"]), 16)
        if last_before(order, text, stored_from, is_call_text) != read:
            problems.append(f"{label}: the last call before {store.get('spill', store['site'])} is not its read at "
                            f"{store['read']}")
        if store["reader"] == "enum":
            if text.get(site) != f"mov dword ptr {target}, eax":
                problems.append(f"{label}: {store['site']} ({text.get(site)}) is not mov dword ptr {target}, eax")
            if any(writes_register(text[va], "eax") for va in between(order, read, site)):
                problems.append(f"{label}: EAX changes between its read and its store")
            continue
        if any(is_x87_text(text[va]) for va in between(order, read, stored_from)):
            problems.append(f"{label}: another x87 instruction lies between its read and its fstp")
        if "spill" in store:
            spill, reload = int(store["spill"], 16), int(store["reload"], 16)
            slot = re.fullmatch(r"fstp dword ptr \[ebp - (0x[0-9a-f]+)\]", text.get(spill, ""))
            if not slot:
                problems.append(f"{label}: {store['spill']} ({text.get(spill)}) is not an fstp to a stack slot")
                continue
            if text.get(reload) != f"mov eax, dword ptr [ebp - {slot[1]}]":
                problems.append(f"{label}: {store['reload']} ({text.get(reload)}) does not reload [ebp - {slot[1]}]")
            if any(stack_write_disp(text[va]) == -int(slot[1], 16) for va in between(order, spill, reload)):
                problems.append(f"{label}: its stack slot is overwritten between {store['spill']} and {store['reload']}")
            if any(writes_register(text[va], "eax") for va in between(order, reload, site)):
                problems.append(f"{label}: EAX changes between its reload and its store")
            if text.get(site) != f"mov dword ptr {target}, eax":
                problems.append(f"{label}: {store['site']} ({text.get(site)}) is not mov dword ptr {target}, eax")
        elif text.get(site) != f"fstp dword ptr {target}":
            problems.append(f"{label}: {store['site']} ({text.get(site)}) is not fstp dword ptr {target}")
    if tag == sums["tag"]:
        load, add, store = (int(sums[key], 16) for key in ("load", "add", "store"))
        offset = int(sums["offset"], 16)
        if text.get(load) != f"fld dword ptr {memory_text(register, int(sums['term'], 16))}":
            problems.append(f"MASS sum: {sums['load']} ({text.get(load)}) does not load the element's term")
        if text.get(add) != f"fadd dword ptr [eax + 0x{offset:x}]" or not holds_record(lines, reached, add, "eax"):
            problems.append(f"MASS sum: {sums['add']} ({text.get(add)}) does not add the record's + 0x{offset:x}")
        if text.get(store) != f"fstp dword ptr [eax + 0x{offset:x}]" or \
                [va for va in between(order, load, store) if is_x87_text(text[va])] != [add]:
            problems.append(f"MASS sum: {sums['store']} ({text.get(store)}) does not store the sum it loads and adds")
    head = int(link["record_offset"], 16)
    if link["at"] == "head":
        old, nxt = int(link["old_head"], 16), int(link["next_store"], 16)
        if text.get(old) != f"mov eax, dword ptr [eax + 0x{head:x}]" or not holds_record(lines, reached, old, "eax"):
            problems.append(f"{tag}: {link['old_head']} ({text.get(old)}) does not load the record's list head")
        if last_before(order, text, nxt, lambda line: writes_register(line, "eax")) != old:
            problems.append(f"{tag}: the next field stored at {link['next_store']} is not the old head")
        if text.get(nxt) != f"mov dword ptr {memory_text(register, after)}, eax":
            problems.append(f"{tag}: {link['next_store']} ({text.get(nxt)}) does not store the old head in the "
                            "element's next field")
    else:
        walk = link["walk"]
        checks = {link["head_load"]: f"mov eax, dword ptr [eax + 0x{head:x}]",
                  link["empty_test"]: "test eax, eax",
                  link["empty_jump"]: f"je 0x{int(link['head_record'], 16):x}",
                  walk["next_load"]: f"mov edi, dword ptr {memory_text('eax', after)}",
                  walk["test"]: "test edi, edi",
                  walk["last_jump"]: f"je 0x{int(link['tail_store'], 16):x}",
                  walk["advance"]: "mov eax, edi",
                  walk["repeat"]: f"jmp 0x{int(walk['next_load'], 16):x}",
                  link["tail_store"]: f"mov dword ptr {memory_text('eax', after)}, {register}"}
        for va, want in checks.items():
            if text.get(int(va, 16)) != want:
                problems.append(f"{tag}: {va} ({text.get(int(va, 16))}) is not {want}")
        if not holds_record(lines, reached, int(link["head_load"], 16), "eax"):
            problems.append(f"{tag}: its head load at {link['head_load']} is not through the record")
    for va in link["clears"]:
        if text.get(int(va, 16)) != f"mov dword ptr {memory_text(register, after)}, 0":
            problems.append(f"{tag}: {va} ({text.get(int(va, 16))}) does not clear the element's next field")
    for va in entry["next_tag"]:
        if text.get(int(va, 16)) != f"jmp 0x{next_tag:x}":
            problems.append(f"{tag}: {va} ({text.get(int(va, 16))}) is not the jump back to 0x{next_tag:08x}")
    return problems


def register_saved(lines, register):
    """Whether a routine's committed export pushes `register` before it first writes it and pops it in the run of pops
    (and `lea esp`) before every ret, with every jump inside the export."""
    family = register_family(register)
    order = [text for _, text in lines]
    first, last = lines[0][0], lines[-1][0]
    push = next((index for index, text in enumerate(order) if text == f"push {family}"), None)
    write = next((index for index, text in enumerate(order) if writes_register(text, family)), None)
    if push is None or (write is not None and write < push):
        return False
    rets = [index for index, text in enumerate(order) if text == "ret" or text.startswith("ret ")]
    for index in rets:
        popped, at = False, index - 1
        while at >= 0 and (order[at].startswith("pop ") or order[at].startswith("lea esp, ")):
            popped |= order[at] == f"pop {family}"
            at -= 1
        if not popped:
            return False
    for _, text in lines:
        match = re.fullmatch(r"j\w+ (0x[0-9a-f]+)", text)
        if match and not first <= int(match[1], 16) <= last:
            return False
    return bool(rets)


def load_selected_lines(name, selected=None):
    return asm_lines((Path(selected) if selected else REPO_ROOT / "analysis/selected").joinpath(name).read_text())


def load_body_list_exports(selected=None):
    """The committed exports body_list_dispatch_problems() and body_aerofoil_dispatch_problems() read besides the
    loader: the body copy, the delimiter test, each ELEMENT_KEEPER_EXPORTS routine and load_body_aerofoil_exports(),
    from selected (by default analysis/selected)."""
    return {"copy": load_selected_lines("copy_body_record.asm", selected),
            "delimiter": load_selected_lines("is_ascii_delimiter.asm", selected),
            "keepers": {name: load_selected_lines(file, selected) for name, (file, _) in ELEMENT_KEEPER_EXPORTS.items()},
            "aerofoil": load_body_aerofoil_exports(selected)}


def element_keeper_problems(keepers=None, exports=None, selected=None):
    """Check ELEMENT_KEEPERS against the committed exports: each routine listed under `saves` pushes the register and
    pops it before every return (register_saved()); each one under `never_written` writes it nowhere in its export,
    and calls only routines that keep it, or (for the float reader) only `type_0`'s call on the straight path from its
    type test to its return. exports maps a routine to its asm_lines(); by default the committed files."""
    keepers = ELEMENT_KEEPERS if keepers is None else keepers
    if exports is None:
        exports = {name: load_selected_lines(file, selected) for name, (file, _) in ELEMENT_KEEPER_EXPORTS.items()}
    starts = {span[0]: name for name, (_, span) in ELEMENT_KEEPER_EXPORTS.items()}
    problems = []
    for register, keeper in keepers.items():
        saved = set(keeper.get("saves", {}))
        for name in saved:
            if not register_saved(exports[name], register):
                problems.append(f"the {name} does not save and restore {register.upper()} on every return")
        never = set(keeper.get("never_written", ()))
        path = keeper.get("type_0")
        for name in never:
            lines = exports[name]
            if any(writes_register(text, register) for _, text in lines):
                problems.append(f"the {name} writes {register.upper()}")
            first, last = lines[0][0], lines[-1][0]
            for va, text in lines:
                match = re.fullmatch(r"call (0x[0-9a-f]+)", text)
                if not match or first <= int(match[1], 16) <= last:
                    continue
                callee = starts.get(int(match[1], 16))
                if path and path["routine"] == name:
                    continue
                if callee not in saved | never:
                    problems.append(f"the {name} calls {match[1]} at 0x{va:08x}, which is not known to keep "
                                    + register.upper())
        if path:
            lines = exports[path["routine"]]
            text = dict(lines)
            order = [va for va, _ in lines]
            start = order.index(int(path["nonzero"], 16)) + 1
            straight = []
            for va in order[start:]:
                straight.append(va)
                if text[va] == "ret":
                    break
            calls = {va: text[va] for va in straight if text[va].startswith("call ")}
            target = ELEMENT_KEEPER_EXPORTS[path["target"]][1][0]
            if calls != {int(path["call"], 16): f"call 0x{target:x}"} or \
                    any(text[va].startswith("j") for va in straight) or path["target"] not in saved:
                problems.append(f"the {path['routine']}'s type 0 path does not call only the {path['target']}, which "
                                f"saves {register.upper()}")
            prefix = order[:start]
            if any(text[va].startswith("call ") or writes_register(text[va], register) for va in prefix):
                problems.append(f"the {path['routine']} calls or writes {register.upper()} before its type test")
    return problems


def copy_record_list_writes(copy_lines, lists=None, sums=None, slot=-0x18):
    """List each write in the committed body copy (copy_body_record.asm) that may reach a list head or the + 0x44
    total: a write through a register last set from the record's stack slot, or from an lea of it, whose bytes meet
    them."""
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    sums = BODY_MASS_SUM if sums is None else sums
    guarded = set()
    for entry in lists.values():
        offset = int(entry["link"]["record_offset"], 16)
        guarded |= set(range(offset, offset + 4))
    guarded |= set(range(int(sums["offset"], 16), int(sums["offset"], 16) + 4))
    text = dict(copy_lines)
    order = [va for va, _ in copy_lines]
    found = []
    for va, line in copy_lines:
        match = BODY_WRITE.fullmatch(line)
        if not match or match[2] in ("ebp", "esp"):
            continue
        base, disp = match[2], (int(match[4], 0) * (-1 if match[3] == "-" else 1) if match[4] else 0)
        setter = last_before(order, text, va, lambda candidate, base=base: writes_register(candidate, base))
        source = text.get(setter, "")
        if source == f"mov {base}, dword ptr [ebp - 0x{-slot:x}]":
            start = disp
        elif (lea := re.fullmatch(rf"lea {base}, \[(\w+)(?: \+ (0x[0-9a-f]+))?\]", source)):
            inner = last_before(order, text, setter, lambda candidate, reg=lea[1]: writes_register(candidate, reg))
            if text.get(inner, "") != f"mov {lea[1]}, dword ptr [ebp - 0x{-slot:x}]":
                continue
            start = disp + (int(lea[2], 16) if lea[2] else 0)
        else:
            continue
        width = {"byte": 1, "word": 2, "dword": 4, "qword": 8}[match[1]]
        if set(range(start, start + width)) & guarded:
            found.append(f"0x{va:08x} ({line})")
    return found


def ascii_delimiters(lines):
    """Return the characters (0..255) the committed delimiter test (is_ascii_delimiter.asm) returns 1 for, by following
    its compares and jumps for each one."""
    text = dict(lines)
    order = [va for va, _ in lines]
    delimiters = set()
    for character in range(256):
        va, compared = order[0], None
        for _ in range(len(order)):
            line = text[va]
            mnemonic, _, operands = line.partition(" ")
            if mnemonic == "cmp" and operands.startswith("eax, "):
                value = int(operands[5:], 0) if not operands[5:].startswith("-") else -int(operands[6:], 0)
                compared = (character > value) - (character < value)
            elif mnemonic in SIGNED_JUMPS:
                if SIGNED_JUMPS[mnemonic](compared):
                    va = int(operands, 16)
                    continue
            elif mnemonic == "jmp":
                va = int(operands, 16)
                continue
            elif line == "mov eax, 1":
                delimiters.add(character)
                break
            elif line == "xor eax, eax":
                break
            else:
                raise ValueError(f"the delimiter test reaches 0x{va:08x} ({line})")
            va = order[order.index(va) + 1]
    return delimiters


# The characters parse_bodies() sees between a MASS word and what follows it: space or tab, or the line's end (CR, LF).
MASS_WORD_ENDS = frozenset({0x20, 0x09, 0x0d, 0x0a})


def mass_word_delimiter_problems(delimiter_lines):
    """The enum reader ends a word at the first character the delimiter test accepts: every character a MASS word can
    hold (WORD: letters, digits and _) must not be one, and every character that can follow it must be."""
    delimiters = ascii_delimiters(delimiter_lines)
    problems = []
    inside = {ord(character) for character in "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_"}
    if inside & delimiters:
        problems.append("the delimiter test accepts word characters: " + "".join(sorted(map(chr, inside & delimiters))))
    if MASS_WORD_ENDS - delimiters:
        problems.append(f"the delimiter test does not end a word at {sorted(MASS_WORD_ENDS - delimiters)}")
    return problems


def body_list_dispatch_problems(lines, lists=None, sums=None, dispatch=None, copy_lines=None, delimiter_lines=None,
                                keeper_exports=None):
    """List every way the committed disassembly disagrees with BODY_LIST_ELEMENTS and BODY_MASS_SUM.

    For each list tag, follows the loader's compare tree (lines, the committed load_body_database.asm) to its handler
    and checks every instruction it can reach (body_list_handler_problems()): its writes through registers are exactly
    the mapped element stores, link stores and record writes; it sets the element register only at its pool multiply
    and add; it writes the stack only at its spills and an absolute address only at its pool count store; it calls
    exactly the fill routine and its mapped reads; each store writes the value its read returned, through any spill
    and reload, with no other call, x87 instruction or EAX change in between; the sum and the links are as mapped.
    Also: the routines it calls keep its element register (element_keeper_problems()); the body copy
    (copy_lines, copy_body_record.asm) writes neither list head nor + 0x44 (copy_record_list_writes()); and the
    delimiter test (delimiter_lines, is_ascii_delimiter.asm) ends a MASS word where parse_bodies() does.
    """
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    sums = BODY_MASS_SUM if sums is None else sums
    dispatch = BODY_DISPATCH if dispatch is None else dispatch
    head, next_tag, default = (int(dispatch[key], 16) for key in ("head", "next_tag", "default"))
    problems = []
    for tag, entry in lists.items():
        compares, reached = follow_dispatch(lines, entry["id"], head, next_tag, default)
        if reached is None:
            problems.append(f"{tag} (0x{entry['id']:x}) reaches the body loader's default branch, not its handler")
            continue
        problems += body_list_handler_problems(lines, tag, entry, sums, next_tag, reached)
    problems += element_keeper_problems(exports=keeper_exports)
    copy_lines = load_selected_lines("copy_body_record.asm") if copy_lines is None else copy_lines
    problems += [f"the body copy writes a list head or + {sums['offset']} at {write}"
                 for write in copy_record_list_writes(copy_lines, lists, sums)]
    delimiter_lines = load_selected_lines("is_ascii_delimiter.asm") if delimiter_lines is None else delimiter_lines
    problems += mass_word_delimiter_problems(delimiter_lines)
    return problems


def body_list_layout_problems(header, lists=None):
    """List every mapped element offset that disagrees with its struct in recovered/fr3_database_layouts.h: each store
    and the next field, each asserted, and the struct the element size."""
    lists = BODY_LIST_ELEMENTS if lists is None else lists
    problems = []
    for tag, entry in lists.items():
        element, link = entry["element"], entry["link"]
        expected = [(f"{tag} element + {offset}", offset, store["field"], 4) for offset, store in entry["stores"].items()]
        expected.append((f"{tag} element next + {link['next']['offset']}", link["next"]["offset"],
                         link["next"]["field"], 4))
        problems += layout_problems(header, element["struct"], element["size"], expected)
    return problems


def body_aerofoil_stores(aerofoil=None):
    """{offset: store} for every element offset the AEROFOIL handler stores a read value or a constant at: the :TYPE
    word's index (`reader` enum) and each :POSITION number and 0."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    typed = aerofoil["type_store"]
    stores = {typed["offset"]: {**typed, "reader": "enum", "read": aerofoil["enum"]["call"]}}
    for position in aerofoil["positions"]:
        stores.update(position["stores"])
    return stores


def body_aerofoil_copied(aerofoil=None):
    """{offset: copy} for each dword the handler's movsd runs write: its `source` offset, field, movsd `site` and the
    register the run's lea instructions are based on."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    copied = {}
    for destination, run in aerofoil["copies"].items():
        for index, va in enumerate(run["movsd"]):
            copied[f"0x{int(destination, 16) + 4 * index:02x}"] = {
                "source": f"0x{int(run['source'], 16) + 4 * index:02x}", "field": run["fields"][index], "site": va,
                "base": run["base"]}
    return copied


def body_aerofoil_loader_writes(aerofoil=None):
    """{va: (base register, element offset)} for every write the AEROFOIL handler makes through a register: each
    store, each movsd (through EDI), each derived store in the handler, the next field and the record's head."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    writes = {va_int(store["site"]): (store["base"], int(offset, 16))
              for offset, store in body_aerofoil_stores(aerofoil).items()}
    writes.update({va_int(copy["site"]): ("edi", int(offset, 16))
                   for offset, copy in body_aerofoil_copied(aerofoil).items()})
    writes.update({va_int(va): (derived["base"], int(offset, 16)) for offset, derived in aerofoil["derived"].items()
                   if derived["where"] == "body loader" for va in derived["sites"]})
    link = aerofoil["link"]
    writes[va_int(link["next_store"])] = ("ecx", int(link["next"]["offset"], 16))
    for offset, write in aerofoil["record_writes"].items():
        writes[va_int(write["site"])] = ("eax", int(offset, 16))
    return writes


def body_aerofoil_layout_fields(aerofoil=None):
    """[(label, offset, field)] for every element offset BODY_AEROFOIL_ELEMENT maps, in offset order."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    fields = [(f"AEROFOIL + {offset}", offset, store["field"]) for offset, store in body_aerofoil_stores(aerofoil).items()]
    fields += [(f"AEROFOIL copy + {offset}", offset, copy["field"])
               for offset, copy in body_aerofoil_copied(aerofoil).items()]
    fields += [(f"AEROFOIL derived + {offset}", offset, derived["field"])
               for offset, derived in aerofoil["derived"].items()]
    link = aerofoil["link"]["next"]
    fields.append((f"AEROFOIL next + {link['offset']}", link["offset"], link["field"]))
    return sorted(fields, key=lambda item: int(item[1], 16))


def body_aerofoil_evidence_problems(evidence, aerofoil=None, kinds=None, copy=None, helpers=None, constant=None,
                                    keepers=None):
    """List every way BODY_AEROFOIL_ELEMENT, BODY_AEROFOIL_KINDS, BODY_AEROFOIL_COPY, BODY_AEROFOIL_HELPERS,
    BODY_AEROFOIL_FLOAT_CONSTANT and BODY_AEROFOIL_KEEPERS lack matching byte-checked sites in field-evidence.json,
    each inside its routine. Checked: the allocation (EAX = 8, the size in EDX, EBX = 0, both calls), the element kept
    in ESI and ECX and the fill's arguments and call; each next-tag read's EDX = 2, reader and call; the enum read's
    entry count, table, reader and call and the store of its result; each :POSITION number's read, spill (fstp to an
    EBP slot no other spill overwrites before the reload), reload into EAX and store at [base + offset], in line
    order, with no other mapped read between the read and the spill; each 0; both movsd runs' lea instructions and
    four movsd, after the stores of what they copy; the derived stores in the handler and in the helper; the helper
    calls and their arguments; the float constant's data and uses; the head link and the jump back; the word table's
    addresses and strings; each helper's and each keeper's bytes; and the copy's list branch: both guards, the zero in
    EDI, its allocation and fill, each load and store with the source the handler's copies imply, the head link and
    the walk. Every store's claim must be about AEROFOIL.
    """
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    kinds = BODY_AEROFOIL_KINDS if kinds is None else kinds
    copy = BODY_AEROFOIL_COPY if copy is None else copy
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    constant = BODY_AEROFOIL_FLOAT_CONSTANT if constant is None else constant
    keepers = BODY_AEROFOIL_KEEPERS if keepers is None else keepers
    problems = []
    spans = {"body loader": BODY_LOADER_SPAN, "body copy": BODY_COPY["span"]}
    spans.update({name: helper["span"] for name, helper in helpers.items()})
    spans.update({name: keeper["span"] for name, keeper in keepers.items()})
    checks = BodyChecks(evidence, {}, problems, spans)
    tag, element = aerofoil["tag"], aerofoil["element"]
    size, allocation, fill, kept = element["size"], element["allocation"], element["fill"], element["kept"]
    checks.exact(f"{tag} allocation service", allocation["service"], "b8" + le32(8))
    checks.exact(f"{tag} allocation size", allocation["size"], "ba" + le32(size))
    checks.exact(f"{tag} allocation EBX", allocation["third"], "31db")
    checks.call(f"{tag} allocation lookup", allocation["lookup"], helpers["allocator lookup"]["span"][0])
    checks.call(f"{tag} allocation", allocation["call"], helpers["allocator"]["span"][0])
    checks.exact(f"{tag} fill size", fill["size"], "bb" + le32(size))
    checks.exact(f"{tag} fill value", fill["value"], "31d2")
    checks.call(f"{tag} fill call", fill["call"], FILL_MEMORY)
    for register, va in kept.items():
        checks.exact(f"{tag} element in {register.upper()}", va, "89" + modrm_byte(3, "eax", register))
    checks.ordered(f"{tag} allocation and fill", allocation["service"], allocation["size"], allocation["third"],
                   allocation["lookup"], allocation["call"], fill["size"], kept["esi"], fill["value"], kept["ecx"],
                   fill["call"])
    for count, read in enumerate(aerofoil["next_tags"]):
        label = f"{tag} next-tag read {count + 1}"
        checks.exact(f"{label} mode", read["mode"], "ba" + le32(2))
        checks.slot_load(f"{label} reader", read["reader"], -0x18, register="eax")
        checks.call(label, read["call"], NEXT_TAG_READER)
        checks.ordered(label, read["mode"], read["reader"], read["call"])
    if len(aerofoil["next_tags"]) != aerofoil["reads"]["next_tag"] or \
            aerofoil["next_tags"][0]["call"] != aerofoil["first_read"]:
        problems.append(f"{tag}: its next-tag reads are not its dispatch map's {aerofoil['reads']['next_tag']}, from "
                        f"{aerofoil['first_read']}")
    enum = aerofoil["enum"]
    if kinds["count"] != len(kinds["words"]):
        problems.append(f"{tag} word table: {len(kinds['words'])} words, the reader gets {kinds['count']}")
    checks.exact(f"{tag} enum entry count", enum["count"], "bb" + le32(kinds["count"]))
    checks.exact(f"{tag} enum table", enum["table"], "ba" + le32(kinds["table"]))
    checks.slot_load(f"{tag} enum reader", enum["reader"], -0x18, register="eax")
    checks.call(f"{tag} enum read", enum["call"], ENUM_READER)
    checks.ordered(f"{tag} enum arguments", enum["count"], aerofoil["next_tags"][0]["call"], enum["table"],
                   enum["reader"], enum["call"], aerofoil["next_tags"][1]["call"])
    if enum["call"] != aerofoil["second_read"]:
        problems.append(f"{tag}: its enum read is not its dispatch map's second_read")
    stores = body_aerofoil_stores(aerofoil)
    reads = sorted((va_int(store["read"]), (store["position"], store["index"])) for store in stores.values()
                   if store["reader"] == "float")
    if [key for _, key in reads] != sorted(key for _, key in reads) or len(reads) != aerofoil["reads"]["float"]:
        problems.append(f"{tag}: its float reads do not read the four :POSITION lines' numbers in order")
    spills = {va_int(store["spill"]): store for store in stores.values() if "spill" in store}
    for offset, store in stores.items():
        label, disp, site = f"{tag} + {offset}", int(offset, 16), store["site"]
        if va_int(site) in checks.by_va and not checks.about(site, tag):
            problems.append(f"{label}: the claim at {site} is not about {tag}")
        checks.ordered(f"{label} fill and store", fill["call"], site)
        expected = {"kind": "store", "width": "dword", "base": store["base"], "disp": disp}
        if store["reader"] == "constant":
            checks.operand(label, site, {**expected, "register": store["value"]})
            continue
        if store["reader"] == "enum":
            checks.operand(label, site, {**expected, "register": "eax"})
            checks.ordered(f"{label} read and store", store["read"], site)
            continue
        position = aerofoil["positions"][store["position"]]
        checks.call(f"{label} float read", store["read"], FLOAT_READER)
        checks.ordered(f"{label} line and read", aerofoil["next_tags"][position["next_tag"]]["call"], store["read"])
        between_reads = [va for va, _ in reads if va_int(store["read"]) < va < va_int(store["spill"])]
        if between_reads:
            problems.append(f"{label}: another read at 0x{between_reads[0]:08x} lies between its read and its spill")
        spilled = checks.operand(f"{label} spill", store["spill"], {"kind": "store", "width": "dword", "base": "ebp",
                                                                   "register": "st0"})
        if spilled:
            checks.slot_load(f"{label} reload", store["reload"], spilled["disp"], register="eax")
            for va, other in spills.items():
                decoded = body_operand(checks.by_va.get(va, ""))
                if (other is not store and decoded and decoded["disp"] == spilled["disp"]
                        and va_int(store["spill"]) < va < va_int(store["reload"])):
                    problems.append(f"{label}: the spill at 0x{va:08x} overwrites its slot before the reload")
        checks.operand(label, site, {**expected, "register": "eax"})
        checks.ordered(f"{label} read, spill, reload and store", store["read"], store["spill"], store["reload"], site)
    for destination, run in aerofoil["copies"].items():
        label, base = f"{tag} copy to + {destination}", run["base"]
        checks.operand(f"{label} destination", run["edi"], {"kind": "lea", "register": "edi", "base": base,
                                                            "disp": int(destination, 16)})
        checks.operand(f"{label} source", run["esi"], {"kind": "lea", "register": "esi", "base": base,
                                                      "disp": int(run["source"], 16)})
        for va in run["movsd"]:
            checks.exact(f"{label} movsd", va, "a5")
        if [va_int(va) - va_int(run["movsd"][0]) for va in run["movsd"]] != list(range(4)):
            problems.append(f"{label}: its four movsd are not one run")
        sources = [stores.get(f"0x{int(run['source'], 16) + 4 * index:02x}") for index in range(4)]
        if not all(sources):
            problems.append(f"{label}: it copies + {run['source']}..+ 0x{int(run['source'], 16) + 0xf:02x}, which the "
                            "handler does not all store")
        else:
            checks.ordered(f"{label} after what it copies", max((source["site"] for source in sources), key=va_int),
                           run["edi"], run["esi"], run["movsd"][0])
    call = aerofoil["helper_call"]
    for offset, derived in aerofoil["derived"].items():
        label = f"{tag} derived + {offset}"
        if derived["where"] == "body loader":
            for va in derived["sites"]:
                checks.operand(label, va, {"kind": "store", "width": "dword", "base": derived["base"],
                                           "disp": int(offset, 16), "register": "st0"})
                if va_int(va) in checks.by_va and not checks.about(va, tag):
                    problems.append(f"{label}: the claim at {va} is not about {tag}")
            continue
        relative = int(offset, 16) - call["disp"]
        written = helpers[derived["where"]]["writes"].get(f"0x{relative:02x}")
        if derived["sites"] != [written]:
            problems.append(f"{label}: its site is not the {derived['where']}'s write at + 0x{relative:02x}")
        if "value" in derived:
            expected = "c740" + f"{relative:02x}" + le32(derived["value"])
        else:
            expected = "d918" if relative == 0 else f"d958{relative:02x}"
        checks.exact(label, derived["sites"][0], expected, derived["where"])
    checks.operand(f"{tag} helper argument", call["element"], {"kind": "lea", "register": "eax", "base": "ecx",
                                                              "disp": call["disp"]})
    checks.call(f"{tag} helper call", call["call"], helpers["cross product"]["span"][0])
    checks.ordered(f"{tag} helper call", call["element"], call["call"])
    if helpers["cross product"]["calls"] != [call["call"]]:
        problems.append(f"{tag}: the cross product's call sites are not its helper call {call['call']}")
    for name in ("normalize", "length"):
        helper = helpers[name]
        for va in helper["calls"]:
            checks.call(f"{tag} {name} call", va, helper["span"][0])
            for register, argument in helper.get("arguments", {}).get(va, {}).items():
                checks.operand(f"{tag} {name} argument {register.upper()}", argument,
                               {"kind": "lea", "register": register, "base": "ebp"})
                checks.ordered(f"{tag} {name} argument", argument, va)
    if checks.by_va.get(va_int(constant["va"])) != constant["bytes"]:
        problems.append(f"{tag} float constant: no byte-checked data {constant['bytes']} at {constant['va']}")
    elif float32_value(int.from_bytes(bytes.fromhex(constant["bytes"]), "little")) != constant["value"]:
        problems.append(f"{tag} float constant: {constant['bytes']} is not {constant['value']}")
    for va, expected in constant["sites"].items():
        checks.exact(f"{tag} float constant use", va, expected)
        if expected[-8:] != le32(constant["va"]):
            problems.append(f"{tag} float constant use at {va} does not read {constant['va']}")
    link = aerofoil["link"]
    head, after = int(link["record_offset"], 16), int(link["next"]["offset"], 16)
    write = aerofoil["record_writes"].get(link["record_offset"])
    if write is None or write["site"] != link["head_store"]:
        problems.append(f"{tag}: its head store is not its record write at + {link['record_offset']}")
    if not after + 4 <= size or after in {int(offset, 16) for offset in stores}:
        problems.append(f"{tag}: its next field + {link['next']['offset']} overlaps a store or the element's end")
    checks.slot_load(f"{tag} link record", link["record"], BODY_RECORD_SLOT, register="eax")
    checks.operand(f"{tag} old head", link["old_head"], {"kind": "load", "width": "dword", "base": "eax", "disp": head,
                                                         "register": "eax"})
    checks.operand(f"{tag} next field", link["next_store"], {"kind": "store", "width": "dword", "base": "ecx",
                                                             "disp": after, "register": "eax"})
    checks.ordered(f"{tag} head link", link["record"], link["old_head"], link["next_store"], write["record"]
                   if write else link["head_store"], link["head_store"])
    for va in aerofoil["next_tag"]:
        raw = checks.site(f"{tag} next tag", va)
        if raw is not None and jump_target(raw, va_int(va)) != va_int(BODY_DISPATCH["next_tag"]):
            problems.append(f"{tag} next tag: site {va} ({raw}) is not a jump back to {BODY_DISPATCH['next_tag']}")

    table = int(kinds["table"], 16)
    if checks.by_va.get(table) != "".join(le32(va) for _, va in kinds["words"]):
        problems.append(f"{tag} word table: no byte-checked data at {kinds['table']} holding the entries' addresses")
    for index, (word, va) in enumerate(kinds["words"]):
        problem = data_string_problem(checks, f"{tag} word table entry {index}", {"va": va, "text": word})
        if problem:
            problems.append(problem)

    lookup = helpers["allocator lookup"]
    for relative, expected in lookup["shape"].items():
        checks.exact(f"allocator lookup + 0x{relative:02x}", f"0x{lookup['span'][0] + relative:08x}", expected,
                     "allocator lookup")
    allocator, where = helpers["allocator"], "allocator"
    for key, register in (("push_ecx", "ecx"), ("push_esi", "esi"), ("push_edi", "edi")):
        checks.exact(f"allocator saves {register.upper()}", allocator["saves"][key], f"{0x50 + REGISTERS.index(register):02x}",
                     where)
    for register, pops in allocator["saves"]["pops"].items():
        for va in pops:
            checks.exact(f"allocator restores {register.upper()}", va, f"{0x58 + REGISTERS.index(register):02x}", where)
    checks.exact("allocator size in ESI", allocator["size_in_esi"], "89d6", where)
    checks.call("allocator block call", allocator["block"]["call"], 0x00401190, where)
    checks.exact("allocator block in EDI", allocator["block"]["kept"], "89c7", where)
    for key, expected in (("value", "ba" + le32(0xdd)), ("size", "89f3"), ("block", "89f8")):
        checks.exact(f"allocator fill {key}", allocator["fill"][key], expected, where)
    checks.call("allocator fill call", allocator["fill"]["call"], FILL_MEMORY, where)
    for va in allocator["returns"]:
        checks.exact("allocator returns the block", va, "89f8", where)
    normalize, where = helpers["normalize"], "normalize"
    checks.exact("normalize saves ECX", normalize["saves"]["push_ecx"], "51", where)
    for va in normalize["saves"]["pops"]["ecx"]:
        checks.exact("normalize restores ECX", va, "59", where)
    checks.exact("normalize destination in ECX", normalize["destination"], "89c1", where)
    for offset, va in normalize["writes"].items():
        relative = int(offset, 16)
        checks.exact(f"normalize write + {offset}", va, "d919" if relative == 0 else f"d959{relative:02x}", where)
    for name in ("length", "cross product"):
        checks.exact(f"{name} return", helpers[name]["returns"], "c3", name)
    for where, keeper in keepers.items():
        for register, saved in keeper["saves"].items():
            checks.exact(f"{where} saves {register.upper()}", saved["push"], f"{0x50 + REGISTERS.index(register):02x}",
                         where)
            for va in saved["pops"]:
                checks.exact(f"{where} restores {register.upper()}", va, f"{0x58 + REGISTERS.index(register):02x}",
                             where)

    where, listed = "body copy", BODY_COPY["list"]
    for key, mine in (("test", "test"), ("skip", "skip"), ("parent_list", "parent_list"),
                      ("parent_empty", "parent_empty")):
        if copy[mine] != listed[key]:
            problems.append(f"{tag} copy: its {mine} is not BODY_COPY's list {key}")
    checks.slot_load(f"{tag} copy parent", copy["parent"], BODY_SLOTS["copy parent"], where, "eax")
    checks.exact(f"{tag} copy parent test", copy["parent_test"], "85f6", where)
    checks.exact(f"{tag} copy zero", copy["zero"], "31ff", where)
    checks.ordered(f"{tag} copy guards", copy["test"], copy["skip"], copy["parent"], copy["parent_list"],
                   copy["parent_test"], copy["parent_empty"], copy["zero"], copy["allocation"]["service"])
    allocation, fill = copy["allocation"], copy["fill"]
    checks.exact(f"{tag} copy allocation service", allocation["service"], "b8" + le32(8), where)
    checks.exact(f"{tag} copy allocation size", allocation["size"], "ba" + le32(size), where)
    checks.exact(f"{tag} copy allocation EBX", allocation["third"], "89" + modrm_byte(3, "edi", "ebx"), where)
    checks.call(f"{tag} copy allocation lookup", allocation["lookup"], helpers["allocator lookup"]["span"][0], where)
    checks.call(f"{tag} copy allocation", allocation["call"], helpers["allocator"]["span"][0], where)
    checks.exact(f"{tag} copy fill size", fill["size"], "bb" + le32(size), where)
    checks.exact(f"{tag} copy fill value", fill["value"], "89" + modrm_byte(3, "edi", "edx"), where)
    checks.exact(f"{tag} copy element in ECX", fill["element"], "89" + modrm_byte(3, "eax", "ecx"), where)
    checks.call(f"{tag} copy fill call", fill["call"], FILL_MEMORY, where)
    checks.ordered(f"{tag} copy allocation and fill", *allocation.values(), fill["size"], fill["value"],
                   fill["element"], fill["call"])
    checks.slot_load(f"{tag} copy record", copy["record"], BODY_SLOTS["copy record"], where, "eax")
    copied = body_aerofoil_copied(aerofoil)
    if set(copy["moves"]) != {f"0x{offset:02x}" for offset in range(0, int(link["next"]["offset"], 16), 4)}:
        problems.append(f"{tag} copy: its moves do not cover every element dword before the next field")
    for offset, move in copy["moves"].items():
        label = f"{tag} copy + {offset}"
        if move["source"] != copied.get(offset, {}).get("source", offset):
            problems.append(f"{label}: it copies + {move['source']}, the handler's element holds that dword at "
                            f"+ {copied.get(offset, {}).get('source', offset)}")
        loaded = checks.operand(f"{label} load", move["load"], {"kind": "load", "width": "dword", "base": "esi",
                                                                "disp": int(move["source"], 16),
                                                                "register": move["register"]}, where)
        checks.operand(f"{label} store", move["store"], {"kind": "store", "width": "dword", "base": "ecx",
                                                         "disp": int(offset, 16),
                                                         "register": loaded and loaded["register"]}, where)
        checks.ordered(f"{label} after the fill", fill["call"], move["load"], move["store"], copy["link"]["old_head"])
    link = copy["link"]
    checks.operand(f"{tag} copy old head", link["old_head"], {"kind": "load", "width": "dword", "base": "eax",
                                                              "disp": head, "register": "eax"}, where)
    checks.operand(f"{tag} copy next field", link["next_store"], {"kind": "store", "width": "dword", "base": "ecx",
                                                                  "disp": after, "register": "eax"}, where)
    checks.slot_load(f"{tag} copy head record", link["record"], BODY_SLOTS["copy record"], where, "eax")
    if link["head_store"] != listed["store"]:
        problems.append(f"{tag} copy: its head store is not BODY_COPY's list store")
    checks.ordered(f"{tag} copy head link", copy["record"], link["old_head"], link["next_store"], link["record"],
                   link["head_store"])
    walk = copy["walk"]
    checks.operand(f"{tag} copy walk", walk["next"], {"kind": "load", "width": "dword", "base": "esi", "disp": after,
                                                      "register": "esi"}, where)
    checks.exact(f"{tag} copy walk test", walk["test"], "85f6", where)
    checks.jump_to(f"{tag} copy walk repeat", walk["repeat"], "ne", allocation["service"], where)
    checks.ordered(f"{tag} copy walk", link["head_store"], walk["next"], walk["test"], walk["repeat"])
    return problems


def last_writer(order, text, va, register):
    """The last VA before va in order whose instruction writes `register` or is a call (which may write EAX), or None."""
    family = register_family(register)
    return last_before(order, text, va, lambda line: writes_register(line, family)
                       or (family == "eax" and is_call_text(line)))


def body_aerofoil_handler_problems(lines, aerofoil, reached, helpers=None):
    """Check the AEROFOIL handler's reached instructions in the committed loader disassembly against
    BODY_AEROFOIL_ELEMENT: its writes through registers are exactly the mapped stores, movsd, derived stores, next
    field and head (body_aerofoil_loader_writes()); ECX is set only to the allocator's result, and ESI holds it at every
    store through ESI; each movsd run follows the lea instructions that point EDI and ESI into the element, and no std
    is reached; it writes no absolute address; its calls are exactly the allocation, the fill, the mapped reads and the
    helper calls; EBX and EDX reach the enum reader as mapped; each store writes the value its own read returned,
    through its spill and reload; the derived helper gets EAX = element + its offset; the link is as mapped."""
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    tag = aerofoil["tag"]
    problems = []
    text = dict(lines)
    order = instruction_order(lines, reached)
    expected = {va: ("dword", base, 0 if base == "edi" else offset)
                for va, (base, offset) in body_aerofoil_loader_writes(aerofoil).items()}
    writes = body_writes(lines, reached)
    if writes != expected:
        shown = sorted(f"0x{va:08x} [{write[1]} + 0x{write[2]:x}]" for va, write in writes.items()
                       if expected.get(va) != write)
        missing = sorted(f"0x{va:08x}" for va in expected if va not in writes)
        problems.append(f"{tag}: its handler writes {', '.join(shown) or 'nothing'} the map does not, and not "
                        f"{', '.join(missing) or 'nothing'} the map does")
    for write in aerofoil["record_writes"].values():
        if not holds_record(lines, reached, int(write["site"], 16), "eax"):
            problems.append(f"{tag}: its record write at {write['site']} is not through the record")
    element = aerofoil["element"]
    allocation, fill, kept = element["allocation"], element["fill"], element["kept"]
    allocated = int(allocation["call"], 16)
    wanted = {allocated: f"call 0x{helpers['allocator']['span'][0]:x}",
              int(allocation["lookup"], 16): f"call 0x{helpers['allocator lookup']['span'][0]:x}",
              int(fill["call"], 16): f"call 0x{FILL_MEMORY:x}",
              int(aerofoil["enum"]["call"], 16): f"call 0x{ENUM_READER:x}"}
    wanted.update({int(read["call"], 16): f"call 0x{NEXT_TAG_READER:x}" for read in aerofoil["next_tags"]})
    stores = body_aerofoil_stores(aerofoil)
    wanted.update({int(store["read"], 16): f"call 0x{FLOAT_READER:x}" for store in stores.values()
                   if store["reader"] == "float"})
    for name in ("normalize", "length", "cross product"):
        wanted.update({int(va, 16): f"call 0x{helpers[name]['span'][0]:x}" for va in helpers[name]["calls"]})
    calls = {va: text[va] for va in reached if is_call_text(text[va])}
    if calls != wanted:
        problems.append(f"{tag}: its handler calls {sorted((hex(va), call) for va, call in calls.items())}, the map "
                        f"says {sorted((hex(va), call) for va, call in wanted.items())}")
    if text.get(int(allocation["service"], 16)) != "mov eax, 8" or \
            last_writer(order, text, allocated, "eax") != int(allocation["lookup"], 16):
        problems.append(f"{tag}: the allocator does not get the dword 0x004f8f80 loads for EAX = 8")
    for key, register, value in (("size", "edx", f"0x{element['size']:x}"), ("third", "ebx", None)):
        va = int(allocation[key], 16)
        if text.get(va) != (f"mov {register}, {value}" if value else f"xor {register}, {register}") or \
                last_writer(order, text, allocated, register) != va:
            problems.append(f"{tag}: the allocator's {register.upper()} is not set at {allocation[key]}")
    for register, va in kept.items():
        if text.get(int(va, 16)) != f"mov {register}, eax" or last_writer(order, text, int(va, 16), "eax") != allocated:
            problems.append(f"{tag}: {va} does not keep the allocator's result in {register.upper()}")
    called = int(fill["call"], 16)
    for register, key, value in (("ebx", "size", f"0x{element['size']:x}"), ("edx", "value", None)):
        va = int(fill[key], 16)
        if text.get(va) != (f"mov {register}, {value}" if value else f"xor {register}, {register}") or \
                last_writer(order, text, called, register) != va:
            problems.append(f"{tag}: the fill's {register.upper()} is not set at {fill[key]}")
    if last_writer(order, text, called, "eax") != allocated:
        problems.append(f"{tag}: the fill does not get the element in EAX")
    setters = {va for va in reached if writes_register(text[va], "ecx")}
    if setters != {int(kept["ecx"], 16)}:
        problems.append(f"{tag}: its handler sets ECX at {sorted(hex(va) for va in setters)}, not only at {kept['ecx']}")
    if any(text[va] == "std" for va in reached):
        problems.append(f"{tag}: its handler sets the direction flag")
    absolute = sorted(hex(va) for va in reached if ABSOLUTE_WRITE.fullmatch(text[va]))
    if absolute:
        problems.append(f"{tag}: its handler writes absolute addresses at {absolute}")
    for offset, store in stores.items():
        label, site = f"{tag} + {offset}", int(store["site"], 16)
        base, target = store["base"], memory_text(store["base"], int(offset, 16))
        if site < called:
            problems.append(f"{label}: its store at {store['site']} comes before the fill")
        if last_writer(order, text, site, base) != int(kept[base], 16):
            problems.append(f"{label}: {base.upper()} does not hold the element at {store['site']}")
        if store["reader"] == "constant":
            if text.get(site) != f"mov dword ptr {target}, {store['value']}":
                problems.append(f"{label}: {store['site']} ({text.get(site)}) is not mov dword ptr {target}, "
                                f"{store['value']}")
            continue
        read = int(store["read"], 16)
        if text.get(site) != f"mov dword ptr {target}, eax":
            problems.append(f"{label}: {store['site']} ({text.get(site)}) is not mov dword ptr {target}, eax")
        if store["reader"] == "enum":
            if last_writer(order, text, site, "eax") != read:
                problems.append(f"{label}: EAX changes between its read and its store")
            continue
        spill, reload = int(store["spill"], 16), int(store["reload"], 16)
        if last_before(order, text, spill, is_call_text) != read:
            problems.append(f"{label}: the last call before {store['spill']} is not its read at {store['read']}")
        if any(is_x87_text(text[va]) for va in between(order, read, spill)):
            problems.append(f"{label}: another x87 instruction lies between its read and its fstp")
        slot = re.fullmatch(r"fstp dword ptr \[ebp - (0x[0-9a-f]+)\]", text.get(spill, ""))
        if not slot:
            problems.append(f"{label}: {store['spill']} ({text.get(spill)}) is not an fstp to a stack slot")
            continue
        if text.get(reload) != f"mov eax, dword ptr [ebp - {slot[1]}]":
            problems.append(f"{label}: {store['reload']} ({text.get(reload)}) does not reload [ebp - {slot[1]}]")
        if any(stack_write_disp(text[va]) == -int(slot[1], 16) for va in between(order, spill, reload)):
            problems.append(f"{label}: its stack slot is overwritten between {store['spill']} and {store['reload']}")
        if last_writer(order, text, site, "eax") != reload:
            problems.append(f"{label}: EAX changes between its reload and its store")
    enum = aerofoil["enum"]
    read = int(enum["call"], 16)
    for register, key, value in (("ebx", "count", f"0x{BODY_AEROFOIL_KINDS['count']:x}"),
                                 ("edx", "table", f"0x{int(BODY_AEROFOIL_KINDS['table'], 16):x}")):
        va = int(enum[key], 16)
        if text.get(va) != f"mov {register}, {value}" or last_writer(order, text, read, register) != va:
            problems.append(f"{tag}: the enum reader's {register.upper()} is not {value} from {enum[key]}")
    if [va for va in between(order, int(enum["count"], 16), read) if is_call_text(text[va])] != \
            [int(aerofoil["next_tags"][0]["call"], 16)]:
        problems.append(f"{tag}: calls other than its first next-tag read lie between its enum count and its read")
    for destination, run in aerofoil["copies"].items():
        label, base = f"{tag} copy to + {destination}", run["base"]
        edi, esi = int(run["edi"], 16), int(run["esi"], 16)
        sites = [int(va, 16) for va in run["movsd"]]
        if text.get(edi) != f"lea edi, {memory_text(base, int(destination, 16))}" or \
                text.get(esi) != f"lea esi, {memory_text(base, int(run['source'], 16))}":
            problems.append(f"{label}: {run['edi']} and {run['esi']} do not point EDI and ESI at + {destination} and "
                            f"+ {run['source']}")
        if last_writer(order, text, edi, base) != int(kept[base], 16) or \
                last_writer(order, text, esi, base) != int(kept[base], 16):
            problems.append(f"{label}: {base.upper()} does not hold the element at its lea instructions")
        if last_writer(order, text, sites[0], "edi") != edi or last_writer(order, text, sites[0], "esi") != esi or \
                [va for va in order if sites[0] <= va <= sites[-1]] != sites or \
                any(text[va] != "movsd dword ptr es:[edi], dword ptr [esi]" for va in sites):
            problems.append(f"{label}: its movsd run at {run['movsd'][0]} does not follow its lea instructions")
    for offset, derived in aerofoil["derived"].items():
        if derived["where"] != "body loader":
            continue
        for va in derived["sites"]:
            if text.get(int(va, 16)) != f"fstp dword ptr {memory_text(derived['base'], int(offset, 16))}":
                problems.append(f"{tag} derived + {offset}: {va} ({text.get(int(va, 16))}) is not an fstp there")
    call = aerofoil["helper_call"]
    lea = int(call["element"], 16)
    if text.get(lea) != f"lea eax, {memory_text('ecx', call['disp'])}" or \
            last_writer(order, text, int(call["call"], 16), "eax") != lea:
        problems.append(f"{tag}: the cross product does not get EAX = element + 0x{call['disp']:x}")
    for va, arguments in helpers["normalize"]["arguments"].items():
        for register, argument in arguments.items():
            at = int(argument, 16)
            if not re.fullmatch(rf"lea {register}, \[ebp - 0x[0-9a-f]+\]", text.get(at, "")) or \
                    last_writer(order, text, int(va, 16), register) != at:
                problems.append(f"{tag}: the normalize call at {va} does not get {register.upper()} at a stack slot "
                                f"from {argument}")
    link = aerofoil["link"]
    head, after = int(link["record_offset"], 16), int(link["next"]["offset"], 16)
    old, nxt = int(link["old_head"], 16), int(link["next_store"], 16)
    if text.get(old) != f"mov eax, dword ptr [eax + 0x{head:x}]" or not holds_record(lines, reached, old, "eax"):
        problems.append(f"{tag}: {link['old_head']} ({text.get(old)}) does not load the record's list head")
    if last_writer(order, text, nxt, "eax") != old or text.get(nxt) != f"mov dword ptr {memory_text('ecx', after)}, eax":
        problems.append(f"{tag}: {link['next_store']} ({text.get(nxt)}) does not store the old head in the element's "
                        "next field")
    for va in aerofoil["next_tag"]:
        if text.get(int(va, 16)) != f"jmp 0x{int(BODY_DISPATCH['next_tag'], 16):x}":
            problems.append(f"{tag}: {va} ({text.get(int(va, 16))}) is not the jump back to {BODY_DISPATCH['next_tag']}")
    return problems


def body_aerofoil_copy_problems(copy_lines, copy=None, aerofoil=None, helpers=None):
    """Check the body copy's + 0x24 list branch in the committed copy_body_record.asm against BODY_AEROFOIL_COPY: from
    its record test to its walk's jump back, its writes through registers are exactly the mapped stores into the new
    element, its next field and the record's head; the record (in EAX on entry) is tested before any instruction
    writes EAX, and the parent's list head loaded into ESI; ECX is set only to the allocator's result; each store
    writes what its own load read from the parent element (ESI), with no other write to the register between, and
    the fld/fstp pair has no other x87 instruction between; EDI, zeroed before the loop, is written nowhere in it;
    the loop calls only the allocation lookup, the allocator and the fill; the link and the walk are as mapped."""
    copy = BODY_AEROFOIL_COPY if copy is None else copy
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    head, after = int(aerofoil["link"]["record_offset"], 16), int(aerofoil["link"]["next"]["offset"], 16)
    text = dict(copy_lines)
    first, last = int(copy["test"], 16), int(copy["walk"]["repeat"], 16)
    order = [va for va, _ in copy_lines if va <= last]
    region = [va for va in order if va >= first]
    problems = []
    expected = {int(move["store"], 16): ("dword", "ecx", int(offset, 16)) for offset, move in copy["moves"].items()}
    expected[int(copy["link"]["next_store"], 16)] = ("dword", "ecx", after)
    expected[int(copy["link"]["head_store"], 16)] = ("dword", "eax", head)
    writes = body_writes(copy_lines, set(region))
    if writes != expected:
        shown = sorted(f"0x{va:08x} [{write[1]} + 0x{write[2]:x}]" for va, write in writes.items()
                       if expected.get(va) != write)
        missing = sorted(f"0x{va:08x}" for va in expected if va not in writes)
        problems.append(f"the body copy's + 0x{head:x} list branch writes {', '.join(shown) or 'nothing'} the map "
                        f"does not, and not {', '.join(missing) or 'nothing'} the map does")
    guards = {copy["test"]: f"cmp dword ptr [eax + 0x{head:x}], 0",
              copy["parent"]: f"mov eax, dword ptr [ebp - 0x{-BODY_SLOTS['copy parent']:x}]",
              copy["parent_list"]: f"mov esi, dword ptr [eax + 0x{head:x}]",
              copy["parent_test"]: "test esi, esi", copy["zero"]: "xor edi, edi"}
    for va, want in guards.items():
        if text.get(int(va, 16)) != want:
            problems.append(f"the body copy's list branch: {va} ({text.get(int(va, 16))}) is not {want}")
    if any(writes_register(text[va], "eax") for va in order if va < first):
        problems.append("the body copy writes EAX before its list test, so it may not test the record")
    for va in (copy["skip"], copy["parent_empty"]):
        if not re.fullmatch(r"j(?:ne|e) 0x[0-9a-f]+", text.get(int(va, 16), "")) or \
                int(text[int(va, 16)].split()[1], 16) <= last:
            problems.append(f"the body copy's list branch: {va} ({text.get(int(va, 16))}) does not skip past the loop")
    start = int(copy["allocation"]["service"], 16)
    loop = [va for va in region if va >= start]
    allocated = int(copy["allocation"]["call"], 16)
    wanted = {int(copy["allocation"]["lookup"], 16): f"call 0x{helpers['allocator lookup']['span'][0]:x}",
              allocated: f"call 0x{helpers['allocator']['span'][0]:x}",
              int(copy["fill"]["call"], 16): f"call 0x{FILL_MEMORY:x}"}
    calls = {va: text[va] for va in region if is_call_text(text[va])}
    if calls != wanted:
        problems.append(f"the body copy's list branch calls {sorted(calls.items())}, the map says "
                        f"{sorted(wanted.items())}")
    element = int(copy["fill"]["element"], 16)
    if {va for va in region if writes_register(text[va], "ecx")} != {element} or \
            text.get(element) != "mov ecx, eax" or last_writer(order, text, element, "eax") != allocated:
        problems.append("the body copy's list branch does not keep only the allocator's result in ECX")
    if any(writes_register(text[va], "edi") for va in loop):
        problems.append("the body copy's list loop writes EDI, which it passes as 0")
    if {va for va in region if writes_register(text[va], "esi")} != {int(copy["parent_list"], 16),
                                                                    int(copy["walk"]["next"], 16)}:
        problems.append("the body copy's list branch sets ESI other than to the parent's elements")
    for offset, move in copy["moves"].items():
        load, store = int(move["load"], 16), int(move["store"], 16)
        source, target = memory_text("esi", int(move["source"], 16)), memory_text("ecx", int(offset, 16))
        if move["register"] == "st0":
            ok = text.get(load) == f"fld dword ptr {source}" and text.get(store) == f"fstp dword ptr {target}" and \
                not any(is_x87_text(text[va]) for va in between(order, load, store))
        else:
            register = move["register"]
            ok = (text.get(load) == f"mov {register}, dword ptr {source}"
                  and text.get(store) == f"mov dword ptr {target}, {register}"
                  and last_writer(order, text, store, register) == load)
        if not ok:
            problems.append(f"the body copy's + {offset} move ({text.get(load)}; {text.get(store)}) does not copy "
                            f"+ {move['source']} of the parent element")
    link, walk = copy["link"], copy["walk"]
    record = int(copy["record"], 16)
    old, nxt, again = (int(link[key], 16) for key in ("old_head", "next_store", "record"))
    slot = f"mov eax, dword ptr [ebp - 0x{-BODY_SLOTS['copy record']:x}]"
    if text.get(record) != slot or text.get(again) != slot or last_writer(order, text, old, "eax") != record or \
            text.get(old) != f"mov eax, dword ptr [eax + 0x{head:x}]" or last_writer(order, text, nxt, "eax") != old or \
            last_writer(order, text, int(link["head_store"], 16), "eax") != again:
        problems.append("the body copy's list branch does not link each new element at the record's head")
    checks = {walk["next"]: f"mov esi, dword ptr {memory_text('esi', after)}", walk["test"]: "test esi, esi",
              walk["repeat"]: f"jne 0x{start:x}"}
    for va, want in checks.items():
        if text.get(int(va, 16)) != want:
            problems.append(f"the body copy's list walk: {va} ({text.get(int(va, 16))}) is not {want}")
    return problems


def body_aerofoil_helper_problems(exports, helpers=None, keepers=None):
    """Check the routines the AEROFOIL handler and the body copy's list branch call, from their committed exports
    (exports maps a BODY_AEROFOIL_HELPERS or BODY_AEROFOIL_KEEPERS name to its asm_lines()): the allocator lookup is one
    load of EAX and a ret; the allocator saves ECX, ESI and EDI on every return and writes memory through no register;
    normalize saves ECX, sets it only from EAX and writes only its three mapped stores through it; length writes no
    memory and no ECX; the cross product writes only its four mapped stores through EAX and no EAX or ECX; none of the
    last three calls anything; and each keeper saves its registers on every return."""
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    keepers = BODY_AEROFOIL_KEEPERS if keepers is None else keepers
    problems = []
    lookup = exports["allocator lookup"]
    if [text for _, text in lookup[:2]] != ["mov eax, dword ptr [eax*4 + 0x8e3830]", "ret"]:
        problems.append("the allocator lookup at 0x004f8f80 is not one load of EAX and a ret")
    allocator = exports["allocator"]
    for register in ("ecx", "esi", "edi"):
        if not register_saved(allocator, register):
            problems.append(f"the allocator does not save and restore {register.upper()} on every return")
    if body_writes(allocator, {va for va, _ in allocator}):
        problems.append("the allocator writes memory through a register")
    for name, base in (("normalize", "ecx"), ("length", None), ("cross product", "eax")):
        lines = exports[name]
        text = dict(lines)
        expected = {int(va, 16): ("dword", base, int(offset, 16)) for offset, va in helpers[name]["writes"].items()}
        found = body_writes(lines, set(text))
        if found != expected:
            problems.append(f"the {name} helper writes {sorted((hex(va), *write) for va, write in found.items())}, "
                            f"the map says {sorted((hex(va), *write) for va, write in expected.items())}")
        if any(is_call_text(line) for _, line in lines):
            problems.append(f"the {name} helper calls another routine")
        if name == "normalize":
            setters = [va for va, line in lines if writes_register(line, "ecx") and line != "pop ecx"]
            if not register_saved(lines, "ecx") or setters != [int(helpers[name]["destination"], 16)] or \
                    text[setters[0]] != "mov ecx, eax":
                problems.append("the normalize helper does not keep the caller's ECX and write through ECX = EAX only")
        elif any(writes_register(line, "ecx") for _, line in lines):
            problems.append(f"the {name} helper writes ECX")
        if name == "cross product" and any(writes_register(line, "eax") for _, line in lines):
            problems.append("the cross product helper writes EAX, through which it stores")
    for where, keeper in keepers.items():
        for register in keeper["saves"]:
            if not register_saved(exports[where], register):
                problems.append(f"the {where} does not save and restore {register.upper()} on every return")
    return problems


def load_body_aerofoil_exports(selected=None):
    """The committed exports body_aerofoil_helper_problems() reads, by BODY_AEROFOIL_HELPERS and BODY_AEROFOIL_KEEPERS
    name, from selected (by default analysis/selected); each is cut to its span."""
    exports = {}
    for name, entry in {**BODY_AEROFOIL_HELPERS, **BODY_AEROFOIL_KEEPERS}.items():
        start, end = entry["span"]
        exports[name] = [(va, text) for va, text in load_selected_lines(entry["file"], selected) if start <= va < end]
    return exports


def body_aerofoil_dispatch_problems(lines, aerofoil=None, dispatch=None, copy_lines=None, exports=None):
    """List every way the committed disassembly disagrees with BODY_AEROFOIL_ELEMENT and BODY_AEROFOIL_COPY: follows
    the loader's compare tree (lines, the committed load_body_database.asm) to the AEROFOIL handler and checks what it
    reaches (body_aerofoil_handler_problems()), the body copy's list branch (copy_lines, copy_body_record.asm;
    body_aerofoil_copy_problems()) and the routines they call (exports, load_body_aerofoil_exports();
    body_aerofoil_helper_problems())."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    dispatch = BODY_DISPATCH if dispatch is None else dispatch
    head, next_tag, default = (int(dispatch[key], 16) for key in ("head", "next_tag", "default"))
    problems = []
    _, reached = follow_dispatch(lines, aerofoil["id"], head, next_tag, default)
    if reached is None:
        problems.append(f"{aerofoil['tag']} (0x{aerofoil['id']:x}) reaches the body loader's default branch, not its "
                        "handler")
    else:
        problems += body_aerofoil_handler_problems(lines, aerofoil, reached)
    copy_lines = load_selected_lines("copy_body_record.asm") if copy_lines is None else copy_lines
    problems += body_aerofoil_copy_problems(copy_lines, aerofoil=aerofoil)
    problems += body_aerofoil_helper_problems(load_body_aerofoil_exports() if exports is None else exports)
    return problems


def body_aerofoil_layout_problems(header, aerofoil=None):
    """List every way Fr3BodyAerofoil in recovered/fr3_database_layouts.h disagrees with BODY_AEROFOIL_ELEMENT: each
    mapped offset's field, asserted, the size, every dword of the element mapped, and both list links (the record's
    + 0x24 and the element's next field) typed Fr3BodyAerofoilAddress."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    element = aerofoil["element"]
    fields = body_aerofoil_layout_fields(aerofoil)
    problems = layout_problems(header, element["struct"], element["size"],
                               [(label, offset, field, 4) for label, offset, field in fields])
    mapped = {int(offset, 16) for _, offset, _ in fields}
    if mapped != set(range(0, element["size"], 4)):
        problems.append(f"{element['struct']}: the map leaves {sorted(set(range(0, element['size'], 4)) - mapped)} "
                        "unmapped")
    for name, field in (("Fr3BodyRecord", aerofoil["record_writes"][aerofoil["link"]["record_offset"]]["field"]),
                          (element["struct"], aerofoil["link"]["next"]["field"])):
        end = header.find(f"}} {name};")
        body = header[:end].rsplit("typedef struct {", 1)[-1] if end >= 0 else ""
        if not re.search(rf"\bFr3BodyAerofoilAddress {field};", body):
            problems.append(f"{name}.{field} is not typed Fr3BodyAerofoilAddress")
    return problems


def body_aerofoil_kind(word, kinds=None):
    """(the value the enum reader returns for an AEROFOIL :TYPE word, whether a BODY_AEROFOIL_KINDS entry matched)."""
    return body_mass_kind(word, BODY_AEROFOIL_KINDS if kinds is None else kinds)


def body_aerofoil_element(block, aerofoil=None, kinds=None, helpers=None):
    """One AEROFOIL block as the handler stores it: every element offset it writes, in offset order, with what it
    gets. The :TYPE word with the index the enum reader returns (`stored`, or `returned` with `listed: false` for a
    word no entry matches); each :POSITION number with its line, the line's position (1-4), its index in the line, its
    token as written and its value; each 0; each movsd copy with the offset it copies (`copy_of`) and that value; and
    each derived offset with the sites that write it, the routine they lie in and what body_aerofoil_derived() gives
    for it from the block's four :POSITION lines."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    declarations = block["declarations"]
    stores = {}
    for offset, store in body_aerofoil_stores(aerofoil).items():
        stored = {"offset": offset, "field": store["field"], "site": store["site"]}
        if store["reader"] == "enum":
            word = declarations[0]["values"][0]
            index, listed = body_aerofoil_kind(word, kinds)
            stored.update({"line": declarations[0]["line"], "word": word, "stored" if listed else "returned": index,
                           "listed": listed})
        else:
            line = declarations[1 + store["position"]]
            stored.update({"line": line["line"], "position": store["position"] + 1})
            if store["reader"] == "constant":
                stored["stored"] = store["value"]
            else:
                stored.update({"value_index": store["index"], "written": line["written"][store["index"]],
                               "value": line["values"][store["index"]]})
        stores[offset] = stored
    for offset, copied in body_aerofoil_copied(aerofoil).items():
        source = stores[copied["source"]]
        stores[offset] = {"offset": offset, "field": copied["field"], "site": copied["site"],
                          "copy_of": copied["source"],
                          **{key: source[key] for key in ("line", "position", "value_index", "written", "value",
                                                          "stored") if key in source}}
    values = body_aerofoil_derived(body_aerofoil_positions(block, exact=True))
    for offset, derived in aerofoil["derived"].items():
        routine = BODY_LOADER_SPAN[0] if derived["where"] == "body loader" else helpers[derived["where"]]["span"][0]
        stores[offset] = {"offset": offset, "field": derived["field"], "sites": derived["sites"],
                          "routine": f"0x{routine:08x}", **values[offset]}
    return {"line": block["line"], "stores": [stores[offset] for offset in sorted(stores, key=lambda key: int(key, 16))]}


def resolve_body_aerofoils(records, aerofoil=None, kinds=None):
    """Return, for every body, its AEROFOIL list as the loader leaves it, by replaying the handler and INHERIT_TYPE's
    copy in file order.

    Each record's + 0x24 starts at 0 (the record allocator's zero fill). Each AEROFOIL block links a new element at
    the head. At INHERIT_TYPE the copy runs only when the record's list is empty: it walks the parent's list from its
    head and links a copy of each element at the head, so the copies run in the reverse of the parent's list order;
    when the record already has elements, or the parent has none, it copies nothing. Each entry gives the record's own
    blocks (`elements`, body_aerofoil_element(), and `file_order`), its whole list from the head (`loader_order`: each
    element's source record and block line, the `path` of records it was copied along and its `derived` offsets, which
    the copy moves dword for dword, so a copied element's are its source block's), and `provenance`: "own",
    "copied", "both" or "none". An inheriting body's `inherit_type` adds its line, its parent, which own blocks come
    before and after it, and what the copy did (`copied`: the number of elements, and `skipped` with the reason).
    """
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    lists, resolved = {}, {}
    for record in records:
        name = record["type"]
        inherit = record["fields"].get("INHERIT_TYPE")
        events = [(block["line"], block) for block in record["aerofoils"]]
        if inherit is not None:
            events.append((inherit["line"], None))
        current, copied, skipped = [], 0, None
        elements = [body_aerofoil_element(block, aerofoil, kinds) for block in record["aerofoils"]]
        derived = {element["line"]: [{key: value for key, value in store.items()
                                      if key not in ("field", "sites", "routine")}
                                     for store in element["stores"] if store["offset"] in aerofoil["derived"]]
                   for element in elements}
        for line, block in sorted(events, key=lambda event: event[0]):
            if block is not None:
                current.insert(0, {"record": name, "line": line, "path": [name], "derived": derived[line]})
                continue
            parent = inherit["values"][0]
            if parent not in lists:
                raise TextDatabaseError(line, f"{name!r} inherits {parent!r}, which is not an earlier record")
            if current:
                skipped = "the record's list is not empty"
            elif not lists[parent]:
                skipped = "the parent's list is empty"
            for element in lists[parent] if not current else []:
                current.insert(0, {**element, "path": [name, *element["path"]]})
                copied += 1
        lists[name] = current
        own = {element["record"] == name for element in current}
        entry = {"elements": elements,
                 "file_order": [block["line"] for block in record["aerofoils"]],
                 "loader_order": current,
                 "provenance": {frozenset(): "none", frozenset({True}): "own", frozenset({False}): "copied",
                                frozenset({True, False}): "both"}[frozenset(own)]}
        if inherit is not None:
            entry["inherit_type"] = {"line": inherit["line"], "parent": inherit["values"][0],
                                     "before": [line for line in entry["file_order"] if line < inherit["line"]],
                                     "after": [line for line in entry["file_order"] if line > inherit["line"]],
                                     "copied": copied, **({"skipped": skipped} if skipped else {})}
        resolved[name] = entry
    return resolved


def body_aerofoils_by_recursion(records):
    """Derive each body's AEROFOIL list a second way, parent first: [(source record, block line)] from the head.

    Without INHERIT_TYPE the list is the record's blocks in reverse file order. With it, the blocks after
    INHERIT_TYPE, in reverse file order, come first; then, when blocks come before INHERIT_TYPE, those in reverse file
    order, and otherwise the parent's list reversed.
    """
    by_name = {record["type"]: record for record in records}

    def chain(name):
        record = by_name[name]
        own = [block["line"] for block in record["aerofoils"]]
        inherit = record["fields"].get("INHERIT_TYPE")
        if inherit is None:
            return [(name, line) for line in reversed(own)]
        before = [line for line in own if line < inherit["line"]]
        after = [(name, line) for line in reversed(own) if line > inherit["line"]]
        return after + ([(name, line) for line in reversed(before)] if before
                        else list(reversed(chain(inherit["values"][0]))))

    return {record["type"]: chain(record["type"]) for record in records}


def check_body_aerofoils(records, resolved):
    """Compare resolve_body_aerofoils() with body_aerofoils_by_recursion(); refuse any difference."""
    expected = body_aerofoils_by_recursion(records)
    require(set(resolved) == set(expected), "Body AEROFOIL list record set mismatch")
    for name, chain in expected.items():
        found = [(element["record"], element["line"]) for element in resolved[name]["loader_order"]]
        require(found == chain, f"Body AEROFOIL list disagrees with the parent-first derivation: {name}")


def unlisted_aerofoil_words(records, kinds=None):
    """Return [(record, line, word)] for each AEROFOIL :TYPE word no BODY_AEROFOIL_KINDS entry matches."""
    return [(record["type"], block["declarations"][0]["line"], block["declarations"][0]["values"][0])
            for record in records for block in record["aerofoils"]
            if not body_aerofoil_kind(block["declarations"][0]["values"][0], kinds)[1]]


AEROFOIL_POINTER_OPERAND = re.compile(r"(\w+) \+ (\d+)\Z")
AEROFOIL_PLAIN_OPERAND = re.compile(r"e[a-z]{2}|st\(\d\)|0x[0-9a-f]+|\d+")
AEROFOIL_HELPERS = ("normalize", "length", "cross product")


def body_aerofoil_element_fields(aerofoil=None):
    """{field: element offset} for every BODY_AEROFOIL_ELEMENT store and derived field."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    fields = {store["field"]: int(offset, 16) for offset, store in body_aerofoil_stores(aerofoil).items()}
    fields.update({derived["field"]: int(offset, 16) for offset, derived in aerofoil["derived"].items()})
    return fields


def body_aerofoil_arithmetic_program(arithmetic=None, aerofoil=None, helpers=None, constant=None):
    """Return {routine: {va: instruction text}} for BODY_AEROFOIL_ARITHMETIC's handler steps (routine "body loader")
    and each helper's steps, rendered from the map as capstone writes them: element fields through ECX at the offsets
    BODY_AEROFOIL_ELEMENT gives, stack slots through EBP, `half` at BODY_AEROFOIL_FLOAT_CONSTANT's address, a helper's
    pointer operands through the register its `pointers` name and each call to the helper's entry."""
    arithmetic = BODY_AEROFOIL_ARITHMETIC if arithmetic is None else arithmetic
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    constant = BODY_AEROFOIL_FLOAT_CONSTANT if constant is None else constant
    fields, slots = body_aerofoil_element_fields(aerofoil), arithmetic["slots"]

    def render(mnemonic, operands, pointers):
        shown = []
        for operand in operands:
            pointer = AEROFOIL_POINTER_OPERAND.fullmatch(operand)
            if mnemonic == "call":
                if operand not in helpers:
                    raise ValueError(f"a call to the unknown helper {operand!r}")
                shown.append(f"0x{helpers[operand]['span'][0]:x}")
                continue
            if operand in fields:
                memory = capstone_memory("ecx", fields[operand])
            elif operand in slots:
                memory = capstone_memory("ebp", slots[operand])
            elif operand == "half":
                memory = f"dword ptr [0x{va_int(constant['va']):x}]"
            elif pointer and pointer[1] in pointers:
                memory = capstone_memory(pointers[pointer[1]], int(pointer[2]))
            elif AEROFOIL_PLAIN_OPERAND.fullmatch(operand):
                shown.append(operand)
                continue
            else:
                raise ValueError(f"the unknown operand {operand!r}")
            shown.append(memory.removeprefix("dword ptr ") if mnemonic == "lea" else memory)
        return f"{mnemonic} {', '.join(shown)}" if shown else mnemonic

    programs = {}
    routines = [("body loader", arithmetic["steps"], {})]
    routines += [(name, helper["steps"], helper["pointers"]) for name, helper in arithmetic["helpers"].items()]
    for routine, steps, pointers in routines:
        program = programs.setdefault(routine, {})
        for va, mnemonic, operands in steps:
            if va_int(va) in program:
                raise ValueError(f"{va} is mapped twice")
            program[va_int(va)] = render(mnemonic, operands, pointers)
    return programs


def body_aerofoil_position_sites(aerofoil=None):
    """The handler VAs BODY_AEROFOIL_ELEMENT maps for its :POSITION stores (read, spill, reload, store) and its link."""
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    sites = {va_int(store[key]) for store in body_aerofoil_stores(aerofoil).values()
             for key in ("read", "spill", "reload", "site") if key in store and store["reader"] != "enum"}
    link = aerofoil["link"]
    return sites | {va_int(link[key]) for key in ("record", "old_head", "next_store", "head_store")}


# Exceptions the x87 can raise in the AEROFOIL arithmetic besides precision (inexact), by IEEE name. Whether each traps
# depends on the exception masks in the x87 control word at load time, which are not established.
X87_CONDITIONS = ("denormal operand", "invalid operation", "zero divide", "overflow", "underflow")
FLOAT32_MAX = Fraction((1 << 24) - 1) * Fraction(2) ** 104
FLOAT32_MIN_NORMAL = Fraction(1, 1 << 126)


def x87_sqrt(value, bits):
    """The square root of a positive exact rational rounded to `bits` significant bits, ties to even, with the
    x87's wide exponent range: an exact integer square root of the value scaled to `bits` bits and an exact
    comparison with the halfway point."""
    exponent = value.numerator.bit_length() - value.denominator.bit_length()
    if Fraction(2) ** exponent > value:
        exponent -= 1
    shift = bits - 1 - exponent // 2  # sqrt(value) lies in [2 ** (exponent // 2), 2 ** (exponent // 2 + 1))
    scaled = value * Fraction(2) ** (2 * shift)
    root = math.isqrt(scaled.numerator // scaled.denominator)
    above, halfway = 4 * scaled.numerator, (4 * root * root + 4 * root + 1) * scaled.denominator
    if above > halfway or (above == halfway and root % 2):
        root += 1
    return root / Fraction(2) ** shift


class X87Arithmetic:
    """The x87 arithmetic the AEROFOIL handler and its helpers use, in exact rationals at one precision control.

    A register value is (exact rational or None, negative zero). Every fadd, fsub, fmul, fdivr and fsqrt result is
    rounded to `precision` significant bits (X87_PRECISIONS), ties to even, with the x87's exponent range, so none of
    them overflows or underflows on float32 operands; fld of a float32 and fabs are exact. Signed zeros follow IEEE
    754 (round to nearest: x - x is +0.0, a product's zero takes the product's sign, sqrt(-0.0) is -0.0). fstp to a
    float32 rounds the register value once more (float32_nearest()). `raised` collects every exception condition
    besides precision, as IEEE 754 and the x87 define them: an operand loaded from a subnormal float32 (denormal
    operand), 1/0 (zero divide), 0/0 or the square root of a negative number (invalid operation), and a float32 store
    whose value, rounded to 24 bits with an unbounded exponent, is above the largest float32 (overflow) or nonzero
    below the smallest normal one (underflow, whether or not the stored value is exact). A zero divide, invalid
    operation or overflow leaves no value (None); a store of None is None.
    """

    def __init__(self, precision):
        if precision not in X87_PRECISIONS:
            raise ValueError(f"{precision} is not an x87 precision control")
        self.precision, self.raised = precision, set()

    @staticmethod
    def integer(value):
        return value & 0xffffffff

    @staticmethod
    def constant(bits):
        return bits

    def load(self, bits):
        if bits is None:
            return (None, False)
        if (bits >> FLOAT32_MANTISSA) & 0xff == 0 and bits & ((1 << FLOAT32_MANTISSA) - 1):
            self.raised.add("denormal operand")
        return (float32_exact(bits), bits == 0x80000000)

    def store(self, value):
        exact, negative_zero = value
        if exact is None:
            return None
        if exact == 0:
            return 0x80000000 if negative_zero else 0
        rounded = abs(x87_round(exact, 24))
        if rounded > FLOAT32_MAX:
            self.raised.add("overflow")
            return None
        if rounded < FLOAT32_MIN_NORMAL:
            self.raised.add("underflow")
        return float32_nearest(exact)

    def round(self, exact):
        return (x87_round(exact, self.precision), False)

    @staticmethod
    def negative(value):
        return value[0] < 0 or (value[0] == 0 and value[1])

    @staticmethod
    def one():
        return (Fraction(1), False)

    def add(self, a, b):
        if a[0] is None or b[0] is None:
            return (None, False)
        exact = a[0] + b[0]
        if exact == 0:
            return (Fraction(0), a[0] == 0 and b[0] == 0 and a[1] and b[1])
        return self.round(exact)

    def subtract(self, a, b):
        if b[0] is None:
            return (None, False)
        return self.add(a, (-b[0], not b[1] if b[0] == 0 else False))

    def multiply(self, a, b):
        if a[0] is None or b[0] is None:
            return (None, False)
        exact = a[0] * b[0]
        if exact == 0:
            return (Fraction(0), self.negative(a) != self.negative(b))
        return self.round(exact)

    def divide(self, a, b):
        if a[0] is None or b[0] is None:
            return (None, False)
        if b[0] == 0:
            self.raised.add("invalid operation" if a[0] == 0 else "zero divide")
            return (None, False)
        exact = a[0] / b[0]
        if exact == 0:
            return (Fraction(0), self.negative(a) != self.negative(b))
        return self.round(exact)

    def sqrt(self, a):
        if a[0] is None:
            return (None, False)
        if a[0] < 0:
            self.raised.add("invalid operation")
            return (None, False)
        return a if a[0] == 0 else (x87_sqrt(a[0], self.precision), False)

    @staticmethod
    def absolute(a):
        return (None, False) if a[0] is None else (abs(a[0]), False)

    def mark(self, bits):
        """What an element store leaves: the dword and every condition raised before it."""
        return (bits, frozenset(self.raised))


class X87Names:
    """The same operations on names: what run_body_aerofoil_arithmetic() computes, as an expression. A :POSITION
    number is ("p", line, index), an integer dword ("int", value), the float constant ("half",) and 1.0 ("1",); fstp
    wraps a computed value in ("f32", ...); the operands of + and * are sorted, since rounding is commutative."""

    @staticmethod
    def integer(value):
        return ("int", value)

    @staticmethod
    def constant(bits):
        return ("half",)

    @staticmethod
    def load(value):
        return value

    @staticmethod
    def store(value):
        return value if value[0] in ("p", "int", "half", "f32") else ("f32", value)

    @staticmethod
    def one():
        return ("1",)

    @staticmethod
    def add(a, b):
        return ("+", *sorted((a, b), key=repr))

    @staticmethod
    def subtract(a, b):
        return ("-", a, b)

    @staticmethod
    def multiply(a, b):
        return ("*", *sorted((a, b), key=repr))

    @staticmethod
    def divide(a, b):
        return ("/", a, b)

    @staticmethod
    def sqrt(a):
        return ("sqrt", a)

    @staticmethod
    def absolute(a):
        return ("abs", a)

    @staticmethod
    def mark(value):
        return value


def x87_name_text(expression):
    """An X87Names expression as infix text, for problem reports."""
    kind = expression[0]
    if kind == "p":
        return f"p{expression[1]}.{'xyzw'[expression[2]]}"
    if kind == "int":
        return str(expression[1])
    if kind in ("half", "1"):
        return {"half": "0.5", "1": "1"}[kind]
    if kind in ("f32", "sqrt", "abs"):
        return f"{kind}({x87_name_text(expression[1])})"
    return f"({x87_name_text(expression[1])} {kind} {x87_name_text(expression[2])})"


AEROFOIL_MEMORY = re.compile(r"(?:dword ptr )?\[(?:(e[a-z]{2})(?: ([+-]) (0x[0-9a-f]+|\d+))?|0x([0-9a-f]+))\]\Z")
AEROFOIL_X87_REGISTER = re.compile(r"st\(([0-7])\)\Z")


def body_aerofoil_arithmetic_entry(lines, arithmetic=None, aerofoil=None):
    """What the handler holds when it reaches BODY_AEROFOIL_ARITHMETIC's span, from BODY_AEROFOIL_ELEMENT and the
    committed lines: ({"eax": (line, index)}, {stack slot: (line, index) or "record"}). EAX holds the :POSITION number
    whose reload comes before the span and whose store comes in it; each number reloaded inside the span is in the
    stack slot its spill (fstp) wrote; the record is at BODY_RECORD_SLOT. Raises ValueError if a spill is not an fstp
    to a stack slot."""
    arithmetic = BODY_AEROFOIL_ARITHMETIC if arithmetic is None else arithmetic
    start = arithmetic["span"][0]
    text = dict(lines)
    registers, slots = {}, {BODY_RECORD_SLOT: "record"}
    for store in body_aerofoil_stores(aerofoil).values():
        if store["reader"] != "float":
            continue
        number = (store["position"] + 1, store["index"])
        if va_int(store["reload"]) < start <= va_int(store["site"]):
            registers["eax"] = number
        elif va_int(store["reload"]) >= start:
            spill = re.fullmatch(r"fstp dword ptr \[ebp - (0x[0-9a-f]+)\]", text.get(va_int(store["spill"]), ""))
            if not spill:
                raise ValueError(f"the spill at {store['spill']} is not an fstp to a stack slot")
            slots[-int(spill[1], 16)] = number
    return registers, slots


def run_body_aerofoil_arithmetic(lines, exports, domain, positions, arithmetic=None, aerofoil=None, helpers=None,
                                 constant=None, limit=10_000):
    """Execute the committed AEROFOIL handler range (BODY_AEROFOIL_ARITHMETIC's span of lines, load_body_database.asm's
    asm_lines()) and the helpers it calls (exports: their asm_lines() by BODY_AEROFOIL_HELPERS name) on one element,
    in `domain` (X87Arithmetic or X87Names); return (stores, problems).

    positions maps (line 1-4, index 0-2) to each :POSITION number as the domain loads it (float32 bits, or a name);
    the element holds them, and the 0 after each line, at the offsets BODY_AEROFOIL_ELEMENT gives. The entry registers
    and stack slots are body_aerofoil_arithmetic_entry()'s. A small machine for exactly the instructions the range
    uses: pointers into the element, the handler's frame and the machine stack, push, pop, mov, lea, xor, sub esp,
    call and ret into the helpers, and the x87 stack (fld, fld1, fstp, fadd, fsub, fmul with a float32 operand, the
    register forms of fmul, faddp, fsubp, fmulp and fdivrp, fxch, fabs, fsqrt) with the domain's arithmetic.

    `stores` gives {element offset: domain.mark(dword)} for every element dword written in the range (the last
    write). `problems` lists every access the maps do not allow, and the run stops at any instruction it cannot
    execute: an element write that is not a BODY_AEROFOIL_ELEMENT store or derived site, an element offset read before
    it is written, a stack slot outside BODY_AEROFOIL_ARITHMETIC's `slots` and the entry's, or one read before any
    write, a data read other than the float constant, any other memory, an x87 stack over 8 registers or popped empty,
    a call to anything but a helper entry, and an x87 stack or machine stack not back where it started at the span's
    end.
    """
    arithmetic = BODY_AEROFOIL_ARITHMETIC if arithmetic is None else arithmetic
    aerofoil = BODY_AEROFOIL_ELEMENT if aerofoil is None else aerofoil
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    constant = BODY_AEROFOIL_FLOAT_CONSTANT if constant is None else constant
    start, end = arithmetic["span"]
    text, following = {}, {}
    for routine in (lines, *(exports[name] for name in arithmetic["helpers"])):
        text.update(routine)
        following.update({va: routine[index + 1][0] for index, (va, _) in enumerate(routine[:-1])})
    entries = {helpers[name]["span"][0] for name in arithmetic["helpers"]}
    stores_map = body_aerofoil_stores(aerofoil)
    allowed = {(va_int(store["site"]), int(offset, 16)) for offset, store in stores_map.items()}
    allowed |= {(va_int(va), int(offset, 16)) for offset, derived in aerofoil["derived"].items()
                for va in derived["sites"]}
    problems, stores, fpu = [], {}, []
    try:
        registers, entry_slots = body_aerofoil_arithmetic_entry(lines, arithmetic, aerofoil)
    except ValueError as error:
        return stores, [f"the AEROFOIL arithmetic's entry is not established: {error}"]

    def number(item):
        return ("data", positions[item]) if isinstance(item, tuple) else ("ptr", "record", 0)

    memory = {}
    for offset, store in stores_map.items():
        if store["reader"] == "float":
            memory[("element", int(offset, 16))] = ("data", positions[(store["position"] + 1, store["index"])])
        elif store["reader"] == "constant":
            memory[("element", int(offset, 16))] = ("data", domain.integer(store["value"]))
    memory.update({("frame", slot): number(item) for slot, item in entry_slots.items()})
    regs = {"ecx": ("ptr", "element", 0), "ebp": ("ptr", "frame", 0), "esp": ("ptr", "stack", 0),
            **{register: number(item) for register, item in registers.items()}}
    slots = set(arithmetic["slots"].values()) | set(entry_slots)
    data = va_int(constant["va"])

    class Stop(Exception):
        pass

    def fail(va, message):
        problems.append(f"the AEROFOIL arithmetic {message} at 0x{va:08x} ({text[va]})")
        raise Stop

    def register(va, name):
        if name not in regs:
            fail(va, f"uses {name.upper()}, which holds nothing it set")
        return regs[name]

    def address(va, operand):
        match = AEROFOIL_MEMORY.fullmatch(operand)
        if not match:
            fail(va, f"has the operand {operand!r}, which is not memory")
        if match[4]:
            return ("data", int(match[4], 16))
        held = register(va, match[1])
        if held[0] != "ptr":
            fail(va, f"addresses memory through {match[1].upper()}, which holds no pointer")
        disp = int(match[3], 0) * (-1 if match[2] == "-" else 1) if match[3] else 0
        return (held[1], held[2] + disp)

    def check_slot(va, where, action):
        if where[0] in ("stack", "record") or (where[0] == "data" and action == "writes"):
            fail(va, f"{action} {where[0]} memory")
        if where[0] == "frame" and where[1] not in slots:
            fail(va, f"{action} the stack slot EBP - 0x{-where[1]:x}, which the map does not name")

    def read(va, operand):
        where = address(va, operand)
        check_slot(va, where, "reads")
        if where[0] == "data":
            if where[1] != data:
                fail(va, f"reads 0x{where[1]:08x}, which is not the float constant")
            return ("data", domain.constant(int.from_bytes(bytes.fromhex(constant["bytes"]), "little")))
        if where not in memory:
            fail(va, f"reads {'element + 0x%02x' % where[1] if where[0] == 'element' else 'EBP - 0x%x' % -where[1]} "
                     "before any write")
        return memory[where]

    def write(va, operand, value):
        where = address(va, operand)
        check_slot(va, where, "writes")
        if where[0] == "element":
            if (va, where[1]) not in allowed:
                fail(va, f"writes element + 0x{where[1]:02x}, which is not a mapped store")
            stores[where[1]] = domain.mark(value[1])
        memory[where] = value

    def value(va, held):
        if held[0] != "data":
            fail(va, "uses a pointer as a number")
        return held[1]

    def x87(va, index):
        if index >= len(fpu):
            fail(va, f"reads ST({index}) of an x87 stack holding {len(fpu)}")
        return fpu[index]

    def push(va, item):
        if len(fpu) == 8:
            fail(va, "overflows the x87 stack")
        fpu.insert(0, item)

    def pop(va):
        x87(va, 0)
        return fpu.pop(0)

    def stack(va, shift):
        held = register(va, "esp")
        regs["esp"] = ("ptr", "stack", held[2] + shift)
        return held[2] + shift

    binary = {"fadd": domain.add, "fsub": domain.subtract, "fmul": domain.multiply}
    popping = {"faddp": lambda a, b: domain.add(a, b), "fsubp": lambda a, b: domain.subtract(a, b),
               "fmulp": lambda a, b: domain.multiply(a, b), "fdivrp": lambda a, b: domain.divide(b, a)}
    va = start
    try:
        for _ in range(limit):
            if va == end:
                break
            if va not in text:
                problems.append(f"the AEROFOIL arithmetic runs to 0x{va:08x}, which no export holds")
                raise Stop
            mnemonic, _, rest = text[va].partition(" ")
            operands = rest.split(", ") if rest else []
            st = [AEROFOIL_X87_REGISTER.fullmatch(operand) for operand in operands]
            jump = following.get(va)
            if mnemonic == "push" and len(operands) == 1:
                memory[("stack", stack(va, -4))] = register(va, operands[0])
            elif mnemonic == "pop" and len(operands) == 1:
                held = memory.get(("stack", register(va, "esp")[2]))
                if held is None:
                    fail(va, "pops what nothing pushed")
                regs[operands[0]] = held
                stack(va, 4)
            elif mnemonic == "ret" and not operands:
                held = memory.get(("stack", register(va, "esp")[2]))
                if not held or held[0] != "return":
                    fail(va, "returns to something no call pushed")
                stack(va, 4)
                jump = held[1]
            elif mnemonic == "call" and len(operands) == 1:
                target = int(operands[0], 16)
                if target not in entries:
                    fail(va, "calls something other than a helper")
                memory[("stack", stack(va, -4))] = ("return", jump)
                jump = target
            elif mnemonic == "lea" and len(operands) == 2 and operands[0] in REGISTERS:
                regs[operands[0]] = ("ptr", *address(va, operands[1]))
            elif mnemonic == "xor" and len(operands) == 2 and operands[0] == operands[1] in REGISTERS:
                regs[operands[0]] = ("data", domain.integer(0))
            elif mnemonic == "sub" and operands[:1] == ["esp"] and len(operands) == 2:
                stack(va, -int(operands[1], 0))
            elif mnemonic == "mov" and len(operands) == 2:
                target, source = operands
                if source in REGISTERS:
                    held = register(va, source)
                elif AEROFOIL_PLAIN_OPERAND.fullmatch(source):
                    held = ("data", domain.integer(int(source, 0)))
                else:
                    held = read(va, source)
                if target in REGISTERS:
                    regs[target] = held
                elif source in REGISTERS or AEROFOIL_PLAIN_OPERAND.fullmatch(source):
                    write(va, target, held)
                else:
                    fail(va, "moves memory to memory")
            elif mnemonic == "fld" and len(operands) == 1:
                push(va, domain.load(value(va, read(va, operands[0]))))
            elif mnemonic == "fld1" and not operands:
                push(va, domain.one())
            elif mnemonic == "fstp" and len(operands) == 1 and not st[0]:
                write(va, operands[0], ("data", domain.store(pop(va))))
            elif mnemonic in binary and len(operands) == 1 and not st[0]:
                fpu[0] = binary[mnemonic](x87(va, 0), domain.load(value(va, read(va, operands[0]))))
            elif mnemonic == "fmul" and len(operands) == 1 and st[0]:
                fpu[0] = domain.multiply(x87(va, 0), x87(va, int(st[0][1])))
            elif mnemonic == "fmul" and len(operands) == 2 and all(st) and st[1][1] == "0":
                index = int(st[0][1])
                fpu[index] = domain.multiply(x87(va, index), x87(va, 0))
            elif mnemonic in popping and len(operands) == 1 and st[0] and st[0][1] != "0":
                index = int(st[0][1])
                fpu[index] = popping[mnemonic](x87(va, index), x87(va, 0))
                pop(va)
            elif mnemonic == "fxch" and len(operands) == 1 and st[0]:
                index = int(st[0][1])
                fpu[0], fpu[index] = x87(va, index), x87(va, 0)
            elif mnemonic == "fabs" and not operands:
                fpu[0] = domain.absolute(x87(va, 0))
            elif mnemonic == "fsqrt" and not operands:
                fpu[0] = domain.sqrt(x87(va, 0))
            else:
                fail(va, "has an instruction the machine does not execute")
            if jump is None:
                problems.append(f"the AEROFOIL arithmetic runs past its export after 0x{va:08x}")
                raise Stop
            va = jump
        else:
            problems.append(f"the AEROFOIL arithmetic does not reach 0x{end:08x} within {limit} instructions")
            raise Stop
        if fpu:
            problems.append(f"the AEROFOIL arithmetic leaves {len(fpu)} values on the x87 stack")
        if regs["esp"] != ("ptr", "stack", 0):
            problems.append("the AEROFOIL arithmetic leaves the machine stack unbalanced")
    except Stop:
        pass
    return stores, problems


AEROFOIL_DERIVED_OFFSETS = (0x04, 0x08, 0x0C, 0x10, 0x14)


def body_aerofoil_formulas(domain=None):
    """What the planning read in BODY_AEROFOIL_ARITHMETIC's comment says the five derived dwords are, built with
    X87Names (or another domain): {element offset: expression}."""
    x = X87Names() if domain is None else domain

    def p(line, index):
        return ("p", line, index) if index < 3 else ("int", 0)

    def difference(a, b):
        return [x.store(x.subtract(x.load(p(a, i)), x.load(p(b, i)))) for i in range(4)]

    def squares(w):
        return x.add(x.add(x.multiply(w[0], w[0]), x.multiply(w[1], w[1])), x.multiply(w[2], w[2]))

    def normalize(w):
        scale = x.divide(x.one(), x.sqrt(squares(w)))
        return [x.store(x.multiply(w[i], scale)) for i in range(3)]

    u, v = normalize(difference(2, 1)), normalize(difference(4, 1))
    derived = {0x08: x.store(x.subtract(x.multiply(u[1], v[2]), x.multiply(v[1], u[2]))),
               0x0C: x.store(x.subtract(x.multiply(u[2], v[0]), x.multiply(v[2], u[0]))),
               0x10: x.store(x.subtract(x.multiply(u[0], v[1]), x.multiply(v[0], u[1]))), 0x14: x.integer(0)}
    lengths = []
    for a, b in ((4, 1), (3, 2)):
        w = difference(a, b)
        lengths.append(x.store(x.sqrt(squares([x.integer(0), *w[1:]]))))
    half = ("half",)
    spreads = [x.store(x.multiply(x.add(x.absolute(x.subtract(p(2, i), p(1, i))),
                                        x.absolute(x.subtract(p(3, i), p(4, i)))), half)) for i in range(2)]
    stored = x.store(x.sqrt(x.add(x.multiply(spreads[0], spreads[0]), x.multiply(spreads[1], spreads[1]))))
    derived[0x04] = x.store(x.multiply(x.multiply(x.add(lengths[0], lengths[1]), half), stored))
    return derived


def body_aerofoil_names():
    """The :POSITION numbers as X87Names names, by (line, index), for run_body_aerofoil_arithmetic()."""
    return {(line, index): ("p", line, index) for line in range(1, 5) for index in range(3)}


def body_aerofoil_arithmetic_problems(lines, exports, evidence=None, arithmetic=None, aerofoil=None, helpers=None,
                                      constant=None):
    """List every way the committed AEROFOIL handler range (lines, load_body_database.asm's asm_lines()), the helpers
    it calls (exports, load_body_aerofoil_exports()) and field-evidence.json disagree with BODY_AEROFOIL_ARITHMETIC.

    Every committed instruction in the handler's span and in each helper's export must be a mapped step whose text is
    what body_aerofoil_arithmetic_program() renders, or (in the handler) one of BODY_AEROFOIL_ELEMENT's :POSITION and
    link sites, and every step must be there, so a changed offset or slot, a swapped operand, an extra or a dropped
    instruction is refused. Every step must be byte-checked with as many bytes as the instruction runs to the next one,
    and every byte-checked site in the spans must be mapped. Independently of the rendering, the committed
    instructions are run on names (run_body_aerofoil_arithmetic() with X87Names), which follows the x87 stack, the
    registers and every memory access and refuses what the maps do not allow; each derived offset must get the
    expression body_aerofoil_formulas() gives it.
    """
    arithmetic = BODY_AEROFOIL_ARITHMETIC if arithmetic is None else arithmetic
    helpers = BODY_AEROFOIL_HELPERS if helpers is None else helpers
    evidence = load_field_evidence() if evidence is None else evidence
    problems = []
    try:
        programs = body_aerofoil_arithmetic_program(arithmetic, aerofoil, helpers, constant)
    except (KeyError, ValueError) as error:
        return [f"BODY_AEROFOIL_ARITHMETIC does not render: {error}"]
    start, end = arithmetic["span"]
    elsewhere = {va for va in body_aerofoil_position_sites(aerofoil) if start <= va < end}
    committed = {"body loader": ([(va, line) for va, line in lines if start <= va < end], end)}
    for name in arithmetic["helpers"]:
        committed[name] = (exports[name], helpers[name]["span"][1])
    by_va = {site["va"]: site["bytes"] for site in evidence}
    for routine, program in programs.items():
        found, stop = committed[routine]
        text = dict(found)
        where = "the AEROFOIL handler" if routine == "body loader" else f"the {routine} helper"
        for va, line in found:
            if va in program:
                if line != program[va]:
                    problems.append(f"{where} has {line!r} at 0x{va:08x}, the map says {program[va]!r}")
            elif routine != "body loader" or va not in elsewhere:
                problems.append(f"{where} has 0x{va:08x} ({line}), which is not a mapped step")
        for va in sorted(set(program) - set(text)):
            problems.append(f"{where}'s mapped step 0x{va:08x} ({program[va]}) is not in the export")
        for va in sorted(set(program) & elsewhere):
            problems.append(f"{where}'s step 0x{va:08x} is one of BODY_AEROFOIL_ELEMENT's :POSITION or link sites")
        order = [va for va, _ in found]
        for index, va in enumerate(order):
            if va not in program:
                continue
            size = (order[index + 1] if index + 1 < len(order) else stop) - va
            if va not in by_va:
                problems.append(f"{where}'s step 0x{va:08x} ({program[va]}) is not byte-checked")
            elif len(by_va[va]) // 2 != size:
                problems.append(f"{where}'s byte-checked step 0x{va:08x} has {len(by_va[va]) // 2} bytes, its "
                                f"instruction {size}")
        low, high = (start, end) if routine == "body loader" else helpers[routine]["span"]
        for va in sorted(by_va):
            if low <= va < high and va not in program and (routine != "body loader" or va not in elsewhere):
                problems.append(f"byte-checked site 0x{va:08x} in {where} is not a BODY_AEROFOIL_ARITHMETIC step")
    stores, run = run_body_aerofoil_arithmetic(lines, exports, X87Names(), body_aerofoil_names(), arithmetic,
                                               aerofoil, helpers, constant)
    problems += run
    if not run:
        expected = body_aerofoil_formulas()
        for offset in AEROFOIL_DERIVED_OFFSETS:
            if stores.get(offset) != expected[offset]:
                found = stores.get(offset)
                problems.append(f"the AEROFOIL arithmetic leaves {x87_name_text(found) if found else 'nothing'} at "
                                f"element + 0x{offset:02x}, the planning read says {x87_name_text(expected[offset])}")
    return problems


def run_body_aerofoil(lines, exports, positions, precision):
    """The committed AEROFOIL arithmetic run in X87Arithmetic at `precision` on one element's :POSITION numbers
    (positions: four (first, second, third) float32 bit triples): {derived offset: (bits or None, conditions)}.
    Raises ValueError for any problem run_body_aerofoil_arithmetic() reports."""
    numbers = {(line + 1, index): bits for line, triple in enumerate(positions) for index, bits in enumerate(triple)}
    stores, problems = run_body_aerofoil_arithmetic(lines, exports, X87Arithmetic(precision), numbers)
    if problems:
        raise ValueError("; ".join(problems))
    return {offset: stores.get(offset) for offset in AEROFOIL_DERIVED_OFFSETS}


def derive_body_aerofoil(positions, precision):
    """What the AEROFOIL handler and its helpers store at element + 0x04, + 0x08, + 0x0c, + 0x10 and + 0x14 for one
    element's :POSITION numbers (positions: four (first, second, third) float32 bit triples, each line's fourth dword
    the stored 0), at x87 precision control `precision`: {offset: (float32 bits or None, conditions)}.

    Computed from the planning read, not by running instructions: u = p2 - p1 and v = p4 - p1, each component
    rounded to float32; each normalized as w * (1 / sqrt((x*x + y*y) + z*z)), rounded to float32; + 0x08, + 0x0c and
    + 0x10 the float32 of u.y*v.z - v.y*u.z, u.z*v.x - v.z*u.x and u.x*v.y - v.x*u.y, and + 0x14 the integer 0;
    length1 and length2 the float32 lengths of p4 - p1 and p3 - p2 with their first component replaced by 0;
    spread_first = float32((|p2.x - p1.x| + |p3.x - p4.x|) * 0.5) and spread_second the same of the second
    components; + 0x04 = float32(float32(sqrt(spread_first^2 + spread_second^2)) * ((length1 + length2) * 0.5)). Each
    register result is rounded to `precision` bits (X87Arithmetic, which this shares with run_body_aerofoil()). The
    conditions of each offset are those raised by every operation the handler performs before that store, the
    discarded first components of the length vectors included: whether any of them traps depends on the exception
    masks, so a value with conditions is not established.
    """
    x = X87Arithmetic(precision)
    p = [[*triple, 0] for triple in positions]

    def difference(a, b):
        return [x.store(x.subtract(x.load(p[a - 1][i]), x.load(p[b - 1][i]))) for i in range(4)]

    def squares(w):
        return x.add(x.add(x.multiply(x.load(w[0]), x.load(w[0])), x.multiply(x.load(w[1]), x.load(w[1]))),
                     x.multiply(x.load(w[2]), x.load(w[2])))

    def normalize(w):
        scale = x.divide(x.one(), x.sqrt(squares(w)))
        return [x.store(x.multiply(x.load(w[i]), scale)) for i in range(3)]

    def cross(a, b, c, d):
        return x.subtract(x.multiply(x.load(a), x.load(b)), x.multiply(x.load(c), x.load(d)))

    u = normalize(difference(2, 1))
    v = normalize(difference(4, 1))
    derived = {0x08: x.mark(x.store(cross(u[1], v[2], v[1], u[2])))}
    derived[0x0C] = x.mark(x.store(cross(u[2], v[0], v[2], u[0])))
    last = cross(u[0], v[1], v[0], u[1])
    derived[0x14] = x.mark(0)
    derived[0x10] = x.mark(x.store(last))
    lengths = []
    for a, b in ((4, 1), (3, 2)):
        w = difference(a, b)
        lengths.append(x.store(x.sqrt(squares([0, *w[1:]]))))
    half = x.load(int.from_bytes(bytes.fromhex(BODY_AEROFOIL_FLOAT_CONSTANT["bytes"]), "little"))
    spreads = []
    for i in range(2):
        first = x.absolute(x.subtract(x.load(p[1][i]), x.load(p[0][i])))
        second = x.absolute(x.subtract(x.load(p[2][i]), x.load(p[3][i])))
        spreads.append(x.store(x.multiply(x.add(first, second), half)))
    stored = x.store(x.sqrt(x.add(x.multiply(x.load(spreads[0]), x.load(spreads[0])),
                                  x.multiply(x.load(spreads[1]), x.load(spreads[1])))))
    mean = x.multiply(x.add(x.load(lengths[0]), x.load(lengths[1])), half)
    derived[0x04] = x.mark(x.store(x.multiply(mean, x.load(stored))))
    return derived


AEROFOIL_NOT_ESTABLISHED = "not established"


def body_aerofoil_positions(block, exact=False):
    """An AEROFOIL block's four :POSITION lines as the float32 bits the loader stores: from each value through
    struct, or with exact=True from the written decimal with float32_nearest() (a written -0 keeps its sign)."""
    lines = block["declarations"][1:]
    if not exact:
        return [tuple(float32_bits(number) for number in line["values"]) for line in lines]
    return [tuple(0x80000000 if token.lstrip().startswith("-") and Fraction(token) == 0
                  else float32_nearest(Fraction(token)) for token in line["written"]) for line in lines]


def body_aerofoil_derived(positions, precisions=X87_PRECISIONS):
    """{offset ("0x04" ... "0x14"): what bodies.json gives for it} from derive_body_aerofoil() at each precision.

    When no condition is raised at any precision and the float32 is the same at all of them: `value`, `bits` and
    `same_at_precisions`. When the values differ by precision: `by_precision`, each precision's `value` and `bits`, with no
    claim about which precision the game uses. When a condition is raised (`raised`, by precision): `status` "not
    established" and `reason`, since whether it traps depends on the exception masks at load time. + 0x14 gives
    `stored` 0 when nothing before it raises a condition.
    """
    results = {precision: derive_body_aerofoil(positions, precision) for precision in precisions}
    entries = {}
    for offset in AEROFOIL_DERIVED_OFFSETS:
        per = {precision: results[precision][offset] for precision in precisions}
        raised = {str(precision): sorted(conditions) for precision, (_, conditions) in per.items() if conditions}
        if raised:
            names = sorted({condition for conditions in raised.values() for condition in conditions})
            entry = {"status": AEROFOIL_NOT_ESTABLISHED, "raised": raised,
                     "reason": f"the x87 raises {' and '.join(names)} before this store; whether it traps depends on "
                               "the exception masks at load time, which are not established"}
        elif offset == 0x14:
            entry = {"stored": 0}
        elif len({bits for bits, _ in per.values()}) == 1:
            bits = next(iter(per.values()))[0]
            entry = {"value": float32_value(bits), "bits": f"0x{bits:08x}", "same_at_precisions": list(precisions)}
        else:
            entry = {"by_precision": {str(precision): {"value": float32_value(bits), "bits": f"0x{bits:08x}"}
                                      for precision, (bits, _) in per.items()}}
        entries[f"0x{offset:02x}"] = entry
    return entries


def check_body_aerofoil_derived(records, resolved, lines=None, exports=None, precisions=X87_PRECISIONS):
    """Run the committed AEROFOIL arithmetic (run_body_aerofoil()) on the written decimals of every own AEROFOIL block
    at each x87 precision and require what resolve_body_aerofoils() gave for its derived offsets; require every
    loader_order entry's `derived` to be its source block's. Return the number of own and of copied elements checked.
    """
    lines = load_body_loader_lines() if lines is None else lines
    exports = load_body_aerofoil_exports() if exports is None else exports
    own = {}
    for record in records:
        entry = resolved[record["type"]]
        for block, element in zip(record["aerofoils"], entry["elements"], strict=True):
            derived = {store["offset"]: store for store in element["stores"]
                       if int(store["offset"], 16) in AEROFOIL_DERIVED_OFFSETS}
            positions = body_aerofoil_positions(block, exact=True)
            runs = {precision: run_body_aerofoil(lines, exports, positions, precision) for precision in precisions}
            for offset, store in derived.items():
                label = f"Body AEROFOIL + {offset} of {record['type']} line {block['line']}"
                for precision, run in runs.items():
                    bits, conditions = run[int(offset, 16)]
                    if store.get("status") == AEROFOIL_NOT_ESTABLISHED:
                        require(sorted(conditions) == store["raised"].get(str(precision), []),
                                f"{label}: the routine run at {precision} bits raises {sorted(conditions)}")
                        continue
                    want = store["stored"] if "stored" in store else \
                        store["by_precision"][str(precision)]["bits"] if "by_precision" in store else store["bits"]
                    require(not conditions and (bits == want if isinstance(want, int) else f"0x{bits:08x}" == want),
                            f"{label} disagrees with the routine run at {precision} bits: {bits!r} {sorted(conditions)}")
            own[(record["type"], block["line"])] = [{key: value for key, value in store.items()
                                                     if key not in ("field", "sites", "routine")}
                                                    for store in derived.values()]
    copied = 0
    for name, entry in resolved.items():
        for element in entry["loader_order"]:
            require(element.get("derived") == own[(element["record"], element["line"])],
                    f"Body AEROFOIL list entry of {name} from {element['record']} line {element['line']} does not "
                    "carry its source block's derived values")
            copied += element["record"] != name
    return len(own), copied


# Conditional jumps by their condition nibble (7x rel8, 0f 8x rel32): the signed compares the dispatch trees use.
JUMP_CONDITIONS = {0x4: "e", 0x5: "ne", 0xc: "l", 0xd: "ge", 0xe: "le", 0xf: "g"}
INT32 = (-(1 << 31), (1 << 31) - 1)


# conditional_jump()'s conditions and the unsigned ones a handler step may use after sahf (jb and jae: CF).
STEP_JUMP_CONDITIONS = {**JUMP_CONDITIONS, 0x2: "b", 0x3: "ae"}


def step_jump(raw, va):
    """conditional_jump() for a handler step, which may also be jb or jae."""
    data = bytes.fromhex(raw)
    if len(data) == 2 and data[0] in (0x72, 0x73):
        return STEP_JUMP_CONDITIONS[data[0] & 0xf], va + 2 + int.from_bytes(data[1:], "little", signed=True), va + 2
    if len(data) == 6 and data[:2] in (b"\x0f\x82", b"\x0f\x83"):
        return STEP_JUMP_CONDITIONS[data[1] & 0xf], va + 6 + int.from_bytes(data[2:], "little", signed=True), va + 6
    return conditional_jump(raw, va)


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
    site), whose last jump's claim starts with the tag; `mov ebx, 0x40`, `lea edx, [ebp + n]`, `mov eax, edi` (the
    reader, as the tag loop head passes it) just before the string reader call, with a claim starting with the tag,
    the string reader call, `lea eax` of the same buffer and the call of its database's lookup; a dword store of EAX at
    [esi + offset] whose claim starts with the tag, inside the record and past the name. Offsets must be distinct,
    and every byte-checked [esi + n] store in the car loader must be a mapped one. A tag with `missing` must have
    the null-result path missing_record_problems() checks. Each lookup used (setups' included): every site of its own
    shape (LOOKUP_SHAPE, or BODY_LOOKUP_SHAPE for bodies), the payload offset that shape compares (lookup_compared_offset()) equal to its
    `name_offset`, its database the one its loader stores from 0x0042ed50, and that loader's name read into the 0x14
    bytes at payload + `name_offset`.
    """
    stores = CAR_REFERENCE_STORES if stores is None else stores
    record = CAR_RECORD if record is None else record
    lookups = CAR_LOOKUPS if lookups is None else lookups
    spans = {"car loader": CAR_LOADER_SPAN, "record link": RECORD_LINK_SPAN, "engine loader": ENGINE_LOADER_SPAN,
             "gearbox loader": GEARBOX_LOADER_SPAN, "tyre loader": TYRE_LOADER_SPAN,
             "brake loader": BRAKE_LOADER_SPAN, "body loader": BODY_LOADER_SPAN, "setup loader": SETUP_LOADER_SPAN,
             "string compare": STRING_COMPARE_SPAN,
             **{f"{name} lookup": (int(entry["routine"], 16), int(entry["routine"], 16) + entry["size"])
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
        # mov eax, edi (89 /r), the reader the tag loop head passes the same way.
        checks.exact(f"{tag} name reader", read["reader"], "89f8")
        # The handler is one run of byte-checked instructions, so no site can be borrowed from another handler.
        problems += handler_run_problems(checks, tag, [
            ("name size", read["size"]), ("name buffer", read["buffer"]), ("name reader", read["reader"]),
            ("name read", read["call"]), ("lookup name", lookup["name"]), ("lookup call", lookup["call"]),
            ("store", entry["store"])])
        if int(read["reader"], 16) in checks.by_va and not checks.about(read["reader"], tag):
            problems.append(f"{tag} name reader: the claim at {read['reader']} is not about {tag}")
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
        lookup_shape_problems(checks, where, routine, database, entry["shape"])
        compared = lookup_compared_offset(entry["shape"])
        if compared != entry["name_offset"]:
            found[None].append(f"{name}: its lookup's shape compares the name at payload + "
                               f"{'an unknown offset' if compared is None else hex(compared)}, not at its name_offset "
                               f"{hex(entry['name_offset'])}")
        checks.exact(f"{name} database created", entry["created"], "a3" + database.to_bytes(4, "little").hex(),
                     entry["loader"])
        reads = entry["name"]
        checks.exact(f"{name} name size", reads["size"], "bb" + ENGINE_NAME_BYTES.to_bytes(4, "little").hex(),
                     entry["loader"])
        advance = checks.site(f"{name} payload", reads["payload"], entry["loader"])
        destination = checks.site(f"{name} name destination", reads["destination"], entry["loader"])
        if advance is not None and destination is not None:
            # add r32, 0x20 (83 /0 ib), then mov edx, r32 (89 /r) for a name at payload + 0, or lea edx, [r32 + n] for
            # one at payload + n: the name is read at payload + name_offset.
            add, move, offset = bytes.fromhex(advance), bytes.fromhex(destination), entry["name_offset"]
            added = len(add) == 3 and add[0] == 0x83 and add[1] >> 3 == 0x18 and add[2] == 0x20
            lea = memory_operand(destination)
            if offset == 0:
                passed = (len(move) == 2 and move[0] == 0x89 and move[1] >> 6 == 3 and move[1] & 7 == 2
                          and (move[1] >> 3) & 7 == add[1] & 7)
                form = "`mov edx, r32`"
            else:
                passed = bool(lea and added and (lea["kind"], lea["register"], lea["base"], lea["disp"])
                              == ("lea", "edx", REGISTERS[add[1] & 7], offset))
                form = f"`lea edx, [r32 + {hex(offset)}]`"
            if not (added and passed):
                found[None].append(f"{name}: {reads['payload']} ({advance}) and {reads['destination']} ({destination}) "
                                   f"are not `add r32, 0x20` and {form} of the same register")
        checks.call(f"{name} name read", reads["call"], STRING_READER, entry["loader"])
        reader_problems(checks, name, entry, found[None])
    if used:
        for relative, expected in STRING_COMPARE_SHAPE.items():
            va = f"0x{STRING_COMPARE + relative:08x}"
            checks.exact(f"string compare + 0x{relative:02x}", va, expected, "string compare")
    return found


def reader_problems(checks, name, entry, problems):
    """Check that a CAR_LOOKUPS loader's name read passes the reader its tag loop head passes to NEXT_TAG_READER."""
    loader, loop, reads = entry["loader"], entry["next_tag"], entry["name"]
    head = checks.site(f"{name} next-tag reader", loop["reader"], loader)
    checks.call(f"{name} next-tag call", loop["call"], NEXT_TAG_READER, loader)
    passed = checks.site(f"{name} name reader", reads["reader"], loader)
    if head is None or passed is None:
        return
    raw = bytes.fromhex(head)
    # mov eax, r32 (89 /r, mod 3, r/m EAX) or mov eax, dword [ebp + disp8] (8b 45 ib).
    if not ((len(raw) == 2 and raw[0] == 0x89 and raw[1] >> 6 == 3 and raw[1] & 7 == 0 and raw[1] >> 3 & 7 != 0)
            or (len(raw) == 3 and raw[:2] == b"\x8b\x45")):
        problems.append(f"{name}: the next-tag reader {loop['reader']} ({head}) is not `mov eax, r32` or "
                        f"`mov eax, [ebp + n]`")
    if int(loop["reader"], 16) + len(raw) != int(loop["call"], 16):
        problems.append(f"{name}: the next-tag reader {loop['reader']} is not the instruction just before the call at "
                        f"{loop['call']}")
    if passed != head:
        problems.append(f"{name}: the name read passes {passed} at {reads['reader']}, not the reader the tag loop "
                        f"passes ({head} at {loop['reader']})")
    problems += name_read_run_problems(checks, name, reads, passed)


def handler_run_problems(checks, tag, sequence):
    """Problems if the (label, va) sites in sequence, each byte-checked, are not one contiguous instruction run."""
    problems = []
    for (label, va), (next_label, next_va) in zip(sequence, sequence[1:], strict=False):
        raw = checks.by_va.get(int(va, 16))
        if raw is not None and int(next_va, 16) in checks.by_va and int(va, 16) + len(raw) // 2 != int(next_va, 16):
            problems.append(f"{tag}: the {next_label} at {next_va} is not the instruction just after the {label} at {va}")
    return problems


def name_read_run_problems(checks, name, reads, passed):
    """Problems if a CAR_LOOKUPS loader's name read, from its size to its call, is not one run of byte-checked
    instructions made of its size, payload step, reader and destination, in that dependency order, and stores to
    memory (none of which writes the reader's stack slot before the reader loads it)."""
    problems = []
    labels = {int(reads[key], 16): key for key in ("size", "payload", "reader", "destination")}
    va, call = int(reads["size"], 16), int(reads["call"], 16)
    reader_slot = memory_operand(passed)
    seen = []
    while va < call:
        raw = checks.by_va.get(va)
        decoded = raw and memory_operand(raw)
        if raw is None or not (va in labels or (decoded and decoded["kind"] == "store")):
            problems.append(f"{name}: 0x{va:08x}, in the name read from {reads['size']} to the call at {reads['call']}, "
                            f"is not a byte-checked name-read site or store")
            return problems
        if (va not in labels and reader_slot and "reader" not in seen
                and (decoded["base"], decoded["disp"]) == (reader_slot["base"], reader_slot["disp"])):
            problems.append(f"{name}: the store at 0x{va:08x} overwrites the reader's slot before {reads['reader']}")
        seen.append(labels.get(va))
        va += len(raw) // 2
    if va != call:
        problems.append(f"{name}: the name read from {reads['size']} does not end at the call at {reads['call']}")
    missing = [key for key in ("payload", "reader", "destination") if key not in seen]
    if missing:
        problems.append(f"{name}: the name read from {reads['size']} to the call at {reads['call']} does not pass "
                        f"through its {', '.join(missing)}")
    elif seen.index("payload") > seen.index("destination"):
        problems.append(f"{name}: the destination {reads['destination']} comes before the payload step "
                        f"{reads['payload']}")
    step = checks.by_va.get(int(reads["payload"], 16))
    # The payload register must not be EAX or EBX, which carry the reader and the size to the call.
    if step and len(step) == 6 and int(step[2:4], 16) & 7 in (0, 3):
        problems.append(f"{name}: the payload step {reads['payload']} ({step}) advances EAX or EBX, which the string "
                        f"reader takes as the reader and the size")
    return problems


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

    targets maps each database name (engines, gearboxes, tyres, brakes, bodies, setups) to its parsed records; bases is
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


def setup_values(tokens, line, tag):
    """Return the comma-separated values of a CARSETUP.DAT line as written: `0.5, 0.5` and `BALLAST, 100.00, ...` give
    one string per value. Each value must be one token; an empty value (`0.5,, 0.5`, a trailing comma) or two values
    with no comma between them is refused."""
    parts = [part.strip() for part in " ".join(tokens).split(",")] if tokens else []
    if any(not part or len(part.split()) != 1 for part in parts):
        raise TextDatabaseError(line, f":{tag} values must be single tokens separated by commas, not {' '.join(tokens)!r}")
    return parts


def setup_value_counts(entry):
    """Return (words, numbers) a SETUP_FIELD_STORES, SETUP_MAPPED_HANDLERS or SETUP_DISPATCH_ONLY tag's line holds, from its handler's
    reads: one number per FLOAT_READER store, or the dispatch-only handler's ENUM_READER and FLOAT_READER calls.
    GEARING_ARRAY's line holds the one integer its block's `line` read returns."""
    if "offsets" in entry:
        return 0, len(entry["offsets"])
    if "block" in entry:
        return 0, 1
    return entry["reads"].get("enum", 0), entry["reads"].get("float", 0)


def setup_stray(tokens, known_tags):
    """Whether a line that starts with no tag is one parse_setups() keeps in `untagged`: its first token starts with
    `/` (a comment marker that is not the `//` lines_of() strips), and no token, its slashes stripped, is a registry tag
    name in any case, which the game's tag reader might dispatch."""
    names = {tag.upper() for tag in known_tags}
    return tokens[0].startswith("/") and not any(token.strip("/").upper() in names for token in tokens)


def parse_setups(text, known_tags, stores=None, dispatch_only=None, handlers=None):
    """Return CARSETUP.DAT's records in file order.

    The grammar is parse()'s, with :CAR_TYPE starting a record, and these differences:
      * Every tag but :CAR_TYPE, :INHERIT_TYPE and :END must be one the setup loader dispatches: a SETUP_FIELD_STORES,
        SETUP_MAPPED_HANDLERS or SETUP_DISPATCH_ONLY tag, at most once per record. A registered tag that reaches the loader's default
        branch is refused rather than dropped.
      * Values are separated by commas (setup_values()) and kept as `written` beside the parsed `values`. A tag line
        holds exactly the values its handler reads (setup_value_counts()): numbers, and for MASS first one word.
      * :GEARING_ARRAY's one integer is the count of rows that must follow it: lines that start with no tag, each an
        integer and a number, as its loop reads them. The count must fit the byte the handler stores; a tag, :END or
        the end of the file before the last row, or a row beyond the count, is refused. The rows are kept as written
        in the field's `rows`; nothing here interprets them.
      * Any other line that starts with no tag is refused unless setup_stray() allows it; it is then kept in the
        record's `untagged`, as tokens, and not interpreted.
    Names must fit the loader's 0x14-byte name read (NUL included) and :INHERIT_TYPE must name an earlier record.
    """
    stores = SETUP_FIELD_STORES if stores is None else stores
    dispatch_only = SETUP_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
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
            if record is None:
                raise TextDatabaseError(line, f"content before the first :{SETUP_RECORD_TAG}")
            if block is not None:
                parts = setup_values(tokens, line, "GEARING_ARRAY")
                if len(parts) != 2 or not INTEGER.match(parts[0]):
                    raise TextDatabaseError(line, ":GEARING_ARRAY row needs an integer and a number, as its loop "
                                                  "reads them")
                block["rows"].append({"line": line, "values": [number(part, line) for part in parts],
                                      "written": list(tokens)})
                if len(block["rows"]) == block["values"][0]:
                    block = None
                continue
            if not setup_stray(tokens, known_tags):
                gearing = record["fields"].get("GEARING_ARRAY")
                if gearing is not None and max(item["line"] for item in record["fields"].values()) == gearing["line"]:
                    raise TextDatabaseError(line, f"row beyond the count {gearing['values'][0]} of the :GEARING_ARRAY "
                                                  f"on line {gearing['line']}")
                raise TextDatabaseError(line, "line does not start with a :TAG")
            record["untagged"].append({"line": line, "tokens": tokens})
            continue
        tag, values = head[1:], tokens[1:]
        if block is not None:
            raise TextDatabaseError(line, f":GEARING_ARRAY on line {block['line']} has {len(block['rows'])} rows, its "
                                          f"count says {block['values'][0]}")
        if tag == SETUP_RECORD_TAG:
            if len(values) != 1:
                raise TextDatabaseError(line, f":{SETUP_RECORD_TAG} needs exactly one name")
            name = values[0]
            if not NAME.match(name):
                raise TextDatabaseError(line, f"record name {name!r} has characters other than A-Z, a-z, 0-9 and _")
            if len(name.encode("ascii")) >= SETUP_NAME_BYTES:
                raise TextDatabaseError(line, f"record name {name!r} does not fit char[{SETUP_NAME_BYTES}]")
            if name in names:
                raise TextDatabaseError(line, f"duplicate record name {name!r}")
            record = {"type": name, "line": line, "fields": {}, "untagged": []}
            records.append(record)
            names.add(name)
            continue
        if tag == "END":
            if values:
                raise TextDatabaseError(line, ":END takes no values")
            ended = line
            continue
        if record is None:
            raise TextDatabaseError(line, f"content before the first :{SETUP_RECORD_TAG}")
        if tag not in known_tags:
            raise TextDatabaseError(line, f"unknown tag {tag!r}")
        if tag != "INHERIT_TYPE" and tag not in stores and tag not in handlers and tag not in dispatch_only:
            raise TextDatabaseError(line, f":{tag} is not a tag the setup loader dispatches")
        if tag in record["fields"]:
            raise TextDatabaseError(line, f"duplicate tag {tag!r} in record {record['type']!r}")
        if tag == "INHERIT_TYPE":
            if len(values) != 1:
                raise TextDatabaseError(line, ":INHERIT_TYPE needs exactly one name")
            if values[0] not in names or values[0] == record["type"]:
                raise TextDatabaseError(line, f"inherits {values[0]!r}, which is not an earlier record")
            record["fields"][tag] = {"line": line, "values": list(values)}
            continue
        entry = stores[tag] if tag in stores else handlers[tag] if tag in handlers else dispatch_only[tag]
        words, count = setup_value_counts(entry)
        parts = setup_values(values, line, tag)
        if len(parts) != words + count or not all(WORD.match(part) for part in parts[:words]):
            wanted = f"{words} word and {count} numbers" if words else f"{count} number{'s' if count > 1 else ''}"
            raise TextDatabaseError(line, f":{tag} needs exactly {wanted}, as the setup loader reads them")
        field = {"line": line, "values": parts[:words] + [number(part, line) for part in parts[words:]],
                 "written": list(values)}
        record["fields"][tag] = field
        if "block" in entry:
            rows = field["values"][0]
            if not INTEGER.match(parts[0]) or not 0 <= rows <= 0xff:
                raise TextDatabaseError(line, f":{tag} needs a row count from 0 to 255, the byte its handler stores, "
                                              f"not {parts[0]!r}")
            field["rows"] = []
            if rows:
                block = field
    if block is not None:
        raise TextDatabaseError(last, f"file ends inside the :GEARING_ARRAY rows from line {block['line']}")
    if not ended:
        raise TextDatabaseError(last, "missing :END")
    return records


def effective_setup_fields(records, stores=None, handlers=None):
    """Return effective_scalars() over the setup store map: for each setup with :INHERIT_TYPE, where each
    SETUP_FIELD_STORES field's value comes from. The setup copy writes every stored offset (setup_copy_problems()
    checks it), so INHERIT_TYPE replaces all of the record's fields, as the brake copy does. `handler_fields` gives,
    per SETUP_MAPPED_HANDLERS tag, every record byte its handler writes with where it comes from
    (setup_handler_state()); a handler declaration made before INHERIT_TYPE is listed under `overwritten`, since the
    copy writes all of those bytes too. MASS and AEROFOIL_ANGLES are mapped handlers, so their dwords are resolved
    there (what the copy's tail then does with the body is setup_aerofoil_angles()'s). A SETUP_DISPATCH_ONLY
    declaration would be listed under `unresolved`; there are none now."""
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    entries = effective_scalars(records, SETUP_FIELD_STORES if stores is None else stores)
    _, effective = setup_handler_state(records, handlers)
    for name, entry in entries.items():
        entry["unresolved"] = [{"tag": item["tag"], "line": item["line"], "status": SETUP_UNRESOLVED}
                               for item in entry.pop("unmapped") if item["tag"] not in handlers]
        fields, overwritten = effective[name]
        entry["handler_fields"] = fields
        entry["overwritten"] = sorted(entry["overwritten"] + overwritten, key=lambda item: item["line"])
    return entries


# A value setup_float32() replays: an optional '-', then digits, then an optional '.' and fraction digits; with no
# '-', at least one digit before any '.'.
SETUP_FLOAT_TOKEN = re.compile(r"(-?)(\d*)(?:\.(\d*))?\Z")
FLOAT64_MAX = Fraction((1 << 53) - 1) * Fraction(2) ** 971


def load_setup_ascii_float_steps(path=REPO_ROOT / "analysis/selected/read_ascii_float.asm"):
    """[(VA, bytes, instruction text)] for each instruction line of the committed ASCII float reader export: the
    bytes column too, which asm_lines() leaves out."""
    lines = []
    for line in Path(path).read_text().splitlines():
        match = re.fullmatch(r"([0-9a-f]{8}) ([0-9a-f]+) +(.*?) *", line)
        if match:
            lines.append((int(match[1], 16), match[2], match[3]))
    return lines


def setup_float32_problems(lines=None, delimiter_lines=None, evidence=None, steps=None, constants=None):
    """List how what setup_float32() replays disagrees with the committed exports and field-evidence.json: every
    SETUP_ASCII_FLOAT_STEPS step must be an instruction of read_ascii_float.asm (load_setup_ascii_float_steps()) at its
    VA with exactly its bytes and text; every SETUP_ASCII_FLOAT_CONSTANTS qword must be byte-checked data, the
    multiplier 10.0 and the bound 9.0; and the delimiter test (is_ascii_delimiter.asm, ascii_delimiters()) must reject
    every digit and accept '.' and every SETUP_NUMBER_ENDS character."""
    lines = load_setup_ascii_float_steps() if lines is None else lines
    delimiter_lines = load_selected_lines("is_ascii_delimiter.asm") if delimiter_lines is None else delimiter_lines
    evidence = load_field_evidence() if evidence is None else evidence
    steps = SETUP_ASCII_FLOAT_STEPS if steps is None else steps
    constants = SETUP_ASCII_FLOAT_CONSTANTS if constants is None else constants
    problems = []
    export = {va: (raw, text) for va, raw, text in lines}
    for va, raw, text in steps:
        found = export.get(int(va, 16))
        if found != (raw, text):
            shown = "nothing" if found is None else f"{found[0]} ({found[1]})"
            problems.append(f"ASCII float reader {va}: the export has {shown}, not {raw} ({text})")
    by_va = {site["va"]: site["bytes"] for site in evidence}
    for va, raw in constants.items():
        if by_va.get(int(va, 16)) != raw:
            problems.append(f"ASCII float reader: no byte-checked data {raw} at {va}")
    if {va: struct.unpack("<d", bytes.fromhex(raw))[0] for va, raw in constants.items()} != {"0x0054b864": 10.0,
                                                                                            "0x0054b86c": 9.0}:
        problems.append("ASCII float reader: its qwords are not 10.0 at 0x0054b864 and 9.0 at 0x0054b86c")
    delimiters = ascii_delimiters(delimiter_lines)
    if set(range(0x30, 0x3a)) & delimiters:
        problems.append("ASCII float reader: the delimiter test accepts a digit")
    if {0x2e, *SETUP_NUMBER_ENDS} - delimiters:
        problems.append(f"ASCII float reader: the delimiter test rejects {sorted({0x2e, *SETUP_NUMBER_ENDS} - delimiters)}")
    return problems


def _setup_qword(va):
    """A SETUP_ASCII_FLOAT_CONSTANTS qword as an x87 register value (fld of a qword is exact)."""
    return (Fraction(struct.unpack("<d", bytes.fromhex(SETUP_ASCII_FLOAT_CONSTANTS[va]))[0]), False)


def _x87_store_qword(value, token):
    """fstp qword: a register value rounded to float64, ties to even. The ASCII float reader's values are 0 or at
    least 2**-31 in magnitude, so none is below float64's normal range; one beyond float64 is refused."""
    exact, negative_zero = value
    rounded = x87_round(exact, 53)
    if abs(rounded) > FLOAT64_MAX:
        raise ValueError(f"{token!r}: the ASCII float reader stores a value beyond float64, which the replay does not "
                         "model")
    return (rounded, negative_zero)


def setup_float32(token, precision):
    """The float32 bits the float reader returns for one written value at one x87 precision control (X87_PRECISIONS):
    the ASCII float reader (SETUP_ASCII_FLOAT_STEPS) replayed on the token's characters in exact rationals with
    X87Arithmetic. Its fmul, fadd and fdivr results are rounded to the precision's significand bits, each fstp qword
    to float64, and the last fstp dword to float32; fild and fld of a qword are exact. So at 24 bits each step rounds
    to 24 bits and the result need not be the float32 nearest the decimal: "0.65" reads as 0x3f266667 at 24 bits and
    0x3f266666, the nearest, at 53 and 64. The float reader (0x0042e680) stores that float32 with fstp dword and
    reloads it (0x0042e6a2, 0x0042e6a5), which changes nothing. A zero written with a minus sign is -0.0: EDI is -1 and
    -1 * 0.0 is -0.0.

    The token is a value as setup_values() gives it, and the character after it in the file is taken to be one of
    SETUP_NUMBER_ENDS, which the delimiter test accepts (setup_float32_problems()). The replay starts at the token's
    '-' or first digit; that the reader's skip loop (0x0042d457..0x0042d476) stops there, by its character table at
    0x00597a6d, is assumed, not byte-checked, so a token that starts with '+' or with '.' (which that loop would skip)
    is refused. So is a fraction of more than 31 digits, where ESI wraps to 0 and the division raises an exception, and
    a value beyond float64 or float32."""
    match = SETUP_FLOAT_TOKEN.fullmatch(token)
    if not match or not (match[1] or match[2]):
        raise ValueError(f"{token!r} is not a value the ASCII float reader replay starts at: '-' or a digit, then "
                         "digits and an optional '.' and fraction")
    negative, whole, fraction = match[1], match[2], match[3] or ""
    if len(fraction) > 31:
        raise ValueError(f"{token!r} has more than 31 fraction digits: ESI wraps to 0, which the replay does not model")
    domain = X87Arithmetic(precision)
    ten = _setup_qword("0x0054b864")
    value = (Fraction(0), False)
    for digit in whole:
        value = _x87_store_qword(domain.multiply(value, ten), token)
        value = _x87_store_qword(domain.add((Fraction(int(digit)), False), value), token)
    divisor = 1
    for digit in fraction:
        divisor = divisor * 10 & 0xffffffff
        signed = divisor - (1 << 32) if divisor & 0x80000000 else divisor
        quotient = _x87_store_qword(domain.divide((Fraction(int(digit)), False), (Fraction(signed), False)), token)
        value = _x87_store_qword(domain.add(value, quotient), token)
    bits = domain.store(domain.multiply((Fraction(-1 if negative else 1), False), value))
    if bits is None:
        raise ValueError(f"{token!r} is beyond float32")
    return bits


def setup_float32_by_precision(token, precisions=X87_PRECISIONS):
    """{precision: setup_float32(token, precision)} for each x87 precision control."""
    return {precision: setup_float32(token, precision) for precision in precisions}


def setup_bits(by_precision):
    """One float32 a setup replay gives at each precision ({precision: bits or None}): `bits` and `value` when every
    precision gives the same, else both None and `by_precision`, each precision's bits and value, with no claim about
    which precision the game uses."""
    values = list(by_precision.values())
    if all(bits == values[0] for bits in values):
        return _setup_bits_value(values[0])
    return {"bits": None, "value": None,
            "by_precision": {str(precision): _setup_bits_value(bits) for precision, bits in by_precision.items()}}


def _setup_bits_value(bits):
    return {"bits": None if bits is None else f"0x{bits:08x}", "value": None if bits is None else float32_value(bits)}


def setup_offset_text(offset):
    """A record offset as `0x1c`, or `-0x4` for one below the record."""
    return f"-0x{-offset:x}" if offset < 0 else f"0x{offset:x}"


def setup_gearing_writes(field, entry=None, precisions=X87_PRECISIONS):
    """What one GEARING_ARRAY declaration's handler writes, from its count and rows as written.

    The handler stores the count's low byte at + 0x14 (`count_low_byte`; `fits` says whether the count is 0..255, so
    that the byte is the count), then for each row in file order the float32 the float reader returns for its number
    (setup_float32()) at + 0x1c + 4 * (index + 1) (`offset`), whatever the index: its `bits` and `value` when every x87
    precision control reads the same float32, else both None and `by_precision` (setup_bits()). `established` says
    whether every row's is the same at every precision. `in_slots` says whether that dword is one of the ten
    SETUP_GEARING_SLOTS; a row outside them is also listed by line in `outside_slots`. A later row with the same index
    replaces an earlier one, which gets `overwritten_by`. The loop runs the count down in EDX, so the rows must number
    exactly the count."""
    entry = SETUP_MAPPED_HANDLERS["GEARING_ARRAY"] if entry is None else entry
    slot = entry["slot"]
    base, scale, bias = int(slot["base"], 16), slot["scale"], slot["bias"]
    first = int(SETUP_GEARING_SLOTS["offset"], 16)
    end = first + 4 * SETUP_GEARING_SLOTS["count"]
    count = field["values"][0]
    if len(field["rows"]) != count:
        raise ValueError(f"the GEARING_ARRAY on line {field['line']} has {len(field['rows'])} rows, its count says "
                         f"{count}")
    rows, last = [], {}
    for row in field["rows"]:
        _, token = setup_values(row["written"], row["line"], "GEARING_ARRAY")
        index = row["values"][0]
        offset = base + scale * (index + bias)
        if offset in last:
            last[offset]["overwritten_by"] = row["line"]
        last[offset] = {"line": row["line"], "index": index, "slot": index + bias,
                        "offset": setup_offset_text(offset), "in_slots": first <= offset < end,
                        **setup_bits(setup_float32_by_precision(token, precisions))}
        rows.append(last[offset])
    return {"line": field["line"], "count": count,
            "count_low_byte": {"offset": entry["count"]["offset"], "value": count & 0xff, "fits": 0 <= count <= 0xff},
            "established": all(row["bits"] is not None for row in rows),
            "rows": rows, "outside_slots": [row["line"] for row in rows if not row["in_slots"]]}


class X87SetupNames:
    """run_setup_x87()'s operations on names: what each store holds, as text. A read is its name (`first`), 1.0 is
    `1`, a quotient `a / b` (parenthesised inside another), and a store of a computed value wraps it in f32()."""

    raised = frozenset()

    @staticmethod
    def load(value):
        return value

    @staticmethod
    def store(value):
        return value if re.fullmatch(r"\w+|f32\(.*\)", value) else f"f32({value})"

    @staticmethod
    def one():
        return "1"

    @staticmethod
    def divide(a, b):
        return " / ".join(f"({x})" if " " in x and not x.startswith("f32(") else x for x in (a, b))


def decode_setup_x87(raw):
    """Decode one instruction run_setup_x87() executes from its hex bytes, per the Intel SDM's opcode tables, into
    (operation, operand, the text capstone writes for it), or None: 89 f0 mov eax, esi; D9 E8 fld1; D9 C8+i fxch
    st(i); DE F0+i fdivrp st(i) (ST(i) = ST(0) / ST(i), then pop); DE F8+i fdivp st(i) (ST(i) = ST(i) / ST(0), then
    pop); and D9 /0, /2, /3 fld, fst and fstp of a dword at [edi + n] (operand n)."""
    data = bytes.fromhex(raw)
    if data == b"\x89\xf0":
        return ("handle", None, "mov eax, esi")
    if data == b"\xd9\xe8":
        return ("one", None, "fld1")
    if len(data) == 2 and data[0] in (0xd9, 0xde):
        kind = {(0xd9, 0xc8): "fxch", (0xde, 0xf0): "fdivrp", (0xde, 0xf8): "fdivp"}.get((data[0], data[1] & 0xf8))
        return kind and (kind, data[1] & 7, f"{kind} st({data[1] & 7})")
    decoded = memory_operand(raw)
    if not decoded or data[0] != 0xd9 or decoded["base"] != "edi" or decoded["width"] != "dword":
        return None
    kind = {0: "fld", 2: "fst", 3: "fstp"}[(data[1] >> 3) & 7]
    disp = decoded["disp"]
    return (kind, disp, f"{kind} dword ptr [edi {'-' if disp < 0 else '+'} 0x{abs(disp):x}]")


def run_setup_x87(steps, domain, reads):
    """Execute a setup handler's `steps` (SETUP_MAPPED_HANDLERS) on the x87 in `domain` (X87Arithmetic or
    X87SetupNames); return ({record offset: the last value stored there}, problems).

    Each instruction is decoded from its bytes with decode_setup_x87(), not from its text, and its text must be how
    capstone writes what the bytes decode to. `call float` pushes the next of `reads` as the domain loads it (the float
    reader returns a float32 in ST0); fld of [edi + n] loads what the handler stored there; fst and fstp store ST0 with
    the domain's rounding, fstp then popping. It stops at the step whose text is a jump back to the tag loop. Problems:
    any other instruction, a record offset read before it is written, more reads than given, an x87 stack over 8
    registers or popped empty, and a stack not empty at the end."""
    stack, record, pending = [], {}, list(reads)
    problems = []

    def fail(va, message):
        problems.append(f"{va}: {message}")

    for va, raw, text in steps:
        if text.startswith("j"):
            break
        if text == "call float":
            if not pending:
                fail(va, "calls the float reader more often than the tag has values")
                break
            stack.insert(0, domain.load(pending.pop(0)))
        else:
            decoded = raw and decode_setup_x87(raw)
            if not decoded:
                fail(va, f"{raw} ({text}) is not an instruction the replay executes")
                break
            kind, operand, written = decoded
            if written != text:
                fail(va, f"{raw} decodes to {written!r}, not {text!r}")
                break
            if kind in ("fxch", "fdivrp", "fdivp", "fst", "fstp") and len(stack) <= (operand if kind in (
                    "fxch", "fdivrp", "fdivp") else 0):
                fail(va, f"{text} reads past an x87 stack holding {len(stack)}")
                break
            if kind == "one":
                stack.insert(0, domain.one())
            elif kind == "fld":
                if operand not in record:
                    fail(va, f"reads record + 0x{operand:x} before the handler writes it")
                    break
                stack.insert(0, domain.load(record[operand]))
            elif kind in ("fst", "fstp"):
                record[operand] = domain.store(stack[0])
                if kind == "fstp":
                    stack.pop(0)
            elif kind == "fxch":
                stack[0], stack[operand] = stack[operand], stack[0]
            elif kind in ("fdivrp", "fdivp"):
                top, other = stack[0], stack[operand]
                stack[operand] = domain.divide(top, other) if kind == "fdivrp" else domain.divide(other, top)
                stack.pop(0)
        if len(stack) > 8:
            fail(va, "overflows the x87 stack")
            break
    if not problems and stack:
        problems.append(f"the x87 stack holds {len(stack)} values at the end")
    if not problems and pending:
        problems.append(f"{len(pending)} values are never read")
    return record, problems


def setup_suspension_writes(field, entry=None, precisions=X87_PRECISIONS):
    """What one SUSPENSION_NATURAL_LENGTH declaration's handler stores: run_setup_x87() at each x87 precision control
    (X87_PRECISIONS) on the float32 bits the float reader returns for its two values at that precision
    (setup_float32()). `reads` gives each value as written with its bits and value, or `by_precision` when the reader
    gives different float32 at different precisions (setup_bits()). `stores` gives each record write with its field,
    the expression it computes (`computes`, the map's `values`) and, when every precision stores the same bits, its
    float32 bits and value; a store whose bits differ by precision has both None and its own `by_precision`. When any
    precision raises an exception besides precision, every store's bits and value are None. `established` says
    whether every store has its bits; otherwise the declaration's `by_precision` (each precision's stores) and `raised`
    say what happened."""
    entry = SETUP_MAPPED_HANDLERS["SUSPENSION_NATURAL_LENGTH"] if entry is None else entry
    tokens = setup_values(field["written"], field["line"], "SUSPENSION_NATURAL_LENGTH")
    reads = {precision: [setup_float32(token, precision) for token in tokens] for precision in precisions}
    results = {}
    for precision in precisions:
        domain = X87Arithmetic(precision)
        stores, problems = run_setup_x87(entry["steps"], domain, reads[precision])
        if problems:
            raise ValueError("the SUSPENSION_NATURAL_LENGTH replay failed: " + "; ".join(problems))
        results[precision] = (stores, frozenset(domain.raised))
    raised = sorted(set().union(*(conditions for _, conditions in results.values())))
    out = {"line": field["line"],
           "reads": [{"written": token, **setup_bits({precision: reads[precision][index] for precision in precisions})}
                     for index, token in enumerate(tokens)],
           "established": False, "stores": []}
    for write in entry["record_writes"].values():
        offset = int(write["offset"], 16)
        stored = setup_bits({precision: None if raised else stores.get(offset)
                             for precision, (stores, _) in results.items()})
        out["stores"].append({"offset": write["offset"], "field": write["field"],
                              "computes": entry["values"][write["offset"]], **stored})
    established = all(store["bits"] is not None for store in out["stores"])
    out["established"] = established
    if not established:
        out["by_precision"] = {str(precision): {f"0x{offset:x}": None if bits is None else f"0x{bits:08x}"
                                                for offset, bits in sorted(stores.items())}
                               for precision, (stores, _) in results.items()}
        out["raised"] = raised
    return out


def capstone_immediate(value):
    """An immediate as capstone writes it: decimal up to 9, hex from 10 on."""
    return str(value) if 0 <= value <= 9 else f"0x{value:x}"


def decode_setup_move(raw):
    """Decode one instruction run_setup_moves() executes from its hex bytes into (operation, operand, the text capstone
    writes for it), or None: BB/BA imm32 mov ebx/edx, imm32 (`set`); 89 F0 mov eax, esi (`handle`); 89 /r with EAX
    and C7 /0 imm32 stores of a dword at [edi + n] (`store`, `constant`); 8B /r loads of EAX from [ebp + n]
    (`reload`); and D9 /3 fstp of a dword at [edi + n] or [ebp + n] (`fstp`)."""
    data = bytes.fromhex(raw)
    if len(data) == 5 and data[0] in (0xbb, 0xba):
        register, value = "ebx" if data[0] == 0xbb else "edx", int.from_bytes(data[1:], "little")
        return ("set", (register, value), f"mov {register}, {capstone_immediate(value)}")
    if data == b"\x89\xf0":
        return ("handle", None, "mov eax, esi")
    decoded = memory_operand(raw)
    if not decoded or decoded["width"] != "dword":
        return None
    base, disp = decoded["base"], decoded["disp"]
    where = f"dword ptr [{base} {'-' if disp < 0 else '+'} 0x{abs(disp):x}]"
    if data[0] == 0xd9:
        if (data[1] >> 3) & 7 != 3 or base not in ("edi", "ebp"):
            return None
        return ("fstp", (base, disp), f"fstp {where}")
    if decoded["kind"] == "store" and base == "edi" and data[0] == 0xc7:
        return ("constant", (disp, decoded["register"]), f"mov {where}, {capstone_immediate(decoded['register'])}")
    if decoded["kind"] == "store" and base == "edi" and decoded["register"] == "eax":
        return ("store", disp, f"mov {where}, eax")
    if decoded["kind"] == "load" and base == "ebp" and decoded["register"] == "eax":
        return ("reload", disp, f"mov eax, {where}")
    return None


def run_setup_moves(steps, names, table):
    """Execute MASS's `steps` (SETUP_MAPPED_HANDLERS) on names; return ({record offset: the name stored there},
    {name: {spill, slot, reload, store}} for each value that reaches the record through a stack slot, problems).

    Each instruction is decoded from its bytes with decode_setup_move(), not from its text, and its text must be how
    capstone writes what the bytes decode to. `call enum` needs the reader in EAX (mov eax, esi) and `table`'s entry
    count in EBX and address in EDX, and leaves the first of `names` in EAX. `call float` needs the reader in EAX,
    pushes the next name on the x87 stack (the float reader returns its value in ST0) and leaves EAX unknown. fstp
    stores ST0 at [edi + n] or in the stack slot [ebp + n] and pops; mov eax, [ebp + n] reloads a slot; mov [edi + n],
    eax stores what EAX holds; mov [edi + n], 0 stores `zero`. It stops at the step whose text is a jump back to the
    tag loop. Problems: any other instruction, a reader called without its arguments, a slot reloaded before it is
    written, EAX stored while unknown, more reads than names, an x87 stack popped empty or not empty at the end, and
    names never read."""
    count, address = table["entries"], int(table["va"], 16)
    pending, stack, slots, record, spills, problems = list(names), [], {}, {}, {}, []
    registers = {"eax": None, "ebx": None, "edx": None}
    reloaded = None

    def fail(va, message):
        problems.append(f"{va}: {message}")

    for va, raw, text in steps:
        if text.startswith("j"):
            break
        if text in ("call enum", "call float"):
            if registers["eax"] != "reader":
                fail(va, f"{text} without the reader in EAX")
                break
            if not pending:
                fail(va, "calls a reader more often than the tag has values")
                break
            if text == "call enum":
                if (registers["ebx"], registers["edx"]) != (count, address):
                    fail(va, f"calls the enum reader without EBX = {count} and EDX = 0x{address:x}")
                    break
                registers["eax"], reloaded = pending.pop(0), None
            else:
                stack.insert(0, pending.pop(0))
                registers["eax"] = reloaded = None
            continue
        decoded = raw and decode_setup_move(raw)
        if not decoded:
            fail(va, f"{raw} ({text}) is not an instruction the replay executes")
            break
        kind, operand, written = decoded
        if written != text:
            fail(va, f"{raw} decodes to {written!r}, not {text!r}")
            break
        if kind == "set":
            registers[operand[0]] = operand[1]
        elif kind == "handle":
            registers["eax"], reloaded = "reader", None
        elif kind == "fstp":
            if not stack:
                fail(va, f"{text} pops an empty x87 stack")
                break
            base, disp = operand
            if base == "edi":
                record[disp] = stack.pop(0)
            else:
                slots[disp] = (stack.pop(0), va)
        elif kind == "reload":
            if operand not in slots:
                fail(va, f"reloads the stack slot ebp - 0x{-operand:x} before it is written")
                break
            registers["eax"] = slots[operand][0]
            reloaded = {"spill": slots[operand][1], "slot": setup_offset_text(operand), "reload": va}
        elif kind == "store":
            if registers["eax"] in (None, "reader"):
                fail(va, f"stores EAX at record + 0x{operand:x} while it holds no value")
                break
            record[operand] = registers["eax"]
            if reloaded:
                spills[registers["eax"]] = {**reloaded, "store": va}
        elif kind == "constant":
            disp, value = operand
            record[disp] = "zero" if value == 0 else capstone_immediate(value)
    if not problems and stack:
        problems.append(f"the x87 stack holds {len(stack)} values at the end")
    if not problems and pending:
        problems.append(f"{len(pending)} values are never read")
    return record, spills, problems


def setup_mass_writes(field, entry=None, kinds=None, precisions=X87_PRECISIONS):
    """What one MASS declaration's handler stores, from its word and four numbers as written.

    The word is resolved with body_mass_kind() over BODY_MASS_KINDS, the table the handler passes: `word` gives it as
    written, whether an entry matched (`listed`, ignoring the case of A-Z), and for a listed word the index the enum
    reader returns and the entry it matched. Each number is the float32 the float reader returns for it at each x87
    precision control (setup_float32(); `reads`, in the line's order, with `by_precision` where the precisions read
    different float32: setup_bits()). `stores` gives every record write, in offset order, with its field, its `source`
    (the map's names: `word_index`, `first` .. `fourth`, `zero`) and its value and float32 or integer bits: the index
    at + 0x114, the second, third and fourth numbers at + 0x118/+ 0x11c/+ 0x120, 0 at + 0x124 and the first number at
    + 0x128. A number the precisions read differently is stored with bits and value None and its `by_precision`.
    `established` says whether every store has its bits. For a word no entry matches, the ASCII enum reader calls
    0x0040a640 before it returns, and what that routine does is not mapped, so whether the handler returns to store
    anything is not established: `established` is False and every store's value and bits are None."""
    entry = SETUP_MAPPED_HANDLERS["MASS"] if entry is None else entry
    kinds = BODY_MASS_KINDS if kinds is None else kinds
    tokens = setup_values(field["written"], field["line"], "MASS")
    word, numbers = tokens[0], tokens[1:]
    index, listed = body_mass_kind(word, kinds)
    reads = [setup_bits(setup_float32_by_precision(token, precisions)) for token in numbers]
    names = entry["names"]
    sources = {"zero": {"bits": "0x00000000", "value": 0}}
    if listed:
        sources[names[0]] = {"bits": f"0x{index:08x}", "value": index}
    sources.update(zip(names[1:], reads, strict=True))
    stores = [{"offset": write["offset"], "field": write["field"], "source": write["source"],
               **(sources[write["source"]] if listed else {"bits": None, "value": None})}
              for write in sorted(entry["record_writes"].values(), key=lambda item: int(item["offset"], 16))]
    return {"line": field["line"],
            "word": {"written": word, "listed": listed,
                     **({"index": index, "entry": kinds["words"][index][0], "entry_va": kinds["words"][index][1]}
                        if listed else {})},
            "reads": [{"written": token, **read} for token, read in zip(numbers, reads, strict=True)],
            "established": listed and all(store["bits"] is not None for store in stores), "stores": stores}


def setup_aerofoil_record_writes(field, entry=None, precisions=X87_PRECISIONS):
    """What one AEROFOIL_ANGLES declaration stores in the setup record: the float32 the float reader returns for its
    first number at + 0x58 and for its second at + 0x5c (`stores`, with each record write's field and `source`), from
    the fstp at 0x0052456a and 0x00524575. Each is read at every x87 precision control (setup_float32()) and has its
    bits and value when all give the same float32, else both None and `by_precision` (setup_bits()); `established`
    says whether both are the same. What the handler then does with the body is setup_aerofoil_angles()'s."""
    entry = SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"] if entry is None else entry
    tokens = setup_values(field["written"], field["line"], "AEROFOIL_ANGLES")
    reads = {name: setup_bits(setup_float32_by_precision(token, precisions))
             for name, token in zip(entry["names"], tokens, strict=True)}
    return {"line": field["line"],
            "reads": [{"written": token, **reads[name]} for token, name in zip(tokens, entry["names"], strict=True)],
            "established": all(read["bits"] is not None for read in reads.values()),
            "stores": [{"offset": write["offset"], "field": write["field"], "source": write["source"],
                        **reads[write["source"]]}
                       for write in sorted(entry["record_writes"].values(), key=lambda item: int(item["offset"], 16))]}


# The x87's FPATAN and FSIN results are taken to be within this relative distance of the exact value. The Intel SDM
# (Vol. 1, 8.3.10) gives a worst-case error below 1 ulp of the 64-bit significand (2^-63) when rounding to nearest;
# 2^-61 leaves room for FSIN's argument reduction on small arguments. That room is only taken for FSIN arguments up
# to AEROFOIL_SIN_LIMIT (3*pi/4) in magnitude, where the reduction removes at most one multiple of pi/2 and, wherever
# it removes one, |sin| is at least sin(pi/4); a larger argument leaves the stored sine unestablished. A float32 store
# of such a result is established only when every value within that distance rounds to the same float32
# (aerofoil_float32_within()).
AEROFOIL_TRANSCENDENTAL_ERROR = Fraction(1, 1 << 61)
AEROFOIL_DECIMAL_DIGITS = 90
AEROFOIL_PI = Decimal("3.14159265358979323846264338327950288419716939937510582097494459230781640628620899862803482534211706798")
AEROFOIL_SIN_LIMIT = Fraction(AEROFOIL_PI) * 3 / 4


def _aerofoil_decimal(value):
    """An exact rational as a Decimal of AEROFOIL_DECIMAL_DIGITS digits."""
    value = Fraction(value)
    with localcontext() as context:
        context.prec = AEROFOIL_DECIMAL_DIGITS
        return Decimal(value.numerator) / Decimal(value.denominator)


def _aerofoil_atan(z):
    """arctan(z) for |z| <= 1 as a Decimal, by Euler's series sum((2n)!! / (2n + 1)!! * z^(2n+1) / (1 + z^2)^(n+1)),
    whose terms shrink by at least half each step."""
    with localcontext() as context:
        context.prec = AEROFOIL_DECIMAL_DIGITS
        ratio = z * z / (1 + z * z)
        term = z / (1 + z * z)
        total, n = term, 0
        while abs(term) > Decimal(10) ** -(AEROFOIL_DECIMAL_DIGITS - 5):
            n += 1
            term = term * ratio * (2 * n) / (2 * n + 1)
            total += term
        return total


def aerofoil_atan2(y, x):
    """atan2(y, x) for exact rationals y and x >= 0, not both 0, as a Decimal: what FPATAN computes for ST(1) = y and
    ST(0) = x before any rounding."""
    if x < 0:
        raise ValueError("aerofoil_atan2() takes x >= 0")
    half_pi = AEROFOIL_PI / 2
    if x == 0:
        return half_pi if y > 0 else -half_pi
    z = _aerofoil_decimal(Fraction(y) / Fraction(x))
    with localcontext() as context:
        context.prec = AEROFOIL_DECIMAL_DIGITS
        if abs(z) <= 1:
            return _aerofoil_atan(z)
        return (half_pi if z > 0 else -half_pi) - _aerofoil_atan(1 / z)


def aerofoil_sin(x):
    """sin(x) for an exact rational x with |x| <= AEROFOIL_SIN_LIMIT as a Decimal, by its Taylor series (which loses
    digits to cancellation for large |x|)."""
    if abs(Fraction(x)) > AEROFOIL_SIN_LIMIT:
        raise ValueError(f"aerofoil_sin() takes |x| <= 3*pi/4, not {float(x)!r}")
    value = _aerofoil_decimal(x)
    with localcontext() as context:
        context.prec = AEROFOIL_DECIMAL_DIGITS
        term, total, n = value, value, 0
        while abs(term) > Decimal(10) ** -(AEROFOIL_DECIMAL_DIGITS - 5):
            n += 1
            term = -term * value * value / ((2 * n) * (2 * n + 1))
            total += term
        return total


def aerofoil_float32_within(value):
    """The float32 bits an fstp of an x87 FPATAN or FSIN result gives, from the exact result's Decimal value: the
    float32 every value within AEROFOIL_TRANSCENDENTAL_ERROR of it (and the Decimal's own error) rounds to, or None
    when that interval holds a float32 rounding boundary."""
    exact = Fraction(value)
    if exact == 0:
        return 0
    margin = abs(exact) * AEROFOIL_TRANSCENDENTAL_ERROR + Fraction(1, 10 ** (AEROFOIL_DECIMAL_DIGITS - 10))
    low, high = float32_nearest(exact - margin), float32_nearest(exact + margin)
    return low if low == high else None


def _aerofoil_constant(va):
    """A float32 SETUP_AEROFOIL_CONSTANTS holds, as its bits."""
    return int.from_bytes(bytes.fromhex(SETUP_AEROFOIL_CONSTANTS[va]), "little")


def _x87_negate(value):
    """fchs: the sign flips, a zero's included."""
    exact, negative_zero = value
    if exact is None:
        return value
    return (-exact, not negative_zero) if exact == 0 else (-exact, False)


def setup_aerofoil_read(y_bits, precision):
    """What 0x005142d0 leaves in its out slot when it finds an element whose + 0x0c holds y_bits, at one x87
    precision control (X87_PRECISIONS); return {"clamped", "asin", "slot", "raised"}, bits as integers or None.

    0x005142d0 passes the element + 8 to 0x0042af70, which loads the dword at + 4 (element + 0x0c) and clamps it:
    below -1.0 (the qword at 0x0054b714), or unordered, it uses -1.0 (jb at 0x0042af8e); above 0x3f800000 as a signed
    integer (1.0, and every larger positive float) it uses 1.0 (jle at 0x0042af9a). It calls 0x00536040 with that in
    ST0: fld st(0), fmul st(0) and fld1, fsubrp st(1) leave 1 - x*x (each rounded to the precision); 0x0053b3ba runs
    fsqrt on it when ftst finds it not below 0 (here always, as |x| <= 1); and 0x00535fb3, after both fxch st(1), runs
    fpatan on ST(1) = x and ST(0) = the root: atan2(x, sqrt(1 - x*x)). That path needs bit 0 of the byte at
    0x00598018 clear, as fr3.exe's image has it; 0x0053e6e0 sets it after a check that is not mapped, and the other
    path (0x0053b354) is not mapped. 0x005142d0 then stores that result as a float32 (fstp [ebx] at 0x005142f5),
    subtracts it from the float32 at 0x0057fe88 (fsub [ebx]), negates (fchs) and stores the float32 (0x00514300):
    f32(f32(asin) - 0x0057fe88's value). `asin` is None when FPATAN's result does not settle the float32 it stores
    (aerofoil_float32_within()); then so is `slot`."""
    domain = X87Arithmetic(precision)
    out = {"clamped": None, "asin": None, "slot": None, "raised": []}
    if y_bits is None:
        return out
    exponent, fraction = (y_bits >> FLOAT32_MANTISSA) & 0xff, y_bits & ((1 << FLOAT32_MANTISSA) - 1)
    signed = y_bits - (1 << 32) if y_bits & 0x80000000 else y_bits
    if exponent == 0xff and fraction:
        clamped = 0xbf800000
    elif exponent != 0xff and float32_exact(y_bits) < -1 or y_bits == 0xff800000:
        clamped = 0xbf800000
    elif signed > 0x3f800000:
        clamped = 0x3f800000
    else:
        clamped = y_bits
    domain.load(y_bits) if exponent != 0xff else None
    out["clamped"] = clamped
    x = domain.load(clamped)
    root = domain.sqrt(domain.subtract(domain.one(), domain.multiply(x, x)))
    if x[0] is None or root[0] is None:
        return {**out, "raised": sorted(domain.raised)}
    if x[0] == 0:
        angle = 0x80000000 if x[1] else 0
    else:
        angle = aerofoil_float32_within(aerofoil_atan2(x[0], root[0]))
    out["asin"] = angle
    if angle is None:
        return {**out, "raised": sorted(domain.raised)}
    difference = domain.subtract(domain.load(_aerofoil_constant("0x0057fe88")), domain.load(angle))
    out["slot"] = domain.store(_x87_negate(difference))
    out["raised"] = sorted(domain.raised)
    return out


def setup_aerofoil_written_y(argument_bits, precision):
    """The float32 0x00514140 leaves at a found element's + 0x0c when it is handed argument_bits, at one x87 precision
    control; return {"angle", "y", "raised"}, bits as integers or None.

    It loads its stack argument, adds the float32 at 0x0057fe7c (fadd at 0x005141af) and stores the float32 on the
    stack (0x005141b8), pushes 0 and calls 0x0042afe0 with EAX = element + 8. 0x0042afe0 keeps EAX in EDX and calls
    0x0042cf90 with each of its two arguments; its second call, with the stored sum, has fsin's result stored as a
    float32 through its second pointer, [ebp - 0xc] (fstp at 0x0042cfa6 after the fxch at 0x0042cfa4), which the
    mov at 0x0042b011 and 0x0042b014 copy to [edx + 4]: element + 0x0c. `y` is None when FSIN's result does not settle
    that float32 (aerofoil_float32_within()) or the stored sum is beyond AEROFOIL_SIN_LIMIT in magnitude."""
    domain = X87Arithmetic(precision)
    angle = domain.store(domain.add(domain.load(argument_bits), domain.load(_aerofoil_constant("0x0057fe7c"))))
    if angle is None or abs(float32_exact(angle)) > AEROFOIL_SIN_LIMIT:
        y = None
    else:
        y = aerofoil_float32_within(aerofoil_sin(float32_exact(angle)))
    return {"angle": angle, "y": y, "raised": sorted(domain.raised)}


AEROFOIL_STEP_REGISTERS = ("eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi")
AEROFOIL_STEP_CONDITIONS = {0x2: "b", 0x3: "ae", 0x4: "e", 0x5: "ne"}


def _aerofoil_memory(data, at):
    """Decode the ModRM memory operand at data[at]: (text without a size, base register or None, displacement,
    length), or None for a register operand or an SIB byte other than [esp]."""
    modrm = data[at]
    mod, rm = modrm >> 6, modrm & 7
    if mod == 3:
        return None
    if rm == 4:
        if mod != 0 or len(data) <= at + 1 or data[at + 1] != 0x24:
            return None
        return "[esp]", "esp", 0, 2
    if mod == 0 and rm == 5:
        address = int.from_bytes(data[at + 1:at + 5], "little")
        return f"[0x{address:x}]", None, address, 5
    base = AEROFOIL_STEP_REGISTERS[rm]
    if mod == 0:
        return f"[{base}]", base, 0, 1
    size = 1 if mod == 1 else 4
    disp = int.from_bytes(data[at + 1:at + 1 + size], "little", signed=True)
    return f"[{base} {'-' if disp < 0 else '+'} {capstone_immediate(abs(disp))}]", base, disp, 1 + size


def decode_setup_aerofoil(raw, va):
    """Decode one instruction run_setup_aerofoil() executes from its hex bytes at va, per the Intel SDM's opcode
    tables, into (operation, operands, the text capstone writes for it), or None for any other instruction: lea; mov
    between registers (89 /r), from memory (8b /r, a1) and of an imm32 (b8+r); inc and push of a register; push
    imm32; add and sub of an imm8 to a register (83 /0, /5); test (85 /r); call, jmp and the jb, jae, je and jne jumps;
    fld, fst and fstp m32 (d9 /0, /2, /3); fmul and fsub m32 (d8 /1, /4); fabs, fld1, fcompp, fnstsw ax and sahf."""
    data = bytes.fromhex(raw)
    op, size = data[0], len(data)

    def register(field):
        return AEROFOIL_STEP_REGISTERS[(data[1] >> 3) & 7] if field == "reg" else AEROFOIL_STEP_REGISTERS[data[1] & 7]

    def memory():
        decoded = _aerofoil_memory(data, 1) if size > 1 else None
        return decoded if decoded and 1 + decoded[3] == size else None

    if op == 0x8d and (decoded := memory()):
        return ("lea", (register("reg"), decoded[1], decoded[2]), f"lea {register('reg')}, {decoded[0]}")
    if op == 0x89 and size == 2 and data[1] >> 6 == 3:
        return ("mov", (register("rm"), register("reg")), f"mov {register('rm')}, {register('reg')}")
    if op == 0x8b and (decoded := memory()):
        return ("load", (register("reg"), decoded[1], decoded[2]), f"mov {register('reg')}, dword ptr {decoded[0]}")
    if op == 0xa1 and size == 5:
        address = int.from_bytes(data[1:], "little")
        return ("load", ("eax", None, address), f"mov eax, dword ptr [0x{address:x}]")
    if 0xb8 <= op <= 0xbf and size == 5:
        value = int.from_bytes(data[1:], "little")
        return ("set", (AEROFOIL_STEP_REGISTERS[op - 0xb8], value),
                f"mov {AEROFOIL_STEP_REGISTERS[op - 0xb8]}, {capstone_immediate(value)}")
    if 0x40 <= op <= 0x47 and size == 1:
        return ("inc", AEROFOIL_STEP_REGISTERS[op - 0x40], f"inc {AEROFOIL_STEP_REGISTERS[op - 0x40]}")
    if 0x50 <= op <= 0x57 and size == 1:
        return ("push", ("register", AEROFOIL_STEP_REGISTERS[op - 0x50]), f"push {AEROFOIL_STEP_REGISTERS[op - 0x50]}")
    if op == 0x68 and size == 5:
        value = int.from_bytes(data[1:], "little")
        return ("push", ("immediate", value), f"push {capstone_immediate(value)}")
    if op == 0x83 and size == 3 and data[1] >> 6 == 3 and (data[1] >> 3) & 7 in (0, 5):
        name = "add" if (data[1] >> 3) & 7 == 0 else "sub"
        return (name, (register("rm"), data[2]), f"{name} {register('rm')}, {capstone_immediate(data[2])}")
    if op == 0x85 and size == 2 and data[1] >> 6 == 3:
        return ("test", (register("rm"), register("reg")), f"test {register('rm')}, {register('reg')}")
    if op in (0xe8, 0xe9) and size == 5:
        target = (va + 5 + int.from_bytes(data[1:], "little", signed=True)) & 0xffffffff
        return ("call" if op == 0xe8 else "jmp", target, f"{'call' if op == 0xe8 else 'jmp'} 0x{target:x}")
    if size == 2 and 0x70 <= op <= 0x7f and op & 0xf in AEROFOIL_STEP_CONDITIONS:
        condition, target = AEROFOIL_STEP_CONDITIONS[op & 0xf], va + 2 + int.from_bytes(data[1:], "little", signed=True)
        return ("jcc", (condition, target), f"j{condition} 0x{target:x}")
    if size == 6 and op == 0x0f and data[1] >> 4 == 8 and data[1] & 0xf in AEROFOIL_STEP_CONDITIONS:
        condition = AEROFOIL_STEP_CONDITIONS[data[1] & 0xf]
        target = (va + 6 + int.from_bytes(data[2:], "little", signed=True)) & 0xffffffff
        return ("jcc", (condition, target), f"j{condition} 0x{target:x}")
    fixed = {"d9e1": ("fabs", None, "fabs"), "d9e8": ("fld1", None, "fld1"), "ded9": ("fcompp", None, "fcompp"),
             "dfe0": ("fnstsw", None, "fnstsw ax"), "9e": ("sahf", None, "sahf")}
    if raw in fixed:
        return fixed[raw]
    kind = {(0xd9, 0): "fld", (0xd9, 2): "fst", (0xd9, 3): "fstp", (0xd8, 1): "fmul", (0xd8, 4): "fsub"}.get(
        (op, (data[1] >> 3) & 7) if size > 1 else None)
    if kind and (decoded := memory()):
        return (kind, (decoded[1], decoded[2]), f"{kind} dword ptr {decoded[0]}")
    return None


# The register values run_setup_aerofoil() tracks: the loader's reader (ESI), the setup record (EDI in the loader,
# EAX after the copy reloads it), the body record the lookup returned, its name (body + 1, where find_body_record.asm
# compares names), the address of a stack slot, an immediate, a dword read from an absolute address, the x87 status
# word, and None for a value it does not know.
AEROFOIL_READER, AEROFOIL_RECORD, AEROFOIL_BODY, AEROFOIL_BODY_NAME = ("reader",), ("record",), ("body",), ("name",)


class SetupAerofoilMachine:
    """What run_setup_aerofoil() needs from outside the steps: `domain` (X87Arithmetic) for the x87, `reads` for the
    float reader, `record` ({payload offset: float32 bits}), `frame` ({EBP displacement: a stack slot's value}),
    `registers` at the first step, and `world` with get(kind, slot), set(kind, bits), lookup() and warn(format,
    argument) for the calls. `events` collects what happens, in order."""

    def __init__(self, domain, world, registers, frame, record=None, reads=()):
        self.domain, self.world = domain, world
        self.registers = {name: None for name in AEROFOIL_STEP_REGISTERS} | registers
        self.frame, self.record, self.reads = dict(frame), dict(record or {}), list(reads)
        self.stack, self.x87, self.status, self.carry, self.zero = [], [], None, None, None
        self.events, self.problems = [], []


def run_setup_aerofoil(steps, machine, out_slot, targets=None, calls=None):
    """Execute AEROFOIL_ANGLES's handler or the setup copy's tail (`steps`) on `machine`; return the label the run
    ends at: `next_tag`, `exit` or another symbolic jump target (`no_body`), or None after a problem.

    Each instruction is decoded from its bytes with decode_setup_aerofoil() and its text must be how capstone writes
    it; a call is written `call <name>` and must call SETUP_STEP_CALLS's routine, a jump back to the tag loop `jne
    next_tag` or `jmp next_tag`, a jump out of the steps `je <target>` (`targets`), and the copy's two exits (lea esp,
    [ebp - 0x10], then the pops and ret that copy_setup_record's `exits` check) `exit`. `call float` needs the reader
    in EAX and pushes the next read; `call get` needs the body in EAX, the address of `out_slot` in EBX and the kind in
    EDX and sets the slot to world.get(kind, slot)'s value; `call set` needs the body in EAX, the kind in EDX and the
    float32 its stack argument holds, which it pops (ret 4); `call warn` passes the two pushed dwords to world.warn();
    `call lookup` needs the record in EAX. Each call returns in EAX; the readers, the lookup, 0x005142d0 and
    0x00514140 keep EBX, ECX, ESI and EDI (their saves and pops are byte-checked), and so, by assumption, does
    0x004f9600. The x87 instructions run on the machine's domain: fmul by a SETUP_AEROFOIL_CONSTANTS float32, fsub of
    a record dword, fcompp setting C0 and C3 as the Intel SDM says (ST(0) < ST(1): C0; equal: C3), which fnstsw ax and
    sahf copy to CF and ZF. A jae whose CF is not known (a value is None) skips ahead, as both of its paths only differ
    by a call of 0x004f9600, and is recorded as such. Problems: any other instruction or form, a call without its
    arguments, a read of a stack slot or record dword before it is written, a jump backwards, and a run that falls off
    the steps."""
    calls = SETUP_STEP_CALLS if calls is None else calls
    targets = {} if targets is None else targets
    index, order = 0, [int(va, 16) for va, _, _ in steps]
    domain, regs = machine.domain, machine.registers

    def fail(va, message):
        machine.problems.append(f"{va}: {message}")

    def jump_to(va, target):
        if target not in order or order.index(target) <= order.index(int(va, 16)):
            fail(va, f"jumps to 0x{target:x}, which is not a later step")
            return None
        return order.index(target)

    while index < len(steps):
        va, raw, text = steps[index]
        index += 1
        words = text.split()
        decoded = raw and decode_setup_aerofoil(raw, int(va, 16))
        if text == "exit":
            if raw != "8d65f0":
                fail(va, f"{raw} is not lea esp, [ebp - 0x10]")
                return None
            machine.events.append(("end", "exit"))
            return "exit"
        if not decoded:
            fail(va, f"{raw} ({text}) is not an instruction the replay executes")
            return None
        kind, operand, written = decoded
        if kind == "call":
            if words[0] != "call" or words[1] not in calls or calls[words[1]] != operand:
                fail(va, f"{raw} calls 0x{operand:x}, not {text!r}")
                return None
        elif words[-1] in ("next_tag", *targets):
            if kind not in ("jmp", "jcc") or written.split()[0] != words[0]:
                fail(va, f"{raw} decodes to {written!r}, not {text!r}")
                return None
            if words[-1] != "next_tag" and operand[1] != int(targets[words[-1]], 16):
                fail(va, f"{raw} jumps to 0x{operand[1]:x}, not {words[-1]} ({targets[words[-1]]})")
                return None
        elif written != text:
            fail(va, f"{raw} decodes to {written!r}, not {text!r}")
            return None
        if kind == "call":
            name = words[1]
            if name == "float":
                if regs["eax"] != AEROFOIL_READER or not machine.reads:
                    fail(va, "calls the float reader without the reader in EAX or a value to read")
                    return None
                machine.x87.insert(0, domain.load(machine.reads.pop(0)))
                regs["eax"] = None
            elif name == "get":
                if (regs["eax"], regs["ebx"]) != (AEROFOIL_BODY, ("frame", out_slot)) or regs["edx"] is None \
                        or regs["edx"][0] != "immediate":
                    fail(va, "calls 0x005142d0 without the body in EAX, the out slot in EBX and a kind in EDX")
                    return None
                found, slot = machine.world.get(regs["edx"][1], machine.frame.get(out_slot))
                machine.frame[out_slot] = slot
                machine.events.append(("get", regs["edx"][1], found, slot))
                regs["eax"] = ("immediate", int(found))
            elif name == "set":
                argument = machine.stack.pop() if machine.stack else None
                if regs["eax"] != AEROFOIL_BODY or regs["edx"] is None or regs["edx"][0] != "immediate" \
                        or not argument or argument[0] != "float":
                    fail(va, "calls 0x00514140 without the body in EAX, a kind in EDX and a float32 argument")
                    return None
                found = machine.world.set(regs["edx"][1], argument[1])
                machine.events.append(("set", regs["edx"][1], argument[1], found))
                regs["eax"] = regs["edx"] = ("immediate", int(found))
            elif name == "warn":
                if len(machine.stack) < 2:
                    fail(va, "calls 0x004f9600 with fewer than two pushed dwords")
                    return None
                machine.world.warn(machine.stack[-1], machine.stack[-2])
                machine.events.append(("warn", machine.stack[-1], machine.stack[-2]))
                regs["eax"] = None
            elif name == "lookup":
                if regs["eax"] != AEROFOIL_RECORD:
                    fail(va, "calls the body lookup without the record in EAX")
                    return None
                found = machine.world.lookup()
                machine.events.append(("lookup", found))
                regs["eax"] = AEROFOIL_BODY if found else ("immediate", 0)
            else:
                fail(va, f"{text} is not a call the replay executes")
                return None
        elif kind == "lea":
            target, base, disp = operand
            if base == "ebp":
                regs[target] = ("frame", disp)
            elif regs[base] == AEROFOIL_BODY and disp == 1:
                regs[target] = AEROFOIL_BODY_NAME
            else:
                fail(va, f"{text}: {base.upper()} holds no body")
                return None
        elif kind == "mov":
            regs[operand[0]] = regs[operand[1]]
        elif kind == "load":
            target, base, disp = operand
            if base is None:
                regs[target] = ("dword", disp)
            elif base == "ebp" and disp in machine.frame and machine.frame[disp] in (AEROFOIL_BODY, AEROFOIL_RECORD):
                regs[target] = machine.frame[disp]
            else:
                fail(va, f"{text} reads no body or record from the stack")
                return None
        elif kind == "set":
            regs[operand[0]] = ("immediate", operand[1])
        elif kind == "inc":
            if regs[operand] != AEROFOIL_BODY:
                fail(va, f"{text}: {operand.upper()} holds no body")
                return None
            regs[operand] = AEROFOIL_BODY_NAME
        elif kind == "push":
            machine.stack.append(regs[operand[1]] if operand[0] == "register" else ("immediate", operand[1]))
        elif kind in ("add", "sub"):
            if operand[0] != "esp" or operand[1] % 4:
                fail(va, f"{text} is not a whole-dword stack adjustment")
                return None
            for _ in range(operand[1] // 4):
                if kind == "sub":
                    machine.stack.append(None)
                elif machine.stack:
                    machine.stack.pop()
                else:
                    fail(va, f"{text} pops more than was pushed")
                    return None
        elif kind == "test":
            value = regs[operand[0]]
            if operand[0] != operand[1] or value is None:
                fail(va, f"{text}: {operand[0].upper()} is not known")
                return None
            machine.zero = value == ("immediate", 0)
        elif kind in ("jmp", "jcc"):
            condition = "mp" if kind == "jmp" else operand[0]
            target = operand if kind == "jmp" else operand[1]
            flag = {"mp": True, "e": machine.zero, "ne": None if machine.zero is None else not machine.zero,
                    "ae": None if machine.carry is None else not machine.carry,
                    "b": machine.carry}[condition]
            if flag is None and condition != "ae":
                fail(va, f"{text}: its flag is not known")
                return None
            if flag is None:
                machine.events.append(("branch", va, None))
                regs["eax"] = None
            elif condition == "ae":
                machine.events.append(("branch", va, flag))
            if flag is False:
                continue
            if words[-1] in ("next_tag", *targets):
                machine.events.append(("end", words[-1]))
                return words[-1]
            moved = jump_to(va, target)
            if moved is None:
                return None
            index = moved
        elif kind in ("fld", "fst", "fstp", "fmul", "fsub"):
            base, disp = operand
            if kind == "fld" or kind in ("fmul", "fsub"):
                if base is None and kind == "fmul" and f"0x{disp:08x}" in SETUP_AEROFOIL_CONSTANTS:
                    value = domain.load(_aerofoil_constant(f"0x{disp:08x}"))
                elif base == "ebp" and disp in machine.frame and isinstance(machine.frame[disp], tuple) \
                        and machine.frame[disp][:1] == ("float",):
                    value = domain.load(machine.frame[disp][1])
                elif base == "ebp" and disp in machine.frame and machine.frame[disp] is None:
                    value = domain.load(None)
                elif base is not None and regs[base] == AEROFOIL_RECORD and disp in machine.record:
                    value = domain.load(machine.record[disp])
                else:
                    fail(va, f"{text} reads nothing the replay holds")
                    return None
                if kind == "fld":
                    machine.x87.insert(0, value)
                elif not machine.x87:
                    fail(va, f"{text} with an empty x87 stack")
                    return None
                else:
                    machine.x87[0] = (domain.multiply if kind == "fmul" else domain.subtract)(machine.x87[0], value)
                continue
            if not machine.x87:
                fail(va, f"{text} with an empty x87 stack")
                return None
            bits = domain.store(machine.x87[0])
            if kind == "fstp":
                machine.x87.pop(0)
            if base == "esp" and disp == 0 and machine.stack and machine.stack[-1] is None:
                machine.stack[-1] = ("float", bits)
            elif base == "ebp":
                machine.frame[disp] = ("float", bits)
                if disp == out_slot:
                    machine.events.append(("product", bits))
            elif base is not None and regs[base] == AEROFOIL_RECORD:
                machine.record[disp] = bits
                machine.events.append(("record", disp, bits))
            else:
                fail(va, f"{text} writes nothing the replay holds")
                return None
        elif kind == "fabs":
            machine.x87[0] = domain.absolute(machine.x87[0])
        elif kind == "fld1":
            machine.x87.insert(0, domain.one())
        elif kind == "fcompp":
            if len(machine.x87) < 2:
                fail(va, "fcompp with fewer than two x87 values")
                return None
            top, other = machine.x87.pop(0), machine.x87.pop(0)
            if top[0] is None or other[0] is None:
                machine.status = None
            else:
                machine.status = {"c0": top[0] < other[0], "c3": top[0] == other[0]}
            machine.events.append(("compare", None if machine.status is None else not (top[0] >= other[0])))
        elif kind == "fnstsw":
            regs["eax"] = ("status",)
        elif kind == "sahf":
            if regs["eax"] != ("status",):
                fail(va, "sahf without the x87 status word in AH")
                return None
            machine.carry = None if machine.status is None else machine.status["c0"]
            machine.zero = None if machine.status is None else machine.status["c3"]
    fail(steps[-1][0], "the run falls off its last step")
    return None


def _aerofoil_derived_bits(element, offset, precision):
    """The float32 bits a resolved body AEROFOIL element's derived offset holds at one precision, or None when
    body_aerofoil_derived() does not establish it."""
    for entry in element["derived"]:
        if entry["offset"] != offset:
            continue
        if "bits" in entry:
            return int(entry["bits"], 16)
        if "by_precision" in entry:
            return int(entry["by_precision"][str(precision)]["bits"], 16)
    return None


def setup_aerofoil_body_lists(bodies, resolved=None):
    """{body name: [{position, source, line, path, kind, word}]}: each body's AEROFOIL list as resolve_body_aerofoils()
    gives it, from the head, with each element's kind index (element + 0x00, BODY_AEROFOIL_KINDS; None for a word no
    entry matches, whose stored value is not established)."""
    resolved = resolve_body_aerofoils(bodies) if resolved is None else resolved
    kinds = {}
    for name, entry in resolved.items():
        for element in entry["elements"]:
            store = next(store for store in element["stores"] if store["offset"] == "0x00")
            kinds[(name, element["line"])] = (store.get("stored"), store["word"])
    return {name: [{"position": position, "source": element["record"], "line": element["line"],
                    "path": element["path"], "kind": kinds[(element["record"], element["line"])][0],
                    "word": kinds[(element["record"], element["line"])][1], "derived": element["derived"]}
                   for position, element in enumerate(entry["loader_order"])]
            for name, entry in resolved.items()}


class SetupAerofoilWorld:
    """The bodies the setup loader's AEROFOIL_ANGLES handler and the setup copy's tail reach, at one x87 precision:
    each body's list (setup_aerofoil_body_lists()) with the + 0x0c each element holds now, starting from what the
    body loader left there and changed by each 0x00514140 that finds it. `body` is the body record the current run
    works on (None before a lookup finds one)."""

    def __init__(self, lists, precision):
        self.lists, self.precision = lists, precision
        self.y = {(name, element["position"]): _aerofoil_derived_bits(element, "0x0c", precision)
                  for name, elements in lists.items() for element in elements}
        self.body, self.found_body, self.trace = None, None, []

    def element(self, kind):
        """0x005142d0's and 0x00514140's walk: the first element of the body's list whose + 0x00 equals the kind, or
        None; raises KeyError when an element before the match has a kind that is not established."""
        for element in self.lists[self.body]:
            if element["kind"] is None:
                raise KeyError(f"{self.body} list position {element['position']} has no established kind")
            if element["kind"] == kind:
                return element
        return None

    def get(self, kind, slot):
        element = self.element(kind)
        entry = {"kind": kind, "element": element}
        if element is None:
            entry["slot_unchanged"] = slot[1] if slot else None
            self.trace.append(entry)
            return False, slot
        y = self.y[(self.body, element["position"])]
        read = setup_aerofoil_read(y, self.precision)
        entry.update({"y": y, **read})
        self.trace.append(entry)
        return True, ("float", read["slot"])

    def set(self, kind, bits):
        element = self.element(kind)
        entry = {"kind": kind, "set_element": element, "argument": bits}
        if element is not None:
            written = setup_aerofoil_written_y(bits, self.precision)
            self.y[(self.body, element["position"])] = written["y"]
            entry.update({"angle": written["angle"], "y_after": written["y"], "set_raised": written["raised"]})
        self.trace.append(entry)
        return element is not None

    def lookup(self):
        self.body = self.found_body
        return self.found_body is not None

    def warn(self, format_, argument):
        self.trace.append({"warn": format_, "argument": argument})


def _aerofoil_bits(bits):
    return None if bits is None else {"bits": f"0x{bits:08x}", "value": float32_value(bits)}


def _aerofoil_kinds(events, trace, entry):
    """Group one run's events (run_setup_aerofoil()) and world trace by kind, in the order the steps reach them."""
    words = {kind["kind"]: kind for kind in entry["kinds"]}
    table = int(BODY_AEROFOIL_KINDS["table"], 16)
    groups, current = [], None
    trace = list(trace)
    for event in events:
        if event[0] == "get":
            got = trace.pop(0)
            element = got["element"]
            current = {"kind": event[1], "word": BODY_AEROFOIL_KINDS["words"][event[1]][0],
                       "element": None if element is None else {key: element[key] for key in (
                           "position", "source", "line", "path")}}
            if element is None:
                current["slot_before"] = _aerofoil_bits(got["slot_unchanged"])
            else:
                current.update({"y": _aerofoil_bits(got["y"]), "clamped": _aerofoil_bits(got["clamped"]),
                                "asin": _aerofoil_bits(got["asin"]), "read": _aerofoil_bits(got["slot"])})
            groups.append(current)
        elif event[0] == "product":
            current["product"] = _aerofoil_bits(event[1])
        elif event[0] == "compare":
            current["over_one"] = event[1]
        elif event[0] == "warn":
            warned = trace.pop(0)
            format_, argument = warned["warn"], warned["argument"]
            address = f"0x{format_[1]:08x}" if format_ and format_[0] == "immediate" else None
            if argument == AEROFOIL_BODY_NAME:
                current["warning"] = {"format": address, "argument": "body + 1 (its name)"}
            elif argument and argument[0] == "dword" and (argument[1] - table) % 4 == 0:
                index = (argument[1] - table) // 4
                current["missing"] = {"format": address, "word": BODY_AEROFOIL_KINDS["words"][index][0],
                                      "entry": f"0x{argument[1]:08x}"}
            else:
                current["unknown_warning"] = {"format": address}
        elif event[0] == "set":
            done = trace.pop(0)
            current.update({"argument": _aerofoil_bits(done["argument"]), "set_found": event[3]})
            if event[3]:
                current.update({"angle": _aerofoil_bits(done["angle"]), "y_after": _aerofoil_bits(done["y_after"]),
                                "writes": SETUP_AEROFOIL_HELPERS["set"]["writes"]})
        elif event[0] == "branch" and event[2] is None:
            current["warning_branch"] = "not established: the compare's operands are not known"
    for group in groups:
        group["kind_entry"] = f"0x{table + 4 * group['kind']:08x}"
        if words.get(group["kind"]):
            group.setdefault("warning", None)
            group.setdefault("missing", None)
    return groups


def _aerofoil_merge(by_precision):
    """One JSON value from {precision: value}: the value when every precision gives the same, else
    {"by_precision": {...}} with no claim about which precision the game uses. Dicts with the same keys and lists of
    the same length merge item by item."""
    values = list(by_precision.values())
    first = values[0]
    if all(value == first for value in values):
        return first
    if all(isinstance(value, dict) for value in values) and all(value.keys() == first.keys() for value in values) \
            and not ({"bits", "value"} >= first.keys()):
        return {key: _aerofoil_merge({precision: value[key] for precision, value in by_precision.items()})
                for key in first}
    if all(isinstance(value, list) for value in values) and len({len(value) for value in values}) == 1:
        return [_aerofoil_merge({precision: value[index] for precision, value in by_precision.items()})
                for index in range(len(first))]
    return {"by_precision": {str(precision): value for precision, value in by_precision.items()}}


def setup_aerofoil_lookup(name, bodies):
    """find_body_record (0x005202b0) on a setup's name: the first body on the database's list whose name equals it,
    ignoring the case of A-Z (compare_names_ignoring_case.asm), or None. The body loader clears EBX (0x0051ff77 in
    load_body_database.asm) before it calls the record link (0x0051ff7b), which with EBX zero puts the record at the
    head of the list (0x0042efe2, 0x0042efe5), and the walk starts at the head (0x005202bb) and follows + 0x10
    (0x005202d3), so it meets the bodies in reverse file order: of two names that differ only in case, the later
    declaration is found."""
    for body in reversed(bodies):
        if ascii_casefold(body["type"]) == ascii_casefold(name):
            return body
    return None


def setup_aerofoil_angles(setups, bodies, entry=None, tail=None, precisions=X87_PRECISIONS):
    """setups.json's `aerofoil_angles`: for each setup that declares AEROFOIL_ANGLES or inherits, its body and what
    the handler and the setup copy's tail do with it, replayed over the setups in file order at each x87 precision.

    The loader (called after the body loader by 0x0051f830) looks each setup's name up in the body database when its
    :CAR_TYPE line creates the record and keeps the result at [ebp - 0x18] (setup_aerofoil_lookup()). The handler
    (SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"]) and the tail (SETUP_AEROFOIL_TAIL), run with run_setup_aerofoil(),
    store the two values in the record (the handler, the float32 the float reader returns for each at the run's
    precision: setup_float32(); the copy, what it has moved from the parent before its tail runs), and for kind 1
    (FRONT_SPOILER, with the first value) then kind 8 (REAR_SPOILER, with the second) call 0x005142d0, multiply what it
    left in the out slot by the degrees constant, compare |that - the value| with 1, call 0x00514140 with the value
    times the radians constant, and print a message when the difference is more than 1 or when 0x00514140 finds no
    element. The loader's out slot ([ebp - 0x28]) is written nowhere else, so a 0x005142d0 that finds no element
    leaves what the previous declaration left there (unknown before the first); the copy's ([ebp - 0x18] in its own
    frame) starts unknown each call. A body's element + 0x0c starts as the body loader left it
    (body_aerofoil_derived()) and changes when 0x00514140 finds the element (setup_aerofoil_written_y()).

    Each entry gives the body (`body`: its name and line, or null), its list (`list`) and `events` in file order: a
    declaration (`line`, `reads` and `stores` as setup_aerofoil_record_writes() gives them, and `kinds`) or the copy's
    tail (`inherit_type`, `parent` and `kinds`).
    Each kind gives the element 0x005142d0 and 0x00514140 find (position from the head, source block, path) or null,
    + 0x0c before (`y`), the clamped input, the float32 asin, what the read leaves (`read`), the `product`,
    `over_one` (the jae at 0x00524595/0x00524606 not taken), the message it prints (`warning`, with the format), the
    `argument` (float32 bits) 0x00514140 is handed, whether it finds the element, the `angle` it stores on the stack,
    + 0x0c after (`y_after`), the element offsets it writes (`writes`) and the `missing` message. A value that differs
    by precision is {"by_precision": ...}. A setup no body matches is `not established` (`status`): the
    record-creating branch then calls 0x0040a640, which is not mapped, and if that returns, 0x005142d0 would read the
    dword at address 0x24. Every message path assumes 0x004f9600 returns with EBX, ECX, ESI and EDI kept (`assumes`):
    it saves EBX and EDX; its callees 0x005347d4 and 0x0040a860 are not mapped."""
    entry = SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"] if entry is None else entry
    tail = SETUP_AEROFOIL_TAIL if tail is None else tail
    lists = setup_aerofoil_body_lists(bodies)
    runs = {}
    for precision in precisions:
        world = SetupAerofoilWorld(lists, precision)
        records, loader_slot, out = {}, None, {}
        for record in setups:
            name = record["type"]
            body = setup_aerofoil_lookup(name, bodies)
            current, events = {}, []
            fields = sorted(((tag, field) for tag, field in record["fields"].items()
                             if tag in ("AEROFOIL_ANGLES", "INHERIT_TYPE")), key=lambda item: item[1]["line"])
            for tag, field in fields:
                if tag == "INHERIT_TYPE":
                    parent = field["values"][0]
                    current = dict(records.get(parent, {}))
                    current.update({offset: current.get(offset, 0) for offset in (0x58, 0x5c)})
                    world.body, world.found_body, world.trace = None, body and body["type"], []
                    machine = SetupAerofoilMachine(X87Arithmetic(precision), world, {"eax": AEROFOIL_RECORD},
                                                   {tail["record_slot"]: AEROFOIL_RECORD, tail["out_slot"]: None},
                                                   current)
                    end = run_setup_aerofoil(tail["steps"], machine, tail["out_slot"], tail["targets"])
                    if machine.problems:
                        raise ValueError("the setup copy's AEROFOIL_ANGLES replay failed: "
                                         + "; ".join(machine.problems))
                    events.append({"inherit_type": field["line"], "parent": parent,
                                   "record": {f"0x{offset:x}": _aerofoil_bits(current[offset]) for offset in (
                                       0x58, 0x5c)},
                                   "ends": end, "kinds": _aerofoil_kinds(machine.events, world.trace, entry)})
                    continue
                written = setup_aerofoil_record_writes(field, entry, precisions)
                declaration = {"line": field["line"], "reads": written["reads"], "stores": written["stores"]}
                reads = [setup_float32(read["written"], precision) for read in written["reads"]]
                by_name = dict(zip(entry["names"], reads, strict=True))
                for store in written["stores"]:
                    current[int(store["offset"], 16)] = by_name[store["source"]]
                if body is None:
                    events.append({**declaration, "status": SETUP_AEROFOIL_NO_BODY})
                    continue
                world.body, world.found_body, world.trace = body["type"], body["type"], []
                machine = SetupAerofoilMachine(X87Arithmetic(precision), world,
                                               {"esi": AEROFOIL_READER, "edi": AEROFOIL_RECORD},
                                               {entry["body_slot"]: AEROFOIL_BODY, entry["out_slot"]: loader_slot},
                                               reads=reads)
                end = run_setup_aerofoil(entry["steps"], machine, entry["out_slot"])
                if machine.problems:
                    raise ValueError("the AEROFOIL_ANGLES replay failed: " + "; ".join(machine.problems))
                loader_slot = machine.frame[entry["out_slot"]]
                events.append({**declaration, "ends": end,
                               "kinds": _aerofoil_kinds(machine.events, world.trace, entry)})
            records[name] = current
            if events:
                out[name] = {"body": None if body is None else {"name": body["type"], "line": body["line"]},
                             "list": None if body is None else [
                                 {key: element[key] for key in ("position", "kind", "word", "source", "line")}
                                 for element in lists[body["type"]]],
                             "events": events}
        runs[precision] = out
    merged = {}
    for name in runs[precisions[0]]:
        merged[name] = _aerofoil_merge({precision: runs[precision][name] for precision in precisions})
        merged[name]["assumes"] = [SETUP_AEROFOIL_ASSUMES] if any(
            kind.get("warning") or kind.get("missing")
            for run in runs.values() for event in run[name]["events"] for kind in event.get("kinds", [])) else []
    return merged


def setup_handler_writes(tag, field, handlers=None):
    """{record offset: (value, bits, line, by_precision)} one SETUP_MAPPED_HANDLERS declaration leaves in the record:
    GEARING_ARRAY's count low byte (value only) and each row inside SETUP_GEARING_SLOTS, the last row per slot (rows
    outside the slots are not applied; setup_gearing_writes() lists them), SUSPENSION_NATURAL_LENGTH's four dwords,
    MASS's six and AEROFOIL_ANGLES's two. Value and bits are None where not established; by_precision is the store's
    own (setup_bits()) when its bits differ by x87 precision, else None."""
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    if tag == "GEARING_ARRAY":
        writes = setup_gearing_writes(field, handlers[tag])
        out = {int(writes["count_low_byte"]["offset"], 16): (writes["count_low_byte"]["value"], None, field["line"],
                                                             None)}
        for row in writes["rows"]:
            if row["in_slots"] and "overwritten_by" not in row:
                out[int(row["offset"], 16)] = (row["value"], row["bits"], row["line"], row.get("by_precision"))
        return out
    if tag == "MASS":
        writes = setup_mass_writes(field, handlers[tag])
    elif tag == "AEROFOIL_ANGLES":
        writes = setup_aerofoil_record_writes(field, handlers[tag])
    else:
        writes = setup_suspension_writes(field, handlers[tag])
    return {int(store["offset"], 16): (store["value"], store["bits"], field["line"], store.get("by_precision"))
            for store in writes["stores"]}


def setup_handler_origin(name, value, bits, line, by_precision):
    """Where one handler byte or dword comes from, as setup_handler_state() and setup_handler_fields_by_recursion()
    record it: the declaring record and line, its value and bits, and its `by_precision` when it has one."""
    return {"source": name, "source_line": line, "value": value, "bits": bits,
            **({"by_precision": by_precision} if by_precision else {}), "path": [name]}


def setup_handler_offsets(handlers=None):
    """[(tag, record offset, Fr3SetupRecord field)] for every record byte or dword a SETUP_MAPPED_HANDLERS handler
    writes: GEARING_ARRAY's + 0x14 and its ten SETUP_GEARING_SLOTS, SUSPENSION_NATURAL_LENGTH's four dwords and
    MASS's six."""
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    offsets = []
    for tag, entry in handlers.items():
        for write in entry["record_writes"].values():
            if write.get("index"):
                first = int(SETUP_GEARING_SLOTS["offset"], 16)
                offsets += [(tag, first + 4 * n, name) for n, name in enumerate(SETUP_GEARING_SLOTS["fields"])]
            else:
                offsets.append((tag, int(write["offset"], 16), write["field"]))
    return offsets


def setup_handler_field(offset, field, origin, chain):
    """One effective handler byte or dword: where it comes from (as scalar_field() does), its value and bits, and its
    `by_precision` when its bits differ by x87 precision."""
    entry = {"offset": f"0x{offset:x}", "field": field}
    if origin is None:
        return {**entry, "status": ZERO_FILLED, "path": chain}
    return {**entry, "status": "declared" if origin["source"] == chain[0] else "inherited", "value": origin["value"],
            "bits": origin["bits"], **({"by_precision": origin["by_precision"]} if "by_precision" in origin else {}),
            "source": origin["source"], "source_line": origin["source_line"], "path": origin["path"]}


def setup_handler_state(records, handlers=None):
    """Replay the SETUP_MAPPED_HANDLERS writes over the records in file order; return (state, effective).

    Each record starts zero-filled. Each handler declaration writes what setup_handler_writes() gives, and INHERIT_TYPE
    replaces every handler byte with the parent's (the copy writes all of them: setup_copy_problems()), so a handler
    declaration before it is overwritten, while one after it writes only its own slots and leaves the parent's other
    slots. state maps each record to {offset: origin or nothing}; effective maps each inheriting record to
    ({tag: [setup_handler_field() for each of its offsets]}, [its overwritten handler declarations])."""
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    offsets = setup_handler_offsets(handlers)
    by_name = {record["type"]: record for record in records}
    order = {record["type"]: i for i, record in enumerate(records)}
    state, effective = {}, {}
    for record in records:
        name, current, overwritten = record["type"], {}, []
        for tag, field in sorted(record["fields"].items(), key=lambda item: item[1]["line"]):
            if tag == "INHERIT_TYPE":
                parent = field["values"][0]
                if parent not in state:
                    raise TextDatabaseError(field["line"], f"{name!r} inherits {parent!r}, which is not an earlier record")
                overwritten += [{"tag": key, "line": item["line"], "values": item["values"]}
                                for key, item in record["fields"].items()
                                if key in handlers and item["line"] < field["line"]]
                current = {offset: {**origin, "path": [name, *origin["path"]]}
                           for offset, origin in state[parent].items()}
            elif tag in handlers:
                for offset, write in setup_handler_writes(tag, field, handlers).items():
                    current[offset] = setup_handler_origin(name, *write)
        state[name] = current
        if "INHERIT_TYPE" in record["fields"]:
            chain = inherit_chain(record, by_name, order)
            fields = {tag: [] for tag in handlers}
            for tag, offset, field_name in offsets:
                fields[tag].append(setup_handler_field(offset, field_name, current.get(offset), chain))
            effective[name] = (fields, overwritten)
    return state, effective


def setup_handler_fields_by_recursion(records, handlers=None):
    """Derive each inheriting setup's handler_fields a second way, parent first, independent of the replay: a byte is
    the record's own when a handler declaration after its INHERIT_TYPE (or in a record without one) writes it, and
    otherwise the parent's, or nothing."""
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    by_name = {record["type"]: record for record in records}
    order = {record["type"]: i for i, record in enumerate(records)}

    def origin(name, offset):
        record = by_name[name]
        inherit = record["fields"].get("INHERIT_TYPE")
        for tag in handlers:
            field = record["fields"].get(tag)
            if field is not None and (inherit is None or field["line"] > inherit["line"]):
                writes = setup_handler_writes(tag, field, handlers)
                if offset in writes:
                    return setup_handler_origin(name, *writes[offset])
        if inherit is None:
            return None
        found = origin(inherit["values"][0], offset)
        return found and {**found, "path": [name, *found["path"]]}

    fields = {}
    for record in records:
        if "INHERIT_TYPE" not in record["fields"]:
            continue
        chain = inherit_chain(record, by_name, order)
        fields[record["type"]] = {tag: [] for tag in handlers}
        for tag, offset, field_name in setup_handler_offsets(handlers):
            fields[record["type"]][tag].append(setup_handler_field(offset, field_name, origin(record["type"], offset),
                                                                   chain))
    return fields


def check_effective_setup_handlers(records, effective, handlers=None):
    """Compare effective_setup_fields()' handler_fields with setup_handler_fields_by_recursion(); refuse any
    difference."""
    expected = setup_handler_fields_by_recursion(records, handlers)
    require(set(effective) == set(expected), "Setup handler field record set mismatch")
    for name, fields in expected.items():
        require(effective[name]["handler_fields"] == fields,
                "Setup handler fields disagree with the parent-first derivation: " + name)


def setup_handler_values(records, handlers=None):
    """setups.json's `handler_values`: for each setup that declares a SETUP_MAPPED_HANDLERS tag, what that
    declaration's handler writes: GEARING_ARRAY's setup_gearing_writes() with `written_slots`, the slots its rows
    write, and `zero_slots`, the slots the record ends up with zero-filled (no declaration on its INHERIT_TYPE path
    writes them); SUSPENSION_NATURAL_LENGTH's setup_suspension_writes(); MASS's setup_mass_writes();
    AEROFOIL_ANGLES's setup_aerofoil_record_writes()."""
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    state, _ = setup_handler_state(records, handlers)
    first = int(SETUP_GEARING_SLOTS["offset"], 16)
    slots = [first + 4 * n for n in range(SETUP_GEARING_SLOTS["count"])]
    values = {}
    for record in records:
        own = {}
        for tag, field in record["fields"].items():
            if tag == "GEARING_ARRAY" and tag in handlers:
                writes = setup_gearing_writes(field, handlers[tag])
                written = {int(row["offset"], 16) for row in writes["rows"] if row["in_slots"]}
                own[tag] = {**writes, "written_slots": [f"0x{offset:x}" for offset in slots if offset in written],
                            "zero_slots": [f"0x{offset:x}" for offset in slots
                                           if state[record["type"]].get(offset) is None]}
            elif tag == "SUSPENSION_NATURAL_LENGTH" and tag in handlers:
                own[tag] = setup_suspension_writes(field, handlers[tag])
            elif tag == "MASS" and tag in handlers:
                own[tag] = setup_mass_writes(field, handlers[tag])
            elif tag == "AEROFOIL_ANGLES" and tag in handlers:
                own[tag] = setup_aerofoil_record_writes(field, handlers[tag])
        if own:
            values[record["type"]] = own
    return values


# Any instruction whose first operand is memory through EDI, with an optional index, and that writes it.
SETUP_WRITE = re.compile(r"(?:rep\w* )?(?:mov|movs[bwd]|stos[bwd]|fstp?|fistp?|fbstp|inc|dec|add|sub|and|or|xor|neg|"
                         r"not|shl|shr) (byte|word|dword|qword) ptr (?:es:)?\[edi(?: \+ (e[a-d]x|e[sd]i)\*([1248]))?"
                         r"(?: ([+-]) (0x[0-9a-f]+|[0-9]))?\](?:, .*)?")


def setup_writes(lines, reached):
    """Return {va: (width, index, offset)} for each write through EDI among the reached VAs; index is `ecx*4` for an
    indexed operand, else None."""
    writes = {}
    for va, text in lines:
        match = SETUP_WRITE.fullmatch(text) if va in reached else None
        if match:
            width, index, scale, sign, offset = match.groups()
            writes[va] = (width, f"{index}*{scale}" if index else None,
                          int(offset, 0) * (-1 if sign == "-" else 1) if offset else 0)
    return writes


def load_setup_loader_lines(path=REPO_ROOT / "analysis/selected/load_setup_database.asm"):
    return asm_lines(Path(path).read_text())


def load_setup_copy_lines(path=REPO_ROOT / "analysis/selected/copy_setup_record.asm"):
    return asm_lines(Path(path).read_text())


def next_va(lines, va):
    """The VA of the instruction after va in a committed disassembly, or None."""
    order = [at for at, _ in lines]
    return order[order.index(va) + 1] if va in order and order.index(va) + 1 < len(order) else None


def setup_selection_problems(tag, entry, compares, start, lines):
    """List how one setup tag's walk through the compare tree (follow_dispatch()), which ends at its handler's first
    instruction `start`, disagrees with how the map says it is selected: by its own compare, last on the path, or
    `between` two compares, the jg after the lower one jumping to `start`."""
    problems = []
    if "between" in entry:
        above, below = entry["between"]["above"], entry["between"]["below"]
        if not compares or compares[-1] != (int(above["compare"], 16), entry["id"] - 1):
            problems.append(f"{tag}: the last compare on its path is {compares[-1:]}, not cmp eax, "
                            f"0x{entry['id'] - 1:x} at {above['compare']}")
        if (int(below["compare"], 16), entry["id"] + 1) not in compares:
            problems.append(f"{tag}: its path meets no cmp eax, 0x{entry['id'] + 1:x} at {below['compare']}")
        if jump_target_text(dict(lines).get(int(above["jump"], 16), "")) != start:
            problems.append(f"{tag}: the jg at {above['jump']} does not jump to its handler")
    elif not compares or compares[-1] != (int(entry["compare"], 16), entry["id"]):
        problems.append(f"{tag}: the last compare on its path is {compares[-1:]}, not cmp eax, 0x{entry['id']:x} "
                        f"at {entry['compare']}")
    return problems


def jump_target_text(text):
    """The target of a jump written as capstone writes it (`jg 0x524697`), else None."""
    mnemonic, _, operand = text.partition(" ")
    return int(operand, 16) if mnemonic.startswith("j") and operand.startswith("0x") else None


# The reader each `call <name>` step of a SETUP_MAPPED_HANDLERS handler calls.
SETUP_STEP_READERS = {"integer": INTEGER_READER, "float": FLOAT_READER, "enum": ENUM_READER}
# Every routine a `call <name>` step calls: the readers, AEROFOIL_ANGLES's two body helpers (SETUP_AEROFOIL_HELPERS),
# the message printer 0x004f9600 and, in the setup copy's tail, the body lookup.
SETUP_STEP_CALLS = {**SETUP_STEP_READERS, "get": 0x005142D0, "set": 0x00514140, "warn": 0x004F9600,
                    "lookup": 0x005202B0}


def setup_step_text(entry, text, next_tag):
    """The instruction text the committed disassembly shows for one SETUP_MAPPED_HANDLERS or SETUP_AEROFOIL_TAIL
    step: `call <name>` calls SETUP_STEP_CALLS's routine, `je next_tag`, `jne next_tag` and `jmp next_tag` jump to the
    tag loop, `jmp exit` to the block's exit, a jump to one of the entry's `targets` there, and the step `exit` is
    the copy's `lea esp, [ebp - 0x10]`; any other step is written as capstone writes it."""
    words = text.split()
    if text == "exit":
        return "lea esp, [ebp - 0x10]"
    if words[0] == "call" and words[1] in SETUP_STEP_CALLS:
        return f"call 0x{SETUP_STEP_CALLS[words[1]]:x}"
    if words[-1] == "next_tag":
        return f"{words[0]} 0x{next_tag:x}"
    if words[-1] == "exit":
        return f"{words[0]} 0x{int(entry['block']['exit'], 16):x}"
    if words[-1] in entry.get("targets", {}):
        return f"{words[0]} 0x{int(entry['targets'][words[-1]], 16):x}"
    return text


def setup_handler_problems(lines, tag, entry, dispatch=None):
    """List how a SETUP_MAPPED_HANDLERS handler in the committed loader disassembly disagrees with its map.

    The first step must be at `handler`, each step's VA must hold its text (setup_step_text()) and each next step must
    be the instruction after the one before, so nothing else runs between them. GEARING_ARRAY's count store, slot and
    indexed store, and its block's sites, must be steps. SUSPENSION_NATURAL_LENGTH's steps, run with run_setup_x87()
    on names, must store exactly its `values`, at exactly its record writes' offsets. MASS's steps, run with
    run_setup_moves() on its `names`, must store each record write's `source` at its offset and pass through exactly
    its `spills`, and its enum table's count and address must be steps. AEROFOIL_ANGLES's steps, run with
    run_setup_aerofoil(), must make its calls and stores (setup_aerofoil_handler_problems())."""
    dispatch = SETUP_DISPATCH if dispatch is None else dispatch
    next_tag = int(dispatch["next_tag"], 16)
    problems = []
    if entry["steps"][0][0] != entry["handler"]:
        problems.append(f"{tag}: its first step {entry['steps'][0][0]} is not its handler {entry['handler']}")
    problems += setup_step_chain_problems(lines, tag, entry, next_tag)
    steps = {va for va, _, _ in entry["steps"]}
    if "block" in entry:
        block = entry["block"]
        sites = [block["line"], block["count_in_edx"], block["test"], block["exit"], *block["row"], block["decrement"],
                 block["loop"], entry["count"]["store"], entry["slot"]["site"], entry["slot"]["store"]]
        missing = sorted(set(sites) - steps)
        if missing:
            problems.append(f"{tag}: {missing} are not steps of its handler")
    if "values" in entry:
        stores, failures = run_setup_x87(entry["steps"], X87SetupNames(), entry["arithmetic"]["names"])
        problems += [f"{tag}: {failure}" for failure in failures]
        computed = {f"0x{offset:x}": value for offset, value in stores.items()}
        if not failures and computed != entry["values"]:
            problems.append(f"{tag}: its steps store {computed}, the map says {entry['values']}")
        if set(entry["values"]) != {write["offset"] for write in entry["record_writes"].values()}:
            problems.append(f"{tag}: its values are not at its record writes' offsets")
    if "spills" in entry:
        table = entry["enum_table"]
        missing = sorted({table["count"], table["site"]} - steps)
        if missing:
            problems.append(f"{tag}: {missing} are not steps of its handler")
        stores, spills, failures = run_setup_moves(entry["steps"], entry["names"], table)
        problems += [f"{tag}: {failure}" for failure in failures]
        computed = {f"0x{offset:x}": value for offset, value in sorted(stores.items())}
        mapped = {write["offset"]: write["source"]
                  for write in sorted(entry["record_writes"].values(), key=lambda item: int(item["offset"], 16))}
        if not failures and computed != mapped:
            problems.append(f"{tag}: its steps store {computed}, the map says {mapped}")
        if not failures and spills != entry["spills"]:
            problems.append(f"{tag}: its steps spill {spills}, the map says {entry['spills']}")
    if "kinds" in entry:
        problems += setup_aerofoil_handler_problems(lines, tag, entry)
    return problems


def setup_aerofoil_evidence_problems(evidence, entry=None, tail=None, helpers=None, copy=None, kinds=None):
    """List how AEROFOIL_ANGLES's map lacks byte-checked sites in field-evidence.json beyond the handler's steps
    (setup_evidence_problems() checks those): each kind's `entry` must be BODY_AEROFOIL_KINDS's table + 4 * its kind
    and that kind's word must be FRONT_SPOILER (1) or REAR_SPOILER (8), each kind's `warning` and SETUP_AEROFOIL_MISSING
    must be the byte-checked message SETUP_AEROFOIL_STRINGS gives, every SETUP_AEROFOIL_CONSTANTS float32, the clamp
    qword and the byte 0x00535fb3 tests (0) must be byte-checked data, every step of the copy's tail
    (SETUP_AEROFOIL_TAIL) must be a byte-checked site inside the copy with exactly its bytes and its `no_body` branch's
    message and call must be byte-checked, and every step of every SETUP_AEROFOIL_HELPERS program must be a byte-checked
    site inside that helper's span with exactly its bytes."""
    entry = SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"] if entry is None else entry
    tail = SETUP_AEROFOIL_TAIL if tail is None else tail
    helpers = SETUP_AEROFOIL_HELPERS if helpers is None else helpers
    copy = SETUP_COPY if copy is None else copy
    kinds = BODY_AEROFOIL_KINDS if kinds is None else kinds
    problems = []
    spans = {"setup copy": copy["span"], **{f"aerofoil {key}": helper["span"] for key, helper in helpers.items()}}
    checks = SiteChecks(evidence, {}, problems, spans)
    table = int(kinds["table"], 16)
    for kind in entry["kinds"]:
        if int(kind["entry"], 16) != table + 4 * kind["kind"]:
            problems.append(f"AEROFOIL_ANGLES kind {kind['kind']}: its entry {kind['entry']} is not "
                            f"{kinds['table']} + 4 * {kind['kind']}")
        if kinds["words"][kind["kind"]][0] != {1: "FRONT_SPOILER", 8: "REAR_SPOILER"}.get(kind["kind"]):
            problems.append(f"AEROFOIL_ANGLES kind {kind['kind']}: BODY_AEROFOIL_KINDS gives "
                            f"{kinds['words'][kind['kind']][0]}")
    for va in [kind["warning"] for kind in entry["kinds"]] + [SETUP_AEROFOIL_MISSING, tail["no_body"]["va"]]:
        if va not in SETUP_AEROFOIL_STRINGS:
            problems.append(f"AEROFOIL_ANGLES: no SETUP_AEROFOIL_STRINGS message at {va}")
    for va, text in SETUP_AEROFOIL_STRINGS.items():
        if checks.by_va.get(int(va, 16)) != (text.encode("ascii") + b"\0").hex():
            problems.append(f"AEROFOIL_ANGLES: no byte-checked data {text!r} at {va}")
    for va, raw in [*SETUP_AEROFOIL_CONSTANTS.items(), (SETUP_AEROFOIL_CLAMP["va"], SETUP_AEROFOIL_CLAMP["bytes"]),
                    (SETUP_AEROFOIL_FLAG["va"], SETUP_AEROFOIL_FLAG["bytes"])]:
        if checks.by_va.get(int(va, 16)) != raw:
            problems.append(f"AEROFOIL_ANGLES: no byte-checked data {raw} at {va}")
    for name, constants in (("handler", entry["constants"]), ("copy tail", tail["constants"])):
        for key, va in constants.items():
            if va not in SETUP_AEROFOIL_CONSTANTS:
                problems.append(f"AEROFOIL_ANGLES {name}: its {key} constant {va} is not in SETUP_AEROFOIL_CONSTANTS")
    for va, raw, text in tail["steps"]:
        label = f"Setup copy AEROFOIL_ANGLES tail step {va}"
        found = checks.site(label, va, "setup copy")
        if found is not None and found != raw:
            problems.append(f"{label}: site {va} ({found}) is not {raw} ({text})")
    no_body = tail["no_body"]
    checks.exact("Setup copy no-body message", no_body["message"], "68" + le32(int(no_body["va"], 16)), "setup copy")
    checks.call("Setup copy no-body report", no_body["call"], no_body["target"], "setup copy")
    for key, helper in helpers.items():
        for va, raw, text in helper["steps"]:
            label = f"AEROFOIL {key} step {va}"
            found = checks.site(label, va, f"aerofoil {key}")
            if found is not None and found != raw:
                problems.append(f"{label}: site {va} ({found}) is not {raw} ({text})")
    return problems


# The byte 0x00535fb3 tests before its fpatan (test byte ptr [0x598018], 1): 0 in fr3.exe's image.
SETUP_AEROFOIL_FLAG = {"va": "0x00598018", "bytes": "00"}


def load_setup_aerofoil_exports(selected=None, helpers=None):
    """The committed disassembly of each exported SETUP_AEROFOIL_HELPERS program, by key."""
    selected = REPO_ROOT / "analysis/selected" if selected is None else Path(selected)
    helpers = SETUP_AEROFOIL_HELPERS if helpers is None else helpers
    return {key: asm_lines((selected / f"{helper['label']}.asm").read_text())
            for key, helper in helpers.items() if helper.get("export")}


def setup_aerofoil_helper_problems(exports=None, helpers=None):
    """List how SETUP_AEROFOIL_HELPERS disagrees with the committed exports and with itself.

    Each program's steps must start at its span's start, lie inside its span, decode (capstone's text is in the
    committed export, or a test decodes them) and run forward in VA order. An exported helper's steps must be every
    instruction of its committed export, in order. `get` and `set` must walk as `walk` says: load the list head from
    [eax + list], compare EDX with the element's dword at + kind, and follow [element + next]. `set` must hand
    `direction` element + 8 (lea eax, [ecx + 8]) before calling it, `direction` must write [edx], [edx + 4], [edx + 8]
    and [edx + 0xc] (element + 0x08..+ 0x14), and `set`'s own writes through ECX must be exactly the rest of `writes`;
    neither helper may write through ECX, the element, any other way. Every call in a program must call another
    program, or 0x0053b354 or 0x0053e7d3 (the branches setup_aerofoil_read() does not take)."""
    helpers = SETUP_AEROFOIL_HELPERS if helpers is None else helpers
    exports = load_setup_aerofoil_exports(helpers=helpers) if exports is None else exports
    problems = []
    starts = {helper["span"][0] for helper in helpers.values()} | {0x0053B354, 0x0053E7D3}
    for key, helper in helpers.items():
        steps = [(int(va, 16), raw, text) for va, raw, text in helper["steps"]]
        start, end = helper["span"]
        if steps[0][0] != start:
            problems.append(f"AEROFOIL {key}: its first step is 0x{steps[0][0]:08x}, not its span's start 0x{start:08x}")
        if any(not start <= va < end or va + len(raw) // 2 > end for va, raw, _ in steps):
            problems.append(f"AEROFOIL {key}: a step lies outside 0x{start:08x}..0x{end:08x}")
        if [va for va, _, _ in steps] != sorted({va for va, _, _ in steps}):
            problems.append(f"AEROFOIL {key}: its steps are not in VA order")
        for va, _, text in steps:
            match = re.fullmatch(r"call (0x[0-9a-f]+)", text)
            if match and int(match.group(1), 16) not in starts:
                problems.append(f"AEROFOIL {key}: 0x{va:08x} calls {match.group(1)}, which no program maps")
        if helper.get("export"):
            lines = exports.get(key)
            if lines is None:
                problems.append(f"AEROFOIL {key}: no committed export {helper['label']}.asm")
            elif [(va, text) for va, _, text in steps] != [(va, text) for va, text in lines if va < end]:
                problems.append(f"AEROFOIL {key}: its steps are not the instructions of {helper['label']}.asm")
        if "walk" in helper:
            walk, texts = helper["walk"], [text for _, _, text in steps]
            head = [re.fullmatch(rf"mov (e[a-d]x), dword ptr \[eax \+ 0x{walk['list']:x}\]", text) for text in texts]
            element = next((match.group(1) for match in head if match), None)
            wanted = [f"cmp edx, dword ptr [{element}]" if walk["kind"] == 0
                      else f"cmp edx, dword ptr [{element} + 0x{walk['kind']:x}]",
                      f"mov {element}, dword ptr [{element} + 0x{walk['next']:x}]"]
            if element is None or any(text not in texts for text in wanted):
                problems.append(f"AEROFOIL {key}: its steps do not walk the list from + 0x{walk['list']:x} by "
                                f"+ 0x{walk['next']:x}, comparing EDX with + 0x{walk['kind']:x}")
        if "writes" in helper:
            own = sorted(int(match.group(1), 16) for _, _, text in steps
                         for match in [re.fullmatch(r"fstp? dword ptr \[ecx \+ (0x[0-9a-f]+)\]", text)] if match)
            other = [text for _, _, text in steps if re.match(r"(?:mov|fstp?|fistp?|inc|dec|add|sub) \w+ ptr \[ecx",
                                                              text) and not re.fullmatch(
                r"fstp? dword ptr \[ecx \+ (0x[0-9a-f]+)\]", text)]
            direction = [(int(va, 16), text) for va, _, text in helpers["direction"]["steps"]]
            through_edx = sorted(int(match.group(1) or "0", 16) for _, text in direction
                                 for match in [re.fullmatch(r"(?:fstp|mov) dword ptr \[edx(?: \+ (0x[0-9a-f]+|\d))?\]"
                                                            r"(?:, .*)?", text)] if match)
            texts = [text for _, _, text in steps]
            calls = [i for i, text in enumerate(texts) if text == f"call 0x{helpers['direction']['span'][0]:x}"]
            handed = calls and "lea eax, [ecx + 8]" in texts[:calls[0]] and not any(
                text.startswith("lea eax") or text.startswith("mov eax") for text in
                texts[texts.index("lea eax, [ecx + 8]") + 1:calls[0]])
            listed = sorted(int(offset, 16) for offset in helper["writes"])
            derived = sorted({8 + offset for offset in through_edx} | set(own))
            if not handed or through_edx != [0, 4, 8, 0xc] or other or derived != listed:
                problems.append(f"AEROFOIL {key}: it writes element + {[hex(offset) for offset in derived]} "
                                f"(direction through EDX + {[hex(offset) for offset in through_edx]}, other writes "
                                f"{other}), the map says {helper['writes']}")
    return problems


# The bytes after a SETUP_AEROFOIL_TAIL `exit` step that copy_setup_record's `exits` check: lea esp, [ebp - 0x10],
# then pop edi, esi, ecx, ebx, ebp and ret.
SETUP_COPY_EXIT_BYTES = 9


def setup_step_chain_problems(lines, tag, entry, next_tag):
    """List how a step chain disagrees with the committed disassembly: each step's VA must hold its text
    (setup_step_text()) and each next step must be the instruction after the one before (after an `exit` step, the
    first instruction past its pops and ret), so nothing else runs between them."""
    text = dict(lines)
    problems, previous = [], None
    for va, _, step in entry["steps"]:
        wanted = setup_step_text(entry, step, next_tag)
        if text.get(int(va, 16)) != wanted:
            problems.append(f"{tag}: {va} is {text.get(int(va, 16))!r}, not {wanted!r}")
        if previous is not None:
            after = previous[0] + SETUP_COPY_EXIT_BYTES if previous[1] == "exit" else next_va(lines, previous[0])
            if after != int(va, 16):
                problems.append(f"{tag}: step {va} is not the instruction after 0x{previous[0]:08x}")
        previous = (int(va, 16), step)
    return problems


class _AerofoilScenario:
    """A world for setup_aerofoil_run_problems(): get(kind) finds an element and leaves `slots[kind]`; set() finds
    one when `found`; lookup() finds the body; each call is recorded in `calls`."""

    def __init__(self, slots, found):
        self.slots, self.found, self.calls = slots, found, []

    def get(self, kind, slot):
        self.calls.append(("get", kind))
        return True, ("float", self.slots[kind])

    def set(self, kind, bits):
        self.calls.append(("set", kind, bits))
        return self.found

    def lookup(self):
        self.calls.append(("lookup",))
        return True

    def warn(self, format_, argument):
        self.calls.append(("warn", format_, argument))


SETUP_AEROFOIL_MISSING = "0x00582104"


def _aerofoil_expected_calls(kinds, arguments, found):
    """The calls an AEROFOIL_ANGLES run makes, kind by kind, when every compare is more than 1 apart unless `found`:
    get, then (not `found`) the kind's more-than-1 message with the body's name, set with the argument, and (not
    `found`) the missing message with the kind's word table entry."""
    calls = []
    for kind, argument in zip(kinds, arguments, strict=True):
        calls.append(("get", kind["kind"]))
        if not found:
            calls.append(("warn", ("immediate", int(kind["warning"], 16)), AEROFOIL_BODY_NAME))
        calls.append(("set", kind["kind"], argument))
        if not found:
            calls.append(("warn", ("immediate", int(SETUP_AEROFOIL_MISSING, 16)), ("dword", int(kind["entry"], 16))))
    return calls


def setup_aerofoil_run_problems(label, steps, kinds, constants, *, start, out_slot, targets=None,
                                ends=("next_tag",), lookup=False):
    """Run one AEROFOIL_ANGLES step chain (the handler or the copy's tail) with run_setup_aerofoil() at the 64-bit
    precision on two scenarios, with the values -11.0 and -8.4: get leaves each value scaled back to radians (each
    compare within 1, no message, set finds its element), or leaves 1.0 for both (both more-than-1 messages) and set
    finds nothing (both missing messages). Each must make _aerofoil_expected_calls() (after the body
    lookup when `lookup`), pass set f32(value * the radians constant), keep + 0x58 and + 0x5c, and end at one of
    `ends`. `start(first, second)` gives the run's registers, frame, record and reads."""
    problems = []
    domain = X87Arithmetic(64)
    values = (0xc1300000, 0xc1066666)  # -11.0 and -8.4 as float32
    radians, degrees = (_aerofoil_constant(constants[name]) for name in ("radians", "degrees"))
    arguments = [domain.store(domain.multiply(domain.load(value), domain.load(radians))) for value in values]
    for found in (True, False):
        slots = {kind["kind"]: (domain.store(domain.divide(domain.load(value), domain.load(degrees))) if found
                                else 0x3f800000) for kind, value in zip(kinds, values, strict=True)}
        world = _AerofoilScenario(slots, found)
        registers, frame, record, reads = start(*values)
        machine = SetupAerofoilMachine(X87Arithmetic(64), world, registers, frame, record, reads)
        end = run_setup_aerofoil(steps, machine, out_slot, targets)
        problems += [f"{label}: {problem}" for problem in machine.problems]
        if machine.problems:
            continue
        if end not in ends:
            problems.append(f"{label}: the run ends at {end}, not {' or '.join(ends)}")
        expected = [("lookup",)] * lookup + _aerofoil_expected_calls(kinds, arguments, found)
        if world.calls != expected:
            problems.append(f"{label}: its run makes {world.calls}, the map says {expected}")
        if (machine.record.get(0x58), machine.record.get(0x5c)) != values:
            problems.append(f"{label}: its run leaves + 0x58/+ 0x5c {machine.record.get(0x58)}/"
                            f"{machine.record.get(0x5c)}, not the two values")
    return problems


def setup_aerofoil_tail_problems(lines, tail=None, entry=None):
    """List how the setup copy's tail (copy_setup_record.asm) disagrees with SETUP_AEROFOIL_TAIL: its steps must be
    the committed instructions (setup_step_chain_problems()), and run_setup_aerofoil() on them must make the calls the
    handler makes for the same `kinds` after the body lookup (setup_aerofoil_run_problems()), with the record's values
    already at + 0x58 and + 0x5c, and end at `exit`; the copy may use its out slot only at the steps."""
    tail = SETUP_AEROFOIL_TAIL if tail is None else tail
    entry = SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"] if entry is None else entry
    label = "setup copy tail"
    problems = setup_step_chain_problems(lines, label, {"targets": tail["targets"], **tail}, None)
    problems += setup_aerofoil_run_problems(
        label, tail["steps"], entry["kinds"], tail["constants"], out_slot=tail["out_slot"], targets=tail["targets"],
        ends=("exit",), lookup=True,
        start=lambda first, second: ({}, {tail["record_slot"]: AEROFOIL_RECORD, tail["out_slot"]: None},
                                     {0x58: first, 0x5c: second}, []))
    slot = f"[ebp - 0x{-tail['out_slot']:x}]"
    users = sorted(va for va, line in lines if slot in line)
    steps = sorted(int(va, 16) for va, _, text in tail["steps"] if slot in text)
    if users != steps:
        problems.append(f"{label}: the copy uses its out slot {slot} at {[hex(va) for va in users]}, not only at its "
                        f"steps {[hex(va) for va in steps]}")
    return problems


def setup_aerofoil_handler_problems(lines, tag, entry):
    """List how AEROFOIL_ANGLES's handler disagrees with its map: run_setup_aerofoil() on its steps must store the
    first value at + 0x58 and the second at + 0x5c and make the calls _aerofoil_expected_calls() gives for its
    `kinds` (setup_aerofoil_run_problems()); and in the loader only the handler may use its out slot
    ([ebp - 0x28]): its two lea and the fld and fst after each 0x005142d0 call."""
    problems = setup_aerofoil_run_problems(
        tag, entry["steps"], entry["kinds"], entry["constants"], out_slot=entry["out_slot"],
        start=lambda first, second: ({"esi": AEROFOIL_READER, "edi": AEROFOIL_RECORD},
                                     {entry["body_slot"]: AEROFOIL_BODY, entry["out_slot"]: None}, {}, [first, second]))
    slot = f"[ebp - 0x{-entry['out_slot']:x}]"
    users = sorted(va for va, line in lines if slot in line)
    steps = sorted(int(va, 16) for va, _, text in entry["steps"] if slot in text)
    if users != steps:
        problems.append(f"{tag}: the loader uses its out slot {slot} at {[hex(va) for va in users]}, not only at its "
                        f"steps {[hex(va) for va in steps]}")
    return problems


def setup_reader_type_problems(lines, tag, reader_type):
    """List how the setup loader's committed disassembly disagrees with MASS's `reader_type`: the loader must clear
    EBX (`xor ebx, ebx`) at `type`, call the reader opening at `call`, and write no part of EBX in between, so that
    it opens its reader with type 0, the path ENUM_READER_PATH maps."""
    text = dict(lines)
    start, call = int(reader_type["type"], 16), int(reader_type["call"], 16)
    problems = []
    if text.get(start) != "xor ebx, ebx":
        problems.append(f"{tag}: the reader type at {reader_type['type']} is {text.get(start)!r}, not 'xor ebx, ebx'")
    if text.get(call) != f"call 0x{int(reader_type['target'], 16):x}":
        problems.append(f"{tag}: {reader_type['call']} is {text.get(call)!r}, not a call of the reader opening at "
                        + reader_type["target"])
    between = [va for va, line in lines if start < va < call and (match := REGISTER_WRITE.match(line))
               and register_family(match[1]) == "ebx"]
    if not start < call or between:
        problems.append(f"{tag}: EBX is written at {[hex(va) for va in between]} between the reader type and the "
                        "reader opening")
    return problems


def setup_dispatch_problems(lines, tag_ids, stores=None, dispatch_only=None, record=None, dispatch=None, copy=None,
                            handlers=None):
    """List every way the setup loader's committed disassembly disagrees with the setup maps.

    Follows the compare tree from SETUP_DISPATCH's head for every registry ID in tag_ids and for the closing ID. A
    SETUP_FIELD_STORES tag must reach a handler selected as mapped (setup_selection_problems()), whose FLOAT_READER
    calls are exactly its mapped reads and whose writes through EDI are exactly its mapped stores. A
    SETUP_DISPATCH_ONLY or SETUP_MAPPED_HANDLERS tag must reach its handler, call each reader as often as mapped and
    write through EDI exactly at its record_writes; a SETUP_MAPPED_HANDLERS handler must also agree with
    setup_handler_problems(). INHERIT_TYPE's handler must call the copy and write nothing; the record-creating
    branch (CAR_TYPE) must write nothing through EDI; the closing branch must return without writing; every other
    registry ID must reach the default branch. Every write through EDI in the loader must be a mapped site or lie in a
    SETUP_DISPATCH_ONLY or SETUP_MAPPED_HANDLERS handler, and the loader must set EDI only at SETUP_RECORD's
    edi_writes.
    """
    stores = SETUP_FIELD_STORES if stores is None else stores
    dispatch_only = SETUP_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    record = SETUP_RECORD if record is None else record
    dispatch = SETUP_DISPATCH if dispatch is None else dispatch
    copy = SETUP_COPY if copy is None else copy
    head, next_tag, default = (int(dispatch[key], 16) for key in ("head", "next_tag", "default"))
    text = dict(lines)
    problems = []
    calls = {"float": f"call 0x{FLOAT_READER:x}", "integer": f"call 0x{INTEGER_READER:x}",
             "string": f"call 0x{STRING_READER:x}", "enum": f"call 0x{ENUM_READER:x}"}
    handled = {**stores, **dispatch_only, **handlers, copy["tag"]: copy, SETUP_RECORD_TAG: record["type"]}
    allowed = set()
    for tag, tag_id in sorted(tag_ids.items(), key=lambda item: item[1]):
        compares, reached = follow_dispatch(lines, tag_id, head, next_tag, default)
        entry = handled.get(tag)
        if reached is None:
            if entry is not None:
                problems.append(f"{tag} (0x{tag_id:x}) reaches the setup loader's default branch, not a handler")
            continue
        if entry is None:
            problems.append(f"registry tag {tag} (0x{tag_id:x}) reaches a setup loader handler but is not mapped")
            continue
        start = dispatch_entry(lines, tag_id, head)[1]
        problems += setup_selection_problems(tag, entry, compares, start, lines)
        if "after_range" in entry and next_va(lines, int(entry["after_range"], 16)) != start:
            problems.append(f"{tag}: its handler at 0x{start:08x} does not follow the selecting jg at "
                            + entry["after_range"])
        writes = setup_writes(lines, reached)
        counts = {kind: sum(1 for va in reached if text[va] == call) for kind, call in calls.items()}
        counts = {kind: count for kind, count in counts.items() if count}
        if tag in (copy["tag"], SETUP_RECORD_TAG):
            if writes:
                problems.append(f"{tag}'s handler writes the record at {sorted(hex(va) for va in writes)}")
            if tag == copy["tag"] and (int(copy["call"], 16) not in reached
                                       or text[int(copy["call"], 16)] != f"call 0x{copy['span'][0]:x}"):
                problems.append(f"INHERIT_TYPE's handler does not call the copy at 0x{copy['span'][0]:08x} from "
                                + copy["call"])
            continue
        if tag in handlers:
            problems += setup_handler_problems(lines, tag, entry, dispatch)
            if "reader_type" in entry:
                problems += setup_reader_type_problems(lines, tag, entry["reader_type"])
        if tag in dispatch_only or tag in handlers:
            allowed |= reached
            if start != int(entry["handler"], 16):
                problems.append(f"{tag}: its handler starts at 0x{start:08x}, the map says {entry['handler']}")
            if counts != entry["reads"]:
                problems.append(f"{tag}: its handler calls the readers {counts}, the map says {entry['reads']}")
            expected = {int(va, 16): (write["width"], write.get("index"), int(write["offset"], 16))
                        for va, write in entry["record_writes"].items()}
            if writes != expected:
                problems.append(f"{tag}: its handler writes the record at "
                                f"{sorted((hex(va), *write) for va, write in writes.items())}, the map says "
                                f"{sorted((hex(va), *write) for va, write in expected.items())}")
            continue
        expected = {int(store["sites"][0], 16): (store["width"], None, int(offset, 16))
                    for offset, store in entry["offsets"].items()}
        if writes != expected:
            problems.append(f"{tag}: its handler writes {sorted((hex(va), *write) for va, write in writes.items())}, "
                            f"the map says {sorted((hex(va), *write) for va, write in expected.items())}")
        reads = {va for va in reached if text[va] in calls.values()}
        mapped_reads = {int(store["read"], 16) for store in entry["offsets"].values()}
        if reads != mapped_reads or counts != {"float": len(mapped_reads)}:
            problems.append(f"{tag}: its handler calls the readers at {sorted(hex(va) for va in reads)}, the map says "
                            f"the float reader at {sorted(hex(va) for va in mapped_reads)}")
    end = record["end"]
    compares, reached = follow_dispatch(lines, end["id"], head, next_tag, default)
    if (reached is None or setup_writes(lines, reached) or int(end["ret"], 16) not in reached
            or jump_target_text(text.get(int(end["jump"], 16), "")) != dispatch_entry(lines, end["id"], head)[1]
            or not compares or compares[-1] != (int(end["compare"], 16), end["id"])):
        problems.append(f"the closing ID {end['id']} does not reach a branch that returns at {end['ret']} without "
                        "writing the record")
    mapped = {int(store["sites"][0], 16) for entry in stores.values() for store in entry["offsets"].values()}
    for va in sorted(setup_writes(lines, set(text))):
        if va not in mapped and va not in allowed:
            problems.append(f"the setup loader writes the record at 0x{va:08x} ({text[va]}), which is in no mapped tag "
                            "or dispatch-only handler")
    setters = sorted(va for va, line in lines if (match := REGISTER_WRITE.match(line)) and match[1] == "edi")
    if setters != sorted(int(va, 16) for va in record["edi_writes"].values()):
        problems.append(f"the setup loader sets EDI at {[hex(va) for va in setters]}, not only at "
                        f"{record['edi_writes']}")
    return problems


def setup_written_bytes(stores=None, dispatch_only=None, handlers=None):
    """Return the set of payload bytes any setup tag writes: each SETUP_FIELD_STORES store, each SETUP_DISPATCH_ONLY
    and SETUP_MAPPED_HANDLERS record write, and for GEARING_ARRAY's indexed store every byte of SETUP_GEARING_SLOTS."""
    stores = SETUP_FIELD_STORES if stores is None else stores
    dispatch_only = SETUP_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    written = set(engine_stored_bytes(stores))
    for entry in [*dispatch_only.values(), *handlers.values()]:
        for write in entry["record_writes"].values():
            if write.get("index"):
                start = int(SETUP_GEARING_SLOTS["offset"], 16)
                written |= set(range(start, start + 4 * SETUP_GEARING_SLOTS["count"]))
            else:
                start = int(write["offset"], 16)
                written |= set(range(start, start + BODY_WIDTHS[write["width"]]))
    return written


def setup_copy_bytes(copy=None):
    """Return the set of payload bytes SETUP_COPY's moves and blocks write."""
    copy = SETUP_COPY if copy is None else copy
    copied = {byte for offset, move in copy["moves"].items()
              for byte in range(int(offset, 16), int(offset, 16) + BODY_WIDTHS[move["width"]])}
    return copied | {byte for offset, block in copy["blocks"].items()
                     for byte in range(int(offset, 16), int(offset, 16) + block["size"])}


def setup_copy_problems(lines, copy=None, stores=None, dispatch_only=None, handlers=None):
    """List every way the setup copy's committed disassembly (copy_setup_record.asm) disagrees with SETUP_COPY.

    Up to the tail's call the copy is straight-line code that never writes EDX, the parent. It keeps the record it is
    passed in EAX at [ebp - 0x14] (`record_slot`) and writes that slot nowhere else. Each move loads parent + n and
    stores at record + n through a register whose last writer is the mapped `record_load` of the slot (or, for
    record_load None, nothing since the copy began, so EAX is still the record it was passed). Each block sets ECX to
    its size, ESI to parent + n and EDI to record + n (an lea from a register holding the record, or a reload of the
    slot then add n), and moves with F2 movsd and movsb exactly as the brake copy does. Every other memory write is to
    the stack. The bytes it writes must be every byte a setup tag writes plus SETUP_COPIED_ONLY, inside the record and
    past the name.
    """
    copy = SETUP_COPY if copy is None else copy
    text = dict(lines)
    order = [va for va, _ in lines]
    problems = []
    slot = "dword ptr [ebp - 0x14]"
    tail = int(copy["tail"]["call"], 16)
    start = copy["span"][0]

    def writer(va, register):
        """The VA of the last instruction before va that writes register, or None."""
        found = None
        for at in order:
            if at >= va:
                break
            if writes_register(text[at], register):
                found = at
        return found

    def expect(label, va, wanted):
        if text.get(int(va, 16)) != wanted:
            problems.append(f"{label}: {va} is {text.get(int(va, 16))!r}, not {wanted!r}")

    def memory(base, disp):
        return f"[{base} + 0x{disp:x}]"

    before = [va for va in order if va < tail]
    for va in before:
        line = text[va]
        if line.startswith(("j", "call", "ret", "loop")):
            problems.append(f"the setup copy branches at 0x{va:08x} ({line}) before its tail")
        if writes_register(line, "edx"):
            problems.append(f"the setup copy writes EDX, the parent, at 0x{va:08x} ({line})")
    expect("Setup copy record slot", copy["record_slot"], f"mov {slot}, eax")
    if writer(int(copy["record_slot"], 16), "eax") is not None:
        problems.append("the setup copy writes EAX before it keeps the record at [ebp - 0x14]")
    for va, line in lines:
        if line.startswith(f"mov {slot},") and va != int(copy["record_slot"], 16):
            problems.append(f"the setup copy writes the record slot again at 0x{va:08x} ({line})")
    writes = set()
    for offset, move in copy["moves"].items():
        disp, register, width, record = int(offset, 16), move["register"], move["width"], move["record"]
        label = f"Setup copy + {offset}"
        if register == "st0":
            expect(f"{label} load", move["load"], f"fld {width} ptr {memory('edx', disp)}")
            expect(f"{label} store", move["store"], f"fstp {width} ptr {memory(record, disp)}")
        else:
            expect(f"{label} load", move["load"], f"mov {register}, {width} ptr {memory('edx', disp)}")
            expect(f"{label} store", move["store"], f"mov {width} ptr {memory(record, disp)}, {register}")
        if not int(move["load"], 16) < int(move["store"], 16):
            problems.append(f"{label}: the store {move['store']} does not follow the load {move['load']}")
        holder = writer(int(move["store"], 16), record)
        if move["record_load"] is None:
            if holder is not None:
                problems.append(f"{label}: {record.upper()} is written at 0x{holder:08x} before the store "
                                f"{move['store']}, so it is no longer the record the copy was passed")
        elif holder != int(move["record_load"], 16) or text.get(holder) != f"mov {record}, {slot}":
            problems.append(f"{label}: the store {move['store']} is not through {record.upper()} as reloaded from the "
                            f"record slot at {move['record_load']}")
        if writer(int(move["store"], 16), register) != int(move["load"], 16) and register != "st0":
            problems.append(f"{label}: {register} is written between the load {move['load']} and the store")
        writes.add(int(move["store"], 16))
    for offset, block in copy["blocks"].items():
        disp, sites, label = int(offset, 16), block["sites"], f"Setup copy block + {offset}"
        expect(f"{label} size", sites["size"], f"mov ecx, 0x{block['size']:x}")
        expect(f"{label} source", sites["source"], f"lea esi, {memory('edx', disp)}")
        if "reload" in sites:
            expect(f"{label} reload", sites["reload"], f"mov edi, {slot}")
            expect(f"{label} destination", sites["destination"], f"add edi, 0x{disp:x}")
            if writer(int(sites["destination"], 16), "edi") != int(sites["reload"], 16):
                problems.append(f"{label}: EDI is not the reloaded record when {sites['destination']} adds the offset")
        else:
            record = block["record"]
            expect(f"{label} destination", sites["destination"], f"lea edi, {memory(record, disp)}")
            holder = writer(int(sites["destination"], 16), record)
            if holder != int(block["record_load"], 16) or text.get(holder) != f"mov {record}, {slot}":
                problems.append(f"{label}: the destination {sites['destination']} is not from {record.upper()} as "
                                f"reloaded from the record slot at {block['record_load']}")
        for key, wanted in (("keep_size", "mov eax, ecx"), ("dword_count", "shr ecx, 2"),
                            ("movsd", "movsd dword ptr es:[edi], dword ptr [esi]"), ("remainder", "mov cl, al"),
                            ("remainder_mask", "and cl, 3"),
                            ("movsb", "repne movsb byte ptr es:[edi], byte ptr [esi]")):
            expect(f"{label} {key.replace('_', ' ')}", sites[key], wanted)
        va = {key: int(site, 16) for key, site in sites.items()}
        # Each register a step reads was last written by the step before it: the size by `size`, the dword count by
        # `dword_count`, the remainder by `remainder` and `remainder_mask` (which write the CL they read).
        for at, register, source in (("keep_size", "ecx", "size"), ("dword_count", "ecx", "size"),
                                     ("movsd", "ecx", "dword_count"), ("movsd", "esi", "source"),
                                     ("movsd", "edi", "destination"), ("remainder", "eax", "keep_size"),
                                     ("remainder_mask", "ecx", "remainder"), ("movsb", "ecx", "remainder_mask")):
            if writer(va[at], register) != va[source]:
                problems.append(f"{label}: {register.upper()} at {sites[at]} is not the value set at {sites[source]}")
        writes |= {va["movsd"], va["movsb"]}
    for va, line in lines:
        match = BODY_WRITE.fullmatch(line)
        if not match or match[2] in ("ebp", "esp") or va in writes:
            continue
        problems.append(f"the setup copy writes 0x{va:08x} ({line}), which is no mapped move or block")
    copied = setup_copy_bytes(copy)
    written = setup_written_bytes(stores, dispatch_only, handlers)
    only = {byte for offset in SETUP_COPIED_ONLY for byte in range(int(offset, 16), int(offset, 16) + 4)}
    if written - copied:
        problems.append("setup tag writes the copy misses: " + byte_ranges(written - copied))
    if copied - written != only:
        problems.append(f"the copy writes {byte_ranges(copied - written) or 'nothing'} that no setup tag writes; "
                        f"SETUP_COPIED_ONLY lists {byte_ranges(only) or 'nothing'}")
    outside = {byte for byte in copied if byte < SETUP_NAME_BYTES or byte >= SETUP_RECORD_SIZE}
    if outside:
        problems.append("the copy writes the name or past the record: " + byte_ranges(outside))
    if order and order[0] != start:
        problems.append(f"the setup copy export starts at 0x{order[0]:08x}, not 0x{start:08x}")
    return problems


def setup_evidence_problems(evidence, tag_ids, stores=None, dispatch_only=None, record=None, dispatch=None, copy=None,
                            handlers=None, kinds=None):
    """List every way the setup maps lack matching byte-checked sites in field-evidence.json.

    Every cited site must be in field-evidence.json inside the setup loader, copy or lookup. The record: the 0x130
    allocation passed to 0x0042ed50, the file name and its data bytes, the database store, the next-tag read, the
    `cmp eax, 0x4d` of the record-creating branch and its allocation, link, payload step, 0x14-byte name read and body
    lookup, and the closing branch's compare, jumps and ret. The default branch as for brakes. A SETUP_FIELD_STORES
    tag's compare must be `cmp eax, <its registry ID>`, or for a `between` tag `cmp eax, <ID - 1>` with a jg and
    `cmp eax, <ID + 1>` with a jge; an `after_range` site must be a jg whose claim names the tag; each offset needs a
    call of the float reader followed, before the tag's next read, by an fstp of ST0 at [edi + offset] whose claim
    names the tag. A SETUP_DISPATCH_ONLY or SETUP_MAPPED_HANDLERS tag needs its compare (and selecting jg) and each
    record write, decoded at its offset and width through EDI, with a claim that names the tag. Each step of a
    SETUP_MAPPED_HANDLERS handler must be byte-checked with a claim that names the tag: a step with bytes has exactly
    those, a reader call calls that reader, a jump goes to the tag loop or the block's exit, and each next step starts
    where the one before ends. GEARING_ARRAY's `slot` adds its bias (lea ecx, [eax + bias]), and the readers must save
    and restore the registers its loop keeps across them (`preserved`). MASS's enum table count and address must be
    byte-checked, the table must be BODY_MASS_KINDS's (`kinds`), and the loader must clear EBX before it opens its
    reader (`reader_type`, the type 0 path ENUM_READER_PATH maps). Every byte-checked store through EDI in the
    loader must be mapped. The INHERIT_TYPE path as for brakes, the lookup LOOKUP_SHAPE over the setup database; in the
    copy its saves and exits, the record slot, each move's load and store, each block's sites and the tail's call.
    """
    stores = SETUP_FIELD_STORES if stores is None else stores
    dispatch_only = SETUP_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    record = SETUP_RECORD if record is None else record
    dispatch = SETUP_DISPATCH if dispatch is None else dispatch
    copy = SETUP_COPY if copy is None else copy
    kinds = BODY_MASS_KINDS if kinds is None else kinds
    lookup = int(copy["find_parent"]["target"], 16)
    problems = []
    checks = SiteChecks(evidence, tag_ids, problems, {"setup loader": SETUP_LOADER_SPAN, "setup copy": copy["span"],
                                                      "setup lookup": (lookup, lookup + LOOKUP_SIZE),
                                                      "integer reader": SETUP_READER_SPANS["integer"],
                                                      "float reader": SETUP_READER_SPANS["float"]})

    def data(label, va, text):
        if checks.by_va.get(int(va, 16)) != (text.encode("ascii") + b"\0").hex():
            problems.append(f"{label}: no byte-checked data {text!r} at {va}")

    def jump(label, va, condition, target=None):
        raw = checks.site(label, va)
        decoded = raw and conditional_jump(raw, int(va, 16))
        if raw is not None and (not decoded or decoded[0] != condition
                                or (target is not None and decoded[1] != int(target, 16))):
            problems.append(f"{label}: site {va} ({raw}) is not a j{condition}"
                            + (f" to {target}" if target is not None else ""))
        return decoded

    def about(label, va, tag):
        if int(va, 16) in checks.by_va and not checks.about(va, tag):
            problems.append(f"{label}: the claim at {va} is not about {tag}: {checks.claims[int(va, 16)]!r}")

    checks.exact("Setup allocation size", record["allocation"]["size"], "ba" + le32(SETUP_RECORD_SIZE))
    checks.call("Setup allocation call", record["allocation"]["call"], CREATE_DATABASE)
    file = record["file"]
    checks.exact("Setup file name", file["site"], "ba" + le32(int(file["va"], 16)))
    data("Setup file name", file["va"], file["name"])
    checks.exact("Setup database store", record["database"]["site"], "a3" + le32(int(record["database"]["va"], 16)))
    checks.exact("Setup next-tag mode", record["next_tag"]["mode"], "ba02000000")
    checks.exact("Setup next-tag reader", record["next_tag"]["reader"], "89f0")
    checks.call("Setup next-tag call", record["next_tag"]["call"], NEXT_TAG_READER)
    if record["next_tag"]["mode"] != dispatch["next_tag"]:
        problems.append(f"Setup dispatch: the loop head {dispatch['next_tag']} is not the next-tag read "
                        + record["next_tag"]["mode"])
    checks.compare(SETUP_RECORD_TAG, record["type"])
    checks.call("Setup record allocation", record["allocate"], RECORD_ALLOCATOR)
    checks.exact("Setup record node in EDI", record["node_in_edi"], "89c7")
    checks.call("Setup record link", record["link"], RECORD_LINK)
    checks.exact("Setup payload in EDI", record["payload_in_edi"], "83c720")
    checks.exact("Setup name size", record["name"]["size"], "bb" + le32(SETUP_NAME_BYTES))
    checks.exact("Setup name destination", record["name"]["destination"], "89fa")
    checks.call("Setup name read", record["name"]["call"], STRING_READER)
    body = record["body"]
    checks.exact("Setup body lookup name", body["name"], "89f8")
    checks.call("Setup body lookup", body["call"], body["target"])
    checks.operand("Setup body lookup result", body["slot"], {"kind": "store", "width": "dword", "base": "ebp",
                                                              "disp": -0x18, "register": "eax"})
    end = record["end"]
    raw = checks.site("Setup closing compare", end["compare"])
    if raw is not None and compare_immediate(raw) != end["id"]:
        problems.append(f"Setup closing compare: site {end['compare']} ({raw}) is not cmp eax, {end['id']}")
    taken = jump("Setup closing range", end["range"], "ge", end["jump"])
    jump("Setup closing jump", end["jump"], "le")
    checks.exact("Setup closing ret", end["ret"], "c3")
    if taken and not int(end["compare"], 16) < int(end["range"], 16):
        problems.append("Setup closing range: the jge does not follow its compare")

    checks.exact("Setup dispatch keeps the tag ID in ECX", dispatch["tag_in_ecx"], "89c1")
    checks.exact("Setup default branch tag ID", dispatch["push_tag"], "51")
    message = dispatch["message"]
    checks.exact("Setup default branch message", message["site"], "68" + le32(int(message["va"], 16)))
    data("Setup default branch message", message["va"], message["text"])
    if not int(dispatch["default"], 16) <= int(dispatch["push_tag"], 16) < int(message["site"], 16):
        problems.append(f"Setup default branch: {dispatch['push_tag']} and {message['site']} do not follow "
                        + dispatch["default"])
    raw = checks.site("Setup default branch next tag", dispatch["default_next_tag"])
    if raw is not None and jump_target(raw, int(dispatch["default_next_tag"], 16)) != int(dispatch["next_tag"], 16):
        problems.append(f"Setup default branch: site {dispatch['default_next_tag']} ({raw}) is not a jump back to "
                        + dispatch["next_tag"])

    def selection(tag, entry):
        if "between" not in entry:
            checks.compare(tag, entry)
        else:
            if checks.tag_ids.get(tag) != entry["id"]:
                problems.append(f"{tag}: analysis/tags.json gives {checks.tag_ids.get(tag)}, the map says "
                                f"0x{entry['id']:x}")
            for side, delta, condition in (("above", -1, "g"), ("below", 1, "ge")):
                step = entry["between"][side]
                raw = checks.site(f"{tag} {side} compare", step["compare"])
                if raw is not None and compare_immediate(raw) != entry["id"] + delta:
                    problems.append(f"{tag}: {side} compare site {step['compare']} ({raw}) is not cmp eax, "
                                    f"0x{entry['id'] + delta:x}")
                decoded = jump(f"{tag} {side} jump", step["jump"], condition)
                about(f"{tag} {side} jump", step["jump"], tag)
                if decoded and side == "above":
                    first = min(int(store["read"], 16) for store in entry.get("offsets", {}).values())
                    if not decoded[1] < first:
                        problems.append(f"{tag}: the jg at {step['jump']} jumps to 0x{decoded[1]:08x}, past its first "
                                        "read")
        if "after_range" in entry:
            raw = checks.site(f"{tag} selecting jg", entry["after_range"])
            if raw is not None and not (re.fullmatch(r"7f[0-9a-f]{2}|0f8f[0-9a-f]{8}", raw)
                                        and checks.about(entry["after_range"], tag)):
                problems.append(f"{tag}: selecting site {entry['after_range']} ({raw}) is not a jg whose claim is "
                                f"about {tag}")

    for tag, entry in stores.items():
        selection(tag, entry)
        reads = [int(store["read"], 16) for store in entry["offsets"].values()]
        if reads != sorted(reads):
            problems.append(f"{tag}: its reads are not in value order")
        for index, (offset, store) in enumerate(entry["offsets"].items()):
            checks.call(f"{tag} + {offset} float read", store["read"], FLOAT_READER)
            about(f"{tag} + {offset} float read", store["read"], tag)
            if store["width"] != "dword" or len(store["sites"]) != 1:
                problems.append(f"{tag} + {offset}: a float read is stored once as a dword")
            following = reads[index + 1] if index + 1 < len(reads) else SETUP_LOADER_SPAN[1]
            for va in store["sites"]:
                checks.operand(f"{tag} + {offset}", va, {"kind": "store", "width": "dword", "base": "edi",
                                                         "disp": int(offset, 16), "register": "st0"})
                about(f"{tag} + {offset}", va, tag)
                if not reads[index] < int(va, 16) < following:
                    problems.append(f"{tag} + {offset}: store {va} does not follow its read {store['read']} before the "
                                    "tag's next read")
    for tag, entry in {**dispatch_only, **handlers}.items():
        selection(tag, entry)
        for va, write in entry["record_writes"].items():
            disp = int(write["offset"], 16)
            if write.get("index"):
                # fstp dword ptr [edi + ecx*4 + disp8]: d9 /3, ModRM 0x5c (SIB, disp8), SIB 0x8f (ECX * 4 + EDI).
                checks.exact(f"{tag} record write + {write['offset']}", va, f"d95c8f{disp:02x}")
            else:
                checks.operand(f"{tag} record write + {write['offset']}", va,
                               {"kind": "store", "width": write["width"], "base": "edi", "disp": disp})
            about(f"{tag} record write + {write['offset']}", va, tag)
    for tag, entry in handlers.items():
        steps = entry["steps"]
        for index, (va, raw_bytes, step) in enumerate(steps):
            label = f"{tag} step {va}"
            raw = checks.site(label, va)
            about(label, va, tag)
            if raw is None:
                continue
            words = step.split()
            if raw_bytes is not None and raw != raw_bytes:
                problems.append(f"{label}: site {va} ({raw}) is not {raw_bytes} ({step})")
            elif words[0] == "call":
                checks.call(label, va, SETUP_STEP_CALLS[words[1]])
            elif words[0].startswith("j"):
                target = int(dispatch["next_tag"] if words[-1] == "next_tag" else words[-1]
                             if words[-1].startswith("0x") else entry["block"]["exit"], 16)
                decoded = step_jump(raw, int(va, 16))
                if not (jump_target(raw, int(va, 16)) == target if words[0] == "jmp"
                        else decoded and decoded[0] == words[0][1:] and decoded[1] == target):
                    problems.append(f"{label}: site {va} ({raw}) is not {words[0]} to 0x{target:08x}")
            if index + 1 < len(steps) and int(va, 16) + len(raw) // 2 != int(steps[index + 1][0], 16):
                problems.append(f"{label}: the next step {steps[index + 1][0]} does not start where it ends")
    for tag, entry in handlers.items():
        for reader, registers in entry.get("preserved", {}).items():
            for register, sites in registers.items():
                where = f"{reader} reader"
                checks.exact(f"{tag}: the {where} saves {register.upper()}", sites["save"], PUSH_BYTES[register],
                             where)
                for va in sites["restore"]:
                    checks.exact(f"{tag}: the {where} restores {register.upper()}", va, POP_BYTES[register], where)
    gearing = handlers.get("GEARING_ARRAY")
    if gearing:
        slot = gearing["slot"]
        checks.exact("GEARING_ARRAY slot", slot["site"], f"8d48{slot['bias']:02x}")
        checks.exact("GEARING_ARRAY indexed store", slot["store"], f"d95c8f{int(slot['base'], 16):02x}")
        if slot["scale"] != 4:
            problems.append("GEARING_ARRAY: its indexed store scales ECX by 4 (SIB 0x8f), the map says "
                            f"{slot['scale']}")
        block = gearing["block"]
        checks.call("GEARING_ARRAY count read", block["line"], INTEGER_READER)
        checks.exact("GEARING_ARRAY count in EDX", block["count_in_edx"], "89c2")
        checks.exact("GEARING_ARRAY count test", block["test"], "85c0")
        exit_ = jump("GEARING_ARRAY exit", block["exit"], "e", dispatch["next_tag"])
        for va, reader in zip(block["row"], (INTEGER_READER, FLOAT_READER), strict=True):
            checks.call("GEARING_ARRAY row read", va, reader)
        checks.exact("GEARING_ARRAY count decrement", block["decrement"], "4a")
        raw = checks.site("GEARING_ARRAY loop", block["loop"])
        if raw is not None and jump_target(raw, int(block["loop"], 16)) != int(block["exit"], 16):
            problems.append(f"GEARING_ARRAY loop: site {block['loop']} ({raw}) is not a jump back to {block['exit']}")
        if exit_ and not (int(block["line"], 16) < int(block["exit"], 16) < int(block["row"][0], 16)
                          < int(block["decrement"], 16) < int(block["loop"], 16)):
            problems.append("GEARING_ARRAY: its count read, exit test, row reads, decrement and loop are out of order")
    mass = handlers.get("MASS") or dispatch_only.get("MASS")
    if mass:
        table = mass["enum_table"]
        checks.exact("MASS enum count", table["count"], "bb" + le32(table["entries"]))
        checks.exact("MASS enum table", table["site"], "ba" + le32(int(table["va"], 16)))
        if int(table["va"], 16) not in checks.by_va:
            problems.append(f"MASS enum table: no byte-checked data at {table['va']}")
        if (int(table["va"], 16), table["entries"]) != (int(kinds["table"], 16), len(kinds["words"])):
            problems.append(f"MASS enum table: {table['va']} with {table['entries']} entries is not BODY_MASS_KINDS's "
                            f"{kinds['table']} with {len(kinds['words'])}")
    if mass and "reader_type" in mass:
        reader_type = mass["reader_type"]
        checks.exact("Setup reader type", reader_type["type"], "31db")
        checks.call("Setup reader opening", reader_type["call"], reader_type["target"])
        if not int(reader_type["type"], 16) < int(reader_type["call"], 16):
            problems.append("Setup reader type: the xor ebx, ebx does not come before the reader opening")
    checks.exact("Setup body lookup test", body["test"], "85c0")
    jump("Setup body found", body["found"], "ne", dispatch["next_tag"])
    checks.exact("Setup no-body name", body["name_push"], "57")
    checks.exact("Setup no-body message", body["message"]["site"], "ba" + le32(int(body["message"]["va"], 16)))
    checks.exact("Setup no-body message push", body["message"]["push"], "52")
    data("Setup no-body message", body["message"]["va"], SETUP_AEROFOIL_STRINGS[body["message"]["va"]])
    checks.call("Setup no-body report", body["report"]["call"], body["report"]["target"])
    raw = checks.site("Setup no-body next tag", body["next"])
    if raw is not None and jump_target(raw, int(body["next"], 16)) != int(dispatch["next_tag"], 16):
        problems.append(f"Setup no-body next tag: site {body['next']} ({raw}) is not a jump back to "
                        + dispatch["next_tag"])
    if "AEROFOIL_ANGLES" in handlers:
        problems += setup_aerofoil_evidence_problems(evidence, handlers["AEROFOIL_ANGLES"], copy=copy)

    inherit_path_problems(checks, copy, SETUP_NAME_BYTES)
    lookup_shape_problems(checks, "setup lookup", lookup, int(SETUP_LOOKUP["database"], 16))
    if int(record["database"]["va"], 16) != int(SETUP_LOOKUP["database"], 16):
        problems.append("SETUP_LOOKUP's database is not the one the setup loader keeps")
    mapped = {int(va, 16) for entry in stores.values() for store in entry["offsets"].values() for va in store["sites"]}
    mapped |= {int(va, 16) for entry in [*dispatch_only.values(), *handlers.values()] for va in entry["record_writes"]}
    for va, raw in sorted(checks.by_va.items()):
        decoded = memory_operand(raw)
        if (SETUP_LOADER_SPAN[0] <= va < SETUP_LOADER_SPAN[1] and decoded and decoded["kind"] == "store"
                and decoded["base"] == "edi" and va not in mapped):
            problems.append(f"byte-checked record store at 0x{va:08x} ({raw}) is in no mapped tag")

    span = "setup copy"
    for key, expected in (("push_ebp", "55"), ("frame", "89e5"), ("push_ebx", "53"), ("push_ecx", "51"),
                          ("push_esi", "56"), ("push_edi", "57")):
        checks.exact(f"Setup copy {key.replace('_', ' ')}", copy["saves"][key], expected, span)
    for number_, exit_va in enumerate(copy["exits"], 1):
        base = int(exit_va, 16)
        for relative, expected in ((0, "8d65f0"), (3, "5f"), (4, "5e"), (5, "59"), (6, "5b"), (7, "5d"), (8, "c3")):
            checks.exact(f"Setup copy exit {number_}", f"0x{base + relative:08x}", expected, span)
    checks.operand("Setup copy record slot", copy["record_slot"], {"kind": "store", "width": "dword", "base": "ebp",
                                                                   "disp": -0x14, "register": "eax"}, span)
    for offset, move in copy["moves"].items():
        disp, label = int(offset, 16), f"Setup copy + {offset}"
        checks.operand(f"{label} load", move["load"], {"kind": "load", "width": move["width"], "base": "edx",
                                                       "disp": disp, "register": move["register"]}, span)
        checks.operand(f"{label} store", move["store"], {"kind": "store", "width": move["width"],
                                                         "base": move["record"], "disp": disp,
                                                         "register": move["register"]}, span)
        if move["record_load"]:
            checks.operand(f"{label} record", move["record_load"], {"kind": "load", "width": "dword", "base": "ebp",
                                                                    "disp": -0x14, "register": move["record"]}, span)
    for offset, block in copy["blocks"].items():
        disp, sites, label = int(offset, 16), block["sites"], f"Setup copy block + {offset}"
        checks.exact(f"{label} size", sites["size"], "b9" + le32(block["size"]), span)
        checks.operand(f"{label} source", sites["source"], {"kind": "lea", "register": "esi", "base": "edx",
                                                            "disp": disp}, span)
        if "reload" in sites:
            checks.operand(f"{label} reload", sites["reload"], {"kind": "load", "width": "dword", "base": "ebp",
                                                                "disp": -0x14, "register": "edi"}, span)
            checks.exact(f"{label} destination", sites["destination"],
                         f"83c7{disp:02x}" if disp < 0x80 else "81c7" + le32(disp), span)
        else:
            checks.operand(f"{label} destination", sites["destination"],
                           {"kind": "lea", "register": "edi", "base": block["record"], "disp": disp}, span)
        for key, expected in (("keep_size", "89c8"), ("dword_count", "c1e902"), ("movsd", "f2a5"),
                              ("remainder", "8ac8"), ("remainder_mask", "80e103"), ("movsb", "f2a4")):
            checks.exact(f"{label} {key.replace('_', ' ')}", sites[key], expected, span)
    tail = copy["tail"]
    checks.operand("Setup copy tail record", tail["reload"], {"kind": "load", "width": "dword", "base": "ebp",
                                                              "disp": -0x14, "register": "eax"}, span)
    checks.call("Setup copy tail body lookup", tail["call"], tail["target"], span)
    return problems


def setup_layout_problems(header, stores=None, dispatch_only=None, handlers=None):
    """List every mapped setup offset that disagrees with Fr3SetupRecord in recovered/fr3_database_layouts.h: the name,
    each stored field, each dispatch-only and mapped-handler record write, each of GEARING_ARRAY's ten indexed slots
    and SETUP_COPIED_ONLY."""
    stores = SETUP_FIELD_STORES if stores is None else stores
    dispatch_only = SETUP_DISPATCH_ONLY if dispatch_only is None else dispatch_only
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    expected = [("CAR_TYPE name", "0x00", "name", SETUP_NAME_BYTES)]
    expected += [(f"{tag} + {offset}", offset, store["field"], 4)
                 for tag, entry in stores.items() for offset, store in entry["offsets"].items()]
    for tag, entry in {**dispatch_only, **handlers}.items():
        for write in entry["record_writes"].values():
            if write.get("index"):
                first = int(SETUP_GEARING_SLOTS["offset"], 16)
                if write["field"] != SETUP_GEARING_SLOTS["fields"][0]:
                    expected.append((f"{tag} indexed write + {write['offset']}", write["offset"], write["field"], 4))
                expected += [(f"{tag} slot {n}", f"0x{first + 4 * n:x}", name, 4)
                             for n, name in enumerate(SETUP_GEARING_SLOTS["fields"])]
            else:
                expected.append((f"{tag} record write + {write['offset']}", write["offset"], write["field"],
                                 BODY_WIDTHS[write["width"]]))
    expected += [(f"copied only + {offset}", offset, field, 4) for offset, field in SETUP_COPIED_ONLY.items()]
    return layout_problems(header, "Fr3SetupRecord", SETUP_RECORD_SIZE, expected)


def setup_tags_used(records):
    """Return the set of tags the setup records declare (INHERIT_TYPE included)."""
    return {tag for record in records for tag in record["fields"]}


def unmapped_setup_tags(records, stores=None, dispatch_only=None, handlers=None):
    """Return {tag: (record, line)} for each tag the records use that is neither mapped, a mapped handler,
    dispatch-only nor structural."""
    known = (set(SETUP_FIELD_STORES if stores is None else stores)
             | set(SETUP_MAPPED_HANDLERS if handlers is None else handlers)
             | set(SETUP_DISPATCH_ONLY if dispatch_only is None else dispatch_only) | SETUP_STRUCTURAL_TAGS)
    unmapped = {}
    for record in records:
        for tag, field in record["fields"].items():
            if tag not in known:
                unmapped.setdefault(tag, (record["type"], field["line"]))
    return dict(sorted(unmapped.items()))


def setup_aerofoil_summary(angles):
    """Count what setup_aerofoil_angles() gives, in SETUP_DEMO_AEROFOIL's shape: declarations, copy tails, setups with
    no body, (record, line or INHERIT_TYPE line, kind) for kinds over 1 at every precision, kinds 0x00514140 does not
    find, and compares whose result is not one value."""
    out = {"declarations": 0, "copy_tails": 0, "no_body": [], "missing": [], "unknown_branches": 0, "over_one": []}
    for name, entry in angles.items():
        if entry["body"] is None:
            out["no_body"].append(name)
        for event in entry["events"]:
            out["copy_tails" if "inherit_type" in event else "declarations"] += 1
            line = event.get("line", event.get("inherit_type"))
            for kind in event.get("kinds", []):
                if kind.get("over_one") is True:
                    out["over_one"].append((name, line, kind["kind"]))
                elif kind.get("over_one") is not False:
                    out["unknown_branches"] += 1
                if kind.get("set_found") is not True:
                    out["missing"].append((name, line, kind["kind"]))
    return out


def setup_precision_summary(values, handlers=None):
    """Count, in SETUP_DEMO_PRECISION's shape, what setup_handler_values() gives: per SETUP_MAPPED_HANDLERS tag,
    (established, not established) for its numbers as read (`reads`; GEARING_ARRAY's rows), its record stores
    (`stores`; GEARING_ARRAY's rows again) and its declarations, and `splits`: for the numbers read differently, how
    many split the precisions each way (`24 / 53, 64`: 24 bits reads one float32, 53 and 64 bits another). A number
    or store is established when it has its bits, a declaration when its `established` is true."""
    handlers = SETUP_MAPPED_HANDLERS if handlers is None else handlers
    out = {}
    for tag in handlers:
        declarations = [entry[tag] for entry in values.values() if tag in entry]
        reads = [item for declaration in declarations
                 for item in declaration["rows" if tag == "GEARING_ARRAY" else "reads"]]
        stores = [item for declaration in declarations
                  for item in declaration["rows" if tag == "GEARING_ARRAY" else "stores"]]
        out[tag] = {key: (sum(1 for item in items if established(item)), sum(1 for item in items if not established(item)))
                    for key, items, established in (("reads", reads, lambda item: item["bits"] is not None),
                                                    ("stores", stores, lambda item: item["bits"] is not None),
                                                    ("declarations", declarations, lambda item: item["established"]))}
        splits = Counter()
        for item in reads:
            if "by_precision" in item:
                groups = {}
                for precision, entry in item["by_precision"].items():
                    groups.setdefault(entry["bits"], []).append(precision)
                splits[" / ".join(sorted((", ".join(group) for group in groups.values()), key=lambda text: int(
                    text.split(",")[0])))] += 1
        out[tag]["splits"] = dict(sorted(splits.items()))
    return out


def verify_setups(records, evidence, tag_ids, header, loader, copy_lines, bodies=None, aerofoil_exports=None,
                  aerofoil_counts=None, precision_counts=None):
    """Check the parsed demo setups and the setup maps; return the summary verify_text_databases() adds. With the
    body records, also replay AEROFOIL_ANGLES (setup_aerofoil_angles()) and, given `aerofoil_counts`
    (SETUP_DEMO_AEROFOIL for the demo's two files), require setup_aerofoil_summary() to equal them. Given
    `precision_counts` (SETUP_DEMO_PRECISION for the demo's CARSETUP.DAT), require setup_precision_summary() to equal
    them."""
    require(len(records) == SETUP_DEMO_COUNTS["records"], f"Setup record count mismatch: {len(records)}")
    inherits = {record["type"]: record["fields"]["INHERIT_TYPE"]["values"][0]
                for record in records if "INHERIT_TYPE" in record["fields"]}
    require(inherits == SETUP_DEMO_INHERITS, f"Setup inheritance mismatch: {inherits}")
    unmapped = unmapped_setup_tags(records)
    require(not unmapped, "Setup tags neither mapped, dispatch-only nor structural: "
            + ", ".join(f"{tag} (first in {name}, line {line})" for tag, (name, line) in unmapped.items()))
    used = setup_tags_used(records)
    require(used == SETUP_DEMO_TAGS, f"Setup tag set mismatch: {sorted(used ^ SETUP_DEMO_TAGS)}")
    gearing = sum(1 for record in records if "GEARING_ARRAY" in record["fields"])
    require(gearing == SETUP_DEMO_COUNTS["gearing_arrays"], f"Setup GEARING_ARRAY count mismatch: {gearing}")
    untagged = [{"record": record["type"], **item} for record in records for item in record["untagged"]]
    require(untagged == SETUP_DEMO_UNTAGGED, f"Setup untagged line mismatch: {untagged}")
    words = dict(Counter(record["fields"]["MASS"]["values"][0] for record in records if "MASS" in record["fields"]))
    require(words == SETUP_DEMO_MASS_WORDS, f"Setup MASS word counts mismatch: {words}")
    values = setup_handler_values(records)
    gearings = [entry["GEARING_ARRAY"] for entry in values.values() if "GEARING_ARRAY" in entry]
    counts = dict(sorted(Counter(gearing["count"] for gearing in gearings).items()))
    indices = dict(sorted(Counter(row["index"] for gearing in gearings for row in gearing["rows"]).items()))
    outside = [{"record": name, "line": line} for name, entry in values.items()
               for line in entry.get("GEARING_ARRAY", {}).get("outside_slots", [])]
    over = [{"record": name, "line": entry["GEARING_ARRAY"]["line"], "count": entry["GEARING_ARRAY"]["count"]}
            for name, entry in values.items()
            if "GEARING_ARRAY" in entry and not entry["GEARING_ARRAY"]["count_low_byte"]["fits"]]
    require({"counts": counts, "indices": indices, "outside_slots": outside, "counts_over_byte": over}
            == SETUP_DEMO_GEARING, f"Setup GEARING_ARRAY rows mismatch: counts {counts}, indices {indices}, "
                                   f"outside the slots {outside}, counts over a byte {over}")
    suspensions = {name: entry["SUSPENSION_NATURAL_LENGTH"] for name, entry in values.items()
                   if "SUSPENSION_NATURAL_LENGTH" in entry}
    require(len(suspensions) == SETUP_DEMO_COUNTS["suspension_natural_lengths"],
            f"Setup SUSPENSION_NATURAL_LENGTH count mismatch: {len(suspensions)}")
    raised = sorted(name for name, entry in suspensions.items() if entry.get("raised"))
    require(not raised, f"Setup SUSPENSION_NATURAL_LENGTH replays that raise an x87 exception: {raised}")
    precision = setup_precision_summary(values)
    require(precision_counts is None or precision == precision_counts,
            f"Setup values read differently by x87 precision mismatch: {precision}")
    masses = {name: entry["MASS"] for name, entry in values.items() if "MASS" in entry}
    require(len(masses) == SETUP_DEMO_COUNTS["masses"], f"Setup MASS count mismatch: {len(masses)}")
    mass_indices = dict(sorted(Counter(mass["word"]["index"] for mass in masses.values()
                                       if mass["word"]["listed"]).items()))
    mass_unlisted = [{"record": name, "line": mass["line"], "word": mass["word"]["written"]}
                     for name, mass in masses.items() if not mass["word"]["listed"]]
    fields = effective_setup_fields(records)
    resolved = sorted(name for name, entry in fields.items()
                      if all(item["status"] == ZERO_FILLED or item["bits"] is not None
                             for item in entry["handler_fields"]["MASS"]))
    require({"indices": mass_indices, "unlisted": mass_unlisted, "resolved_inheriting": len(resolved)}
            == SETUP_DEMO_MASS, f"Setup MASS words mismatch: indices {mass_indices}, unlisted {mass_unlisted}, "
                                f"resolved inheriting setups {resolved}")
    check_effective_scalars(records, fields, SETUP_FIELD_STORES, "Setup effective field")
    check_effective_setup_handlers(records, fields)
    early = sorted((name, item["tag"]) for name, entry in fields.items() for item in entry["overwritten"])
    require(not early, f"Setup fields declared before INHERIT_TYPE: {early}")
    problems = setup_evidence_problems(evidence, tag_ids)
    require(not problems, "Setup stores lack byte-checked evidence: " + "; ".join(problems))
    problems = setup_dispatch_problems(loader, tag_ids)
    require(not problems, "Setup loader dispatch disagrees with the setup maps: " + "; ".join(problems))
    problems = setup_copy_problems(copy_lines)
    require(not problems, "Setup copy disagrees with SETUP_COPY: " + "; ".join(problems))
    problems = setup_layout_problems(header)
    require(not problems, "Setup stores disagree with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    problems = setup_aerofoil_helper_problems(aerofoil_exports) + setup_aerofoil_tail_problems(copy_lines)
    require(not problems, "AEROFOIL_ANGLES's helpers or the setup copy's tail disagree with their maps: "
            + "; ".join(problems))
    aerofoil = None
    if bodies is not None:
        aerofoil = setup_aerofoil_summary(setup_aerofoil_angles(records, bodies))
        require(aerofoil_counts is None or aerofoil == aerofoil_counts,
                f"Setup AEROFOIL_ANGLES replay mismatch: {aerofoil}")
    return {"setup_records": len(records), "setup_inheritances": len(inherits),
            "setup_mapped_tags": len(SETUP_FIELD_STORES), "setup_mapped_handler_tags": sorted(SETUP_MAPPED_HANDLERS),
            "setup_dispatch_only_tags": sorted(SETUP_DISPATCH_ONLY), "setup_gearing_arrays": gearing,
            "setup_gearing_outside_slots": outside, "setup_gearing_counts_over_byte": over,
            "setup_suspension_natural_lengths": len(suspensions), "setup_masses": len(masses),
            "setup_mass_word_indices": mass_indices, "setup_mass_unlisted_words": mass_unlisted,
            "setup_mass_resolved_inheriting": resolved, "setup_untagged_lines": untagged,
            "setup_precision": precision, "setup_aerofoil_angles": aerofoil}


def demo_database(database, manifest_path=REPO_ROOT / "analysis/demo-file-manifest.json"):
    """True when `database` (read_database()) was parsed from the demo's file: the SHA-256 the committed demo file
    manifest records for its path, as record_compare.is_demo() checks. The replay counts that depend on the demo's own
    values (SETUP_DEMO_PRECISION) or on two files together (SETUP_DEMO_AEROFOIL) are required only then."""
    recorded = {item["path"]: item["sha256"] for item in json.loads(Path(manifest_path).read_text())}
    return recorded.get(database["source"]) == database["sha256"]


def load_known_tags(path=REPO_ROOT / "analysis/tags.json"):
    return {tag["name"] for tag in json.loads(Path(path).read_text())}


def load_tag_ids(path=REPO_ROOT / "analysis/tags.json"):
    return {tag["name"]: tag["id"] for tag in json.loads(Path(path).read_text())}


def load_layout_header(path=REPO_ROOT / "recovered/fr3_database_layouts.h"):
    return Path(path).read_text()


def read_database(game_dir, relative, known_tags, sound_info=False):
    """Read and parse one database; CARDATA.DAT with parse_cars(), BRAKDATA.DAT with parse_brakes(), BODYDATA.DAT
    with parse_bodies() and CARSETUP.DAT with parse_setups()."""
    data = (Path(game_dir) / relative).read_bytes()
    if relative == DATABASES["cars"]:
        records = parse_cars(data, known_tags)
    elif relative == DATABASES["brakes"]:
        records = parse_brakes(data, known_tags)
    elif relative == DATABASES["bodies"]:
        records = parse_bodies(data, known_tags)
    elif relative == DATABASES["setups"]:
        records = parse_setups(data, known_tags)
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
                          body_loader=None, body_helper=None, body_exports=None, setup_loader=None, setup_copy=None,
                          setup_aerofoil=None, setup_ascii_float=None):
    """Check the parsed demo databases against the counts observed in the data.

    evidence is the field-evidence.json site list, tag_ids the analysis/tags.json name-to-ID map, header the
    text of recovered/fr3_database_layouts.h and brake_loader, body_loader, body_helper, setup_loader and setup_copy
    the asm_lines() of load_brake_database.asm, load_body_database.asm, derive_body_dimensions.asm,
    load_setup_database.asm and copy_setup_record.asm, body_exports load_body_list_exports(), setup_aerofoil
    load_setup_aerofoil_exports() and setup_ascii_float load_setup_ascii_float_steps(); by default the committed ones
    are read.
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
    body_database = read_database(game_dir, DATABASES["bodies"], known_tags)
    bodies = body_database["records"]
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
    covered = set(BODY_FIELD_STORES) | set(body_dispatched())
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
    helper_lines = load_body_helper_lines() if body_helper is None else body_helper
    problems = body_dimensions_helper_problems(helper_lines, evidence)
    require(not problems, "The DIMENSIONS helper disagrees with BODY_DIMENSIONS_HELPER: " + "; ".join(problems))
    derived = check_body_dimensions(bodies, helper_lines)
    require(derived == BODY_DEMO_DERIVED_DIMENSIONS, f"Bodies with a derived DIMENSIONS mismatch: {derived}")
    partial = [record["type"] for record in bodies if record["type"] in derived and
               record["fields"]["DIMENSIONS"]["derived_from"] != [item["line"] for item in
                                                                  record["repeated"]["COLLISION_SPHERE"]]]
    require(not partial, "Bodies whose zero DIMENSIONS comes before some of their COLLISION_SPHERE lines: "
            + ", ".join(partial))
    copied = sorted(name for name, entry in body_fields.items() if "derived" in entry["fields"]["DIMENSIONS"])
    require(not copied, "Inheriting bodies whose DIMENSIONS the helper derived: " + ", ".join(copied))
    problems = body_layout_problems(load_layout_header() if header is None else header)
    require(not problems, "Body stores disagree with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    list_counts = body_list_counts(bodies)
    require(list_counts == BODY_DEMO_LIST_COUNTS, f"Body list line counts mismatch: {list_counts}")
    unlisted = unlisted_mass_words(bodies)
    require(not unlisted, "MASS words no BODY_MASS_KINDS entry matches: "
            + ", ".join(f"{word} ({name}, line {line})" for name, line, word in unlisted))
    lists = resolve_body_lists(bodies)
    check_body_mass_sums(bodies, lists)
    problems = body_list_evidence_problems(evidence)
    require(not problems, "Body list elements lack byte-checked evidence: " + "; ".join(problems))
    exports = load_body_list_exports() if body_exports is None else body_exports
    problems = body_list_dispatch_problems(load_body_loader_lines() if body_loader is None else body_loader,
                                           copy_lines=exports["copy"], delimiter_lines=exports["delimiter"],
                                           keeper_exports=exports["keepers"])
    require(not problems, "Body loader disagrees with the list element maps: " + "; ".join(problems))
    problems = body_list_layout_problems(load_layout_header() if header is None else header)
    require(not problems, "Body list elements disagree with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    kinds = Counter(element["stores"][0]["word"] for entry in lists.values() for element in entry["MASS"]["elements"])
    unlisted = unlisted_aerofoil_words(bodies)
    require(not unlisted, "AEROFOIL words no BODY_AEROFOIL_KINDS entry matches: "
            + ", ".join(f"{word} ({name}, line {line})" for name, line, word in unlisted))
    aerofoil_words = Counter(block["declarations"][0]["values"][0] for record in bodies for block in record["aerofoils"])
    require(aerofoil_words == BODY_DEMO_AEROFOIL_WORDS, f"Body AEROFOIL word counts mismatch: {dict(aerofoil_words)}")
    aerofoil_lists = {name: entry["AEROFOIL"] for name, entry in lists.items()}
    check_body_aerofoils(bodies, aerofoil_lists)
    provenance = Counter(entry["provenance"] for entry in aerofoil_lists.values())
    require(provenance == BODY_DEMO_AEROFOIL_PROVENANCE, f"Body AEROFOIL provenance counts mismatch: {dict(provenance)}")
    problems = body_aerofoil_evidence_problems(evidence)
    require(not problems, "Body AEROFOIL element lacks byte-checked evidence: " + "; ".join(problems))
    problems = body_aerofoil_dispatch_problems(load_body_loader_lines() if body_loader is None else body_loader,
                                               copy_lines=exports["copy"], exports=exports["aerofoil"])
    require(not problems, "Body loader disagrees with the AEROFOIL element map: " + "; ".join(problems))
    problems = body_aerofoil_layout_problems(load_layout_header() if header is None else header)
    require(not problems, "Body AEROFOIL element disagrees with recovered/fr3_database_layouts.h: " + "; ".join(problems))
    loader = load_body_loader_lines() if body_loader is None else body_loader
    problems = body_aerofoil_arithmetic_problems(loader, exports["aerofoil"], evidence)
    require(not problems, "The AEROFOIL arithmetic disagrees with BODY_AEROFOIL_ARITHMETIC: " + "; ".join(problems))
    aerofoil_derived = check_body_aerofoil_derived(bodies, aerofoil_lists, loader, exports["aerofoil"])
    require(aerofoil_derived == BODY_DEMO_AEROFOIL_DERIVED, f"Body AEROFOIL derived element counts mismatch: "
            f"{aerofoil_derived}")
    degenerate = sorted({(element["record"], element["line"]) for entry in aerofoil_lists.values()
                         for element in entry["loader_order"] for derived in element["derived"]
                         if "status" in derived})
    require(not degenerate, f"Body AEROFOIL blocks whose derived values are not established: {degenerate}")
    problems = setup_float32_problems(load_setup_ascii_float_steps() if setup_ascii_float is None else setup_ascii_float,
                                      exports["delimiter"], evidence)
    require(not problems, "The ASCII float reader disagrees with SETUP_ASCII_FLOAT_STEPS: " + "; ".join(problems))
    setup_database = read_database(game_dir, DATABASES["setups"], known_tags)
    setups = verify_setups(setup_database["records"], evidence, tag_ids,
                           load_layout_header() if header is None else header,
                           load_setup_loader_lines() if setup_loader is None else setup_loader,
                           load_setup_copy_lines() if setup_copy is None else setup_copy, bodies,
                           setup_aerofoil,
                           SETUP_DEMO_AEROFOIL if demo_database(setup_database) and demo_database(body_database)
                           else None, SETUP_DEMO_PRECISION if demo_database(setup_database) else None)
    # The car references resolve into every database above, bodies and setups included, so they are checked once all
    # have been.
    bases = {tag: BYTE_CHECKED for tag in CAR_REFERENCE_STORES}
    references = resolve_car_references(cars, {"engines": engines, "gearboxes": gearboxes, "tyres": tyres,
                                               "brakes": brakes, "bodies": bodies,
                                               "setups": setup_database["records"]}, bases)
    targets = car_reference_targets(references)
    require(targets == CAR_REFERENCE_TARGETS, f"Car reference target counts mismatch: {targets}")
    inexact = sorted(f"{car} {tag}" for car, entries in references.items() for tag, entry in entries.items()
                     if entry["match"] != "exact")
    require(not inexact, "Car references that match only ignoring case: " + ", ".join(inexact))
    return {**setups, "engine_records": len(engines), "gearbox_records": len(gearboxes), "torque_arrays": len(torque),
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
            "body_inherit_warnings": warnings, "body_overwritten": early,
            "body_list_lines": list_counts, "body_list_tags": sorted(BODY_LIST_ELEMENTS),
            "body_mass_words": dict(sorted(kinds.items())), "body_aerofoil_words": dict(sorted(aerofoil_words.items())),
            "body_aerofoil_provenance": dict(sorted(provenance.items())), "body_derived_dimensions": len(derived),
            "body_aerofoil_derived": {"own": aerofoil_derived[0], "copied": aerofoil_derived[1]}}


def write_databases(game_dir, output, known_tags, stems=tuple(DATABASES), bases=None, bare=()):
    """Parse the text databases under game_dir named by stems (by default all seven) into <output>/<stem>.json;
    return the record count per stem. Stems also in `bare` are written as parsed, without the derived data below.

    cars.json adds `references`, each car's resolve_car_references() against the engine, gearbox, tyre, brake, body
    and setup databases (each parsed once, whether or not stems writes it, and shared with its own JSON), with `bases`,
    by default the basis car_reference_bases() gives on the committed field-evidence.json and tag registry.
    brakes.json adds `effective_fields`, effective_brake_fields() of its records, bodies.json
    effective_body_fields() of its and `lists`, resolve_body_lists() of its, and setups.json `handler_values`,
    setup_handler_values() of its, `effective_fields`, effective_setup_fields() of its, and `aerofoil_angles`,
    setup_aerofoil_angles() of its against the body database (parsed once, whether or not stems writes it).
    """
    require(Path(game_dir).is_dir(), f"Game directory does not exist: {game_dir}")
    require(set(stems) <= set(DATABASES), f"Unknown text databases: {sorted(set(stems) - set(DATABASES))}")
    require(set(bare) <= set(stems), f"Bare text databases not written: {sorted(set(bare) - set(stems))}")
    Path(output).mkdir(parents=True, exist_ok=True)
    counts = {}
    parsed = {}

    def parsed_once(stem):
        if stem not in parsed:
            parsed[stem] = read_database(game_dir, DATABASES[stem], known_tags, stem in SOUND_INFO_DATABASES)
        return parsed[stem]

    def add_derived(stem, database):
        if stem == "cars":
            targets = {name: parsed_once(name)["records"] for name in CAR_REFERENCE_DATABASES}
            database["references"] = resolve_car_references(database["records"], targets, bases)
        if stem == "tyres":
            database["resolved_tables"] = resolve_tyre_tables(database["records"])
            database["table_provenance"] = tyre_table_provenance(database["records"])
            database["effective_scalars"] = effective_scalars(database["records"])
        if stem == "brakes":
            database["effective_fields"] = effective_brake_fields(database["records"])
        if stem == "bodies":
            database["effective_fields"] = effective_body_fields(database["records"])
            database["lists"] = resolve_body_lists(database["records"])
        if stem == "setups":
            database["handler_values"] = setup_handler_values(database["records"])
            database["effective_fields"] = effective_setup_fields(database["records"])
            database["aerofoil_angles"] = setup_aerofoil_angles(database["records"],
                                                                parsed_once("bodies")["records"])
        if stem == "engines":
            database["effective_fields"] = effective_engine_fields(database["records"])
            database["untagged_inherit_consequences"] = untagged_inherit_consequences(database["records"])

    for stem in DATABASES:
        if stem not in stems:
            continue
        database = parsed_once(stem)
        if stem not in bare:
            add_derived(stem, database)
        (Path(output) / f"{stem}.json").write_text(json.dumps(database, indent=2, allow_nan=False) + "\n")
        counts[stem] = len(database["records"])
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("game_dir", type=Path, help="Extracted Program_Executable_Files directory")
    parser.add_argument("--output", type=Path, default=Path("artifacts/text-databases"),
                        help="Directory for engines.json, gearboxes.json, tyres.json, cars.json, brakes.json, "
                             "bodies.json and setups.json")
    parser.add_argument("--tags", type=Path, default=REPO_ROOT / "analysis/tags.json", help="Tag registry JSON")
    args = parser.parse_args()
    for stem, count in write_databases(args.game_dir, args.output, load_known_tags(args.tags)).items():
        print(f"Parsed {count} {stem} from {DATABASES[stem]}")


if __name__ == "__main__":
    main()
