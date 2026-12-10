"""Synthetic text-database parser tests; these use no game data."""
import copy
from collections import Counter
import hashlib
import re
import json
import math
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import text_database
from text_database import (ENGINE_COPY, ENGINE_FIELD_COUNTS, ENGINE_FIELD_STORES, ENGINE_LOADER_SPAN, byte_ranges,
                           check_effective_engine_fields, compare_immediate, effective_engine_fields,
                           engine_field_counts, engine_fields_by_recursion, torque_without_own_max_rpm,
                           untagged_inherit_consequences,
                           engine_evidence_problems, engine_layout_problems, load_layout_header, load_tag_ids,
                           memory_operand, unmapped_engine_tags)
from indigo_evidence import INDIGO_EVIDENCE_SITES, INDIGO_GAPS
from text_database import (APPLIED_UNTAGGED_INHERIT, with_applied_inherits)
from text_database import (GEARBOX_COPY, GEARBOX_FIELD_STORES, GEARBOX_LOADER_SPAN, GEARBOX_RECORD,
                           gearbox_evidence_problems, gearbox_layout_problems, unmapped_gearbox_tags)
from text_database import (BRAKE_COPIED_ONLY, BRAKE_COPY, BRAKE_DISPATCH, BRAKE_FIELD_STORES, BRAKE_LOADER_SPAN,
                           BRAKE_RECORD, BRAKE_TAGS, asm_lines, brake_dispatch_problems, brake_evidence_problems,
                           brake_layout_problems, effective_brake_fields, follow_dispatch, load_brake_loader_lines,
                           parse_brakes, unmapped_brake_tags)
from fractions import Fraction
from text_database import (BODY_AEROFOIL_COPY, BODY_AEROFOIL_ELEMENT, BODY_AEROFOIL_KINDS,
                           BODY_AEROFOIL_FLOAT_CONSTANT, body_aerofoil_dispatch_problems,
                           body_aerofoil_evidence_problems, body_aerofoil_handler_problems,
                           body_aerofoil_helper_problems, body_aerofoil_kind, body_aerofoil_layout_problems,
                           body_aerofoils_by_recursion, check_body_aerofoils, resolve_body_aerofoils,
                           unlisted_aerofoil_words)
from text_database import (BODY_AEROFOIL_ARITHMETIC, X87Arithmetic, body_aerofoil_arithmetic_problems,
                           body_aerofoil_arithmetic_program, body_aerofoil_derived, body_aerofoil_formulas,
                           body_aerofoil_positions, check_body_aerofoil_derived, derive_body_aerofoil,
                           load_body_aerofoil_exports, run_body_aerofoil, run_body_aerofoil_arithmetic)
from text_database import (BODY_DEMO_DERIVED_DIMENSIONS, BODY_DIMENSIONS_HELPER, X87_PRECISIONS,
                           body_dimensions_helper_problems, body_dimensions_program, body_dimensions_spheres,
                           check_body_dimensions, derive_body_dimensions, run_body_dimensions_helper)
from text_database import (BODY_COPY, BODY_DEMO_TAGS, BODY_DISPATCH, BODY_FIELD_STORES,
                           BODY_LIST_ELEMENTS, BODY_MASS_KINDS, BODY_MASS_SUM, body_list_dispatch_problems,
                           body_list_evidence_problems, body_list_layout_problems, body_mass_kind,
                           check_body_mass_sums, element_keeper_problems, load_body_list_exports,
                           resolve_body_lists,
                           BODY_LOADER_SPAN, BODY_RECORD, body_copy_kinds, body_dispatch_problems,
                           body_evidence_problems, body_layout_problems, body_operand, body_value_count,
                           check_effective_body_fields, effective_body_fields, load_body_helper_lines,
                           load_body_loader_lines, parse_bodies, unmapped_body_tags)
from text_database import (SETUP_COPY, SETUP_DEMO_INHERITS, SETUP_DEMO_TAGS, SETUP_DISPATCH,
                           SETUP_DISPATCH_ONLY, SETUP_FIELD_STORES, SETUP_GEARING_SLOTS, SETUP_MAPPED_HANDLERS,
                           SETUP_RECORD, X87SetupNames, check_effective_setup_handlers,
                           decode_setup_move, decode_setup_x87, effective_setup_fields, load_setup_copy_lines,
                           load_setup_loader_lines, parse_setups, run_setup_moves, run_setup_x87, setup_copy_problems,
                           setup_dispatch_problems, setup_evidence_problems, setup_gearing_writes,
                           setup_handler_fields_by_recursion, setup_handler_values, setup_layout_problems,
                           setup_mass_writes, setup_reader_type_problems, setup_suspension_writes, setup_value_counts,
                           unmapped_setup_tags)
from text_database import (BYTE_CHECKED, CAR_LOOKUPS, CAR_RECORD, CAR_REFERENCE_STORES, CAR_REFERENCE_TARGETS,
                           DECLARED, LOOKUP_SHAPE, BODY_LOOKUP_SHAPE, car_evidence_problems, car_reference_bases,
                           car_reference_targets, conditional_jump, lookup_compared_offset, parse_cars,
                           resolve_car_references, selected_ids)
from text_database import (GEARBOX_TAGS, MAX_TEXT_BYTES, RESOLVED_TYRE_TABLES, SCALAR_COPY_CALL, SCALAR_COPY_OFFSETS,
                           SCALAR_COPY_SPAN, SOUND_INFO_COUNTS, TYRE_SCALAR_COUNTS, TYRE_SCALAR_STORES,
                           TYRE_TABLE_ACCESSORS, TYRE_TABLE_SOURCES, TYRE_TABLES, UNMAPPED, ZERO_FILLED,
                           TextDatabaseError, check_effective_scalars, check_table_provenance, effective_scalars,
                           load_field_evidence, parse, read_database, resolve_tyre_tables, scalar_counts,
                           scalar_evidence_problems, scalars_by_recursion, sources_in_file_order, table_sources,
                           tyre_table_provenance, verify_text_databases)

# Only the disassembly tests need capstone, and extract_selected also imports pefile.
try:
    import capstone
    from extract_selected import DATA_EVIDENCE, EVIDENCE, ROUTINES, evidence_sites
except ImportError:
    capstone = None

TAGS = {"CAPACITY", "LOCATION_TYPE", "INHERIT_TYPE", "TORQUE_ARRAY", "MAX_RPM", "ENGINE_BRAKING", *GEARBOX_TAGS,
        *ENGINE_FIELD_STORES,
        *TYRE_SCALAR_STORES, "SOUND_INFO", "START_RPM", *TYRE_TABLES,
        "CAR_TYPE", *CAR_REFERENCE_STORES, "CAR_PERFORMANCE", "VALID_LIVERY", "CAR_MODEL_YEAR", "CAR_BODY_TYPE",
        *BRAKE_TAGS, "BRAKE_PAD_FRICTION", *BODY_FIELD_STORES, BODY_AEROFOIL_ELEMENT["tag"],
        *BODY_LIST_ELEMENTS, "POSITION", *SETUP_FIELD_STORES, *SETUP_MAPPED_HANDLERS, *SETUP_DISPATCH_ONLY}
VALID = """//////////////////////
// Banner comment
//////////////////////

:TYPE BASE
:LOCATION_TYPE FRONT
:CAPACITY 6.0
//:ENGINE_BRAKING 0.5
:ENGINE_BRAKING 3   // trailing comment
:MAX_RPM\t7000.00\t\t
:TORQUE_ARRAY\t\t
\t0.0 177.1
\t1000.0\t209.0

\t2000.0 227.7
\t
:TYPE CHILD
:INHERIT_TYPE BASE
:CAPACITY -1.5
:END\t\t
// trailer
"""


class ParseValidTests(unittest.TestCase):
    def check(self, records):
        self.assertEqual([record["type"] for record in records], ["BASE", "CHILD"])
        base, child = records
        self.assertEqual(base["line"], 5)
        self.assertEqual(base["fields"]["LOCATION_TYPE"]["values"], ["FRONT"])
        self.assertEqual(base["fields"]["CAPACITY"]["values"], [6.0])
        self.assertEqual(base["fields"]["ENGINE_BRAKING"], {"line": 9, "values": [3], "rows": []})
        self.assertIsInstance(base["fields"]["ENGINE_BRAKING"]["values"][0], int)
        self.assertEqual(base["fields"]["MAX_RPM"]["values"], [7000.0])
        self.assertEqual(base["fields"]["TORQUE_ARRAY"],
                         {"line": 11, "values": [], "rows": [[0.0, 177.1], [1000.0, 209.0], [2000.0, 227.7]]})
        self.assertEqual(child["fields"]["INHERIT_TYPE"]["values"], ["BASE"])
        self.assertEqual(child["fields"]["CAPACITY"]["values"], [-1.5])
        self.assertEqual(base["untagged"], [])

    def test_lf(self):
        self.check(parse(VALID, TAGS))

    def test_crlf_bytes(self):
        self.check(parse(VALID.replace("\n", "\r\n").encode("ascii"), TAGS))

    def test_commented_out_tag_is_ignored(self):
        records = parse(":TYPE A\n//:CAPACITY 1\n:CAPACITY 2\n:END\n", TAGS)
        self.assertEqual(records[0]["fields"]["CAPACITY"]["values"], [2])

    def test_multiple_inline_values(self):
        records = parse(":TYPE A\n:CAPACITY 1 2.5 FRONT\n:END", TAGS)
        self.assertEqual(records[0]["fields"]["CAPACITY"]["values"], [1, 2.5, "FRONT"])

    def test_tag_written_without_colon_is_kept_unapplied(self):
        records = parse(":TYPE A\n:TYPE B\nINHERIT_TYPE A \n:CAPACITY 1\n:END\n", TAGS)
        self.assertNotIn("INHERIT_TYPE", records[1]["fields"])
        self.assertEqual(records[1]["untagged"], [{"line": 3, "tokens": ["INHERIT_TYPE", "A"]}])

    def test_name_of_nineteen_bytes(self):
        self.assertEqual(parse(":TYPE " + "N" * 19 + "\n:END\n", TAGS)[0]["type"], "N" * 19)


class ParseRejectTests(unittest.TestCase):
    def reject(self, text, line, fragment):
        with self.assertRaises(TextDatabaseError) as caught:
            parse(text, TAGS)
        self.assertEqual(caught.exception.line, line)
        self.assertIn(fragment, str(caught.exception))
        if line:
            self.assertIn(f"line {line}:", str(caught.exception))

    def test_non_ascii_bytes(self):
        self.reject(":TYPE A\n:CAPACITY 1 // caf\xc3\xa9\n:END\n".encode("latin-1"), 2, "non-ASCII")

    def test_non_ascii_text(self):
        self.reject(":TYPE A\n:END // café\n", 2, "non-ASCII")

    def test_control_character(self):
        self.reject(":TYPE A\n:CAPACITY\x001\n:END\n", 2, "control character")

    def test_bare_carriage_return(self):
        self.reject(":TYPE A\r:END\n", 1, "control character")

    def test_oversized_input(self):
        self.reject(b" " * (MAX_TEXT_BYTES + 1), None, "exceeds")
        self.reject(" " * (MAX_TEXT_BYTES + 1), None, "exceeds")

    def test_tag_before_first_type(self):
        self.reject("// banner\n:CAPACITY 1\n:TYPE A\n:END\n", 2, "before the first :TYPE")

    def test_row_before_first_type(self):
        self.reject("1.0 2.0\n:TYPE A\n:END\n", 1, "before the first :TYPE")

    def test_unknown_tag(self):
        self.reject(":TYPE A\n:NOT_A_TAG 1\n:END\n", 2, "unknown tag")

    def test_duplicate_record_name(self):
        self.reject(":TYPE A\n:TYPE B\n:TYPE A\n:END\n", 3, "duplicate record name")

    def test_name_of_twenty_bytes(self):
        self.reject(":TYPE " + "N" * 20 + "\n:END\n", 1, "char[20]")

    def test_type_without_exactly_one_name(self):
        self.reject(":TYPE\n:END\n", 1, "exactly one name")
        self.reject(":TYPE A B\n:END\n", 1, "exactly one name")

    def test_name_with_punctuation(self):
        self.reject(":TYPE A-B\n:END\n", 1, "characters other than")

    def test_name_may_start_with_digit(self):
        self.assertEqual(parse(":TYPE 46_CONVERTIBLE\n:END\n", TAGS)[0]["type"], "46_CONVERTIBLE")

    def test_inherit_missing_record(self):
        self.reject(":TYPE A\n:INHERIT_TYPE NOWHERE\n:END\n", 2, "not an earlier record")

    def test_inherit_later_record(self):
        self.reject(":TYPE A\n:INHERIT_TYPE B\n:TYPE B\n:END\n", 2, "not an earlier record")

    def test_inherit_self(self):
        self.reject(":TYPE A\n:INHERIT_TYPE A\n:END\n", 2, "not an earlier record")

    def test_inherit_without_exactly_one_name(self):
        self.reject(":TYPE A\n:TYPE B\n:INHERIT_TYPE A A\n:END\n", 3, "exactly one name")

    def test_duplicate_tag_in_record(self):
        self.reject(":TYPE A\n:CAPACITY 1\n\n:CAPACITY 2\n:END\n", 4, "duplicate tag")

    def test_same_tag_in_two_records_is_allowed(self):
        self.assertEqual(len(parse(":TYPE A\n:CAPACITY 1\n:TYPE B\n:CAPACITY 2\n:END\n", TAGS)), 2)

    def test_row_with_no_open_tag(self):
        self.reject(":TYPE A\n:CAPACITY 1\n2.0 3.0\n:END\n", 3, "no open tag")

    def test_row_directly_after_type(self):
        self.reject(":TYPE A\n2.0 3.0\n:END\n", 2, "no open tag")

    def test_unknown_word_without_colon(self):
        self.reject(":TYPE A\nNOT_A_TAG 1\n:END\n", 2, "no open tag")

    def test_missing_end(self):
        self.reject(":TYPE A\n:CAPACITY 1\n\n", 4, "missing :END")

    def test_end_with_values(self):
        self.reject(":TYPE A\n:END 1\n", 2, ":END takes no values")

    def test_content_after_end(self):
        self.reject(":TYPE A\n:END\n// fine\n:TYPE B\n", 4, "after :END on line 2")

    def test_second_end(self):
        self.reject(":TYPE A\n:END\n:END\n", 3, "after :END")

    def test_unparsable_row(self):
        self.reject(":TYPE A\n:TORQUE_ARRAY\n0.0 1.0\n1.0 FAST\n:END\n", 4, "unparsable number")

    def test_ragged_rows(self):
        self.reject(":TYPE A\n:TORQUE_ARRAY\n0.0 1.0\n1.0 2.0 3.0\n:END\n", 4, "3 columns, block has 2")

    def test_open_tag_without_rows(self):
        self.reject(":TYPE A\n:TORQUE_ARRAY\n:CAPACITY 1\n:END\n", 2, "neither values nor rows")
        self.reject(":TYPE A\n:TORQUE_ARRAY\n\n:END\n", 2, "neither values nor rows")

    def test_decimal_overflowing_to_infinity(self):
        self.reject(":TYPE A\n:CAPACITY " + "9" * 400 + ".0\n:END\n", 2, "unparsable number")
        self.reject(":TYPE A\n:TORQUE_ARRAY\n0.0 -" + "9" * 400 + ".0\n:END\n", 3, "unparsable number")

    def test_integer_beyond_digit_limit(self):
        self.reject(":TYPE A\n:CAPACITY " + "9" * 5000 + "\n:END\n", 2, "unparsable number")

    def test_unparsable_value(self):
        self.reject(":TYPE A\n:CAPACITY 1,5\n:END\n", 2, "unparsable value")

    def test_empty_tag_name(self):
        self.reject(":TYPE A\n: 1\n:END\n", 2, "unknown tag")


TYRES = """// Default tyres
:TYPE DEFAULT_ROAD
:RADIUS \t0.1
:CAMBER_THRUST\t\t
\t0  0.0000
\t1\t0.16900

:SOUND_INFO\t\t\t
\t:TYPE TYRE_SAMPLE_TYPE_SQUEAK\t\t
\t:VALUE 2\t\t
\t\t0\t0.00

\t\t1\t0.30   // comment
\t:START_RPM\t0.00\t
\t:SOUND_INFO\t\t
:TYPE TYRE_SAMPLE_TYPE_SQUEAL
:VALUE 1
0 0.80
:START_RPM 1500
:TYPE CHILD
:INHERIT_TYPE DEFAULT_ROAD
:SOUND_INFO
:TYPE TYRE_SAMPLE_TYPE_SQUEAK
:VALUE 1
0 0.5
:START_RPM 0.0
:RADIUS 0.2
:END
"""
SOUND = ":SOUND_INFO\n:TYPE S\n:VALUE 2\n0 0.0\n1 0.5\n:START_RPM 0.0\n"


class ParseSoundInfoTests(unittest.TestCase):
    def reject(self, text, line, fragment):
        with self.assertRaises(TextDatabaseError) as caught:
            parse(text, TAGS, sound_info=True)
        self.assertEqual(caught.exception.line, line)
        self.assertIn(fragment, str(caught.exception))

    def test_nested_entries(self):
        road, child = parse(TYRES.replace("\n", "\r\n").encode("ascii"), TAGS, sound_info=True)
        self.assertEqual(road["sound_info"], [
            {"line": 8, "type": "TYRE_SAMPLE_TYPE_SQUEAK", "value_count": 2, "rows": [[0, 0.0], [1, 0.3]], "start_rpm": 0.0},
            {"line": 15, "type": "TYRE_SAMPLE_TYPE_SQUEAL", "value_count": 1, "rows": [[0, 0.8]], "start_rpm": 1500}])
        self.assertEqual(road["fields"]["CAMBER_THRUST"]["rows"], [[0, 0.0], [1, 0.169]])
        self.assertNotIn("SOUND_INFO", road["fields"])
        self.assertEqual(child["fields"]["INHERIT_TYPE"]["values"], ["DEFAULT_ROAD"])
        self.assertEqual(child["fields"]["RADIUS"]["values"], [0.2])
        self.assertEqual([entry["type"] for entry in child["sound_info"]], ["TYRE_SAMPLE_TYPE_SQUEAK"])

    def test_record_without_entries(self):
        self.assertEqual(parse(":TYPE A\n:RADIUS 1\n:END\n", TAGS, sound_info=True)[0]["sound_info"], [])

    def test_flat_databases_ignore_the_nesting(self):
        records = parse(":TYPE A\n:START_RPM 1\n:END\n", TAGS)
        self.assertEqual(records[0]["fields"]["START_RPM"]["values"], [1])
        self.assertNotIn("sound_info", records[0])
        with self.assertRaisesRegex(TextDatabaseError, "unknown tag 'VALUE'"):
            parse(":TYPE A\n:VALUE 1\n:END\n", TAGS)

    def test_value_outside_entry(self):
        self.reject(":TYPE A\n:VALUE 1\n0 0.0\n:END\n", 2, ":VALUE outside a :SOUND_INFO entry")

    def test_sub_entry_type_outside_entry(self):
        # Without :SOUND_INFO, :TYPE starts a record, so its :VALUE is outside any entry.
        self.reject(":TYPE A\n:TYPE S\n:VALUE 1\n0 0.0\n:START_RPM 0\n:END\n", 3, ":VALUE outside")
        self.reject(":TYPE A\n:TYPE TYRE_SAMPLE_TYPE_SQUEAK\n:VALUE 1\n:END\n", 2, "char[20]")

    def test_start_rpm_outside_entry(self):
        self.reject(":TYPE A\n:START_RPM 0\n:END\n", 2, ":START_RPM outside a :SOUND_INFO entry")

    def test_fewer_rows_than_value(self):
        self.reject(":TYPE A\n" + SOUND.replace("1 0.5\n", "") + ":END\n", 6, "has 1 rows, :VALUE says 2")

    def test_more_rows_than_value(self):
        self.reject(":TYPE A\n" + SOUND.replace("1 0.5\n", "1 0.5\n2 0.5\n") + ":END\n", 7, "beyond its :VALUE 2")

    def test_missing_start_rpm(self):
        self.reject(":TYPE A\n" + SOUND.replace(":START_RPM 0.0\n", "") + SOUND + ":END\n", 7, "expects :START_RPM here")
        self.reject(":TYPE A\n" + SOUND.replace(":START_RPM 0.0\n", ":END\n"), 7, "expects :START_RPM here, not :END")

    def test_duplicate_start_rpm(self):
        self.reject(":TYPE A\n" + SOUND + "\n:START_RPM 1.0\n:END\n", 9, "duplicate :START_RPM")

    def test_unregistered_tag(self):
        self.reject(":TYPE A\n:NOT_A_TAG 1\n:END\n", 2, "unknown tag")
        self.reject(":TYPE A\n" + SOUND.replace(":VALUE", ":NOT_A_TAG") + ":END\n", 4, "expects :VALUE here, not :NOT_A_TAG")

    def test_record_name_of_twenty_bytes(self):
        self.reject(":TYPE " + "N" * 20 + "\n:END\n", 1, "char[20]")

    def test_content_after_end(self):
        self.reject(":TYPE A\n" + SOUND + ":END\n" + SOUND, 9, "after :END on line 8")

    def test_truncated_inside_entry(self):
        self.reject(":TYPE A\n" + SOUND.split(":START_RPM")[0], 7, "file ends inside the :SOUND_INFO entry from line 2")
        self.reject(":TYPE A\n:SOUND_INFO\n", 3, "file ends inside the :SOUND_INFO entry from line 2")

    def test_entry_order(self):
        self.reject(":TYPE A\n:SOUND_INFO\n:VALUE 1\n:END\n", 3, "expects :TYPE here, not :VALUE")
        self.reject(":TYPE A\n:SOUND_INFO\n:TYPE S\n:TYPE T\n:END\n", 4, "expects :VALUE here, not :TYPE")
        self.reject(":TYPE A\n:SOUND_INFO\n:TYPE S\n0 0.0\n:END\n", 4, "before :VALUE")

    def test_entry_values(self):
        self.reject(":TYPE A\n:SOUND_INFO 1\n:END\n", 2, ":SOUND_INFO takes no inline values")
        self.reject(":TYPE A\n" + SOUND.replace(":TYPE S", ":TYPE S T") + ":END\n", 3, "exactly one value")
        self.reject(":TYPE A\n" + SOUND.replace(":TYPE S", ":TYPE 5") + ":END\n", 3, "unparsable sample type")
        self.reject(":TYPE A\n" + SOUND.replace(":VALUE 2", ":VALUE 0") + ":END\n", 4, "positive integer")
        self.reject(":TYPE A\n" + SOUND.replace(":VALUE 2", ":VALUE 2.0") + ":END\n", 4, "positive integer")
        self.reject(":TYPE A\n" + SOUND.replace(":START_RPM 0.0", ":START_RPM FAST") + ":END\n", 7, "unparsable number")
        self.reject(":TYPE A\n" + SOUND.replace(":START_RPM 0.0", ":START_RPM") + ":END\n", 7, "exactly one value")

    def test_row_shape(self):
        self.reject(":TYPE A\n" + SOUND.replace("1 0.5", "1 0.5 2") + ":END\n", 6, "needs an index and a value")
        self.reject(":TYPE A\n" + SOUND.replace("1 0.5", "1 LOUD") + ":END\n", 6, "unparsable number")

    def test_duplicate_sample_type(self):
        self.reject(":TYPE A\n" + SOUND + SOUND + ":END\n", 9, "duplicate sample type 'S'")
        self.assertEqual(len(parse(":TYPE A\n" + SOUND + ":TYPE B\n" + SOUND + ":END\n", TAGS, sound_info=True)), 2)


def tyre_record(name, inherit=None, tables=(), sound=False):
    lines = [f":TYPE {name}"] + ([f":INHERIT_TYPE {inherit}"] if inherit else [])
    for table in tables:
        lines += [f":{table}", "0 1.0"]
    return "\n".join(lines + ([SOUND.rstrip("\n")] if sound else [])) + "\n"


def resolve(*records):
    return resolve_tyre_tables(parse("".join(records) + ":END\n", TAGS, sound_info=True))


ALL = {"tables": TYRE_TABLES, "sound": True}


class ResolveTyreTablesTests(unittest.TestCase):
    def test_local_tables_resolve_to_the_record(self):
        self.assertEqual(resolve(tyre_record("ROOT", **ALL)),
                         {"ROOT": dict.fromkeys([*TYRE_TABLES, "sound_info"], "ROOT")})

    def test_single_level_inheritance(self):
        resolved = resolve(tyre_record("ROOT", **ALL), tyre_record("CHILD", "ROOT"))
        self.assertEqual(resolved["CHILD"], dict.fromkeys([*TYRE_TABLES, "sound_info"], "ROOT"))

    def test_multi_level_inheritance(self):
        resolved = resolve(tyre_record("ROOT", **ALL), tyre_record("A", "ROOT"), tyre_record("B", "A"),
                           tyre_record("C", "B"))
        self.assertEqual(resolved["C"], dict.fromkeys([*TYRE_TABLES, "sound_info"], "ROOT"))

    def test_tables_resolve_to_different_ancestors(self):
        resolved = resolve(tyre_record("ROOT", tables=["LONGITUDINAL_COMBINED_VALUES", "LATERAL_COMBINED_VALUES",
                                                       "VERTICAL_LOAD", "CAMBER_THRUST"], sound=True),
                           tyre_record("MID", "ROOT", ["VERTICAL_LOAD"], sound=True),
                           tyre_record("LEAF", "MID", ["CAMBER_THRUST"]))
        self.assertEqual(resolved["LEAF"], {"LONGITUDINAL_COMBINED_VALUES": "ROOT", "LATERAL_COMBINED_VALUES": "ROOT",
                                            "VERTICAL_LOAD": "MID", "CAMBER_THRUST": "LEAF", "sound_info": "MID"})
        self.assertEqual(resolved["MID"]["CAMBER_THRUST"], "ROOT")
        self.assertEqual(table_sources(resolved)["VERTICAL_LOAD"], {"ROOT": 1, "MID": 2})

    def test_missing_table_at_chain_end(self):
        text = tyre_record("ROOT", tables=["VERTICAL_LOAD"]) + tyre_record("CHILD", "ROOT", ["CAMBER_THRUST"])
        with self.assertRaises(TextDatabaseError) as caught:
            resolve(text)
        self.assertEqual(caught.exception.line, 1)
        self.assertIn("tyre 'ROOT' has no LONGITUDINAL_COMBINED_VALUES table", str(caught.exception))
        self.assertIn("chain ends at 'ROOT'", str(caught.exception))

    def test_missing_sound_info_names_the_child(self):
        records = parse(tyre_record("ROOT", tables=TYRE_TABLES) + tyre_record("CHILD", "ROOT") + ":END\n", TAGS,
                        sound_info=True)
        with self.assertRaisesRegex(TextDatabaseError, "tyre 'ROOT' has no sound_info table"):
            resolve_tyre_tables(records)
        with self.assertRaisesRegex(TextDatabaseError, "tyre 'CHILD' has no sound_info table, .* ends at 'ROOT'"):
            resolve_tyre_tables(records[1:] + records[:1])

    def test_records_are_not_mutated(self):
        records = parse(tyre_record("ROOT", **ALL) + tyre_record("CHILD", "ROOT") + ":END\n", TAGS, sound_info=True)
        before = copy.deepcopy(records)
        resolve_tyre_tables(records)
        self.assertEqual(records, before)

    def test_defensive_bounds(self):
        records = parse(tyre_record("A", "") + tyre_record("B", "A") + ":END\n", TAGS, sound_info=True)
        records[0]["fields"]["INHERIT_TYPE"] = {"line": 1, "values": ["B"], "rows": []}
        with self.assertRaisesRegex(TextDatabaseError, "chain of tyre 'A' does not end within 2 records"):
            resolve_tyre_tables(records)
        records[0]["fields"]["INHERIT_TYPE"]["values"] = ["MISSING"]
        with self.assertRaisesRegex(TextDatabaseError, "'A' inherits unknown record 'MISSING'"):
            resolve_tyre_tables(records)


def parse_tyres(*records):
    return parse("".join(records) + ":END\n", TAGS, sound_info=True)


def provenance_paths(provenance, name):
    return {table: entry["path"] for table, entry in provenance[name].items()}


# ROOT declares its tables on lines 2, 4, 6 and 8 and its :SOUND_INFO on line 10.
ROOT_LINES = {"LONGITUDINAL_COMBINED_VALUES": 2, "LATERAL_COMBINED_VALUES": 4, "VERTICAL_LOAD": 6,
              "CAMBER_THRUST": 8, "sound_info": 10}


class TyreTableProvenanceTests(unittest.TestCase):
    def test_local_tables(self):
        provenance = tyre_table_provenance(parse_tyres(tyre_record("ROOT", **ALL)))
        self.assertEqual(provenance["ROOT"], {
            table: {"source": "ROOT", "path": ["ROOT"], "source_line": ROOT_LINES[table], **TYRE_TABLE_ACCESSORS[table]}
            for table in RESOLVED_TYRE_TABLES})

    def test_one_hop(self):
        provenance = tyre_table_provenance(parse_tyres(tyre_record("ROOT", **ALL), tyre_record("CHILD", "ROOT")))
        self.assertEqual(provenance_paths(provenance, "CHILD"), dict.fromkeys(RESOLVED_TYRE_TABLES, ["CHILD", "ROOT"]))
        self.assertEqual({table: entry["source_line"] for table, entry in provenance["CHILD"].items()}, ROOT_LINES)

    def test_multi_hop(self):
        provenance = tyre_table_provenance(parse_tyres(tyre_record("ROOT", **ALL), tyre_record("A", "ROOT"),
                                                       tyre_record("B", "A"), tyre_record("C", "B")))
        self.assertEqual(provenance_paths(provenance, "C"), dict.fromkeys(RESOLVED_TYRE_TABLES, ["C", "B", "A", "ROOT"]))
        self.assertEqual(provenance["C"]["VERTICAL_LOAD"]["source_line"], 6)

    def test_tables_from_different_ancestors(self):
        records = parse_tyres(tyre_record("ROOT", **ALL), tyre_record("MID", "ROOT", ["VERTICAL_LOAD"], sound=True),
                              tyre_record("LEAF", "MID", ["CAMBER_THRUST"]))
        provenance = tyre_table_provenance(records)
        self.assertEqual(provenance_paths(provenance, "LEAF"), {
            "LONGITUDINAL_COMBINED_VALUES": ["LEAF", "MID", "ROOT"], "LATERAL_COMBINED_VALUES": ["LEAF", "MID", "ROOT"],
            "VERTICAL_LOAD": ["LEAF", "MID"], "CAMBER_THRUST": ["LEAF"], "sound_info": ["LEAF", "MID"]})
        self.assertEqual({table: entry["source_line"] for table, entry in provenance["LEAF"].items()},
                         {"LONGITUDINAL_COMBINED_VALUES": 2, "LATERAL_COMBINED_VALUES": 4, "VERTICAL_LOAD": 18,
                          "CAMBER_THRUST": 28, "sound_info": 20})
        resolved = resolve_tyre_tables(records)
        self.assertEqual({name: {table: entry["source"] for table, entry in tables.items()}
                          for name, tables in provenance.items()}, resolved)
        check_table_provenance(records, provenance)

    def test_sound_info_line_is_the_first_entry(self):
        sound = SOUND + SOUND.replace(":TYPE S", ":TYPE T")
        records = parse_tyres(tyre_record("ROOT", tables=TYRE_TABLES) + "\n// gap\n" + sound,
                              tyre_record("CHILD", "ROOT"))
        self.assertEqual([entry["line"] for entry in records[0]["sound_info"]], [12, 18])
        self.assertEqual(tyre_table_provenance(records)["CHILD"]["sound_info"]["source_line"], 12)

    def test_sources_in_file_order_match_resolve_tyre_tables(self):
        records = parse_tyres(tyre_record("ROOT", **ALL), tyre_record("A", "ROOT"),
                              tyre_record("B", "A", ["VERTICAL_LOAD"]), tyre_record("C", "B"))
        self.assertEqual(sources_in_file_order(records), resolve_tyre_tables(records))
        self.assertEqual(sources_in_file_order(records)["C"]["VERTICAL_LOAD"], "B")

    def test_errors_match_resolve_tyre_tables(self):
        records = parse(tyre_record("ROOT", tables=TYRE_TABLES) + tyre_record("CHILD", "ROOT") + ":END\n", TAGS,
                        sound_info=True)
        with self.assertRaisesRegex(TextDatabaseError, "tyre 'ROOT' has no sound_info table"):
            tyre_table_provenance(records)

    def test_records_are_not_mutated(self):
        records = parse_tyres(tyre_record("ROOT", **ALL), tyre_record("CHILD", "ROOT"))
        before = copy.deepcopy(records)
        tyre_table_provenance(records)
        effective_scalars(records)
        scalars_by_recursion(records)
        self.assertEqual(records, before)


class CheckTableProvenanceTests(unittest.TestCase):
    def setUp(self):
        self.records = parse_tyres(tyre_record("ROOT", **ALL), tyre_record("MID", "ROOT", ["VERTICAL_LOAD"]),
                                   tyre_record("LEAF", "MID"))
        self.provenance = tyre_table_provenance(self.records)

    def reject(self, fragment, edit):
        provenance = copy.deepcopy(self.provenance)
        edit(provenance)
        with self.assertRaisesRegex(ValueError, fragment):
            check_table_provenance(self.records, provenance)

    def test_valid(self):
        check_table_provenance(self.records, self.provenance)

    def test_path_must_start_at_its_record(self):
        self.reject("does not start at its record",
                    lambda p: p["LEAF"]["VERTICAL_LOAD"].update(path=["MID"], source="MID"))

    def test_hops_must_follow_inherit_type(self):
        self.reject("hop LEAF -> ROOT does not follow INHERIT_TYPE",
                    lambda p: p["LEAF"]["LATERAL_COMBINED_VALUES"].update(path=["LEAF", "ROOT"]))

    def test_path_must_not_skip_a_local_table(self):
        self.reject("hop MID -> ROOT does not follow INHERIT_TYPE", lambda p: p["LEAF"]["VERTICAL_LOAD"].update(
            path=["LEAF", "MID", "ROOT"], source="ROOT", source_line=6))

    def test_source_must_declare_the_table_on_source_line(self):
        self.reject("does not declare the table on source_line",
                    lambda p: p["LEAF"]["VERTICAL_LOAD"].update(source_line=6))
        self.reject("does not declare the table on source_line",
                    lambda p: p["LEAF"]["CAMBER_THRUST"].update(path=["LEAF", "MID"], source="MID"))

    def test_source_must_be_the_path_end(self):
        self.reject("source is not the path end", lambda p: p["LEAF"]["VERTICAL_LOAD"].update(source="ROOT"))

    def test_accessor_must_match(self):
        self.reject("accessor mismatch", lambda p: p["MID"]["sound_info"].update(record_offset="0x50"))

    def test_every_record_and_table(self):
        self.reject("record set mismatch", lambda p: p.pop("MID"))
        self.reject("table set mismatch", lambda p: p["MID"].pop("sound_info"))


def offsets(tag):
    return list(TYRE_SCALAR_STORES[tag]["offsets"])


def declared(tag, source, line, values, path):
    status = "declared" if path == [source] else "inherited"
    return {"status": status, "values": values, "source": source, "source_line": line, "path": path,
            "offsets": offsets(tag)}


class EffectiveScalarsTests(unittest.TestCase):
    def fields(self, records, name):
        effective = effective_scalars(records)
        # Every case also checks the independent derivation agrees with the file-order replay.
        check_effective_scalars(records, effective)
        return effective[name]["fields"]

    def test_declaration_before_inherit_type_is_overwritten_by_the_parent(self):
        records = parse_tyres(":TYPE ROOT\n:WIDTH 0.2\n", ":TYPE CHILD\n:WIDTH 0.9\n:RADIUS 0.4\n:INHERIT_TYPE ROOT\n")
        entry = effective_scalars(records)["CHILD"]
        self.assertEqual(entry["fields"]["WIDTH"], declared("WIDTH", "ROOT", 2, [0.2], ["CHILD", "ROOT"]))
        # ROOT never declares RADIUS, so the copy overwrites CHILD's with ROOT's zero.
        self.assertEqual(entry["fields"]["RADIUS"], {"status": ZERO_FILLED, "path": ["CHILD", "ROOT"],
                                                     "offsets": ["0x28", "0x3c"]})
        self.assertEqual(entry["overwritten"], [{"tag": "WIDTH", "line": 4, "values": [0.9]},
                                                {"tag": "RADIUS", "line": 5, "values": [0.4]}])
        check_effective_scalars(records, effective_scalars(records))

    def test_declaration_after_inherit_type_overrides_the_parent(self):
        records = parse_tyres(":TYPE ROOT\n:MASS 30\n:WIDTH 0.2\n", ":TYPE CHILD\n:INHERIT_TYPE ROOT\n:MASS 45.0\n")
        fields = self.fields(records, "CHILD")
        self.assertEqual(fields["MASS"], declared("MASS", "CHILD", 6, [45.0], ["CHILD"]))
        self.assertEqual(fields["WIDTH"], declared("WIDTH", "ROOT", 3, [0.2], ["CHILD", "ROOT"]))
        self.assertEqual(effective_scalars(records)["CHILD"]["overwritten"], [])

    def test_multi_level_chain(self):
        records = parse_tyres(":TYPE ROOT\n:RADIUS 0.3\n:WIDTH 0.2\n", ":TYPE MID\n:INHERIT_TYPE ROOT\n:WIDTH 0.25\n",
                              ":TYPE LEAF\n:INHERIT_TYPE MID\n:ROAD_MAGIC_GRIP_NUMBER 37.4\n")
        fields = self.fields(records, "LEAF")
        self.assertEqual(fields["RADIUS"], declared("RADIUS", "ROOT", 2, [0.3], ["LEAF", "MID", "ROOT"]))
        self.assertEqual(fields["WIDTH"], declared("WIDTH", "MID", 6, [0.25], ["LEAF", "MID"]))
        self.assertEqual(fields["ROAD_MAGIC_GRIP_NUMBER"],
                         declared("ROAD_MAGIC_GRIP_NUMBER", "LEAF", 9, [37.4], ["LEAF"]))

    def test_a_parent_declaration_the_copy_overwrote_is_not_inherited(self):
        records = parse_tyres(":TYPE ROOT\n", ":TYPE MID\n:RADIUS 0.5\n:INHERIT_TYPE ROOT\n",
                              ":TYPE LEAF\n:INHERIT_TYPE MID\n")
        self.assertEqual(self.fields(records, "LEAF")["RADIUS"]["status"], ZERO_FILLED)

    def test_field_nobody_declares_is_zero_filled_without_a_value(self):
        records = parse_tyres(":TYPE ROOT\n:RADIUS 0.3\n", ":TYPE MID\n:INHERIT_TYPE ROOT\n",
                              ":TYPE LEAF\n:INHERIT_TYPE MID\n")
        fields = self.fields(records, "LEAF")
        self.assertEqual(fields["TYRE_GRIP_DEPTH"], {"status": ZERO_FILLED, "path": ["LEAF", "MID", "ROOT"],
                                                     "offsets": ["0x24"]})
        self.assertEqual(list(fields), list(TYRE_SCALAR_STORES))
        self.assertTrue(all("values" not in field for tag, field in fields.items() if tag != "RADIUS"))

    def test_unmapped_tag_gets_no_value(self):
        records = parse_tyres(":TYPE ROOT\n:LOCATION_TYPE FRONT\n",
                              ":TYPE CHILD\n:INHERIT_TYPE ROOT\n:LOCATION_TYPE REAR\n:WIDTH 0.2\n")
        entry = effective_scalars(records)["CHILD"]
        self.assertEqual(entry["unmapped"], [{"tag": "LOCATION_TYPE", "line": 5, "status": UNMAPPED}])
        self.assertNotIn("LOCATION_TYPE", entry["fields"])
        self.assertNotIn("LOCATION_TYPE", TYRE_SCALAR_STORES)

    def test_tables_and_records_without_inherit_type_are_left_out(self):
        records = parse_tyres(tyre_record("ROOT", **ALL), tyre_record("CHILD", "ROOT", ["VERTICAL_LOAD"]))
        entry = effective_scalars(records)
        self.assertEqual(list(entry), ["CHILD"])
        self.assertEqual(entry["CHILD"]["inherit_type"], {"line": 17, "parent": "ROOT"})
        self.assertFalse(set(entry["CHILD"]["fields"]) & set(TYRE_TABLES))
        self.assertEqual((entry["CHILD"]["overwritten"], entry["CHILD"]["unmapped"]), ([], []))

    def test_inherit_type_naming_a_later_or_missing_record_is_refused(self):
        # parse() already refuses these; build the records by hand so the resolver's own checks run.
        def records(parent):
            return [{"type": "A", "line": 1, "fields": {"INHERIT_TYPE": {"line": 2, "values": [parent], "rows": []}}},
                    {"type": "B", "line": 3, "fields": {"RADIUS": {"line": 4, "values": [0.3], "rows": []}}}]
        for parent in ("B", "MISSING", "A"):
            for resolve in (effective_scalars, scalars_by_recursion):
                with self.subTest(parent=parent, resolve=resolve.__name__), \
                        self.assertRaisesRegex(TextDatabaseError, "which is not an earlier record"):
                    resolve(records(parent))

    def test_independent_derivation_catches_a_planted_mismatch(self):
        records = parse_tyres(":TYPE ROOT\n:RADIUS 0.3\n:WIDTH 0.2\n", ":TYPE MID\n:INHERIT_TYPE ROOT\n:WIDTH 0.25\n",
                              ":TYPE LEAF\n:INHERIT_TYPE MID\n")
        plants = {"value": lambda f: f["WIDTH"].update(values=[0.2]),
                  "source": lambda f: f["WIDTH"].update(source="ROOT", source_line=3, path=["LEAF", "MID", "ROOT"]),
                  "status": lambda f: f["RADIUS"].update(status="declared"),
                  "zero-filled": lambda f: f.update(MASS={**f["RADIUS"], "offsets": ["0x34", "0x38"]}),
                  "missing tag": lambda f: f.pop("MASS")}
        for name, plant in plants.items():
            with self.subTest(plant=name):
                effective = effective_scalars(records)
                plant(effective["LEAF"]["fields"])
                with self.assertRaisesRegex(ValueError, "disagrees with the parent-first derivation: LEAF"):
                    check_effective_scalars(records, effective)
        effective = effective_scalars(records)
        del effective["MID"]
        with self.assertRaisesRegex(ValueError, "Tyre effective scalar record set mismatch"):
            check_effective_scalars(records, effective)

    def test_scalar_counts(self):
        records = parse_tyres(":TYPE ROOT\n:RADIUS 0.3\n", ":TYPE A\n:INHERIT_TYPE ROOT\n:RADIUS 0.4\n",
                              ":TYPE B\n:INHERIT_TYPE ROOT\n")
        counts = scalar_counts(effective_scalars(records))
        self.assertEqual(counts["RADIUS"], {"declared": 1, "inherited": 1})
        self.assertEqual(counts["MASS"], {ZERO_FILLED: 2})


ENGINE_TAGS = {*ENGINE_FIELD_STORES, "INHERIT_TYPE", "ADDITIONAL_BRAKING"}


def parse_engines(*records):
    return parse("".join(records) + ":END\n", ENGINE_TAGS)


def engine_entry(tag, status, path, source=None, line=None, values=None, **extra):
    entry = {"status": status, "path": path, "offsets": list(ENGINE_FIELD_STORES[tag]["offsets"])}
    if status != ZERO_FILLED:
        entry = {"status": status, "values": values, "source": source, "source_line": line, "path": path,
                 "offsets": entry["offsets"]}
    return {**entry, **extra}


def origin(source, line, path):
    return {"status": "declared" if len(path) == 1 else "inherited", "source": source, "source_line": line, "path": path}


def zero(path):
    return {"status": ZERO_FILLED, "path": path}


# A depth-3 chain: ROOT declares MAX_RPM, a torque table and TURBO_MASS; MID and LEAF override one field each.
CHAIN = (":TYPE ROOT\n:CAPACITY 2.0\n:MAX_RPM 6000\n:TORQUE_ARRAY\n0 100\n1000 200\n:TURBO_MASS 0.5\n",
         ":TYPE MID\n:INHERIT_TYPE ROOT\n:ROUGHNESS 0.1\n",
         ":TYPE LEAF\n:INHERIT_TYPE MID\n:CAPACITY 3.5\n",
         ":TYPE TIP\n:INHERIT_TYPE LEAF\n:TORQUE_MODIFIER 1.2\n")


# The tags the demo's INDIGO declares after its colon-less line, and the basis the allow-list gives that line.
INDIGO_TAGS = ("ASPIRATION_TYPE", "MAX_RPM", "TORQUE_MODIFIER", "TORQUE_ARRAY")
BASIS = {"label": "static instruction evidence", "question": "questions.html#indigo",
         "gaps": [gap["id"] for gap in INDIGO_GAPS]}


def indigo_at(line, parent="DEFAULT_TRACK", tokens=None, before=""):
    """A root DEFAULT_TRACK, then INDIGO whose colon-less line (`tokens`, by default INHERIT_TYPE <parent>) sits on
    `line`, padded with comment lines, followed by its own CAPACITY. `before` goes right after :TYPE INDIGO."""
    head = [":TYPE DEFAULT_TRACK", ":MAX_RPM 7000", ":LOCATION_TYPE REAR", ":TYPE INDIGO", *before.splitlines()]
    return "\n".join([*head, *["//"] * (line - len(head) - 1), tokens or f"INHERIT_TYPE {parent}", ":CAPACITY 4.0"]) + "\n"


class AppliedUntaggedInheritTests(unittest.TestCase):
    """INDIGO's allow-listed colon-less line is applied as :INHERIT_TYPE; anything else about it is refused."""

    def test_the_allow_list_names_indigo_line_1410_on_static_instruction_evidence(self):
        self.assertEqual(list(APPLIED_UNTAGGED_INHERIT), ["INDIGO"])
        entry = APPLIED_UNTAGGED_INHERIT["INDIGO"]
        self.assertEqual((entry["line"], entry["tokens"]), (1410, ("INHERIT_TYPE", "DEFAULT_TRACK")))
        self.assertEqual(entry["basis"]["label"], "static instruction evidence")
        self.assertEqual(entry["basis"]["question"], "questions.html#indigo")
        # The sites are INDIGO_GAPS's, not a copy, and every one is in the committed field evidence.
        self.assertIs(entry["sites"], INDIGO_EVIDENCE_SITES)
        self.assertEqual(entry["sites"], tuple(va for gap in INDIGO_GAPS for va in gap["sites"]))
        self.assertLessEqual(set(entry["sites"]), {site["va"] for site in load_field_evidence()})

    def test_the_allow_listed_line_is_applied_with_colon_false_and_its_basis(self):
        records = parse_engines(indigo_at(1410))
        before = copy.deepcopy(records)
        effective = effective_engine_fields(records)
        self.assertEqual(effective["INDIGO"]["inherit_type"],
                         {"line": 1410, "parent": "DEFAULT_TRACK", "colon": False, "basis": BASIS})
        fields = effective["INDIGO"]["fields"]
        self.assertEqual(fields["LOCATION_TYPE"], engine_entry("LOCATION_TYPE", "inherited", ["INDIGO", "DEFAULT_TRACK"],
                                                               "DEFAULT_TRACK", 3, ["REAR"]))
        self.assertEqual(fields["CAPACITY"], engine_entry("CAPACITY", "declared", ["INDIGO"], "INDIGO", 1411, [4.0]))
        self.assertEqual(fields["FUEL_CUTOFF"]["status"], ZERO_FILLED)
        self.assertEqual(effective["INDIGO"]["overwritten"], [])
        self.assertEqual(engine_fields_by_recursion(records)["INDIGO"], fields)
        check_effective_engine_fields(records, effective)
        consequence = untagged_inherit_consequences(records)["INDIGO"]
        self.assertEqual((consequence["status"], consequence["basis"]), ("applied", BASIS))
        self.assertEqual(consequence["fields"]["LOCATION_TYPE"],
                         {"if_ignored": zero(["INDIGO"]), "if_applied": fields["LOCATION_TYPE"]})
        # The records themselves keep the line verbatim and gain no field.
        self.assertEqual(records, before)
        self.assertNotIn("INHERIT_TYPE", records[1]["fields"])

    def test_a_child_inherits_through_the_applied_line(self):
        records = parse_engines(indigo_at(1410), ":TYPE CHILD\n:INHERIT_TYPE INDIGO\n")
        child = effective_engine_fields(records)["CHILD"]
        self.assertEqual(child["inherit_type"], {"line": 1413, "parent": "INDIGO", "colon": True})
        self.assertEqual(child["fields"]["MAX_RPM"]["path"], ["CHILD", "INDIGO", "DEFAULT_TRACK"])
        self.assertEqual(engine_fields_by_recursion(records)["CHILD"], child["fields"])

    def test_a_line_that_is_not_allow_listed_is_not_applied(self):
        records = parse_engines(indigo_at(1410).replace("INDIGO", "OTHER"))
        self.assertEqual(records[1]["untagged"], [{"line": 1410, "tokens": ["INHERIT_TYPE", "DEFAULT_TRACK"]}])
        self.assertEqual(effective_engine_fields(records), {})
        self.assertEqual(engine_fields_by_recursion(records), {})
        self.assertEqual(untagged_inherit_consequences(records)["OTHER"]["status"], "unresolved")
        self.assertNotIn("basis", untagged_inherit_consequences(records)["OTHER"])

    def test_a_listed_line_with_another_line_number_or_tokens_is_refused(self):
        cases = {"line 1409": (indigo_at(1409), "the file has line 1409: INHERIT_TYPE DEFAULT_TRACK"),
                 "line 1411": (indigo_at(1411), "the file has line 1411: INHERIT_TYPE DEFAULT_TRACK"),
                 "parent": (":TYPE OTHER\n" + indigo_at(1409, "OTHER"), "the file has line 1410: INHERIT_TYPE OTHER"),
                 "no line": (indigo_at(1410, tokens="//"), "the file has none"),
                 "two lines": (indigo_at(1410, before="INHERIT_TYPE DEFAULT_TRACK"),
                               "the file has line 5: INHERIT_TYPE DEFAULT_TRACK; line 1410: INHERIT_TYPE DEFAULT_TRACK")}
        for name, (text, found) in cases.items():
            records = parse_engines(text)
            for resolve in (effective_engine_fields, engine_fields_by_recursion, untagged_inherit_consequences):
                with self.subTest(case=name, resolve=resolve.__name__), self.assertRaisesRegex(
                        ValueError, "Refusing to apply INDIGO's colon-less INHERIT_TYPE line: the allow-list names "
                                    "line 1410: INHERIT_TYPE DEFAULT_TRACK, " + re.escape(found)):
                    resolve(records)

    def test_a_listed_record_that_also_has_a_colon_inherit_type_is_refused(self):
        records = parse_engines(indigo_at(1410, before=":INHERIT_TYPE DEFAULT_TRACK"))
        with self.assertRaisesRegex(ValueError, "the record also has :INHERIT_TYPE on line 5"):
            effective_engine_fields(records)

    def test_a_missing_evidence_site_refuses_to_apply_the_line(self):
        records = parse_engines(indigo_at(1410))
        evidence = load_field_evidence()
        for gap in INDIGO_GAPS:
            for va in (gap["sites"][0], gap["sites"][-1]):
                reduced = [site for site in evidence if site["va"] != va]
                for resolve in (effective_engine_fields, engine_fields_by_recursion, untagged_inherit_consequences):
                    with self.subTest(gap=gap["id"], va=f"0x{va:08x}", resolve=resolve.__name__), self.assertRaisesRegex(
                            ValueError, "Refusing to apply INDIGO's colon-less INHERIT_TYPE line: its static instruction "
                                        f"evidence lacks field-evidence.json sites 0x{va:08x}"):
                        resolve(records, reduced)
        self.assertIn("INDIGO", effective_engine_fields(records, evidence))

    def test_evidence_is_read_only_when_a_listed_record_is_present(self):
        with mock.patch.object(text_database, "load_field_evidence", side_effect=AssertionError("read")):
            self.assertEqual(with_applied_inherits(parse_engines(*CHAIN))[0]["fields"],
                             parse_engines(*CHAIN)[0]["fields"])


class EffectiveEngineFieldsTests(unittest.TestCase):
    def fields(self, records, name):
        effective = effective_engine_fields(records)
        # Every case also checks that the parent-first derivation agrees with the file-order replay.
        check_effective_engine_fields(records, effective)
        return effective[name]["fields"]

    def test_depth_three_chain_overrides_one_field_and_inherits_the_rest(self):
        records = parse_engines(*CHAIN)
        fields = self.fields(records, "TIP")
        self.assertEqual(list(fields), list(ENGINE_FIELD_STORES))
        self.assertEqual(fields["TORQUE_MODIFIER"], engine_entry("TORQUE_MODIFIER", "declared", ["TIP"], "TIP", 16, [1.2]))
        self.assertEqual(fields["CAPACITY"], engine_entry("CAPACITY", "inherited", ["TIP", "LEAF"], "LEAF", 13, [3.5]))
        self.assertEqual(fields["ROUGHNESS"],
                         engine_entry("ROUGHNESS", "inherited", ["TIP", "LEAF", "MID"], "MID", 10, [0.1]))
        self.assertEqual(fields["MAX_RPM"],
                         engine_entry("MAX_RPM", "inherited", ["TIP", "LEAF", "MID", "ROOT"], "ROOT", 3, [6000]))
        self.assertEqual(fields["FUEL_CUTOFF"], engine_entry("FUEL_CUTOFF", ZERO_FILLED, ["TIP", "LEAF", "MID", "ROOT"]))
        self.assertEqual(self.fields(records, "MID")["CAPACITY"],
                         engine_entry("CAPACITY", "inherited", ["MID", "ROOT"], "ROOT", 2, [2.0]))
        self.assertEqual(set(effective_engine_fields(records)), {"MID", "LEAF", "TIP"})

    def test_declaration_before_inherit_type_is_overwritten(self):
        records = parse_engines(":TYPE ROOT\n:CAPACITY 2.0\n",
                                ":TYPE CHILD\n:CAPACITY 9.0\n:FUEL_CUTOFF 0.7\n:INHERIT_TYPE ROOT\n:ROUGHNESS 0.2\n")
        entry = effective_engine_fields(records)["CHILD"]
        check_effective_engine_fields(records, effective_engine_fields(records))
        self.assertEqual(entry["overwritten"], [{"tag": "CAPACITY", "line": 4, "values": [9.0]},
                                                {"tag": "FUEL_CUTOFF", "line": 5, "values": [0.7]}])
        self.assertEqual(entry["fields"]["CAPACITY"], engine_entry("CAPACITY", "inherited", ["CHILD", "ROOT"], "ROOT", 2, [2.0]))
        # ROOT never declares FUEL_CUTOFF, so the copy overwrites CHILD's with ROOT's zero fill.
        self.assertEqual(entry["fields"]["FUEL_CUTOFF"], engine_entry("FUEL_CUTOFF", ZERO_FILLED, ["CHILD", "ROOT"]))
        self.assertEqual(entry["fields"]["ROUGHNESS"]["status"], "declared")
        self.assertEqual(entry["inherit_type"], {"line": 6, "parent": "ROOT", "colon": True})

    def test_own_torque_array_replaces_the_whole_parent_table(self):
        records = parse_engines(":TYPE ROOT\n:MAX_RPM 6000\n:TORQUE_ARRAY\n0 1\n1 2\n2 3\n3 4\n",
                                ":TYPE OWN\n:INHERIT_TYPE ROOT\n:MAX_RPM 3000\n:TORQUE_ARRAY\n0 9\n1 8\n",
                                ":TYPE COPY\n:INHERIT_TYPE ROOT\n")
        own = self.fields(records, "OWN")["TORQUE_ARRAY"]
        # Only the child's two rows: the zero fill clears the parent's four before the child's rows are stored.
        self.assertEqual((own["source"], own["source_line"], own["rows"]), ("OWN", 11, [[0, 9], [1, 8]]))
        self.assertEqual(own["offsets"], ["0x2c", "0x3c"])
        copied = self.fields(records, "COPY")["TORQUE_ARRAY"]
        self.assertEqual((copied["status"], copied["source"], copied["source_line"], copied["path"], copied["rows"]),
                         ("inherited", "ROOT", 3, ["COPY", "ROOT"], [[0, 1], [1, 2], [2, 3], [3, 4]]))

    def test_torque_array_names_the_max_rpm_present_when_it_was_parsed(self):
        records = parse_engines(":TYPE ROOT\n:MAX_RPM 6000\n:TORQUE_ARRAY\n0 1\n",
                                ":TYPE OWN\n:INHERIT_TYPE ROOT\n:MAX_RPM 7000\n:TORQUE_ARRAY\n0 2\n",
                                ":TYPE LATE\n:INHERIT_TYPE ROOT\n:TORQUE_ARRAY\n0 3\n:MAX_RPM 8000\n",
                                ":TYPE BARE\n:TORQUE_ARRAY\n0 4\n:MAX_RPM 5000\n",
                                ":TYPE ZERO\n:INHERIT_TYPE BARE\n",
                                ":TYPE EARLY\n:MAX_RPM 1\n:INHERIT_TYPE BARE\n:TORQUE_ARRAY\n0 5\n")
        effective = effective_engine_fields(records)
        check_effective_engine_fields(records, effective)
        rpm = {name: effective[name]["fields"]["TORQUE_ARRAY"]["max_rpm"] for name in ("OWN", "LATE", "ZERO", "EARLY")}
        self.assertEqual(rpm["OWN"], origin("OWN", 7, ["OWN"]))
        # LATE's own MAX_RPM comes after its table, so the table was parsed with the MAX_RPM copied from ROOT.
        self.assertEqual(rpm["LATE"], origin("ROOT", 2, ["LATE", "ROOT"]))
        # BARE's table came before any MAX_RPM, so it was parsed with the zero fill; ZERO inherits that table.
        self.assertEqual(rpm["ZERO"], zero(["BARE"]))
        # EARLY's own MAX_RPM was overwritten by the copy, so its table was parsed with BARE's.
        self.assertEqual(rpm["EARLY"], origin("BARE", 18, ["EARLY", "BARE"]))
        self.assertEqual(torque_without_own_max_rpm(effective),
                         [("LATE", "LATE"), ("ZERO", "BARE"), ("EARLY", "EARLY")])

    def test_derived_offsets_name_their_producers_without_a_value(self):
        records = parse_engines(*CHAIN, ":TYPE TURBO\n:INHERIT_TYPE ROOT\n:TURBO_MASS 0.25\n:TORQUE_ARRAY\n0 7\n")
        tip = self.fields(records, "TIP")
        self.assertEqual(tip["TORQUE_ARRAY"]["derived"], {"0x2c": {
            "label": "derived", "conditional": True,
            "origins": [origin("ROOT", 4, ["TIP", "LEAF", "MID", "ROOT"]), zero(["TIP", "LEAF", "MID", "ROOT"])]}})
        self.assertEqual(tip["TURBO_MASS"]["derived"], {"0xa4": {
            "label": "derived", "conditional": False, "origins": [origin("ROOT", 7, ["TIP", "LEAF", "MID", "ROOT"])]}})
        turbo = self.fields(records, "TURBO")
        # +0x2c may come from TURBO's own table, or keep what the copy brought: ROOT's, or ROOT's zero fill.
        self.assertEqual(turbo["TORQUE_ARRAY"]["derived"]["0x2c"]["origins"],
                         [origin("TURBO", 20, ["TURBO"]), origin("ROOT", 4, ["TURBO", "ROOT"]), zero(["TURBO", "ROOT"])])
        # +0xa4 is always rewritten from TURBO's own TURBO_MASS.
        self.assertEqual(turbo["TURBO_MASS"]["derived"]["0xa4"]["origins"], [origin("TURBO", 19, ["TURBO"])])
        for fields in (tip, turbo):
            for field in fields.values():
                for derived in field.get("derived", {}).values():
                    self.assertTrue(all("values" not in item for item in derived["origins"]))
        self.assertEqual({tag for tag, field in tip.items() if "derived" in field}, {"TORQUE_ARRAY", "TURBO_MASS"})

    def test_unmapped_tag_gets_no_value(self):
        records = parse_engines(":TYPE ROOT\n", ":TYPE CHILD\n:INHERIT_TYPE ROOT\n:ADDITIONAL_BRAKING 1\n")
        entry = effective_engine_fields(records)["CHILD"]
        self.assertEqual(entry["unmapped"], [{"tag": "ADDITIONAL_BRAKING", "line": 4, "status": UNMAPPED}])
        self.assertNotIn("ADDITIONAL_BRAKING", entry["fields"])

    def test_inherit_type_naming_a_later_or_missing_record_is_refused(self):
        def records(parent):
            return [{"type": "A", "line": 1, "fields": {"INHERIT_TYPE": {"line": 2, "values": [parent], "rows": []}},
                     "untagged": []},
                    {"type": "B", "line": 3, "fields": {"CAPACITY": {"line": 4, "values": [1], "rows": []}}, "untagged": []}]
        for parent in ("B", "MISSING", "A"):
            for resolve in (effective_engine_fields, engine_fields_by_recursion):
                with self.subTest(parent=parent, resolve=resolve.__name__), \
                        self.assertRaisesRegex(TextDatabaseError, "which is not an earlier record"):
                    resolve(records(parent))

    def test_checker_refuses_a_tampered_entry(self):
        records = parse_engines(*CHAIN)
        plants = {"value": lambda f: f["CAPACITY"].update(values=[2.0]),
                  "source": lambda f: f["CAPACITY"].update(source="ROOT", source_line=2),
                  "status": lambda f: f["MAX_RPM"].update(status="declared"),
                  "max_rpm": lambda f: f["TORQUE_ARRAY"]["max_rpm"].update(status=ZERO_FILLED),
                  "derived": lambda f: f["TORQUE_ARRAY"]["derived"]["0x2c"]["origins"].pop(),
                  "missing tag": lambda f: f.pop("ROUGHNESS")}
        for name, plant in plants.items():
            with self.subTest(plant=name):
                effective = effective_engine_fields(records)
                plant(effective["TIP"]["fields"])
                with self.assertRaisesRegex(ValueError, "disagrees with the parent-first derivation: TIP"):
                    check_effective_engine_fields(records, effective)
        effective = effective_engine_fields(records)
        del effective["MID"]
        with self.assertRaisesRegex(ValueError, "Engine effective field record set mismatch"):
            check_effective_engine_fields(records, effective)

    def test_field_counts(self):
        counts = engine_field_counts(effective_engine_fields(parse_engines(*CHAIN)))
        self.assertEqual(counts["CAPACITY"], {"inherited": 2, "declared": 1})
        self.assertEqual(counts["FUEL_CUTOFF"], {ZERO_FILLED: 3})
        self.assertEqual(list(counts), list(ENGINE_FIELD_STORES))

    def test_records_are_not_mutated(self):
        records = parse_engines(*CHAIN, ":TYPE LONE\nINHERIT_TYPE ROOT\n:CAPACITY 1\n")
        before = copy.deepcopy(records)
        effective_engine_fields(records)
        engine_fields_by_recursion(records)
        untagged_inherit_consequences(records)
        self.assertEqual(records, before)


class UntaggedInheritConsequenceTests(unittest.TestCase):
    def test_lists_both_readings_for_each_undeclared_tag(self):
        records = parse_engines(*CHAIN, ":TYPE LONER\nINHERIT_TYPE LEAF\n:CAPACITY 4.0\n:MAX_RPM 9000\n")
        consequences = untagged_inherit_consequences(records)
        self.assertEqual(list(consequences), ["LONER"])
        entry = consequences["LONER"]
        self.assertEqual({key: entry[key] for key in ("line", "tokens", "parent", "status", "overwritten_if_applied")},
                         {"line": 18, "tokens": ["INHERIT_TYPE", "LEAF"], "parent": "LEAF", "status": "unresolved",
                          "overwritten_if_applied": []})
        self.assertEqual(set(entry["fields"]), set(ENGINE_FIELD_STORES) - {"CAPACITY", "MAX_RPM"})
        self.assertEqual(entry["fields"]["ROUGHNESS"], {
            "if_ignored": zero(["LONER"]),
            "if_applied": engine_entry("ROUGHNESS", "inherited", ["LONER", "LEAF", "MID"], "MID", 10, [0.1])})
        self.assertEqual(entry["fields"]["FUEL_CUTOFF"]["if_applied"]["status"], ZERO_FILLED)
        # A line that is not allow-listed is not applied: LONER stays a root as parsed and gets no effective entry.
        self.assertNotIn("LONER", effective_engine_fields(records))
        self.assertNotIn("LONER", engine_fields_by_recursion(records))

    def test_declarations_before_the_line_would_be_overwritten(self):
        records = parse_engines(":TYPE ROOT\n:CAPACITY 1\n", ":TYPE LONE\n:CAPACITY 2\nINHERIT_TYPE ROOT\n")
        self.assertEqual(untagged_inherit_consequences(records)["LONE"]["overwritten_if_applied"],
                         [{"tag": "CAPACITY", "line": 4, "values": [2]}])

    def test_other_untagged_lines_have_no_consequence(self):
        for text in (":TYPE LONE\nINHERIT_TYPE LATER\n:TYPE LATER\n",  # names no earlier record
                     ":TYPE LONE\nINHERIT_TYPE ROOT ROOT\n",  # extra token
                     ":TYPE LONE\n:INHERIT_TYPE ROOT\nINHERIT_TYPE ROOT\n",  # already inherits
                     ":TYPE LONE\nCAPACITY 3\n"):  # another tag
            with self.subTest(text=text):
                self.assertEqual(untagged_inherit_consequences(parse_engines(":TYPE ROOT\n", text)), {})


def site_va(site):
    return int(site, 16)


@unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
class TyreScalarStoreEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()

    def test_committed_evidence_agrees_with_the_store_table(self):
        self.assertEqual(scalar_evidence_problems(self.evidence), [])

    def test_cited_sites_decode_as_float_stores_at_their_offsets(self):
        decoded = dict(decoded_evidence())
        for tag, entry in TYRE_SCALAR_STORES.items():
            for offset, sites in entry["offsets"].items():
                for site in sites:
                    with self.subTest(tag=tag, site=site):
                        self.assertRegex(decoded[site_va(site)], rf"fstp? dword ptr \[eax \+ {offset}\]")
            if "scaled_by" in entry:
                self.assertEqual(decoded[site_va(entry["scale_sites"]["load"])],
                                 f"fld dword ptr [{entry['scaled_by'].replace('0x00', '0x')}]")
                offset, = entry["offsets"]
                self.assertEqual(decoded[site_va(entry["scale_sites"]["multiply"])], f"fmul dword ptr [eax + {offset}]")

    def test_call_and_copy_decode_as_documented(self):
        decoded = dict(decoded_evidence())
        self.assertEqual(decoded[SCALAR_COPY_CALL], f"call 0x{SCALAR_COPY_SPAN[0]:x}")
        self.assertEqual(decoded[SCALAR_COPY_CALL - 5], "mov edx, eax")
        self.assertEqual(decoded[SCALAR_COPY_CALL - 3], "mov eax, dword ptr [ebp - 0x18]")
        copy_sites = [(va, text) for va, text in decoded_evidence() if SCALAR_COPY_SPAN[0] <= va < SCALAR_COPY_SPAN[1]]
        # The pairs run without a gap from just after `push ecx` to the `ret` that follows `pop ecx`.
        self.assertEqual([va for va, _ in copy_sites], [*range(SCALAR_COPY_SPAN[0] + 1, SCALAR_COPY_SPAN[0] + 0x43, 3),
                                                         SCALAR_COPY_SPAN[0] + 0x44])
        self.assertEqual(copy_sites[-1][1], "ret ")
        pairs = list(zip(copy_sites[:-1:2], copy_sites[1:-1:2], strict=True))
        copied = []
        for (_, load), (_, store) in pairs:
            offset = re.fullmatch(r"mov ecx, dword ptr \[edx \+ (0x[0-9a-f]+)\]", load)[1]
            self.assertEqual(store, f"mov dword ptr [eax + {offset}], ecx")
            copied.append(int(offset, 16))
        self.assertEqual(sorted(copied), list(SCALAR_COPY_OFFSETS))

    def test_every_copied_dword_belongs_to_one_mapped_tag(self):
        mapped = [int(offset, 16) for entry in TYRE_SCALAR_STORES.values() for offset in entry["offsets"]]
        self.assertEqual(sorted(mapped), list(SCALAR_COPY_OFFSETS))

    def test_drifted_store_table_or_missing_sites_are_reported(self):
        def drift(tag, offsets):
            stores = copy.deepcopy(TYRE_SCALAR_STORES)
            stores[tag]["offsets"] = offsets
            return scalar_evidence_problems(self.evidence, stores)
        self.assertIn("RADIUS + 0x2c: site 0x00523900 (d95028) is not a float store at [eax + 0x2c]",
                      drift("RADIUS", {"0x2c": ["0x00523900"], "0x3c": ["0x00523907"]}))
        self.assertIn("WIDTH + 0x30: no byte-checked tyre loader site at 0x00523a36",
                      drift("WIDTH", {"0x30": ["0x00523a36"]}))
        self.assertIn("MASS + 0x44: site 0x00523c83 (d95034) is not a float store at [eax + 0x44]",
                      drift("MASS", {"0x44": ["0x00523c83"], "0x38": ["0x00523c8a"]}))
        removals = {0x00523b3a: "no byte-checked call from 0x00523b3a to 0x00524090",
                    0x005240c1: "copy store at 0x005240c4 has no byte-checked load of parent + 0x40",
                    0x005240c4: "are not exactly +0x18..+0x40",
                    0x00523ca8: "OFFROAD_MAGIC_GRIP_NUMBER: no byte-checked load of its scale global 0x00597484 at "
                                "0x00523ca8",
                    0x00523942: "ROAD_MAGIC_GRIP_NUMBER: no byte-checked fmul by its scale global at 0x00523942",
                    0x00523a4a: "ROLLING_RESISTANCE + 0x40: no byte-checked tyre loader site at 0x00523a4a"}
        for va, fragment in removals.items():
            with self.subTest(va=f"0x{va:08x}"):
                problems = scalar_evidence_problems([site for site in self.evidence if site["va"] != va])
                self.assertTrue(any(fragment in problem for problem in problems), problems)
        moved = [{**site, "va": site["va"] + 0x1000} if site["va"] == 0x00523a35 else site for site in self.evidence]
        self.assertIn("WIDTH + 0x30: no byte-checked tyre loader site at 0x00523a35", scalar_evidence_problems(moved))


ASM_LINE = re.compile(r"([0-9a-f]{8}) [0-9a-f]+ +(.*?) *\Z")
FIELD_OFFSET = re.compile(r"dword ptr \[eax \+ (0x[0-9a-f]+)\]")


def accessor_routines():
    lines = (text_database.REPO_ROOT / "analysis/selected/tyre_table_accessors.asm").read_text().splitlines()
    return [(int(match[1], 16), match[2]) for match in map(ASM_LINE.match, lines) if match]


class TyreTableAccessorEvidenceTests(unittest.TestCase):
    def test_accessors_test_the_recorded_offset_and_hop_through_0x14(self):
        instructions = accessor_routines()
        by_address = dict(instructions)
        for table, evidence in TYRE_TABLE_ACCESSORS.items():
            with self.subTest(table=table):
                start = [address for address, _ in instructions].index(int(evidence["accessor"], 16))
                routine = []
                for address, text in instructions[start:]:
                    routine.append((address, text))
                    if text == "ret":
                        break
                loads = [FIELD_OFFSET.search(text) for _, text in routine]
                self.assertEqual(next(load[1] for load in loads if load), evidence["record_offset"])
                texts = [text for _, text in routine]
                hop = texts.index("mov eax, dword ptr [eax + 0x14]")
                # The hop jumps back to a re-test of the same offset, so the accessor follows any depth.
                jump = re.fullmatch(r"jmp (0x[0-9a-f]+)", texts[hop + 1])
                self.assertIsNotNone(jump)
                retest = FIELD_OFFSET.search(by_address[int(jump[1], 16)])
                self.assertEqual(retest[1], evidence["record_offset"])

    def test_offsets_match_the_recovered_layout(self):
        header = (text_database.REPO_ROOT / "recovered/fr3_database_layouts.h").read_text()
        body = header[:header.index("} Fr3TyreRecord;")].rsplit("typedef struct {", 1)[1]
        offsets, offset = {}, 0
        for kind, name, count in re.findall(r"(char|uint32_t|float) (\w+)(?:\[(\d+)\])?;", body):
            offsets[name] = offset
            offset += (1 if kind == "char" else 4) * int(count or 1)
        self.assertEqual(offset, 0x58)
        self.assertEqual(offsets["inherited_address"], 0x14)
        fields = {"LONGITUDINAL_COMBINED_VALUES": "longitudinal_table_address",
                  "LATERAL_COMBINED_VALUES": "lateral_table_address", "VERTICAL_LOAD": "vertical_load_address",
                  "CAMBER_THRUST": "camber_thrust_address", "sound_info": "sound_info_address"}
        self.assertEqual({table: hex(offsets[field]) for table, field in fields.items()},
                         {table: evidence["record_offset"] for table, evidence in TYRE_TABLE_ACCESSORS.items()})

    def test_offsets_match_the_analysis_table(self):
        analysis = (text_database.REPO_ROOT / "docs/analysis.md").read_text()
        rows = re.findall(r"^\| `(0x[0-9a-f]{8})` \| `(0x[0-9a-f]+)` \| `:?(\w+)`", analysis, re.M)
        documented = {("sound_info" if table == "SOUND_INFO" else table): {"accessor": accessor, "record_offset": offset}
                      for accessor, offset, table in rows}
        self.assertEqual(documented, TYRE_TABLE_ACCESSORS)


# Each table accessor ends before the next routine starts 0x20 bytes later (tyre_table_accessors.asm).
ACCESSOR_SPAN = 0x20
HOP = "mov eax, dword ptr [eax + 0x14]"


def decoded_evidence():
    """Decode every byte-checked instruction site in extract_selected.EVIDENCE."""
    decoder = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    sites = []
    for va, expected, _ in EVIDENCE:
        raw = bytes.fromhex(expected)
        instructions = list(decoder.disasm(raw, va))
        if len(instructions) != 1 or instructions[0].size != len(raw):
            raise AssertionError(f"0x{va:08x}: evidence bytes are not exactly one instruction")
        sites.append((va, f"{instructions[0].mnemonic} {instructions[0].op_str}"))
    return sites


def unevidenced_accessors(accessors, sites):
    """List each table whose accessor has no evidence site reading its offset, or none loading + 0x14."""
    problems = []
    for table, entry in accessors.items():
        start, offset = int(entry["accessor"], 16), re.escape(entry["record_offset"])
        texts = [text for va, text in sites if start <= va < start + ACCESSOR_SPAN]
        read = re.compile(rf"mov \w+, dword ptr \[eax \+ {offset}\]|cmp dword ptr \[eax \+ {offset}\], 0")
        if not any(read.fullmatch(text) for text in texts):
            problems.append(f"{table}: no evidence that {entry['accessor']} reads + {entry['record_offset']}")
        if HOP not in texts:
            problems.append(f"{table}: no evidence that {entry['accessor']} loads + 0x14")
    return problems


@unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
class TyreTableAccessorByteEvidenceTests(unittest.TestCase):
    def test_field_evidence_matches_extract_selected(self):
        recorded = json.loads((text_database.REPO_ROOT / "analysis/selected/field-evidence.json").read_text())
        self.assertEqual(recorded, evidence_sites())
        instructions = [{"va": va, "bytes": expected, "claim": claim} for va, expected, claim in EVIDENCE]
        self.assertEqual([site for site in recorded if "kind" not in site], instructions)
        data = [{"va": va, "bytes": expected, "claim": claim, "kind": "data"} for va, expected, claim in DATA_EVIDENCE]
        self.assertEqual([site for site in recorded if site.get("kind") == "data"], data)
        self.assertEqual([site["va"] for site in recorded], sorted({site["va"] for site in recorded}))
        self.assertTrue(all(claim.startswith("Data: ") for _, _, claim in DATA_EVIDENCE))

    def test_every_accessor_read_and_fallback_is_byte_checked(self):
        self.assertEqual(unevidenced_accessors(TYRE_TABLE_ACCESSORS, decoded_evidence()), [])

    def test_drifted_accessor_or_offset_has_no_evidence(self):
        sites = decoded_evidence()
        for table in TYRE_TABLE_ACCESSORS:
            for key, wrong in (("accessor", "0x00523ed0"), ("record_offset", "0x40")):
                with self.subTest(table=table, key=key):
                    drifted = copy.deepcopy(TYRE_TABLE_ACCESSORS)
                    drifted[table][key] = wrong
                    self.assertTrue(unevidenced_accessors(drifted, sites))
        swapped = copy.deepcopy(TYRE_TABLE_ACCESSORS)
        swapped["VERTICAL_LOAD"]["accessor"], swapped["CAMBER_THRUST"]["accessor"] = "0x00523e70", "0x00523e50"
        self.assertEqual(len(unevidenced_accessors(swapped, sites)), 2)

    def test_loader_stores_every_table_offset(self):
        start, end = next((start, end) for start, end, name in ROUTINES if name == "load_tyre_database")
        texts = [text for va, text in decoded_evidence() if start <= va < end]
        for table, entry in TYRE_TABLE_ACCESSORS.items():
            with self.subTest(table=table):
                store = re.compile(rf"mov dword ptr \[\w+ \+ {re.escape(entry['record_offset'])}\], \w+")
                self.assertTrue(any(store.fullmatch(text) for text in texts))


# The engine loader's dispatch loop head, where it compares the next tag's ID, and its default (unknown tag) branch.
ENGINE_DISPATCH = 0x00522856
ENGINE_NEXT_TAG = 0x00522848
ENGINE_DEFAULT = 0x00522878
# Any instruction whose first operand is memory at [edi +/- n] or [edx +/- n] and that writes it.
RECORD_WRITE = re.compile(r"(?:mov|fstp?|fistp?|fbstp|inc|dec|add|sub|and|or|xor|neg|not) (byte|word|dword|qword) ptr "
                          r"\[(edi|edx) ([+-]) (0x[0-9a-f]+)\](?:, .*)?")
SIGNED_JUMPS = {"jl": lambda c: c < 0, "jle": lambda c: c <= 0, "jg": lambda c: c > 0, "jge": lambda c: c >= 0,
                "je": lambda c: c == 0, "jne": lambda c: c != 0}


def engine_loader_lines():
    lines = (text_database.REPO_ROOT / "analysis/selected/load_engine_database.asm").read_text().splitlines()
    return [(int(match[1], 16), match[2]) for match in map(ASM_LINE.match, lines) if match]


def immediate(text):
    return int(text, 0) if not text.startswith("-") else -int(text[1:], 0)


def engine_dispatch(lines, tag_id, head=ENGINE_DISPATCH, next_tag=ENGINE_NEXT_TAG, default=ENGINE_DEFAULT):
    """Follow a loader's compare tree for one tag ID from the committed disassembly (by default the engine loader's).

    Returns (the compares taken as [(va, immediate)], the VAs the handler can reach, or None when the tag reaches
    the default branch). The handler is every instruction reachable, through any branch, before it jumps back to
    the next-tag read.
    """
    order = [va for va, _ in lines]
    text = dict(lines)
    va, compared, compares = head, None, []
    while True:
        mnemonic, _, operands = text[va].partition(" ")
        if mnemonic == "cmp" and operands.startswith("eax, "):
            value = immediate(operands[5:])
            compared = (tag_id > value) - (tag_id < value)
            compares.append((va, value))
        elif mnemonic in SIGNED_JUMPS:
            if SIGNED_JUMPS[mnemonic](compared):
                va = int(operands, 16)
                continue
        else:
            break
        va = order[order.index(va) + 1]
    if va == default:
        return compares, None
    reached, pending = set(), [va]
    while pending:
        va = pending.pop()
        # None: the fall-through past the last exported instruction.
        if va is None or va in reached or va in (next_tag, default):
            continue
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


class EngineDispatchTests(unittest.TestCase):
    """Emulate the committed loader disassembly's compare tree; no game data needed."""

    def setUp(self):
        self.lines = engine_loader_lines()
        self.tags = load_tag_ids()

    def test_each_mapped_tag_reaches_its_handler_through_its_compare(self):
        for tag, entry in [*ENGINE_FIELD_STORES.items(), ("INHERIT_TYPE", ENGINE_COPY)]:
            with self.subTest(tag=tag):
                compares, reached = engine_dispatch(self.lines, self.tags[tag])
                self.assertIsNotNone(reached)
                self.assertEqual(compares[-1], (int(entry["compare"], 16), entry["id"]))

    def test_each_handler_writes_exactly_the_mapped_sites(self):
        for tag, entry in ENGINE_FIELD_STORES.items():
            with self.subTest(tag=tag):
                writes = record_writes(self.lines, engine_dispatch(self.lines, entry["id"])[1])
                expected = {}
                for offset, store in entry["offsets"].items():
                    base, disp = ("edx", int(offset, 16) - 4) if "slots" in store else ("edi", int(offset, 16))
                    expected.update({int(va, 16): (store["width"], base, disp) for va in store["sites"]})
                self.assertEqual(writes, expected)
        writes = record_writes(self.lines, engine_dispatch(self.lines, ENGINE_COPY["id"])[1])
        self.assertEqual(writes, {int(ENGINE_COPY["parent_store"]["site"], 16): ("dword", "edi", 0x18)})

    def test_every_other_registry_tag_reaches_the_default_branch(self):
        handled = {*ENGINE_FIELD_STORES, "INHERIT_TYPE"}
        for tag, tag_id in self.tags.items():
            if tag not in handled:
                with self.subTest(tag=tag):
                    self.assertIsNone(engine_dispatch(self.lines, tag_id)[1])

    def test_emulation_catches_a_wrong_compare_or_store(self):
        # A synthetic tree: 0x10 takes the jne-guarded handler, 0x11 falls to the default branch.
        lines = [(ENGINE_DISPATCH, "cmp eax, 0x10"), (ENGINE_DISPATCH + 5, f"jne 0x{ENGINE_DEFAULT:x}"),
                 (ENGINE_DISPATCH + 11, "fstp dword ptr [edi + 0x98]"),
                 (ENGINE_DISPATCH + 17, f"jmp 0x{ENGINE_NEXT_TAG:x}"), (ENGINE_DEFAULT, "mov edx, 0x1a0")]
        compares, reached = engine_dispatch(lines, 0x10)
        self.assertEqual(compares, [(ENGINE_DISPATCH, 0x10)])
        self.assertEqual(record_writes(lines, reached), {ENGINE_DISPATCH + 11: ("dword", "edi", 0x98)})
        self.assertIsNone(engine_dispatch(lines, 0x11)[1])

    def test_record_write_pattern_covers_every_write_form(self):
        lines = [(1, "fst dword ptr [edi + 0x2c]"), (2, "fistp dword ptr [edi - 0x4]"), (3, "inc byte ptr [edi + 0x94]"),
                 (4, "mov word ptr [edx + 0x38], ax"), (5, "mov eax, dword ptr [edi + 0x30]"),
                 (6, "fld dword ptr [edi + 0x30]"), (7, "fstp dword ptr [ebp - 0x2c]")]
        self.assertEqual(record_writes(lines, {va for va, _ in lines}),
                         {1: ("dword", "edi", 0x2c), 2: ("dword", "edi", -4), 3: ("byte", "edi", 0x94),
                          4: ("word", "edx", 0x38)})


def drifted(table, path, value):
    """Deep-copy a map and set one nested key; path is a tuple of keys."""
    result = copy.deepcopy(table)
    target = result
    for key in path[:-1]:
        target = target[key]
    if value is None:
        del target[path[-1]]
    else:
        target[path[-1]] = value
    return result


class EngineEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()
        self.tags = load_tag_ids()

    def problems(self, evidence=None, stores=None, engine_copy=None, tags=None):
        return engine_evidence_problems(self.evidence if evidence is None else evidence,
                                        self.tags if tags is None else tags, stores, engine_copy)

    def without(self, *vas):
        return [site for site in self.evidence if site["va"] not in vas]

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_evidence_agrees_with_the_map(self):
        self.assertEqual(self.problems(), [])

    def test_map_covers_nineteen_stored_tags_plus_torque_array(self):
        self.assertEqual(len(ENGINE_FIELD_STORES), 20)
        derived = {(tag, offset) for tag, entry in ENGINE_FIELD_STORES.items()
                   for offset, store in entry["offsets"].items() if store.get("derived")}
        self.assertEqual(derived, {("TORQUE_ARRAY", "0x2c"), ("TURBO_MASS", "0xa4")})
        self.assertEqual(ENGINE_FIELD_STORES["TORQUE_ARRAY"]["offsets"]["0x3c"]["slots"], 18)

    def test_conditional_store_sites_must_be_byte_checked_jumps_about_their_tag(self):
        self.assertReports("TORQUE_ARRAY + 0x2c condition: no byte-checked engine loader site at 0x005229b6",
                           self.problems(self.without(0x005229b6)))
        evidence = [{**site, "bytes": "90"} if site["va"] == 0x005229e9 else site for site in self.evidence]
        self.assertReports("TORQUE_ARRAY + 0x2c: condition site 0x005229e9 (90) is not a conditional jump",
                           self.problems(evidence))
        evidence = [{**site, "claim": "MAX_RPM jumps"} if site["va"] == 0x00522980 else site for site in self.evidence]
        self.assertReports("TORQUE_ARRAY + 0x2c: condition site 0x00522980 (7356) is not a conditional jump whose "
                           "claim is about TORQUE_ARRAY", self.problems(evidence))

    def test_wrong_id_is_reported(self):
        problems = self.problems(stores=drifted(ENGINE_FIELD_STORES, ("MAX_RPM", "id"), 0xb1))
        self.assertIn("MAX_RPM: analysis/tags.json gives registry ID 0xb0, the map says 0xb1", problems)
        self.assertIn("MAX_RPM: compare site 0x005228b1 (3db0000000) is not cmp eax, 0xb1", problems)
        self.assertIn("INHERIT_TYPE: analysis/tags.json gives registry ID 0x9d, the map says 0x9c",
                      self.problems(tags={**self.tags, "INHERIT_TYPE": 0x9d}))
        self.assertIn("CAPACITY: compare site 0x005228b1 (3db0000000) is not cmp eax, 0x37",
                      self.problems(stores=drifted(ENGINE_FIELD_STORES, ("CAPACITY", "compare"), "0x005228b1")))

    def test_missing_site_is_reported(self):
        removals = {
            0x00522b15: "FUEL_CUTOFF + 0x1c: no byte-checked engine loader site at 0x00522b15",
            0x00522be0: "CAPACITY + 0x34: no byte-checked engine loader site at 0x00522be0",
            0x00522bd0: "CAPACITY compare: no byte-checked engine loader site at 0x00522bd0",
            0x00522c4e: "TURBO_MASS + 0xa4: no byte-checked engine loader site at 0x00522c4e",
            0x00522926: "TORQUE_ARRAY zero-fill call: no byte-checked engine loader site at 0x00522926",
            0x0052295b: "TORQUE_ARRAY row pointer step: no byte-checked engine loader site at 0x0052295b",
            0x0052292b: "TORQUE_ARRAY row count: no byte-checked engine loader site at 0x0052292b",
            0x00522b64: "LOCATION_TYPE enum table: no byte-checked engine loader site at 0x00522b64",
            0x00522b43: "INHERIT_TYPE parent in edx: no byte-checked engine loader site at 0x00522b43",
            0x00522b47: "INHERIT_TYPE copy call: no byte-checked engine loader site at 0x00522b47",
            0x00522b4c: "INHERIT_TYPE + 0x18: no byte-checked engine loader site at 0x00522b4c",
            0x00522c97: "copy store at 0x00522c9a has no byte-checked load of parent + 0x1c into eax before it",
            0x00522d61: "ENGINE_COPY + 0xac: no byte-checked load/store pair in the copy",
            0x00522ccd: "Engine copy block movsd: no byte-checked engine copy site at 0x00522ccd",
        }
        for va, fragment in removals.items():
            with self.subTest(va=f"0x{va:08x}"):
                self.assertReports(fragment, self.problems(self.without(va)))

    def test_site_outside_its_routine_is_reported(self):
        moved = [{**site, "va": site["va"] + 0x1000} if site["va"] == 0x00522a76 else site for site in self.evidence]
        self.assertIn("MAX_RPM + 0x30: no byte-checked engine loader site at 0x00522a76", self.problems(moved))
        self.assertReports("Engine copy record register: no byte-checked engine copy site at 0x00522804",
                           self.problems(engine_copy=drifted(ENGINE_COPY, ("record_in_ebx",), "0x00522804")))

    def test_store_at_the_wrong_offset_or_width_is_reported(self):
        stores = drifted(ENGINE_FIELD_STORES, ("ROUGHNESS", "offsets"),
                         {"0x2c": {**ENGINE_FIELD_STORES["ROUGHNESS"]["offsets"]["0x28"]}})
        problems = self.problems(stores=stores)
        self.assertReports("ROUGHNESS + 0x2c: site 0x0052290e (d95f28) is not a kind store, width dword, base edi, "
                           "disp 0x2c instruction", problems)
        self.assertIn("the copy writes offsets no mapped tag stores: +0x28..+0x2b", problems)
        stores = drifted(ENGINE_FIELD_STORES, ("NUMBER_OF_TURBOS", "offsets", "0x94", "width"), "dword")
        self.assertReports("NUMBER_OF_TURBOS + 0x94: site 0x005228e4 (888794000000) is not a kind store, width dword",
                           self.problems(stores=stores))
        stores = drifted(ENGINE_FIELD_STORES, ("TORQUE_ARRAY", "offsets", "0x3c", "slots"), 17)
        problems = self.problems(stores=stores)
        self.assertReports("TORQUE_ARRAY zero-fill size: site 0x0052291c (bb48000000) is not bb44000000", problems)
        self.assertIn("the copy writes offsets no mapped tag stores: +0x80..+0x83", problems)

    def test_copy_offset_that_nothing_stores_is_reported(self):
        problems = self.problems(engine_copy=drifted(ENGINE_COPY, ("offsets", "0x18"), "dword"))
        self.assertIn("ENGINE_COPY + 0x18: no byte-checked load/store pair in the copy", problems)
        self.assertIn("the copy writes offsets no mapped tag stores: +0x18..+0x1b", problems)
        self.assertIn("the copy writes the name or the parent address: +0x18..+0x1b", problems)
        problems = self.problems(stores=drifted(ENGINE_FIELD_STORES, ("MAX_AIRFLOW",), None))
        self.assertEqual(problems, ["byte-checked record store at 0x005228a2 (d99f9c000000) is in no mapped tag",
                                    "the copy writes offsets no mapped tag stores: +0x9c..+0x9f"])

    def test_stored_offset_the_copy_misses_is_reported(self):
        problems = self.problems(engine_copy=drifted(ENGINE_COPY, ("offsets", "0xac"), None))
        self.assertIn("copy pair at + 0xac is not in ENGINE_COPY", problems)
        self.assertIn("mapped stores the copy misses: +0xac..+0xaf", problems)
        problems = self.problems(engine_copy=drifted(ENGINE_COPY, ("block", "size"), 0x44))
        self.assertIn("mapped stores the copy misses: +0x80..+0x83", problems)
        self.assertIn("Engine copy block size: site 0x00522c86 (b948000000) is not b944000000", problems)
        problems = self.problems(engine_copy=drifted(ENGINE_COPY, ("offsets", "0x94"), "dword"))
        self.assertIn("ENGINE_COPY + 0x94: the copy moves a byte, not a dword", problems)

    def test_copy_load_must_feed_the_same_register_and_offset(self):
        wrong = [{**site, "bytes": "8b4220"} if site["va"] == 0x00522c97 else site for site in self.evidence]
        self.assertReports("copy store at 0x00522c9a has no byte-checked load of parent + 0x1c into eax",
                           self.problems(wrong))
        # A lea into EAX between `mov al, [edx + 0x14]` and `mov [ebx + 0x14], al` overwrites AL.
        clobbered = [{**site, "bytes": "8d423c"} if site["va"] == 0x00522c8e else site for site in self.evidence]
        self.assertReports("copy store at 0x00522c91 has no byte-checked load of parent + 0x14 into al",
                           self.problems(clobbered))

    def test_store_sites_must_be_complete_and_belong_to_their_tag(self):
        stores = drifted(ENGINE_FIELD_STORES, ("CAPACITY", "offsets", "0x34", "sites"), [])
        problems = self.problems(stores=stores)
        self.assertIn("CAPACITY + 0x34: no store sites", problems)
        self.assertIn("byte-checked record store at 0x00522be0 (d95f34) is in no mapped tag", problems)
        stores = drifted(ENGINE_FIELD_STORES, ("TURBO_MASS", "offsets", "0xa4", "sites"), ["0x00522a48"])
        self.assertEqual(self.problems(stores=stores),
                         ["byte-checked record store at 0x00522c4e (c787a40000000000803f) is in no mapped tag"])
        # Swapping two tags' offsets, sites and fields keeps every offset consistent; only the claims tell them apart.
        stores = copy.deepcopy(ENGINE_FIELD_STORES)
        stores["FUEL_CUTOFF"]["offsets"], stores["ENGINE_BRAKING"]["offsets"] = (
            stores["ENGINE_BRAKING"]["offsets"], stores["FUEL_CUTOFF"]["offsets"])
        problems = self.problems(stores=stores)
        self.assertReports("FUEL_CUTOFF + 0x20: the claim at 0x00522ada is not about FUEL_CUTOFF", problems)
        self.assertReports("ENGINE_BRAKING + 0x1c: the claim at 0x00522b15 is not about ENGINE_BRAKING", problems)

    def test_copy_must_keep_ecx(self):
        self.assertReports("Engine copy saves ECX: no byte-checked engine copy site at 0x00522c81",
                           self.problems(self.without(0x00522c81)))
        self.assertReports("Engine copy restores ECX: no byte-checked engine copy site at 0x00522d69",
                           self.problems(self.without(0x00522d69)))

    def test_copied_bytes_equal_stored_bytes(self):
        stored = text_database.engine_stored_bytes(ENGINE_FIELD_STORES)
        copied = text_database.engine_copy_bytes(ENGINE_COPY)
        self.assertEqual(set(stored), copied)
        self.assertEqual(byte_ranges(set(range(0xb0)) - copied), "+0x00..+0x13, +0x15..+0x1b, +0x96..+0x97")


class EngineDecoderTests(unittest.TestCase):
    def test_memory_operand(self):
        cases = {"d99f9c000000": ("store", "dword", "edi", 0x9c, "st0"), "d95a38": ("store", "dword", "edx", 0x38, "st0"),
                 "888794000000": ("store", "byte", "edi", 0x94, "al"), "8b421c": ("load", "dword", "edx", 0x1c, "eax"),
                 "8a8295000000": ("load", "byte", "edx", 0x95, "al"), "8d723c": ("lea", None, "edx", 0x3c, "esi"),
                 "d94730": ("load", "dword", "edi", 0x30, "st0"), "894f18": ("store", "dword", "edi", 0x18, "ecx"),
                 "c787a40000000000803f": ("store", "dword", "edi", 0xa4, 0x3f800000),
                 "d95dd4": ("store", "dword", "ebp", -0x2c, "st0")}
        for raw, expected in cases.items():
            with self.subTest(raw=raw):
                decoded = memory_operand(raw)
                self.assertEqual(tuple(decoded[key] for key in ("kind", "width", "base", "disp", "register")), expected)
        for raw in ("f2a5", "89c3", "8b0424", "8b05a41c5800", "d9e8", "c7470000", "d97528", "8b421c00"):
            with self.subTest(raw=raw):
                self.assertIsNone(memory_operand(raw))

    def test_compare_immediate(self):
        self.assertEqual(compare_immediate("3d5b010000"), 0x15b)
        self.assertEqual(compare_immediate("83f801"), 1)
        self.assertEqual(compare_immediate("83f8f2"), -0xe)
        self.assertIsNone(compare_immediate("3c01"))
        self.assertIsNone(compare_immediate("83f901"))

    @unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
    def test_decoder_agrees_with_capstone_on_every_engine_site(self):
        decoded = dict(decoded_evidence())
        engine = [(va, raw) for va, raw, _ in EVIDENCE if ENGINE_LOADER_SPAN[0] <= va < ENGINE_COPY["span"][1]]
        # 138 engine sites, plus the engine database store and name read (with its reader) the car references cite.
        self.assertEqual(len(engine), 143)
        for va, raw in engine:
            mine = memory_operand(raw)
            if mine is None:
                continue
            with self.subTest(va=f"0x{va:08x}"):
                sign = "-" if mine["disp"] < 0 else "+"
                self.assertIn(f"[{mine['base']} {sign} 0x{abs(mine['disp']):x}]", decoded[va])
                if mine["width"]:
                    self.assertIn(f"{mine['width']} ptr", decoded[va])
        for tag, entry in [*ENGINE_FIELD_STORES.items(), ("INHERIT_TYPE", ENGINE_COPY)]:
            with self.subTest(tag=tag):
                self.assertEqual(decoded[int(entry["compare"], 16)], f"cmp eax, {entry['id'] if entry['id'] < 10 else hex(entry['id'])}")


ENGINE_HEADER = load_layout_header()


class EngineLayoutTests(unittest.TestCase):
    def test_committed_header_agrees_with_the_map(self):
        self.assertEqual(engine_layout_problems(ENGINE_HEADER), [])

    def test_offset_that_disagrees_with_the_header_is_reported(self):
        swapped = ENGINE_HEADER.replace("    float max_fuel_flow;\n    float max_delta_fuel_flow;\n",
                                        "    float max_delta_fuel_flow;\n    float max_fuel_flow;\n")
        self.assertNotEqual(swapped, ENGINE_HEADER)
        problems = engine_layout_problems(swapped)
        self.assertIn("MAX_FUELFLOW + 0xa8: Fr3EngineRecord.max_fuel_flow is at +0xac", problems)
        self.assertIn("MAX_DELTA_FUELFLOW + 0xac: Fr3EngineRecord.max_delta_fuel_flow is at +0xa8", problems)
        stores = drifted(ENGINE_FIELD_STORES, ("CAPACITY", "offsets"),
                         {"0x38": {**ENGINE_FIELD_STORES["CAPACITY"]["offsets"]["0x34"]}})
        self.assertIn("CAPACITY + 0x38: Fr3EngineRecord.capacity is at +0x34", engine_layout_problems(ENGINE_HEADER, stores))

    def test_width_name_size_and_assertions_are_checked(self):
        stores = drifted(ENGINE_FIELD_STORES, ("NUMBER_OF_TURBOS", "offsets", "0x94", "width"), "dword")
        self.assertIn("NUMBER_OF_TURBOS + 0x94: Fr3EngineRecord.turbo_count is 1 bytes, the map stores 4",
                      engine_layout_problems(ENGINE_HEADER, stores))
        stores = drifted(ENGINE_FIELD_STORES, ("TORQUE_ARRAY", "offsets", "0x3c", "field"), "torques")
        self.assertIn("TORQUE_ARRAY + 0x3c: Fr3EngineRecord has no field torques", engine_layout_problems(ENGINE_HEADER, stores))
        line = '_Static_assert(offsetof(Fr3EngineRecord, capacity) == 0x34, "CAPACITY");\n'
        self.assertIn(line, ENGINE_HEADER)
        self.assertEqual(engine_layout_problems(ENGINE_HEADER.replace(line, "")),
                         ["CAPACITY + 0x34: the header does not _Static_assert offsetof(Fr3EngineRecord, capacity) == 0x34"])
        grown = ENGINE_HEADER.replace("    float max_delta_fuel_flow;\n", "    float max_delta_fuel_flow;\n    float extra;\n")
        self.assertIn("Fr3EngineRecord is 0xb4 bytes, not 0xb0", engine_layout_problems(grown))
        engine_copy = drifted(ENGINE_COPY, ("parent_store", "field"), "parent_address")
        self.assertIn("INHERIT_TYPE + 0x18: Fr3EngineRecord has no field parent_address",
                      engine_layout_problems(ENGINE_HEADER, copy=engine_copy))

    def test_header_provenance_names_the_byte_checked_engine_offsets(self):
        self.assertNotIn("Engine/gearbox layouts use the supplied report", ENGINE_HEADER)
        self.assertIn("Every Fr3EngineRecord field from +0x14 on is byte-checked", ENGINE_HEADER)


# The gearbox loader's dispatch head, its next-tag read and its default (unknown tag) branch.
GEARBOX_DISPATCH = 0x00523289
GEARBOX_NEXT_TAG = 0x0052327B
GEARBOX_DEFAULT = 0x005232A0


def gearbox_loader_lines():
    lines = (text_database.REPO_ROOT / "analysis/selected/load_gearbox_database.asm").read_text().splitlines()
    return [(int(match[1], 16), match[2]) for match in map(ASM_LINE.match, lines) if match]


def gearbox_dispatch(lines, tag_id):
    return engine_dispatch(lines, tag_id, GEARBOX_DISPATCH, GEARBOX_NEXT_TAG, GEARBOX_DEFAULT)


class GearboxDispatchTests(unittest.TestCase):
    """Emulate the committed gearbox loader disassembly's compare tree; no game data needed."""

    def setUp(self):
        self.lines = gearbox_loader_lines()
        self.tags = load_tag_ids()

    def test_each_mapped_tag_reaches_its_handler_through_its_compare(self):
        for tag, entry in [*GEARBOX_FIELD_STORES.items(), ("INHERIT_TYPE", GEARBOX_COPY)]:
            with self.subTest(tag=tag):
                compares, reached = gearbox_dispatch(self.lines, self.tags[tag])
                self.assertIsNotNone(reached)
                self.assertEqual(compares[-1], (int(entry["compare"], 16), entry["id"]))
                if "after_range" in entry:
                    self.assertIn(int(entry["after_range"], 16) + 2, reached)

    def test_each_handler_reads_and_writes_exactly_the_mapped_sites(self):
        text = dict(self.lines)
        for tag, entry in GEARBOX_FIELD_STORES.items():
            with self.subTest(tag=tag):
                reached = gearbox_dispatch(self.lines, entry["id"])[1]
                expected = {int(va, 16): (store["width"], "edi", int(offset, 16))
                            for offset, store in entry["offsets"].items() for va in store["sites"]}
                self.assertEqual(record_writes(self.lines, reached), expected)
                calls = sorted(va for va in reached if text[va].startswith("call "))
                self.assertIn(int(entry["read"]["call"], 16), calls)
        writes = record_writes(self.lines, gearbox_dispatch(self.lines, GEARBOX_COPY["id"])[1])
        self.assertEqual(writes, {})

    def test_every_other_registry_tag_reaches_the_default_branch(self):
        handled = {*GEARBOX_FIELD_STORES, "INHERIT_TYPE"}
        for tag, tag_id in self.tags.items():
            if tag not in handled:
                with self.subTest(tag=tag):
                    self.assertIsNone(gearbox_dispatch(self.lines, tag_id)[1])

    def test_map_covers_exactly_the_gearbox_tags(self):
        self.assertEqual(set(GEARBOX_FIELD_STORES), GEARBOX_TAGS)
        self.assertEqual(unmapped_gearbox_tags(), ([], []))
        stores = {tag: entry for tag, entry in GEARBOX_FIELD_STORES.items() if tag != "DRIVE_SPLIT"}
        self.assertEqual(unmapped_gearbox_tags(stores), (["DRIVE_SPLIT"], []))
        self.assertEqual(unmapped_gearbox_tags({**GEARBOX_FIELD_STORES, "CAPACITY": {}}), ([], ["CAPACITY"]))


class GearboxEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()
        self.tags = load_tag_ids()

    def problems(self, evidence=None, stores=None, gearbox_copy=None, tags=None):
        return gearbox_evidence_problems(self.evidence if evidence is None else evidence,
                                         self.tags if tags is None else tags, stores, gearbox_copy)

    def without(self, *vas):
        return [site for site in self.evidence if site["va"] not in vas]

    def replaced(self, va, **fields):
        return [{**site, **fields} if site["va"] == va else site for site in self.evidence]

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_evidence_agrees_with_the_map(self):
        self.assertEqual(self.problems(), [])

    def test_wrong_id_is_reported(self):
        problems = self.problems(stores=drifted(GEARBOX_FIELD_STORES, ("DRIVE_SPLIT", "id"), 0x77))
        self.assertIn("DRIVE_SPLIT: analysis/tags.json gives registry ID 0x76, the map says 0x77", problems)
        self.assertIn("DRIVE_SPLIT: compare site 0x00523378 (83f876) is not cmp eax, 0x77", problems)
        self.assertIn("ANTI_WHEELSPIN: analysis/tags.json gives registry ID 0x10, the map says 0xf",
                      self.problems(tags={**self.tags, "ANTI_WHEELSPIN": 0x10}))
        self.assertIn("INHERIT_TYPE: compare site 0x00523310 (3d1a010000) is not cmp eax, 0x9c",
                      self.problems(gearbox_copy=drifted(GEARBOX_COPY, ("compare",), "0x00523310")))

    def test_missing_site_is_reported(self):
        removals = {
            0x00523289: "CLUTCH_SPEED compare: no byte-checked gearbox loader site at 0x00523289",
            0x005232c1: "CLUTCH_SPEED selecting jg: no byte-checked gearbox loader site at 0x005232c1",
            0x005232ca: "CLUTCH_SPEED + 0x14: no byte-checked gearbox loader site at 0x005232ca",
            0x005233d6: "CLUTCH_MAX_POWER reader call: no byte-checked gearbox loader site at 0x005233d6",
            0x00523364: "TRANSMISSION_TYPE enum table: no byte-checked gearbox loader site at 0x00523364",
            0x00523399: "ANTI_WHEELSKID float-to-integer call: no byte-checked gearbox loader site at 0x00523399",
            0x005233bd: "ANTI_WHEELSPIN fistp: no byte-checked gearbox loader site at 0x005233bd",
            0x00523234: "Gearbox allocation size: no byte-checked gearbox loader site at 0x00523234",
            0x00523411: "Gearbox name read: no byte-checked gearbox loader site at 0x00523411",
            0x00523317: "INHERIT_TYPE compare: no byte-checked gearbox loader site at 0x00523317",
            0x00523330: "INHERIT_TYPE parent lookup: no byte-checked gearbox loader site at 0x00523330",
            0x00523335: "INHERIT_TYPE parent in edx: no byte-checked gearbox loader site at 0x00523335",
            0x00523339: "INHERIT_TYPE copy call: no byte-checked gearbox loader site at 0x00523339",
            0x0052333e: "INHERIT_TYPE next tag: no byte-checked gearbox loader site at 0x0052333e",
            0x00523472: "copy store at 0x00523475 has no byte-checked load of parent + 0x1c into ecx before it",
            0x005234a5: "GEARBOX_COPY + 0x31: no byte-checked load/store pair in the copy",
            0x00523471: "Gearbox copy push ecx: no byte-checked gearbox copy site at 0x00523471",
        }
        for va, fragment in removals.items():
            with self.subTest(va=f"0x{va:08x}"):
                self.assertReports(fragment, self.problems(self.without(va)))

    def test_site_outside_its_routine_is_reported(self):
        stores = drifted(GEARBOX_FIELD_STORES, ("DRIVE_SPLIT", "offsets", "0x20", "sites"), ["0x00522a0e"])
        self.assertIn("DRIVE_SPLIT + 0x20: no byte-checked gearbox loader site at 0x00522a0e", self.problems(stores=stores))

    def test_wrong_bytes_are_reported(self):
        self.assertReports("Gearbox allocation size: site 0x00523234 (ba30000000) is not ba34000000",
                           self.problems(self.replaced(0x00523234, bytes="ba30000000")))
        self.assertReports("DIFF_TYPE enum table: site 0x005232e4 (ba60745900) is not ba4c745900",
                           self.problems(stores=drifted(GEARBOX_FIELD_STORES, ("DIFF_TYPE", "enum_table", "va"),
                                                        "0x0059744c")))
        # A float tag mapped as an enum read: the reader call and the stored register disagree.
        stores = drifted(GEARBOX_FIELD_STORES, ("DRIVE_SPLIT", "read", "kind"), "enum")
        problems = self.problems(stores=stores)
        self.assertReports("DRIVE_SPLIT reader call: site 0x00523383 (e8f8b2f0ff) is not", problems)
        self.assertIn("DRIVE_SPLIT: an enum read with no enum_table", problems)
        self.assertReports("DRIVE_SPLIT + 0x20: site 0x00523388 (d95f20) is not a kind store, width dword, base edi, "
                           "disp 0x20, register eax instruction", problems)
        self.assertReports("ANTI_WHEELSPIN: 0x005233bd (db5dec) and 0x005233c0 (8a45e8) are not a fistp",
                           self.problems(self.replaced(0x005233bd, bytes="db5dec")))
        self.assertReports("INHERIT_TYPE: the parent lookup at 0x00523330 is not passed the buffer the name was read",
                           self.problems(self.replaced(0x0052332d, bytes="8d45d4")))

    def test_selecting_jg_must_be_a_jg_about_its_tag(self):
        self.assertIn("DRIVE_TYPE: selecting site 0x005232f5 (7d19) is not a jg whose claim is about DRIVE_TYPE",
                      self.problems(self.replaced(0x005232f5, bytes="7d19")))
        self.assertIn("TORQUE_SHIFT: selecting site 0x00523343 (7f0f) is not a jg whose claim is about TORQUE_SHIFT",
                      self.problems(self.replaced(0x00523343, claim="DRIVE_TYPE is selected")))

    def test_store_at_the_wrong_offset_or_width_is_reported(self):
        stores = drifted(GEARBOX_FIELD_STORES, ("TORQUE_SHIFT", "offsets"),
                         {"0x20": {**GEARBOX_FIELD_STORES["TORQUE_SHIFT"]["offsets"]["0x1c"]}})
        problems = self.problems(stores=stores)
        self.assertReports("TORQUE_SHIFT + 0x20: site 0x0052334c (d95f1c) is not a kind store, width dword, base edi, "
                           "disp 0x20", problems)
        self.assertIn("the copy writes offsets no mapped tag stores: +0x1c..+0x1f", problems)
        stores = drifted(GEARBOX_FIELD_STORES, ("ANTI_WHEELSKID", "offsets", "0x31", "width"), "dword")
        self.assertReports("ANTI_WHEELSKID + 0x31: site 0x005233a4 (884731) is not a kind store, width dword",
                           self.problems(stores=stores))

    def test_unmapped_tag_or_store_is_reported(self):
        problems = self.problems(stores=drifted(GEARBOX_FIELD_STORES, ("DRIVE_SPLIT",), None))
        self.assertEqual(problems, ["byte-checked record store at 0x00523388 (d95f20) is in no mapped tag",
                                    "the copy writes offsets no mapped tag stores: +0x20..+0x23"])
        problems = self.problems(stores=drifted(GEARBOX_FIELD_STORES, ("CLUTCH_SPEED", "offsets", "0x14", "sites"), []))
        self.assertIn("CLUTCH_SPEED + 0x14: no store sites", problems)
        self.assertIn("byte-checked record store at 0x005232ca (d95f14) is in no mapped tag", problems)

    def test_copy_offset_that_nothing_stores_is_reported(self):
        problems = self.problems(gearbox_copy=drifted(GEARBOX_COPY, ("offsets", "0x32"), "byte"))
        self.assertIn("GEARBOX_COPY + 0x32: no byte-checked load/store pair in the copy", problems)
        self.assertIn("the copy writes offsets no mapped tag stores: +0x32", problems)
        self.assertIn("the copy writes the name or the padding: +0x32", problems)
        problems = self.problems(gearbox_copy=drifted(GEARBOX_COPY, ("offsets", "0x10"), "dword"))
        self.assertIn("the copy writes the name or the padding: +0x10..+0x13", problems)

    def test_stored_offset_the_copy_misses_is_reported(self):
        problems = self.problems(gearbox_copy=drifted(GEARBOX_COPY, ("offsets", "0x31"), None))
        self.assertIn("copy pair at + 0x31 is not in GEARBOX_COPY", problems)
        self.assertIn("mapped stores the copy misses: +0x31", problems)
        problems = self.problems(gearbox_copy=drifted(GEARBOX_COPY, ("offsets", "0x30"), "dword"))
        self.assertIn("GEARBOX_COPY + 0x30: the copy moves a byte, not a dword", problems)

    def test_copy_load_must_feed_the_same_register_and_offset(self):
        self.assertReports("copy store at 0x0052347b has no byte-checked load of parent + 0x14 into ecx",
                           self.problems(self.replaced(0x00523478, bytes="8b4a18")))
        self.assertReports("copy store at 0x0052349f has no byte-checked load of parent + 0x30 into bl",
                           self.problems(self.replaced(0x0052349c, bytes="8a5230")))

    def test_store_sites_must_belong_to_their_tag(self):
        stores = copy.deepcopy(GEARBOX_FIELD_STORES)
        stores["CLUTCH_SPEED"]["offsets"], stores["CLUTCH_MAX_POWER"]["offsets"] = (
            stores["CLUTCH_MAX_POWER"]["offsets"], stores["CLUTCH_SPEED"]["offsets"])
        problems = self.problems(stores=stores)
        self.assertReports("CLUTCH_SPEED + 0x18: the claim at 0x005233db is not about CLUTCH_SPEED", problems)
        self.assertReports("CLUTCH_MAX_POWER + 0x14: the claim at 0x005232ca is not about CLUTCH_MAX_POWER", problems)

    def test_copied_bytes_equal_stored_bytes(self):
        stored = text_database.engine_stored_bytes(GEARBOX_FIELD_STORES)
        copied = text_database.engine_copy_bytes(GEARBOX_COPY)
        self.assertEqual(set(stored), copied)
        self.assertEqual(byte_ranges(set(range(0x34)) - copied), "+0x00..+0x13, +0x32..+0x33")

    @unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
    def test_decoder_agrees_with_capstone_on_every_gearbox_site(self):
        decoded = dict(decoded_evidence())
        gearbox = [(va, raw) for va, raw, _ in EVIDENCE if GEARBOX_LOADER_SPAN[0] <= va < GEARBOX_COPY["span"][1]]
        # 80 gearbox sites, plus the gearbox database store, name reader and next-tag reader and call the car
        # references cite.
        self.assertEqual(len(gearbox), 84)
        for va, raw in gearbox:
            mine = memory_operand(raw)
            if mine is None:
                continue
            with self.subTest(va=f"0x{va:08x}"):
                sign = "-" if mine["disp"] < 0 else "+"
                self.assertIn(f"[{mine['base']} {sign} 0x{abs(mine['disp']):x}]", decoded[va])
                if mine["width"]:
                    self.assertIn(f"{mine['width']} ptr", decoded[va])
        for tag, entry in [*GEARBOX_FIELD_STORES.items(), ("INHERIT_TYPE", GEARBOX_COPY)]:
            with self.subTest(tag=tag):
                self.assertEqual(decoded[int(entry["compare"], 16)],
                                 f"cmp eax, {entry['id'] if entry['id'] < 10 else hex(entry['id'])}")
                if "after_range" in entry:
                    self.assertTrue(decoded[int(entry["after_range"], 16)].startswith("jg "))
        for site in (GEARBOX_RECORD["allocation"]["call"], GEARBOX_COPY["call"]):
            self.assertTrue(decoded[int(site, 16)].startswith("call "))


class GearboxLayoutTests(unittest.TestCase):
    def test_committed_header_agrees_with_the_map(self):
        self.assertEqual(gearbox_layout_problems(ENGINE_HEADER), [])

    def test_offset_that_disagrees_with_the_header_is_reported(self):
        swapped = ENGINE_HEADER.replace("    float clutch_speed;\n    float clutch_max_power;\n",
                                        "    float clutch_max_power;\n    float clutch_speed;\n")
        self.assertNotEqual(swapped, ENGINE_HEADER)
        problems = gearbox_layout_problems(swapped)
        self.assertIn("CLUTCH_SPEED + 0x14: Fr3GearboxRecord.clutch_speed is at +0x18", problems)
        self.assertIn("CLUTCH_MAX_POWER + 0x18: Fr3GearboxRecord.clutch_max_power is at +0x14", problems)

    def test_width_name_size_and_assertions_are_checked(self):
        stores = drifted(GEARBOX_FIELD_STORES, ("ANTI_WHEELSPIN", "offsets", "0x30", "width"), "dword")
        self.assertIn("ANTI_WHEELSPIN + 0x30: Fr3GearboxRecord.anti_wheelspin is 1 bytes, the map stores 4",
                      gearbox_layout_problems(ENGINE_HEADER, stores))
        stores = drifted(GEARBOX_FIELD_STORES, ("DIFF_TYPE", "offsets", "0x28", "field"), "diff_type")
        self.assertIn("DIFF_TYPE + 0x28: Fr3GearboxRecord has no field diff_type",
                      gearbox_layout_problems(ENGINE_HEADER, stores))
        line = '_Static_assert(offsetof(Fr3GearboxRecord, drive_split) == 0x20, "DRIVE_SPLIT");\n'
        self.assertIn(line, ENGINE_HEADER)
        self.assertEqual(gearbox_layout_problems(ENGINE_HEADER.replace(line, "")),
                         ["DRIVE_SPLIT + 0x20: the header does not _Static_assert offsetof(Fr3GearboxRecord, "
                          "drive_split) == 0x20"])
        grown = ENGINE_HEADER.replace("    uint8_t padding_32[2];\n", "    uint8_t padding_32[6];\n")
        self.assertIn("Fr3GearboxRecord is 0x38 bytes, not 0x34", gearbox_layout_problems(grown))

    def test_header_provenance_names_the_byte_checked_gearbox_offsets(self):
        self.assertNotIn("Gearbox layout uses the supplied report", ENGINE_HEADER)
        self.assertIn("Every Fr3GearboxRecord field from +0x14 on is byte-checked", ENGINE_HEADER)


class UnmappedEngineTagTests(unittest.TestCase):
    def test_reports_each_unmapped_tag_once_with_its_first_use(self):
        records = parse(":TYPE A\n:ADDITIONAL_BRAKING 1\n:CAPACITY 2\n:TYPE B\n:INHERIT_TYPE A\n:ADDITIONAL_BRAKING 3\n"
                        ":AEROFOIL 1\n:END\n", {"ADDITIONAL_BRAKING", "CAPACITY", "INHERIT_TYPE", "AEROFOIL"})
        self.assertEqual(unmapped_engine_tags(records), {"ADDITIONAL_BRAKING": ("A", 2), "AEROFOIL": ("B", 7)})
        self.assertEqual(unmapped_engine_tags(records[:1], {**ENGINE_FIELD_STORES, "ADDITIONAL_BRAKING": {}}), {})


def engine_tags(tags, rows):
    """Declare each tag in ENGINE_FIELD_STORES order (MAX_RPM before TORQUE_ARRAY), the table with `rows` rows."""
    lines = []
    for tag in sorted(tags, key=lambda tag: (tag == "TORQUE_ARRAY", list(ENGINE_FIELD_STORES).index(tag))):
        lines += [f":{tag}"] + [f"{rpm}.0 100.0" for rpm in range(rows)] if tag == "TORQUE_ARRAY" else [f":{tag} 1"]
    return lines


def engine_file(parents=None):
    """Mirror the demo's engine database shape: four roots that declare every mapped tag, 51 inheriting engines
    (child i declares a tag after its INHERIT_TYPE when i is below the tag's declared count in ENGINE_FIELD_COUNTS),
    and INDIGO, whose colon-less `INHERIT_TYPE DEFAULT_TRACK` line sits on line 1410 and is applied. INDIGO declares
    INDIGO_TAGS, so the children declare each of those tags once fewer than ENGINE_FIELD_COUNTS counts."""
    roots = ["DEFAULT_CLASSIC", "DEFAULT_MODERN", "DEFAULT_OFFROAD", "DEFAULT_TRACK"]
    parents = parents or [roots[i % 4] if i < 8 else f"CHILD{i - 8}" for i in range(51)]
    lines = []
    for i, name in enumerate(roots):
        lines += [f":TYPE {name}", *engine_tags(ENGINE_FIELD_STORES, 5 + i)]
    for i, parent in enumerate(parents):
        declared = [tag for tag, counts in ENGINE_FIELD_COUNTS.items()
                    if i < counts.get("declared", 0) - (tag in INDIGO_TAGS)]
        lines += [f":TYPE CHILD{i}", f":INHERIT_TYPE {parent}", *engine_tags(declared, 10)]
    lines += [":TYPE INDIGO"]
    lines += ["//"] * (1409 - len(lines)) + ["INHERIT_TYPE DEFAULT_TRACK"]
    lines += [*engine_tags(INDIGO_TAGS, 9), ":END"]
    return "\r\n".join(lines) + "\r\n"


def one_line_less(text):
    """Drop one comment line before INDIGO's colon-less line, so that the line stays on 1410 after an insertion."""
    return text.replace("//\r\n//\r\nINHERIT_TYPE DEFAULT_TRACK", "//\r\nINHERIT_TYPE DEFAULT_TRACK", 1)


def gearbox_file(tags=GEARBOX_TAGS):
    lines = []
    for i in range(14):
        lines += [f":TYPE GEAR{i}"] + [f":{tag} 0" for tag in sorted(tags)]
    return "\n".join(lines + [":END"]) + "\n"


# Mirror the demo: 72 further tyres inherit DEFAULT_ROAD, 22 DEFAULT_OFFROAD and 12 DEFAULT_TRACK.
DEMO_PARENTS = ["DEFAULT_ROAD"] * 72 + ["DEFAULT_OFFROAD"] * 22 + ["DEFAULT_TRACK"] * 12
# Mirror the demo's scalar declarations: the three defaults declare every mapped tag, and each further tyre
# declares the road grip number, radius and width, plus these extra tags (by its index in DEMO_PARENTS).
COMMON_SCALARS = ("ROAD_MAGIC_GRIP_NUMBER", "RADIUS", "WIDTH")
EXTRA_SCALARS = {**{i: ("TYRE_PATCH_LENGTH",) for i in range(4)}, 4: ("OFFROAD_MAGIC_GRIP_NUMBER",),
                 5: ("OFFROAD_MAGIC_GRIP_NUMBER",),
                 **{72 + i: ("OFFROAD_MAGIC_GRIP_NUMBER",) + (("MASS",) if i < 2 else ()) for i in range(22)}}


def tyre_file(sounds=SOUND_INFO_COUNTS, parents=DEMO_PARENTS, scalar_first=()):
    lines = []
    names = ["DEFAULT_ROAD", "DEFAULT_OFFROAD", "DEFAULT_TRACK"] + [f"TYRE{i}" for i in range(len(parents))]
    parents = [None, "DEFAULT_ROAD", "DEFAULT_ROAD", *parents]
    for i, name in enumerate(names):
        # Like the demo, scalars follow INHERIT_TYPE unless scalar_first names the record.
        inherit = [f":INHERIT_TYPE {parents[i]}"] if parents[i] else []
        tags = TYRE_SCALAR_STORES if i < 3 else COMMON_SCALARS + EXTRA_SCALARS.get(i - 3, ())
        scalars = [f":{tag} 0.3" for tag in tags]
        lines += [f":TYPE {name}"] + ([*scalars, *inherit] if name in scalar_first else [*inherit, *scalars])
        if i == 0:
            lines += [":LONGITUDINAL_COMBINED_VALUES"] + ["\t".join(["0.5"] * 11)] * 9
            lines += [":LATERAL_COMBINED_VALUES"] + ["\t".join(["0.5"] * 21)] * 10
        if i < 3:
            lines += [":VERTICAL_LOAD"] + [f"{j} 1.0" for j in range(10)]
            lines += [":CAMBER_THRUST"] + [f"{j} 0.5" for j in range(10)]
        for j in range(sounds.get(name, 0)):
            lines += ["\t:SOUND_INFO", f"\t:TYPE TYRE_SAMPLE_TYPE_{j}", "\t:VALUE 10"]
            lines += [f"\t\t{k}\t0.00" for k in range(10)] + ["\t:START_RPM\t0.00"]
    return "\r\n".join(lines + [":END"]) + "\r\n"


def brake_file(count=12, tags=BRAKE_TAGS, inherit=None):
    """Mirror the demo's brake database: `count` records, each declaring `tags` with as many values as the loader
    reads; `inherit` maps a record index to the earlier record it inherits."""
    lines = []
    for i in range(count):
        lines += [f":TYPE BRAKE{i}", "// menu_title"]
        if inherit and i in inherit:
            lines.append(f":INHERIT_TYPE BRAKE{inherit[i]}")
        lines += [f":{tag} " + " ".join(["5.0"] * len(BRAKE_FIELD_STORES[tag]["offsets"])) for tag in sorted(tags)]
    return "\r\n".join(lines + [":END"]) + "\r\n"


def car_file(count=55):
    """Mirror the demo's car database: each car references an engine, a gearbox, two tyres, a brake, a body and a setup
    of the synthetic files (52, 14, 53, 53, 12, 55 and 55 distinct ones, as CAR_REFERENCE_TARGETS counts), with six
    :CAR_PERFORMANCE lines and two :VALID_LIVERY lines. The bodies are body_file()'s BODY1..BODY6 roots and its
    BODY22..BODY70 children, whose names stay put when a test changes the derived or `early` names, so 17 bodies, as
    in the demo, are named by no car. The setups are setup_file()'s 55 records, one per car, as in the demo."""
    engines = ["DEFAULT_CLASSIC", "DEFAULT_MODERN", "DEFAULT_OFFROAD", "DEFAULT_TRACK"] + [f"CHILD{i}" for i in range(51)]
    bodies = [f"BODY{i}" for i in (*range(1, 7), *range(22, 71))]
    setups = [f"SETUP{i}" for i in range(48)] + ["MACH1_AGENT", "MUSTANG_68", "THUNDERBIRD_2002", "F100_1965",
                                                 *SETUP_DEMO_INHERITS]
    lines = []
    for i in range(count):
        lines += [f":CAR_TYPE CAR{i}", f":CAR_ENGINE_TYPE {engines[min(i, 51)]}", f":CAR_GEARBOX_TYPE GEAR{i % 14}",
                  f":CAR_FRONT_TYRE_TYPE TYRE{min(i, 52)}", f":CAR_BACK_TYRE_TYPE TYRE{53 + min(i, 52)}",
                  f":CAR_BRAKE_TYPE BRAKE{i % 12}", f":CAR_BODY_TYPE {bodies[min(i, 54)]}",
                  f":CAR_SETUP_TYPE {setups[min(i, 54)]}", ":CAR_MODEL_YEAR 1949",
                  *(f":CAR_PERFORMANCE {word} 0.2" for word in ("AGILITY", "ACCELERATION", "SPEED", "WEIGHT", "BHP",
                                                               "WEIGHT_IN_KILOS")),
                  ":VALID_LIVERY DEFAULT MODELTD", ":VALID_LIVERY A MODELAA"]
    return "\r\n".join(lines + [":END"]) + "\r\n"


def setup_tag_line(tag, value="0.5", rows=2):
    """One setup tag line with as many comma-separated values as its handler reads; MASS's first is BALLAST. A
    GEARING_ARRAY has `rows` rows with indices -1, 0, ... as the demo's do."""
    entry = SETUP_FIELD_STORES.get(tag) or SETUP_MAPPED_HANDLERS.get(tag) or SETUP_DISPATCH_ONLY[tag]
    words, count = setup_value_counts(entry)
    if "block" in entry:
        return [f":{tag} {rows}", *(f"\t{index}, {2.5 + index:.2f}" for index in range(-1, rows - 1))]
    return [f":{tag} " + ", ".join(["BALLAST"] * words + [value] * count)]


def setup_gearing_rows(i):
    """How many GEARING_ARRAY rows root i of setup_file() declares: 6 for the first five, 8 for the next five and 7
    for the rest, the demo's counts."""
    return 6 if i < 5 else 8 if i < 10 else 7


def setup_file(gearing=52, masses=52, stray_line=1592, early=None):
    """Mirror the demo's setup database: 52 roots that declare every dispatched tag (the first `gearing` a
    GEARING_ARRAY, with the demo's row counts and indices, the first `masses` a MASS line), the last F100_1965, whose
    `/ F150 1998` line sits on stray_line, then the demo's three inheriting setups: MACH1_SIXTY and THUNDERBIRD_MOVIE
    declare MASS after INHERIT_TYPE and MUSTANG_68B SUSPENSION_MIN_EXTENSION, or, when `early`, before it."""
    roots = [f"SETUP{i}" for i in range(48)] + ["MACH1_AGENT", "MUSTANG_68", "THUNDERBIRD_2002", "F100_1965"]
    lines = []
    for i, name in enumerate(roots):
        lines.append(f":CAR_TYPE {name}")
        for tag in sorted(SETUP_FIELD_STORES.keys() | SETUP_MAPPED_HANDLERS.keys() | SETUP_DISPATCH_ONLY.keys()):
            if (tag == "GEARING_ARRAY" and i >= gearing) or (tag == "MASS" and i >= masses):
                continue
            lines += setup_tag_line(tag, rows=setup_gearing_rows(i))
    lines += ["//"] * (stray_line - 1 - len(lines)) + ["/ F150 1998"]
    for child, parent in SETUP_DEMO_INHERITS.items():
        declared = setup_tag_line("SUSPENSION_MIN_EXTENSION", "-0.7") if child == "MUSTANG_68B" else \
            setup_tag_line("MASS", "2.0")
        inherit = [f":INHERIT_TYPE {parent}"]
        lines += [f":CAR_TYPE {child}", *((declared + inherit) if early == child else (inherit + declared))]
    return "\r\n".join(lines + [":END"]) + "\r\n"


class VerifyTextDatabaseTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.game = Path(directory.name)
        (self.game / "DATA/ASCII/CARS").mkdir(parents=True)
        self.write("engines", engine_file())
        self.write("gearboxes", gearbox_file())
        self.write("tyres", tyre_file())
        self.write("cars", car_file())
        self.write("brakes", brake_file())
        self.write("bodies", body_file())
        self.write("setups", setup_file())

    def write(self, stem, text):
        (self.game / text_database.DATABASES[stem]).write_text(text, newline="")

    def test_synthetic_counts_pass(self):
        summary = verify_text_databases(self.game, TAGS)
        self.assertEqual(summary["engine_records"], 56)
        self.assertEqual(summary["gearbox_records"], 14)
        self.assertEqual(summary["torque_arrays"], 43)
        self.assertEqual(summary["torque_rows"], [5, 10])
        self.assertEqual(summary["engine_inheritances"], 51)
        self.assertEqual(summary["untagged_lines"], [{"record": "INDIGO", "line": 1410, "tokens": ["INHERIT_TYPE", "DEFAULT_TRACK"]}])
        self.assertEqual(summary["tyre_records"], 109)
        self.assertEqual(summary["tyre_inheritances"], 108)
        self.assertEqual(summary["tyre_tables"], TYRE_TABLES)
        self.assertEqual(summary["tyre_table_sources"], TYRE_TABLE_SOURCES)
        self.assertEqual(summary["engine_effective_field_records"], 52)
        self.assertEqual(summary["engine_applied_untagged_inherits"], ["INDIGO"])
        self.assertEqual(summary["gearbox_mapped_tags"], 9)
        self.assertEqual(summary["engine_effective_field_counts"], ENGINE_FIELD_COUNTS)
        self.assertEqual(summary["indigo_dependent_tags"],
                         sorted(set(ENGINE_FIELD_STORES) - set(INDIGO_TAGS)))
        self.assertEqual(summary["tyre_effective_scalar_records"], 108)
        self.assertEqual(summary["tyre_effective_scalar_counts"], TYRE_SCALAR_COUNTS)
        self.assertEqual(summary["sound_info_entries"], 40)
        self.assertEqual(summary["sound_info_per_record"], SOUND_INFO_COUNTS)
        self.assertEqual(summary["car_records"], 55)
        self.assertEqual(summary["car_mapped_references"], 7)
        self.assertEqual(summary["car_reference_targets"], CAR_REFERENCE_TARGETS)
        self.assertEqual((summary["brake_records"], summary["brake_mapped_tags"], summary["brake_inheritances"]),
                         (12, 4, 0))
        self.assertEqual(summary["brake_tags"], sorted(BRAKE_TAGS))

    def test_read_database_records_sound_info(self):
        records = read_database(self.game, text_database.DATABASES["tyres"], TAGS, sound_info=True)["records"]
        entry = records[0]["sound_info"][0]
        self.assertEqual((entry["type"], entry["value_count"], len(entry["rows"]), entry["start_rpm"]),
                         ("TYRE_SAMPLE_TYPE_0", 10, 10, 0.0))

    def test_read_database_records_identity(self):
        database = read_database(self.game, text_database.DATABASES["gearboxes"], TAGS)
        data = (self.game / text_database.DATABASES["gearboxes"]).read_bytes()
        self.assertEqual(database["source"], "DATA/ASCII/CARS/GEARDATA.DAT")
        self.assertEqual(database["sha256"], hashlib.sha256(data).hexdigest())
        self.assertEqual(len(database["records"]), 14)

    def test_reject_missing_gearbox_tag(self):
        self.write("gearboxes", gearbox_file(GEARBOX_TAGS - {"DIFF_TYPE"}))
        with self.assertRaisesRegex(ValueError, "Gearbox tag set mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_sound_entry_count(self):
        self.write("tyres", tyre_file({**SOUND_INFO_COUNTS, "DEFAULT_TRACK": 11}))
        with self.assertRaisesRegex(ValueError, "Sound entry count mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_tyre_table_shape(self):
        self.write("tyres", tyre_file().replace("\t".join(["0.5"] * 11) + "\r\n", "", 1))
        with self.assertRaisesRegex(ValueError, "Tyre table dimensions mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_tyre_table_source(self):
        self.write("tyres", tyre_file(parents=["DEFAULT_ROAD"] * 73 + ["DEFAULT_OFFROAD"] * 21 + ["DEFAULT_TRACK"] * 12))
        with self.assertRaisesRegex(ValueError, "Tyre table source mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_main_writes_resolved_tables(self):
        output = self.game / "out"
        argv = ["text_database.py", str(self.game), "--output", str(output),
                "--tags", str(text_database.REPO_ROOT / "analysis/tags.json")]
        with mock.patch.object(sys, "argv", argv), mock.patch("builtins.print"):
            text_database.main()
        tyres = json.loads((output / "tyres.json").read_text())
        expected = read_database(self.game, text_database.DATABASES["tyres"], TAGS, sound_info=True)
        self.assertEqual(list(tyres), ["source", "sha256", "records", "resolved_tables", "table_provenance",
                                       "effective_scalars"])
        self.assertEqual(tyres["records"], expected["records"])
        self.assertEqual(tyres["resolved_tables"], resolve_tyre_tables(expected["records"]))
        self.assertEqual(tyres["resolved_tables"]["TYRE100"]["VERTICAL_LOAD"], "DEFAULT_TRACK")
        # The keys written before table_provenance existed keep their exact bytes.
        text = (output / "tyres.json").read_text()
        legacy = {key: tyres[key] for key in ("source", "sha256", "records", "resolved_tables")}
        self.assertTrue(text.startswith(json.dumps(legacy, indent=2, allow_nan=False)[:-2] + ",\n"))
        self.assertEqual(tyres["table_provenance"], tyre_table_provenance(expected["records"]))
        self.assertEqual(tyres["table_provenance"]["TYRE100"]["VERTICAL_LOAD"],
                         {"source": "DEFAULT_TRACK", "path": ["TYRE100", "DEFAULT_TRACK"], "source_line": 490,
                          "accessor": "0x00523e50", "record_offset": "0x4c"})
        self.assertEqual(len(tyres["table_provenance"]), 109)
        self.assertTrue(all(len(tables) == 5 for tables in tyres["table_provenance"].values()))
        self.assertEqual(tyres["effective_scalars"], effective_scalars(expected["records"]))
        self.assertEqual(len(tyres["effective_scalars"]), 108)
        self.assertNotIn("DEFAULT_ROAD", tyres["effective_scalars"])
        self.assertEqual(tyres["effective_scalars"]["TYRE100"]["fields"]["MASS"]["path"], ["TYRE100", "DEFAULT_TRACK"])
        engines = json.loads((output / "engines.json").read_text())
        self.assertNotIn("resolved_tables", engines)
        records = read_database(self.game, text_database.DATABASES["engines"], TAGS)["records"]
        self.assertEqual(list(engines), ["source", "sha256", "records", "effective_fields",
                                         "untagged_inherit_consequences"])
        self.assertEqual(engines["effective_fields"], effective_engine_fields(records))
        self.assertEqual(len(engines["effective_fields"]), 52)
        self.assertEqual(engines["effective_fields"]["INDIGO"]["inherit_type"],
                         {"line": 1410, "parent": "DEFAULT_TRACK", "colon": False, "basis": BASIS})
        self.assertEqual(engines["effective_fields"]["INDIGO"]["overwritten"], [])
        self.assertEqual(engines["records"][-1]["untagged"],
                         [{"line": 1410, "tokens": ["INHERIT_TYPE", "DEFAULT_TRACK"]}])
        self.assertNotIn("INHERIT_TYPE", engines["records"][-1]["fields"])
        self.assertEqual(engines["untagged_inherit_consequences"], untagged_inherit_consequences(records))
        self.assertEqual(list(engines["untagged_inherit_consequences"]), ["INDIGO"])
        self.assertEqual(engines["untagged_inherit_consequences"]["INDIGO"]["status"], "applied")
        self.assertEqual(engines["untagged_inherit_consequences"]["INDIGO"]["basis"], BASIS)
        self.assertEqual(engines["effective_fields"]["CHILD45"]["fields"]["TORQUE_ARRAY"]["path"],
                         ["CHILD45", "CHILD37"])

    def test_reject_bad_table_provenance(self):
        def tampered(records):
            provenance = tyre_table_provenance(records)
            provenance["TYRE100"]["VERTICAL_LOAD"]["source_line"] += 1
            return provenance
        with mock.patch.object(text_database, "tyre_table_provenance", tampered), \
                self.assertRaisesRegex(ValueError, "does not declare the table on source_line: TYRE100 VERTICAL_LOAD"):
            verify_text_databases(self.game, TAGS)

    def test_reject_sources_that_disagree_with_inherit_type(self):
        # Swapping two sources keeps the per-table counts, so only the independent resolution catches it.
        def tampered(records):
            resolved = resolve_tyre_tables(records)
            resolved["TYRE0"]["VERTICAL_LOAD"], resolved["TYRE100"]["VERTICAL_LOAD"] = "DEFAULT_TRACK", "DEFAULT_ROAD"
            return resolved
        with mock.patch.object(text_database, "resolve_tyre_tables", tampered), \
                self.assertRaisesRegex(ValueError, "resolved_tables disagrees with INHERIT_TYPE resolved in file order"):
            verify_text_databases(self.game, TAGS)

    def test_reject_scalar_before_inherit_type(self):
        self.write("tyres", tyre_file(scalar_first={"TYRE5"}))
        with self.assertRaisesRegex(ValueError, "Tyre scalars declared before INHERIT_TYPE: TYRE5"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_effective_scalar_records(self):
        def tampered(records):
            entries = effective_scalars(records)
            del entries["TYRE5"]
            return entries
        with mock.patch.object(text_database, "effective_scalars", tampered), \
                self.assertRaisesRegex(ValueError, "Tyre effective scalar record set mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_effective_scalars_that_disagree_with_the_independent_derivation(self):
        # Pointing one field at another source keeps every status count, so only the derivation catches it.
        def tampered(records):
            entries = effective_scalars(records)
            entries["TYRE100"]["fields"]["MASS"].update(source="DEFAULT_ROAD", source_line=7)
            return entries
        with mock.patch.object(text_database, "effective_scalars", tampered), \
                self.assertRaisesRegex(ValueError, "disagrees with the parent-first derivation: TYRE100 MASS"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_effective_scalar_counts(self):
        self.write("tyres", tyre_file().replace(":TYPE TYRE0\r\n:INHERIT_TYPE DEFAULT_ROAD\r\n",
                                                ":TYPE TYRE0\r\n:INHERIT_TYPE DEFAULT_ROAD\r\n:MASS 1.0\r\n"))
        with self.assertRaisesRegex(ValueError, "Tyre effective scalar counts mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_unmapped_scalar_tag(self):
        self.write("tyres", tyre_file().replace(":TYPE TYRE7\r\n:INHERIT_TYPE DEFAULT_ROAD\r\n",
                                                ":TYPE TYRE7\r\n:INHERIT_TYPE DEFAULT_ROAD\r\n:LOCATION_TYPE FRONT\r\n"))
        with self.assertRaisesRegex(ValueError, "Tyre scalar tags without a byte-checked store: TYRE7"):
            verify_text_databases(self.game, TAGS)

    def test_reject_scalar_store_without_evidence(self):
        evidence = [site for site in load_field_evidence() if site["va"] != 0x00523a35]
        with self.assertRaisesRegex(ValueError, "Tyre scalar stores lack byte-checked evidence: WIDTH \\+ 0x30"):
            verify_text_databases(self.game, TAGS, evidence)

    def test_reads_the_committed_evidence_by_default(self):
        with mock.patch.object(text_database, "load_field_evidence", return_value=[]), \
                self.assertRaisesRegex(ValueError, "Engine stores lack byte-checked evidence"):
            verify_text_databases(self.game, TAGS)
        tyre_only = [site for site in load_field_evidence() if site["va"] >= text_database.TYRE_LOADER_SPAN[0]]
        with self.assertRaisesRegex(ValueError, "Engine stores lack byte-checked evidence: LOCATION_TYPE compare"):
            verify_text_databases(self.game, TAGS, tyre_only)
        # INDIGO's applied line also rests on data sites above the tyre loader.
        engine_only = [site for site in load_field_evidence() if site["va"] < text_database.TYRE_LOADER_SPAN[0]
                       or site["va"] in INDIGO_EVIDENCE_SITES]
        with self.assertRaisesRegex(ValueError, "Tyre scalar stores lack byte-checked evidence"):
            verify_text_databases(self.game, TAGS, engine_only)

    def test_reject_unmapped_engine_tag(self):
        self.write("engines", engine_file().replace(":TYPE DEFAULT_MODERN\r\n",
                                                    ":TYPE DEFAULT_MODERN\r\n:ADDITIONAL_BRAKING 0.5\r\n"))
        with self.assertRaisesRegex(ValueError, "Engine tags without a byte-checked store: ADDITIONAL_BRAKING "
                                                "\\(first in DEFAULT_MODERN, line 28\\)"):
            verify_text_databases(self.game, TAGS | {"ADDITIONAL_BRAKING"})

    def test_reject_engine_store_without_evidence(self):
        evidence = [site for site in load_field_evidence() if site["va"] != 0x00522a76]
        with self.assertRaisesRegex(ValueError, "Engine stores lack byte-checked evidence: MAX_RPM \\+ 0x30"):
            verify_text_databases(self.game, TAGS, evidence)

    def test_reject_engine_id_or_header_disagreement(self):
        with self.assertRaisesRegex(ValueError, "Engine stores lack byte-checked evidence: CAPACITY: analysis/tags.json"):
            verify_text_databases(self.game, TAGS, tag_ids={**load_tag_ids(), "CAPACITY": 0x38})
        header = load_layout_header().replace("    float max_fuel_flow;\n    float max_delta_fuel_flow;\n",
                                              "    float max_delta_fuel_flow;\n    float max_fuel_flow;\n")
        with self.assertRaisesRegex(ValueError, "disagree with recovered/fr3_database_layouts.h: MAX_FUELFLOW"):
            verify_text_databases(self.game, TAGS, header=header)

    def test_reject_gearbox_store_without_evidence(self):
        evidence = [site for site in load_field_evidence() if site["va"] != 0x00523388]
        with self.assertRaisesRegex(ValueError, "Gearbox stores lack byte-checked evidence: DRIVE_SPLIT \\+ 0x20"):
            verify_text_databases(self.game, TAGS, evidence)

    def test_reject_gearbox_id_or_header_disagreement(self):
        with self.assertRaisesRegex(ValueError, "Gearbox stores lack byte-checked evidence: DRIVE_TYPE: analysis/tags"):
            verify_text_databases(self.game, TAGS, tag_ids={**load_tag_ids(), "DRIVE_TYPE": 0x78})
        header = load_layout_header().replace("    uint32_t differential_type;\n    uint32_t drive_type;\n",
                                              "    uint32_t drive_type;\n    uint32_t differential_type;\n")
        with self.assertRaisesRegex(ValueError, "Gearbox stores disagree with recovered/fr3_database_layouts.h: DIFF_TYPE"):
            verify_text_databases(self.game, TAGS, header=header)

    def test_reject_gearbox_tag_without_a_mapping(self):
        stores = {tag: entry for tag, entry in GEARBOX_FIELD_STORES.items() if tag != "TORQUE_SHIFT"}
        with mock.patch.object(text_database, "GEARBOX_FIELD_STORES", stores):
            with self.assertRaisesRegex(ValueError, "GEARBOX_FIELD_STORES does not cover exactly GEARBOX_TAGS: "
                                                    "unmapped TORQUE_SHIFT"):
                verify_text_databases(self.game, TAGS)

    def test_reject_engine_field_before_inherit_type(self):
        self.write("engines", one_line_less(engine_file().replace(":TYPE CHILD40\r\n:INHERIT_TYPE CHILD32\r\n",
                                                                  ":TYPE CHILD40\r\n:CAPACITY 2\r\n:INHERIT_TYPE CHILD32\r\n")))
        with self.assertRaisesRegex(ValueError, "Engine fields declared before INHERIT_TYPE: CHILD40"):
            verify_text_databases(self.game, TAGS)

    def test_reject_torque_array_without_its_own_max_rpm(self):
        # CHILD37's table now comes before its MAX_RPM, so it is parsed with the MAX_RPM copied from its parent;
        # CHILD45 inherits that table.
        text = engine_file()
        start = text.index(":TYPE CHILD37\r\n")
        record = text[start:text.index(":TYPE CHILD38\r\n")]
        moved = record.replace(":MAX_RPM 1\r\n", "") + ":MAX_RPM 1\r\n"
        self.write("engines", text.replace(record, moved))
        with self.assertRaisesRegex(ValueError, "TORQUE_ARRAY parsed without its record's own MAX_RPM: CHILD37 \\(from "
                                                "CHILD37\\), CHILD45 \\(from CHILD37\\)"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_engine_field_counts(self):
        self.write("engines", one_line_less(engine_file().replace(
            ":TYPE CHILD50\r\n:INHERIT_TYPE CHILD42\r\n:TORQUE_MODIFIER 1\r\n",
            ":TYPE CHILD50\r\n:INHERIT_TYPE CHILD42\r\n:TORQUE_MODIFIER 1\r\n:CAPACITY 1\r\n")))
        with self.assertRaisesRegex(ValueError, "Engine effective field counts mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_engine_fields_that_disagree_with_the_independent_derivation(self):
        # Pointing one field at another source keeps every status count, so only the derivation catches it.
        def tampered(records, evidence=None):
            entries = effective_engine_fields(records, evidence)
            entries["CHILD45"]["fields"]["CAPACITY"].update(source="DEFAULT_MODERN", source_line=28)
            return entries
        with mock.patch.object(text_database, "effective_engine_fields", tampered), \
                self.assertRaisesRegex(ValueError, "disagrees with the parent-first derivation: CHILD45 CAPACITY"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_engine_effective_records(self):
        def tampered(records, evidence=None):
            entries = effective_engine_fields(records, evidence)
            del entries["CHILD7"]
            return entries
        with mock.patch.object(text_database, "effective_engine_fields", tampered), \
                self.assertRaisesRegex(ValueError, "Engine effective field record set mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_missing_indigo_consequence(self):
        self.write("engines", engine_file().replace("//\r\nINHERIT_TYPE DEFAULT_TRACK\r\n", "//\r\nINHERIT_TYPE LATER\r\n"))
        with self.assertRaisesRegex(ValueError, "Refusing to apply INDIGO's colon-less INHERIT_TYPE line: the allow-list "
                                                "names line 1410: INHERIT_TYPE DEFAULT_TRACK, the file has line 1410: "
                                                "INHERIT_TYPE LATER"):
            verify_text_databases(self.game, TAGS)

    def test_reject_indigo_line_without_its_evidence(self):
        evidence = [site for site in load_field_evidence() if site["va"] != INDIGO_EVIDENCE_SITES[0]]
        with self.assertRaisesRegex(ValueError, "Refusing to apply INDIGO's colon-less INHERIT_TYPE line: its static "
                                                f"instruction evidence lacks field-evidence.json sites "
                                                f"0x{INDIGO_EVIDENCE_SITES[0]:08x}"):
            verify_text_databases(self.game, TAGS, evidence=evidence)

    def test_reject_wrong_engine_count(self):
        self.write("engines", engine_file().replace(":TYPE CHILD49\r\n:INHERIT_TYPE CHILD41\r\n:TORQUE_MODIFIER 1\r\n", ""))
        with self.assertRaisesRegex(ValueError, "Engine record count mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_car_count(self):
        self.write("cars", car_file(54))
        with self.assertRaisesRegex(ValueError, "Car record count mismatch: 54"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_car_performance_count(self):
        self.write("cars", car_file().replace(":CAR_PERFORMANCE SPEED 0.2\r\n", "", 1))
        with self.assertRaisesRegex(ValueError, r"CAR_PERFORMANCE entries per car mismatch: \[5, 6\]"):
            verify_text_databases(self.game, TAGS)

    def test_reject_wrong_car_reference_targets(self):
        self.write("cars", car_file().replace(":CAR_GEARBOX_TYPE GEAR13\r\n", ":CAR_GEARBOX_TYPE GEAR12\r\n"))
        with self.assertRaisesRegex(ValueError, "Car reference target counts mismatch"):
            verify_text_databases(self.game, TAGS)

    def test_reject_dangling_or_case_only_car_reference(self):
        self.write("cars", car_file().replace(":CAR_ENGINE_TYPE CHILD3\r\n", ":CAR_ENGINE_TYPE CHILD99\r\n"))
        with self.assertRaisesRegex(TextDatabaseError, "'CHILD99' matches no engines record"):
            verify_text_databases(self.game, TAGS)
        self.write("cars", car_file().replace(":CAR_ENGINE_TYPE CHILD3\r\n", ":CAR_ENGINE_TYPE child3\r\n"))
        with self.assertRaisesRegex(ValueError, "Car references that match only ignoring case: CAR7 CAR_ENGINE_TYPE"):
            verify_text_databases(self.game, TAGS)

    def test_reject_dangling_case_only_or_uncounted_brake_reference(self):
        self.write("cars", car_file().replace(":CAR_BRAKE_TYPE BRAKE3\r\n", ":CAR_BRAKE_TYPE BRAKE99\r\n", 1))
        with self.assertRaisesRegex(TextDatabaseError, "car 'CAR3' :CAR_BRAKE_TYPE 'BRAKE99' matches no brakes record"):
            verify_text_databases(self.game, TAGS)
        self.write("cars", car_file().replace(":CAR_BRAKE_TYPE BRAKE3\r\n", ":CAR_BRAKE_TYPE brake3\r\n", 1))
        with self.assertRaisesRegex(ValueError, "Car references that match only ignoring case: CAR3 CAR_BRAKE_TYPE"):
            verify_text_databases(self.game, TAGS)
        # Every car naming BRAKE11 names BRAKE10 instead: 11 brakes are referenced, not the demo's 12.
        self.write("cars", car_file().replace(":CAR_BRAKE_TYPE BRAKE11\r\n", ":CAR_BRAKE_TYPE BRAKE10\r\n"))
        with self.assertRaisesRegex(ValueError, "Car reference target counts mismatch: .*'CAR_BRAKE_TYPE': 11"):
            verify_text_databases(self.game, TAGS)

    def test_reject_brake_reference_without_evidence(self):
        evidence = [site for site in load_field_evidence() if site["va"] != 0x00581954]
        with self.assertRaisesRegex(ValueError, "Car references lack byte-checked evidence: CAR_BRAKE_TYPE message "
                                                "string: no byte-checked data \"Can't find %s brake data\" at 0x00581954"):
            verify_text_databases(self.game, TAGS, evidence)

    def test_reject_car_reference_without_evidence(self):
        evidence = [site for site in load_field_evidence() if site["va"] != 0x00520f1b]
        with self.assertRaisesRegex(ValueError, "Car references lack byte-checked evidence: CAR_FRONT_TYRE_TYPE lookup "
                                                "call: no byte-checked car loader site at 0x00520f1b"):
            verify_text_databases(self.game, TAGS, evidence)

    def test_main_writes_cars_with_their_references(self):
        output = self.game / "out"
        argv = ["text_database.py", str(self.game), "--output", str(output),
                "--tags", str(text_database.REPO_ROOT / "analysis/tags.json")]
        with mock.patch.object(sys, "argv", argv), mock.patch("builtins.print"):
            text_database.main()
        cars = json.loads((output / "cars.json").read_text())
        expected = read_database(self.game, text_database.DATABASES["cars"], TAGS)
        self.assertEqual(list(cars), ["source", "sha256", "records", "references"])
        self.assertEqual((cars["source"], cars["sha256"]), (expected["source"], expected["sha256"]))
        self.assertEqual(cars["records"], expected["records"])
        self.assertEqual(len(cars["references"]), 55)
        self.assertEqual(cars["references"]["CAR0"]["CAR_FRONT_TYRE_TYPE"],
                         {"name": "TYRE0", "line": 4, "database": "tyres", "target": "TYRE0", "target_line": 680,
                          "match": "exact", "lookup": "0x005240e0", "record_offset": "0x1b4", "basis": BYTE_CHECKED})
        self.assertEqual(cars["references"]["CAR0"]["CAR_BRAKE_TYPE"],
                         {"name": "BRAKE0", "line": 6, "database": "brakes", "target": "BRAKE0", "target_line": 1,
                          "match": "exact", "lookup": "0x00520a20", "record_offset": "0x198", "basis": BYTE_CHECKED})
        self.assertEqual(list(cars["references"]["CAR0"]), list(CAR_REFERENCE_STORES))
        self.assertEqual(car_reference_targets(cars["references"]), CAR_REFERENCE_TARGETS)


CAR = """// Banner
:CAR_TYPE MODEL_T
:CAR_ENGINE_TYPE MODEL_T
:CAR_GEARBOX_TYPE ROAD_OLD
:CAR_FRONT_TYRE_TYPE ROAD_R385x140
:CAR_BACK_TYRE_TYPE ROAD_R385x141
:CAR_BODY_TYPE 46_CONVERTIBLE
:CAR_PERFORMANCE AGILITY 0.5
:CAR_PERFORMANCE SPEED 0.2

:CAR_MODEL_YEAR 1949
:VALID_LIVERY DEFAULT MODELTD
:VALID_LIVERY A MODELAA
:CAR_PERFORMANCE BHP 40.0
:CAR_BRAKE_TYPE VINTAGE
:CAR_SETUP_TYPE MODEL_T
:END\t\t
"""


class ParseCarTests(unittest.TestCase):
    def reject(self, text, line, fragment):
        with self.assertRaises(TextDatabaseError) as caught:
            parse_cars(text, TAGS)
        self.assertEqual(caught.exception.line, line)
        self.assertIn(fragment, str(caught.exception))

    def test_valid(self):
        records = parse_cars(CAR.replace("\n", "\r\n").encode("ascii"), TAGS)
        self.assertEqual(len(records), 1)
        car = records[0]
        self.assertEqual((car["type"], car["line"]), ("MODEL_T", 2))
        self.assertEqual(car["fields"]["CAR_FRONT_TYRE_TYPE"], {"line": 5, "values": ["ROAD_R385x140"], "rows": []})
        self.assertEqual(car["fields"]["CAR_BODY_TYPE"]["values"], ["46_CONVERTIBLE"])
        self.assertEqual(car["fields"]["CAR_MODEL_YEAR"]["values"], [1949])
        self.assertEqual(car["untagged"], [])

    def test_repeated_tags_are_kept_in_file_order(self):
        car = parse_cars(CAR, TAGS)[0]
        self.assertNotIn("CAR_PERFORMANCE", car["fields"])
        self.assertNotIn("VALID_LIVERY", car["fields"])
        self.assertEqual(car["repeated"], {
            "CAR_PERFORMANCE": [{"line": 8, "values": ["AGILITY", 0.5]}, {"line": 9, "values": ["SPEED", 0.2]},
                                {"line": 14, "values": ["BHP", 40.0]}],
            "VALID_LIVERY": [{"line": 12, "values": ["DEFAULT", "MODELTD"]}, {"line": 13, "values": ["A", "MODELAA"]}]})

    def test_other_databases_are_parsed_as_before(self):
        records = parse(":TYPE A\n:CAPACITY 1\n:END\n", TAGS)
        self.assertEqual(records, [{"type": "A", "line": 1, "fields": {"CAPACITY": {"line": 2, "values": [1], "rows": []}},
                                    "untagged": []}])
        with self.assertRaises(TextDatabaseError) as caught:
            parse(":TYPE A\n:CAR_PERFORMANCE AGILITY 0.5\n:CAR_PERFORMANCE SPEED 0.2\n:END\n", TAGS)
        self.assertIn("duplicate tag 'CAR_PERFORMANCE'", str(caught.exception))

    def test_unknown_tag(self):
        self.reject(CAR.replace(":CAR_MODEL_YEAR", ":CAR_MODEL_YEARS"), 11, "unknown tag 'CAR_MODEL_YEARS'")

    def test_untagged_line(self):
        self.reject(CAR.replace(":CAR_MODEL_YEAR", "CAR_MODEL_YEAR"), 11, "line does not start with a :TAG")
        self.reject(CAR.replace(":CAR_MODEL_YEAR 1949", "1949"), 11, "line does not start with a :TAG")

    def test_tag_without_a_value(self):
        self.reject(CAR.replace(":CAR_MODEL_YEAR 1949", ":CAR_MODEL_YEAR"), 11, ":CAR_MODEL_YEAR has no value")

    def test_record_without_car_type(self):
        self.reject(CAR.replace(":CAR_TYPE MODEL_T\n", ""), 2, "content before the first :CAR_TYPE")
        self.reject(CAR.replace(":CAR_TYPE", ":TYPE"), 2, "content before the first :CAR_TYPE")
        self.reject(CAR.replace(":CAR_MODEL_YEAR 1949", ":TYPE MODEL_A"), 11, "unknown tag 'TYPE'")

    def test_non_repeating_tag_that_repeats(self):
        self.reject(CAR.replace(":CAR_MODEL_YEAR 1949", ":CAR_MODEL_YEAR 1949\n:CAR_MODEL_YEAR 1950"), 12,
                    "duplicate tag 'CAR_MODEL_YEAR' in record 'MODEL_T'")
        self.reject(CAR.replace(":CAR_GEARBOX_TYPE ROAD_OLD", ":CAR_GEARBOX_TYPE ROAD_OLD\n:CAR_GEARBOX_TYPE ROAD_NEW"),
                    5, "duplicate tag 'CAR_GEARBOX_TYPE'")

    def test_name_length_follows_the_loader_name_read(self):
        self.assertEqual(text_database.CAR_NAME_BYTES, 0x20)
        name = "N" * 31
        self.assertEqual(parse_cars(CAR.replace("CAR_TYPE MODEL_T", "CAR_TYPE " + name), TAGS)[0]["type"], name)
        self.reject(CAR.replace("CAR_TYPE MODEL_T", "CAR_TYPE " + "N" * 32), 2, "does not fit char[32]")

    def test_reference_takes_one_name(self):
        self.reject(CAR.replace(":CAR_ENGINE_TYPE MODEL_T", ":CAR_ENGINE_TYPE MODEL_T V8"), 3,
                    ":CAR_ENGINE_TYPE needs exactly one name")
        self.reject(CAR.replace(":CAR_ENGINE_TYPE MODEL_T", ":CAR_ENGINE_TYPE MODEL-T"), 3,
                    ":CAR_ENGINE_TYPE needs exactly one name")
        car = parse_cars(CAR.replace(":CAR_ENGINE_TYPE MODEL_T", ":CAR_ENGINE_TYPE 1949"), TAGS)[0]
        self.assertEqual(car["fields"]["CAR_ENGINE_TYPE"]["values"], ["1949"])

    def test_car_performance_needs_a_word_and_a_number(self):
        self.reject(CAR.replace(":CAR_PERFORMANCE SPEED 0.2", ":CAR_PERFORMANCE SPEED"), 9,
                    ":CAR_PERFORMANCE needs one word and one number")
        self.reject(CAR.replace(":CAR_PERFORMANCE SPEED 0.2", ":CAR_PERFORMANCE 0.2 SPEED"), 9,
                    ":CAR_PERFORMANCE needs one word and one number")
        self.reject(CAR.replace(":CAR_PERFORMANCE SPEED 0.2", ":CAR_PERFORMANCE SPEED 0.2 1"), 9,
                    ":CAR_PERFORMANCE needs one word and one number")

    def test_missing_end(self):
        self.reject(CAR.replace(":END", ""), 18, "missing :END")


def target_records(text):
    """Parse the targets a car resolves against from one `:TYPE` list per database."""
    return {name: parse(f"{records}\n:END\n", TAGS) for name, records in text.items()}


TARGETS = {"engines": ":TYPE DEFAULT\n:TYPE MODEL_T", "gearboxes": ":TYPE ROAD_OLD",
           "tyres": ":TYPE DEFAULT_ROAD\n:TYPE ROAD_R385x140\n:TYPE ROAD_R385x141", "brakes": ":TYPE CLASSIC\n:TYPE VINTAGE",
           "bodies": ":TYPE 46_FORDOR\n:TYPE 46_CONVERTIBLE", "setups": ":TYPE MODEL_A\n:TYPE MODEL_T"}
BASES = {tag: BYTE_CHECKED for tag in CAR_REFERENCE_STORES}


class ResolveCarReferenceTests(unittest.TestCase):
    def resolve(self, car=CAR, targets=None, bases=BASES):
        return resolve_car_references(parse_cars(car, TAGS), target_records({**TARGETS, **(targets or {})}), bases)

    def test_each_reference_names_its_source_target_lookup_and_basis(self):
        references = self.resolve()["MODEL_T"]
        self.assertEqual(list(references), list(CAR_REFERENCE_STORES))
        self.assertEqual(references["CAR_ENGINE_TYPE"],
                         {"name": "MODEL_T", "line": 3, "database": "engines", "target": "MODEL_T", "target_line": 2,
                          "match": "exact", "lookup": "0x00522d70", "record_offset": "0x1a8", "basis": BYTE_CHECKED})
        self.assertEqual({tag: (entry["target"], entry["target_line"], entry["lookup"], entry["record_offset"])
                          for tag, entry in references.items()},
                         {"CAR_ENGINE_TYPE": ("MODEL_T", 2, "0x00522d70", "0x1a8"),
                          "CAR_GEARBOX_TYPE": ("ROAD_OLD", 1, "0x005234b0", "0x1ac"),
                          "CAR_FRONT_TYRE_TYPE": ("ROAD_R385x140", 2, "0x005240e0", "0x1b4"),
                          "CAR_BACK_TYRE_TYPE": ("ROAD_R385x141", 3, "0x005240e0", "0x1b8"),
                          "CAR_BRAKE_TYPE": ("VINTAGE", 2, "0x00520a20", "0x198"),
                          "CAR_BODY_TYPE": ("46_CONVERTIBLE", 2, "0x005202b0", "0x194"),
                          "CAR_SETUP_TYPE": ("MODEL_T", 2, "0x00524ae0", "0x19c")})
        self.assertEqual(references["CAR_BRAKE_TYPE"]["line"], 15)
        self.assertEqual(references["CAR_BODY_TYPE"],
                         {"name": "46_CONVERTIBLE", "line": 7, "database": "bodies", "target": "46_CONVERTIBLE",
                          "target_line": 2, "match": "exact", "lookup": "0x005202b0", "record_offset": "0x194",
                          "basis": BYTE_CHECKED})
        self.assertEqual(references["CAR_SETUP_TYPE"],
                         {"name": "MODEL_T", "line": 16, "database": "setups", "target": "MODEL_T", "target_line": 2,
                          "match": "exact", "lookup": "0x00524ae0", "record_offset": "0x19c", "basis": BYTE_CHECKED})

    def test_names_match_ignoring_case_of_a_to_z_only(self):
        entry = self.resolve(CAR.replace(":CAR_GEARBOX_TYPE ROAD_OLD", ":CAR_GEARBOX_TYPE road_old"))["MODEL_T"]
        self.assertEqual((entry["CAR_GEARBOX_TYPE"]["target"], entry["CAR_GEARBOX_TYPE"]["match"]),
                         ("ROAD_OLD", "ignoring case"))
        self.assertEqual(text_database.fold_name("ROAD_R385X140"), "road_r385x140")

    def test_missing_record_is_refused(self):
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"gearboxes": ":TYPE ROAD_NEW"})
        self.assertEqual(caught.exception.line, 4)
        self.assertIn("car 'MODEL_T' :CAR_GEARBOX_TYPE 'ROAD_OLD' matches no gearboxes record", str(caught.exception))

    def test_ambiguous_record_is_refused(self):
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"tyres": ":TYPE ROAD_R385x140\n:TYPE ROAD_R385X140\n:TYPE ROAD_R385x141"})
        self.assertEqual(caught.exception.line, 5)
        self.assertIn("matches 2 tyres records ignoring case: ROAD_R385x140 (line 1), ROAD_R385X140 (line 2)",
                      str(caught.exception))

    def test_dangling_or_ambiguous_brake_is_refused(self):
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"brakes": ":TYPE CLASSIC\n:TYPE ROAD"})
        self.assertEqual(caught.exception.line, 15)
        self.assertIn("car 'MODEL_T' :CAR_BRAKE_TYPE 'VINTAGE' matches no brakes record", str(caught.exception))
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"brakes": ":TYPE VINTAGE\n:TYPE vintage"})
        self.assertEqual(caught.exception.line, 15)
        self.assertIn("matches 2 brakes records ignoring case: VINTAGE (line 1), vintage (line 2)", str(caught.exception))
        with self.assertRaisesRegex(TextDatabaseError, "car 'MODEL_T' has no :CAR_BRAKE_TYPE"):
            self.resolve(CAR.replace(":CAR_BRAKE_TYPE VINTAGE\n", ""))
        # A tyre name is not a brake: each tag resolves only in its own database.
        with self.assertRaisesRegex(TextDatabaseError, "'ROAD_OLD' matches no brakes record"):
            self.resolve(CAR.replace(":CAR_BRAKE_TYPE VINTAGE", ":CAR_BRAKE_TYPE ROAD_OLD"))

    def test_dangling_or_ambiguous_body_is_refused(self):
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"bodies": ":TYPE 46_FORDOR"})
        self.assertEqual(caught.exception.line, 7)
        self.assertIn("car 'MODEL_T' :CAR_BODY_TYPE '46_CONVERTIBLE' matches no bodies record", str(caught.exception))
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"bodies": ":TYPE 46_CONVERTIBLE\n:TYPE 46_convertible"})
        self.assertEqual(caught.exception.line, 7)
        self.assertIn("matches 2 bodies records ignoring case: 46_CONVERTIBLE (line 1), 46_convertible (line 2)",
                      str(caught.exception))
        with self.assertRaisesRegex(TextDatabaseError, "car 'MODEL_T' has no :CAR_BODY_TYPE"):
            self.resolve(CAR.replace(":CAR_BODY_TYPE 46_CONVERTIBLE\n", ""))
        # The lookup compares ignoring case, so a name differing only in case resolves, and says so.
        entry = self.resolve(targets={"bodies": ":TYPE 46_convertible"})["MODEL_T"]["CAR_BODY_TYPE"]
        self.assertEqual((entry["target"], entry["match"]), ("46_convertible", "ignoring case"))
        # A brake name is not a body.
        with self.assertRaisesRegex(TextDatabaseError, "'VINTAGE' matches no bodies record"):
            self.resolve(CAR.replace(":CAR_BODY_TYPE 46_CONVERTIBLE", ":CAR_BODY_TYPE VINTAGE"))

    def test_dangling_or_ambiguous_setup_is_refused(self):
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"setups": ":TYPE MODEL_A"})
        self.assertEqual(caught.exception.line, 16)
        self.assertIn("car 'MODEL_T' :CAR_SETUP_TYPE 'MODEL_T' matches no setups record", str(caught.exception))
        with self.assertRaises(TextDatabaseError) as caught:
            self.resolve(targets={"setups": ":TYPE MODEL_T\n:TYPE model_t"})
        self.assertEqual(caught.exception.line, 16)
        self.assertIn("matches 2 setups records ignoring case: MODEL_T (line 1), model_t (line 2)", str(caught.exception))
        with self.assertRaisesRegex(TextDatabaseError, "car 'MODEL_T' has no :CAR_SETUP_TYPE"):
            self.resolve(CAR.replace(":CAR_SETUP_TYPE MODEL_T\n", ""))
        with self.assertRaisesRegex(TextDatabaseError, ":CAR_SETUP_TYPE needs exactly one name"):
            self.resolve(CAR.replace(":CAR_SETUP_TYPE MODEL_T", ":CAR_SETUP_TYPE MODEL_T MODEL_A"))
        # The setup lookup compares ignoring case, so a name differing only in case resolves, and says so.
        entry = self.resolve(CAR.replace(":CAR_SETUP_TYPE MODEL_T", ":CAR_SETUP_TYPE model_a"))["MODEL_T"]["CAR_SETUP_TYPE"]
        self.assertEqual((entry["target"], entry["target_line"], entry["match"]), ("MODEL_A", 1, "ignoring case"))
        # An engine of the same name is not a setup: each tag resolves only in its own database.
        with self.assertRaisesRegex(TextDatabaseError, "'DEFAULT' matches no setups record"):
            self.resolve(CAR.replace(":CAR_SETUP_TYPE MODEL_T", ":CAR_SETUP_TYPE DEFAULT"))

    def test_reference_in_the_wrong_database_is_refused(self):
        with self.assertRaisesRegex(TextDatabaseError, "'ROAD_OLD' matches no engines record"):
            self.resolve(CAR.replace(":CAR_ENGINE_TYPE MODEL_T", ":CAR_ENGINE_TYPE ROAD_OLD"))

    def test_missing_or_over_long_reference_is_refused(self):
        with self.assertRaisesRegex(TextDatabaseError, "car 'MODEL_T' has no :CAR_BACK_TYRE_TYPE"):
            self.resolve(CAR.replace(":CAR_BACK_TYRE_TYPE ROAD_R385x141\n", ""))
        with self.assertRaisesRegex(TextDatabaseError, "does not fit the loader's 0x40-byte read"):
            self.resolve(CAR.replace(":CAR_ENGINE_TYPE MODEL_T", ":CAR_ENGINE_TYPE " + "M" * 64))

    def test_basis_comes_from_the_evidence_check(self):
        self.assertEqual(car_reference_bases(), BASES)
        evidence = [site for site in load_field_evidence() if site["va"] != 0x0052109f]
        bases = car_reference_bases(evidence)
        self.assertEqual(bases, {**BASES, "CAR_BACK_TYRE_TYPE": DECLARED})
        self.assertEqual(self.resolve(bases=bases)["MODEL_T"]["CAR_BACK_TYRE_TYPE"]["basis"], DECLARED)
        # A shared site (a lookup the tyre references use, the string compare, or the record) leaves every reference
        # declared by name.
        evidence = [site for site in load_field_evidence() if site["va"] != 0x005240f9]
        self.assertEqual(set(car_reference_bases(evidence).values()), {DECLARED})
        evidence = [site for site in load_field_evidence() if site["va"] != 0x00534987]
        self.assertEqual(set(car_reference_bases(evidence).values()), {DECLARED})
        # A site of the brake path, the null-result report included, leaves only the brake declared by name; so does
        # a site of the body path for the body and one of the setup path for the setup. All three null-result paths
        # pass the file string at 0x00581894.
        for va, tags in ((0x00520e5f, {"CAR_BRAKE_TYPE"}), (0x00520e88, {"CAR_BRAKE_TYPE"}),
                         (0x005210e5, {"CAR_BODY_TYPE"}), (0x00521102, {"CAR_BODY_TYPE"}),
                         (0x0052112b, {"CAR_BODY_TYPE"}), (0x00581970, {"CAR_BODY_TYPE"}),
                         (0x00520b25, {"CAR_SETUP_TYPE"}), (0x00520b3a, {"CAR_SETUP_TYPE"}),
                         (0x005211ba, {"CAR_SETUP_TYPE"}), (0x005211bf, {"CAR_SETUP_TYPE"}),
                         (0x005211e8, {"CAR_SETUP_TYPE"}), (0x00581934, {"CAR_SETUP_TYPE"}),
                         (0x00581894, {"CAR_BRAKE_TYPE", "CAR_BODY_TYPE", "CAR_SETUP_TYPE"})):
            with self.subTest(va=f"0x{va:08x}"):
                evidence = [site for site in load_field_evidence() if site["va"] != va]
                self.assertEqual(car_reference_bases(evidence), {**BASES, **dict.fromkeys(tags, DECLARED)})
        # The body and setup lookups' sites and their loaders' name reads are shared ones, like the other lookups'.
        for va in (0x005202c7, 0x0051ff8e, 0x00524af7, 0x005244b1, 0x00524161):
            with self.subTest(va=f"0x{va:08x}"):
                evidence = [site for site in load_field_evidence() if site["va"] != va]
                self.assertEqual(set(car_reference_bases(evidence).values()), {DECLARED})

    def test_target_counts(self):
        self.assertEqual(car_reference_targets(self.resolve()), dict.fromkeys(CAR_REFERENCE_STORES, 1))


def car_loader_lines():
    lines = (text_database.REPO_ROOT / "analysis/selected/load_car_database.asm").read_text().splitlines()
    return [(int(match[1], 16), match[2]) for match in map(ASM_LINE.match, lines) if match]


CAR_DISPATCH = 0x00520AD2
CAR_NEXT_TAG = 0x00520AC4
CAR_DEFAULT = 0x00520AF2
# Any instruction that writes memory at [esi +/- n] or [esi + reg + n].
CAR_RECORD_WRITE = re.compile(r"(?:mov|fstp?|inc|dec) (?:byte|word|dword) ptr \[(?:[a-z]+ \+ )?esi(?: \+ [a-z]+)?"
                              r"(?: [+-] (0x[0-9a-f]+))?\](?:, .*)?")


class CarDispatchTests(unittest.TestCase):
    """Emulate the committed car loader disassembly's compare tree; an independent check of each select path."""

    def setUp(self):
        self.lines = car_loader_lines()
        self.text = dict(self.lines)
        self.tags = load_tag_ids()

    def dispatch(self, tag_id):
        return engine_dispatch(self.lines, tag_id, CAR_DISPATCH, CAR_NEXT_TAG, CAR_DEFAULT)

    def test_each_reference_reaches_its_handler_through_its_select_path(self):
        for tag, entry in CAR_REFERENCE_STORES.items():
            with self.subTest(tag=tag):
                compares, reached = self.dispatch(self.tags[tag])
                path = [(int(step["compare"], 16), immediate(self.text[int(step["compare"], 16)].split(", ")[1]))
                        for step in entry["select"] if "compare" in step]
                self.assertIsNotNone(reached)
                self.assertEqual(compares[-len(path):], [(va, value) for va, value in path])
                self.assertIn(int(entry["read"]["size"], 16), reached)
                self.assertEqual(min(reached), int(entry["read"]["size"], 16))

    def test_each_handler_calls_its_lookup_and_writes_only_its_offset(self):
        for tag, entry in CAR_REFERENCE_STORES.items():
            with self.subTest(tag=tag):
                reached = self.dispatch(entry["id"])[1]
                calls = {va: self.text[va] for va in reached if self.text[va].startswith("call ")}
                self.assertEqual(set(calls.values()), {"call 0x42e7c0", f"call 0x{int(entry['lookup']['target'], 16):x}",
                                                       "call 0x40a580", "call 0x40a640"})
                writes = {va for va in reached if CAR_RECORD_WRITE.fullmatch(self.text[va])}
                self.assertEqual(writes, {int(entry["store"], 16)})
                self.assertEqual(self.text[int(entry["store"], 16)],
                                 f"mov dword ptr [esi + 0x{int(entry['offset'], 16):x}], eax")

    def test_car_type_reaches_the_record_branch(self):
        compares, reached = self.dispatch(self.tags["CAR_TYPE"])
        self.assertEqual(compares[-1], (0x00520db1, 0x4d))
        self.assertEqual(min(reached), int(CAR_RECORD["handler"], 16))
        self.assertIn(int(CAR_RECORD["name"]["call"], 16), reached)

    def test_no_other_registry_tag_reaches_a_reference_handler(self):
        handlers = {int(entry["read"]["size"], 16): tag for tag, entry in CAR_REFERENCE_STORES.items()}
        for tag, tag_id in self.tags.items():
            reached = self.dispatch(tag_id)[1] or set()
            with self.subTest(tag=tag):
                self.assertEqual({handlers[va] for va in reached & set(handlers)},
                                 {tag} if tag in CAR_REFERENCE_STORES else set())


class SelectPathTests(unittest.TestCase):
    def test_conditional_jump(self):
        self.assertEqual(conditional_jump("7d1b", 0x00520e98), ("ge", 0x00520eb5, 0x00520e9a))
        self.assertEqual(conditional_jump("0f8538fdffff", 0x00520db4), ("ne", 0x00520af2, 0x00520dba))
        self.assertIsNone(conditional_jump("7317", 0))  # jae: unsigned, not used by the dispatch
        self.assertIsNone(conditional_jump("eb10", 0))

    def test_paths_admit_exactly_their_tag(self):
        by_va = {site["va"]: site["bytes"] for site in load_field_evidence()}
        for tag, entry in CAR_REFERENCE_STORES.items():
            with self.subTest(tag=tag):
                problems = []
                self.assertEqual(selected_ids(by_va, entry["select"], problems, tag),
                                 ([entry["id"]], int(entry["read"]["size"], 16)))
                self.assertEqual(problems, [])

    def test_a_shorter_path_admits_more_than_its_tag(self):
        by_va = {site["va"]: site["bytes"] for site in load_field_evidence()}
        # Without the jg at 0x00520eb5 the front tyre path admits every ID from 0x42 to 0x43.
        path = [{"compare": "0x00520f04"}, {"jump": "0x00520f07", "taken": False}]
        ids, end = selected_ids(by_va, path, [], "CAR_FRONT_TYRE_TYPE")
        self.assertIsNone(ids)
        self.assertEqual(end, 0x00520f09)
        path = [{"compare": "0x00520e95"}, {"jump": "0x00520e98", "taken": True}, {"jump": "0x00520eb5", "taken": True},
                {"compare": "0x00520f04"}, {"jump": "0x00520f07", "taken": True}]
        self.assertEqual(selected_ids(by_va, path, [], "CAR_GEARBOX_TYPE")[1], 0x00520f56)

    def test_steps_must_follow_on(self):
        by_va = {site["va"]: site["bytes"] for site in load_field_evidence()}
        problems = []
        path = [{"compare": "0x00520e95"}, {"jump": "0x00520e98", "taken": False}, {"jump": "0x00520eb5", "taken": False}]
        self.assertEqual(selected_ids(by_va, path, problems, "X"), (None, None))
        self.assertEqual(problems, ["X: select site 0x00520eb5 does not follow the previous step, which leads to "
                                    "0x00520e9a"])
        problems = []
        self.assertEqual(selected_ids(by_va, [{"jump": "0x00520e98", "taken": True}], problems, "X"), (None, None))
        self.assertIn("is not a signed conditional jump after a compare", problems[0])


class CarEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()
        self.tags = load_tag_ids()

    def problems(self, evidence=None, stores=None, record=None, lookups=None, tags=None):
        found = car_evidence_problems(self.evidence if evidence is None else evidence,
                                      self.tags if tags is None else tags, stores, record, lookups)
        return [problem for problems in found.values() for problem in problems]

    def without(self, *vas):
        return [site for site in self.evidence if site["va"] not in vas]

    def replaced(self, va, **fields):
        return [{**site, **fields} if site["va"] == va else site for site in self.evidence]

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_evidence_agrees_with_the_map(self):
        self.assertEqual(car_evidence_problems(self.evidence, self.tags),
                         {None: [], **{tag: [] for tag in CAR_REFERENCE_STORES}})

    def test_the_map_says_which_tag_selects_which_lookup_and_offset(self):
        self.assertEqual({tag: (entry["id"], entry["database"], entry["lookup"]["target"], entry["offset"])
                          for tag, entry in CAR_REFERENCE_STORES.items()},
                         {"CAR_ENGINE_TYPE": (0x42, "engines", "0x00522d70", "0x1a8"),
                          "CAR_FRONT_TYRE_TYPE": (0x43, "tyres", "0x005240e0", "0x1b4"),
                          "CAR_GEARBOX_TYPE": (0x44, "gearboxes", "0x005234b0", "0x1ac"),
                          "CAR_BACK_TYRE_TYPE": (0x3b, "tyres", "0x005240e0", "0x1b8"),
                          "CAR_BRAKE_TYPE": (0x3e, "brakes", "0x00520a20", "0x198"),
                          "CAR_BODY_TYPE": (0x3d, "bodies", "0x005202b0", "0x194"),
                          "CAR_SETUP_TYPE": (0x4b, "setups", "0x00524ae0", "0x19c")})
        self.assertEqual({tag: self.tags[tag] for tag in CAR_REFERENCE_STORES},
                         {tag: entry["id"] for tag, entry in CAR_REFERENCE_STORES.items()})

    def test_wrong_offset_or_call_target_is_reported(self):
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_ENGINE_TYPE", "offset"), "0x1ac")
        problems = self.problems(stores=stores)
        self.assertReports("CAR_ENGINE_TYPE + 0x1ac: site 0x00520ece (8986a8010000) is not a kind store", problems)
        self.assertIn("CAR_GEARBOX_TYPE + 0x1ac: CAR_ENGINE_TYPE stores there too", problems)
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_GEARBOX_TYPE", "lookup", "target"), "0x00522d70")
        problems = self.problems(stores=stores)
        self.assertIn("CAR_GEARBOX_TYPE: it calls 0x00522d70, but the gearboxes lookup is 0x005234b0", problems)
        self.assertReports("CAR_GEARBOX_TYPE lookup call: site 0x00520f6a (e841250000) is not", problems)
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_FRONT_TYRE_TYPE", "database"), "engines")
        self.assertIn("CAR_FRONT_TYRE_TYPE: it calls 0x005240e0, but the engines lookup is 0x00522d70",
                      self.problems(stores=stores))

    def test_swapped_tags_are_reported(self):
        # Claiming the front tyre handler stores the back tyre: each select path admits the other tag's ID.
        stores = copy.deepcopy(CAR_REFERENCE_STORES)
        stores["CAR_FRONT_TYRE_TYPE"]["id"], stores["CAR_BACK_TYRE_TYPE"]["id"] = 0x3b, 0x43
        problems = self.problems(stores=stores)
        self.assertIn("CAR_FRONT_TYRE_TYPE: analysis/tags.json gives registry ID 0x43, the map says 0x3b", problems)
        self.assertIn("CAR_FRONT_TYRE_TYPE: its select path admits 0x43, not its registry ID 0x3b", problems)
        self.assertIn("CAR_BACK_TYRE_TYPE: its select path admits 0x3b, not its registry ID 0x43", problems)

    def test_select_path_must_reach_the_handler(self):
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_GEARBOX_TYPE", "select", 2, "taken"), True)
        self.assertIn("CAR_GEARBOX_TYPE: its select path admits more than 4096 IDs, not its registry ID 0x44",
                      self.problems(stores=stores))
        self.assertIn("CAR_GEARBOX_TYPE: its select path ends at 0x00520fa5, not at its handler 0x00520f58",
                      self.problems(stores=stores))
        self.assertIn("CAR_ENGINE_TYPE: the claim at its selecting jump 0x00520eb5 is not about CAR_ENGINE_TYPE",
                      self.problems(self.replaced(0x00520eb5, claim="Car tag dispatch")))

    def test_missing_site_is_reported(self):
        removals = {
            0x00520a75: "Car allocation size: no byte-checked car loader site at 0x00520a75",
            0x00581884: "Car file name: no byte-checked data 'cars\\\\cardata' at 0x00581884",
            0x00520aa1: "Car database store: no byte-checked car loader site at 0x00520aa1",
            0x00520db4: "CAR_TYPE: no byte-checked select site at 0x00520db4",
            0x00520dd6: "CAR_TYPE record link: no byte-checked car loader site at 0x00520dd6",
            0x00520de4: "CAR_TYPE name size: no byte-checked car loader site at 0x00520de4",
            0x00520de9: "CAR_TYPE name destination: no byte-checked car loader site at 0x00520de9",
            0x0042f003: "Record link restores ECX: no byte-checked record link site at 0x0042f003",
            0x0042efe5: "Record link database's first record: no byte-checked record link site at 0x0042efe5",
            0x00520f07: "CAR_FRONT_TYRE_TYPE: no byte-checked select site at 0x00520f07",
            0x00521095: "CAR_BACK_TYRE_TYPE name size: no byte-checked car loader site at 0x00521095",
            0x00520ec6: "CAR_ENGINE_TYPE lookup name: no byte-checked car loader site at 0x00520ec6",
            0x00520f6f: "CAR_GEARBOX_TYPE + 0x1ac: no byte-checked car loader site at 0x00520f6f",
            0x005234b6: "gearboxes lookup + 0x06: no byte-checked gearboxes lookup site at 0x005234b6",
            0x005240f9: "tyres lookup + 0x19: no byte-checked tyres lookup site at 0x005240f9",
            0x00522d90: "engines lookup + 0x20: no byte-checked engines lookup site at 0x00522d90",
            0x00522821: "engines database created: no byte-checked engine loader site at 0x00522821",
            0x005238e7: "tyres name destination: no byte-checked tyre loader site at 0x005238e7",
            0x0052340f: "gearboxes name destination: no byte-checked gearbox loader site at 0x0052340f",
            0x00534987: "string compare + 0x07: no byte-checked string compare site at 0x00534987",
            0x005349b5: "string compare + 0x35: no byte-checked string compare site at 0x005349b5",
        }
        for va, fragment in removals.items():
            with self.subTest(va=f"0x{va:08x}"):
                self.assertReports(fragment, self.problems(self.without(va)))

    def test_wrong_bytes_are_reported(self):
        self.assertReports("Car allocation size: site 0x00520a75 (bab0010000) is not babc010000",
                           self.problems(self.replaced(0x00520a75, bytes="bab0010000")))
        self.assertReports("CAR_TYPE name size: site 0x00520de4 (bb14000000) is not bb20000000",
                           self.problems(self.replaced(0x00520de4, bytes="bb14000000")))
        self.assertReports("CAR_ENGINE_TYPE: the lookup at 0x00520ec9 is not passed the buffer the name was read into",
                           self.problems(self.replaced(0x00520ec6, bytes="8d45a0")))
        self.assertReports("tyres: 0x005238e1 (83c720) and 0x005238e7 (89ca) are not `add r32, 0x20`",
                           self.problems(self.replaced(0x005238e1, bytes="83c720")))
        lookups = drifted(CAR_LOOKUPS, ("engines", "database"), "0x00597474")
        problems = self.problems(lookups=lookups)
        self.assertReports("engines lookup + 0x06: site 0x00522d76 (a118745900) is not a174745900", problems)
        self.assertReports("engines database created: site 0x00522821 (a318745900) is not a374745900", problems)
        self.assertReports("string compare + 0x0f: site 0x0053498f (0410) is not 0420",
                           self.problems(self.replaced(0x0053498f, bytes="0410")))

    def test_brake_path_admits_only_0x3e_and_mutations_are_refused(self):
        problems = []
        by_va = {site["va"]: site["bytes"] for site in self.evidence}
        self.assertEqual(selected_ids(by_va, CAR_REFERENCE_STORES["CAR_BRAKE_TYPE"]["select"], problems,
                                      "CAR_BRAKE_TYPE"), ([0x3e], 0x00520e48))
        self.assertEqual(problems, [])
        # The compare, the jumps, the lookup call and the store, each mutated in the bytes.
        for va, raw, fragment in (
                (0x00520ad7, "83f83f", "CAR_BRAKE_TYPE: its select path admits 0x3f, not its registry ID 0x3e"),
                (0x00520ada, "0f8c66030000",
                 "CAR_BRAKE_TYPE: its select path admits more than 4096 IDs, not its registry ID 0x3e"),
                (0x00520e46, "7d4d", "CAR_BRAKE_TYPE: its select path admits no ID, not its registry ID 0x3e"),
                (0x00520e5a, "e881320000", "CAR_BRAKE_TYPE lookup call: site 0x00520e5a (e881320000) is not e8c1fbffff"),
                (0x00520e5f, "89869c010000", "CAR_BRAKE_TYPE + 0x198: site 0x00520e5f (89869c010000) is not a kind store"),
                (0x00520e65, "85c9", "CAR_BRAKE_TYPE test of the lookup result: site 0x00520e65 (85c9) is not 85c0"),
                (0x00520e67, "0f8457fcffff", "CAR_BRAKE_TYPE: site 0x00520e67 is not a jne to the head of the tag loop"),
                (0x00520e72, "b854195800", "CAR_BRAKE_TYPE file string: site 0x00520e72 (b854195800) is not b894185800"),
                (0x00520e7e, "8d45a0", "CAR_BRAKE_TYPE: site 0x00520e7e does not load the buffer the name was read into"),
                (0x00520e88, "e8b497eeff", "CAR_BRAKE_TYPE second call: site 0x00520e88 (e8b497eeff) is not e8b397eeff"),
                (0x00520e90, "e933fcffff", "CAR_BRAKE_TYPE: site 0x00520e90 is not a jmp to the head of the tag loop"),
                (0x00581954, "43616e27742066696e64202573206272616b6500",
                 "CAR_BRAKE_TYPE message string: no byte-checked data \"Can't find %s brake data\" at 0x00581954")):
            with self.subTest(va=f"0x{va:08x}"):
                found = car_evidence_problems(self.replaced(va, bytes=raw), self.tags)
                self.assertReports(fragment, found["CAR_BRAKE_TYPE"])
                # Only the brake reference loses its basis.
                self.assertEqual([tag for tag, items in found.items() if items], ["CAR_BRAKE_TYPE"])
        # The map mutated instead: a wrong lookup, offset or step.
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_BRAKE_TYPE", "lookup", "target"), "0x005240e0")
        self.assertIn("CAR_BRAKE_TYPE: it calls 0x005240e0, but the brakes lookup is 0x00520a20",
                      self.problems(stores=stores))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_BRAKE_TYPE", "offset"), "0x1a8")
        problems = self.problems(stores=stores)
        self.assertIn("CAR_BRAKE_TYPE + 0x1a8: CAR_ENGINE_TYPE stores there too", problems)
        self.assertReports("CAR_BRAKE_TYPE + 0x1a8: site 0x00520e5f (898698010000) is not", problems)
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_BRAKE_TYPE", "missing", "pop"), "0x00520e8e")
        self.assertReports("CAR_BRAKE_TYPE argument pop: site 0x00520e8e does not follow the previous one, which ends "
                           "at 0x00520e8d", self.problems(stores=stores))
        self.assertIn("CAR_BRAKE_TYPE first call: the claim at 0x00520e79 is not about CAR_BRAKE_TYPE",
                      self.problems(self.replaced(0x00520e79, claim="Car loader calls 0x0040a580")))
        lookups = drifted(CAR_LOOKUPS, ("brakes", "database"), "0x005973c8")
        problems = self.problems(lookups=lookups)
        self.assertReports("brakes lookup + 0x06: site 0x00520a26 (a1c4735900) is not a1c8735900", problems)
        self.assertReports("brakes database created: site 0x00520851 (a3c4735900) is not a3c8735900", problems)
        self.assertReports("brakes: 0x005208c5 (83c720) and 0x005208ca (89f2) are not `add r32, 0x20`",
                           self.problems(self.replaced(0x005208ca, bytes="89f2")))
        self.assertReports("brakes name size: site 0x005208c0 (bb20000000) is not bb14000000",
                           self.problems(self.replaced(0x005208c0, bytes="bb20000000")))

    def test_body_path_admits_only_0x3d_and_mutations_are_refused(self):
        problems = []
        by_va = {site["va"]: site["bytes"] for site in self.evidence}
        self.assertEqual(selected_ids(by_va, CAR_REFERENCE_STORES["CAR_BODY_TYPE"]["select"], problems,
                                      "CAR_BODY_TYPE"), ([0x3d], 0x005210eb))
        self.assertEqual(problems, [])
        # The compare, the jumps, the name read, the lookup call, the store and the null-result path, each mutated in
        # the bytes.
        for va, raw, fragment in (
                (0x005210e2, "83f83e", "CAR_BODY_TYPE: its select path admits 0x3e, not its registry ID 0x3d"),
                (0x005210e5, "0f8407faffff",
                 "CAR_BODY_TYPE: its select path admits more than 4096 IDs, not its registry ID 0x3d"),
                (0x005210eb, "bb20000000", "CAR_BODY_TYPE name size: site 0x005210eb (bb20000000) is not bb40000000"),
                (0x005210fa, "8d45a0", "CAR_BODY_TYPE: the lookup at 0x005210fd is not passed the buffer the name was "
                                       "read into"),
                (0x005210fd, "e8def3ffff", "CAR_BODY_TYPE lookup call: site 0x005210fd (e8def3ffff) is not e8aef1ffff"),
                (0x00521102, "898698010000", "CAR_BODY_TYPE + 0x194: site 0x00521102 (898698010000) is not a kind store"),
                (0x00521108, "85c9", "CAR_BODY_TYPE test of the lookup result: site 0x00521108 (85c9) is not 85c0"),
                (0x0052110a, "0f84b4f9ffff", "CAR_BODY_TYPE: site 0x0052110a is not a jne to the head of the tag loop"),
                (0x00521110, "ba37010000", "CAR_BODY_TYPE EDX: site 0x00521110 (ba37010000) is not ba36010000"),
                (0x00521115, "b870195800", "CAR_BODY_TYPE file string: site 0x00521115 (b870195800) is not b894185800"),
                (0x00521121, "8d45a0", "CAR_BODY_TYPE: site 0x00521121 does not load the buffer the name was read into"),
                (0x00521125, "ba54195800", "CAR_BODY_TYPE message string: site 0x00521125 (ba54195800) is not ba70195800"),
                (0x0052112b, "e81195eeff", "CAR_BODY_TYPE second call: site 0x0052112b (e81195eeff) is not e81095eeff"),
                (0x00521133, "e990f9ffff", "CAR_BODY_TYPE: site 0x00521133 is not a jmp to the head of the tag loop"),
                (0x00581970, "43616e27742066696e6420257320626f6400",
                 "CAR_BODY_TYPE message string: no byte-checked data \"Can't find %s body data\" at 0x00581970")):
            with self.subTest(va=f"0x{va:08x}"):
                found = car_evidence_problems(self.replaced(va, bytes=raw), self.tags)
                self.assertReports(fragment, found["CAR_BODY_TYPE"])
                # Only the body reference loses its basis.
                self.assertEqual([tag for tag, items in found.items() if items], ["CAR_BODY_TYPE"])
        # The registry ID, a claim and the map mutated instead: a wrong lookup, offset or step.
        self.assertIn("CAR_BODY_TYPE: analysis/tags.json gives registry ID 0x3d, the map says 0x3c",
                      self.problems(stores=drifted(CAR_REFERENCE_STORES, ("CAR_BODY_TYPE", "id"), 0x3c)))
        self.assertIn("CAR_BODY_TYPE: the claim at its selecting jump 0x005210e5 is not about CAR_BODY_TYPE",
                      self.problems(self.replaced(0x005210e5, claim="Car tag dispatch")))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_BODY_TYPE", "lookup", "target"), "0x005240e0")
        self.assertIn("CAR_BODY_TYPE: it calls 0x005240e0, but the bodies lookup is 0x005202b0",
                      self.problems(stores=stores))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_BODY_TYPE", "offset"), "0x198")
        problems = self.problems(stores=stores)
        self.assertIn("CAR_BODY_TYPE + 0x198: CAR_BRAKE_TYPE stores there too", problems)
        self.assertReports("CAR_BODY_TYPE + 0x198: site 0x00521102 (898694010000) is not", problems)
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_BODY_TYPE", "select", 2, "taken"), False)
        self.assertIn("CAR_BODY_TYPE: select site 0x005210e2 does not follow the previous step, which leads to "
                      "0x00521095", self.problems(stores=stores))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_BODY_TYPE", "missing", "edx", "value"), 0x127)
        self.assertReports("CAR_BODY_TYPE EDX: site 0x00521110 (ba36010000) is not ba27010000",
                           self.problems(stores=stores))

    def test_setup_path_admits_only_0x4b_and_mutations_are_refused(self):
        problems = []
        by_va = {site["va"]: site["bytes"] for site in self.evidence}
        self.assertEqual(selected_ids(by_va, CAR_REFERENCE_STORES["CAR_SETUP_TYPE"]["select"], problems,
                                      "CAR_SETUP_TYPE"), ([0x4b], 0x005211a8))
        self.assertEqual(problems, [])
        # The compares, the jumps, the name read, the lookup call, the store and the null-result path, each mutated in
        # the bytes.
        for va, raw, fragment in (
                (0x00520ad2, "83f84b", "CAR_SETUP_TYPE: its select path admits no ID, not its registry ID 0x4b"),
                (0x00520b25, "3d4b000000", "CAR_SETUP_TYPE: its select path admits no ID, not its registry ID 0x4b"),
                (0x00520b2c, "83f84d", "CAR_SETUP_TYPE: its select path admits 0x4b, 0x4c, not its registry ID 0x4b"),
                (0x00520b35, "83f849", "CAR_SETUP_TYPE: its select path admits 0x4a, 0x4b, not its registry ID 0x4b"),
                (0x00520b2f, "0f8c28020000", "CAR_SETUP_TYPE: its select path admits 0x4c, 0x4d, 0x4e,"),
                (0x00520b38, "7fb8", "CAR_SETUP_TYPE: its select path admits no ID, not its registry ID 0x4b"),
                (0x00520b3a, "0f8d68060000", "CAR_SETUP_TYPE: its select path admits 0x4a, 0x4b, not its registry ID 0x4b"),
                (0x00520b3a, "0f8f69060000", "CAR_SETUP_TYPE: its select path ends at 0x005211a9, not at its handler "
                                             "0x005211a8"),
                (0x005211a8, "bb20000000", "CAR_SETUP_TYPE name size: site 0x005211a8 (bb20000000) is not bb40000000"),
                (0x005211b0, "89f0", "CAR_SETUP_TYPE name reader: site 0x005211b0 (89f0) is not 89f8"),
                (0x005211b2, "e80ad6f0ff", "CAR_SETUP_TYPE name read: site 0x005211b2 (e80ad6f0ff) is not e809d6f0ff"),
                (0x005211b7, "8d45a0", "CAR_SETUP_TYPE: the lookup at 0x005211ba is not passed the buffer the name was "
                                       "read into"),
                (0x005211ba, "e821290000", "CAR_SETUP_TYPE lookup call: site 0x005211ba (e821290000) is not e821390000"),
                (0x005211bf, "8986a8010000", "CAR_SETUP_TYPE + 0x19c: site 0x005211bf (8986a8010000) is not a kind store"),
                (0x005211c5, "85c9", "CAR_SETUP_TYPE test of the lookup result: site 0x005211c5 (85c9) is not 85c0"),
                (0x005211c7, "0f84f7f8ffff", "CAR_SETUP_TYPE: site 0x005211c7 is not a jne to the head of the tag loop"),
                (0x005211cd, "ba36010000", "CAR_SETUP_TYPE EDX: site 0x005211cd (ba36010000) is not ba18010000"),
                (0x005211d2, "b834195800", "CAR_SETUP_TYPE file string: site 0x005211d2 (b834195800) is not b894185800"),
                (0x005211d9, "e8a393eeff", "CAR_SETUP_TYPE first call: site 0x005211d9 (e8a393eeff) is not e8a293eeff"),
                (0x005211de, "8d45a0", "CAR_SETUP_TYPE: site 0x005211de does not load the buffer the name was read into"),
                (0x005211e2, "ba70195800", "CAR_SETUP_TYPE message string: site 0x005211e2 (ba70195800) is not ba34195800"),
                (0x005211e8, "e85494eeff", "CAR_SETUP_TYPE second call: site 0x005211e8 (e85494eeff) is not e85394eeff"),
                (0x005211ed, "83c404", "CAR_SETUP_TYPE argument pop: site 0x005211ed (83c404) is not 83c408"),
                (0x005211f0, "e9d0f8ffff", "CAR_SETUP_TYPE: site 0x005211f0 is not a jmp to the head of the tag loop"),
                (0x00581934, "43616e27742066696e64202573206361725f736574757000",
                 "CAR_SETUP_TYPE message string: no byte-checked data \"Can't find %s car_setup data\" at 0x00581934")):
            with self.subTest(va=f"0x{va:08x}", raw=raw):
                found = car_evidence_problems(self.replaced(va, bytes=raw), self.tags)
                self.assertReports(fragment, found["CAR_SETUP_TYPE"])
                # Only the setup reference loses its basis.
                self.assertEqual([tag for tag, items in found.items() if items], ["CAR_SETUP_TYPE"])
        # A missing site of the path, or one whose claim is not about the tag.
        self.assertReports("CAR_SETUP_TYPE: no byte-checked select site at 0x00520b38",
                           self.problems(self.without(0x00520b38)))
        self.assertReports("CAR_SETUP_TYPE name reader: no byte-checked car loader site at 0x005211b0",
                           self.problems(self.without(0x005211b0)))
        self.assertReports("CAR_SETUP_TYPE argument pop: no byte-checked car loader site at 0x005211ed",
                           self.problems(self.without(0x005211ed)))
        self.assertIn("CAR_SETUP_TYPE: the claim at its selecting jump 0x00520b3a is not about CAR_SETUP_TYPE",
                      self.problems(self.replaced(0x00520b3a, claim="Car tag dispatch")))
        self.assertIn("CAR_SETUP_TYPE first call: the claim at 0x005211d9 is not about CAR_SETUP_TYPE",
                      self.problems(self.replaced(0x005211d9, claim="Car loader calls 0x0040a580")))
        # The registry ID and the map mutated instead: a wrong ID, lookup, offset or step.
        self.assertIn("CAR_SETUP_TYPE: analysis/tags.json gives registry ID 0x4b, the map says 0x4a",
                      self.problems(stores=drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "id"), 0x4a)))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "lookup", "target"), "0x005202b0")
        problems = self.problems(stores=stores)
        self.assertIn("CAR_SETUP_TYPE: it calls 0x005202b0, but the setups lookup is 0x00524ae0", problems)
        self.assertReports("CAR_SETUP_TYPE lookup call: site 0x005211ba (e821390000) is not", problems)
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "database"), "bodies")
        self.assertIn("CAR_SETUP_TYPE: it calls 0x00524ae0, but the bodies lookup is 0x005202b0",
                      self.problems(stores=stores))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "offset"), "0x194")
        problems = self.problems(stores=stores)
        self.assertIn("CAR_SETUP_TYPE + 0x194: CAR_BODY_TYPE stores there too", problems)
        self.assertReports("CAR_SETUP_TYPE + 0x194: site 0x005211bf (89869c010000) is not", problems)
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "select", 8, "taken"), True)
        self.assertIn("CAR_SETUP_TYPE: select site 0x00520b3a does not follow the previous step, which leads to "
                      "0x00520af2", self.problems(stores=stores))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "select", 9, "taken"), False)
        problems = self.problems(stores=stores)
        self.assertIn("CAR_SETUP_TYPE: its select path admits 0x4a, not its registry ID 0x4b", problems)
        self.assertIn("CAR_SETUP_TYPE: its select path ends at 0x00520b40, not at its handler 0x005211a8", problems)
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "missing", "edx", "value"), 0x136)
        self.assertReports("CAR_SETUP_TYPE EDX: site 0x005211cd (ba18010000) is not ba36010000",
                           self.problems(stores=stores))
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "missing", "message", "text"), "Can't find %s setup data")
        self.assertIn("CAR_SETUP_TYPE message string: no byte-checked data \"Can't find %s setup data\" at 0x00581934",
                      self.problems(stores=stores))

    def test_each_name_read_passes_the_reader(self):
        # Every handler passes the reader (EDI) in EAX just before the string reader call, as the tag loop head does;
        # without that site, or with other bytes or a claim about another tag, only that reference loses its basis.
        for tag, entry in CAR_REFERENCE_STORES.items():
            va = int(entry["read"]["reader"], 16)
            with self.subTest(tag=tag):
                self.assertEqual(va + 2, int(entry["read"]["call"], 16))
                for evidence, fragment in (
                        (self.without(va), f"{tag} name reader: no byte-checked car loader site at 0x{va:08x}"),
                        (self.replaced(va, bytes="89f0"), f"{tag} name reader: site 0x{va:08x} (89f0) is not 89f8"),
                        (self.replaced(va, claim="Car loader passes EDI"),
                         f"{tag} name reader: the claim at 0x{va:08x} is not about {tag}")):
                    found = car_evidence_problems(evidence, self.tags)
                    self.assertIn(fragment, found[tag])
                    self.assertEqual([name for name, items in found.items() if items], [tag])
        # The map pointing the reader at another instruction of the handler.
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_ENGINE_TYPE", "read", "reader"), "0x00520ebc")
        problems = self.problems(stores=stores)
        self.assertIn("CAR_ENGINE_TYPE: the name read at 0x00520ec1 is not the instruction just after the name reader at "
                      "0x00520ebc", problems)
        self.assertReports("CAR_ENGINE_TYPE name reader: site 0x00520ebc (8d559c) is not 89f8", problems)

    def test_each_reference_handler_is_one_contiguous_run(self):
        for tag, entry in CAR_REFERENCE_STORES.items():
            read, lookup = entry["read"], entry["lookup"]
            vas = [read["size"], read["buffer"], read["reader"], read["call"], lookup["name"], lookup["call"],
                   entry["store"]]
            by_va = {site["va"]: site["bytes"] for site in self.evidence}
            self.assertEqual([int(va, 16) + len(by_va[int(va, 16)]) // 2 for va in vas[:-1]],
                             [int(va, 16) for va in vas[1:]], tag)
        # The setup map pointed at CAR_BODY_TYPE's identical buffer load while its own is not byte-checked: refused,
        # and only CAR_SETUP_TYPE loses its basis.
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "read", "buffer"), "0x005210f0")
        found = car_evidence_problems(self.without(0x005211ad), self.tags, stores)
        self.assertIn("CAR_SETUP_TYPE: the name buffer at 0x005210f0 is not the instruction just after the name size at "
                      "0x005211a8", found["CAR_SETUP_TYPE"])
        self.assertEqual([name for name, items in found.items() if items], ["CAR_SETUP_TYPE"])
        # So is a lookup call or store borrowed from another handler.
        stores = drifted(CAR_REFERENCE_STORES, ("CAR_SETUP_TYPE", "lookup", "name"), "0x005210fa")
        self.assertIn("CAR_SETUP_TYPE: the lookup name at 0x005210fa is not the instruction just after the name read at "
                      "0x005211b2", self.problems(stores=stores))

    def test_lookup_compared_offset_is_decoded_from_the_shape(self):
        self.assertEqual(lookup_compared_offset(LOOKUP_SHAPE), 0)
        self.assertEqual(lookup_compared_offset(BODY_LOOKUP_SHAPE), 1)
        # Without the lea of the record's name, or with EAX overwritten after it, nothing is established.
        self.assertIsNone(lookup_compared_offset({0x19: "COMPARE"}))
        self.assertIsNone(lookup_compared_offset({0x12: "8d5920", 0x15: "8b4110", 0x19: "COMPARE"}))
        self.assertIsNone(lookup_compared_offset({0x12: "8d4121", 0x15: "89f0", 0x19: "COMPARE"}))
        self.assertEqual(lookup_compared_offset({0x12: "8d5924", 0x17: "89d8", 0x19: "COMPARE"}), 4)

    def test_each_lookup_is_checked_against_its_own_shape_and_name_offset(self):
        self.assertEqual({name: (entry["shape"] is BODY_LOOKUP_SHAPE, entry["name_offset"])
                          for name, entry in CAR_LOOKUPS.items()},
                         {"engines": (False, 0), "gearboxes": (False, 0), "tyres": (False, 0), "brakes": (False, 0),
                          "bodies": (True, 1), "setups": (False, 0)})
        self.assertTrue(all(entry["shape"] is LOOKUP_SHAPE for name, entry in CAR_LOOKUPS.items() if name != "bodies"))
        # The body lookup checked against the other lookups' shape.
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("bodies", "shape"), LOOKUP_SHAPE))
        self.assertReports("bodies lookup + 0x04: site 0x005202b4 (89c3) is not 89c6", problems)
        self.assertIn("bodies: its lookup's shape compares the name at payload + 0x0, not at its name_offset 0x1",
                      problems)
        # The body lookup with the wrong name offset: neither its shape nor the loader's name read agrees.
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("bodies", "name_offset"), 0))
        self.assertIn("bodies: its lookup's shape compares the name at payload + 0x1, not at its name_offset 0x0",
                      problems)
        self.assertIn("bodies: 0x0051ff85 (83c120) and 0x0051ff8e (8d5101) are not `add r32, 0x20` and `mov edx, r32` "
                      "of the same register", problems)
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("bodies", "name_offset"), 2))
        self.assertIn("bodies: 0x0051ff85 (83c120) and 0x0051ff8e (8d5101) are not `add r32, 0x20` and "
                      "`lea edx, [r32 + 0x2]` of the same register", problems)
        # The body loader's name read moved in the bytes, or read through another register.
        self.assertIn("bodies: 0x0051ff85 (83c120) and 0x0051ff8e (8d5102) are not `add r32, 0x20` and "
                      "`lea edx, [r32 + 0x1]` of the same register", self.problems(self.replaced(0x0051ff8e, bytes="8d5102")))
        self.assertReports("bodies: 0x0051ff85 (83c120) and 0x0051ff8e (8d5301) are not",
                           self.problems(self.replaced(0x0051ff8e, bytes="8d5301")))
        self.assertReports("bodies lookup + 0x17: site 0x005202c7 (8d4120) is not 8d4121",
                           self.problems(self.replaced(0x005202c7, bytes="8d4120")))
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("bodies", "database"), "0x005973c4"))
        self.assertReports("bodies lookup + 0x06: site 0x005202b6 (a1b0735900) is not a1c4735900", problems)
        self.assertReports("bodies database created: site 0x0051f962 (a3b0735900) is not a3c4735900", problems)
        self.assertReports("bodies name size: site 0x0051ff80 (bb20000000) is not bb14000000",
                           self.problems(self.replaced(0x0051ff80, bytes="bb20000000")))
        # The setup lookup is LOOKUP_SHAPE over the setup database 0x0059784c, compared and read at payload + 0.
        self.assertEqual((CAR_LOOKUPS["setups"]["routine"], CAR_LOOKUPS["setups"]["database"],
                          CAR_LOOKUPS["setups"]["created"]), ("0x00524ae0", "0x0059784c", "0x00524161"))
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("setups", "database"), "0x00597474"))
        self.assertReports("setups lookup + 0x06: site 0x00524ae6 (a14c785900) is not a174745900", problems)
        self.assertReports("setups database created: site 0x00524161 (a34c785900) is not a374745900", problems)
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("setups", "shape"), BODY_LOOKUP_SHAPE))
        self.assertReports("setups lookup + 0x04: site 0x00524ae4 (89c6) is not 89c3", problems)
        self.assertIn("setups: its lookup's shape compares the name at payload + 0x1, not at its name_offset 0x0",
                      problems)
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("setups", "name_offset"), 1))
        self.assertIn("setups: its lookup's shape compares the name at payload + 0x0, not at its name_offset 0x1",
                      problems)
        self.assertIn("setups: 0x005244ac (83c720) and 0x005244b1 (89fa) are not `add r32, 0x20` and "
                      "`lea edx, [r32 + 0x1]` of the same register", problems)
        self.assertReports("setups: 0x005244ac (83c720) and 0x005244b1 (89f2) are not `add r32, 0x20` and "
                           "`mov edx, r32`", self.problems(self.replaced(0x005244b1, bytes="89f2")))
        self.assertReports("setups name size: site 0x005244a7 (bb20000000) is not bb14000000",
                           self.problems(self.replaced(0x005244a7, bytes="bb20000000")))
        self.assertReports("setups name read: no byte-checked setup loader site at 0x005244b3",
                           self.problems(self.without(0x005244b3)))
        # The five other lookups are still held to LOOKUP_SHAPE and a name at payload + 0, the body lookup to
        # BODY_LOOKUP_SHAPE and + 1: the setup lookup's entry changes none of them.
        self.assertEqual({name: (entry["shape"] is BODY_LOOKUP_SHAPE, entry["name_offset"], entry["routine"],
                                 entry["database"]) for name, entry in CAR_LOOKUPS.items() if name != "setups"},
                         {"engines": (False, 0, "0x00522d70", "0x00597418"),
                          "gearboxes": (False, 0, "0x005234b0", "0x00597474"),
                          "tyres": (False, 0, "0x005240e0", "0x0059747c"),
                          "brakes": (False, 0, "0x00520a20", "0x005973c4"),
                          "bodies": (True, 1, "0x005202b0", "0x005973b0")})
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("engines", "shape"), BODY_LOOKUP_SHAPE))
        self.assertReports("engines lookup + 0x04: site 0x00522d74 (89c6) is not 89c3", problems)
        self.assertIn("engines: its lookup's shape compares the name at payload + 0x1, not at its name_offset 0x0",
                      problems)
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("tyres", "name_offset"), 1))
        self.assertIn("tyres: its lookup's shape compares the name at payload + 0x0, not at its name_offset 0x1",
                      problems)
        self.assertReports("tyres: 0x005238e1 (83c120) and 0x005238e7 (89ca) are not `add r32, 0x20` and "
                           "`lea edx, [r32 + 0x1]`", problems)

    def test_each_lookup_name_read_passes_its_loaders_reader(self):
        # Each loader's name read passes the reader its tag loop head passes to the next-tag dispatcher: ESI, or the
        # tyre and body loaders' stack slots.
        self.assertEqual({name: (entry["next_tag"]["reader"], entry["name"]["reader"])
                          for name, entry in CAR_LOOKUPS.items()},
                         {"engines": ("0x0052284d", "0x00522c12"), "gearboxes": ("0x00523280", "0x0052340d"),
                          "tyres": ("0x00523887", "0x005238e4"), "brakes": ("0x00520880", "0x005208c8"),
                          "bodies": ("0x0051f993", "0x0051ff88"), "setups": ("0x00524193", "0x005244af")})
        by_va = {site["va"]: site["bytes"] for site in self.evidence}
        self.assertEqual({name: by_va[int(entry["name"]["reader"], 16)] for name, entry in CAR_LOOKUPS.items()},
                         {"engines": "89f0", "gearboxes": "89f0", "tyres": "8b45e4", "brakes": "89f0",
                          "bodies": "8b45e8", "setups": "89f0"})
        # A name read that passes another register or slot than the tag loop's reader is refused, and every car
        # reference loses its byte-checked basis.
        problems = self.problems(self.replaced(0x005244af, bytes="89f8"))
        self.assertIn("setups: the name read passes 89f8 at 0x005244af, not the reader the tag loop passes (89f0 at "
                      "0x00524193)", problems)
        self.assertEqual(set(car_reference_bases(self.replaced(0x005244af, bytes="89f8"), self.tags).values()),
                         {DECLARED})
        self.assertIn("tyres: the name read passes 8b45e8 at 0x005238e4, not the reader the tag loop passes (8b45e4 at "
                      "0x00523887)", self.problems(self.replaced(0x005238e4, bytes="8b45e8")))
        # Both readers changed alike is still refused: the loop head must pass a register or an EBP slot in EAX.
        evidence = [{**site, "bytes": "89c2"} if site["va"] in (0x00522c12, 0x0052284d) else site
                    for site in self.evidence]
        self.assertIn("engines: the next-tag reader 0x0052284d (89c2) is not `mov eax, r32` or `mov eax, [ebp + n]`",
                      self.problems(evidence))
        # Missing sites, a moved next-tag call and a reader outside the name read.
        self.assertReports("setups name reader: no byte-checked setup loader site at 0x005244af",
                           self.problems(self.without(0x005244af)))
        self.assertReports("gearboxes next-tag call: no byte-checked gearbox loader site at 0x00523282",
                           self.problems(self.without(0x00523282)))
        self.assertReports("brakes next-tag reader: no byte-checked brake loader site at 0x00520880",
                           self.problems(self.without(0x00520880)))
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("engines", "next_tag", "call"), "0x00522c16"))
        self.assertIn("engines: the next-tag reader 0x0052284d is not the instruction just before the call at "
                      "0x00522c16", problems)
        problems = self.problems(lookups=drifted(CAR_LOOKUPS, ("setups", "name", "reader"), "0x00524193"))
        self.assertIn("setups: 0x005244af, in the name read from 0x005244a7 to the call at 0x005244b3, is not a "
                      "byte-checked name-read site or store", problems)
        # A reader mapped outside the name read, with only a store where it was, is not passed to the call.
        lookups = drifted(CAR_LOOKUPS, ("bodies", "name", "reader"), "0x0051f993")
        self.assertIn("bodies: the name read from 0x0051ff80 to the call at 0x0051ff91 does not pass through its "
                      "reader", self.problems(self.replaced(0x0051ff88, bytes="8945d0"), lookups=lookups))
        # Only the destination or a store to memory may sit between the reader and the call: an unchecked or
        # register-writing instruction there could replace EAX.
        gap = ("tyres: 0x005238e9, in the name read from 0x005238dc to the call at 0x005238ec, is not a byte-checked "
               "name-read site or store")
        self.assertIn(gap, self.problems(self.without(0x005238e9)))
        self.assertIn(gap, self.problems(self.replaced(0x005238e9, bytes="8b45e8")))
        # The whole read, from the size to the call, is one run: a reader and call moved to INHERIT_TYPE's parent name
        # read (which also passes ESI, but into a stack buffer) leave the record read's own reader unaccounted for.
        evidence = sorted(self.evidence + [{"va": 0x00520935, "bytes": "89f0", "claim": "INHERIT_TYPE reader"}],
                          key=lambda site: site["va"])
        lookups = drifted(drifted(CAR_LOOKUPS, ("brakes", "name", "reader"), "0x00520935"),
                          ("brakes", "name", "call"), "0x00520937")
        self.assertIn("brakes: 0x005208c8, in the name read from 0x005208c0 to the call at 0x00520937, is not a "
                      "byte-checked name-read site or store", self.problems(evidence, lookups=lookups))
        # A payload step through EAX (with a destination from EAX to match) would clobber the reader.
        evidence = [{**site, "bytes": {0x005208c5: "83c020", 0x005208ca: "89c2"}[site["va"]]}
                    if site["va"] in (0x005208c5, 0x005208ca) else site for site in self.evidence]
        self.assertIn("brakes: the payload step 0x005208c5 (83c020) advances EAX or EBX, which the string reader takes "
                      "as the reader and the size", self.problems(evidence))
        # A store to the reader's slot before the reader loads it.
        evidence = [{**site, "bytes": {0x0051ff88: "8945e8", 0x0051ff8b: "8b45e8"}[site["va"]]}
                    if site["va"] in (0x0051ff88, 0x0051ff8b) else site for site in self.evidence]
        lookups = drifted(CAR_LOOKUPS, ("bodies", "name", "reader"), "0x0051ff8b")
        self.assertIn("bodies: the store at 0x0051ff88 overwrites the reader's slot before 0x0051ff8b",
                      self.problems(evidence, lookups=lookups))

    def test_car_tag_loop_head_is_checked(self):
        self.assertReports("Car tag loop next-tag read: no byte-checked car loader site at 0x00520acb",
                           self.problems(self.without(0x00520acb)))
        self.assertReports("Car tag loop head: site 0x00520ac4 (ba01000000) is not ba02000000",
                           self.problems(self.replaced(0x00520ac4, bytes="ba01000000")))

    def test_unmapped_car_record_store_is_reported(self):
        evidence = self.evidence + [{"va": 0x00520d52, "bytes": "898660010000", "claim": "SPEECH_TYPE store"}]
        self.assertIn("byte-checked car record store at 0x00520d52 (898660010000) is in no mapped reference",
                      self.problems(evidence))

    def test_offset_outside_the_record_or_in_its_name_is_reported(self):
        for offset in ("0x1bc", "0x20"):
            with self.subTest(offset=offset):
                stores = drifted(CAR_REFERENCE_STORES, ("CAR_BACK_TYRE_TYPE", "offset"), offset)
                self.assertIn(f"CAR_BACK_TYRE_TYPE + {offset}: not a dword inside the 0x1bc-byte record past its name",
                              self.problems(stores=stores))

    @unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
    def test_decoder_agrees_with_capstone_on_every_car_site(self):
        decoded = dict(decoded_evidence())
        spans = [text_database.CAR_LOADER_SPAN, text_database.RECORD_LINK_SPAN,
                 *((int(entry["routine"], 16), int(entry["routine"], 16) + entry["size"])
                   for entry in CAR_LOOKUPS.values())]
        sites = [(va, raw) for va, raw, _ in EVIDENCE if any(start <= va < end for start, end in spans)]
        self.assertEqual(len(sites), 130 + 7 + 6 * 13)
        for va, raw in sites:
            with self.subTest(va=f"0x{va:08x}"):
                mine, jump = memory_operand(raw), conditional_jump(raw, va)
                if mine is not None:
                    sign, disp = "-" if mine["disp"] < 0 else "+", abs(mine["disp"])
                    # Capstone writes displacements below 10 in decimal.
                    self.assertIn(f"[{mine['base']} {sign} {disp if disp < 10 else hex(disp)}]", decoded[va])
                if jump is not None:
                    self.assertEqual(decoded[va], f"j{jump[0]} 0x{jump[1]:x}")
        for tag, entry in CAR_REFERENCE_STORES.items():
            with self.subTest(tag=tag):
                self.assertEqual(decoded[int(entry["lookup"]["call"], 16)],
                                 f"call 0x{int(entry['lookup']['target'], 16):x}")
                self.assertEqual(decoded[int(entry["store"], 16)],
                                 f"mov dword ptr [esi + 0x{int(entry['offset'], 16):x}], eax")

    def test_lookup_shape_is_the_committed_disassembly(self):
        by_va = {site["va"]: site["bytes"] for site in self.evidence}
        for name, entry in CAR_LOOKUPS.items():
            routine = int(entry["routine"], 16)
            with self.subTest(name=name):
                for relative, expected in entry["shape"].items():
                    self.assertIn(routine + relative, by_va)
                    if expected not in ("DATABASE", "COMPARE"):
                        self.assertEqual(by_va[routine + relative], expected)


BRAKES = """//////////////////////
// Classic ////////////
:TYPE VINTAGE
// menu_title

:BRAKE_SPEED 5.0
:BRAKE_RADIUS 0.24 0.24
:BRAKE_MAX_FORCE\t1000.00 6000.00   // trailing comment
:ADDITIONAL_BRAKING 0000.0
//:BRAKE_PAD_FRICTION 1.0
:TYPE CLASSIC
:INHERIT_TYPE VINTAGE
:ADDITIONAL_BRAKING 9000.0
:END
/////////////////////
"""


class ParseBrakeTests(unittest.TestCase):
    def reject(self, text, line, fragment):
        with self.assertRaises(TextDatabaseError) as caught:
            parse_brakes(text, TAGS)
        self.assertEqual(caught.exception.line, line)
        self.assertIn(fragment, str(caught.exception))

    def test_valid(self):
        records = parse_brakes(BRAKES.replace("\n", "\r\n").encode("ascii"), TAGS)
        self.assertEqual([(record["type"], record["line"]) for record in records], [("VINTAGE", 3), ("CLASSIC", 11)])
        vintage = records[0]
        self.assertEqual(list(vintage["fields"]), ["BRAKE_SPEED", "BRAKE_RADIUS", "BRAKE_MAX_FORCE", "ADDITIONAL_BRAKING"])
        self.assertEqual(vintage["fields"]["BRAKE_RADIUS"], {"line": 7, "values": [0.24, 0.24], "rows": []})
        self.assertEqual(vintage["fields"]["BRAKE_MAX_FORCE"]["values"], [1000.0, 6000.0])
        self.assertEqual(vintage["fields"]["ADDITIONAL_BRAKING"]["values"], [0.0])
        self.assertEqual(vintage["untagged"], [])
        self.assertEqual(records[1]["fields"]["INHERIT_TYPE"], {"line": 12, "values": ["VINTAGE"], "rows": []})

    def test_value_count_follows_the_loader_reads(self):
        self.reject(BRAKES.replace(":BRAKE_RADIUS 0.24 0.24", ":BRAKE_RADIUS 0.24"), 7,
                    ":BRAKE_RADIUS needs exactly 2 numbers, as the brake loader reads 2")
        self.reject(BRAKES.replace(":BRAKE_RADIUS 0.24 0.24", ":BRAKE_RADIUS 0.24 0.24 0.24"), 7,
                    ":BRAKE_RADIUS needs exactly 2 numbers")
        self.reject(BRAKES.replace(":BRAKE_SPEED 5.0", ":BRAKE_SPEED 5.0 6.0"), 6,
                    ":BRAKE_SPEED needs exactly 1 number, as the brake loader reads 1")
        self.reject(BRAKES.replace("1000.00 6000.00", "1000.00 STRONG"), 8, ":BRAKE_MAX_FORCE needs exactly 2 numbers")

    def test_tag_the_brake_loader_does_not_store(self):
        self.reject(BRAKES.replace("//:BRAKE_PAD_FRICTION", ":BRAKE_PAD_FRICTION"), 10,
                    ":BRAKE_PAD_FRICTION is not a tag the brake loader stores")
        self.reject(BRAKES.replace(":ADDITIONAL_BRAKING 9000.0", ":NOT_A_TAG 9000.0"), 13, "unknown tag 'NOT_A_TAG'")

    def test_malformed_or_truncated_files(self):
        self.reject(BRAKES.replace(":ADDITIONAL_BRAKING 9000.0", ":ADDITIONAL_BRAKING"), 13,
                    ":ADDITIONAL_BRAKING has no value")
        self.reject(BRAKES.replace(":BRAKE_SPEED 5.0", "BRAKE_SPEED 5.0"), 6, "line does not start with a :TAG")
        self.reject(BRAKES.replace(":BRAKE_SPEED 5.0", ":BRAKE_SPEED 5.0\n:BRAKE_SPEED 4.0"), 7,
                    "duplicate tag 'BRAKE_SPEED' in record 'VINTAGE'")
        self.reject(BRAKES.replace(":TYPE CLASSIC", ":TYPE VINTAGE"), 11, "duplicate record name 'VINTAGE'")
        self.reject(BRAKES.replace(":INHERIT_TYPE VINTAGE", ":INHERIT_TYPE LATER"), 12, "which is not an earlier record")
        self.reject(BRAKES.replace(":TYPE CLASSIC", ":TYPE TWENTY_BYTE_NAME_XYZ"), 11, "does not fit char[20]")
        self.reject(BRAKES.replace(":BRAKE_SPEED 5.0", ":BRAKE_SPEED 5.0.0"), 6, "unparsable value '5.0.0'")
        truncated = BRAKES[:BRAKES.index(":ADDITIONAL_BRAKING 9000.0")]
        self.reject(truncated, 13, "missing :END")
        self.reject(BRAKES.replace(":END", ":END\n:BRAKE_SPEED 1.0"), 15, "content after :END on line 14")


# The brake loader's dispatch head, its next-tag read and its default (unknown tag) branch.
BRAKE_HEAD, BRAKE_NEXT_TAG, BRAKE_DEFAULT = (int(BRAKE_DISPATCH[key], 16) for key in ("head", "next_tag", "default"))


def brake_dispatch(lines, tag_id):
    return follow_dispatch(lines, tag_id, BRAKE_HEAD, BRAKE_NEXT_TAG, BRAKE_DEFAULT)


class BrakeDispatchTests(unittest.TestCase):
    """Follow the committed brake loader disassembly's compare tree; no game data needed."""

    def setUp(self):
        self.lines = load_brake_loader_lines()
        self.tags = load_tag_ids()

    def test_the_committed_export_is_the_loader_span(self):
        self.assertEqual((self.lines[0][0], self.lines[-1][0] < BRAKE_LOADER_SPAN[1]), (BRAKE_LOADER_SPAN[0], True))
        self.assertEqual(asm_lines("; header\n00520889 83f817                   cmp eax, 0x17\n"),
                         [(0x00520889, "cmp eax, 0x17")])

    def test_each_mapped_tag_reaches_its_handler_through_its_compare(self):
        for tag, entry in [*BRAKE_FIELD_STORES.items(), ("INHERIT_TYPE", BRAKE_COPY)]:
            with self.subTest(tag=tag):
                self.assertEqual(self.tags[tag], entry["id"])
                compares, reached = brake_dispatch(self.lines, self.tags[tag])
                self.assertIsNotNone(reached)
                self.assertEqual(compares[-1], (int(entry["compare"], 16), entry["id"]))
                if "after_range" in entry:
                    self.assertIn(int(entry["after_range"], 16) + 2, reached)

    def test_each_handler_reads_and_writes_exactly_the_mapped_sites(self):
        text = dict(self.lines)
        for tag, entry in BRAKE_FIELD_STORES.items():
            with self.subTest(tag=tag):
                reached = brake_dispatch(self.lines, entry["id"])[1]
                expected = {int(va, 16): ("dword", "edi", int(offset, 16))
                            for offset, store in entry["offsets"].items() for va in store["sites"]}
                self.assertEqual(text_database.record_writes(self.lines, reached), expected)
                reads = sorted(va for va in reached if text[va] == "call 0x42e680")
                self.assertEqual(reads, [int(store["read"], 16) for store in entry["offsets"].values()])
                # One float read per stored offset: the tag's value count.
                self.assertEqual(len(reads), {"BRAKE_RADIUS": 2, "BRAKE_MAX_FORCE": 2}.get(tag, 1))
        reached = brake_dispatch(self.lines, BRAKE_COPY["id"])[1]
        self.assertEqual(text_database.record_writes(self.lines, reached), {})
        self.assertEqual(text[int(BRAKE_COPY["call"], 16)], "call 0x5209d0")

    def test_every_other_registry_tag_reaches_the_default_branch(self):
        handled = {*BRAKE_FIELD_STORES, "INHERIT_TYPE"}
        for tag, tag_id in self.tags.items():
            if tag not in handled:
                with self.subTest(tag=tag):
                    self.assertIsNone(brake_dispatch(self.lines, tag_id)[1])

    def test_committed_disassembly_agrees_with_the_map(self):
        self.assertEqual(brake_dispatch_problems(self.lines, self.tags), [])

    def test_disagreements_are_reported(self):
        stores = drifted(BRAKE_FIELD_STORES, ("BRAKE_RADIUS", "offsets", "0x20", "sites"), ["0x00520905"])
        self.assertReports("BRAKE_RADIUS: its handler writes", brake_dispatch_problems(self.lines, self.tags, stores))
        stores = drifted(BRAKE_FIELD_STORES, ("BRAKE_SPEED", "compare"), "0x005208f3")
        self.assertReports("BRAKE_SPEED: the last compare on its path", brake_dispatch_problems(self.lines, self.tags,
                                                                                                 stores))
        stores = drifted(BRAKE_FIELD_STORES, ("ADDITIONAL_BRAKING",), None)
        problems = brake_dispatch_problems(self.lines, self.tags, stores)
        self.assertIn("registry tag ADDITIONAL_BRAKING (0x2) reaches a brake loader handler but is not mapped", problems)
        self.assertIn("the brake loader writes the record at 0x00520960 (fstp dword ptr [edi + 0x30]), which is in no "
                      "mapped tag", problems)
        stores = drifted(BRAKE_FIELD_STORES, ("BRAKE_SPEED", "offsets", "0x14", "read"), "0x005208fe")
        self.assertReports("BRAKE_SPEED: its handler calls the float reader at ['0x520919']",
                           brake_dispatch_problems(self.lines, self.tags, stores))
        self.assertIn("BRAKE_PAD_FRICTION (0x1d) reaches the brake loader's default branch, not a handler",
                      brake_dispatch_problems(self.lines, {**self.tags, "BRAKE_PAD_FRICTION": 0x1d},
                                              {**BRAKE_FIELD_STORES, "BRAKE_PAD_FRICTION": BRAKE_FIELD_STORES["BRAKE_SPEED"]}))

    def test_a_planted_store_outside_any_handler_is_reported(self):
        # The default branch writing the record would drop nothing from the compare tree but must still be caught.
        lines = [(va, "fstp dword ptr [edi + 0x18]" if va == 0x0052099b else line) for va, line in self.lines]
        self.assertIn("the brake loader writes the record at 0x0052099b (fstp dword ptr [edi + 0x18]), which is in no "
                      "mapped tag", brake_dispatch_problems(lines, self.tags))

    def test_map_covers_exactly_the_brake_tags(self):
        self.assertEqual(set(BRAKE_FIELD_STORES), BRAKE_TAGS)
        self.assertEqual(unmapped_brake_tags(), ([], []))
        self.assertEqual(unmapped_brake_tags(drifted(BRAKE_FIELD_STORES, ("BRAKE_SPEED",), None)), (["BRAKE_SPEED"], []))
        self.assertEqual(unmapped_brake_tags({**BRAKE_FIELD_STORES, "CAPACITY": {}}), ([], ["CAPACITY"]))

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)


class BrakeEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()
        self.tags = load_tag_ids()

    def problems(self, evidence=None, stores=None, brake_copy=None, tags=None, record=None, dispatch=None):
        return brake_evidence_problems(self.evidence if evidence is None else evidence,
                                       self.tags if tags is None else tags, stores, brake_copy, record, dispatch)

    def without(self, *vas):
        return [site for site in self.evidence if site["va"] not in vas]

    def replaced(self, va, **fields):
        return [{**site, **fields} if site["va"] == va else site for site in self.evidence]

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_evidence_agrees_with_the_map(self):
        self.assertEqual(self.problems(), [])

    def test_wrong_id_is_reported(self):
        problems = self.problems(stores=drifted(BRAKE_FIELD_STORES, ("BRAKE_RADIUS", "id"), 0x1a))
        self.assertIn("BRAKE_RADIUS: analysis/tags.json gives registry ID 0x19, the map says 0x1a", problems)
        self.assertIn("BRAKE_RADIUS: compare site 0x005208f3 (83f819) is not cmp eax, 0x1a", problems)
        self.assertIn("ADDITIONAL_BRAKING: analysis/tags.json gives registry ID 0x3, the map says 0x2",
                      self.problems(tags={**self.tags, "ADDITIONAL_BRAKING": 3}))

    def test_missing_site_is_reported(self):
        removals = {
            0x00520834: "Brake allocation size: no byte-checked brake loader site at 0x00520834",
            0x00520851: "Brake database store: no byte-checked brake loader site at 0x00520851",
            0x00520882: "Brake next-tag call: no byte-checked brake loader site at 0x00520882",
            0x005208ac: "Brake record allocation: no byte-checked brake loader site at 0x005208ac",
            0x005208cc: "Brake name read: no byte-checked brake loader site at 0x005208cc",
            0x005817c4: "Brake file name: no byte-checked data 'cars\\\\brakdata' at 0x005817c4",
            0x005817fc: "Brake default branch message: no byte-checked data",
            0x005209a9: "Brake default branch next tag: no byte-checked brake loader site at 0x005209a9",
            0x00520889: "BRAKE_MAX_FORCE compare: no byte-checked brake loader site at 0x00520889",
            0x00520915: "BRAKE_SPEED selecting jg: no byte-checked brake loader site at 0x00520915",
            0x00520908: "BRAKE_RADIUS + 0x20 float read: no byte-checked brake loader site at 0x00520908",
            0x005208e9: "BRAKE_MAX_FORCE + 0x2c: no byte-checked brake loader site at 0x005208e9",
            0x00520926: "INHERIT_TYPE compare: no byte-checked brake loader site at 0x00520926",
            0x0052093f: "INHERIT_TYPE parent lookup: no byte-checked brake loader site at 0x0052093f",
            0x00520948: "INHERIT_TYPE copy call: no byte-checked brake loader site at 0x00520948",
            0x00520a39: "brake lookup + 0x19: no byte-checked brake lookup site at 0x00520a39",
            0x005209d4: "Brake copy record in EBX: no byte-checked brake copy site at 0x005209d4",
            0x005209e4: "Brake copy + 0x14 store: no byte-checked brake copy site at 0x005209e4",
            0x00520a08: "Brake copy block + 0x24 movsd: no byte-checked brake copy site at 0x00520a08",
            0x00520a1c: "Brake copy ret: no byte-checked brake copy site at 0x00520a1c",
        }
        for va, fragment in removals.items():
            with self.subTest(va=f"0x{va:08x}"):
                self.assertReports(fragment, self.problems(self.without(va)))

    def test_wrong_bytes_are_reported(self):
        self.assertReports("Brake allocation size: site 0x00520834 (ba30000000) is not ba34000000",
                           self.problems(self.replaced(0x00520834, bytes="ba30000000")))
        self.assertReports("Brake default branch: site 0x005209a9 (e9ccfeffff) is not a jump back to 0x0052087b",
                           self.problems(self.replaced(0x005209a9, bytes="e9ccfeffff")))
        self.assertReports("Brake file name: no byte-checked data",
                           self.problems(record=drifted(BRAKE_RECORD, ("file", "name"), "cars\\geardata")))
        self.assertReports("INHERIT_TYPE: the parent lookup at 0x0052093f is not passed the buffer the name was read",
                           self.problems(self.replaced(0x0052093c, bytes="8d45d0")))
        self.assertReports("brake lookup + 0x06: site 0x00520a26 (a1c4735900) is not a174745900",
                           self.problems(record=drifted(BRAKE_RECORD, ("database", "va"), "0x00597474")))

    def test_selecting_jg_must_be_a_jg_about_its_tag(self):
        self.assertIn("BRAKE_MAX_FORCE: selecting site 0x005208d6 (7d16) is not a jg whose claim is about "
                      "BRAKE_MAX_FORCE", self.problems(self.replaced(0x005208d6, bytes="7d16")))
        self.assertIn("BRAKE_SPEED: selecting site 0x00520915 (7f0f) is not a jg whose claim is about BRAKE_SPEED",
                      self.problems(self.replaced(0x00520915, claim="BRAKE_RADIUS is selected")))

    def test_store_at_the_wrong_offset_or_out_of_order_is_reported(self):
        stores = drifted(BRAKE_FIELD_STORES, ("BRAKE_RADIUS", "offsets"),
                         {"0x20": BRAKE_FIELD_STORES["BRAKE_RADIUS"]["offsets"]["0x1c"],
                          "0x1c": BRAKE_FIELD_STORES["BRAKE_RADIUS"]["offsets"]["0x20"]})
        problems = self.problems(stores=stores)
        self.assertReports("BRAKE_RADIUS + 0x20: site 0x00520905 (d95f1c) is not a kind store, width dword, base edi, "
                           "disp 0x20, register st0 instruction", problems)
        stores = drifted(BRAKE_FIELD_STORES, ("BRAKE_MAX_FORCE", "offsets", "0x28", "read"), "0x005208e4")
        problems = self.problems(stores=stores)
        self.assertIn("BRAKE_MAX_FORCE + 0x28: store 0x005208e1 does not follow its read 0x005208e4 before the tag's "
                      "next read", problems)
        stores = drifted(BRAKE_FIELD_STORES, ("BRAKE_SPEED", "offsets", "0x14", "width"), "byte")
        self.assertIn("BRAKE_SPEED + 0x14: a float read is stored once as a dword", self.problems(stores=stores))

    def test_unmapped_tag_or_store_is_reported(self):
        problems = self.problems(stores=drifted(BRAKE_FIELD_STORES, ("ADDITIONAL_BRAKING",), None))
        self.assertIn("byte-checked record store at 0x00520960 (d95f30) is in no mapped tag", problems)
        self.assertIn("the copy writes +0x18..+0x1b, +0x24..+0x27, +0x30..+0x33 that no mapped tag stores; "
                      "BRAKE_COPIED_ONLY lists +0x18..+0x1b, +0x24..+0x27", problems)
        problems = self.problems(stores=drifted(BRAKE_FIELD_STORES, ("BRAKE_SPEED", "offsets", "0x14", "sites"), []))
        self.assertIn("BRAKE_SPEED + 0x14: a float read is stored once as a dword", problems)
        self.assertIn("byte-checked record store at 0x0052091e (d95f14) is in no mapped tag", problems)

    def test_store_sites_must_belong_to_their_tag(self):
        self.assertReports("BRAKE_SPEED + 0x14: the claim at 0x0052091e is not about BRAKE_SPEED",
                           self.problems(self.replaced(0x0052091e, claim="ADDITIONAL_BRAKING stores")))

    def test_copy_moves_and_blocks_are_checked(self):
        problems = self.problems(brake_copy=drifted(BRAKE_COPY, ("moves", "0x30"), None))
        self.assertIn("byte-checked copy store at 0x00520a15 (894330) is in no mapped move", problems)
        self.assertIn("mapped stores the copy misses: +0x30..+0x33", problems)
        problems = self.problems(brake_copy=drifted(BRAKE_COPY, ("blocks", "0x24", "size"), 0x14))
        self.assertIn("Brake copy block + 0x24 size: site 0x005209f7 (b90c000000) is not b914000000", problems)
        self.assertIn("the copy writes the name or past the record: +0x34..+0x37", problems)
        self.assertReports("Brake copy + 0x30 load: site 0x00520a12 (8b4234) is not",
                           self.problems(self.replaced(0x00520a12, bytes="8b4234")))
        problems = self.problems(brake_copy=drifted(BRAKE_COPY, ("blocks", "0x24", "record"), "eax"))
        self.assertIn("Brake copy block + 0x24: the destination 0x005209ff uses EAX after 0x005209e8", problems)
        self.assertReports("Brake copy block + 0x24 destination: site 0x005209ff (8d7b24) is not", problems)

    def test_copied_only_offsets_are_exactly_what_no_tag_stores(self):
        stored = text_database.engine_stored_bytes(BRAKE_FIELD_STORES)
        self.assertEqual(byte_ranges(set(range(0x14, 0x34)) - set(stored)), "+0x18..+0x1b, +0x24..+0x27")
        self.assertEqual(set(BRAKE_COPIED_ONLY), {"0x18", "0x24"})
        with mock.patch.dict(text_database.BRAKE_COPIED_ONLY, {"0x18": "copied_only_18"}, clear=True):
            self.assertIn("the copy writes +0x18..+0x1b, +0x24..+0x27 that no mapped tag stores; BRAKE_COPIED_ONLY "
                          "lists +0x18..+0x1b", self.problems())

    @unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
    def test_decoder_agrees_with_capstone_on_every_brake_site(self):
        decoded = dict(decoded_evidence())
        brake = [(va, raw) for va, raw, _ in EVIDENCE if BRAKE_LOADER_SPAN[0] <= va < 0x00520A57]
        self.assertEqual(len(brake), 96)
        for va, raw in brake:
            mine = memory_operand(raw)
            if mine is None:
                continue
            with self.subTest(va=f"0x{va:08x}"):
                sign, disp = "-" if mine["disp"] < 0 else "+", abs(mine["disp"])
                self.assertIn(f"[{mine['base']} {sign} {disp if disp < 10 else hex(disp)}]", decoded[va])
                if mine["width"]:
                    self.assertIn(f"{mine['width']} ptr", decoded[va])
        for tag, entry in [*BRAKE_FIELD_STORES.items(), ("INHERIT_TYPE", BRAKE_COPY)]:
            with self.subTest(tag=tag):
                self.assertEqual(decoded[int(entry["compare"], 16)],
                                 f"cmp eax, {entry['id'] if entry['id'] < 10 else hex(entry['id'])}")
        for entry in BRAKE_FIELD_STORES.values():
            for offset, store in entry["offsets"].items():
                self.assertEqual(decoded[int(store["read"], 16)], "call 0x42e680")
                self.assertEqual(decoded[int(store["sites"][0], 16)], f"fstp dword ptr [edi + 0x{int(offset, 16):x}]")
        self.assertEqual(decoded[int(BRAKE_COPY["call"], 16)], "call 0x5209d0")
        self.assertEqual({va for va, _ in brake if va >= 0x00520A20},
                         {0x00520A20 + relative for relative in LOOKUP_SHAPE})
        data = {va: raw for va, raw, _ in DATA_EVIDENCE}
        self.assertEqual(bytes.fromhex(data[0x005817c4]), b"cars\\brakdata\0")
        self.assertEqual(bytes.fromhex(data[0x005817fc]), b"DB_BRAKE: unknown data file tag %d\0")


class BrakeLayoutTests(unittest.TestCase):
    def test_committed_header_agrees_with_the_map(self):
        self.assertEqual(brake_layout_problems(ENGINE_HEADER), [])

    def test_offset_that_disagrees_with_the_header_is_reported(self):
        swapped = ENGINE_HEADER.replace("    float brake_speed;\n    uint32_t copied_only_18;\n",
                                        "    uint32_t copied_only_18;\n    float brake_speed;\n")
        self.assertNotEqual(swapped, ENGINE_HEADER)
        problems = brake_layout_problems(swapped)
        self.assertIn("BRAKE_SPEED + 0x14: Fr3BrakeRecord.brake_speed is at +0x18", problems)
        self.assertIn("copied only + 0x18: Fr3BrakeRecord.copied_only_18 is at +0x14", problems)

    def test_name_size_and_assertions_are_checked(self):
        stores = drifted(BRAKE_FIELD_STORES, ("BRAKE_RADIUS", "offsets", "0x20", "field"), "brake_radius_2")
        self.assertIn("BRAKE_RADIUS + 0x20: Fr3BrakeRecord has no field brake_radius_2",
                      brake_layout_problems(ENGINE_HEADER, stores))
        line = '_Static_assert(offsetof(Fr3BrakeRecord, brake_max_force_second) == 0x2c, "BRAKE_MAX_FORCE second value");\n'
        self.assertIn(line, ENGINE_HEADER)
        self.assertEqual(brake_layout_problems(ENGINE_HEADER.replace(line, "")),
                         ["BRAKE_MAX_FORCE + 0x2c: the header does not _Static_assert offsetof(Fr3BrakeRecord, "
                          "brake_max_force_second) == 0x2c"])
        grown = ENGINE_HEADER.replace("    float additional_braking;\n} Fr3BrakeRecord;",
                                      "    float additional_braking;\n    float extra;\n} Fr3BrakeRecord;")
        self.assertIn("Fr3BrakeRecord is 0x38 bytes, not 0x34", brake_layout_problems(grown))

    def test_header_provenance_names_the_byte_checked_brake_offsets(self):
        self.assertIn("Every Fr3BrakeRecord field from +0x14 on is byte-checked", ENGINE_HEADER)


def brake_entry(status, path, source, line, values, offsets=("0x14",)):
    return {"status": status, "values": values, "source": source, "source_line": line, "path": path,
            "offsets": list(offsets)}


class EffectiveBrakeFieldsTests(unittest.TestCase):
    TEXT = """:TYPE ROOT
:BRAKE_SPEED 5.0
:BRAKE_RADIUS 0.24 0.25
:TYPE MID
:ADDITIONAL_BRAKING 1.0
:INHERIT_TYPE ROOT
:BRAKE_RADIUS 0.3 0.31
:TYPE LEAF
:INHERIT_TYPE MID
:BRAKE_MAX_FORCE 10.0 20.0
:END
"""

    def test_inheriting_brakes_get_effective_fields_with_provenance(self):
        records = parse_brakes(self.TEXT, TAGS)
        fields = effective_brake_fields(records)
        self.assertEqual(list(fields), ["MID", "LEAF"])
        leaf = fields["LEAF"]
        self.assertEqual(leaf["inherit_type"], {"line": 9, "parent": "MID"})
        self.assertEqual(leaf["fields"]["BRAKE_SPEED"],
                         brake_entry("inherited", ["LEAF", "MID", "ROOT"], "ROOT", 2, [5.0]))
        self.assertEqual(leaf["fields"]["BRAKE_RADIUS"],
                         brake_entry("inherited", ["LEAF", "MID"], "MID", 7, [0.3, 0.31], ("0x1c", "0x20")))
        self.assertEqual(leaf["fields"]["BRAKE_MAX_FORCE"],
                         brake_entry("declared", ["LEAF"], "LEAF", 10, [10.0, 20.0], ("0x28", "0x2c")))
        # MID's ADDITIONAL_BRAKING came before its INHERIT_TYPE, so the copy overwrote it with ROOT's zero-fill.
        self.assertEqual(fields["MID"]["overwritten"], [{"tag": "ADDITIONAL_BRAKING", "line": 5, "values": [1.0]}])
        self.assertEqual(leaf["fields"]["ADDITIONAL_BRAKING"],
                         {"status": ZERO_FILLED, "path": ["LEAF", "MID", "ROOT"], "offsets": ["0x30"]})
        check_effective_scalars(records, fields, BRAKE_FIELD_STORES, "Brake effective field")

    def test_the_check_refuses_a_tampered_entry(self):
        records = parse_brakes(self.TEXT, TAGS)
        fields = copy.deepcopy(effective_brake_fields(records))
        fields["LEAF"]["fields"]["BRAKE_SPEED"]["source"] = "MID"
        with self.assertRaisesRegex(ValueError, "Brake effective field disagrees with the parent-first derivation: "
                                                "LEAF BRAKE_SPEED"):
            check_effective_scalars(records, fields, BRAKE_FIELD_STORES, "Brake effective field")

    def test_records_without_inherit_type_have_no_entry(self):
        self.assertEqual(effective_brake_fields(parse_brakes(brake_file(), TAGS)), {})


class VerifyBrakeTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.game = Path(directory.name)
        (self.game / "DATA/ASCII/CARS").mkdir(parents=True)
        for stem, text in (("engines", engine_file()), ("gearboxes", gearbox_file()), ("tyres", tyre_file()),
                           ("cars", car_file()), ("brakes", brake_file()), ("bodies", body_file()),
                           ("setups", setup_file())):
            self.write(stem, text)

    def write(self, stem, text):
        (self.game / text_database.DATABASES[stem]).write_text(text, newline="")

    def verify(self, **kwargs):
        return verify_text_databases(self.game, TAGS, **kwargs)

    def test_reject_wrong_brake_count(self):
        self.write("brakes", brake_file(11))
        with self.assertRaisesRegex(ValueError, "Brake record count mismatch: 11"):
            self.verify()

    def test_reject_missing_brake_tag(self):
        self.write("brakes", brake_file(tags=BRAKE_TAGS - {"BRAKE_SPEED"}))
        with self.assertRaisesRegex(ValueError, "Brake tag set mismatch: BRAKE0"):
            self.verify()

    def test_reject_a_tag_the_loader_does_not_store(self):
        self.write("brakes", brake_file().replace(":TYPE BRAKE3", ":TYPE BRAKE3\r\n:BRAKE_PAD_FRICTION 1.0"))
        with self.assertRaisesRegex(TextDatabaseError, ":BRAKE_PAD_FRICTION is not a tag the brake loader stores"):
            self.verify()

    def test_reject_an_inheriting_brake(self):
        self.write("brakes", brake_file(inherit={3: 1}))
        with self.assertRaisesRegex(ValueError, "Brakes that declare INHERIT_TYPE: BRAKE3"):
            self.verify()

    def test_reject_brake_store_without_evidence(self):
        evidence = [site for site in load_field_evidence() if site["va"] != 0x0052090d]
        with self.assertRaisesRegex(ValueError, "Brake stores lack byte-checked evidence: BRAKE_RADIUS \\+ 0x20: no "
                                                "byte-checked brake loader site at 0x0052090d"):
            self.verify(evidence=evidence)

    def test_reject_brake_dispatch_or_header_disagreement(self):
        lines = [(va, "fstp dword ptr [edi + 0x24]" if va == 0x0052099b else line)
                 for va, line in load_brake_loader_lines()]
        with self.assertRaisesRegex(ValueError, "Brake loader dispatch disagrees with BRAKE_FIELD_STORES: the brake "
                                                "loader writes the record at 0x0052099b"):
            self.verify(brake_loader=lines)
        header = ENGINE_HEADER.replace('_Static_assert(offsetof(Fr3BrakeRecord, brake_speed) == 0x14, "BRAKE_SPEED");\n',
                                       "")
        with self.assertRaisesRegex(ValueError, "Brake stores disagree with recovered/fr3_database_layouts.h"):
            self.verify(header=header)

    def test_main_writes_brakes_with_their_effective_fields(self):
        output = self.game / "out"
        argv = ["text_database.py", str(self.game), "--output", str(output),
                "--tags", str(text_database.REPO_ROOT / "analysis/tags.json")]
        with mock.patch.object(sys, "argv", argv), mock.patch("builtins.print"):
            text_database.main()
        brakes = json.loads((output / "brakes.json").read_text())
        expected = read_database(self.game, text_database.DATABASES["brakes"], TAGS)
        self.assertEqual(list(brakes), ["source", "sha256", "records", "effective_fields"])
        self.assertEqual((brakes["source"], brakes["sha256"]), ("DATA/ASCII/CARS/BRAKDATA.DAT", expected["sha256"]))
        self.assertEqual(brakes["records"], expected["records"])
        self.assertEqual(len(brakes["records"]), 12)
        self.assertEqual(brakes["records"][0]["fields"]["BRAKE_RADIUS"]["values"], [5.0, 5.0])
        self.assertEqual(brakes["effective_fields"], {})
        self.write("brakes", brake_file(inherit={3: 1}))
        counts = text_database.write_databases(self.game, output, TAGS, ("brakes",))
        self.assertEqual(counts, {"brakes": 12})
        brakes = json.loads((output / "brakes.json").read_text())
        self.assertEqual(list(brakes["effective_fields"]), ["BRAKE3"])
        self.assertEqual(brakes["effective_fields"]["BRAKE3"]["fields"]["BRAKE_SPEED"]["status"], "declared")


MASS_WORDS = ("BODYWORK", "DRIVER", "ENGINE", "FUEL", "TRANSMISSION", "WHEEL", "ballast")


def body_file(count=72, roots=22, aerofoils=12, early="POWERSTROKE", warn=None, masses=1330, spheres=336, owners=6,
              derived=tuple(BODY_DEMO_DERIVED_DIMENSIONS)):
    """Mirror the demo's body database: `count` records, the first `roots` declaring every once-per-record tag but
    GENERIC_BODY_FLAG (which only the first declares), the rest inheriting one of the first `owners` roots and
    declaring OBJECT_3D_SHAPE before their INHERIT_TYPE and MODEL_CD_FACTOR after it; `aerofoils` AEROFOIL blocks go to
    the first roots in FRONT_SPOILER, REAR_SPOILER pairs, so each of the `owners` roots owns two in the demo shape.
    The last record is `early`, which declares DIMENSIONS before its INHERIT_TYPE; `warn` (a record index) declares
    MODEL_CD_FACTOR there instead, so the copy would warn. Each inheriting record has one MASS line before its
    INHERIT_TYPE and one after; the roots share the rest of `masses` MASS lines and all `spheres` COLLISION_SPHERE
    lines, the first root taking the remainder. The last len(`derived`) roots, which no record inherits, take those
    names and declare DIMENSIONS 0, 0, 0 after all their lines, as the demo's derived bodies do."""
    lines = ["// banner", "//////"]
    names = [f"BODY{i}" for i in range(count - 1)] + [early]
    names[roots - len(derived):roots] = derived
    root_masses, extra_masses = divmod(masses - 2 * (count - roots), roots)
    root_spheres, extra_spheres = divmod(spheres, roots)
    for i, name in enumerate(names):
        lines += [f":TYPE {name}", "// menu_title"]
        if i < roots:
            if i == 0:
                lines.append(":GENERIC_BODY_FLAG 1")
            lines += [f":OBJECT_3D_SHAPE SHAPE{i}", ":OPEN_TOP 0", ":BUMPER_HEIGHT                  0.42, 0.42",
                      ":MODEL_CD_FACTOR 3.0", ":MODEL_DOWNFORCE_FACTOR 1.0", "",
                      ":MASS BODYWORK          40.0     -0.5    -0.5     0.5",
                      ":MASS DRIVER  70.0\t0.0 0.5 0.0", ":COLLISION_SPHERE       0.33    -0.33   0.33    0.166"]
            lines += [f":MASS {MASS_WORDS[k % len(MASS_WORDS)]} {k % 9 + 0.1:.1f} 0.1 -0.2 {k / 8}"
                      for k in range(root_masses - 2 + (extra_masses if i == 0 else 0))]
            lines += [f":COLLISION_SPHERE {k / 4} -0.3 0.3 {k % 5 / 10 + 0.1:.1f}"
                      for k in range(root_spheres - 1 + (extra_spheres if i == 0 else 0))]
            for k in range(2 * i, min(2 * i + 2, aerofoils)):
                lines += [":AEROFOIL                       ",
                          f"        :TYPE {('FRONT_SPOILER', 'REAR_SPOILER')[k % 2]}             ",
                          *(f"        :POSITION {x} {0.06 + k / 100 + rise:.2f} {(2.25, -2.1)[k % 2] - rise * 5:.2f}"
                            for x, rise in (("-0.8", 0), ("0.8", 0), ("0.8", 0.24), ("-0.8", 0.24)))]
            lines.append(":DIMENSIONS             0.0    0.0    0.0" if name in derived else ":DIMENSIONS 1.8 1.4 4.2")
            continue
        lines.append(f":OBJECT_3D_SHAPE SHAPE{i}")
        if name == early:
            lines.append(":DIMENSIONS 2.0 1.6 4.6")
        if i == warn:
            lines.append(":MODEL_CD_FACTOR 2.0")
        lines += [":MASS BODYWORK 50.00 0.80 0.40 -2.0", f":INHERIT_TYPE BODY{i % owners}", ":MASS FUEL 0.3 0.0 0.0 0.1"]
        if i != warn:
            lines.append(":MODEL_CD_FACTOR 3.0")
    return "\r\n".join(lines + [":END                            ", "//////"]) + "\r\n"


BODIES = """// Misc Objects
:TYPE CONE
:GENERIC_BODY_FLAG 1

:MASS BODYWORK          10.0    -0.25   0.5     0.25
:MASS BODYWORK          10.0    0.25    0.5     0.25
:COLLISION_SPHERE 0.0   -0.5     0.0     0.3
:COLLISION_SPHERE 0.0\t0.0     0.0     0.2
:DIMENSIONS             0.0    0.0    0.0

:TYPE FORD_GT
:OBJECT_3D_SHAPE 04LIGHT
:OPEN_TOP 0
:BUMPER_HEIGHT                  0.43, 0.46
:MODEL_CD_FACTOR 2.5
:MODEL_DOWNFORCE_FACTOR 1.5
:MASS ENGINE 90.0 0.0 0.4 -1.0
:AEROFOIL
        :TYPE FRONT_SPOILER
        :POSITION -0.8  0.06    2.25
        :POSITION 0.8   0.06    2.25
        :POSITION 0.8   0.30    1.02
        :POSITION -0.8  0.30    1.02
:DIMENSIONS 1.9 1.1 4.6
:TYPE FORD_GT_DERIVED
:OBJECT_3D_SHAPE GTDERIV
:MODEL_DOWNFORCE_FACTOR 4.0
:INHERIT_TYPE FORD_GT
:MODEL_CD_FACTOR 3.0
:END
"""


class ParseBodyTests(unittest.TestCase):
    def test_records_fields_repeated_lists_and_nested_aerofoils(self):
        records = parse_bodies(BODIES, TAGS)
        self.assertEqual([(record["type"], record["line"]) for record in records],
                         [("CONE", 2), ("FORD_GT", 11), ("FORD_GT_DERIVED", 25)])
        cone, gt, derived = records
        # CONE's zero DIMENSIONS gets what 0x005206f0 stores from its two COLLISION_SPHERE lines above it.
        self.assertEqual(cone["fields"], {"GENERIC_BODY_FLAG": {"line": 3, "values": [1]},
                                          "DIMENSIONS": {"line": 9, "values": [0.0, 0.0, 0.0],
                                                         "recomputed_by": "0x005206f0",
                                                         "derived": [0.6000000238418579, 1.0, 0.6000000238418579],
                                                         "derived_bits": ["0x3f19999a", "0x3f800000", "0x3f19999a"],
                                                         "derived_58": 0, "derived_flag": 1, "derived_from": [7, 8]}})
        self.assertEqual(cone["repeated"]["MASS"], [
            {"line": 5, "values": ["BODYWORK", 10.0, -0.25, 0.5, 0.25],
             "written": ["BODYWORK", "10.0", "-0.25", "0.5", "0.25"]},
            {"line": 6, "values": ["BODYWORK", 10.0, 0.25, 0.5, 0.25],
             "written": ["BODYWORK", "10.0", "0.25", "0.5", "0.25"]}])
        self.assertEqual([item["line"] for item in cone["repeated"]["COLLISION_SPHERE"]], [7, 8])
        self.assertEqual(list(cone["repeated"]), ["COLLISION_SPHERE", "MASS"])
        self.assertEqual(gt["fields"]["OBJECT_3D_SHAPE"], {"line": 12, "values": ["04LIGHT"]})
        self.assertEqual(gt["fields"]["BUMPER_HEIGHT"], {"line": 14, "values": [0.43, 0.46], "written": ["0.43,", "0.46"]})
        self.assertEqual(gt["aerofoils"], [{"line": 18, "declarations": [
            {"tag": "TYPE", "line": 19, "values": ["FRONT_SPOILER"]},
            {"tag": "POSITION", "line": 20, "values": [-0.8, 0.06, 2.25], "written": ["-0.8", "0.06", "2.25"]},
            {"tag": "POSITION", "line": 21, "values": [0.8, 0.06, 2.25], "written": ["0.8", "0.06", "2.25"]},
            {"tag": "POSITION", "line": 22, "values": [0.8, 0.3, 1.02], "written": ["0.8", "0.30", "1.02"]},
            {"tag": "POSITION", "line": 23, "values": [-0.8, 0.3, 1.02], "written": ["-0.8", "0.30", "1.02"]}]}])
        # The block's :TYPE did not start a record, and DIMENSIONS after the block belongs to FORD_GT.
        self.assertEqual(gt["fields"]["DIMENSIONS"]["line"], 24)
        self.assertEqual(derived["fields"]["INHERIT_TYPE"], {"line": 28, "values": ["FORD_GT"]})
        self.assertEqual(derived["aerofoils"], [])

    def test_the_demo_shaped_file_parses(self):
        records = parse_bodies(body_file(), TAGS)
        self.assertEqual(len(records), 72)
        self.assertEqual(sum("INHERIT_TYPE" in record["fields"] for record in records), 50)
        self.assertEqual(sum(len(record["aerofoils"]) for record in records), 12)
        self.assertEqual(text_database.body_tags_used(records), BODY_DEMO_TAGS)

    def assertRefused(self, text, fragment):
        with self.assertRaisesRegex(TextDatabaseError, fragment):
            parse_bodies(text, TAGS)

    def test_malformed_values_are_refused(self):
        self.assertRefused(BODIES.replace(":MODEL_CD_FACTOR 2.5", ":MODEL_CD_FACTOR 2.5x"), "line 15: unparsable "
                                                                                          "number '2.5x'")
        self.assertRefused(BODIES.replace(":MODEL_CD_FACTOR 2.5", ":MODEL_CD_FACTOR 2.5 1.0"),
                           "line 15: :MODEL_CD_FACTOR needs exactly 1 number, as the body loader reads 1")
        self.assertRefused(BODIES.replace("1.9 1.1 4.6", "1.9 1.1"), "line 24: :DIMENSIONS needs exactly 3 numbers")
        self.assertRefused(BODIES.replace("0.43, 0.46", "0.43 0.46, 0.5"), "line 14: :BUMPER_HEIGHT allows one comma")
        self.assertRefused(BODIES.replace("0.43, 0.46", "0.43,"), "line 14: :BUMPER_HEIGHT needs exactly 2 numbers")
        self.assertRefused(BODIES.replace(":MASS ENGINE 90.0", ":MASS 90.0"), "line 17: :MASS needs 1 word and 4 "
                                                                            "numbers")
        self.assertRefused(BODIES.replace(":MASS ENGINE 90.0", ":MASS ENGINE ENGINE"), "line 17: unparsable number")
        self.assertRefused(BODIES.replace("0.0   -0.5     0.0     0.3", "0.0 -0.5 0.0"),
                           "line 7: :COLLISION_SPHERE needs 0 words and 4 numbers")
        self.assertRefused(BODIES.replace("04LIGHT", "SHAPE_NAME_TOO_LONG_X"), "line 12: :OBJECT_3D_SHAPE name "
                                                                            "'SHAPE_NAME_TOO_LONG_X' does not fit")
        self.assertRefused(BODIES.replace("04LIGHT", "A B"), "line 12: :OBJECT_3D_SHAPE needs exactly one name")
        self.assertRefused(BODIES.replace(":OPEN_TOP 0", "OPEN_TOP 0"), "line 13: line does not start with a :TAG")
        self.assertRefused(BODIES.replace(":TYPE FORD_GT_DERIVED", ":TYPE FORD-GT"), "line 25: record name 'FORD-GT'")
        self.assertRefused(BODIES.replace("FORD_GT_DERIVED", "FORD_GT_DERIVED_LONG"), "does not fit char\\[20\\]")

    def test_truncated_and_unterminated_files_are_refused(self):
        self.assertRefused(BODIES.replace(":END\n", ""), "missing :END")
        self.assertRefused(BODIES.replace(":END\n", ":END\n:TYPE LATE\n"), "content after :END on line 30")
        self.assertRefused(BODIES[:BODIES.index("        :POSITION 0.8   0.30")], "file ends inside the :AEROFOIL "
                                                                                "block from line 18")
        self.assertRefused(BODIES.replace("        :POSITION -0.8  0.30    1.02\n", ""),
                           "line 23: :AEROFOIL block from line 18 expects :POSITION here, not :DIMENSIONS")
        self.assertRefused(BODIES.replace("        :TYPE FRONT_SPOILER\n", ""),
                           "line 19: :AEROFOIL block from line 18 expects :TYPE here, not :POSITION")
        self.assertRefused(BODIES.replace("        :POSITION -0.8  0.30    1.02\n:DIMENSIONS 1.9 1.1 4.6\n", ":END\n"),
                           ":AEROFOIL block from line 18 expects :POSITION here, not :END")
        self.assertRefused(BODIES.replace("        :POSITION 0.8   0.30    1.02", "        :POSITION 0.8 0.30"),
                           "line 22: :POSITION in an :AEROFOIL block needs exactly 3 numbers")
        self.assertRefused(BODIES.replace(":AEROFOIL", ":AEROFOIL 1.0"), "line 18: :AEROFOIL takes no inline values")

    def test_unknown_undispatched_and_duplicate_input_is_refused(self):
        self.assertRefused(BODIES.replace(":OPEN_TOP 0", ":OPEN_ROOF 0"), "line 13: unknown tag 'OPEN_ROOF'")
        # POSITION outside a block and a registered tag of another database reach the loader's default branch.
        self.assertRefused(BODIES.replace(":OPEN_TOP 0", ":POSITION 0.0 0.0 0.0"),
                           "line 13: :POSITION is not a tag the body loader dispatches")
        self.assertRefused(BODIES.replace(":OPEN_TOP 0", ":BRAKE_SPEED 5.0"),
                           "line 13: :BRAKE_SPEED is not a tag the body loader dispatches")
        self.assertRefused(BODIES.replace(":TYPE FORD_GT_DERIVED", ":TYPE CONE"), "line 25: duplicate record name 'CONE'")
        self.assertRefused(BODIES.replace(":OPEN_TOP 0", ":OPEN_TOP 0\n:OPEN_TOP 1"),
                           "line 14: duplicate tag 'OPEN_TOP' in record 'FORD_GT'")
        self.assertRefused(BODIES.replace(":INHERIT_TYPE FORD_GT", ":INHERIT_TYPE LATER"), "line 28: inherits 'LATER'")
        self.assertRefused(BODIES.replace(":GENERIC_BODY_FLAG 1", ":GENERIC_BODY_FLAG 1\n:INHERIT_TYPE CONE"),
                           "line 4: inherits 'CONE', which is not an earlier record")
        self.assertRefused(":MASS BODYWORK 1.0 0.0 0.0 0.0\n:END\n", "line 1: content before the first :TYPE")
        self.assertRefused(BODIES.replace(":END\n", ":END 1\n"), ":END takes no values")

    def test_value_counts_come_from_the_reader_calls(self):
        self.assertEqual({tag: body_value_count(entry) for tag, entry in BODY_FIELD_STORES.items()},
                         {"GENERIC_BODY_FLAG": 1, "OPEN_TOP": 1, "BUMPER_HEIGHT": 2, "MODEL_CD_FACTOR": 1,
                          "MODEL_DOWNFORCE_FACTOR": 1, "DIMENSIONS": 3, "OBJECT_3D_SHAPE": 1})
        stores = drifted(BODY_FIELD_STORES, ("BUMPER_HEIGHT", "offsets", "0x34"), None)
        with self.assertRaisesRegex(TextDatabaseError, ":BUMPER_HEIGHT needs exactly 1 number"):
            parse_bodies(BODIES, TAGS, stores)
        lists = drifted(BODY_LIST_ELEMENTS, ("MASS", "reads", "float"), 3)
        with self.assertRaisesRegex(TextDatabaseError, ":MASS needs 1 word and 3 numbers"):
            parse_bodies(BODIES, TAGS, lists=lists)
        with self.assertRaisesRegex(TextDatabaseError, ":AEROFOIL is not a tag the body loader dispatches"):
            parse_bodies(BODIES, TAGS, aerofoil={})


BODY_HEAD, BODY_NEXT_TAG, BODY_DEFAULT = (int(BODY_DISPATCH[key], 16) for key in ("head", "next_tag", "default"))


def body_dispatch(lines, tag_id):
    return follow_dispatch(lines, tag_id, BODY_HEAD, BODY_NEXT_TAG, BODY_DEFAULT)


class BodyDispatchTests(unittest.TestCase):
    """Follow the committed body loader disassembly's compare tree; no game data needed."""

    def setUp(self):
        self.lines = load_body_loader_lines()
        self.text = dict(self.lines)
        self.tags = load_tag_ids()

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_the_committed_export_is_the_loader_span(self):
        self.assertEqual((self.lines[0][0], self.lines[-1][0] < BODY_LOADER_SPAN[1]), (BODY_LOADER_SPAN[0], True))

    def test_each_mapped_tag_reaches_its_handler_and_writes_only_its_offsets(self):
        for tag, entry in BODY_FIELD_STORES.items():
            with self.subTest(tag=tag):
                self.assertEqual(self.tags[tag], entry["id"])
                compares, reached = body_dispatch(self.lines, entry["id"])
                self.assertEqual(compares[-1], (int(entry["compare"], 16), entry["id"]))
                writes = text_database.body_writes(self.lines, reached)
                self.assertEqual({(width, offset) for width, _, offset in writes.values()},
                                 {(store["width"], int(offset, 16)) for offset, store in entry["offsets"].items()
                                  if store["reader"] != "string"})
                self.assertTrue(all(text_database.holds_record(self.lines, reached, va, base)
                                    for va, (_, base, _) in writes.items()))
                reads = sorted(va for va in reached
                               if self.text[va] in ("call 0x42e680", "call 0x42e610", "call 0x42e7c0"))
                self.assertEqual(reads, sorted(int(store["read"], 16) for store in entry["offsets"].values()
                                               if "read" in store))
        # OBJECT_3D_SHAPE writes only through the string copy, into record + 0x5c.
        reached = body_dispatch(self.lines, 0xc9)[1]
        self.assertEqual(text_database.body_writes(self.lines, reached), {})
        self.assertIn("call 0x401b20", {self.text[va] for va in reached})
        self.assertIn("add eax, 0x5c", {self.text[va] for va in reached})

    def test_dispatch_only_tags_reach_their_recorded_handlers(self):
        for tag, entry in text_database.body_dispatched().items():
            with self.subTest(tag=tag):
                self.assertEqual(self.tags[tag], entry["id"])
                compares, reached = body_dispatch(self.lines, entry["id"])
                self.assertEqual(compares[-1], (int(entry["compare"], 16), entry["id"]))
                self.assertEqual(text_database.dispatch_entry(self.lines, entry["id"], BODY_HEAD)[1],
                                 int(entry["handler"], 16))
                self.assertIn(int(entry["handler"], 16), reached)
        # AEROFOIL reads its nested :TYPE and four :POSITION tags itself: five next-tag reads, none compared.
        reached = body_dispatch(self.lines, 3)[1]
        self.assertEqual(sum(self.text[va] == "call 0x42e530" for va in reached), 5)

    def test_structural_ids_reach_the_record_creating_and_closing_branches(self):
        compares, reached = body_dispatch(self.lines, -0xe)
        self.assertEqual(compares[-1], (0x0051f9ad, -0xe))
        self.assertEqual(set(text_database.body_writes(self.lines, reached)),
                         {int(va, 16) for entry in BODY_RECORD["initial"].values() for va in entry["sites"]})
        self.assertIn("call 0x42e7c0", {self.text[va] for va in reached})
        compares, reached = body_dispatch(self.lines, -0xb)
        self.assertEqual(compares[-1], (0x0051ffdd, -0xb))
        self.assertIn("ret", {self.text[va] for va in reached})

    def test_every_other_registry_tag_reaches_the_default_branch(self):
        handled = {*BODY_FIELD_STORES, *text_database.body_dispatched(), "INHERIT_TYPE"}
        for tag, tag_id in self.tags.items():
            if tag not in handled:
                with self.subTest(tag=tag):
                    self.assertIsNone(body_dispatch(self.lines, tag_id)[1])
        # POSITION in particular: outside an AEROFOIL block it would be skipped.
        self.assertIsNone(body_dispatch(self.lines, self.tags["POSITION"])[1])

    def test_committed_disassembly_agrees_with_the_maps(self):
        self.assertEqual(body_dispatch_problems(self.lines, self.tags), [])

    def test_disagreements_are_reported(self):
        stores = drifted(BODY_FIELD_STORES, ("BUMPER_HEIGHT", "offsets", "0x34", "sites"), ["0x0051fe3e"])
        self.assertReports("BUMPER_HEIGHT: its handler writes", body_dispatch_problems(self.lines, self.tags, stores))
        stores = drifted(BODY_FIELD_STORES, ("MODEL_CD_FACTOR", "compare"), "0x0051f9ef")
        self.assertReports("MODEL_CD_FACTOR: the last compare on its path",
                           body_dispatch_problems(self.lines, self.tags, stores))
        problems = body_dispatch_problems(self.lines, self.tags, drifted(BODY_FIELD_STORES, ("OPEN_TOP",), None))
        self.assertIn("registry tag OPEN_TOP (0xcf) reaches a body loader handler but is not mapped", problems)
        self.assertIn("the body loader writes 0x0051fab1 (mov byte ptr [edx + 0x1c], al), which is in no mapped tag "
                      "or dispatch-only handler", problems)
        problems = body_dispatch_problems(self.lines, self.tags,
                                          lists=drifted(BODY_LIST_ELEMENTS, ("MASS", "reads", "float"), 3))
        self.assertReports("MASS: its handler calls the readers", problems)
        problems = body_dispatch_problems(self.lines, self.tags,
                                          aerofoil=drifted(BODY_AEROFOIL_ELEMENT, ("handler",), "0x0051fb61"))
        self.assertReports("AEROFOIL: its handler starts at 0x0051fb67", problems)
        problems = body_dispatch_problems(self.lines, self.tags,
                                          lists=drifted(BODY_LIST_ELEMENTS, ("MASS", "record_writes", "0x44"), None))
        self.assertReports("MASS: its handler writes the record at", problems)
        self.assertIn("BRAKE_SPEED (0x1a) reaches the body loader's default branch, not a handler",
                      body_dispatch_problems(self.lines, self.tags,
                                             {**BODY_FIELD_STORES, "BRAKE_SPEED": BODY_FIELD_STORES["OPEN_TOP"]}))

    def test_planted_writes_are_reported(self):
        # A write in the default branch, and a handler storing through a register that no longer holds the record.
        lines = [(va, "mov dword ptr [eax + 0x38], ecx" if va == 0x0051f9c7 else line) for va, line in self.lines]
        self.assertIn("the body loader writes 0x0051f9c7 (mov dword ptr [eax + 0x38], ecx), which is in no mapped tag "
                      "or dispatch-only handler", body_dispatch_problems(lines, self.tags))
        lines = [(va, "mov eax, dword ptr [ebp - 0x18]" if va == 0x0051fa3b else line) for va, line in self.lines]
        self.assertIn("MODEL_CD_FACTOR: its write at 0x0051fa3e (fstp dword ptr [eax + 0x3c]) is not through the "
                      "record loaded from [ebp - 0x1c]", body_dispatch_problems(lines, self.tags))
        lines = [(va, "mov dword ptr [ebx + 0x38], eax" if va == 0x005207fc else line)
                 for va, line in load_body_helper_lines()]
        self.assertIn("the DIMENSIONS helper writes 0x005207fc (mov dword ptr [ebx + 0x38], eax), which is not one of "
                      "its mapped stores", body_dispatch_problems(self.lines, self.tags, helper_lines=lines))

    def test_map_covers_exactly_the_dispatched_body_tags(self):
        self.assertEqual(set(BODY_FIELD_STORES) | set(text_database.body_dispatched()) | {"INHERIT_TYPE"},
                         BODY_DEMO_TAGS)
        records = parse_bodies(BODIES, TAGS)
        self.assertEqual(unmapped_body_tags(records), {})
        self.assertEqual(unmapped_body_tags(records, drifted(BODY_FIELD_STORES, ("OPEN_TOP",), None)),
                         {"OPEN_TOP": ("FORD_GT", 13)})


class BodyEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()
        self.tags = load_tag_ids()

    def problems(self, evidence=None, **maps):
        return body_evidence_problems(self.evidence if evidence is None else evidence, self.tags, **maps)

    def without(self, *vas):
        return [site for site in self.evidence if site["va"] not in vas]

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_evidence_agrees_with_the_maps(self):
        self.assertEqual(self.problems(), [])

    def test_missing_or_mismatched_sites_are_reported(self):
        self.assertReports("BUMPER_HEIGHT + 0x34: no byte-checked body loader site at 0x0051fe4c",
                           self.problems(self.without(0x0051fe4c)))
        self.assertReports("OBJECT_3D_SHAPE + 0x5c string copy: no byte-checked body loader site at 0x0051fa91",
                           self.problems(self.without(0x0051fa91)))
        self.assertReports("Body copy + 0x50 store: no byte-checked body copy site at 0x0052026c",
                           self.problems(self.without(0x0052026c)))
        self.assertReports("MODEL_CD_FACTOR inheritance warning message: no byte-checked data 'Possibly overwriting",
                           self.problems(self.without(0x00581718)))
        self.assertReports("integer reader restores EDX: no byte-checked integer reader site at 0x0042e65e",
                           self.problems(self.without(0x0042e65e)))
        self.assertReports("string copy + 0x09: no byte-checked string copy site at 0x00401b29",
                           self.problems(self.without(0x00401b29)))

    def test_drifted_maps_are_reported(self):
        self.assertReports("OPEN_TOP: compare site 0x0051fa9b (3dcf000000) is not cmp eax, 0xce",
                           self.problems(stores=drifted(BODY_FIELD_STORES, ("OPEN_TOP", "id"), 0xce)))
        stores = drifted(BODY_FIELD_STORES, ("BUMPER_HEIGHT", "offsets", "0x34", "sites"), ["0x0051fe3e"])
        self.assertReports("BUMPER_HEIGHT + 0x34: site 0x0051fe3e (d95830) is not a kind store",
                           self.problems(stores=stores))
        # A record loaded into EAX before the reader call would not survive it.
        stores = drifted(BODY_FIELD_STORES, ("MODEL_CD_FACTOR", "offsets", "0x3c", "record"), "0x0051fa1e")
        self.assertReports("MODEL_CD_FACTOR + 0x3c: the record is loaded into eax at 0x0051fa1e, before the float read",
                           self.problems(stores=stores))
        lists = drifted(BODY_LIST_ELEMENTS, ("MASS", "record_writes", "0x20", "site"), "0x0051fb59")
        self.assertReports("MASS + 0x20: site 0x0051fb59 (d95844) is not a kind store", self.problems(lists=lists))
        copy_map = drifted(BODY_COPY, ("moves", "0x50", "store"), "0x00520272")
        problems = self.problems(copy=copy_map)
        self.assertReports("Body copy + 0x50 store: site 0x00520272 (894a54) is not", problems)
        self.assertIn("byte-checked body copy store at 0x0052026c (894a50) is in no mapped move", problems)
        copy_map = drifted(BODY_COPY, ("factors", "MODEL_CD_FACTOR", "check", "skip"), "0x0052021a")
        self.assertReports("MODEL_CD_FACTOR inheritance skip: site 0x0052021a (7327) is not a jae to 0x00520204",
                           self.problems(copy=copy_map))
        copy_map = drifted(BODY_COPY, ("block", "size"), 0x10)
        self.assertReports("Body copy block + 0x2c size: site 0x005201b3 (b90c000000) is not b910000000",
                           self.problems(copy=copy_map))
        record = drifted(BODY_RECORD, ("initial", "0x48", "sites"), ["0x0051ff99"])
        self.assertReports("Body initial + 0x48: site 0x0051ff99 does not store into record + 0x48",
                           self.problems(record=record))

    def test_the_copy_covers_exactly_the_copied_tags(self):
        self.assertEqual(body_copy_kinds(), {"GENERIC_BODY_FLAG": "not copied", "OPEN_TOP": "copied",
                                             "BUMPER_HEIGHT": "copied", "MODEL_CD_FACTOR": "copied",
                                             "MODEL_DOWNFORCE_FACTOR": "copied", "DIMENSIONS": "copied",
                                             "OBJECT_3D_SHAPE": "copied when empty"})
        with mock.patch.dict(text_database.BODY_COPIED_ONLY, {}, clear=True):
            self.assertReports("the copy writes +0x2c..+0x2f, +0x70..+0x73 that no mapped tag stores", self.problems())
        copy_map = drifted(BODY_COPY, ("moves", "0x58"), None)
        with self.assertRaisesRegex(ValueError, "DIMENSIONS: the copy writes \\+0x4c..\\+0x57 of what it stores"):
            body_copy_kinds(copy=copy_map)

    @unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
    def test_decoder_agrees_with_capstone_on_every_body_site(self):
        decoded = dict(decoded_evidence())
        body = [(va, raw) for va, raw, _ in EVIDENCE if BODY_LOADER_SPAN[0] <= va < BODY_COPY["span"][1]]
        self.assertEqual(len(body), 571)
        for va, raw in body:
            mine = body_operand(raw)
            if mine is None:
                continue
            with self.subTest(va=f"0x{va:08x}"):
                sign, disp = "-" if mine["disp"] < 0 else "+", abs(mine["disp"])
                shown = f"[{mine['base']}]" if not disp else f"[{mine['base']} {sign} {disp if disp < 10 else hex(disp)}]"
                self.assertIn(shown, decoded[va])
                if mine["width"]:
                    self.assertIn(f"{mine['width']} ptr", decoded[va])
        for tag, entry in [*BODY_FIELD_STORES.items(), *text_database.body_dispatched().items(),
                           ("INHERIT_TYPE", BODY_COPY)]:
            with self.subTest(tag=tag):
                self.assertEqual(decoded[int(entry["compare"], 16)],
                                 f"cmp eax, {entry['id'] if entry['id'] < 10 else hex(entry['id'])}")
        data = {va: raw for va, raw, _ in DATA_EVIDENCE}
        self.assertEqual(bytes.fromhex(data[0x005816bc]), b"cars\\bodydata\0")
        self.assertEqual(bytes.fromhex(data[0x005816f0]), b"DB_BODY: unknown data file tag %d\0")
        self.assertEqual(bytes.fromhex(data[0x00581718]),
                         b"Possibly overwriting %s Cd factor when inheriting. Current value %f, new %f\0")
        self.assertEqual(decoded[0x0051f9e4], "mov byte ptr [edx], al")
        self.assertEqual(body_operand("8802"), {"kind": "store", "width": "byte", "base": "edx", "disp": 0,
                                                "register": "al"})
        self.assertEqual(body_operand("66c741720000"), {"kind": "store", "width": "word", "base": "ecx", "disp": 0x72,
                                                        "register": 0})


class BodyLayoutTests(unittest.TestCase):
    def test_committed_header_agrees_with_the_map(self):
        self.assertEqual(body_layout_problems(ENGINE_HEADER), [])

    def test_offsets_sizes_and_assertions_are_checked(self):
        swapped = ENGINE_HEADER.replace("    float bumper_height_first;\n    float bumper_height_second;\n",
                                        "    float bumper_height_second;\n    float bumper_height_first;\n")
        self.assertNotEqual(swapped, ENGINE_HEADER)
        self.assertIn("BUMPER_HEIGHT + 0x30: Fr3BodyRecord.bumper_height_first is at +0x34", body_layout_problems(swapped))
        line = '_Static_assert(offsetof(Fr3BodyRecord, object_3d_shape) == 0x5c, "OBJECT_3D_SHAPE name");\n'
        self.assertIn(line, ENGINE_HEADER)
        self.assertEqual(body_layout_problems(ENGINE_HEADER.replace(line, "")),
                         ["OBJECT_3D_SHAPE + 0x5c: the header does not _Static_assert offsetof(Fr3BodyRecord, "
                          "object_3d_shape) == 0x5c"])
        grown = ENGINE_HEADER.replace("    uint32_t unmapped_74;\n} Fr3BodyRecord;",
                                      "    uint32_t unmapped_74;\n    float extra;\n} Fr3BodyRecord;")
        self.assertIn("Fr3BodyRecord is 0x7c bytes, not 0x78", body_layout_problems(grown))
        short = ENGINE_HEADER.replace("    char object_3d_shape[20];\n", "    char object_3d_shape[16];\n"
                                                                         "    uint32_t pad;\n")
        self.assertIn("OBJECT_3D_SHAPE + 0x5c: Fr3BodyRecord.object_3d_shape is 16 bytes, the map stores 20",
                      body_layout_problems(short))
        self.assertIn("MASS record write + 0x20: Fr3BodyRecord has no field mass_list",
                      body_layout_problems(ENGINE_HEADER.replace("mass_list;", "mass_head;")))

    def test_header_provenance_names_the_body_maps(self):
        self.assertIn("Fr3BodyRecord's named fields are byte-checked", ENGINE_HEADER)


def planted(lines, va, text):
    return [(line_va, text if line_va == va else line) for line_va, line in lines]


class BodyAerofoilDispatchTests(unittest.TestCase):
    """Walk the AEROFOIL handler and the body copy's + 0x24 list branch in the committed disassembly."""

    def setUp(self):
        self.lines = load_body_loader_lines()
        self.exports = load_body_list_exports()

    def problems(self, lines=None, copy_lines=None, **kwargs):
        return body_aerofoil_dispatch_problems(self.lines if lines is None else lines,
                                               copy_lines=self.exports["copy"] if copy_lines is None else copy_lines,
                                               exports=self.exports["aerofoil"], **kwargs)

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_disassembly_agrees_with_the_maps(self):
        self.assertEqual(self.problems(), [])
        self.assertEqual(body_aerofoil_helper_problems(self.exports["aerofoil"]), [])

    def test_the_handler_is_reached_and_reads_five_tags_one_word_and_twelve_numbers(self):
        compares, reached = body_dispatch(self.lines, BODY_AEROFOIL_ELEMENT["id"])
        self.assertEqual(compares[-1], (int(BODY_AEROFOIL_ELEMENT["compare"], 16), 3))
        text = dict(self.lines)
        calls = Counter(text[va] for va in reached if text[va].startswith("call "))
        self.assertEqual((calls["call 0x42e530"], calls["call 0x42e820"], calls["call 0x42e680"]), (5, 1, 12))
        self.assertEqual(body_aerofoil_handler_problems(self.lines, BODY_AEROFOIL_ELEMENT, reached), [])

    def test_a_planted_write_or_a_drifted_offset_in_the_handler_is_reported(self):
        self.assertReports("AEROFOIL: its handler writes 0x0051fbc6 [esi + 0x10] the map does not",
                           self.problems(planted(self.lines, 0x0051fbc6, "fstp dword ptr [esi + 0x10]")))
        self.assertReports("AEROFOIL + 0x00: 0x0051fbb1 (mov dword ptr [esi + 4], eax) is not mov dword ptr [esi], eax",
                           self.problems(planted(self.lines, 0x0051fbb1, "mov dword ptr [esi + 4], eax")))
        self.assertReports("does not store the old head in the element's next field",
                           self.problems(planted(self.lines, 0x0051fe17, "mov dword ptr [ecx + 0x74], eax")))
        self.assertReports("AEROFOIL: 0x0051fb86 does not keep the allocator's result in ECX",
                           self.problems(planted(self.lines, 0x0051fb86, "mov ecx, edx")))

    def test_a_drifted_map_is_reported(self):
        self.assertReports("AEROFOIL: its handler starts at 0x0051fb67",
                           body_dispatch_problems(self.lines, load_tag_ids(),
                                                  aerofoil=drifted(BODY_AEROFOIL_ELEMENT, ("handler",), "0x0051fb61")))
        aerofoil = drifted(BODY_AEROFOIL_ELEMENT, ("type_store", "site"), "0x0051fbb3")
        self.assertReports("AEROFOIL: its handler writes 0x0051fbb1 [esi + 0x0] the map does not",
                           self.problems(aerofoil=aerofoil))

    def test_a_planted_write_or_a_drifted_move_in_the_copy_branch_is_reported(self):
        copy_lines = planted(self.exports["copy"], 0x0052014e, "mov dword ptr [ecx + 0x10], edx")
        self.assertReports("the body copy's + 0x24 list branch writes 0x0052014e [ecx + 0x10] the map does not",
                           self.problems(copy_lines=copy_lines))
        self.assertReports("does not copy + 0x6c of the parent element", self.problems(copy_lines=copy_lines))
        copy_lines = planted(self.exports["copy"], 0x005200e5, "mov dword ptr [ecx + 0x7c], edx")
        self.assertReports("the body copy's + 0x24 list branch writes 0x005200e5 [ecx + 0x7c] the map does not",
                           self.problems(copy_lines=copy_lines))
        self.assertReports("does not link each new element at the record's head", self.problems(copy_lines=copy_lines))

    def test_the_copy_branch_copies_every_dword_but_the_next_field(self):
        written = {int(offset, 16) for offset in BODY_AEROFOIL_COPY["moves"]}
        self.assertEqual(written, set(range(0, 0x78, 4)))
        self.assertEqual(int(BODY_AEROFOIL_COPY["moves"]["0x18"]["source"], 16), 0x38)
        self.assertEqual(int(BODY_AEROFOIL_COPY["moves"]["0x28"]["source"], 16), 0x48)


class BodyAerofoilEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()

    def test_committed_evidence_covers_the_maps(self):
        self.assertEqual(body_aerofoil_evidence_problems(self.evidence), [])

    def test_a_missing_or_drifted_site_is_reported(self):
        without = [site for site in self.evidence if site["va"] != 0x0051fbb1]
        self.assertIn("AEROFOIL + 0x00: no byte-checked body loader site at 0x0051fbb1",
                      body_aerofoil_evidence_problems(without))
        without = [site for site in self.evidence if site["va"] != 0x005200e0]
        self.assertIn("AEROFOIL copy + 0x00 store: no byte-checked body copy site at 0x005200e0",
                      body_aerofoil_evidence_problems(without))
        without = [site for site in self.evidence if site["va"] != 0x00593158]
        self.assertIn("AEROFOIL word table: no byte-checked data at 0x00593158 holding the entries' addresses",
                      body_aerofoil_evidence_problems(without))
        renamed = [dict(site, claim="Something else") if site["va"] == 0x0051fbb1 else site for site in self.evidence]
        self.assertIn("AEROFOIL + 0x00: the claim at 0x0051fbb1 is not about AEROFOIL",
                      body_aerofoil_evidence_problems(renamed))
        kinds = copy.deepcopy(BODY_AEROFOIL_KINDS)
        kinds["words"][3] = ("BONNETX", kinds["words"][3][1])
        self.assertIn("AEROFOIL word table entry 3: no byte-checked data 'BONNETX' at 0x00551a30",
                      body_aerofoil_evidence_problems(self.evidence, kinds=kinds))
        constant = drifted(BODY_AEROFOIL_FLOAT_CONSTANT, ("value",), 0.25)
        self.assertIn("AEROFOIL float constant: 0000003f is not 0.25",
                      body_aerofoil_evidence_problems(self.evidence, constant=constant))

    @unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
    def test_the_word_table_is_fourteen_addresses_of_the_listed_strings(self):
        data = {va: bytes.fromhex(raw) for va, raw, _ in DATA_EVIDENCE}
        table = data[int(BODY_AEROFOIL_KINDS["table"], 16)]
        self.assertEqual(len(table), 4 * 14)
        self.assertEqual(BODY_AEROFOIL_KINDS["count"], 14)
        addresses = [int.from_bytes(table[i:i + 4], "little") for i in range(0, len(table), 4)]
        self.assertEqual(addresses, [int(address, 16) for _, address in BODY_AEROFOIL_KINDS["words"]])
        for word, address in BODY_AEROFOIL_KINDS["words"]:
            self.assertEqual(data[int(address, 16)], word.encode() + b"\0")
        self.assertEqual([word for word, _ in BODY_AEROFOIL_KINDS["words"]],
                         ["INVALID", "FRONT_SPOILER", "FRONT_GRILL", "BONNET", "FRONT_SCREEN", "ROOF", "REAR_SCREEN",
                          "BOOT_SPOILER", "REAR_SPOILER", "BACK", "FLOOR_PAN", "GROUND_EFFECT_SPOILER", "LEFT_SIDE",
                          "RIGHT_SIDE"])


class BodyAerofoilLayoutTests(unittest.TestCase):
    def test_committed_header_agrees_with_the_map(self):
        self.assertEqual(body_aerofoil_layout_problems(ENGINE_HEADER), [])
        self.assertEqual(body_layout_problems(ENGINE_HEADER), [])

    def test_disagreements_are_reported(self):
        header = ENGINE_HEADER.replace("_Static_assert(offsetof(Fr3BodyAerofoil, position3_second) == 0x5c",
                                       "_Static_assert(1")
        self.assertEqual(body_aerofoil_layout_problems(header),
                         ["AEROFOIL + 0x5c: the header does not _Static_assert offsetof(Fr3BodyAerofoil, "
                          "position3_second) == 0x5c"])
        self.assertIn("Fr3BodyAerofoil.next_address is not typed Fr3BodyAerofoilAddress",
                      body_aerofoil_layout_problems(ENGINE_HEADER.replace("Fr3BodyAerofoilAddress next_address;",
                                                                          "uint32_t next_address;")))
        self.assertIn("Fr3BodyRecord.aerofoil_list is not typed Fr3BodyAerofoilAddress",
                      body_aerofoil_layout_problems(ENGINE_HEADER.replace("Fr3BodyAerofoilAddress aerofoil_list;",
                                                                          "uint32_t aerofoil_list;")))


def aerofoil_block(word, *ys):
    return ":AEROFOIL\n:TYPE " + word + "\n" + "".join(f":POSITION 0.5 {y} 1.0\n" for y in ys or (0.1, 0.2, 0.3, 0.4))


class ResolveBodyAerofoilTests(unittest.TestCase):
    def records(self, text):
        return parse_bodies(text, TAGS)

    def resolve(self, text):
        records = self.records(text)
        resolved = resolve_body_aerofoils(records)
        check_body_aerofoils(records, resolved)
        return resolved

    def test_each_block_is_stored_as_the_handler_writes_it(self):
        resolved = self.resolve(BODIES)
        gt = resolved["FORD_GT"]
        self.assertEqual((gt["file_order"], gt["provenance"]), ([18], "own"))
        stores = {store["offset"]: store for store in gt["elements"][0]["stores"]}
        self.assertEqual(list(stores), [f"0x{offset:02x}" for offset in range(0, 0x78, 4)])
        self.assertEqual(stores["0x00"], {"offset": "0x00", "field": "kind_index", "site": "0x0051fbb1", "line": 19,
                                          "word": "FRONT_SPOILER", "stored": 1, "listed": True})
        self.assertEqual(stores["0x6c"], {"offset": "0x6c", "field": "position4_second", "site": "0x0051fcd8",
                                          "line": 23, "position": 4, "value_index": 1, "written": "0.30",
                                          "value": 0.3})
        self.assertEqual(stores["0x74"]["stored"], 0)
        self.assertEqual((stores["0x1c"]["copy_of"], stores["0x1c"]["written"]), ("0x3c", "0.06"))
        self.assertEqual((stores["0x28"]["copy_of"], stores["0x28"]["line"]), ("0x48", 21))
        # The derived offsets: the sites that write them and the values the arithmetic leaves (the demo DEFAULT's
        # first block, so the same bits as docs/analysis.md gives for it).
        self.assertEqual(stores["0x04"], {"offset": "0x04", "field": "derived_04", "sites": ["0x0051fe08", "0x0051fe11"],
                                          "routine": "0x0051f8d0", "value": 2.005113363265991, "bits": "0x400053c7",
                                          "same_at_precisions": [24, 53, 64]})
        self.assertEqual((stores["0x08"]["routine"], stores["0x08"]["bits"]), ("0x0042b950", "0x80000000"))
        self.assertEqual(stores["0x0c"]["by_precision"], {"24": {"value": 0.9814906716346741, "bits": "0x3f7b42f9"},
                                                          "53": {"value": 0.9814906120300293, "bits": "0x3f7b42f8"},
                                                          "64": {"value": 0.9814906120300293, "bits": "0x3f7b42f8"}})
        self.assertEqual(stores["0x14"]["stored"], 0)
        derived = resolved["FORD_GT_DERIVED"]
        own = [{key: value for key, value in store.items() if key not in ("field", "sites", "routine")}
               for store in gt["elements"][0]["stores"][1:6]]
        self.assertEqual(gt["loader_order"][0]["derived"], own)
        self.assertEqual(derived["loader_order"], [{"record": "FORD_GT", "line": 18,
                                                    "path": ["FORD_GT_DERIVED", "FORD_GT"], "derived": own}])
        self.assertEqual((derived["provenance"], derived["inherit_type"]),
                         ("copied", {"line": 28, "parent": "FORD_GT", "before": [], "after": [], "copied": 1}))
        self.assertEqual(resolved["CONE"]["provenance"], "none")
        self.assertNotIn("inherit_type", resolved["CONE"])

    def test_a_type_word_outside_the_table(self):
        text = BODIES.replace("        :TYPE FRONT_SPOILER", "        :TYPE side_skirt")
        self.assertEqual(body_aerofoil_kind("side_skirt"), (14, False))
        self.assertEqual(body_aerofoil_kind("rear_spoiler"), (8, True))
        records = self.records(text)
        self.assertEqual(unlisted_aerofoil_words(records), [("FORD_GT", 19, "side_skirt")])
        store = resolve_body_aerofoils(records)["FORD_GT"]["elements"][0]["stores"][0]
        self.assertEqual(store, {"offset": "0x00", "field": "kind_index", "site": "0x0051fbb1", "line": 19,
                                 "word": "side_skirt", "returned": 14, "listed": False})

    def test_a_short_position_line_is_refused(self):
        with self.assertRaisesRegex(TextDatabaseError, "line 22: :POSITION in an :AEROFOIL block needs exactly 3 numbers"):
            parse_bodies(BODIES.replace(":POSITION 0.8   0.30    1.02", ":POSITION 0.8   0.30"), TAGS)

    def test_blocks_before_and_after_inherit_type(self):
        root = ":TYPE ROOT\n" + aerofoil_block("ROOF")
        after = ":TYPE AFTER\n:INHERIT_TYPE ROOT\n" + aerofoil_block("BACK")
        before = ":TYPE BEFORE\n" + aerofoil_block("BONNET") + ":INHERIT_TYPE ROOT\n"
        both = ":TYPE BOTH\n" + aerofoil_block("BONNET") + ":INHERIT_TYPE ROOT\n" + aerofoil_block("BACK")
        resolved = self.resolve(root + after + before + both + ":END\n")
        # After INHERIT_TYPE: the parent's element is copied first, the own block is linked ahead of it.
        self.assertEqual(resolved["AFTER"]["provenance"], "both")
        self.assertEqual([(e["record"], e["line"]) for e in resolved["AFTER"]["loader_order"]],
                         [("AFTER", 10), ("ROOT", 2)])
        self.assertEqual(resolved["AFTER"]["inherit_type"],
                         {"line": 9, "parent": "ROOT", "before": [], "after": [10], "copied": 1})
        # Before INHERIT_TYPE: the list is not empty, so the copy is skipped.
        self.assertEqual(resolved["BEFORE"]["provenance"], "own")
        self.assertEqual(resolved["BEFORE"]["inherit_type"],
                         {"line": 23, "parent": "ROOT", "before": [17], "after": [], "copied": 0,
                          "skipped": "the record's list is not empty"})
        self.assertEqual([e["record"] for e in resolved["BOTH"]["loader_order"]], ["BOTH", "BOTH"])
        self.assertEqual([e["line"] for e in resolved["BOTH"]["loader_order"]], [32, 25])
        self.assertEqual(resolved["BOTH"]["file_order"], [25, 32])
        self.assertEqual(resolved["BOTH"]["inherit_type"],
                         {"line": 31, "parent": "ROOT", "before": [25], "after": [32], "copied": 0,
                          "skipped": "the record's list is not empty"})
        empty = self.resolve(":TYPE BARE\n:TYPE KID\n:INHERIT_TYPE BARE\n:END\n")
        self.assertEqual((empty["KID"]["provenance"], empty["KID"]["inherit_type"]["skipped"]),
                         ("none", "the parent's list is empty"))

    def test_a_parent_with_two_aerofoils_is_copied_in_reverse(self):
        text = (":TYPE ROOT\n" + aerofoil_block("FRONT_SPOILER") + aerofoil_block("REAR_SPOILER")
                + ":TYPE CHILD\n:INHERIT_TYPE ROOT\n:TYPE GRANDCHILD\n:INHERIT_TYPE CHILD\n:END\n")
        resolved = self.resolve(text)
        # The handler links each block at the head, so ROOT's list runs from its last block.
        self.assertEqual([e["line"] for e in resolved["ROOT"]["loader_order"]], [8, 2])
        # The copy walks the parent's list from the head and links each copy at the head: the order reverses...
        self.assertEqual([e["line"] for e in resolved["CHILD"]["loader_order"]], [2, 8])
        self.assertEqual(resolved["CHILD"]["loader_order"][0]["path"], ["CHILD", "ROOT"])
        # ...and reverses again a generation later.
        self.assertEqual([e["line"] for e in resolved["GRANDCHILD"]["loader_order"]], [8, 2])
        self.assertEqual(resolved["GRANDCHILD"]["loader_order"][0]["path"], ["GRANDCHILD", "CHILD", "ROOT"])
        self.assertEqual(resolved["GRANDCHILD"]["inherit_type"]["copied"], 2)
        self.assertEqual(body_aerofoils_by_recursion(self.records(text))["GRANDCHILD"], [("ROOT", 8), ("ROOT", 2)])

    def test_the_check_refuses_a_tampered_entry(self):
        text = (":TYPE ROOT\n" + aerofoil_block("FRONT_SPOILER") + aerofoil_block("REAR_SPOILER")
                + ":TYPE CHILD\n:INHERIT_TYPE ROOT\n:END\n")
        records = self.records(text)
        resolved = copy.deepcopy(resolve_body_aerofoils(records))
        resolved["CHILD"]["loader_order"].reverse()
        with self.assertRaisesRegex(ValueError, "Body AEROFOIL list disagrees with the parent-first derivation: CHILD"):
            check_body_aerofoils(records, resolved)

    def test_the_demo_shaped_file_resolves(self):
        records = parse_bodies(body_file(), TAGS)
        resolved = resolve_body_aerofoils(records)
        check_body_aerofoils(records, resolved)
        self.assertEqual(Counter(entry["provenance"] for entry in resolved.values()),
                         text_database.BODY_DEMO_AEROFOIL_PROVENANCE)
        self.assertEqual(resolve_body_lists(records)["BODY22"]["AEROFOIL"], resolved["BODY22"])


def body_entry(status, path, source, line, values, offsets):
    return {"status": status, "values": values, "source": source, "source_line": line, "path": path,
            "offsets": list(offsets)}


class EffectiveBodyFieldsTests(unittest.TestCase):
    TEXT = """:TYPE ROOT
:GENERIC_BODY_FLAG 1
:OBJECT_3D_SHAPE ROOTSHAPE
:OPEN_TOP 1
:MODEL_CD_FACTOR 3.0
:DIMENSIONS 0.0 0.0 0.0
:COLLISION_SPHERE 0.0 0.0 0.0 0.5
:TYPE MID
:MODEL_CD_FACTOR 2.0
:MODEL_DOWNFORCE_FACTOR 0.0
:BUMPER_HEIGHT 0.4, 0.4
:INHERIT_TYPE ROOT
:TYPE LEAF
:OBJECT_3D_SHAPE LEAFSHAPE
:INHERIT_TYPE MID
:DIMENSIONS 1.0 2.0 3.0
:END
"""

    def test_inheriting_bodies_get_effective_fields_with_provenance(self):
        records = parse_bodies(self.TEXT, TAGS)
        fields = effective_body_fields(records)
        self.assertEqual(list(fields), ["MID", "LEAF"])
        mid, leaf = fields["MID"], fields["LEAF"]
        self.assertEqual(mid["inherit_type"], {"line": 12, "parent": "ROOT"})
        # GENERIC_BODY_FLAG is never copied: zero-filled unless the record declares it.
        self.assertEqual(mid["fields"]["GENERIC_BODY_FLAG"],
                         {"status": ZERO_FILLED, "path": ["MID", "ROOT"], "offsets": ["0x00"]})
        # MID declares all three before INHERIT_TYPE: the copy overwrites them with ROOT's (BUMPER_HEIGHT and
        # MODEL_DOWNFORCE_FACTOR with ROOT's zero fill).
        self.assertEqual(mid["overwritten"], [{"tag": "MODEL_CD_FACTOR", "line": 9, "values": [2.0]},
                                              {"tag": "MODEL_DOWNFORCE_FACTOR", "line": 10, "values": [0.0]},
                                              {"tag": "BUMPER_HEIGHT", "line": 11, "values": [0.4, 0.4]}])
        self.assertEqual(mid["fields"]["MODEL_CD_FACTOR"],
                         body_entry("inherited", ["MID", "ROOT"], "ROOT", 5, [3.0], ["0x3c"]))
        self.assertEqual(mid["fields"]["BUMPER_HEIGHT"],
                         {"status": ZERO_FILLED, "path": ["MID", "ROOT"], "offsets": ["0x30", "0x34"]})
        # MID's CD (2.0 > 0) makes the copy warn; its DF 0.0 does not.
        self.assertEqual(mid["warnings"], [{"tag": "MODEL_CD_FACTOR", "line": 12, "current": 2.0, "current_line": 9,
                                            "new": 3.0}])
        self.assertEqual(text_database.body_inherit_warnings(fields), [("MID", "MODEL_CD_FACTOR", 12)])
        # ROOT's all-zero DIMENSIONS is rewritten by the helper; MID inherits that.
        self.assertEqual(mid["fields"]["DIMENSIONS"]["recomputed_by"], "0x005206f0")
        self.assertEqual(mid["fields"]["OBJECT_3D_SHAPE"],
                         body_entry("inherited", ["MID", "ROOT"], "ROOT", 3, ["ROOTSHAPE"], ["0x5c"]))
        # LEAF declared its shape before INHERIT_TYPE: the copy keeps a non-empty name.
        self.assertEqual(leaf["kept"], [{"tag": "OBJECT_3D_SHAPE", "line": 14, "values": ["LEAFSHAPE"]}])
        self.assertEqual(leaf["overwritten"], [])
        self.assertEqual(leaf["fields"]["OBJECT_3D_SHAPE"],
                         body_entry("declared", ["LEAF"], "LEAF", 14, ["LEAFSHAPE"], ["0x5c"]))
        self.assertEqual(leaf["fields"]["MODEL_DOWNFORCE_FACTOR"],
                         {"status": ZERO_FILLED, "path": ["LEAF", "MID", "ROOT"], "offsets": ["0x40"]})
        self.assertEqual(leaf["fields"]["OPEN_TOP"],
                         body_entry("inherited", ["LEAF", "MID", "ROOT"], "ROOT", 4, [1], ["0x1c"]))
        self.assertNotIn("recomputed_by", leaf["fields"]["DIMENSIONS"])
        self.assertEqual(leaf["unresolved"], [])
        check_effective_body_fields(records, fields)

    def test_the_check_refuses_a_tampered_entry(self):
        records = parse_bodies(self.TEXT, TAGS)
        fields = copy.deepcopy(effective_body_fields(records))
        fields["LEAF"]["fields"]["OBJECT_3D_SHAPE"]["source"] = "MID"
        with self.assertRaisesRegex(ValueError, "Body effective fields disagree with the parent-first derivation: LEAF"):
            check_effective_body_fields(records, fields)

    def test_records_without_inherit_type_have_no_entry(self):
        self.assertEqual(effective_body_fields(parse_bodies(self.TEXT.split(":TYPE MID")[0] + ":END\n", TAGS)), {})


class VerifyBodyTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.game = Path(directory.name)
        (self.game / "DATA/ASCII/CARS").mkdir(parents=True)
        for stem, text in (("engines", engine_file()), ("gearboxes", gearbox_file()), ("tyres", tyre_file()),
                           ("cars", car_file()), ("brakes", brake_file()), ("bodies", body_file()),
                           ("setups", setup_file())):
            self.write(stem, text)

    def write(self, stem, text):
        (self.game / text_database.DATABASES[stem]).write_text(text, newline="")

    def verify(self, **kwargs):
        return verify_text_databases(self.game, TAGS, **kwargs)

    def test_synthetic_demo_passes(self):
        summary = self.verify()
        self.assertEqual((summary["body_records"], summary["body_inheritances"], summary["body_aerofoils"],
                          summary["body_mapped_tags"]), (72, 50, 12, 7))
        self.assertEqual(summary["body_dispatch_only_tags"], [])
        self.assertEqual(summary["body_aerofoil_words"], {"FRONT_SPOILER": 6, "REAR_SPOILER": 6})
        self.assertEqual(summary["body_aerofoil_provenance"], {"copied": 50, "none": 16, "own": 6})
        self.assertEqual(summary["body_aerofoil_derived"], {"own": 12, "copied": 100})
        self.assertEqual(summary["body_list_tags"], ["COLLISION_SPHERE", "MASS"])
        self.assertEqual(summary["body_list_lines"], {"MASS": 1330, "COLLISION_SPHERE": 336})
        self.assertEqual(sum(summary["body_mass_words"].values()), 1330)
        self.assertEqual(set(summary["body_mass_words"]),
                         {"ballast", "BODYWORK", "DRIVER", "ENGINE", "FUEL", "TRANSMISSION", "WHEEL"})
        self.assertEqual((summary["body_inherit_warnings"], summary["body_overwritten"]),
                         ([], [("POWERSTROKE", "DIMENSIONS")]))

    def test_reject_wrong_counts(self):
        self.write("bodies", body_file(count=71))
        with self.assertRaisesRegex(ValueError, "Body record count mismatch: 71"):
            self.verify()
        self.write("bodies", body_file(roots=23))
        with self.assertRaisesRegex(ValueError, "Body inheritance count mismatch: 49"):
            self.verify()
        self.write("bodies", body_file(aerofoils=11))
        with self.assertRaisesRegex(ValueError, "Body AEROFOIL block count mismatch: 11"):
            self.verify()

    def test_reject_list_counts_an_unlisted_word_or_list_disagreement(self):
        self.write("bodies", body_file(masses=1329))
        with self.assertRaisesRegex(ValueError, "Body list line counts mismatch: \\{'MASS': 1329, 'COLLISION_SPHERE': 336\\}"):
            self.verify()
        self.write("bodies", body_file(spheres=337))
        with self.assertRaisesRegex(ValueError, "Body list line counts mismatch: \\{'MASS': 1330, 'COLLISION_SPHERE': 337\\}"):
            self.verify()
        self.write("bodies", body_file().replace(":MASS FUEL 0.3", ":MASS NOSE 0.3", 1))
        with self.assertRaisesRegex(ValueError, "MASS words no BODY_MASS_KINDS entry matches: NOSE \\(BODY22, line "):
            self.verify()
        self.write("bodies", body_file())
        evidence = [site for site in load_field_evidence() if site["va"] != 0x0051fb0a]
        with self.assertRaisesRegex(ValueError, "Body list elements lack byte-checked evidence: .*MASS \\+ 0x14"):
            self.verify(evidence=evidence)
        lines = [(va, "mov dword ptr [ecx + 0x24], 0" if va == 0x0051fb40 else line)
                 for va, line in load_body_loader_lines()]
        with self.assertRaisesRegex(ValueError, "Body loader disagrees with the list element maps: MASS: its handler "
                                                "writes 0x0051fb40"):
            self.verify(body_loader=lines)
        header = ENGINE_HEADER.replace('_Static_assert(offsetof(Fr3BodyMassElement, first) == 0x14', "_Static_assert(1")
        with self.assertRaisesRegex(ValueError, "Body list elements disagree with recovered/fr3_database_layouts.h"):
            self.verify(header=header)
        with mock.patch.object(text_database, "body_mass_sum", return_value=0x41a00000):
            with self.assertRaisesRegex(ValueError, "Body mass_sum disagrees with the exact derivation: BODY0 "):
                self.verify()

    def test_reject_a_tag_set_change_a_warning_or_a_new_overwrite(self):
        self.write("bodies", body_file().replace(":GENERIC_BODY_FLAG 1", ""))
        with self.assertRaisesRegex(ValueError, "Body tag set mismatch: \\['GENERIC_BODY_FLAG'\\]"):
            self.verify()
        self.write("bodies", body_file(warn=30))
        with self.assertRaisesRegex(ValueError, "Body inheritance warnings mismatch: \\[\\('BODY30', 'MODEL_CD_FACTOR'"):
            self.verify()
        self.write("bodies", body_file(early="BODY71"))
        with self.assertRaisesRegex(ValueError, "Body fields declared before INHERIT_TYPE and overwritten: "
                                                "\\[\\('BODY71', 'DIMENSIONS'\\)\\]"):
            self.verify()

    def test_derived_dimensions_are_checked_against_the_routine(self):
        self.assertEqual(self.verify()["body_derived_dimensions"], 15)
        lines = mutated_helper("0052073f 7306                     jae 0x520747",
                               "0052073f 7606                     jbe 0x520747")
        with self.assertRaisesRegex(ValueError, "The DIMENSIONS helper disagrees with BODY_DIMENSIONS_HELPER: the "
                                                "DIMENSIONS helper has 'jbe 0x520747' at 0x0052073f"):
            self.verify(body_helper=lines)
        with mock.patch.object(text_database, "derive_body_dimensions", return_value=([0, 0, 0], 1)):
            with self.assertRaisesRegex(ValueError, "Body DIMENSIONS derived for CONE disagree with 0x005206f0 run "
                                                    "at 24 bits"):
                self.verify()
        self.write("bodies", body_file(derived=tuple(BODY_DEMO_DERIVED_DIMENSIONS[:-1]) + ("OTHER",)))
        with self.assertRaisesRegex(ValueError, "Bodies with a derived DIMENSIONS mismatch: .*'FENCE_PANEL', "
                                                "'SMALL_BOAT', 'OTHER'\\]"):
            self.verify()
        # A zero DIMENSIONS above one of the record's COLLISION_SPHERE lines.
        text = body_file()
        start = text.index(":TYPE BIG_BOAT")
        end = text.index(":DIMENSIONS             0.0    0.0    0.0", start)
        first = text.index(":COLLISION_SPHERE", start)
        moved = text[:first] + ":DIMENSIONS             0.0    0.0    0.0\r\n" + text[first:end] + text[end + 42:]
        self.write("bodies", moved)
        with self.assertRaisesRegex(ValueError, "Bodies whose zero DIMENSIONS comes before some of their "
                                                "COLLISION_SPHERE lines: BIG_BOAT"):
            self.verify()
        self.write("bodies", body_file().replace(":INHERIT_TYPE BODY0", ":INHERIT_TYPE CONE", 1))
        with self.assertRaisesRegex(ValueError, "Inheriting bodies whose DIMENSIONS the helper derived: BODY24"):
            self.verify()

    def test_reject_an_undispatched_tag(self):
        self.write("bodies", body_file().replace(":OPEN_TOP 0", ":POSITION 0.0 0.0 0.0", 1))
        with self.assertRaisesRegex(TextDatabaseError, ":POSITION is not a tag the body loader dispatches"):
            self.verify()

    def test_reject_body_evidence_dispatch_or_header_disagreement(self):
        evidence = [site for site in load_field_evidence() if site["va"] != 0x0051fe4c]
        with self.assertRaisesRegex(ValueError, "Body stores lack byte-checked evidence: BUMPER_HEIGHT \\+ 0x34: no "
                                                "byte-checked body loader site at 0x0051fe4c"):
            self.verify(evidence=evidence)
        lines = [(va, "mov dword ptr [eax + 0x38], ecx" if va == 0x0051f9c7 else line)
                 for va, line in load_body_loader_lines()]
        with self.assertRaisesRegex(ValueError, "Body loader dispatch disagrees with the body maps: the body loader "
                                                "writes 0x0051f9c7"):
            self.verify(body_loader=lines)
        header = ENGINE_HEADER.replace('_Static_assert(offsetof(Fr3BodyRecord, open_top) == 0x1c, "OPEN_TOP byte");\n',
                                       "")
        with self.assertRaisesRegex(ValueError, "Body stores disagree with recovered/fr3_database_layouts.h"):
            self.verify(header=header)

    def test_main_writes_bodies_with_their_effective_fields(self):
        output = self.game / "out"
        argv = ["text_database.py", str(self.game), "--output", str(output),
                "--tags", str(text_database.REPO_ROOT / "analysis/tags.json")]
        with mock.patch.object(sys, "argv", argv), mock.patch("builtins.print"):
            text_database.main()
        bodies = json.loads((output / "bodies.json").read_text())
        expected = read_database(self.game, text_database.DATABASES["bodies"], TAGS)
        self.assertEqual(list(bodies), ["source", "sha256", "records", "effective_fields", "lists"])
        self.assertEqual((bodies["source"], bodies["sha256"]), ("DATA/ASCII/CARS/BODYDATA.DAT", expected["sha256"]))
        self.assertEqual(bodies["lists"], text_database.resolve_body_lists(expected["records"]))
        self.assertEqual(len(bodies["lists"]), 72)
        self.assertEqual(bodies["lists"]["BODY0"]["AEROFOIL"]["provenance"], "own")
        self.assertEqual(bodies["lists"]["BODY22"]["AEROFOIL"]["loader_order"][0]["path"], ["BODY22", "BODY4"])
        self.assertEqual(bodies["records"], expected["records"])
        self.assertEqual(len(bodies["effective_fields"]), 50)
        self.assertEqual(bodies["effective_fields"]["POWERSTROKE"]["overwritten"],
                         [{"tag": "DIMENSIONS", "line": expected["records"][-1]["fields"]["DIMENSIONS"]["line"],
                           "values": [2.0, 1.6, 4.6]}])
        counts = text_database.write_databases(self.game, output, TAGS, ("bodies",))
        self.assertEqual(counts, {"bodies": 72})


INHERITED_MASSES = BODIES.replace(":MODEL_DOWNFORCE_FACTOR 4.0\n:INHERIT_TYPE FORD_GT\n",
                                  ":MODEL_DOWNFORCE_FACTOR 4.0\n:MASS fuel 16777216.0 0.0 0.0 0.0\n"
                                  ":INHERIT_TYPE FORD_GT\n:MASS NOSE 1.0 0.0 0.0 0.0\n:MASS WHEEL 1.0 0.0 0.0 0.0\n"
                                  ":COLLISION_SPHERE 0.1 0.2 0.3 0.4\n")


def handler_lines(replacements):
    """The committed body loader lines with some instructions replaced: {va: text}."""
    return [(va, replacements.get(va, line)) for va, line in load_body_loader_lines()]


def moved_store(lists, tag, old, new):
    """BODY_LIST_ELEMENTS with one element store's offset key changed, as if the map had drifted."""
    result = copy.deepcopy(lists)
    stores = result[tag]["stores"]
    stores[new] = stores.pop(old)
    return result


class BodyListTests(unittest.TestCase):
    """MASS and COLLISION_SPHERE: their element maps against the committed disassembly, evidence and header, and the
    lists and totals they resolve to; no game data needed."""

    def setUp(self):
        self.lines = load_body_loader_lines()
        self.evidence = load_field_evidence()

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_disassembly_evidence_and_header_agree_with_the_maps(self):
        self.assertEqual(body_list_dispatch_problems(self.lines), [])
        self.assertEqual(body_list_evidence_problems(self.evidence), [])
        self.assertEqual(body_list_layout_problems(ENGINE_HEADER), [])
        self.assertEqual(element_keeper_problems(), [])

    def test_every_write_in_both_handlers_is_mapped(self):
        for tag, entry in BODY_LIST_ELEMENTS.items():
            with self.subTest(tag=tag):
                reached = body_dispatch(self.lines, entry["id"])[1]
                writes = {va for va in text_database.body_writes(self.lines, reached)}
                mapped = {int(va, 16) for va in text_database.body_list_element_writes({tag: entry})}
                mapped |= {int(write["site"], 16) for write in entry["record_writes"].values()}
                if tag == BODY_MASS_SUM["tag"]:
                    mapped.add(int(BODY_MASS_SUM["store"], 16))
                self.assertEqual(writes, mapped)

    def test_a_planted_unmapped_write_is_reported(self):
        # The MASS handler clearing + 0x24 instead of + 0x10, and the COLLISION_SPHERE handler writing an extra field.
        problems = body_list_dispatch_problems(handler_lines({0x0051fb40: "mov dword ptr [ecx + 0x24], 0"}))
        self.assertReports("MASS: its handler writes 0x0051fb40 [ecx + 0x24] the map does not", problems)
        self.assertReports("MASS + 0x10: 0x0051fb40 (mov dword ptr [ecx + 0x24], 0) is not mov dword ptr [ecx + 0x10], 0",
                           problems)
        problems = body_list_dispatch_problems(handler_lines({0x0052001e: "mov dword ptr [esi + 0x20], 0"}))
        self.assertReports("COLLISION_SPHERE: its handler writes 0x0052001e [esi + 0x20] the map does not", problems)
        # A store of the read value through a register the element is not in.
        problems = body_list_dispatch_problems(handler_lines({0x0051fafd: "mov dword ptr [edx], eax"}))
        self.assertReports("MASS: its handler writes 0x0051fafd [edx + 0x0] the map does not", problems)

    def test_a_drifted_offset_is_reported(self):
        lists = moved_store(BODY_LIST_ELEMENTS, "MASS", "0x14", "0x18")
        self.assertReports("MASS: its handler writes", body_list_dispatch_problems(self.lines, lists))
        self.assertReports("MASS + 0x18", body_list_evidence_problems(self.evidence, lists))
        self.assertReports("MASS element + 0x18", body_list_layout_problems(ENGINE_HEADER, lists))
        lists = moved_store(BODY_LIST_ELEMENTS, "COLLISION_SPHERE", "0x10", "0x0c")
        self.assertReports("COLLISION_SPHERE", body_list_dispatch_problems(self.lines, lists))
        lists = drifted(BODY_LIST_ELEMENTS, ("COLLISION_SPHERE", "link", "next", "offset"), "0x10")
        self.assertReports("COLLISION_SPHERE element next + 0x10", body_list_layout_problems(ENGINE_HEADER, lists))
        self.assertReports("COLLISION_SPHERE", body_list_dispatch_problems(self.lines, lists))
        lists = drifted(BODY_LIST_ELEMENTS, ("MASS", "element", "size"), 0x18)
        self.assertReports("MASS pool scale", body_list_evidence_problems(self.evidence, lists))
        self.assertTrue(body_list_layout_problems(ENGINE_HEADER, lists))

    def test_a_store_of_the_wrong_value_is_reported(self):
        # The first number's fstp moved after the second read: it would store the second number.
        problems = body_list_dispatch_problems(handler_lines({0x0051fb0a: "nop", 0x0051fb12: "fstp dword ptr [ecx + 0x14]"}))
        self.assertReports("MASS + 0x14: 0x0051fb0a (nop) is not fstp dword ptr [ecx + 0x14]", problems)
        self.assertReports("MASS + 0x04: another x87 instruction lies between its read and its fstp", problems)
        lists = drifted(BODY_LIST_ELEMENTS, ("MASS", "stores", "0x04", "reload"), "0x0051fb2e")
        self.assertReports("MASS + 0x04", body_list_dispatch_problems(self.lines, lists))

    def test_the_sum_and_links_are_checked(self):
        problems = body_list_dispatch_problems(handler_lines({0x0051fb53: "fld dword ptr [ecx + 0x4]"}))
        self.assertReports("MASS sum: 0x0051fb53", problems)
        problems = body_list_dispatch_problems(handler_lines({0x0051fb47: "mov eax, dword ptr [eax + 0x28]"}))
        self.assertReports("MASS: 0x0051fb47", problems)
        sums = drifted(BODY_MASS_SUM, ("term",), "0x04")
        self.assertReports("MASS sum", body_list_dispatch_problems(self.lines, sums=sums))

    def test_missing_or_drifted_evidence_is_reported(self):
        without = [site for site in self.evidence if site["va"] != 0x0051fb0a]
        self.assertReports("MASS + 0x14: no byte-checked body loader site at 0x0051fb0a",
                           body_list_evidence_problems(without))
        without = [site for site in self.evidence if site["va"] != 0x00593138]
        self.assertReports("MASS word table: no byte-checked data at 0x00593138", body_list_evidence_problems(without))
        kinds = drifted(BODY_MASS_KINDS, ("words",), BODY_MASS_KINDS["words"][:7])
        self.assertReports("MASS enum entry count", body_list_evidence_problems(self.evidence, kinds=kinds))
        without = [site for site in self.evidence if site["va"] != 0x0042da3e]
        self.assertTrue(body_list_evidence_problems(without))

    def test_the_word_table_resolves_words_ignoring_case(self):
        self.assertEqual([word for word, _ in BODY_MASS_KINDS["words"]],
                         ["INVALID", "BALLAST", "BODYWORK", "DRIVER", "ENGINE", "FUEL", "TRANSMISSION", "WHEEL"])
        self.assertEqual(body_mass_kind("BODYWORK"), (2, True))
        self.assertEqual(body_mass_kind("wheel"), (7, True))
        self.assertEqual(body_mass_kind("Invalid"), (0, True))
        # An unlisted word: the enum reader returns the entry count, 8, after its "Unrecognised Tag" message.
        self.assertEqual(body_mass_kind("NOSE"), (8, False))
        self.assertEqual(body_mass_kind("WHEELS"), (8, False))
        self.assertEqual(text_database.ascii_casefold("Ab_Z9é"), "ab_z9é")

    def test_short_or_malformed_list_lines_are_refused(self):
        for text, fragment in ((BODIES.replace(":MASS ENGINE 90.0 0.0 0.4 -1.0", ":MASS ENGINE 90.0 0.0 0.4"),
                                "line 17: :MASS needs 1 word and 4 numbers"),
                               (BODIES.replace(":MASS ENGINE 90.0 0.0 0.4 -1.0", ":MASS ENGINE"),
                                "line 17: :MASS needs 1 word and 4 numbers"),
                               (BODIES.replace(":MASS ENGINE 90.0 0.0 0.4 -1.0", ":MASS ENGINE 90.0 0.0 0.4 -1.0 2"),
                                "line 17: :MASS needs 1 word and 4 numbers"),
                               (BODIES.replace(":COLLISION_SPHERE 0.0\t0.0     0.0     0.2", ":COLLISION_SPHERE"),
                                "line 8: :COLLISION_SPHERE needs 0 words and 4 numbers"),
                               (BODIES.replace(":COLLISION_SPHERE 0.0\t0.0     0.0     0.2",
                                               ":COLLISION_SPHERE WHEEL 0.0 0.0 0.0"),
                                "line 8: unparsable number 'WHEEL'")):
            with self.subTest(fragment=fragment):
                with self.assertRaisesRegex(TextDatabaseError, fragment):
                    parse_bodies(text, TAGS)

    def test_lists_keep_file_and_loader_order_and_every_stored_offset(self):
        resolved = resolve_body_lists(parse_bodies(BODIES, TAGS))
        cone = resolved["CONE"]
        self.assertEqual((cone["MASS"]["file_order"], cone["MASS"]["loader_order"]), ([5, 6], [6, 5]))
        self.assertEqual((cone["COLLISION_SPHERE"]["file_order"], cone["COLLISION_SPHERE"]["loader_order"]),
                         ([7, 8], [7, 8]))
        self.assertEqual(cone["MASS"]["elements"][1], {"line": 6, "stores": [
            {"offset": "0x00", "field": "kind_index", "word": "BODYWORK", "stored": 2, "listed": True},
            {"offset": "0x04", "field": "second", "value_index": 2, "written": "0.25", "value": 0.25},
            {"offset": "0x08", "field": "third", "value_index": 3, "written": "0.5", "value": 0.5},
            {"offset": "0x0c", "field": "fourth", "value_index": 4, "written": "0.25", "value": 0.25},
            {"offset": "0x10", "field": "cleared_10", "stored": 0},
            {"offset": "0x14", "field": "first", "value_index": 1, "written": "10.0", "value": 10.0}]})
        self.assertEqual([store["offset"] for store in cone["COLLISION_SPHERE"]["elements"][0]["stores"]],
                         ["0x00", "0x04", "0x08", "0x0c", "0x10"])
        self.assertEqual(cone["mass_sum"], {"offset": "0x44", "value": 20.0, "bits": "0x41a00000", "terms": 2})
        self.assertEqual(resolved["FORD_GT"]["mass_sum"]["value"], 90.0)
        self.assertNotIn("inherit_type", cone)

    def test_inheriting_bodies_keep_their_own_lines_before_and_after_inherit_type(self):
        records = parse_bodies(INHERITED_MASSES, TAGS)
        resolved = resolve_body_lists(records)
        derived = resolved["FORD_GT_DERIVED"]
        inherit = records[2]["fields"]["INHERIT_TYPE"]["line"]
        self.assertEqual(derived["inherit_type"]["line"], inherit)
        self.assertEqual(derived["inherit_type"]["parent"], "FORD_GT")
        self.assertEqual(derived["inherit_type"]["MASS"], {"before": [inherit - 1], "after": [inherit + 1, inherit + 2]})
        self.assertEqual(derived["inherit_type"]["COLLISION_SPHERE"], {"before": [], "after": [inherit + 3]})
        self.assertEqual(derived["inherit_type"]["copy_leaves"],
                         {"MASS": "+0x20..+0x23", "COLLISION_SPHERE": "+0x28..+0x2b", "mass_sum": "+0x44..+0x47"})
        # FORD_GT's ENGINE line is not copied: the copy writes neither list head nor + 0x44.
        self.assertEqual(derived["MASS"]["file_order"], [inherit - 1, inherit + 1, inherit + 2])
        self.assertEqual(derived["MASS"]["loader_order"], [inherit + 2, inherit + 1, inherit - 1])
        # NOSE is in no entry: the reader returns the entry count, 8, after its message; whether the handler goes on
        # to store it is not claimed.
        self.assertEqual([element["stores"][0] for element in derived["MASS"]["elements"]],
                         [{"offset": "0x00", "field": "kind_index", "word": "fuel", "stored": 5, "listed": True},
                          {"offset": "0x00", "field": "kind_index", "word": "NOSE", "returned": 8, "listed": False},
                          {"offset": "0x00", "field": "kind_index", "word": "WHEEL", "stored": 7, "listed": True}])
        # In file order, float32: 2^24 + 1 rounds back to 2^24 twice (ties to even), where a double sum would not.
        self.assertEqual(derived["mass_sum"], {"offset": "0x44", "value": 16777216.0, "bits": "0x4b800000",
                                               "terms": 3})
        self.assertEqual(text_database.unlisted_mass_words(records), [("FORD_GT_DERIVED", inherit + 1, "NOSE")])
        check_body_mass_sums(records, resolved)

    def test_a_copy_that_wrote_a_list_head_or_the_total_would_raise(self):
        copy_map = drifted(BODY_COPY, ("moves", "0x44"), BODY_COPY["moves"]["0x4c"])
        with self.assertRaisesRegex(ValueError, "INHERIT_TYPE's copy writes \\+0x44\\.\\.\\+0x47, part of mass_sum"):
            text_database.body_list_sources(copy=copy_map)
        copy_map = drifted(BODY_COPY, ("block", "offset"), "0x1e")
        with self.assertRaisesRegex(ValueError, "part of MASS"):
            text_database.body_list_sources(copy=copy_map)

    def test_a_planted_copy_write_is_reported(self):
        lines = text_database.load_selected_lines("copy_body_record.asm")
        self.assertEqual(text_database.copy_record_list_writes(lines), [])
        planted = [(va, "fstp dword ptr [eax + 0x44]" if va == 0x005200e8 else line) for va, line in lines]
        self.assertEqual(text_database.copy_record_list_writes(planted), ["0x005200e8 (fstp dword ptr [eax + 0x44])"])
        self.assertReports("the body copy writes a list head or + 0x44 at 0x005200e8",
                           body_list_dispatch_problems(self.lines, copy_lines=planted))
        planted = [(va, "mov word ptr [eax + 0x2a], dx" if va == 0x005200e8 else line) for va, line in lines]
        self.assertEqual(len(text_database.copy_record_list_writes(planted)), 1)

    def test_mass_sum_is_checked_a_second_way(self):
        records = parse_bodies(BODIES, TAGS)
        resolved = resolve_body_lists(records)
        check_body_mass_sums(records, resolved)
        tampered = copy.deepcopy(resolved)
        tampered["CONE"]["mass_sum"]["bits"] = "0x41a00001"
        with self.assertRaisesRegex(ValueError, "Body mass_sum disagrees with the exact derivation: CONE 0x41a00001 "
                                                "!= 0x41a00000"):
            check_body_mass_sums(records, tampered)
        # 0.1 ten times: summed in float32 it is 0x3f800001, not 1.0 as the double sum rounds; both derivations agree.
        items = [{"values": ["FUEL", 0.1, 0, 0, 0], "written": ["FUEL", "0.1", "0", "0", "0"]}] * 10
        self.assertEqual(text_database.body_mass_sum(items), 0x3f800001)
        self.assertEqual(text_database.body_mass_sum_exact(items), 0x3f800001)
        self.assertEqual(text_database.body_mass_sum([]), 0)

    def test_float32_rounding_matches_struct(self):
        cases = [Fraction(1), Fraction(-1, 3), Fraction(1, 10), Fraction(123456789, 1000), Fraction(3, 2 ** 149),
                 Fraction(1, 2 ** 149), Fraction(16777217), Fraction(16777219), Fraction(2 ** 127) * Fraction(3, 2),
                 Fraction(1) + Fraction(1, 2 ** 24), Fraction(1) + Fraction(3, 2 ** 24), Fraction(0)]
        for value in cases:
            with self.subTest(value=value):
                bits = text_database.float32_nearest(value)
                self.assertEqual(bits, text_database.float32_bits(float(value)))
                self.assertEqual(text_database.float32_nearest(text_database.float32_exact(bits)), bits)
        # Ties to even, at the subnormal edge too.
        self.assertEqual(text_database.float32_nearest(Fraction(1, 2 ** 150)), 0)
        self.assertEqual(text_database.float32_nearest(Fraction(3, 2 ** 150)), 2)
        with self.assertRaisesRegex(ValueError, "beyond float32"):
            text_database.float32_nearest(Fraction(2 ** 128))

    def test_the_delimiter_test_ends_a_word_where_the_parser_does(self):
        lines = text_database.load_selected_lines("is_ascii_delimiter.asm")
        self.assertEqual(text_database.ascii_delimiters(lines), {9, 10, 13, 32, *map(ord, "),.:;[]")})
        self.assertEqual(text_database.mass_word_delimiter_problems(lines), [])
        # A test that also accepted '_' would cut DRIVER_X short.
        planted = [(va, "cmp eax, 0x5f" if line == "cmp eax, 0x5d" else line) for va, line in lines]
        self.assertIn("the delimiter test accepts word characters: _",
                      text_database.mass_word_delimiter_problems(planted))

    def test_register_saved_needs_a_push_and_a_pop_before_every_ret(self):
        lines = text_database.load_selected_lines("fill_memory.asm")
        self.assertTrue(text_database.register_saved(lines, "ecx"))
        self.assertFalse(text_database.register_saved([(va, "nop" if line == "pop ecx" else line)
                                                       for va, line in lines], "ecx"))
        self.assertFalse(text_database.register_saved(lines, "esi"))
        problems = element_keeper_problems(exports={**load_body_list_exports()["keepers"],
                                                    "enum reader": [(va, "nop" if line == "pop ecx" else line)
                                                                    for va, line in
                                                                    text_database.load_selected_lines(
                                                                        "read_enum_value.asm")]})
        self.assertIn("the enum reader does not save and restore ECX on every return", problems)

    def test_counts_match_the_demo_and_unlisted_words_are_refused(self):
        self.assertEqual(text_database.BODY_DEMO_LIST_COUNTS, {"MASS": 1330, "COLLISION_SPHERE": 336})
        self.assertEqual(text_database.body_list_counts(parse_bodies(body_file(), TAGS)),
                         {"MASS": 1330, "COLLISION_SPHERE": 336})


HELPER_ASM = (text_database.REPO_ROOT / "analysis/selected/derive_body_dimensions.asm").read_text()


def mutated_helper(old, new):
    """asm_lines() of derive_body_dimensions.asm with one line's text replaced, as a changed export would read."""
    assert HELPER_ASM.count(old) == 1, old
    return asm_lines(HELPER_ASM.replace(old, new))


def sphere_bits(*spheres):
    """COLLISION_SPHERE lines as float32 bits, from Python numbers."""
    return [tuple(text_database.float32_bits(value) for value in sphere) for sphere in spheres]


def sphere_items(*spheres, first_line=1):
    """parse_bodies()-shaped COLLISION_SPHERE items for derive_body_dimensions(), from written decimals."""
    return [{"line": first_line + index, "values": [float(token) for token in sphere], "written": list(sphere)}
            for index, sphere in enumerate(spheres)]


def run_bits(spheres, precision=64, lines=None):
    """The three dimension dwords run_body_dimensions_helper() leaves, after checking the 0 at + 0x58."""
    written = run_body_dimensions_helper(load_body_helper_lines() if lines is None else lines, spheres, precision)
    assert written.pop(0x58) == 0 and sorted(written) == [0x4c, 0x50, 0x54], written
    return [written[0x4c], written[0x50], written[0x54]]


class BodyDimensionsHelperTests(unittest.TestCase):
    def test_the_committed_routine_is_the_mapped_program(self):
        lines = load_body_helper_lines()
        self.assertEqual(body_dimensions_helper_problems(lines), [])
        program = body_dimensions_program()
        # Every instruction of 0x005206f0..0x00520815 is mapped, rendered exactly as the export has it.
        self.assertEqual(program, dict(lines))
        self.assertEqual(len(program), 115)
        evidence = {site["va"] for site in load_field_evidence()}
        self.assertTrue(set(program) <= evidence)

    def test_a_mutated_export_is_refused(self):
        # A changed element offset: the fourth number's + 0x10 read becomes + 0x0c.
        problems = body_dimensions_helper_problems(mutated_helper(
            "00520733 d86210                   fsub dword ptr [edx + 0x10]",
            "00520733 d8620c                   fsub dword ptr [edx + 0xc]"))
        self.assertIn("the DIMENSIONS helper has 'fsub dword ptr [edx + 0xc]' at 0x00520733, the map says "
                      "'fsub dword ptr [edx + 0x10]'", problems)
        self.assertIn("the DIMENSIONS helper reads element + 0x0c at 0x00520733 (fsub dword ptr [edx + 0xc]), which "
                      "the map does not read", problems)
        # A swapped jae/jbe on the first lower bound.
        problems = body_dimensions_helper_problems(mutated_helper(
            "0052073f 7306                     jae 0x520747", "0052073f 7606                     jbe 0x520747"))
        self.assertEqual(problems, ["the DIMENSIONS helper has 'jbe 0x520747' at 0x0052073f, the map says "
                                    "'jae 0x520747'"])
        # An extra store into the record.
        problems = body_dimensions_helper_problems(mutated_helper(
            "00520808 8b45cc                   mov eax, dword ptr [ebp - 0x34]",
            "00520808 89435c                   mov dword ptr [ebx + 0x5c], eax"))
        self.assertIn("the DIMENSIONS helper accesses the record at 0x00520808 (mov dword ptr [ebx + 0x5c], eax), "
                      "which is not one of its mapped stores", problems)
        # A call, and an instruction the map does not have.
        problems = body_dimensions_helper_problems(mutated_helper(
            "005207cb d9e0                     fchs", "005207cb d9e0                     call 0x534690"))
        self.assertIn("the DIMENSIONS helper calls at 0x005207cb (call 0x534690)", problems)
        lines = sorted(load_body_helper_lines() + [(0x005207cc, "fchs")])
        self.assertIn("the DIMENSIONS helper reaches 0x005207cc (fchs), which is not a mapped site",
                      body_dimensions_helper_problems(lines))
        # A branch that skips mapped sites leaves them unreached.
        problems = body_dimensions_helper_problems(mutated_helper(
            "005207c6 7408                     je 0x5207d0", "005207c6 7408                     jmp 0x5207d0"))
        self.assertIn("the DIMENSIONS helper's mapped site 0x005207c8 (fld dword ptr [ebp - 0x2c]) is not reached "
                      "from its entry", problems)

    def test_a_mutated_export_also_computes_something_else(self):
        # The interpreter runs the export's own text: swapping the first lower bound's jae for jbe changes the result.
        spheres = sphere_bits((-1.0, 0.0, 0.0, 0.5), (-2.0, 0.0, 0.0, 0.25))
        self.assertEqual(run_bits(spheres), derive_body_dimensions(sphere_items(*(
            ("-1.0", "0.0", "0.0", "0.5"), ("-2.0", "0.0", "0.0", "0.25"))))[0])
        swapped = mutated_helper("0052073f 7306                     jae 0x520747",
                                 "0052073f 7606                     jbe 0x520747")
        self.assertNotEqual(run_bits(spheres, lines=swapped), run_bits(spheres))
        with self.assertRaisesRegex(ValueError, "unsupported instruction at 0x005207cb: call 0x534690"):
            run_body_dimensions_helper(mutated_helper("005207cb d9e0                     fchs",
                                                      "005207cb d9e0                     call 0x534690"),
                                       sphere_bits((1.0, 0.0, 0.0, 0.5)))

    def test_evidence_must_cover_every_site_and_nothing_else(self):
        lines = load_body_helper_lines()
        evidence = [site for site in load_field_evidence() if site["va"] != 0x0052074f]
        self.assertEqual(body_dimensions_helper_problems(lines, evidence),
                         ["the DIMENSIONS helper's site 0x0052074f (fcomp dword ptr [ebp - 0x2c]) is not byte-checked"])
        evidence = [dict(site, bytes="d85d") if site["va"] == 0x0052074f else site for site in load_field_evidence()]
        self.assertEqual(body_dimensions_helper_problems(lines, evidence),
                         ["the DIMENSIONS helper's byte-checked site 0x0052074f has 2 bytes, its instruction 3"])
        evidence = load_field_evidence() + [{"va": 0x00520750, "bytes": "5d", "claim": "stray"}]
        self.assertEqual(body_dimensions_helper_problems(lines, evidence),
                         ["byte-checked DIMENSIONS helper site 0x00520750 is not in BODY_DIMENSIONS_HELPER"])

    def test_the_map_must_say_what_the_result_sequence_computes(self):
        lines = load_body_helper_lines()
        helper = copy.deepcopy(BODY_DIMENSIONS_HELPER)
        helper["result"]["values"] = {"0x4c": "second", "0x50": "first", "0x54": "third"}
        problems = body_dimensions_helper_problems(lines, helper=helper)
        self.assertEqual(len(problems), 1)
        self.assertRegex(problems[0], "the DIMENSIONS helper's result sequence stores .* the map says")
        helper = copy.deepcopy(BODY_DIMENSIONS_HELPER)
        helper["bounds"][1]["side"] = "lower"
        self.assertIn("the DIMENSIONS helper's bounds are", body_dimensions_helper_problems(lines, helper=helper)[0])
        helper = copy.deepcopy(BODY_DIMENSIONS_HELPER)
        helper["slots"]["third_upper"] = -0x34
        self.assertIn("the DIMENSIONS helper has 'fld dword ptr [ebp - 0x38]' at 0x005207d6, the map says "
                      "'fld dword ptr [ebp - 0x34]'", body_dimensions_helper_problems(lines, helper=helper))


class DeriveBodyDimensionsTests(unittest.TestCase):
    def assertDerives(self, spheres, expected, flag):
        """derive_body_dimensions() of written spheres is `expected` (Python numbers) with `flag`, and the committed
        routine run on the written decimals gives the same bits at every x87 precision."""
        items = sphere_items(*spheres)
        bits, found_flag = derive_body_dimensions(items)
        self.assertEqual(bits, [text_database.float32_bits(value) for value in expected])
        self.assertEqual(found_flag, flag)
        for precision in X87_PRECISIONS:
            self.assertEqual(run_bits(body_dimensions_spheres(items, exact=True), precision), bits)

    def test_an_empty_list_gives_three_zeros(self):
        self.assertDerives([], [0.0, 0.0, 0.0], 1)
        bits, _ = derive_body_dimensions([])
        self.assertEqual(bits, [0, 0, 0])  # +0.0: the mirrored -0.0 lower bound is subtracted from +0.0

    def test_first_numbers_all_at_or_above_zero_mirror_the_first_bound(self):
        # The first lower bound would be -0.25 from the spheres, but the flag stays set, so it becomes -0.75.
        self.assertDerives([("0.25", "-1.0", "2.0", "0.5"), ("0.0", "1.0", "-3.0", "0.25")], [1.5, 2.75, 5.75], 1)

    def test_a_negative_first_number_keeps_the_first_lower_bound(self):
        self.assertDerives([("0.25", "-1.0", "2.0", "0.5"), ("-0.5", "1.0", "-3.0", "0.25")], [1.5, 2.75, 5.75], 0)
        self.assertDerives([("1.0", "0.0", "0.0", "0.5"), ("-0.25", "0.0", "0.0", "0.125")], [1.875, 1.0, 1.0], 0)

    def test_negative_zero_as_a_first_number_keeps_the_flag(self):
        # 0.0 compares equal to -0.0, so jbe keeps the flag and the first bound is mirrored.
        # Unmirrored, the first lower bound would be -0.5 and the first value 1.75.
        self.assertDerives([("-0.0", "0.0", "0.0", "0.5"), ("1.0", "0.0", "0.0", "0.25")], [2.5, 1.0, 1.0], 1)
        self.assertDerives([("-0.0", "0.0", "0.0", "0.0")], [0.0, 0.0, 0.0], 1)

    def test_every_precision_control_gives_the_same_stored_values(self):
        # Every fadd or fsub result is a sum of two float32 values: rounded to 24, 53 or 64 bits, compared, and
        # stored with fst, it leaves the same float32 in each slot, so the stored results agree bit for bit at all
        # three precision controls, on random lists (wide exponents, subnormals, near-ties) as on the demo.
        import random
        rng = random.Random(165)

        def number():
            kind = rng.random()
            if kind < 0.2:
                return rng.choice([0.0, -0.0, 1.0, -1.0, 2.0 ** -126, -(2.0 ** -149), 1.0 + 2.0 ** -23])
            if kind < 0.4:
                return rng.uniform(-1.0, 1.0) * 2.0 ** rng.randint(-149, -120)
            return rng.uniform(-1.0, 1.0) * 2.0 ** rng.randint(-40, 40)

        for _ in range(120):
            spheres = [tuple(text_database.float32_bits(number()) for _ in range(4))
                       for _ in range(rng.randint(0, 5))]
            items = [{"line": i + 1, "values": [text_database.float32_value(bits) for bits in sphere]}
                     for i, sphere in enumerate(spheres)]
            expected = derive_body_dimensions(items)[0]
            self.assertEqual([run_bits(spheres, precision) for precision in X87_PRECISIONS], [expected] * 3)
        # A compare that differs by precision: 1.0 + 2**-30 rounds to 1.0 at 24 bits, so the copy is skipped there,
        # and copied (as the float32 1.0) at 53 and 64 bits; the stored bound is 1.0 either way.
        spheres = sphere_bits((1.0, 0.0, 0.0, 0.0), (1.0, 0.0, 0.0, 2.0 ** -30))
        self.assertEqual([run_bits(spheres, precision) for precision in X87_PRECISIONS],
                         [[0x40000000, 0x31000000, 0x31000000]] * 3)

    def test_a_result_beyond_float32_is_refused(self):
        with self.assertRaisesRegex(ValueError, "beyond float32"):
            derive_body_dimensions(sphere_items(("3.0e38", "0.0", "0.0", "3.0e38")))


DERIVED_BODIES = """:TYPE EMPTY
:DIMENSIONS 0.0 -0.0 0.0
:COLLISION_SPHERE 1.0 1.0 1.0 1.0
:TYPE ROOT
:COLLISION_SPHERE -0.5 0.0 0.0 0.5
:DIMENSIONS 0 0 0
:COLLISION_SPHERE 3.0 3.0 3.0 1.0
:TYPE CHILD
:COLLISION_SPHERE 0.0 0.0 0.0 0.25
:INHERIT_TYPE ROOT
:TYPE EARLY
:COLLISION_SPHERE 0.0 0.0 0.0 0.25
:DIMENSIONS 0.0 0.0 0.0
:INHERIT_TYPE CHILD
:TYPE LATE
:INHERIT_TYPE EARLY
:COLLISION_SPHERE 0.0 0.0 0.0 0.125
:DIMENSIONS 0.0 0.0 0.0
:TYPE OWN
:INHERIT_TYPE ROOT
:DIMENSIONS 1.0 2.0 3.0
:END
"""


class DerivedDimensionsInBodiesTests(unittest.TestCase):
    def setUp(self):
        self.records = parse_bodies(DERIVED_BODIES, TAGS)
        self.by_name = {record["type"]: record for record in self.records}
        self.fields = effective_body_fields(self.records)

    def test_the_list_as_it_stands_at_the_dimensions_line(self):
        empty, root = self.by_name["EMPTY"]["fields"]["DIMENSIONS"], self.by_name["ROOT"]["fields"]["DIMENSIONS"]
        # EMPTY declares DIMENSIONS before its only COLLISION_SPHERE line: the helper walks an empty list.
        self.assertEqual(empty, {"line": 2, "values": [0.0, -0.0, 0.0], "recomputed_by": "0x005206f0",
                                 "derived": [0.0, 0.0, 0.0], "derived_bits": ["0x00000000"] * 3, "derived_58": 0,
                                 "derived_flag": 1, "derived_from": []})
        # ROOT's line 7 comes after its DIMENSIONS and is not walked; line 5's first number is below 0.
        self.assertEqual((root["derived"], root["derived_flag"], root["derived_from"]), ([1.0, 1.0, 1.0], 0, [5]))
        self.assertNotIn("derived", self.by_name["OWN"]["fields"]["DIMENSIONS"])
        check_body_dimensions(self.records)

    def test_inheritance_from_and_after_a_derived_body(self):
        root = self.by_name["ROOT"]["fields"]["DIMENSIONS"]
        derived = {key: root[key] for key in text_database.BODY_DERIVED_KEYS}
        # CHILD inherits ROOT's derived values; the copy moves the stored dwords, its own list is not walked.
        self.assertEqual(self.fields["CHILD"]["fields"]["DIMENSIONS"],
                         {**body_entry("inherited", ["CHILD", "ROOT"], "ROOT", 6, [0, 0, 0], ["0x4c", "0x50", "0x54",
                                                                                              "0x58"]), **derived})
        # EARLY derives its own (0.5 from its one line), then INHERIT_TYPE overwrites them with CHILD's, ROOT's.
        early = self.by_name["EARLY"]["fields"]["DIMENSIONS"]
        self.assertEqual((early["derived"], early["derived_from"]), ([0.5, 0.5, 0.5], [12]))
        self.assertEqual(self.fields["EARLY"]["overwritten"], [{"tag": "DIMENSIONS", "line": 13,
                                                               "values": [0.0, 0.0, 0.0]}])
        self.assertEqual(self.fields["EARLY"]["fields"]["DIMENSIONS"]["path"], ["EARLY", "CHILD", "ROOT"])
        self.assertEqual(self.fields["EARLY"]["fields"]["DIMENSIONS"]["derived"], root["derived"])
        # LATE declares its zero DIMENSIONS after INHERIT_TYPE: the helper walks LATE's own list (the copy leaves
        # + 0x28 alone), so LATE's value is its own.
        late = self.fields["LATE"]["fields"]["DIMENSIONS"]
        self.assertEqual((late["status"], late["derived"], late["derived_from"]), ("declared", [0.25, 0.25, 0.25], [17]))
        self.assertNotIn("derived", self.fields["OWN"]["fields"]["DIMENSIONS"])
        check_effective_body_fields(self.records, self.fields)
        fields = copy.deepcopy(self.fields)
        fields["CHILD"]["fields"]["DIMENSIONS"]["derived"] = [2.0, 2.0, 2.0]
        with self.assertRaisesRegex(ValueError, "Body effective fields disagree with the parent-first derivation: CHILD"):
            check_effective_body_fields(self.records, fields)

    def test_the_check_runs_the_committed_routine(self):
        records = copy.deepcopy(self.records)
        records[1]["fields"]["DIMENSIONS"]["derived_bits"][1] = "0x3f800001"
        with self.assertRaisesRegex(ValueError, "Body DIMENSIONS derived for ROOT disagree with 0x005206f0 run at 24 "
                                                "bits"):
            check_body_dimensions(records)
        self.assertEqual(check_body_dimensions(self.records), ["EMPTY", "ROOT", "EARLY", "LATE"])


LOADER_ASM = (text_database.REPO_ROOT / "analysis/selected/load_body_database.asm").read_text()
AEROFOIL_EXPORTS = load_body_aerofoil_exports()


def mutated_arithmetic(old, new, file="load_body_database.asm"):
    """(loader lines, helper exports) with one committed line replaced (new=None drops it), as a changed export reads."""
    if file == "load_body_database.asm":
        rows = LOADER_ASM.split("\n")
        found = [index for index, row in enumerate(rows) if row.rstrip() == old]
        assert len(found) == 1, old
        rows[found[0]:found[0] + 1] = [new] if new is not None else []
        return asm_lines("\n".join(rows)), AEROFOIL_EXPORTS
    exports = copy.deepcopy(AEROFOIL_EXPORTS)
    name = {"normalize_vector3.asm": "normalize", "vector3_length.asm": "length",
            "cross_product3.asm": "cross product"}[file]
    found = asm_lines(old)[0]
    assert found in exports[name], old
    exports[name] = [line for line in exports[name] if line != found] + (asm_lines(new) if new is not None else [])
    exports[name].sort()
    return load_body_loader_lines(), exports


def arithmetic_problems(old, new, file="load_body_database.asm", evidence=None):
    lines, exports = mutated_arithmetic(old, new, file)
    return body_aerofoil_arithmetic_problems(lines, exports, evidence)


def bits(*triples):
    """Four :POSITION lines as float32 bit triples, from Python numbers."""
    return [tuple(text_database.float32_bits(number) for number in triple) for triple in triples]


def run_all(positions, lines=None, exports=None):
    """{precision: run_body_aerofoil()} for each x87 precision, after checking derive_body_aerofoil() agrees."""
    runs = {}
    for precision in X87_PRECISIONS:
        runs[precision] = run_body_aerofoil(load_body_loader_lines() if lines is None else lines,
                                            AEROFOIL_EXPORTS if exports is None else exports, positions, precision)
    return runs


# The demo's first DEFAULT block (BODYDATA.DAT line 512) and what the arithmetic leaves for it at 24 and 53/64 bits.
DEMO_BLOCK = bits((-0.8, 0.06, 2.25), (0.8, 0.06, 2.25), (0.8, 0.30, 1.02), (-0.8, 0.30, 1.02))
DEMO_AT_24 = {0x04: 0x400053c7, 0x08: 0x80000000, 0x0C: 0x3f7b42f9, 0x10: 0x3e441b4c, 0x14: 0}
DEMO_AT_53 = {0x04: 0x400053c7, 0x08: 0x80000000, 0x0C: 0x3f7b42f8, 0x10: 0x3e441b4b, 0x14: 0}


class BodyAerofoilArithmeticTests(unittest.TestCase):
    def test_the_committed_range_and_helpers_are_the_mapped_program(self):
        lines = load_body_loader_lines()
        self.assertEqual(body_aerofoil_arithmetic_problems(lines, AEROFOIL_EXPORTS), [])
        programs = body_aerofoil_arithmetic_program()
        start, end = BODY_AEROFOIL_ARITHMETIC["span"]
        span = {va: line for va, line in lines if start <= va < end}
        # Every instruction from 0x0051fcd5 to 0x0051fe11 is a step, but the four BODY_AEROFOIL_ELEMENT already maps:
        # the fourth :POSITION line's last two stores and the reload between them, and the record reload for the link.
        self.assertEqual(sorted(set(span) - set(programs["body loader"])), [0x0051fcd8, 0x0051fcdb, 0x0051fce1,
                                                                            0x0051fe0e])
        self.assertEqual({va: span[va] for va in programs["body loader"]}, programs["body loader"])
        for name in ("normalize", "length", "cross product"):
            self.assertEqual(programs[name], dict(AEROFOIL_EXPORTS[name]))
        self.assertEqual({name: len(program) for name, program in programs.items()},
                         {"body loader": 103, "normalize": 30, "length": 17, "cross product": 20})
        evidence = {site["va"] for site in load_field_evidence()}
        self.assertTrue(all(set(program) <= evidence for program in programs.values()))

    def test_the_names_run_gives_the_planning_read(self):
        stores, problems = run_body_aerofoil_arithmetic(load_body_loader_lines(), AEROFOIL_EXPORTS,
                                                        text_database.X87Names(), text_database.body_aerofoil_names())
        self.assertEqual(problems, [])
        formulas = body_aerofoil_formulas()
        self.assertEqual({offset: stores[offset] for offset in formulas}, formulas)
        self.assertEqual(stores[0x14], ("int", 0))
        # + 0x04: the float32 product of the stored sqrt of the spreads' squares and the lengths' mean.
        self.assertEqual(stores[0x04][0], "f32")
        self.assertEqual(stores[0x04][1][0], "*")
        def spread(component):
            return ("f32", ("*", ("+", ("abs", ("-", ("p", 2, component), ("p", 1, component))),
                                       ("abs", ("-", ("p", 3, component), ("p", 4, component)))), ("half",)))

        self.assertIn(("f32", ("sqrt", ("+", ("*", spread(0), spread(0)), ("*", spread(1), spread(1))))),
                      stores[0x04][1][1:])
        self.assertEqual(text_database.x87_name_text(("f32", ("-", ("p", 2, 0), ("p", 1, 0)))), "f32((p2.x - p1.x))")
        # The position stores in the span write what the element already holds.
        self.assertEqual((stores[0x6c], stores[0x70]), (("p", 4, 1), ("p", 4, 2)))

    def test_a_changed_element_offset_is_refused(self):
        problems = arithmetic_problems("0051fcde d86138                   fsub dword ptr [ecx + 0x38]",
                                       "0051fcde d8613c                   fsub dword ptr [ecx + 0x3c]")
        self.assertIn("the AEROFOIL handler has 'fsub dword ptr [ecx + 0x3c]' at 0x0051fcde, the map says "
                      "'fsub dword ptr [ecx + 0x38]'", problems)
        self.assertTrue(any(problem.startswith("the AEROFOIL arithmetic leaves f32(") and "element + 0x08" in problem
                            for problem in problems), problems)

    def test_a_swapped_fsub_operand_order_is_refused(self):
        lines, exports = mutated_arithmetic("0051fcd5 d94148                   fld dword ptr [ecx + 0x48]",
                                            "0051fcd5 d94138                   fld dword ptr [ecx + 0x38]")
        text = "\n".join(f"{va:08x} 00 {line}" for va, line in lines)
        lines = asm_lines(text.replace("0051fcde 00 fsub dword ptr [ecx + 0x38]", "0051fcde 00 fsub dword ptr [ecx + 0x48]"))
        problems = body_aerofoil_arithmetic_problems(lines, exports)
        self.assertIn("the AEROFOIL handler has 'fld dword ptr [ecx + 0x38]' at 0x0051fcd5, the map says "
                      "'fld dword ptr [ecx + 0x48]'", problems)
        self.assertIn("the AEROFOIL handler has 'fsub dword ptr [ecx + 0x48]' at 0x0051fcde, the map says "
                      "'fsub dword ptr [ecx + 0x38]'", problems)
        # p1 - p2 instead of p2 - p1 changes the cross product's sign, and so what the names run leaves.
        self.assertTrue(any("element + 0x08" in problem and "(p1.x - p2.x)" in problem for problem in problems))
        # The same swap in the helper: v.y*u.z - u.y*v.z.
        problems = arithmetic_problems("0042b95c dee9                     fsubp st(1)",
                                       "0042b95c dee1                     fsubrp st(1)", "cross_product3.asm")
        self.assertIn("the cross product helper has 'fsubrp st(1)' at 0x0042b95c, the map says 'fsubp st(1)'", problems)
        self.assertIn("the AEROFOIL arithmetic has an instruction the machine does not execute at 0x0042b95c "
                      "(fsubrp st(1))", problems)

    def test_a_dropped_fabs_is_refused(self):
        problems = arithmetic_problems("0051fdb5 d9e1                     fabs", None)
        self.assertIn("the AEROFOIL handler's mapped step 0x0051fdb5 (fabs) is not in the export", problems)
        self.assertTrue(any(problem.startswith("the AEROFOIL arithmetic leaves") and "element + 0x04" in problem
                            for problem in problems), problems)

    def test_a_changed_stack_slot_is_refused(self):
        problems = arithmetic_problems("0051fdd3 d95dc8                   fstp dword ptr [ebp - 0x38]",
                                       "0051fdd3 d95dcc                   fstp dword ptr [ebp - 0x34]")
        self.assertIn("the AEROFOIL handler has 'fstp dword ptr [ebp - 0x34]' at 0x0051fdd3, the map says "
                      "'fstp dword ptr [ebp - 0x38]'", problems)
        self.assertIn("the AEROFOIL arithmetic writes the stack slot EBP - 0x34, which the map does not name at "
                      "0x0051fdd3 (fstp dword ptr [ebp - 0x34])", problems)
        # A named slot read before any write: the first length, loaded before the length helper has run.
        problems = arithmetic_problems("0051fcd5 d94148                   fld dword ptr [ecx + 0x48]",
                                       "0051fcd5 d945c0                   fld dword ptr [ebp - 0x40]")
        self.assertIn("the AEROFOIL arithmetic reads EBP - 0x40 before any write at 0x0051fcd5 "
                      "(fld dword ptr [ebp - 0x40])", problems)

    def test_an_extra_store_is_refused(self):
        problems = arithmetic_problems("0051fd95 d95dc0                   fstp dword ptr [ebp - 0x40]",
                                       "0051fd95 d9591c                   fstp dword ptr [ecx + 0x1c]")
        self.assertIn("the AEROFOIL arithmetic writes element + 0x1c, which is not a mapped store at 0x0051fd95 "
                      "(fstp dword ptr [ecx + 0x1c])", problems)
        problems = arithmetic_problems("0042b97b c7400c00000000           mov dword ptr [eax + 0xc], 0",
                                       "0042b97b c7401000000000           mov dword ptr [eax + 0x10], 0",
                                       "cross_product3.asm")
        self.assertIn("the AEROFOIL arithmetic writes element + 0x18, which is not a mapped store at 0x0042b97b "
                      "(mov dword ptr [eax + 0x10], 0)", problems)

    def test_evidence_must_cover_every_step_and_nothing_else(self):
        lines = load_body_loader_lines()
        evidence = [site for site in load_field_evidence() if site["va"] != 0x0051fdb5]
        self.assertEqual(body_aerofoil_arithmetic_problems(lines, AEROFOIL_EXPORTS, evidence),
                         ["the AEROFOIL handler's step 0x0051fdb5 (fabs) is not byte-checked"])
        evidence = [dict(site, bytes="d9") if site["va"] == 0x0042b6b6 else site for site in load_field_evidence()]
        self.assertEqual(body_aerofoil_arithmetic_problems(lines, AEROFOIL_EXPORTS, evidence),
                         ["the normalize helper's byte-checked step 0x0042b6b6 has 1 bytes, its instruction 2"])
        evidence = load_field_evidence() + [{"va": 0x0042b951, "bytes": "42", "claim": "stray"}]
        self.assertEqual(body_aerofoil_arithmetic_problems(lines, AEROFOIL_EXPORTS, evidence),
                         ["byte-checked site 0x0042b951 in the cross product helper is not a BODY_AEROFOIL_ARITHMETIC "
                          "step"])

    def test_a_drifted_map_is_refused(self):
        lines = load_body_loader_lines()
        arithmetic = copy.deepcopy(BODY_AEROFOIL_ARITHMETIC)
        arithmetic["slots"]["spread_first"] = -0x34
        self.assertIn("the AEROFOIL handler has 'fstp dword ptr [ebp - 0x38]' at 0x0051fdd3, the map says "
                      "'fstp dword ptr [ebp - 0x34]'", body_aerofoil_arithmetic_problems(lines, AEROFOIL_EXPORTS,
                                                                                         arithmetic=arithmetic))
        arithmetic = copy.deepcopy(BODY_AEROFOIL_ARITHMETIC)
        arithmetic["steps"].append(("0x0051fcd8", "fabs", ()))
        self.assertIn("the AEROFOIL handler's step 0x0051fcd8 is one of BODY_AEROFOIL_ELEMENT's :POSITION or link "
                      "sites", body_aerofoil_arithmetic_problems(lines, AEROFOIL_EXPORTS, arithmetic=arithmetic))
        arithmetic["steps"].append(("0x0051fcd5", "fabs", ()))
        self.assertEqual(body_aerofoil_arithmetic_problems(lines, AEROFOIL_EXPORTS, arithmetic=arithmetic),
                         ["BODY_AEROFOIL_ARITHMETIC does not render: 0x0051fcd5 is mapped twice"])


class X87ArithmeticTests(unittest.TestCase):
    """The rational x87 model against Python's IEEE double (53 bits) and float32 through a double (24 bits)."""

    def test_operations_round_like_ieee_hardware(self):
        import random
        import struct
        rng = random.Random(172)
        x53, x24 = X87Arithmetic(53), X87Arithmetic(24)

        def f32(value):
            return struct.unpack("<f", struct.pack("<f", value))[0]

        for _ in range(3000):
            a, b = (f32(rng.uniform(-1, 1) * 2.0 ** rng.randint(-60, 60)) for _ in range(2))
            ea, eb = (x53.load(text_database.float32_bits(value)) for value in (a, b))
            for operation, native in ((x53.add, a + b), (x53.subtract, a - b), (x53.multiply, a * b),
                                      (x53.divide, a / b)):
                self.assertEqual(operation(ea, eb)[0], Fraction(native))
            self.assertEqual(x53.sqrt((Fraction(abs(a)), False))[0], Fraction(math.sqrt(abs(a))))
            # A float32 operation through a double is rounded once more to float32: the 24-bit result.
            for operation, native in ((x24.add, a + b), (x24.multiply, a * b), (x24.divide, a / b)):
                self.assertEqual(operation(ea, eb)[0], Fraction(f32(native)))
            self.assertEqual(x24.sqrt((Fraction(abs(a)), False))[0], Fraction(f32(math.sqrt(abs(a)))))
        self.assertEqual(x53.raised, set())
        # 64 bits: sqrt(2) and 1/3 to 64 significant bits, ties to even.
        x64 = X87Arithmetic(64)
        self.assertEqual(x64.sqrt((Fraction(2), False))[0], Fraction(0xb504f333f9de6484, 1 << 63))
        self.assertEqual(x64.divide(x64.one(), (Fraction(3), False))[0], Fraction(0xaaaaaaaaaaaaaaab, 1 << 65))

    def test_signed_zeros_and_conditions(self):
        x = X87Arithmetic(64)
        zero, minus_zero, one = x.load(0), x.load(0x80000000), x.load(0x3f800000)
        self.assertEqual(x.store(x.subtract(minus_zero, zero)), 0x80000000)
        self.assertEqual(x.store(x.subtract(one, one)), 0)
        self.assertEqual(x.store(x.multiply(zero, x.load(0xbf800000))), 0x80000000)
        self.assertEqual(x.store(x.sqrt(minus_zero)), 0x80000000)
        self.assertEqual(x.store(x.absolute(minus_zero)), 0)
        self.assertEqual(x.raised, set())
        self.assertEqual(x.divide(one, zero), (None, False))
        self.assertEqual(x.raised, {"zero divide"})
        self.assertEqual(x.divide(zero, zero), (None, False))
        self.assertEqual(x.sqrt((Fraction(-1), False)), (None, False))
        self.assertEqual(x.raised, {"zero divide", "invalid operation"})
        x = X87Arithmetic(24)
        self.assertEqual(x.load(1), (Fraction(1, 1 << 149), False))
        self.assertEqual(x.raised, {"denormal operand"})
        x = X87Arithmetic(24)
        self.assertEqual(x.store((Fraction(3, 1 << 128), False)), 0x00600000)
        self.assertEqual(x.raised, {"underflow"})
        self.assertIsNone(x.store((Fraction(1 << 128), False)))
        self.assertEqual(x.raised, {"underflow", "overflow"})


def random_blocks(rng, count):
    """Seeded random :POSITION blocks of every kind the tests need: ordinary, wide-exponent, subnormal-adjacent,
    large-exponent and near-tie numbers, and degenerate blocks."""
    def number(kind):
        if kind == "small":
            return text_database.float32_bits(rng.uniform(-3, 3))
        if kind == "wide":
            return text_database.float32_bits(rng.uniform(-1, 1) * 2.0 ** rng.randint(-60, 60))
        if kind == "subnormal":
            return text_database.float32_bits(rng.uniform(-1, 1) * 2.0 ** rng.randint(-149, -120))
        if kind == "large":
            return text_database.float32_bits(rng.uniform(-1, 1) * 2.0 ** rng.randint(100, 127))
        return rng.choice([0, 0x80000000, 0x3f800000, 0x3f800001, 0x3f7fffff, 0xbf800000, 0x00800000, 0x007fffff])

    blocks = []
    for _ in range(count):
        kind = rng.choice(["small", "small", "wide", "subnormal", "large", "tie"])
        block = [tuple(number(kind) for _ in range(3)) for _ in range(4)]
        if rng.random() < 0.05:
            block[1] = block[0]
        if rng.random() < 0.05:
            block[3] = block[0]
        blocks.append(block)
    return blocks


class DeriveBodyAerofoilTests(unittest.TestCase):
    def test_the_demo_block(self):
        runs = run_all(DEMO_BLOCK)
        self.assertEqual({offset: bits for offset, (bits, _) in runs[24].items()}, DEMO_AT_24)
        for precision in (53, 64):
            self.assertEqual({offset: bits for offset, (bits, _) in runs[precision].items()}, DEMO_AT_53)
        for precision, run in runs.items():
            self.assertEqual(run, derive_body_aerofoil(DEMO_BLOCK, precision))
            self.assertTrue(all(not conditions for _, conditions in run.values()))

    def test_the_routine_and_the_derivation_agree_on_random_blocks(self):
        # The committed instructions, run, against the planning read, computed: bit for bit and condition for
        # condition, at every precision control, on 250 seeded random blocks (which already reach every condition and
        # differ by precision on about 200 of them).
        import random
        rng = random.Random(172)
        conditions, differ = Counter(), 0
        lines = load_body_loader_lines()
        for block in random_blocks(rng, 250):
            runs = run_all(block, lines)
            for precision, run in runs.items():
                self.assertEqual(run, derive_body_aerofoil(block, precision), (block, precision))
                conditions.update(run[0x04][1])
            differ += len({tuple(bits for bits, _ in run.values()) for run in runs.values()}) > 1
        # The random blocks reach every condition and every kind of precision dependence.
        self.assertEqual(set(conditions), {"denormal operand", "zero divide", "overflow", "underflow"})
        self.assertGreater(differ, 100)

    def test_precision_control_changes_stored_values(self):
        # Unlike the DIMENSIONS helper's sums of two float32 values, the AEROFOIL arithmetic multiplies, divides and
        # takes square roots: the stored float32 can depend on whether the x87 rounds to 24, 53 or 64 bits. The demo
        # block's + 0x0c and + 0x10 differ in their last bit at 24 bits; bodies.json gives each precision's value.
        derived = body_aerofoil_derived(DEMO_BLOCK)
        self.assertEqual(derived["0x04"], {"value": text_database.float32_value(0x400053c7), "bits": "0x400053c7",
                                           "same_at_precisions": [24, 53, 64]})
        self.assertEqual(derived["0x10"], {"by_precision": {
            "24": {"value": text_database.float32_value(0x3e441b4c), "bits": "0x3e441b4c"},
            "53": {"value": text_database.float32_value(0x3e441b4b), "bits": "0x3e441b4b"},
            "64": {"value": text_database.float32_value(0x3e441b4b), "bits": "0x3e441b4b"}}})
        self.assertEqual(derived["0x14"], {"stored": 0})
        # At 24 bits 1 / sqrt(1.0) * 1.0 is 1.0, but 1 / sqrt(2.89) * 1.7 rounds below 1.0: + 0x10 is 0.99999994
        # there and 1.0 at 53 and 64 bits.
        block = bits((1.0, 0.0, 0.0), (2.0, 0.0, 0.0), (2.0, 3.0, 0.0), (1.0, 1.7, 0.0))
        runs = run_all(block)
        self.assertEqual([runs[precision][0x10][0] for precision in X87_PRECISIONS],
                         [0x3f7fffff, 0x3f800000, 0x3f800000])
        self.assertEqual([runs[precision][0x04][0] for precision in X87_PRECISIONS],
                         [0x40336145, 0x40336147, 0x40336147])

    def test_a_degenerate_block_is_not_established(self):
        # p2 = p1: normalize gets a zero vector and divides 1 by 0. Whether that traps depends on the exception masks,
        # so nothing the handler stores after it is established, + 0x04 included.
        for block in (bits((0.5, 0.1, 1.0), (0.5, 0.1, 1.0), (0.5, 0.3, 1.0), (0.4, 0.4, 1.0)),
                      bits((0.5, 0.1, 1.0), (0.6, 0.2, 1.0), (0.5, 0.3, 1.0), (0.5, 0.1, 1.0))):
            runs = run_all(block)
            for precision, run in runs.items():
                self.assertEqual(run, derive_body_aerofoil(block, precision))
                self.assertEqual(run[0x08], (None, frozenset({"zero divide"})))
                self.assertEqual(run[0x14], (0, frozenset({"zero divide"})))
            derived = body_aerofoil_derived(block)
            for offset in ("0x04", "0x08", "0x0c", "0x10", "0x14"):
                self.assertEqual(derived[offset], {
                    "status": "not established", "raised": {"24": ["zero divide"], "53": ["zero divide"],
                                                            "64": ["zero divide"]},
                    "reason": "the x87 raises zero divide before this store; whether it traps depends on the "
                              "exception masks at load time, which are not established"})
        text = ":TYPE FLAT\n:AEROFOIL\n:TYPE ROOF\n" + ":POSITION 0.5 0.1 1.0\n" * 2 + ":POSITION 0.5 0.3 1.0\n" * 2
        records = parse_bodies(text + ":END\n", TAGS)
        resolved = resolve_body_aerofoils(records)
        self.assertEqual(resolved["FLAT"]["elements"][0]["stores"][1]["status"], "not established")
        self.assertEqual(check_body_aerofoil_derived(records, resolved), (1, 0))

    def test_equal_first_numbers(self):
        # Every first number 0.5: u = (0, 0.1, 0) and v = (0, 0.3, 0) normalize to (0, 1, 0), so the cross product is
        # +0.0; the first spread is 0, so + 0x04 is about (0.3 + 0.1) / 2 * sqrt(0 + 0.1 * 0.1) = 0.02.
        block = bits((0.5, 0.1, 1.0), (0.5, 0.2, 1.0), (0.5, 0.3, 1.0), (0.5, 0.4, 1.0))
        runs = run_all(block)
        for precision, run in runs.items():
            self.assertEqual(run, derive_body_aerofoil(block, precision))
            self.assertEqual({offset: bits for offset, (bits, _) in run.items()},
                             {0x04: 0x3ca3d70b if precision == 24 else 0x3ca3d70a, 0x08: 0, 0x0C: 0, 0x10: 0, 0x14: 0})

    def test_negative_and_negative_zero_coordinates(self):
        block = bits((-0.0, 0.0, -2.0), (-1.0, -0.0, -2.0), (-1.0, 0.5, -1.0), (-0.0, 0.5, -1.0))
        runs = run_all(block)
        for precision, run in runs.items():
            self.assertEqual(run, derive_body_aerofoil(block, precision))
            # u = (-1 - -0, -0 - 0, -2 - -2) = (-1, -0, +0) and v = (-0 - -0, 0.5, 1) = (+0, 0.5, 1); normalized,
            # u.y*v.z - v.y*u.z = -0 - +0 = -0.0, u.z*v.x - v.z*u.x = +0 - -0.894 and u.x*v.y - v.x*u.y = -0.447 - -0.
            self.assertEqual({offset: bits for offset, (bits, _) in run.items()},
                             {0x04: 0x3f8f1bbd, 0x08: 0x80000000, 0x0C: 0x3f64f92e, 0x10: 0xbee4f92e, 0x14: 0})
        # -0.0 written in the file keeps its sign in the exact path too.
        block = {"declarations": [{"values": ["ROOF"]}, *({"values": [-0.0, -1.0, 2.0], "written": ["-0.0", "-1", "2"]}
                                                           for _ in range(4))]}
        self.assertEqual(body_aerofoil_positions(block, exact=True), body_aerofoil_positions(block))
        self.assertEqual(body_aerofoil_positions(block)[0][0], 0x80000000)

    def test_derived_values_come_from_the_written_decimals(self):
        # 1.0000000596046448 lies just above the midpoint between 1.0 and the next float32, but its nearest double is
        # the midpoint, so going through a double first would round it to 1.0 (ties to even). bodies.json's derived
        # values and check_body_aerofoil_derived() must take the same float32: the one nearest the written decimal.
        text = (":TYPE ROOT\n:AEROFOIL\n:TYPE FRONT_SPOILER\n:POSITION 0 0 0\n:POSITION 1.0000000596046448 0 0\n"
                ":POSITION 1.0000000596046448 1 0\n:POSITION 0 1 0\n:END\n")
        records = parse_bodies(text, TAGS)
        resolved = resolve_body_aerofoils(records)
        stores = {store["offset"]: store for store in resolved["ROOT"]["elements"][0]["stores"]}
        self.assertEqual(stores["0x04"]["bits"], "0x3f800001")
        self.assertEqual(check_body_aerofoil_derived(records, resolved), (1, 0))

    def test_copied_elements_carry_their_source_values(self):
        text = (":TYPE ROOT\n" + aerofoil_block("FRONT_SPOILER") + aerofoil_block("REAR_SPOILER", 0.5, 0.6, 0.9, 0.7)
                + ":TYPE CHILD\n:INHERIT_TYPE ROOT\n:TYPE GRANDCHILD\n:INHERIT_TYPE CHILD\n:END\n")
        records = parse_bodies(text, TAGS)
        resolved = resolve_body_aerofoils(records)
        own = {element["line"]: element for element in resolved["ROOT"]["loader_order"]}
        self.assertNotEqual(own[2]["derived"], own[8]["derived"])
        for name, depth in (("CHILD", 2), ("GRANDCHILD", 3)):
            for element in resolved[name]["loader_order"]:
                self.assertEqual(len(element["path"]), depth)
                self.assertEqual(element["derived"], own[element["line"]]["derived"])
        self.assertEqual(check_body_aerofoil_derived(records, resolved), (2, 4))
        tampered = copy.deepcopy(resolved)
        entry = tampered["GRANDCHILD"]["loader_order"][0]
        entry["derived"] = [dict(entry["derived"][0], bits="0x3f800000"), *entry["derived"][1:]]
        with self.assertRaisesRegex(ValueError, "Body AEROFOIL list entry of GRANDCHILD from ROOT line 8 does not "
                                                "carry its source block's derived values"):
            check_body_aerofoil_derived(records, tampered)
        tampered = copy.deepcopy(resolved)
        tampered["ROOT"]["elements"][0]["stores"][5]["stored"] = 1
        with self.assertRaisesRegex(ValueError, r"Body AEROFOIL \+ 0x14 of ROOT line 2 disagrees with the routine run "
                                                "at 24 bits"):
            check_body_aerofoil_derived(records, tampered)

    def test_the_demo_shaped_file(self):
        records = parse_bodies(body_file(), TAGS)
        resolved = resolve_body_aerofoils(records)
        self.assertEqual(check_body_aerofoil_derived(records, resolved), text_database.BODY_DEMO_AEROFOIL_DERIVED)


SETUP_VALID = """// banner
:CAR_TYPE BASE

:RELAXATION_LENGTH 0.75
:GEARING_ARRAY 2
\t-1, -5.00
\t0, 2.70
:BRAKE_PAD_FRICTION 0.5, 0.5
:MASS BALLAST, 100.00, 0.00, 0.4, 1.0
/ stray words
:CAR_TYPE CHILD
:INHERIT_TYPE BASE
:BRAKE_PAD_FRICTION 0.6,0.7
:GEARING_ARRAY 0
:END
"""


def parse_setup_text(text):
    return parse_setups(text.replace("\n", "\r\n").encode("ascii"), TAGS)


class ParseSetupTests(unittest.TestCase):
    def test_records_keep_file_order_lines_written_values_and_gearing_rows(self):
        base, child = parse_setup_text(SETUP_VALID)
        self.assertEqual((base["type"], base["line"], child["type"], child["line"]), ("BASE", 2, "CHILD", 11))
        self.assertEqual(list(base["fields"]), ["RELAXATION_LENGTH", "GEARING_ARRAY", "BRAKE_PAD_FRICTION", "MASS"])
        self.assertEqual(base["fields"]["RELAXATION_LENGTH"], {"line": 4, "values": [0.75], "written": ["0.75"]})
        gearing = base["fields"]["GEARING_ARRAY"]
        self.assertEqual((gearing["line"], gearing["values"], gearing["written"]), (5, [2], ["2"]))
        self.assertEqual(gearing["rows"], [{"line": 6, "values": [-1, -5.0], "written": ["-1,", "-5.00"]},
                                           {"line": 7, "values": [0, 2.7], "written": ["0,", "2.70"]}])
        self.assertEqual(base["fields"]["MASS"]["values"], ["BALLAST", 100.0, 0.0, 0.4, 1.0])
        self.assertEqual(base["untagged"], [{"line": 10, "tokens": ["/", "stray", "words"]}])
        self.assertEqual(child["fields"]["INHERIT_TYPE"], {"line": 12, "values": ["BASE"]})
        self.assertEqual(child["fields"]["BRAKE_PAD_FRICTION"]["values"], [0.6, 0.7])
        self.assertEqual(child["fields"]["GEARING_ARRAY"]["rows"], [])

    def test_reject_malformed_input(self):
        cases = {
            "unknown tag": (SETUP_VALID.replace(":BRAKE_PAD_FRICTION 0.5, 0.5", ":NOT_A_TAG 1"), "unknown tag 'NOT_A_TAG'"),
            "undispatched": (SETUP_VALID.replace(":RELAXATION_LENGTH 0.75", ":CAPACITY 0.75"),
                             ":CAPACITY is not a tag the setup loader dispatches"),
            "duplicate tag": (SETUP_VALID.replace(":RELAXATION_LENGTH 0.75", ":RELAXATION_LENGTH 0.75\n:RELAXATION_LENGTH 1"),
                              "duplicate tag 'RELAXATION_LENGTH' in record 'BASE'"),
            "duplicate record": (SETUP_VALID.replace(":CAR_TYPE CHILD", ":CAR_TYPE BASE"), "duplicate record name 'BASE'"),
            "too few values": (SETUP_VALID.replace("0.5, 0.5", "0.5"), ":BRAKE_PAD_FRICTION needs exactly 2 numbers"),
            "too many values": (SETUP_VALID.replace(":RELAXATION_LENGTH 0.75", ":RELAXATION_LENGTH 0.75, 1"),
                                ":RELAXATION_LENGTH needs exactly 1 number,"),
            "no comma": (SETUP_VALID.replace("0.5, 0.5", "0.5 0.5"), "values must be single tokens separated by commas"),
            "empty value": (SETUP_VALID.replace("0.5, 0.5", "0.5,, 0.5"), "values must be single tokens separated"),
            "MASS word": (SETUP_VALID.replace("BALLAST,", "1.0,"), ":MASS needs exactly 1 word and 4 numbers"),
            "not a number": (SETUP_VALID.replace("0.75", "fast"), "unparsable number 'fast'"),
            "too few rows": (SETUP_VALID.replace("\t0, 2.70\n", ""), ":GEARING_ARRAY on line 5 has 1 rows, its count says 2"),
            "row beyond the count": (SETUP_VALID.replace("\t0, 2.70\n", "\t0, 2.70\n\t1, 5.84\n"),
                                     "row beyond the count 2 of the :GEARING_ARRAY on line 5"),
            "row shape": (SETUP_VALID.replace("\t0, 2.70", "\t0.5, 2.70"), ":GEARING_ARRAY row needs an integer and a number"),
            "count": (SETUP_VALID.replace(":GEARING_ARRAY 2", ":GEARING_ARRAY 2.0"), "needs a row count from 0 to 255"),
            "count too big": (SETUP_VALID.replace(":GEARING_ARRAY 0", ":GEARING_ARRAY 256"), "needs a row count from 0 to 255"),
            "unterminated": (SETUP_VALID.replace(":END\n", ""), "missing :END"),
            "truncated block": (SETUP_VALID.replace(":GEARING_ARRAY 0\n:END\n", ":GEARING_ARRAY 3\n\t0, 1.0\n"),
                                "file ends inside the :GEARING_ARRAY rows from line 14"),
            "after END": (SETUP_VALID + ":CAR_TYPE LATE\n", "content after :END on line 15"),
            "before first record": (":RELAXATION_LENGTH 0.75\n" + SETUP_VALID, "content before the first :CAR_TYPE"),
            "untagged line": (SETUP_VALID.replace("/ stray words", "stray words"), "line does not start with a :TAG"),
            "stray naming a tag": (SETUP_VALID.replace("/ stray words", "/ MASS words"), "line does not start with a :TAG"),
            "forward inherit": (SETUP_VALID.replace(":INHERIT_TYPE BASE", ":INHERIT_TYPE LATER"),
                                "inherits 'LATER', which is not an earlier record"),
            "self inherit": (SETUP_VALID.replace(":INHERIT_TYPE BASE", ":INHERIT_TYPE CHILD"),
                             "inherits 'CHILD', which is not an earlier record"),
            "long name": (SETUP_VALID.replace("CHILD", "C" * 20), "does not fit char[20]"),
            "two names": (SETUP_VALID.replace(":CAR_TYPE CHILD", ":CAR_TYPE CHILD TWO"), ":CAR_TYPE needs exactly one name"),
        }
        for name, (text, message) in cases.items():
            with self.subTest(name), self.assertRaisesRegex(TextDatabaseError, re.escape(message)):
                parse_setup_text(text)

    def test_the_demo_shape_parses(self):
        records = parse_setups(setup_file().encode("ascii"), TAGS)
        self.assertEqual(len(records), 55)
        self.assertEqual(unmapped_setup_tags(records), {})
        stores = drifted(SETUP_FIELD_STORES, ("RELAXATION_LENGTH",), None)
        self.assertEqual(unmapped_setup_tags(records, stores), {"RELAXATION_LENGTH": ("SETUP0", 16)})


class EffectiveSetupFieldsTests(unittest.TestCase):
    def test_inheriting_records_take_byte_checked_fields_from_the_parent(self):
        base, child = parse_setup_text(SETUP_VALID)
        fields = effective_setup_fields([base, child])
        self.assertEqual(list(fields), ["CHILD"])
        entry = fields["CHILD"]
        self.assertEqual(entry["fields"]["BRAKE_PAD_FRICTION"]["status"], "declared")
        self.assertEqual(entry["fields"]["BRAKE_PAD_FRICTION"]["source_line"], 13)
        self.assertEqual(entry["fields"]["RELAXATION_LENGTH"]["status"], "inherited")
        self.assertEqual(entry["fields"]["RELAXATION_LENGTH"]["source"], "BASE")
        self.assertEqual(entry["fields"]["WHEEL_SPACING"]["status"], ZERO_FILLED)
        self.assertEqual(set(entry["fields"]), set(SETUP_FIELD_STORES))
        self.assertNotIn("GEARING_ARRAY", entry["fields"])
        self.assertNotIn("MASS", entry["fields"])
        self.assertEqual(entry["unresolved"], [])
        self.assertNotIn("unmapped", entry)
        gearing = {item["offset"]: item for item in entry["handler_fields"]["GEARING_ARRAY"]}
        self.assertEqual((gearing["0x14"]["status"], gearing["0x14"]["value"], gearing["0x14"]["source_line"]),
                         ("declared", 0, 14))
        self.assertEqual((gearing["0x1c"]["status"], gearing["0x1c"]["source"], gearing["0x1c"]["source_line"],
                          gearing["0x1c"]["bits"]), ("inherited", "BASE", 6, "0xc0a00000"))
        self.assertEqual((gearing["0x20"]["status"], gearing["0x20"]["bits"], gearing["0x20"]["path"]),
                         ("inherited", "0x402ccccd", ["CHILD", "BASE"]))
        self.assertEqual([gearing[f"0x{0x24 + 4 * n:x}"]["status"] for n in range(8)], [ZERO_FILLED] * 8)
        self.assertEqual({item["status"] for item in entry["handler_fields"]["SUSPENSION_NATURAL_LENGTH"]},
                         {ZERO_FILLED})
        self.assertEqual([item["field"] for item in entry["handler_fields"]["GEARING_ARRAY"]],
                         ["gearing_array_count_low_byte", *SETUP_GEARING_SLOTS["fields"]])

    def test_aerofoil_angles_and_mass_resolve(self):
        records = parse_setup_text(SETUP_VALID.replace(":GEARING_ARRAY 0\n", ":MASS BALLAST, 1, 2, 3, 4\n"
                                                                             ":AEROFOIL_ANGLES 0.1, 0.2\n"))
        entry = effective_setup_fields(records)["CHILD"]
        self.assertEqual(entry["unresolved"], [])
        self.assertEqual(set(entry["handler_fields"]),
                         {"GEARING_ARRAY", "SUSPENSION_NATURAL_LENGTH", "MASS", "AEROFOIL_ANGLES"})
        aerofoil = [(item["offset"], item["field"], item["status"], item["bits"])
                    for item in entry["handler_fields"]["AEROFOIL_ANGLES"]]
        self.assertEqual(aerofoil, [("0x58", "aerofoil_angles_58", "declared", "0x3dcccccd"),
                                    ("0x5c", "aerofoil_angles_5c", "declared", "0x3e4ccccd")])
        mass = [(item["offset"], item["status"], item["bits"]) for item in entry["handler_fields"]["MASS"]]
        self.assertEqual(mass, [("0x114", "declared", "0x00000001"), ("0x118", "declared", "0x40000000"),
                                ("0x11c", "declared", "0x40400000"), ("0x120", "declared", "0x40800000"),
                                ("0x124", "declared", "0x00000000"), ("0x128", "declared", "0x3f800000")])
        check_effective_setup_handlers(records, effective_setup_fields(records))

    def test_mass_is_inherited_along_the_path_or_zero_filled(self):
        text = SETUP_VALID.replace(":END\n", ":CAR_TYPE GRANDCHILD\n:INHERIT_TYPE CHILD\n:CAR_TYPE OTHER\n"
                                             ":CAR_TYPE BARE\n:INHERIT_TYPE OTHER\n:END\n")
        records = parse_setup_text(text)
        fields = effective_setup_fields(records)
        grandchild = fields["GRANDCHILD"]["handler_fields"]["MASS"]
        self.assertEqual({(item["status"], item["source"], item["source_line"]) for item in grandchild},
                         {("inherited", "BASE", 9)})
        self.assertEqual(grandchild[0]["path"], ["GRANDCHILD", "CHILD", "BASE"])
        self.assertEqual([(item["field"], item["value"]) for item in grandchild],
                         [("mass_word_index", 1), ("mass_value_2", 0.0), ("mass_value_3", 0.4000000059604645),
                          ("mass_value_4", 1.0), ("mass_zero", 0), ("mass_value_1", 100.0)])
        self.assertEqual({item["status"] for item in fields["BARE"]["handler_fields"]["MASS"]}, {ZERO_FILLED})
        check_effective_setup_handlers(records, fields)

    def test_a_mass_declaration_before_inherit_type_is_overwritten(self):
        text = SETUP_VALID.replace(":CAR_TYPE CHILD\n:INHERIT_TYPE BASE\n",
                                   ":CAR_TYPE CHILD\n:MASS WHEEL, 9, 9, 9, 9\n:INHERIT_TYPE BASE\n")
        records = parse_setup_text(text)
        entry = effective_setup_fields(records)["CHILD"]
        self.assertEqual(entry["overwritten"], [{"tag": "MASS", "line": 12, "values": ["WHEEL", 9.0, 9.0, 9.0, 9.0]}])
        self.assertEqual({item["source"] for item in entry["handler_fields"]["MASS"]}, {"BASE"})

    def test_a_handler_declaration_after_inherit_type_keeps_the_parents_other_slots(self):
        text = SETUP_VALID.replace(":GEARING_ARRAY 0\n", ":GEARING_ARRAY 1\n\t3, 9.5\n:SUSPENSION_NATURAL_LENGTH 0.5, 4\n")
        text = text.replace(":MASS BALLAST", ":SUSPENSION_NATURAL_LENGTH 0.8, 3\n:MASS BALLAST")
        records = parse_setup_text(text)
        fields = effective_setup_fields(records)
        entry = fields["CHILD"]
        gearing = {item["offset"]: item for item in entry["handler_fields"]["GEARING_ARRAY"]}
        self.assertEqual((gearing["0x14"]["status"], gearing["0x14"]["value"]), ("declared", 1))
        self.assertEqual([gearing[offset]["status"] for offset in ("0x1c", "0x20", "0x2c", "0x30")],
                         ["inherited", "inherited", "declared", ZERO_FILLED])
        self.assertEqual(gearing["0x2c"]["bits"], "0x41180000")
        suspension = [(item["status"], item["bits"]) for item in entry["handler_fields"]["SUSPENSION_NATURAL_LENGTH"]]
        self.assertEqual(suspension, [("declared", "0x3f000000"), ("declared", "0x40800000"),
                                      ("declared", "0x40000000"), ("declared", "0x3e800000")])
        check_effective_setup_handlers(records, fields)
        self.assertEqual({name: entry["handler_fields"] for name, entry in fields.items()},
                         setup_handler_fields_by_recursion(records))

    def test_a_handler_declaration_before_inherit_type_is_overwritten(self):
        text = SETUP_VALID.replace(":CAR_TYPE CHILD\n:INHERIT_TYPE BASE\n",
                                   ":CAR_TYPE CHILD\n:SUSPENSION_NATURAL_LENGTH 0.5, 4\n:INHERIT_TYPE BASE\n")
        records = parse_setup_text(text)
        fields = effective_setup_fields(records)
        entry = fields["CHILD"]
        self.assertEqual(entry["overwritten"], [{"tag": "SUSPENSION_NATURAL_LENGTH", "line": 12, "values": [0.5, 4.0]}])
        self.assertEqual({item["status"] for item in entry["handler_fields"]["SUSPENSION_NATURAL_LENGTH"]},
                         {ZERO_FILLED})
        check_effective_setup_handlers(records, fields)

    def test_the_recursion_check_refuses_a_different_replay(self):
        records = parse_setup_text(SETUP_VALID)
        fields = effective_setup_fields(records)
        fields["CHILD"]["handler_fields"]["GEARING_ARRAY"][1]["status"] = "declared"
        with self.assertRaisesRegex(ValueError, "Setup handler fields disagree with the parent-first derivation: CHILD"):
            check_effective_setup_handlers(records, fields)


class SetupFloatReaderTests(unittest.TestCase):
    def test_the_reader_rounds_each_step_to_the_precision(self):
        # 0.65 is 6/10 + 5/100, each quotient and each sum rounded to the precision. At 24 bits that gives 0x3f266667;
        # at 53 and 64 bits the float32 nearest 0.65, 0x3f266666.
        self.assertEqual(text_database.float32_nearest(Fraction("0.65")), 0x3f266666)
        self.assertEqual(text_database.setup_float32_by_precision("0.65"),
                         {24: 0x3f266667, 53: 0x3f266666, 64: 0x3f266666})
        self.assertEqual(text_database.setup_float32_by_precision("-8.36"),
                         {24: 0xc105c290, 53: 0xc105c28f, 64: 0xc105c28f})

    def test_integers_and_signed_zeros(self):
        for token, bits in (("3", 0x40400000), ("100", 0x42c80000), ("-7", 0xc0e00000), ("0", 0), ("-0", 0x80000000),
                            ("-0.00", 0x80000000), ("5.", 0x40a00000), ("-.5", 0xbf000000)):
            with self.subTest(token=token):
                self.assertEqual(set(text_database.setup_float32_by_precision(token).values()), {bits})

    def test_the_fraction_divisor_is_a_32_bit_signed_dword(self):
        # ESI is multiplied by 10 with imul and loaded by fild as a signed dword: at the twelfth fraction digit it is
        # 10**12 mod 2**32 = 3567587328, which fild reads as -727379968, so this digit subtracts.
        self.assertEqual(set(text_database.setup_float32_by_precision("0.000000000001").values()), {0xb0bcf361})
        self.assertEqual(text_database.float32_nearest(Fraction(-1, 727379968)), 0xb0bcf361)

    def test_values_the_replay_does_not_model_are_refused(self):
        for token, message in (("+1.5", "not a value the ASCII float reader replay starts at"),
                               (".5", "not a value the ASCII float reader replay starts at"),
                               ("0." + "0" * 31 + "1", "more than 31 fraction digits"),
                               ("1" + "0" * 39, "beyond float32")):
            with self.subTest(token=token), self.assertRaisesRegex(ValueError, message):
                text_database.setup_float32(token, 64)

    def test_committed_export_and_evidence_agree_with_the_steps(self):
        self.assertEqual(text_database.setup_float32_problems(), [])
        lines = text_database.load_setup_ascii_float_steps()
        self.assertEqual(lines[0], (0x0042d430, "55", "push ebp"))
        self.assertIn((0x0042d51e, "d9ee", "fldz"), lines)

    def test_drifted_steps_constants_and_delimiters_are_reported(self):
        lines = [(va, "dc0d6cb85400", "fmul qword ptr [0x54b86c]") if va == 0x0042d49c else (va, raw, text)
                 for va, raw, text in text_database.load_setup_ascii_float_steps()]
        self.assertEqual(text_database.setup_float32_problems(lines),
                         ["ASCII float reader 0x0042d49c: the export has dc0d6cb85400 (fmul qword ptr [0x54b86c]), "
                          "not dc0d64b85400 (fmul qword ptr [0x54b864])"])
        evidence = [site for site in load_field_evidence() if site["va"] != 0x0054b864]
        self.assertEqual(text_database.setup_float32_problems(evidence=evidence),
                         ["ASCII float reader: no byte-checked data 0000000000002440 at 0x0054b864"])
        constants = {**text_database.SETUP_ASCII_FLOAT_CONSTANTS, "0x0054b864": "0000000000002240"}
        self.assertIn("ASCII float reader: its qwords are not 10.0 at 0x0054b864 and 9.0 at 0x0054b86c",
                      text_database.setup_float32_problems(constants=constants))
        delimiter = [(va, "cmp eax, 0x2f" if text == "cmp eax, 0x2e" else text)
                     for va, text in text_database.load_selected_lines("is_ascii_delimiter.asm")]
        self.assertEqual(text_database.setup_float32_problems(delimiter_lines=delimiter),
                         ["ASCII float reader: the delimiter test rejects [46]"])

    @unittest.skipIf(capstone is None, "needs capstone from scripts/requirements.txt")
    def test_each_step_is_what_capstone_decodes_from_its_bytes(self):
        decoder = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
        for va, raw, text in text_database.SETUP_ASCII_FLOAT_STEPS:
            with self.subTest(va=va):
                decoded = list(decoder.disasm(bytes.fromhex(raw), int(va, 16)))
                self.assertEqual(len(decoded), 1)
                self.assertEqual(f"{decoded[0].mnemonic} {decoded[0].op_str}".strip(), text)
        data = {va: raw for va, raw, _ in DATA_EVIDENCE}
        self.assertEqual({f"0x{va:08x}": raw for va, raw in data.items() if 0x0054b864 <= va <= 0x0054b86c},
                         text_database.SETUP_ASCII_FLOAT_CONSTANTS)

    def test_setup_bits_keeps_one_value_only_when_every_precision_agrees(self):
        self.assertEqual(text_database.setup_bits({24: 0x3f800000, 53: 0x3f800000, 64: 0x3f800000}),
                         {"bits": "0x3f800000", "value": 1.0})
        self.assertEqual(text_database.setup_bits({24: 0x3f800001, 53: 0x3f800000, 64: None}),
                         {"bits": None, "value": None,
                          "by_precision": {"24": {"bits": "0x3f800001", "value": 1.0000001192092896},
                                           "53": {"bits": "0x3f800000", "value": 1.0},
                                           "64": {"bits": None, "value": None}}})


def gearing_field(count, indices, line=10):
    """A GEARING_ARRAY field as parse_setups() keeps it, with `count` and one row per index (number 1.5 + index)."""
    return {"line": line, "values": [count], "written": [str(count)],
            "rows": [{"line": line + 1 + n, "values": [index, 1.5 + index], "written": [f"{index},", f"{1.5 + index}"]}
                     for n, index in enumerate(indices)]}


class SetupGearingTests(unittest.TestCase):
    def test_each_row_writes_the_slot_its_index_plus_one_selects(self):
        writes = setup_gearing_writes(gearing_field(3, [-1, 0, 8]))
        self.assertEqual(writes["count_low_byte"], {"offset": "0x14", "value": 3, "fits": True})
        self.assertEqual([(row["index"], row["slot"], row["offset"], row["in_slots"]) for row in writes["rows"]],
                         [(-1, 0, "0x1c", True), (0, 1, "0x20", True), (8, 9, "0x40", True)])
        self.assertEqual([row["bits"] for row in writes["rows"]], ["0x3f000000", "0x3fc00000", "0x41180000"])
        self.assertEqual(writes["outside_slots"], [])

    def test_a_row_outside_the_ten_copied_slots_is_reported(self):
        writes = setup_gearing_writes(gearing_field(3, [9, -2, 0]))
        self.assertEqual([(row["offset"], row["in_slots"]) for row in writes["rows"]],
                         [("0x44", False), ("0x18", False), ("0x20", True)])
        self.assertEqual(writes["outside_slots"], [11, 12])
        records = [{"type": "BASE", "line": 1, "fields": {"GEARING_ARRAY": gearing_field(3, [9, -2, 0], 2)},
                    "untagged": []}]
        values = setup_handler_values(records)["BASE"]["GEARING_ARRAY"]
        self.assertEqual(values["written_slots"], ["0x20"])
        self.assertEqual(len(values["zero_slots"]), 9)

    def test_a_count_over_255_keeps_only_its_low_byte(self):
        writes = setup_gearing_writes(gearing_field(300, [n % 9 for n in range(300)]))
        self.assertEqual(writes["count_low_byte"], {"offset": "0x14", "value": 44, "fits": False})
        self.assertEqual(len(writes["rows"]), 300)

    def test_a_later_row_with_the_same_index_replaces_the_earlier_one(self):
        writes = setup_gearing_writes(gearing_field(2, [4, 4]))
        self.assertEqual(writes["rows"][0]["overwritten_by"], 12)
        self.assertNotIn("overwritten_by", writes["rows"][1])
        records = [{"type": "BASE", "line": 1, "fields": {"GEARING_ARRAY": gearing_field(2, [4, 4], 2)},
                    "untagged": []}]
        self.assertEqual(setup_handler_values(records)["BASE"]["GEARING_ARRAY"]["written_slots"], ["0x30"])

    def test_a_negative_zero_row_keeps_its_sign(self):
        field = gearing_field(2, [0, 1])
        field["rows"][0]["written"] = ["0,", "-0.0"]
        field["rows"][1]["written"] = ["1,", "0.0"]
        self.assertEqual([row["bits"] for row in setup_gearing_writes(field)["rows"]], ["0x80000000", "0x00000000"])

    def test_rows_must_number_the_count(self):
        with self.assertRaisesRegex(ValueError, "has 1 rows, its count says 2"):
            setup_gearing_writes(gearing_field(2, [0]))

    def test_a_row_read_differently_at_24_bits_is_not_established(self):
        field = gearing_field(2, [0, 1])
        field["rows"][0]["written"] = ["0,", "0.65"]
        writes = setup_gearing_writes(field)
        self.assertFalse(writes["established"])
        self.assertEqual((writes["rows"][0]["bits"], writes["rows"][0]["value"]), (None, None))
        self.assertEqual({precision: entry["bits"] for precision, entry in writes["rows"][0]["by_precision"].items()},
                         {"24": "0x3f266667", "53": "0x3f266666", "64": "0x3f266666"})
        self.assertEqual((writes["rows"][1]["bits"], "by_precision" in writes["rows"][1]), ("0x40200000", False))
        self.assertTrue(setup_gearing_writes(gearing_field(2, [0, 1]))["established"])

    def test_slot_fields_are_named_for_their_row_index(self):
        self.assertEqual(SETUP_GEARING_SLOTS["fields"][:3], ["gearing_array_slot_index_m1", "gearing_array_slot_index_0",
                                                             "gearing_array_slot_index_1"])
        self.assertEqual(len(SETUP_GEARING_SLOTS["fields"]), SETUP_GEARING_SLOTS["count"])


SUSPENSION = SETUP_MAPPED_HANDLERS["SUSPENSION_NATURAL_LENGTH"]


def suspension_field(first, second, line=7):
    return {"line": line, "values": [float(first), float(second)], "written": [f"{first},", f"{second}"]}


class SetupSuspensionTests(unittest.TestCase):
    def test_de_f1_decodes_as_fdivrp_and_de_f9_as_fdivp(self):
        self.assertEqual(decode_setup_x87("def1"), ("fdivrp", 1, "fdivrp st(1)"))
        self.assertEqual(decode_setup_x87("def9"), ("fdivp", 1, "fdivp st(1)"))
        self.assertEqual(decode_setup_x87("d9c9"), ("fxch", 1, "fxch st(1)"))
        self.assertEqual(decode_setup_x87("d997a4000000"), ("fst", 0xa4, "fst dword ptr [edi + 0xa4]"))
        self.assertEqual(decode_setup_x87("d99fb0000000"), ("fstp", 0xb0, "fstp dword ptr [edi + 0xb0]"))
        self.assertIsNone(decode_setup_x87("dec9"))

    def test_the_steps_store_the_mapped_expressions(self):
        stores, problems = run_setup_x87(SUSPENSION["steps"], X87SetupNames(), ["first", "second"])
        self.assertEqual(problems, [])
        self.assertEqual({f"0x{offset:x}": value for offset, value in stores.items()}, SUSPENSION["values"])
        self.assertEqual(SUSPENSION["values"], {"0xa0": "first", "0xa4": "second", "0xac": "f32(1 / first)",
                                                "0xb0": "f32(1 / second)"})

    def test_worked_example_by_hand(self):
        # first = 0.8 reads as float32 0x3f4ccccd = 13421773 / 2**24 = 0.800000011920928955078125, so 1 / first =
        # 1.2499999813735485...; the float32 neighbours of 1.25 are 2**-23 (1.19e-7) apart, so it rounds to 1.25,
        # 0x3fa00000. second = 3.0 (0x40400000), and 1 / 3 rounds to 0x3eaaaaab (0.3333333432674408).
        writes = setup_suspension_writes(suspension_field("0.8", "3"))
        self.assertTrue(writes["established"])
        self.assertEqual([read["bits"] for read in writes["reads"]], ["0x3f4ccccd", "0x40400000"])
        self.assertEqual([(store["offset"], store["field"], store["bits"]) for store in writes["stores"]],
                         [("0xa0", "suspension_natural_length_first", "0x3f4ccccd"),
                          ("0xa4", "suspension_natural_length_second", "0x40400000"),
                          ("0xac", "suspension_natural_length_reciprocal_first", "0x3fa00000"),
                          ("0xb0", "suspension_natural_length_reciprocal_second", "0x3eaaaaab")])
        self.assertEqual(writes["stores"][3]["value"], 0.3333333432674408)

    def test_each_precision_control_gives_the_same_bits(self):
        for precision in X87_PRECISIONS:
            with self.subTest(precision=precision):
                stores, problems = run_setup_x87(SUSPENSION["steps"], X87Arithmetic(precision),
                                                 [0x3f4ccccd, 0x40400000])
                self.assertEqual((problems, stores), ([], {0xa0: 0x3f4ccccd, 0xa4: 0x40400000, 0xac: 0x3fa00000,
                                                           0xb0: 0x3eaaaaab}))

    def test_the_operand_order_comes_from_the_bytes(self):
        steps = [(va, "def9", "fdivp st(1)") if raw == "def1" else (va, raw, text)
                 for va, raw, text in SUSPENSION["steps"]]
        stores, problems = run_setup_x87(steps, X87SetupNames(), ["first", "second"])
        self.assertEqual(problems, [])
        self.assertEqual((stores[0xac], stores[0xb0]), ("f32(first / 1)", "f32(second / 1)"))
        steps = [(va, "def9", text) if raw == "def1" else (va, raw, text) for va, raw, text in SUSPENSION["steps"]]
        problems = run_setup_x87(steps, X87SetupNames(), ["first", "second"])[1]
        self.assertEqual(problems, ["0x0052427a: def9 decodes to 'fdivp st(1)', not 'fdivrp st(1)'"])

    def test_replay_problems_are_reported(self):
        self.assertIn("calls the float reader more often", run_setup_x87(SUSPENSION["steps"], X87SetupNames(),
                                                                         ["first"])[1][0])
        steps = [step for step in SUSPENSION["steps"] if step[0] != "0x00524290"]
        self.assertEqual(run_setup_x87(steps, X87SetupNames(), ["first", "second"])[1],
                         ["the x87 stack holds 1 values at the end"])
        steps = [step for step in SUSPENSION["steps"] if step[0] != "0x00524267"]
        self.assertIn("reads record + 0xa0 before the handler writes it",
                      run_setup_x87(steps, X87SetupNames(), ["first", "second"])[1][0])

    def test_a_negative_zero_value_is_stored_with_its_sign(self):
        writes = setup_suspension_writes(suspension_field("-0.00", "2"))
        self.assertEqual(writes["reads"][0]["bits"], "0x80000000")
        self.assertEqual(writes["by_precision"]["53"]["0xa0"], "0x80000000")
        self.assertEqual(writes["raised"], ["zero divide"])

    def test_a_zero_value_leaves_its_reciprocal_unestablished(self):
        writes = setup_suspension_writes(suspension_field("0", "2"))
        self.assertFalse(writes["established"])
        self.assertEqual(writes["raised"], ["zero divide"])
        self.assertEqual([store["bits"] for store in writes["stores"]], [None] * 4)
        self.assertEqual(writes["by_precision"]["24"], {"0xa0": "0x00000000", "0xa4": "0x40000000", "0xac": None,
                                                        "0xb0": "0x3f000000"})

    def test_a_value_read_differently_at_24_bits_makes_its_stores_precision_dependent(self):
        # The float reader returns 0x3f266667 for 0.65 at 24 bits and 0x3f266666 at 53 and 64, so the replay runs on
        # different inputs: + 0xa0 and its reciprocal + 0xac differ by precision, while + 0xa4 and + 0xb0 (from 3)
        # are the same at all three.
        writes = setup_suspension_writes(suspension_field("0.65", "3"))
        self.assertFalse(writes["established"])
        self.assertEqual(writes["raised"], [])
        self.assertEqual((writes["reads"][0]["bits"], writes["reads"][0]["by_precision"]["24"]["bits"],
                          writes["reads"][0]["by_precision"]["53"]["bits"]), (None, "0x3f266667", "0x3f266666"))
        self.assertEqual([store["bits"] for store in writes["stores"]], [None, "0x40400000", None, "0x3eaaaaab"])
        self.assertEqual({precision: (entry["bits"]) for precision, entry in writes["stores"][2]["by_precision"].items()},
                         {"24": "0x3fc4ec4e", "53": "0x3fc4ec4f", "64": "0x3fc4ec4f"})
        self.assertEqual(writes["by_precision"]["24"], {"0xa0": "0x3f266667", "0xa4": "0x40400000",
                                                        "0xac": "0x3fc4ec4e", "0xb0": "0x3eaaaaab"})
        self.assertNotIn("by_precision", writes["stores"][1])


MASS = SETUP_MAPPED_HANDLERS["MASS"]


def mass_field(written, line=9):
    """A MASS field as parse_setups() keeps it, from its comma-separated values as written."""
    tokens = [f"{token}," for token in written[:-1]] + [written[-1]]
    return {"line": line, "values": [written[0], *(float(token) for token in written[1:])], "written": tokens}


def mass_stores(writes):
    return [(store["offset"], store["field"], store["source"], store["bits"], store["value"])
            for store in writes["stores"]]


class SetupMassTests(unittest.TestCase):
    def test_moves_decode_from_their_bytes(self):
        self.assertEqual(decode_setup_move("bb08000000"), ("set", ("ebx", 8), "mov ebx, 8"))
        self.assertEqual(decode_setup_move("ba38315900"), ("set", ("edx", 0x593138), "mov edx, 0x593138"))
        self.assertEqual(decode_setup_move("d95ddc"), ("fstp", ("ebp", -0x24), "fstp dword ptr [ebp - 0x24]"))
        self.assertEqual(decode_setup_move("8b45dc"), ("reload", -0x24, "mov eax, dword ptr [ebp - 0x24]"))
        self.assertEqual(decode_setup_move("898718010000"), ("store", 0x118, "mov dword ptr [edi + 0x118], eax"))
        self.assertEqual(decode_setup_move("c7872401000000000000"),
                         ("constant", (0x124, 0), "mov dword ptr [edi + 0x124], 0"))
        self.assertIsNone(decode_setup_move("d955dc"))  # fst, not fstp
        self.assertIsNone(decode_setup_move("898f18010000"))  # stores ECX

    def test_the_steps_store_the_mapped_sources_through_the_mapped_slots(self):
        stores, spills, problems = run_setup_moves(MASS["steps"], MASS["names"], MASS["enum_table"])
        self.assertEqual(problems, [])
        self.assertEqual({f"0x{offset:x}": name for offset, name in sorted(stores.items())},
                         {"0x114": "word_index", "0x118": "second", "0x11c": "third", "0x120": "fourth",
                          "0x124": "zero", "0x128": "first"})
        self.assertEqual({write["offset"]: write["source"] for write in MASS["record_writes"].values()},
                         {f"0x{offset:x}": name for offset, name in stores.items()})
        self.assertEqual(spills, MASS["spills"])
        self.assertEqual([step[0] for step in MASS["steps"]][::len(MASS["steps"]) - 1], ["0x00524412", "0x00524479"])

    def test_the_replay_follows_the_bytes_not_the_map(self):
        # Swapping the two reloads' slots sends the third number to + 0x118 and the second to + 0x11c.
        swap = {"0x00524451": ("8b45e0", "mov eax, dword ptr [ebp - 0x20]"),
                "0x00524464": ("8b45dc", "mov eax, dword ptr [ebp - 0x24]")}
        steps = [(va, *swap[va]) if va in swap else (va, raw, text) for va, raw, text in MASS["steps"]]
        stores, _, problems = run_setup_moves(steps, MASS["names"], MASS["enum_table"])
        self.assertEqual((problems, stores[0x118], stores[0x11c]), ([], "third", "second"))
        steps = [(va, "8b45e0", text) if va == "0x00524451" else (va, raw, text) for va, raw, text in MASS["steps"]]
        self.assertEqual(run_setup_moves(steps, MASS["names"], MASS["enum_table"])[2],
                         ["0x00524451: 8b45e0 decodes to 'mov eax, dword ptr [ebp - 0x20]', not "
                          "'mov eax, dword ptr [ebp - 0x24]'"])

    def test_replay_problems_are_reported(self):
        table = {**MASS["enum_table"], "entries": 7}
        self.assertIn("without EBX = 7", run_setup_moves(MASS["steps"], MASS["names"], table)[2][0])
        steps = [step for step in MASS["steps"] if step[0] != "0x0052443f"]
        self.assertIn("reloads the stack slot ebp - 0x24 before it is written",
                      run_setup_moves(steps, MASS["names"], MASS["enum_table"])[2][0])
        steps = [step for step in MASS["steps"] if step[0] != "0x00524429"]
        self.assertIn("call float without the reader in EAX",
                      run_setup_moves(steps, MASS["names"], MASS["enum_table"])[2][0])
        self.assertEqual(run_setup_moves(MASS["steps"], [*MASS["names"], "fifth"], MASS["enum_table"])[2],
                         ["1 values are never read"])

    def test_distinct_numbers_land_first_at_0x128(self):
        writes = setup_mass_writes(mass_field(["BALLAST", "1.5", "2.5", "3.5", "4.5"]))
        self.assertTrue(writes["established"])
        self.assertEqual(writes["word"], {"written": "BALLAST", "listed": True, "index": 1, "entry": "BALLAST",
                                          "entry_va": "0x005519d0"})
        self.assertEqual([read["bits"] for read in writes["reads"]],
                         ["0x3fc00000", "0x40200000", "0x40600000", "0x40900000"])
        self.assertEqual(mass_stores(writes), [
            ("0x114", "mass_word_index", "word_index", "0x00000001", 1),
            ("0x118", "mass_value_2", "second", "0x40200000", 2.5),
            ("0x11c", "mass_value_3", "third", "0x40600000", 3.5),
            ("0x120", "mass_value_4", "fourth", "0x40900000", 4.5),
            ("0x124", "mass_zero", "zero", "0x00000000", 0),
            ("0x128", "mass_value_1", "first", "0x3fc00000", 1.5)])

    def test_a_lowercase_word_matches_ignoring_case(self):
        writes = setup_mass_writes(mass_field(["wheel", "0.3", "-0.0", "0", "2"]))
        self.assertEqual(writes["word"], {"written": "wheel", "listed": True, "index": 7, "entry": "WHEEL",
                                          "entry_va": "0x00551a0c"})
        self.assertEqual([store["bits"] for store in writes["stores"]],
                         ["0x00000007", "0x80000000", "0x00000000", "0x40000000", "0x00000000", "0x3e99999a"])

    def test_a_number_read_differently_at_24_bits_leaves_its_store_precision_dependent(self):
        writes = setup_mass_writes(mass_field(["BALLAST", "0.45", "1", "2", "3"]))
        self.assertFalse(writes["established"])
        self.assertEqual([store["bits"] for store in writes["stores"]],
                         ["0x00000001", "0x3f800000", "0x40000000", "0x40400000", "0x00000000", None])
        self.assertEqual({precision: entry["bits"] for precision, entry in writes["stores"][5]["by_precision"].items()},
                         {"24": "0x3ee66667", "53": "0x3ee66666", "64": "0x3ee66666"})
        records = parse_setup_text(SETUP_VALID.replace(":MASS BALLAST, 100.00,", ":MASS BALLAST, 0.45,"))
        child = {item["offset"]: item for item in effective_setup_fields(records)["CHILD"]["handler_fields"]["MASS"]}
        self.assertEqual((child["0x128"]["status"], child["0x128"]["bits"], child["0x128"]["by_precision"]["24"]),
                         ("inherited", None, {"bits": "0x3ee66667", "value": 0.45000001788139343}))
        self.assertNotIn("by_precision", child["0x118"])
        check_effective_setup_handlers(records, effective_setup_fields(records))

    def test_an_unlisted_word_is_left_unresolved_not_stored_as_the_entry_count(self):
        writes = setup_mass_writes(mass_field(["NOSE", "1", "2", "3", "4"]))
        self.assertFalse(writes["established"])
        self.assertEqual(writes["word"], {"written": "NOSE", "listed": False})
        self.assertEqual({(store["bits"], store["value"]) for store in writes["stores"]}, {(None, None)})
        self.assertNotIn(8, [store["value"] for store in writes["stores"]])
        records = parse_setup_text(SETUP_VALID.replace("BALLAST", "NOSE"))
        child = effective_setup_fields(records)["CHILD"]["handler_fields"]["MASS"]
        self.assertEqual({(item["status"], item["bits"], item["value"]) for item in child}, {("inherited", None, None)})

    def test_the_word_table_is_body_mass_kinds(self):
        self.assertEqual((int(MASS["enum_table"]["va"], 16), MASS["enum_table"]["entries"]),
                         (int(BODY_MASS_KINDS["table"], 16), len(BODY_MASS_KINDS["words"])))


def setup_loader_dispatch(lines, tag_id):
    return follow_dispatch(lines, tag_id, int(SETUP_DISPATCH["head"], 16), int(SETUP_DISPATCH["next_tag"], 16),
                           int(SETUP_DISPATCH["default"], 16))


def setup_handler_problems_for(lines, handlers):
    return setup_dispatch_problems(lines, load_tag_ids(), handlers=handlers)


AEROFOIL_FLAT = ((0, 0, 0), (0, 0, 1), (1, 0, 1), (1, 0, 0))


def aerofoil_flat_block(word):
    """An AEROFOIL block whose derived + 0x0c is exactly 1.0 (0x3f800000) at every precision, so 0x005142d0 reads
    f32(f32(asin(1)) - 0x3fc90fdb) = -0.0 and the product is -0.0."""
    return ":AEROFOIL\n:TYPE " + word + "\n" + "".join(":POSITION %s %s %s\n" % point for point in AEROFOIL_FLAT)


AEROFOIL_BODIES = (":TYPE B\n" + aerofoil_flat_block("FRONT_SPOILER") + aerofoil_flat_block("ROOF")
                   + ":TYPE C\n" + aerofoil_flat_block("FRONT_SPOILER") + aerofoil_flat_block("REAR_SPOILER")
                   + ":TYPE e\n" + aerofoil_flat_block("REAR_SPOILER") + aerofoil_flat_block("FRONT_SPOILER")
                   + ":END\n")
AEROFOIL_SETUPS = (":CAR_TYPE B\n:AEROFOIL_ANGLES -1.0, -8.4\n:CAR_TYPE C\n:AEROFOIL_ANGLES -1.0000001, 1.0\n"
                   ":CAR_TYPE D\n:AEROFOIL_ANGLES 2, 3\n:CAR_TYPE E\n:INHERIT_TYPE B\n:END\n")


class SetupAerofoilTests(unittest.TestCase):
    def angles(self, setups=AEROFOIL_SETUPS, bodies=AEROFOIL_BODIES):
        return text_database.setup_aerofoil_angles(parse_setup_text(setups), parse_bodies(bodies, TAGS))

    def kinds(self, angles, name, event=0):
        return {kind["kind"]: kind for kind in angles[name]["events"][event]["kinds"]}

    def test_committed_disassembly_and_evidence_agree_with_the_maps(self):
        self.assertEqual(text_database.setup_aerofoil_helper_problems(), [])
        self.assertEqual(text_database.setup_aerofoil_tail_problems(load_setup_copy_lines()), [])
        self.assertEqual(text_database.setup_aerofoil_evidence_problems(load_field_evidence()), [])
        self.assertEqual(SETUP_DISPATCH_ONLY, {})
        entry = SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"]
        self.assertEqual((entry["steps"][0][0], entry["steps"][-1]), ("0x00524559", ("0x00524651", "e938fbffff",
                                                                                     "jmp next_tag")))

    def test_each_step_is_what_capstone_decodes_from_its_bytes(self):
        import capstone
        decoder = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
        entry = SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"]
        programs = [(entry, entry["steps"]), (text_database.SETUP_AEROFOIL_TAIL, text_database.SETUP_AEROFOIL_TAIL["steps"])]
        programs += [({}, helper["steps"]) for helper in text_database.SETUP_AEROFOIL_HELPERS.values()]
        count = 0
        for owner, steps in programs:
            for va, raw, text in steps:
                with self.subTest(va=va):
                    decoded = list(decoder.disasm(bytes.fromhex(raw), int(va, 16)))
                    self.assertEqual(len(decoded), 1)
                    written = f"{decoded[0].mnemonic} {decoded[0].op_str}".strip()
                    self.assertEqual(written, text_database.setup_step_text(owner, text, 0x0052418e))
                    count += 1
        self.assertEqual(count, 76 + 77 + sum(len(helper["steps"])
                                              for helper in text_database.SETUP_AEROFOIL_HELPERS.values()))

    def test_the_read_and_the_write_back(self):
        for precision in X87_PRECISIONS:
            read = text_database.setup_aerofoil_read(0x3f800000, precision)
            self.assertEqual((read["clamped"], read["asin"], read["slot"]), (0x3f800000, 0x3fc90fdb, 0x80000000))
            # Above 1.0 clamps to 1.0; below -1.0, -inf and NaN to -1.0; +inf, as a signed integer above 0x3f800000,
            # to 1.0.
            for y, clamped in ((0x40000000, 0x3f800000), (0xc0000000, 0xbf800000), (0xff800000, 0xbf800000),
                               (0x7fc00000, 0xbf800000), (0x7f800000, 0x3f800000), (0x3f000000, 0x3f000000)):
                self.assertEqual(text_database.setup_aerofoil_read(y, precision)["clamped"], clamped, hex(y))
            # asin(-1) = -pi/2: the slot is f32(-pi/2 - pi/2), -3.1415927.
            self.assertEqual(text_database.setup_aerofoil_read(0xbf800000, precision)["slot"], 0xc0490fdb)
            written = text_database.setup_aerofoil_written_y(0, precision)
            self.assertEqual((written["angle"], written["y"]), (0x3fc90fdb, 0x3f800000))
        # 0.5 + 2^-25 is the midpoint between 0x3f000000 and 0x3f000001: the interval holds the boundary.
        self.assertIsNone(text_database.aerofoil_float32_within(Fraction(1, 2) + Fraction(1, 1 << 25)))
        self.assertEqual(text_database.aerofoil_float32_within(Fraction(1, 3)), 0x3eaaaaab)

    def test_a_difference_of_exactly_1_prints_nothing_and_just_above_prints_its_message(self):
        angles = self.angles()
        exact = self.kinds(angles, "B")[1]
        self.assertEqual((exact["read"]["bits"], exact["product"]["bits"], exact["over_one"], exact["warning"]),
                         ("0x80000000", "0x80000000", False, None))
        above = self.kinds(angles, "C")[1]
        self.assertEqual((above["product"]["bits"], above["over_one"]), ("0x80000000", True))
        self.assertEqual(above["warning"], {"format": "0x005820bc", "argument": "body + 1 (its name)"})
        self.assertEqual(self.kinds(angles, "C")[8]["over_one"], False)
        # The set still runs: f32(-1 * 0.017453292) + pi/2, whose fsin is stored at + 0x0c.
        self.assertEqual((exact["argument"]["bits"], exact["set_found"], exact["angle"]["bits"],
                          exact["y_after"]["bits"]), ("0xbc8efa35", True, "0x3fc6d3f2", "0x3f7ff605"))
        self.assertEqual(above["argument"]["bits"], "0xbc8efa36")

    def test_a_body_without_the_kinds_element(self):
        angles = self.angles()
        self.assertEqual([(item["position"], item["word"]) for item in angles["B"]["list"]],
                         [(0, "ROOF"), (1, "FRONT_SPOILER")])
        missing = self.kinds(angles, "B")[8]
        # 0x005142d0 leaves the slot as kind 1's fst left it (-0.0); |-0.0 - -8.4| is over 1.
        self.assertEqual((missing["element"], missing["slot_before"]["bits"], missing["over_one"]),
                         (None, "0x80000000", True))
        self.assertEqual(missing["warning"], {"format": "0x00582128", "argument": "body + 1 (its name)"})
        self.assertEqual((missing["set_found"], missing["missing"]),
                         (False, {"format": "0x00582104", "word": "REAR_SPOILER", "entry": "0x00593178"}))
        self.assertNotIn("y_after", missing)
        self.assertEqual(angles["B"]["assumes"], [text_database.SETUP_AEROFOIL_ASSUMES])

    def test_the_first_read_of_an_empty_slot_is_not_established(self):
        angles = self.angles(":CAR_TYPE B\n:AEROFOIL_ANGLES 1, 2\n:END\n",
                             ":TYPE B\n" + aerofoil_flat_block("REAR_SPOILER") + ":END\n")
        first = self.kinds(angles, "B")[1]
        self.assertEqual((first["element"], first["slot_before"], first["over_one"]), (None, None, None))
        self.assertEqual(first["warning_branch"], "not established: the compare's operands are not known")
        summary = text_database.setup_aerofoil_summary(angles)
        self.assertEqual((summary["unknown_branches"], summary["missing"]), (1, [("B", 2, 1)]))

    def test_a_setup_with_no_body(self):
        angles = self.angles()
        self.assertEqual((angles["D"]["body"], angles["D"]["list"], angles["D"]["assumes"]), (None, None, []))
        event = angles["D"]["events"][0]
        self.assertEqual(event["status"], text_database.SETUP_AEROFOIL_NO_BODY)
        self.assertNotIn("kinds", event)
        self.assertEqual([store["bits"] for store in event["stores"]], ["0x40000000", "0x40400000"])

    def test_an_inheriting_setup_writes_its_own_body_with_its_parents_values(self):
        angles = self.angles()
        # The body lookup ignores the case of A-Z: setup E matches body e.
        self.assertEqual(angles["E"]["body"], {"name": "e", "line": 27})
        event = angles["E"]["events"][0]
        self.assertEqual((event["inherit_type"], event["parent"], event["ends"]), (8, "B", "exit"))
        self.assertEqual({offset: item["bits"] for offset, item in event["record"].items()},
                         {"0x58": "0xbf800000", "0x5c": "0xc1066666"})
        kinds = self.kinds(angles, "E")
        self.assertEqual((kinds[1]["element"]["source"], kinds[1]["over_one"], kinds[1]["y_after"]["bits"]),
                         ("e", False, "0x3f7ff605"))
        self.assertEqual((kinds[8]["element"]["line"], kinds[8]["over_one"], kinds[8]["set_found"],
                          kinds[8]["y_after"]["bits"]), (28, True, True, "0x3f7d40f4"))
        # A parent with no AEROFOIL_ANGLES leaves zeros in + 0x58 and + 0x5c, and the tail still runs on them.
        angles = self.angles(":CAR_TYPE A\n:CAR_TYPE E\n:INHERIT_TYPE A\n:END\n")
        event = angles["E"]["events"][0]
        self.assertEqual({offset: item["bits"] for offset, item in event["record"].items()},
                         {"0x58": "0x00000000", "0x5c": "0x00000000"})
        self.assertEqual([kind["over_one"] for kind in event["kinds"]], [False, False])
        self.assertNotIn("A", angles)
        # With no body the tail jumps to its no-body branch.
        angles = self.angles(":CAR_TYPE A\n:AEROFOIL_ANGLES 1, 2\n:CAR_TYPE X\n:INHERIT_TYPE A\n:END\n")
        self.assertEqual((angles["X"]["events"][0]["ends"], angles["X"]["events"][0]["kinds"]), ("no_body", []))

    def test_a_value_read_differently_at_24_bits_is_replayed_per_precision(self):
        # The float reader returns 0xc105c290 for -8.36 at 24 bits and 0xc105c28f at 53 and 64; each precision's
        # replay stores its own read, the copy's tail takes it from the parent at that precision, and the argument
        # 0x00514140 is handed differs too.
        angles = self.angles(":CAR_TYPE B\n:AEROFOIL_ANGLES -1.0, -8.36\n:CAR_TYPE E\n:INHERIT_TYPE B\n:END\n")
        declaration = angles["B"]["events"][0]
        self.assertEqual([read["bits"] for read in declaration["reads"]], ["0xbf800000", None])
        self.assertEqual({precision: entry["bits"] for precision, entry in declaration["stores"][1]["by_precision"].items()},
                         {"24": "0xc105c290", "53": "0xc105c28f", "64": "0xc105c28f"})
        record = angles["E"]["events"][0]["record"]
        self.assertEqual((record["0x58"]["bits"], record["0x5c"]["by_precision"]["24"]["bits"],
                          record["0x5c"]["by_precision"]["64"]["bits"]), ("0xbf800000", "0xc105c290", "0xc105c28f"))
        argument = self.kinds(angles, "E")[8]["argument"]["by_precision"]
        self.assertEqual({precision: entry["bits"] for precision, entry in argument.items()},
                         {"24": "0xbe15694f", "53": "0xbe15694e", "64": "0xbe15694e"})
        self.assertEqual(self.kinds(angles, "E")[1]["argument"]["bits"], "0xbc8efa35")

    def test_the_body_lookup_meets_the_bodies_in_reverse_file_order(self):
        # The body loader puts each record at the head of the list, so of two names that differ only in case the
        # lookup finds the later one.
        angles = self.angles(":CAR_TYPE C\n:AEROFOIL_ANGLES -1.0, -1.0\n:END\n",
                             ":TYPE C\n" + aerofoil_flat_block("FRONT_SPOILER") + ":TYPE c\n"
                             + aerofoil_flat_block("FRONT_SPOILER") + aerofoil_flat_block("REAR_SPOILER") + ":END\n")
        self.assertEqual(angles["C"]["body"]["name"], "c")
        self.assertTrue(self.kinds(angles, "C")[8]["set_found"])

    def test_a_sine_argument_beyond_three_quarters_pi_is_not_established(self):
        for value in ("12000", "1" + "0" * 30):
            with self.subTest(value=value):
                angles = self.angles(f":CAR_TYPE C\n:AEROFOIL_ANGLES {value}, 0\n:END\n")
                front = self.kinds(angles, "C")[1]
                self.assertTrue(front["set_found"])
                self.assertIsNone(front["y_after"])
        self.assertIsNone(text_database.setup_aerofoil_written_y(0x40000000, 64)["y"])
        with self.assertRaisesRegex(ValueError, r"aerofoil_sin\(\) takes \|x\| <= 3\*pi/4"):
            text_database.aerofoil_sin(Fraction(3))

    def test_a_body_carries_what_an_earlier_setup_wrote(self):
        angles = self.angles(":CAR_TYPE c\n:AEROFOIL_ANGLES -1.0, -1.0\n:CAR_TYPE X\n:INHERIT_TYPE c\n:END\n",
                             ":TYPE C\n" + aerofoil_flat_block("FRONT_SPOILER") + aerofoil_flat_block("REAR_SPOILER")
                             + ":TYPE X\n:INHERIT_TYPE C\n:END\n")
        first = self.kinds(angles, "c")[1]
        self.assertEqual((first["y"]["bits"], first["y_after"]["bits"]), ("0x3f800000", "0x3f7ff605"))
        # X's body has its own copy of C's elements (copy_body_record.asm), so the copy tail reads 1.0 again.
        self.assertEqual(self.kinds(angles, "X")[1]["y"]["bits"], "0x3f800000")

    def test_disagreements_are_reported(self):
        lines = load_setup_loader_lines()
        entry = SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"]
        drifted_entry = drifted(SETUP_MAPPED_HANDLERS, ("AEROFOIL_ANGLES", "kinds", 0, "warning"), "0x00582128")
        self.assertTrue(any("its run makes" in problem for problem in text_database.setup_aerofoil_handler_problems(
            lines, "AEROFOIL_ANGLES", drifted_entry["AEROFOIL_ANGLES"])))
        drifted_entry = drifted(SETUP_MAPPED_HANDLERS, ("AEROFOIL_ANGLES", "steps", 9),
                                ("0x00524578", "e853fdfeff", "call set"))
        self.assertIn("0x00524578: e853fdfeff calls 0x5142d0, not 'call set'",
                      " ".join(text_database.setup_aerofoil_handler_problems(lines, "AEROFOIL_ANGLES",
                                                                             drifted_entry["AEROFOIL_ANGLES"])))
        users = [(va, "fld dword ptr [ebp - 0x28]" if va == 0x00524172 else line) for va, line in lines]
        self.assertTrue(any("uses its out slot" in problem for problem in
                            text_database.setup_aerofoil_handler_problems(users, "AEROFOIL_ANGLES", entry)))
        tail = drifted(text_database.SETUP_AEROFOIL_TAIL, ("targets", "no_body"), "0x00524ab4")
        self.assertTrue(text_database.setup_aerofoil_tail_problems(load_setup_copy_lines(), tail))
        helpers = drifted(text_database.SETUP_AEROFOIL_HELPERS, ("set", "writes"),
                          text_database.SETUP_AEROFOIL_HELPERS["set"]["writes"][:-1])
        self.assertTrue(any("AEROFOIL set: it writes element" in problem
                            for problem in text_database.setup_aerofoil_helper_problems(helpers=helpers)))
        helpers = drifted(text_database.SETUP_AEROFOIL_HELPERS, ("get", "walk", "next"), 0x74)
        self.assertTrue(any("AEROFOIL get: its steps do not walk" in problem
                            for problem in text_database.setup_aerofoil_helper_problems(helpers=helpers)))
        exports = text_database.load_setup_aerofoil_exports()
        exports["get"] = exports["get"][:-1]
        self.assertIn("AEROFOIL get: its steps are not the instructions of get_body_aerofoil_value.asm",
                      text_database.setup_aerofoil_helper_problems(exports))
        for va in ("0x00582194", "0x005821cc", "0x0054b714", "0x00598018", "0x005820bc", "0x005249c3", "0x005142f5",
                   "0x0053b3e7", "0x00524acb"):
            with self.subTest(va=va):
                evidence = [site for site in load_field_evidence() if site["va"] != int(va, 16)]
                self.assertNotEqual(text_database.setup_aerofoil_evidence_problems(evidence), [])


class SetupDispatchTests(unittest.TestCase):
    """Follow the committed setup loader disassembly's compare tree; no game data needed."""

    def setUp(self):
        self.lines = load_setup_loader_lines()
        self.copy = load_setup_copy_lines()
        self.tags = load_tag_ids()

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_the_committed_exports_are_the_loader_and_copy_spans(self):
        self.assertEqual(self.lines[0][0], text_database.SETUP_LOADER_SPAN[0])
        self.assertLess(self.lines[-1][0], text_database.SETUP_LOADER_SPAN[1])
        self.assertEqual((self.copy[0][0], self.copy[-1][0] < SETUP_COPY["span"][1]), (SETUP_COPY["span"][0], True))

    def test_every_dispatched_tag_reaches_a_handler_and_every_other_the_default(self):
        handled = {*SETUP_FIELD_STORES, *SETUP_MAPPED_HANDLERS, *SETUP_DISPATCH_ONLY, "INHERIT_TYPE", "CAR_TYPE"}
        for tag, tag_id in self.tags.items():
            with self.subTest(tag=tag):
                reached = setup_loader_dispatch(self.lines, tag_id)[1]
                self.assertEqual(reached is not None, tag in handled)
        for tag, entry in {**SETUP_FIELD_STORES, **SETUP_MAPPED_HANDLERS, **SETUP_DISPATCH_ONLY}.items():
            self.assertEqual(self.tags[tag], entry["id"], tag)

    def test_each_mapped_handler_writes_exactly_its_mapped_offsets(self):
        for tag, entry in SETUP_FIELD_STORES.items():
            with self.subTest(tag=tag):
                reached = setup_loader_dispatch(self.lines, entry["id"])[1]
                written = {offset for _, _, offset in text_database.setup_writes(self.lines, reached).values()}
                self.assertEqual(written, {int(offset, 16) for offset in entry["offsets"]})

    def test_three_tags_have_no_compare_of_their_own(self):
        between = sorted(tag for tag, entry in SETUP_FIELD_STORES.items() if "between" in entry)
        self.assertEqual(between, ["SUSPENSION_INNER_TIE_SPACING", "SUSPENSION_MIN_EXTENSION",
                                   "SUSPENSION_OUTER_TIE_SPACING"])
        self.assertEqual([SETUP_FIELD_STORES[tag]["id"] for tag in between], [0x106, 0x109, 0x10c])

    def test_committed_disassembly_agrees_with_the_maps(self):
        self.assertEqual(setup_dispatch_problems(self.lines, self.tags), [])
        self.assertEqual(setup_copy_problems(self.copy), [])

    def test_dispatch_disagreements_are_reported(self):
        stores = drifted(SETUP_FIELD_STORES, ("RELAXATION_LENGTH", "offsets", "0x18", "sites"), ["0x005241e9"])
        self.assertReports("RELAXATION_LENGTH: its handler writes", setup_dispatch_problems(self.lines, self.tags, stores))
        stores = drifted(SETUP_FIELD_STORES, ("SUSPENSION_MIN_EXTENSION", "between", "above", "jump"), "0x005241f9")
        self.assertReports("SUSPENSION_MIN_EXTENSION: the jg at 0x005241f9 does not jump to its handler",
                           setup_dispatch_problems(self.lines, self.tags, stores))
        stores = drifted(SETUP_FIELD_STORES, ("RELAXATION_LENGTH",), None)
        problems = setup_dispatch_problems(self.lines, self.tags, stores)
        self.assertIn("registry tag RELAXATION_LENGTH (0xd6) reaches a setup loader handler but is not mapped", problems)
        self.assertReports("the setup loader writes the record at 0x005241e8", problems)
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("MASS", "reads", "float"), 3)
        self.assertReports("MASS: its handler calls the readers", setup_dispatch_problems(self.lines, self.tags,
                                                                                          handlers=handlers))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("AEROFOIL_ANGLES", "reads", "float"), 3)
        self.assertReports("AEROFOIL_ANGLES: its handler calls the readers",
                           setup_dispatch_problems(self.lines, self.tags, handlers=handlers))
        dispatch_only = {"AEROFOIL_ANGLES": {key: SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"][key]
                                             for key in ("id", "compare", "handler", "reads", "record_writes")}}
        handlers = {tag: entry for tag, entry in SETUP_MAPPED_HANDLERS.items() if tag != "AEROFOIL_ANGLES"}
        self.assertEqual(setup_dispatch_problems(self.lines, self.tags, handlers=handlers, dispatch_only=dispatch_only),
                         [])
        problems = setup_dispatch_problems(self.lines, {**self.tags, "CAPACITY": 0x1d},
                                           {**SETUP_FIELD_STORES, "CAPACITY": SETUP_FIELD_STORES["RELAXATION_LENGTH"]})
        self.assertIn("CAPACITY (0x1d) reaches the setup loader's default branch, not a handler", problems)

    def test_planted_writes_and_edi_setters_are_reported(self):
        default = int(SETUP_DISPATCH["default"], 16)
        lines = [(va, "mov dword ptr [edi + 0x30], eax" if va == default else line) for va, line in self.lines]
        self.assertReports(f"the setup loader writes the record at 0x{default:08x}", setup_dispatch_problems(lines, self.tags))
        lines = [(va, "mov edi, eax" if va == default else line) for va, line in self.lines]
        self.assertReports("the setup loader sets EDI at", setup_dispatch_problems(lines, self.tags))

    def test_mapped_handler_disagreements_are_reported(self):
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("GEARING_ARRAY", "steps", 8), ("0x005243c4", "8d4802", "lea ecx, [eax + 2]"))
        self.assertReports("GEARING_ARRAY: 0x005243c4 is 'lea ecx, [eax + 1]', not 'lea ecx, [eax + 2]'",
                           setup_dispatch_problems(self.lines, self.tags, handlers=handlers))
        steps = [step for step in SETUP_MAPPED_HANDLERS["GEARING_ARRAY"]["steps"] if step[0] != "0x005243c7"]
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("GEARING_ARRAY", "steps"), steps)
        self.assertReports("GEARING_ARRAY: step 0x005243c9 is not the instruction after 0x005243c4",
                           setup_dispatch_problems(self.lines, self.tags, handlers=handlers))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("SUSPENSION_NATURAL_LENGTH", "values", "0xac"), "f32(first / 1)")
        self.assertReports("SUSPENSION_NATURAL_LENGTH: its steps store",
                           setup_dispatch_problems(self.lines, self.tags, handlers=handlers))
        fxch = int("0x0052427c", 16)
        lines = [(va, "fxch st(2)" if va == fxch else line) for va, line in self.lines]
        self.assertReports("SUSPENSION_NATURAL_LENGTH: 0x0052427c is 'fxch st(2)', not 'fxch st(1)'",
                           setup_dispatch_problems(lines, self.tags))

    def test_mass_chain_disagreements_are_reported(self):
        # The committed disassembly with the + 0x118 and + 0x11c stores swapped.
        swap = {0x0052445e: "mov dword ptr [edi + 0x11c], eax", 0x0052446a: "mov dword ptr [edi + 0x118], eax"}
        lines = [(va, swap.get(va, line)) for va, line in self.lines]
        problems = setup_dispatch_problems(lines, self.tags)
        self.assertReports("MASS: 0x0052445e is 'mov dword ptr [edi + 0x11c], eax', not "
                           "'mov dword ptr [edi + 0x118], eax'", problems)
        self.assertReports("MASS: its handler writes the record at", problems)
        # The map with the same swap, bytes and text alike: the replay stores second at + 0x11c.
        steps = [(va, {"0x0052445e": "89871c010000", "0x0052446a": "898718010000"}.get(va, raw),
                  {"0x0052445e": swap[0x0052445e], "0x0052446a": swap[0x0052446a]}.get(va, text))
                 for va, raw, text in MASS["steps"]]
        problems = setup_handler_problems_for(self.lines, drifted(SETUP_MAPPED_HANDLERS, ("MASS", "steps"), steps))
        self.assertReports("MASS: its steps store", problems)
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("MASS", "record_writes", "0x00524432", "source"), "fourth")
        self.assertReports("MASS: its steps store", setup_handler_problems_for(self.lines, handlers))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("MASS", "spills", "third", "slot"), "-0x2c")
        self.assertReports("MASS: its steps spill", setup_handler_problems_for(self.lines, handlers))
        steps = [step for step in MASS["steps"] if step[0] != "0x00524454"]
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("MASS", "steps"), steps)
        self.assertReports("MASS: step 0x0052445e is not the instruction after 0x00524451",
                           setup_handler_problems_for(self.lines, handlers))

    def test_the_setup_reader_is_opened_with_type_0(self):
        self.assertEqual(setup_reader_type_problems(self.lines, "MASS", MASS["reader_type"]), [])
        planted = int("0x00524175", 16)
        lines = [(va, "mov ebx, 1" if va == planted else line) for va, line in self.lines]
        self.assertReports("MASS: EBX is written at ['0x524175'] between the reader type and the reader opening",
                           setup_dispatch_problems(lines, self.tags))
        lines = [(va, "xor ecx, ecx" if va == 0x00524168 else line) for va, line in self.lines]
        self.assertReports("MASS: the reader type at 0x00524168 is 'xor ecx, ecx'", setup_dispatch_problems(lines, self.tags))

    def test_copy_disagreements_are_reported(self):
        first = int(SETUP_COPY["blocks"]["0x44"]["sites"]["size"], 16)
        lines = [(va, "mov ecx, 8" if va == first else line) for va, line in self.copy]
        self.assertReports("Setup copy block + 0x44 size", setup_copy_problems(lines))
        tail = int(SETUP_COPY["tail"]["reload"], 16)
        lines = [(va, "mov edx, eax" if va == tail else line) for va, line in self.copy]
        self.assertReports("the setup copy writes EDX, the parent", setup_copy_problems(lines))
        copy = drifted(SETUP_COPY, ("blocks", "0x44"), None)
        problems = setup_copy_problems(self.copy, copy)
        self.assertReports("setup tag writes the copy misses", problems)


class SetupEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.evidence = load_field_evidence()
        self.tags = load_tag_ids()

    def assertReports(self, fragment, problems):
        self.assertTrue(any(fragment in problem for problem in problems), problems)

    def test_committed_evidence_agrees_with_the_maps(self):
        self.assertEqual(setup_evidence_problems(self.evidence, self.tags), [])

    def test_every_mapped_store_and_read_is_byte_checked(self):
        for tag, entry in SETUP_FIELD_STORES.items():
            for offset, store in entry["offsets"].items():
                for va in (store["read"], *store["sites"]):
                    with self.subTest(tag=tag, offset=offset, va=va):
                        evidence = [site for site in self.evidence if site["va"] != int(va, 16)]
                        self.assertNotEqual(setup_evidence_problems(evidence, self.tags), [])

    def test_missing_structure_sites_are_reported(self):
        for va in (SETUP_RECORD["type"]["compare"], SETUP_RECORD["end"]["compare"], SETUP_DISPATCH["push_tag"],
                   SETUP_COPY["call"], SETUP_COPY["tail"]["call"], SETUP_MAPPED_HANDLERS["MASS"]["compare"],
                   SETUP_MAPPED_HANDLERS["AEROFOIL_ANGLES"]["compare"], SETUP_RECORD["body"]["test"],
                   SETUP_RECORD["body"]["found"], SETUP_RECORD["body"]["message"]["site"], SETUP_RECORD["body"]["next"],
                   SETUP_MAPPED_HANDLERS["MASS"]["reader_type"]["type"], SETUP_MAPPED_HANDLERS["MASS"]["reader_type"]["call"],
                   *SETUP_MAPPED_HANDLERS["GEARING_ARRAY"]["record_writes"]):
            with self.subTest(va=va):
                evidence = [site for site in self.evidence if site["va"] != int(va, 16)]
                self.assertNotEqual(setup_evidence_problems(evidence, self.tags), [])
        data = [site for site in self.evidence if site["va"] != int(SETUP_DISPATCH["message"]["va"], 16)]
        self.assertReports("no byte-checked data", setup_evidence_problems(data, self.tags))

    def test_every_mapped_handler_step_and_preserved_register_is_byte_checked(self):
        sites = [va for entry in SETUP_MAPPED_HANDLERS.values() for va, _, _ in entry["steps"]]
        sites += [va for entry in SETUP_MAPPED_HANDLERS.values() for registers in entry.get("preserved", {}).values()
                  for register in registers.values() for va in (register["save"], *register["restore"])]
        self.assertEqual(len(sites), 67 + 76 + 8)
        for va in sites:
            with self.subTest(va=va):
                evidence = [site for site in self.evidence if site["va"] != int(va, 16)]
                self.assertNotEqual(setup_evidence_problems(evidence, self.tags), [])

    def test_mapped_handler_evidence_disagreements_are_reported(self):
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("SUSPENSION_NATURAL_LENGTH", "steps", 7),
                           ("0x0052427a", "def9", "fdivp st(1)"))
        self.assertReports("SUSPENSION_NATURAL_LENGTH step 0x0052427a: site 0x0052427a (def1) is not def9",
                           setup_evidence_problems(self.evidence, self.tags, handlers=handlers))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("GEARING_ARRAY", "slot", "bias"), 2)
        self.assertReports("GEARING_ARRAY slot: site 0x005243c4 (8d4801) is not 8d4802",
                           setup_evidence_problems(self.evidence, self.tags, handlers=handlers))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("GEARING_ARRAY", "steps", 13), ("0x005243d3", None, "jmp next_tag"))
        self.assertReports("GEARING_ARRAY step 0x005243d3: site 0x005243d3 (ebe2) is not jmp to 0x0052418e",
                           setup_evidence_problems(self.evidence, self.tags, handlers=handlers))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("GEARING_ARRAY", "preserved", "float", "ecx", "save"), "0x0042e685")
        self.assertReports("GEARING_ARRAY: the float reader saves ECX: site 0x0042e685 (52) is not 51",
                           setup_evidence_problems(self.evidence, self.tags, handlers=handlers))

    def test_mass_evidence_disagreements_are_reported(self):
        kinds = drifted(BODY_MASS_KINDS, ("words",), BODY_MASS_KINDS["words"][:7])
        self.assertReports("MASS enum table: 0x00593138 with 8 entries is not BODY_MASS_KINDS's 0x00593138 with 7",
                           setup_evidence_problems(self.evidence, self.tags, kinds=kinds))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("MASS", "steps", 3), ("0x0052441e", None, "call float"))
        self.assertReports("MASS step 0x0052441e: site 0x0052441e (e8fda3f0ff) is not e8",
                           setup_evidence_problems(self.evidence, self.tags, handlers=handlers))
        handlers = drifted(SETUP_MAPPED_HANDLERS, ("MASS", "reader_type", "type"), "0x00524175")
        self.assertReports("Setup reader type: site 0x00524175 (ba54205800) is not 31db",
                           setup_evidence_problems(self.evidence, self.tags, handlers=handlers))

    def test_tag_id_drift_is_reported(self):
        problems = setup_evidence_problems(self.evidence, {**self.tags, "RELAXATION_LENGTH": 0xd7})
        self.assertReports("RELAXATION_LENGTH: analysis/tags.json gives", problems)

    def test_an_unmapped_byte_checked_store_is_reported(self):
        stores = drifted(SETUP_FIELD_STORES, ("WHEEL_SPACING",), None)
        self.assertReports("is in no mapped tag", setup_evidence_problems(self.evidence, self.tags, stores))


class SetupLayoutTests(unittest.TestCase):
    def test_header_agrees_with_the_maps(self):
        self.assertEqual(setup_layout_problems(ENGINE_HEADER), [])

    def test_disagreement_is_reported(self):
        stores = drifted(SETUP_FIELD_STORES, ("RELAXATION_LENGTH", "offsets", "0x18", "field"), "relaxation")
        self.assertNotEqual(setup_layout_problems(ENGINE_HEADER, stores), [])
        header = ENGINE_HEADER.replace("relaxation_length) == 0x18", "relaxation_length) == 0x1c")
        self.assertNotEqual(header, ENGINE_HEADER)
        self.assertNotEqual(setup_layout_problems(header), [])


class VerifySetupTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.game = Path(directory.name)
        (self.game / "DATA/ASCII/CARS").mkdir(parents=True)
        for stem, text in (("engines", engine_file()), ("gearboxes", gearbox_file()), ("tyres", tyre_file()),
                           ("cars", car_file()), ("brakes", brake_file()), ("bodies", body_file()),
                           ("setups", setup_file())):
            self.write(stem, text)

    def write(self, stem, text):
        (self.game / text_database.DATABASES[stem]).write_text(text, newline="")

    def verify(self, **kwargs):
        return verify_text_databases(self.game, TAGS, **kwargs)

    def test_synthetic_demo_passes(self):
        summary = self.verify()
        self.assertEqual((summary["setup_records"], summary["setup_inheritances"], summary["setup_mapped_tags"],
                          summary["setup_gearing_arrays"]), (55, 3, 16, 52))
        self.assertEqual(summary["setup_dispatch_only_tags"], [])
        self.assertEqual(summary["setup_mapped_handler_tags"],
                         ["AEROFOIL_ANGLES", "GEARING_ARRAY", "MASS", "SUSPENSION_NATURAL_LENGTH"])
        # The synthetic bodies are named BODY<i>, so no setup matches one; SETUP_DEMO_AEROFOIL is required only for
        # the demo's two files.
        aerofoil = summary["setup_aerofoil_angles"]
        self.assertEqual((aerofoil["declarations"], aerofoil["copy_tails"], len(aerofoil["no_body"]),
                          aerofoil["over_one"]), (52, 3, 55, []))
        # Every synthetic value reads as the same float32 at every precision; SETUP_DEMO_PRECISION, too, is required
        # only for the demo's CARSETUP.DAT.
        precision = summary["setup_precision"]
        self.assertEqual(precision, {"GEARING_ARRAY": {"reads": (364, 0), "stores": (364, 0), "declarations": (52, 0),
                                                       "splits": {}},
                                     "SUSPENSION_NATURAL_LENGTH": {"reads": (104, 0), "stores": (208, 0),
                                                                   "declarations": (52, 0), "splits": {}},
                                     "MASS": {"reads": (216, 0), "stores": (324, 0), "declarations": (54, 0),
                                              "splits": {}},
                                     "AEROFOIL_ANGLES": {"reads": (104, 0), "stores": (104, 0),
                                                         "declarations": (52, 0), "splits": {}}})
        with mock.patch.object(text_database, "demo_database", lambda database: True), \
                self.assertRaisesRegex(ValueError, "Setup values read differently by x87 precision mismatch"):
            self.verify()
        with mock.patch.object(text_database, "demo_database", lambda database: True), \
                mock.patch.object(text_database, "SETUP_DEMO_PRECISION", precision), \
                self.assertRaisesRegex(ValueError, "Setup AEROFOIL_ANGLES replay mismatch"):
            self.verify()
        with mock.patch.object(text_database, "demo_database", lambda database: True), \
                mock.patch.object(text_database, "SETUP_DEMO_PRECISION", precision), \
                mock.patch.object(text_database, "SETUP_DEMO_AEROFOIL", aerofoil):
            self.verify()
        self.assertEqual((summary["setup_masses"], summary["setup_mass_word_indices"],
                          summary["setup_mass_unlisted_words"], summary["setup_mass_resolved_inheriting"]),
                         (54, {1: 54}, [], sorted(SETUP_DEMO_INHERITS)))
        self.assertEqual((summary["setup_suspension_natural_lengths"], summary["setup_gearing_outside_slots"],
                          summary["setup_gearing_counts_over_byte"]), (52, [], []))
        self.assertEqual(summary["setup_untagged_lines"], [{"record": "F100_1965", "line": 1592,
                                                            "tokens": ["/", "F150", "1998"]}])
        self.assertEqual(SETUP_DEMO_TAGS, {*SETUP_FIELD_STORES, *SETUP_MAPPED_HANDLERS, *SETUP_DISPATCH_ONLY,
                                           "INHERIT_TYPE"})

    def test_reject_demo_mismatches(self):
        cases = [(setup_file().replace(":CAR_TYPE SETUP47\r\n", ":CAR_TYPE SETUP47\r\n:INHERIT_TYPE SETUP46\r\n", 1),
                  "Setup inheritance mismatch"),
                 (setup_file(gearing=51), "Setup GEARING_ARRAY count mismatch: 51"),
                 (setup_file(masses=51), "Setup MASS word counts mismatch: {'BALLAST': 53}"),
                 (setup_file(stray_line=1593), "Setup untagged line mismatch"),
                 (setup_file(early="MUSTANG_68B"), "Setup fields declared before INHERIT_TYPE: "
                                                   "[('MUSTANG_68B', 'SUSPENSION_MIN_EXTENSION')]"),
                 (setup_file().replace(":CAR_TYPE THUNDERBIRD_MOVIE", ":CAR_TYPE EXTRA\r\n:CAR_TYPE THUNDERBIRD_MOVIE"),
                  "Setup record count mismatch: 56"),
                 (setup_file().replace("BALLAST", "NOSE", 1), "Setup MASS word counts mismatch"),
                 (setup_file().replace("\t5, 7.50", "\t9, 7.50", 1), "Setup GEARING_ARRAY rows mismatch"),
                 (setup_file().replace(":GEARING_ARRAY 6\r\n\t-1, 1.50", ":GEARING_ARRAY 7\r\n\t-1, 1.50\r\n\t-1, 1.50", 1)
                  .replace("\r\n//\r\n", "\r\n", 1),
                  "Setup GEARING_ARRAY rows mismatch: counts {6: 4, 7: 43, 8: 5}"),
                 (setup_file().replace(":SUSPENSION_NATURAL_LENGTH 0.5, 0.5", ":SUSPENSION_NATURAL_LENGTH 0, 0.5", 1),
                  "Setup SUSPENSION_NATURAL_LENGTH replays that raise an x87 exception: ['SETUP0']"),
                 (setup_file().replace(":MASS BALLAST", ":MASS ballast", 1), "Setup MASS word counts mismatch")]
        for text, message in cases:
            with self.subTest(message=message):
                self.write("setups", text)
                with self.assertRaisesRegex(ValueError, re.escape(message)):
                    self.verify()

    def test_values_read_differently_at_24_bits_are_counted_not_refused(self):
        text = setup_file().replace(":SUSPENSION_NATURAL_LENGTH 0.5, 0.5", ":SUSPENSION_NATURAL_LENGTH 0.65, 0.5", 1)
        self.write("setups", text)
        precision = self.verify()["setup_precision"]["SUSPENSION_NATURAL_LENGTH"]
        self.assertEqual(precision, {"reads": (103, 1), "stores": (206, 2), "declarations": (51, 1),
                                     "splits": {"24 / 53, 64": 1}})
        with mock.patch.object(text_database, "demo_database", lambda database: True), \
                self.assertRaisesRegex(ValueError, re.escape("'SUSPENSION_NATURAL_LENGTH': {'reads': (103, 1)")):
            self.verify()

    def test_an_unlisted_mass_word_is_reported_and_leaves_its_setup_unresolved(self):
        # The word counts are patched to match, so the MASS check itself must refuse the word.
        text = setup_file().replace(":MASS BALLAST", ":MASS NOSE", 1)
        self.write("setups", text)
        with mock.patch.object(text_database, "SETUP_DEMO_MASS_WORDS", {"NOSE": 1, "BALLAST": 53}), \
                self.assertRaisesRegex(ValueError, re.escape("Setup MASS words mismatch: indices {1: 53}, unlisted "
                                                             "[{'record': 'SETUP0', 'line': ")):
            self.verify()
        records = parse_setups(text.encode("ascii"), TAGS)
        values = setup_handler_values(records)["SETUP0"]["MASS"]
        self.assertEqual((values["established"], values["word"]), (False, {"written": "NOSE", "listed": False}))

    def test_reject_evidence_dispatch_copy_or_header_disagreement(self):
        site = int(SETUP_FIELD_STORES["RELAXATION_LENGTH"]["offsets"]["0x18"]["sites"][0], 16)
        evidence = [item for item in load_field_evidence() if item["va"] != site]
        with self.assertRaisesRegex(ValueError, "Setup stores lack byte-checked evidence"):
            self.verify(evidence=evidence)
        default = int(SETUP_DISPATCH["default"], 16)
        lines = [(va, "mov dword ptr [edi + 0x30], eax" if va == default else line)
                 for va, line in load_setup_loader_lines()]
        with self.assertRaisesRegex(ValueError, "Setup loader dispatch disagrees with the setup maps"):
            self.verify(setup_loader=lines)
        tail = int(SETUP_COPY["tail"]["reload"], 16)
        lines = [(va, "mov edx, eax" if va == tail else line) for va, line in load_setup_copy_lines()]
        with self.assertRaisesRegex(ValueError, "Setup copy disagrees with SETUP_COPY"):
            self.verify(setup_copy=lines)
        header = ENGINE_HEADER.replace("relaxation_length) == 0x18", "relaxation_length) == 0x1c")
        with self.assertRaisesRegex(ValueError, "Setup stores disagree with recovered/fr3_database_layouts.h"):
            self.verify(header=header)

    def test_main_writes_setups_with_their_effective_fields(self):
        output = self.game / "out"
        counts = text_database.write_databases(self.game, output, TAGS, ("setups",))
        self.assertEqual(counts, {"setups": 55})
        setups = json.loads((output / "setups.json").read_text())
        expected = read_database(self.game, text_database.DATABASES["setups"], TAGS)
        self.assertEqual(list(setups), ["source", "sha256", "records", "handler_values", "effective_fields",
                                        "aerofoil_angles"])
        bodies = read_database(self.game, text_database.DATABASES["bodies"], TAGS)["records"]
        self.assertEqual(setups["aerofoil_angles"],
                         json.loads(json.dumps(text_database.setup_aerofoil_angles(expected["records"], bodies))))
        self.assertEqual((setups["source"], setups["sha256"]), ("DATA/ASCII/CARS/CARSETUP.DAT", expected["sha256"]))
        self.assertEqual(setups["records"], expected["records"])
        self.assertEqual(list(setups["effective_fields"]), list(SETUP_DEMO_INHERITS))
        fields = setups["effective_fields"]["MUSTANG_68B"]["fields"]
        self.assertEqual(fields["SUSPENSION_MIN_EXTENSION"]["status"], "declared")
        self.assertEqual((fields["WHEEL_SPACING"]["status"], fields["WHEEL_SPACING"]["source"]),
                         ("inherited", "MUSTANG_68"))
        self.assertEqual(setups["effective_fields"]["MACH1_SIXTY"]["unresolved"], [])
        mass = setups["effective_fields"]["MACH1_SIXTY"]["handler_fields"]["MASS"]
        self.assertEqual({(item["status"], item["source"]) for item in mass}, {("declared", "MACH1_SIXTY")})
        self.assertEqual(len(setups["handler_values"]), 54)
        self.assertEqual(list(setups["handler_values"]["MACH1_SIXTY"]), ["MASS"])
        self.assertEqual([store["bits"] for store in setups["handler_values"]["MACH1_SIXTY"]["MASS"]["stores"]],
                         ["0x00000001", "0x40000000", "0x40000000", "0x40000000", "0x00000000", "0x40000000"])
        self.assertEqual(setups["handler_values"], setup_handler_values(expected["records"]))
        gearing = setups["handler_values"]["SETUP0"]["GEARING_ARRAY"]
        self.assertEqual((gearing["count"], gearing["written_slots"][-1], gearing["zero_slots"]),
                         (6, "0x30", ["0x34", "0x38", "0x3c", "0x40"]))
        handlers = setups["effective_fields"]["MACH1_SIXTY"]["handler_fields"]
        self.assertEqual({(item["status"], item["source"]) for item in handlers["SUSPENSION_NATURAL_LENGTH"]},
                         {("inherited", "MACH1_AGENT")})
        self.assertEqual([item["bits"] for item in handlers["SUSPENSION_NATURAL_LENGTH"]],
                         ["0x3f000000", "0x3f000000", "0x40000000", "0x40000000"])

    def test_bare_setups_skip_the_replays_but_still_resolve_the_car_references(self):
        output = self.game / "out"
        # A replay that would fail (as setup_aerofoil_angles() does on an unlisted aerofoil kind) is never run.
        failing = mock.Mock(side_effect=KeyError("unlisted kind"))
        with mock.patch.object(text_database, "setup_aerofoil_angles", failing), \
                mock.patch.object(text_database, "setup_handler_values", failing), \
                mock.patch.object(text_database, "effective_setup_fields", failing):
            counts = text_database.write_databases(self.game, output, TAGS, ("setups", "cars"), bare=("setups",))
            with self.assertRaises(KeyError):
                text_database.write_databases(self.game, self.game / "full", TAGS, ("setups",))
        self.assertEqual(counts, {"cars": 55, "setups": 55})
        setups = json.loads((output / "setups.json").read_text())
        expected = read_database(self.game, text_database.DATABASES["setups"], TAGS)
        self.assertEqual(setups, json.loads(json.dumps(expected)))
        cars = json.loads((output / "cars.json").read_text())
        resolved = {references["CAR_SETUP_TYPE"]["target"] for references in cars["references"].values()}
        self.assertEqual(len(resolved), 55)
        with self.assertRaisesRegex(ValueError, r"Bare text databases not written: \['bodies'\]"):
            text_database.write_databases(self.game, output, TAGS, ("setups",), bare=("bodies",))


@unittest.skipIf(capstone is None, "needs capstone and pefile from scripts/requirements.txt")
class SetupCapstoneTests(unittest.TestCase):
    def test_generated_copy_block_evidence_is_at_the_mapped_sites(self):
        import extract_selected
        self.assertTrue({"load_setup_database", "copy_setup_record", "find_setup_record"}
                        <= {name for _, _, name in ROUTINES})
        generated = {hex(offset) for _, offset, _ in extract_selected.SETUP_COPY_BLOCKS}
        self.assertEqual(set(SETUP_COPY["blocks"]) - generated, {"0x1c", "0x54"})
        claims = {va: claim for va, _, claim in EVIDENCE}
        for start, offset, size in extract_selected.SETUP_COPY_BLOCKS:
            with self.subTest(offset=hex(offset)):
                block = SETUP_COPY["blocks"][hex(offset)]
                self.assertEqual(block["size"], size)
                entries = extract_selected.setup_copy_block_evidence(start, offset, size)
                self.assertEqual([va for va, _, _ in entries], sorted(int(va, 16) for va in block["sites"].values()))
                self.assertTrue(all(claims[va] == claim for va, _, claim in entries))


if __name__ == "__main__":
    unittest.main()
